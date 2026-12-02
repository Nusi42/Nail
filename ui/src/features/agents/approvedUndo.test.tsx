/**
 * R11: the confirmation center shows the activity log's Undo for approved
 * writes (the same `ChangeUndoControl`), found by `approvedWriteEntry`
 * through the entry's `confirmation_id`.
 */
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { Confirmation, McpAuditEntry } from "../../api/generated";
import { createEnv, renderWithProviders } from "../../test/harness";
import { requestsOf } from "../../test/env";
import { must } from "../../test/must";
import { agentArchives, DEMO_AGENT } from "../undo/testing";
import { CenterContent } from "./ConfirmationCenter";
import { requestConfirmation } from "./mock";
import { approvedWriteEntry } from "./model";

const CLIENT = {
  kind: "mcp-client",
  client_id: DEMO_AGENT.kind === "mcp-client" ? DEMO_AGENT.clientId : "",
} as const;
const PLUGIN = { kind: "plugin", plugin_id: "org.example.sorter" } as const;
const handle = { kind: "mail", batch_id: "b1" } as const;

function confirmation(over: Partial<Confirmation> = {}): Confirmation {
  return {
    id: "1",
    requested_by: { actor: CLIENT, name: "Claude" },
    kind: "organize",
    operation: "update_messages",
    summary: { id: "x" },
    targets: [],
    more_targets: 0,
    changes: [],
    account_ids: [],
    created_at: "2026-12-02T10:00:00Z",
    expires_at: "2026-12-02T10:05:00Z",
    state: "approved",
    decided_at: "2026-12-02T10:00:30.700Z",
    decided_via: "nail",
    can_always_allow: true,
    ...over,
  };
}

function entry(
  id: number,
  at: string,
  over: { [K in keyof McpAuditEntry]?: McpAuditEntry[K] | undefined } = {},
): McpAuditEntry {
  return {
    id,
    client_id: "mcp-1",
    client_name: "Claude",
    at,
    kind: "tool",
    name: "update_messages",
    outcome: "ok",
    detail: null,
    undo: { state: "undoable", handle, until: "2026-12-02T18:00:00Z" },
    ...over,
  } as McpAuditEntry;
}

describe("approvedWriteEntry", () => {
  it("is the entry the approved confirmation ran, when it has an undo", () => {
    const entries = [
      entry(5, "2026-12-02T10:00:31Z"),
      entry(4, "2026-12-02T10:00:31Z", { confirmation_id: "1" }),
      entry(3, "2026-12-02T10:00:30Z", { confirmation_id: "2" }),
    ];
    // Found by the link, not by name or time.
    expect(approvedWriteEntry(confirmation(), entries)?.id).toBe(4);
    expect(approvedWriteEntry(confirmation({ id: "2" }), entries)?.id).toBe(3);
    // No undo, other states, nothing logged, an unlinked entry.
    const noUndo = entry(6, "2026-12-02T10:00:31Z", { confirmation_id: "1", undo: undefined });
    expect(approvedWriteEntry(confirmation(), [noUndo])).toBeNull();
    expect(approvedWriteEntry(confirmation({ state: "denied" }), entries)).toBeNull();
    expect(approvedWriteEntry(confirmation(), [])).toBeNull();
    expect(approvedWriteEntry(confirmation(), [entry(7, "2026-12-02T10:00:31Z")])).toBeNull();
  });

  it("finds a plug-in's write by the same link", () => {
    const plugin = confirmation({
      requested_by: { actor: PLUGIN, name: "Sorter" },
      operation: "nail.mail.archive",
    });
    const logged = entry(9, "2026-12-02T10:00:31Z", {
      name: `plugin:${PLUGIN.plugin_id} nail.mail.archive`,
      confirmation_id: "1",
    });
    expect(approvedWriteEntry(plugin, [logged])?.id).toBe(9);
  });
});

describe("Undo in the confirmation center", () => {
  it("undoes an approved agent write from the history", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    const asked = requestConfirmation(env.transport, {
      requested_by: { actor: CLIENT, name: "Claude Desktop" },
      kind: "organize",
      operation: "update_messages",
      summary: { id: "confirmation-summary-organize", args: { actor: "Claude Desktop", count: 2 } },
    });
    await env.client.request(
      {
        type: "DecideConfirmation",
        confirmation_id: asked.id,
        decision: "approve",
        always_allow: false,
      },
      "ConfirmationDecided",
    );
    // The approved write runs and is logged with its undo and confirmation.
    agentArchives(env, 2, DEMO_AGENT, asked.id);
    // Another write of the same tool at the same time is not the approved one.
    agentArchives(env, 1);
    // A denied one has none.
    const denied = requestConfirmation(env.transport, {
      requested_by: { actor: CLIENT, name: "Claude Desktop" },
      kind: "organize",
      operation: "update_messages",
      summary: { id: "confirmation-summary-organize", args: { actor: "Claude Desktop", count: 1 } },
    });
    await env.client.request(
      {
        type: "DecideConfirmation",
        confirmation_id: denied.id,
        decision: "deny",
        always_allow: false,
      },
      "ConfirmationDecided",
    );
    renderWithProviders(<CenterContent />, env);
    await user.click(await screen.findByRole("button", { name: /History/ }));
    const card = await waitFor(() =>
      must(document.querySelector<HTMLElement>(`[data-confirmation="${asked.id}"]`)),
    );
    const button = await within(card).findByRole("button", { name: /^Undo “/ });
    expect(must(card.querySelector('[data-part="mcp-audit.undo"]'))).toHaveAttribute(
      "data-state",
      "undoable",
    );
    const deniedCard = must(document.querySelector(`[data-confirmation="${denied.id}"]`));
    expect(deniedCard.querySelector('[data-part="mcp-audit.undo"]')).toBeNull();
    await user.click(button);
    await waitFor(() => {
      expect(within(card).getByRole("status")).toHaveTextContent("Undone.");
    });
    expect(requestsOf(env, "UndoMailAction")).toHaveLength(1);
  });
});
