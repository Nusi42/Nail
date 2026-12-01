/**
 * R9 (ADR 0259): the Undo of the MCP activity log and of the plug-in
 * activity view (the same log filtered to the plug-in) against the mock
 * core — enabled while a write can be undone, disabled with the reason
 * otherwise, the result in the row, the question when mail went out.
 */
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { violations } from "../../test/axe";
import { createEnv, renderWithProviders, settleQueries, type Env } from "../../test/harness";
import { requestsOf } from "../../test/env";
import { must } from "../../test/must";
import { WindowLayer } from "../../layout/WindowLayer";
import {
  agentArchives,
  agentWrites,
  ATTENDEE,
  DEMO_PLUGIN,
  eventFields,
  inboxMessages,
} from "../undo/testing";
import { AuditLog, callName } from "./AuditLog";
import { shownUndoState } from "./AuditUndo";

function renderLog(env: Env, plugin?: { id: string; name: string }) {
  return renderWithProviders(
    <>
      <AuditLog clientId={null} {...(plugin === undefined ? {} : { plugin })} />
      <WindowLayer layout={env.transport.data.layout} />
    </>,
    env,
  );
}

/** The log's row of the call `name` (the newest). */
async function row(name: string): Promise<HTMLElement> {
  const cell = (await screen.findAllByText(name, { selector: '[data-part="mcp-audit.name"]' }))[0];
  return must(must(cell).closest<HTMLElement>('[data-part="mcp-audit.row"]'));
}

const undoCell = (r: HTMLElement) =>
  must(r.querySelector<HTMLElement>('[data-part="mcp-audit.undo"]'));

describe("the Undo of the MCP activity log", () => {
  it("undoes an agent's mail batch and then shows it as undone", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    const ids = agentArchives(env, 2);
    const { container } = renderLog(env);
    const archived = await row("update_messages");
    const cell = undoCell(archived);
    expect(cell).toHaveAttribute("data-state", "undoable");
    expect(cell).toHaveTextContent(/Can be undone until/);
    const button = within(archived).getByRole("button", { name: /^Undo “update_messages” of / });
    expect(button).toBeEnabled();
    expect(button).toHaveAccessibleDescription(/Can be undone until/);
    // Reads have no Undo.
    const read = await row("search_messages");
    expect(within(read).queryByRole("button")).toBeNull();
    expect(await violations(container)).toEqual([]);

    await user.click(button);
    await waitFor(() => {
      expect(within(archived).getByRole("status")).toHaveTextContent("Undone.");
    });
    expect(requestsOf(env, "UndoMailAction")).toHaveLength(1);
    await waitFor(() => {
      expect(undoCell(archived)).toHaveAttribute("data-state", "done");
    });
    // The pressed button keeps the focus (aria-disabled, not disabled).
    const pressed = within(archived).getByRole("button", { name: /^Undo/ });
    expect(pressed).toHaveAttribute("aria-disabled", "true");
    expect(pressed).toHaveFocus();
    await user.click(pressed);
    expect(requestsOf(env, "UndoMailAction")).toHaveLength(1);
    // One text says it is undone: the result, not the state as well.
    expect(undoCell(archived)).toHaveTextContent(/^UndoUndone\.$/);
    expect(pressed).toHaveAccessibleDescription("Undone.");
    const inbox = new Set(inboxMessages(env, 100).map((m) => m.id));
    expect(ids.every((id) => inbox.has(id))).toBe(true);
    await settleQueries(env);
  });

  it("disables Undo with the reason: never undoable, expired", async () => {
    const env = createEnv();
    const targets = [{ kind: "message" as const, message_id: must(inboxMessages(env, 1)[0]).id }];
    // Permanent deletes take mail from Trash.
    agentWrites(env, { type: "ApplyMailAction", targets, action: { type: "trash" } });
    const deletedAnswer = agentWrites(
      env,
      { type: "ApplyMailAction", targets, action: { type: "delete-permanently" } },
      undefined,
      "delete_messages",
    );
    expect(deletedAnswer.type).toBe("MailActionQueued");
    const audit = env.transport.data.features.mcp.audit;
    audit.push({
      ...must(audit.at(-1)),
      id: 50,
      name: "flag_messages",
      undo: {
        state: "undoable",
        handle: { kind: "mail", batch_id: "batch-gone" },
        until: "2026-01-01T00:00:00Z",
      },
    });
    renderLog(env);
    const deleted = await row("delete_messages");
    expect(undoCell(deleted)).toHaveAttribute("data-state", "not-undoable");
    expect(within(deleted).getByRole("button", { name: /^Undo/ })).toBeDisabled();
    expect(undoCell(deleted)).toHaveTextContent("Messages deleted permanently cannot be restored.");
    const flagged = await row("flag_messages");
    expect(undoCell(flagged)).toHaveAttribute("data-state", "expired");
    expect(undoCell(flagged)).toHaveTextContent("Can no longer be undone");
    expect(within(flagged).getByRole("button", { name: /^Undo/ })).toBeDisabled();
    await settleQueries(env);
  });

  it("asks before undoing an agent's event whose invitations went out", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    agentWrites(
      env,
      {
        type: "CreateEvent",
        calendar_id: "cal-personal",
        fields: eventFields("Agent meeting", [ATTENDEE]),
        recurrence: null,
      },
      undefined,
      "create_event",
    );
    renderLog(env);
    const created = await row("create_event");
    await user.click(within(created).getByRole("button", { name: /^Undo/ }));
    const question = await screen.findByRole("dialog", { name: "Undo a change" });
    await user.click(within(question).getByRole("button", { name: "Undo and send cancellation" }));
    await waitFor(() => {
      expect(within(created).getByRole("status")).toHaveTextContent(
        "Undone. The attendees got mail about it.",
      );
    });
    const titles = env.transport.data.features.pim.events.map((e) => e.fields.title);
    expect(titles).not.toContain("Agent meeting");
    // The row shows it as undone now.
    await waitFor(() => {
      expect(undoCell(created)).toHaveAttribute("data-state", "done");
    });
    await settleQueries(env);
  });

  it("shows the core's refusal in the row", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    const event = agentWrites(env, {
      type: "CreateEvent",
      calendar_id: "cal-personal",
      fields: eventFields("Moved on"),
      recurrence: null,
    });
    if (event.type !== "EventSaved") throw new Error(event.type);
    // The user changed it again since.
    await env.client.request(
      {
        type: "UpdateEvent",
        event_id: event.event.id,
        scope: "all",
        recurrence_id: null,
        fields: eventFields("Changed by the user"),
        recurrence: null,
      },
      "EventSaved",
    );
    renderLog(env);
    const created = await row("save_event");
    await user.click(within(created).getByRole("button", { name: /^Undo/ }));
    expect(await within(created).findByRole("alert")).toHaveTextContent(
      "The item was changed again since.",
    );
    await settleQueries(env);
  });
});

describe("the plug-in activity view's Undo", () => {
  it("lists only the plug-in's writes, by operation, with their Undo", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    agentArchives(env, 1, DEMO_PLUGIN);
    agentArchives(env, 1);
    renderLog(env, { id: "org.example.sorter", name: "Sorter" });
    const log = await screen.findByRole("region", { name: "Changes of “Sorter”" });
    await waitFor(() => {
      expect(within(log).getAllByRole("row")).toHaveLength(2);
    });
    expect(within(log).queryByRole("columnheader", { name: "Client" })).toBeNull();
    const written = await row("update_messages");
    await user.click(within(written).getByRole("button", { name: /^Undo “update_messages”/ }));
    await waitFor(() => {
      expect(within(written).getByRole("status")).toHaveTextContent("Undone.");
    });
    await settleQueries(env);
  });

  it("names a call without its plug-in prefix and keeps the undo state's expiry", () => {
    const entry = must(createEnv().transport.data.features.mcp.audit[0]);
    expect(callName({ ...entry, name: "plugin:a.b mail.organize" }, "a.b")).toBe("mail.organize");
    expect(callName({ ...entry, name: "plugin:a.b mail.organize" }, null)).toBe(
      "plugin:a.b mail.organize",
    );
    const handle = { kind: "mail", batch_id: "b" } as const;
    expect(
      shownUndoState({ state: "undoable", handle, until: "2026-01-01T00:00:00Z" }, Date.now()),
    ).toBe("expired");
    expect(shownUndoState({ state: "done", handle }, 0)).toBe("done");
  });
});
