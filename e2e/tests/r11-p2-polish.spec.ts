import { expect, type Page } from "@playwright/test";
import { connectAgent, toolResult } from "../support/mcp";
import { nailFixture, serverMessages } from "../support/nail";
import { defined } from "../support/defined";
import { closeWindow, openMail, showView } from "../support/views";

/**
 * Wave R11 P2 (ADR 0269) against `nail serve --seed demo-multi`:
 *
 * - A notice belongs to the view that raised it: switching views ends it,
 *   and coming back does not bring it back.
 * - About in web mode: no "Send to" row, no Open buttons (desktop only);
 *   a build without its own licence list links the release page.
 * - The confirmation center offers the activity log's Undo for an
 *   approved agent write.
 */
const test = nailFixture({ seed: "demo-multi" });

/** The shared toast (every notice host draws it). */
const toast = (page: Page) => page.locator('[data-part="mail-actions.toast"]');

test("a notice raised in Tasks is gone in Mail and does not come back", async ({ page, nail }) => {
  await openMail(page, nail.url);
  const tasks = await showView(page, "Tasks");
  // The quick add field: typed and Enter, the keyboard's way.
  const quickAdd = tasks.getByRole("textbox", { name: /^Add a task to / }).first();
  await quickAdd.fill("Water the plants");
  await quickAdd.press("Enter");
  const notice = toast(page).filter({ hasText: "Task created." });
  await expect(notice).toBeVisible();
  await expect(notice).toHaveAttribute("data-source", "pim");

  await showView(page, "Mail");
  await expect(toast(page)).toHaveCount(0);
  await showView(page, "Tasks");
  await expect(toast(page)).toHaveCount(0);
});

test("About in web mode leaves out the desktop's Send to and Open", async ({ page, nail }) => {
  await openMail(page, nail.url);
  await page.keyboard.press("F1");
  const about = page.getByRole("dialog", { name: "About Nail" });
  await expect(about.locator('[data-fact="host"] dd')).toHaveText("Web");
  await expect(about.locator('[data-fact="mapi"]')).toHaveCount(0);
  await expect(about.getByRole("button", { name: /^Open / })).toHaveCount(0);
  // `nail serve` built without the list: the release page has it.
  const licences = about.getByRole("link", { name: "Third-party licences" });
  await expect(licences).toHaveAttribute("href", /\/releases\/tag\/v\d+\.\d+\.\d+/);
  await closeWindow(about);
});

test("an approved agent write is undone from the confirmation center", async ({ page, nail }) => {
  const { mcp } = await connectAgent(page, nail.url, ["Read mail", "Organize mail"]);
  await showView(page, "Mail");
  const found = toolResult(
    await mcp.request("tools/call", {
      name: "search_messages",
      arguments: { query: "subject:Welcome" },
    }),
  );
  const id = defined(/"id":"([^"]+)"/.exec(JSON.stringify(found))?.[1], "the message id");
  const before = (await serverMessages(nail, "INBOX")).length;

  // Moving to Trash always asks: approve it.
  const trashing = mcp.request("tools/call", {
    name: "delete_messages",
    arguments: { message_ids: [id] },
  });
  // The confirmation center from the keyboard (g a); the card waits there.
  await expect(page.getByRole("region", { name: "Waiting for your confirmation" })).toBeVisible();
  await page.keyboard.press("g");
  await page.keyboard.press("a");
  const center = page.getByRole("dialog", { name: "Confirmations" });
  const card = center.locator('[data-part="confirmation"][data-state="pending"]').first();
  await card.getByRole("button", { name: "Approve and delete" }).click();
  expect(toolResult(await trashing).status).toBe("done");
  await expect.poll(async () => (await serverMessages(nail, "INBOX")).length).toBe(before - 1);

  // The history shows the activity log's Undo for it.
  await center.getByRole("button", { name: "History" }).click();
  const approved = center.locator('[data-part="confirmation"][data-state="approved"]').first();
  const undo = approved.getByRole("button", { name: /^Undo “/ });
  await expect(approved.locator('[data-part="mcp-audit.undo"]')).toHaveAttribute(
    "data-state",
    "undoable",
  );
  await undo.click();
  await expect(approved.getByRole("status")).toHaveText("Undone.");
  await expect.poll(async () => (await serverMessages(nail, "INBOX")).length).toBe(before);
  await expect(approved.locator('[data-part="mcp-audit.undo"]')).toHaveAttribute(
    "data-state",
    "done",
  );
});
