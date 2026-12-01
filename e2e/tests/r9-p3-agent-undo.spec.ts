import { expect, type Locator, type Page } from "@playwright/test";
import { McpSession, type JsonRpcResponse, createMcpClient, grantMcpAccess } from "../support/mcp";
import { nailFixture, serverMessages, type NailServer } from "../support/nail";
import { defined } from "../support/defined";
import { smtp } from "../support/invitations";
import { openMail, showView } from "../support/views";

/**
 * Wave R9 P3 (ADR 0259) against `nail serve --seed demo-multi`: what an AI
 * agent (MCP client) changed is undone by the user — a mail change from
 * the mail window's notice ("Claude archived a message.", Undo) and from
 * the activity log in Settings → MCP clients, an event whose invitations
 * went out from the log after the question (send the attendees a
 * cancellation).
 */
const test = nailFixture({ seed: "demo-multi" });

/** The agent "Claude": its MCP session and its settings (the activity log). */
interface Agent {
  settings: Locator;
  /** Calls a tool; its structured result (the call must not fail). */
  tool: (name: string, args: Record<string, unknown>) => Promise<Record<string, unknown>>;
  /** Starts a call that waits for the user (a confirmation). */
  start: (name: string, args: Record<string, unknown>) => Promise<JsonRpcResponse>;
}

/** Opens Nail and connects the agent "Claude" holding `scopes` for all accounts. */
async function connect(page: Page, nail: NailServer, scopes: string[]): Promise<Agent> {
  await openMail(page, nail.url);
  const client = await createMcpClient(page, "Claude");
  await grantMcpAccess(client.access, scopes);
  const session = new McpSession(client.url, client.token);
  await session.open();
  const start = (name: string, args: Record<string, unknown>) =>
    session.request("tools/call", { name, arguments: args });
  return {
    settings: client.settings,
    start,
    tool: async (name, args) => {
      const answer = await start(name, args);
      expect(answer.error, JSON.stringify(answer.error)).toBeUndefined();
      return (answer.result?.structuredContent ?? {}) as Record<string, unknown>;
    },
  };
}

/** The id of the Welcome message (the agent's search). */
async function welcomeId(agent: Agent): Promise<string> {
  const found = await agent.tool("search_messages", { query: "subject:Welcome" });
  return defined(/"id":"([^"]+)"/.exec(JSON.stringify(found))?.[1], "the message id");
}

/** The agent's undo notice in the mail window. */
const agentNotice = (page: Page) =>
  page.locator('[data-part="mail-actions.toast"][data-source="agent"]');

/** The newest row of the activity log for `call`, after a refresh. */
async function logRow(settings: Locator, name: string): Promise<Locator> {
  await settings.getByRole("button", { name: "Refresh" }).first().click();
  const row = settings
    .locator('[data-part="mcp-audit.row"]')
    .filter({ has: settings.page().locator('[data-part="mcp-audit.name"]', { hasText: name }) })
    .first();
  await expect(row).toBeVisible();
  return row;
}

test("an agent's archive is undone from the mail window's notice", async ({ page, nail }) => {
  const agent = await connect(page, nail, ["Read mail", "Organize mail"]);
  await showView(page, "Mail");
  const id = await welcomeId(agent);
  const inbox = (await serverMessages(nail, "INBOX")).length;

  const archived = await agent.tool("update_messages", { message_ids: [id], archive: true });
  expect(archived.status).toBe("done");
  const notice = agentNotice(page);
  await expect(notice).toHaveText(/Claude archived a message\./);
  await expect(notice).toHaveAttribute("role", "status");
  await expect.poll(async () => (await serverMessages(nail, "INBOX")).length).toBe(inbox - 1);

  // Undo from the keyboard: the notice's button takes the focus.
  await notice.getByRole("button", { name: "Undo" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.locator('[data-part="mail-actions.toast"]')).toHaveText(/Undone\./);
  await expect.poll(async () => (await serverMessages(nail, "INBOX")).length).toBe(inbox);
});

test("an agent's flag is undone from the activity log", async ({ page, nail }) => {
  const agent = await connect(page, nail, ["Read mail", "Organize mail"]);
  const id = await welcomeId(agent);
  const flagged = async () =>
    (await serverMessages(nail, "INBOX")).filter((m) => m.flags.includes("\\Flagged")).length;
  const before = await flagged();

  const flag = await agent.tool("update_messages", { message_ids: [id], flagged: true });
  expect(flag.status).toBe("done");
  await expect.poll(flagged).toBe(before + 1);
  const row = await logRow(agent.settings, "update_messages");
  const undo = row.getByRole("button", { name: /^Undo “update_messages”/ });
  await expect(undo).toBeEnabled();
  await expect(row.locator('[data-part="mcp-audit.undo"]')).toHaveAttribute(
    "data-state",
    "undoable",
  );
  await undo.click();
  await expect(row.getByRole("status")).toHaveText("Undone.");
  await expect.poll(flagged).toBe(before);
  await expect(row.locator('[data-part="mcp-audit.undo"]')).toHaveAttribute("data-state", "done");
  await expect(undo).toBeDisabled();
});

test("an agent's meeting is undone from the log after the question, with a cancellation", async ({
  page,
  nail,
}) => {
  const agent = await connect(page, nail, ["Read mail", "Change calendars", "Send mail"]);
  const day = new Date(Date.now() + 2 * 86_400_000).toISOString().slice(0, 10);
  const creating = agent.start("create_event", {
    title: "Agent planning",
    start: `${day}T09:00:00Z`,
    end: `${day}T10:00:00Z`,
    attendees: ["grace@example.org"],
    send_invitations: true,
  });
  // Sending invitations asks the user first.
  const notices = page.getByRole("region", { name: "Waiting for your confirmation" });
  await notices.getByRole("button", { name: "Review" }).first().click();
  const center = page.getByRole("dialog", { name: "Confirmations" });
  await center.getByRole("button", { name: "Approve", exact: true }).first().click();
  const created = await creating;
  expect(created.error).toBeUndefined();
  expect(created.result?.structuredContent).toMatchObject({ status: "done" });
  await center.getByRole("button", { name: "Close" }).first().click();
  await expect
    .poll(async () =>
      (await smtp(nail)).some(
        (m) => m.data.includes("METHOD:REQUEST") && m.data.includes("SUMMARY:Agent planning"),
      ),
    )
    .toBe(true);

  const row = await logRow(agent.settings, "create_event");
  await row.getByRole("button", { name: /^Undo “create_event”/ }).click();
  const question = page.getByRole("dialog", { name: "Undo a change" });
  await expect(question).toContainText("Invitations went out for this event.");
  await expect(question.getByRole("button", { name: "Undo without mail" })).toBeVisible();
  await question.getByRole("button", { name: "Undo and send cancellation" }).click();
  await expect(row.getByRole("status")).toHaveText("Undone. The attendees got mail about it.");
  await expect
    .poll(
      async () =>
        (await smtp(nail)).some(
          (m) => m.data.includes("METHOD:CANCEL") && m.data.includes("SUMMARY:Agent planning"),
        ),
      { timeout: 30_000 },
    )
    .toBe(true);
});
