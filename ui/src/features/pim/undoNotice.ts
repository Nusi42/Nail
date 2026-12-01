/**
 * The Undo notice of the user's own calendar, contact and task changes (R9,
 * ADR 0259): a write whose answer names its change (`EventSaved`,
 * `ContactSaved`, `TaskSaved`, `PimDeleted` with `undo`) offers Undo in the
 * app's undo notice (`../undo`), like a mail action: "Event deleted.",
 * Undo. `pimWrite` (`./queries.ts`) calls it for every write; what the
 * change was comes from the request.
 */
import type { LocalizedMessage, PimUndo, Request, Response } from "../../api/generated";
import type { UiStore } from "../../state/uiStore";
import { offerUndo } from "../undo/store";

/** What a change did (`data-action` of the notice; text `pim-undo-<what>`). */
export type PimChangeWhat =
  | "event-created"
  | "event-changed"
  | "event-deleted"
  | "contact-created"
  | "contact-changed"
  | "contacts-deleted"
  | "task-created"
  | "task-changed"
  | "task-completed"
  | "task-reopened"
  | "task-deleted"
  | "saved"
  | "deleted";

/** Every value of {@link PimChangeWhat} (the catalog coverage test). */
export const PIM_CHANGE_WHATS: readonly PimChangeWhat[] = [
  "event-created",
  "event-changed",
  "event-deleted",
  "contact-created",
  "contact-changed",
  "contacts-deleted",
  "task-created",
  "task-changed",
  "task-completed",
  "task-reopened",
  "task-deleted",
  "saved",
  "deleted",
];

const BY_REQUEST: Readonly<Partial<Record<Request["type"], PimChangeWhat>>> = {
  CreateEvent: "event-created",
  UpdateEvent: "event-changed",
  MoveEvent: "event-changed",
  DeleteEvent: "event-deleted",
  CreateContact: "contact-created",
  UpdateContact: "contact-changed",
  MoveContact: "contact-changed",
  UnlinkContact: "contact-changed",
  MergeContacts: "contact-changed",
  DeleteContacts: "contacts-deleted",
  CreateTask: "task-created",
  TaskFromMessage: "task-created",
  UpdateTask: "task-changed",
  MoveTask: "task-changed",
  DeleteTask: "task-deleted",
};

/** What `request` changed (answered with `response`). */
export function changeWhat(request: Request, response: Response): PimChangeWhat {
  if (request.type === "CompleteTask")
    return request.completed ? "task-completed" : "task-reopened";
  return BY_REQUEST[request.type] ?? (response.type === "PimDeleted" ? "deleted" : "saved");
}

/** The notice's text of a change. */
export function changeText(request: Request, response: Response): LocalizedMessage {
  const what = changeWhat(request, response);
  return {
    id: `pim-undo-${what}`,
    args: request.type === "DeleteContacts" ? { count: request.contact_ids.length } : {},
  };
}

/** The undo a write's answer names, if any. */
export function undoOfResponse(response: Response): PimUndo | undefined {
  switch (response.type) {
    case "EventSaved":
    case "ContactSaved":
    case "TaskSaved":
    case "PimDeleted":
      return response.undo;
    default:
      return undefined;
  }
}

/** Offers Undo for the user's write `request` when its answer names a change. */
export function offerPimUndo(store: UiStore, request: Request, response: Response): void {
  const undo = undoOfResponse(response);
  if (undo === undefined) return;
  offerUndo(store, {
    source: "pim",
    text: changeText(request, response),
    handle: { kind: "pim", change_id: undo.change_id },
    until: undo.until,
    action: changeWhat(request, response),
  });
}
