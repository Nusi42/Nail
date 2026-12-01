/**
 * R9 (ADR 0259): the Undo notice of the user's own calendar, contact and
 * task changes (`./undoNotice.ts`, offered by `pimWrite`) and the mock
 * core's recorded changes (`./mockChanges.ts`).
 */
import type { Request, Response } from "../../api/generated";
import { mockSetup } from "../../test/env";
import { createEnv } from "../../test/harness";
import { must } from "../../test/must";
import { undoNoticeStoreFor } from "../undo/store";
import { eventFields } from "../undo/testing";
import { emptyTaskFields } from "./defaults";
import { pimWrite } from "./queries";
import { changeText, changeWhat, offerPimUndo, PIM_CHANGE_WHATS } from "./undoNotice";

const saved: Response = { type: "TaskSaved", task: {} as never, op_ids: [] };
const deleted: Response = { type: "PimDeleted", op_ids: [] };

describe("the notice text of a PIM change", () => {
  it("says what the request changed", () => {
    const what = (request: Partial<Request> & Pick<Request, "type">, response: Response = saved) =>
      changeWhat(request as Request, response);
    expect(what({ type: "CreateEvent" })).toBe("event-created");
    expect(what({ type: "MoveEvent" })).toBe("event-changed");
    expect(what({ type: "DeleteEvent" }, deleted)).toBe("event-deleted");
    expect(what({ type: "UpdateContact" })).toBe("contact-changed");
    expect(what({ type: "DeleteTask" }, deleted)).toBe("task-deleted");
    expect(what({ type: "CompleteTask", task_id: "t", completed: true })).toBe("task-completed");
    expect(what({ type: "CompleteTask", task_id: "t", completed: false })).toBe("task-reopened");
    // Writes without their own words.
    expect(what({ type: "DeleteCalendar" }, deleted)).toBe("deleted");
    expect(what({ type: "UpdateCalendar" })).toBe("saved");
    // Requests the core never records for undo have no words of their own.
    for (const type of ["TaskFromMessage", "UnlinkContact", "MergeContacts"] as const) {
      expect(what({ type })).toBe("saved");
    }
    expect(changeText({ type: "DeleteContacts", contact_ids: ["a", "b"] }, deleted)).toEqual({
      id: "pim-undo-contacts-deleted",
      args: { count: 2 },
    });
    expect(new Set(PIM_CHANGE_WHATS).size).toBe(PIM_CHANGE_WHATS.length);
  });

  it("is offered only when the answer names a change that can still be undone", () => {
    const env = createEnv();
    const notice = () => undoNoticeStoreFor(env.store).getState().notice;
    const request: Request = { type: "DeleteTask", task_id: "t", with_subtasks: false };
    offerPimUndo(env.store, request, deleted);
    expect(notice()).toBeNull();
    offerPimUndo(env.store, request, {
      ...deleted,
      undo: { change_id: "change-1", until: "2020-01-01T00:00:00Z" },
    });
    expect(notice()).toBeNull();
    const until = new Date(Date.now() + 60_000).toISOString();
    offerPimUndo(env.store, request, {
      ...deleted,
      undo: { change_id: "change-1", until },
    });
    expect(notice()).toMatchObject({
      kind: "done",
      source: "pim",
      text: { id: "pim-undo-task-deleted" },
      handle: { kind: "pim", change_id: "change-1" },
      action: "task-deleted",
    });
  });

  it("is not offered for a write without the app's store", async () => {
    const env = createEnv();
    await pimWrite(
      { client: env.client, queryClient: env.queryClient },
      {
        type: "CreateEvent",
        calendar_id: "cal-personal",
        fields: eventFields("Quiet"),
        recurrence: null,
      },
      "EventSaved",
    );
    expect(undoNoticeStoreFor(env.store).getState().notice).toBeNull();
  });
});

describe("recorded PIM changes (mock)", () => {
  it("restores deleted contacts and removes a created task", async () => {
    const { transport, send } = mockSetup();
    const pim = transport.data.features.pim;
    const gone = await send({ type: "DeleteContacts", contact_ids: ["ct-ada"] }, "PimDeleted");
    expect(pim.contacts.some((c) => c.id === "ct-ada")).toBe(false);
    const undone = await send(
      { type: "UndoPimChange", change_id: must(gone.undo).change_id, send_update: null },
      "PimChangeUndone",
    );
    expect(undone.result).toMatchObject({ outcome: "undone", mail_sent: false });
    expect(pim.contacts.some((c) => c.id === "ct-ada")).toBe(true);

    const task = await send(
      {
        type: "CreateTask",
        calendar_id: "cal-work",
        fields: emptyTaskFields("New"),
        recurrence: null,
      },
      "TaskSaved",
    );
    await send(
      { type: "UndoPimChange", change_id: must(task.undo).change_id, send_update: null },
      "PimChangeUndone",
    );
    expect(pim.tasks.some((t) => t.id === task.task.id)).toBe(false);
  });

  it("refuses an unknown, an undone and an expired change with the core's issues", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    try {
      const { transport, send } = mockSetup();
      expect(
        await transport.send({ type: "UndoPimChange", change_id: "change-9", send_update: null }),
      ).toMatchObject({
        type: "Error",
        code: "not_found",
        localized: { id: "pim-undo-issue-expired" },
      });
      const first = await send(
        {
          type: "CreateEvent",
          calendar_id: "cal-personal",
          fields: eventFields("Once"),
          recurrence: null,
        },
        "EventSaved",
      );
      const change = must(first.undo).change_id;
      await send(
        { type: "UndoPimChange", change_id: change, send_update: null },
        "PimChangeUndone",
      );
      expect(
        await transport.send({ type: "UndoPimChange", change_id: change, send_update: null }),
      ).toMatchObject({ code: "conflict", localized: { id: "pim-undo-issue-undone-already" } });

      const second = await send(
        {
          type: "CreateEvent",
          calendar_id: "cal-personal",
          fields: eventFields("Later"),
          recurrence: null,
        },
        "EventSaved",
      );
      vi.setSystemTime(Date.now() + 2 * 3600 * 1000);
      expect(
        await transport.send({
          type: "UndoPimChange",
          change_id: must(second.undo).change_id,
          send_update: null,
        }),
      ).toMatchObject({ code: "not_found", localized: { id: "pim-undo-issue-expired" } });
    } finally {
      vi.useRealTimers();
    }
  });
});
