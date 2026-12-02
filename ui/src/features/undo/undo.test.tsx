/**
 * R9 (ADR 0259): the undo notice of an agent's mail change and of the
 * user's own calendar, contact and task changes, and the question before
 * undoing a change whose mail went out — against the mock core.
 */
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { Request, Response, UndoHandle } from "../../api/generated";
import { violations } from "../../test/axe";
import { createEnv, renderWithProviders, settleQueries, type Env } from "../../test/harness";
import { requestsOf, wireEvents } from "../../test/env";
import { must } from "../../test/must";
import { WindowLayer } from "../../layout/WindowLayer";
import type { SimulatedWriter } from "../mcp/mock";
import { canUndo, undoLast } from "../mail-actions/run";
import { mailActionsStoreFor } from "../mail-actions/store";
import { pimWrite } from "../pim/queries";
import { handleUndoEvent } from "./index";
import { runtimeIds } from "./messages";
import { UndoNoticeToast } from "./Notice";
import { PIM_UNDO_QUESTION_DIALOG, sendLabelId } from "./Question";
import { outcomeText, undoChange } from "./run";
import { offerUndo, undoNoticeStoreFor } from "./store";
import { agentArchives, ATTENDEE, DEMO_AGENT, DEMO_PLUGIN, eventFields } from "./testing";

/** The notice host, the window layer (the question) and the event wiring. */
function renderNotice(env: Env = createEnv()) {
  wireEvents(env, handleUndoEvent);
  const view = renderWithProviders(
    <>
      <UndoNoticeToast />
      <WindowLayer layout={env.transport.data.layout} />
    </>,
    env,
  );
  return { env, ...view };
}

const notice = () => document.querySelector<HTMLElement>('[data-part="mail-actions.toast"]');

/** `writer` archives `count` Inbox messages (inside `act`: the notice shows). */
async function archive(
  env: Env,
  count: number,
  writer: SimulatedWriter = DEMO_AGENT,
): Promise<string[]> {
  let ids: string[] = [];
  await act(async () => {
    ids = agentArchives(env, count, writer);
    await Promise.resolve();
  });
  return ids;
}

/** The user's own PIM write through the PIM feature (with the store: it offers Undo). */
async function userWrites<T extends "EventSaved" | "PimDeleted">(
  env: Env,
  request: Request,
  expected: T,
): Promise<Extract<Response, { type: T }>> {
  let answer: Extract<Response, { type: T }> | undefined;
  await act(async () => {
    answer = await pimWrite(
      { client: env.client, queryClient: env.queryClient, store: env.store },
      request,
      expected,
    );
  });
  return must(answer);
}

async function createEvent(env: Env, title: string, attendees = [ATTENDEE]) {
  const saved = await userWrites(
    env,
    {
      type: "CreateEvent",
      calendar_id: "cal-personal",
      fields: eventFields(title, attendees),
      recurrence: null,
    },
    "EventSaved",
  );
  return saved.event;
}

/** The batch or change the newest offer of the notice undoes. */
function offered(env: Env): UndoHandle {
  const offer = undoNoticeStoreFor(env.store).getState().notice;
  if (offer?.kind !== "done") throw new Error("no offer");
  return offer.handle;
}

const eventTitles = (env: Env) => env.transport.data.features.pim.events.map((e) => e.fields.title);

/** Clicks the notice's Undo and waits for the question window. */
async function undoAndAsk(user: ReturnType<typeof userEvent.setup>): Promise<HTMLElement> {
  await user.click(within(must(notice())).getByRole("button", { name: "Undo" }));
  return screen.findByRole("dialog", { name: "Undo a change" });
}

describe("the notice of an agent's mail change", () => {
  it("says what the agent did, one per batch, and Undo puts the messages back", async () => {
    const user = userEvent.setup();
    const { env } = renderNotice();
    const ids = await archive(env, 2);
    const toast = await screen.findByRole("status");
    expect(toast).toHaveTextContent("Claude Desktop archived 2 messages.");
    expect(toast).toHaveAttribute("data-source", "agent");
    expect(toast).toHaveAttribute("data-action", "archive");
    expect(await violations(toast)).toEqual([]);
    const archiveFolders = new Set(
      env.transport.data.messages.filter((m) => ids.includes(m.id)).map((m) => m.folder_id),
    );

    // Undo is a button, reachable by the keyboard.
    act(() => {
      within(toast).getByRole("button", { name: "Undo" }).focus();
    });
    await user.keyboard("{Enter}");
    await waitFor(() => {
      expect(notice()).toHaveTextContent("Undone.");
    });
    expect(notice()).toHaveAttribute("data-kind", "undone");
    expect(requestsOf(env, "UndoMailAction")[0]?.batch_id).toMatch(/^batch-/);
    const back = env.transport.data.messages.filter((m) => ids.includes(m.id));
    expect(back.some((m) => archiveFolders.has(m.folder_id))).toBe(false);
    await settleQueries(env);
  });

  it("is what z (mail.undo) undoes, not the user's earlier action it replaced", async () => {
    const { env } = renderNotice();
    // The user's own action before: its toast is gone, its batch remembered.
    mailActionsStoreFor(env.store).getState().setLast({
      batchId: "batch-users-flag",
      until: Number.POSITIVE_INFINITY,
      selection: null,
    });
    await archive(env, 1);
    await screen.findByRole("status");
    const agents = offered(env);
    if (agents.kind !== "mail") throw new Error("not a mail batch");
    // The agent's notice took the toast's place: z no longer reaches the user's batch.
    expect(mailActionsStoreFor(env.store).getState().last).toBeNull();
    expect(canUndo(env.store)).toBe(true);

    await act(async () => {
      await undoLast({ client: env.client, store: env.store, queryClient: env.queryClient });
    });
    expect(requestsOf(env, "UndoMailAction").map((r) => r.batch_id)).toEqual([agents.batch_id]);
    await waitFor(() => {
      expect(notice()).toHaveTextContent("Undone.");
    });
    expect(notice()).toHaveAttribute("data-source", "agent");
    expect(canUndo(env.store)).toBe(false);
    await settleQueries(env);
  });

  it("names a plug-in like an agent", async () => {
    const { env } = renderNotice();
    await archive(env, 1, DEMO_PLUGIN);
    expect(await screen.findByRole("status")).toHaveTextContent("Sorter archived a message.");
  });

  it("says why the core refused the undo", async () => {
    const user = userEvent.setup();
    const { env } = renderNotice();
    await archive(env, 1);
    const toast = await screen.findByRole("status");
    // Undone elsewhere meanwhile (the activity log).
    const handle = offered(env);
    if (handle.kind !== "mail") throw new Error("not a mail batch");
    await env.client.request({ type: "UndoMailAction", batch_id: handle.batch_id }, "Queued");
    await user.click(within(toast).getByRole("button", { name: "Undo" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("This action was undone already.");
    expect(alert).toHaveAttribute("data-kind", "error");
    await settleQueries(env);
  });

  it("ends when the same change is undone through another Undo", async () => {
    const { env } = renderNotice();
    await archive(env, 1);
    await screen.findByRole("status");
    const handle = offered(env);
    // Another change's undo leaves the notice alone.
    await act(async () => {
      await undoChange(
        { client: env.client, store: env.store, queryClient: env.queryClient },
        { kind: "mail", batch_id: "batch-someone-else" },
      );
    });
    expect(undoNoticeStoreFor(env.store).getState().notice?.kind).toBe("done");
    // The activity log's or the confirmation center's Undo of this change.
    await act(async () => {
      await undoChange(
        { client: env.client, store: env.store, queryClient: env.queryClient },
        handle,
      );
    });
    expect(undoNoticeStoreFor(env.store).getState().notice).toBeNull();
    await waitFor(() => {
      expect(notice()).toBeNull();
    });
    await settleQueries(env);
  });

  it("offers nothing for a change whose undo window passed", () => {
    const env = createEnv();
    offerUndo(env.store, {
      source: "agent",
      text: { id: "undo-agent-mail-archive", args: { actor: "Claude", count: 1 } },
      handle: { kind: "mail", batch_id: "batch-1" },
      until: "2026-01-01T00:00:00Z",
      action: "archive",
    });
    expect(undoNoticeStoreFor(env.store).getState().notice).toBeNull();
  });
});

describe("the Undo notice of the user's own PIM changes", () => {
  it("undoes a deleted event", async () => {
    const user = userEvent.setup();
    const { env } = renderNotice();
    const event = await createEvent(env, "Dentist", []);
    expect(await screen.findByRole("status")).toHaveTextContent("Event created.");
    await userWrites(
      env,
      { type: "DeleteEvent", event_id: event.id, scope: "all", recurrence_id: null },
      "PimDeleted",
    );
    await waitFor(() => {
      expect(notice()).toHaveTextContent("Event deleted.");
    });
    expect(notice()).toHaveAttribute("data-source", "pim");
    expect(notice()).toHaveAttribute("data-action", "event-deleted");
    expect(eventTitles(env)).not.toContain("Dentist");
    await user.click(within(must(notice())).getByRole("button", { name: "Undo" }));
    await waitFor(() => {
      expect(notice()).toHaveTextContent("Undone.");
    });
    expect(eventTitles(env)).toContain("Dentist");
    // No mail went out with it: nothing was asked.
    const undos = requestsOf(env, "UndoPimChange");
    expect(undos.map((r) => r.send_update)).toEqual([null]);
    expect(undos[0]?.change_id).toMatch(/^change-/);
    await settleQueries(env);
  });

  it("asks before undoing a change whose invitations went out", async () => {
    const user = userEvent.setup();
    const { env } = renderNotice();
    await createEvent(env, "Planning");
    await screen.findByRole("status");
    const question = await undoAndAsk(user);
    expect(question).toHaveTextContent("Invitations went out for this event.");
    expect(question).toHaveTextContent("Mail that already went out cannot be taken back.");
    const send = within(question).getByRole("button", { name: "Undo and send cancellation" });
    await waitFor(() => {
      expect(send).toHaveFocus();
    });
    expect(within(question).getByRole("button", { name: "Undo without mail" })).toBeVisible();
    expect(await violations(question)).toEqual([]);
    // Nothing changed before the answer.
    expect(eventTitles(env)).toContain("Planning");
    await user.click(send);
    await waitFor(() => {
      expect(notice()).toHaveTextContent("Undone. The attendees got mail about it.");
    });
    expect(eventTitles(env)).not.toContain("Planning");
    expect(requestsOf(env, "UndoPimChange").map((r) => r.send_update)).toEqual([null, true]);
    expect(env.store.getState().windows).not.toContain(PIM_UNDO_QUESTION_DIALOG);
    await settleQueries(env);
  });

  it("keeps the change when the user says so, or undoes it without mail", async () => {
    const user = userEvent.setup();
    const { env } = renderNotice();
    await createEvent(env, "Kept");
    await screen.findByRole("status");
    const question = await undoAndAsk(user);
    await user.click(within(question).getByRole("button", { name: "Keep the change" }));
    await waitFor(() => {
      expect(env.store.getState().windows).not.toContain(PIM_UNDO_QUESTION_DIALOG);
    });
    expect(eventTitles(env)).toContain("Kept");
    expect(requestsOf(env, "UndoPimChange").map((r) => r.send_update)).toEqual([null]);
    expect(outcomeText({ kind: "kept" })).toBeNull();

    await createEvent(env, "Plain");
    await waitFor(() => {
      expect(notice()).toHaveTextContent("Event created.");
    });
    const again = await undoAndAsk(user);
    expect(again).toHaveTextContent("Invitations went out for this event.");
    await user.click(within(again).getByRole("button", { name: "Undo without mail" }));
    await waitFor(() => {
      expect(notice()).toHaveTextContent(/^Undone\.$/);
    });
    expect(eventTitles(env)).not.toContain("Plain");
    expect(requestsOf(env, "UndoPimChange").map((r) => r.send_update)).toEqual([null, null, false]);
    await settleQueries(env);
  });

  it("refuses to overwrite an item changed again since", async () => {
    const { env } = renderNotice();
    const event = await createEvent(env, "First", []);
    const update = (title: string): Request => ({
      type: "UpdateEvent",
      event_id: event.id,
      scope: "all",
      recurrence_id: null,
      fields: eventFields(title),
      recurrence: null,
    });
    const saved = await userWrites(env, update("Second"), "EventSaved");
    await userWrites(env, update("Third"), "EventSaved");
    const ctx = { client: env.client, store: env.store, queryClient: env.queryClient };
    let outcome: Awaited<ReturnType<typeof undoChange>> | undefined;
    await act(async () => {
      outcome = await undoChange(ctx, { kind: "pim", change_id: must(saved.undo).change_id });
    });
    expect(outcome).toEqual({ kind: "refused", message: { id: "pim-undo-issue-changed-since" } });
    expect(eventTitles(env)).toContain("Third");
    await settleQueries(env);
  });
});

describe("undo messages", () => {
  it("lists the window title, the reasons, issues, questions and the agents' notices", () => {
    expect(runtimeIds()).toEqual(
      expect.arrayContaining([
        "window-undo-pim-question",
        "undo-not-undoable-mail-sent",
        "pim-undo-issue-changed-since",
        "pim-undo-question-send-update",
        "undo-agent-mail-archive",
      ]),
    );
    expect(sendLabelId("send-update")).toBe("undo-pim-send-update");
  });
});
