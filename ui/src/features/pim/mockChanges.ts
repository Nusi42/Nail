/**
 * The mock core's recorded calendar, contact and task changes (R9, ADR
 * 0259), like the core's `pim_changes`: every create, update, move or
 * delete of events, contacts or tasks records the items it touched with
 * their versions before and after, kept for `PIM_UNDO_SECS`. Undoing writes
 * the previous versions back (or removes what was created), never over a
 * newer version (`changed-since`), and asks first when mail went out with
 * the change (an event with attendees): an update, or a cancellation for a
 * created event.
 *
 * Kept per mock state object (a `WeakMap`), so `PimMockState` stays plain
 * data. `./mock.ts` wraps its answers with `recordPimChange` and answers
 * `UndoPimChange` with `undoPimChange`.
 */
import {
  PIM_UNDO_ISSUE_MESSAGE_IDS,
  PIM_UNDO_SECS,
  type PimChangeId,
  type PimUndoIssue,
  type PimUndoQuestion,
  type Request,
  type Response,
} from "../../api/generated";
import type { PimMockState } from "./mock";

/** The item lists a change can touch. */
export type PimCollection = "events" | "contacts" | "tasks";

/** The writes that record a change, by the list they change. */
export const UNDOABLE_PIM_WRITES: Readonly<Partial<Record<Request["type"], PimCollection>>> = {
  CreateEvent: "events",
  UpdateEvent: "events",
  MoveEvent: "events",
  DeleteEvent: "events",
  CreateContact: "contacts",
  UpdateContact: "contacts",
  MoveContact: "contacts",
  DeleteContacts: "contacts",
  CreateTask: "tasks",
  UpdateTask: "tasks",
  CompleteTask: "tasks",
  MoveTask: "tasks",
  DeleteTask: "tasks",
};

/** The answers that carry a change's undo. */
const SAVED = new Set<Response["type"]>(["EventSaved", "ContactSaved", "TaskSaved", "PimDeleted"]);

interface Item {
  id: string;
}

/** One item a change touched: its version before (`null` = created) and after (`null` = deleted). */
interface Touched {
  id: string;
  before: Item | null;
  after: string | null;
}

interface MockPimChange {
  id: PimChangeId;
  collection: PimCollection;
  items: Touched[];
  /** Mail went out with it (an event with attendees). */
  mailSent: boolean;
  /** It created its item (a cancellation, not an update, takes it back). */
  created: boolean;
  until: number;
  undone: boolean;
}

interface ChangeLog {
  changes: Map<PimChangeId, MockPimChange>;
  next: number;
}

const logs = new WeakMap<PimMockState, ChangeLog>();

function logOf(pim: PimMockState): ChangeLog {
  let log = logs.get(pim);
  if (!log) {
    log = { changes: new Map(), next: 1 };
    logs.set(pim, log);
  }
  return log;
}

/** What a version is, for the "changed since" check: everything but the sync state. */
function digest(item: Item): string {
  return JSON.stringify({ ...item, sync: null });
}

/** The versions of a list before a write (`recordPimChange` compares them). */
export function snapshotOf(items: readonly Item[]): Map<string, Item> {
  return new Map(items.map((item) => [item.id, structuredClone(item)]));
}

function hasAttendees(item: Item | null): boolean {
  const fields = (item as { fields?: { attendees?: unknown[] } } | null)?.fields;
  return (fields?.attendees?.length ?? 0) > 0;
}

/**
 * Records what a successful write changed in `collection` (compared with
 * `before`) and puts its undo on the answer; any other answer passes.
 */
export function recordPimChange(
  pim: PimMockState,
  collection: PimCollection,
  before: ReadonlyMap<string, Item>,
  response: Response,
): Response {
  if (!SAVED.has(response.type)) return response;
  const now: readonly Item[] = pim[collection];
  const items: Touched[] = [];
  const ids = new Set([...before.keys(), ...now.map((item) => item.id)]);
  for (const id of ids) {
    const old = before.get(id) ?? null;
    const current = now.find((item) => item.id === id) ?? null;
    const after = current === null ? null : digest(current);
    if ((old === null ? null : digest(old)) !== after) items.push({ id, before: old, after });
  }
  if (items.length === 0) return response;
  const log = logOf(pim);
  const id = `change-${String(log.next++)}`;
  const until = Date.now() + PIM_UNDO_SECS * 1000;
  const touched = items.flatMap((t) => [t.before, now.find((item) => item.id === t.id) ?? null]);
  log.changes.set(id, {
    id,
    collection,
    items,
    mailSent: collection === "events" && touched.some(hasAttendees),
    created: items.every((t) => t.before === null),
    until,
    undone: false,
  });
  return { ...response, undo: { change_id: id, until: new Date(until).toISOString() } } as Response;
}

/** The undo state of change `id` (the MCP activity log's `ChangeUndo`). */
export function pimChangeUndo(
  pim: PimMockState,
  id: PimChangeId,
): { state: "undoable" | "done" | "expired"; until: string } {
  const change = logOf(pim).changes.get(id);
  if (!change) return { state: "expired", until: new Date(0).toISOString() };
  const until = new Date(change.until).toISOString();
  if (change.undone) return { state: "done", until };
  return { state: change.until < Date.now() ? "expired" : "undoable", until };
}

function refused(issue: PimUndoIssue, code: "not_found" | "conflict", message: string): Response {
  return { type: "Error", code, message, localized: { id: PIM_UNDO_ISSUE_MESSAGE_IDS[issue] } };
}

/** What undoing change `id` will do, or why it cannot. */
export type PimUndoPlan =
  | { refused: Response }
  | { ask: PimUndoQuestion }
  | {
      collection: PimCollection;
      /** The previous versions to write back, and the ids of created items to remove. */
      restore: Item[];
      remove: string[];
      mailSent: boolean;
      /** Marks the change undone (after the caller wrote it back). */
      done: () => void;
    };

/**
 * Plans the undo of change `id` with the user's answer `sendUpdate`
 * (`null` = not asked yet): refused when unknown, expired, undone or
 * changed since; a question when mail went out and nobody answered.
 */
export function planPimUndo(
  pim: PimMockState,
  id: PimChangeId,
  sendUpdate: boolean | null,
): PimUndoPlan {
  const change = logOf(pim).changes.get(id);
  if (!change || change.until < Date.now()) {
    return { refused: refused("expired", "not_found", `change ${id} cannot be undone`) };
  }
  if (change.undone) {
    return { refused: refused("undone-already", "conflict", `change ${id} was undone`) };
  }
  const list: readonly Item[] = pim[change.collection];
  const changed = change.items.some((t) => {
    const current = list.find((item) => item.id === t.id) ?? null;
    return (current === null ? null : digest(current)) !== t.after;
  });
  if (changed) {
    return { refused: refused("changed-since", "conflict", `an item of ${id} changed since`) };
  }
  if (change.mailSent && sendUpdate === null) {
    return { ask: change.created ? "send-cancellation" : "send-update" };
  }
  return {
    collection: change.collection,
    restore: change.items.flatMap((t) => (t.before === null ? [] : [structuredClone(t.before)])),
    remove: change.items.filter((t) => t.before === null).map((t) => t.id),
    mailSent: change.mailSent && sendUpdate === true,
    done: () => {
      change.undone = true;
    },
  };
}
