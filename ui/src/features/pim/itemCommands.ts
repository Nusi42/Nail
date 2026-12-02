/**
 * The commands on one event, contact, task or calendar that both the PIM
 * views (clicks, keys, buttons) and the right-click menus' actions run
 * (R10, ADR 0264: `./r10.ts`), so each exists once.
 */
import type {
  Calendar,
  CalendarEvent,
  EventFields,
  EventInstance,
  Task,
  TaskFields,
} from "../../api/generated";
import type { ChangeContext } from "./changes";
import { occurrenceFields } from "./EventPopover";
import {
  CALENDAR_SETTINGS_DIALOG,
  CONTACT_DIALOG,
  EVENT_DIALOG,
  REMOVE_CALENDAR_DIALOG,
  TASK_DIALOG,
} from "./names";
import { openNewEvent } from "./newEvent";
import { pimWrite } from "./queries";
import { dateString, pimTimeIn, todayIn } from "./time";

type Context = Pick<ChangeContext, "store" | "pim">;

/** Opens the event editor on an occurrence. */
export function openInstance(ctx: Context, instance: EventInstance): void {
  const pim = ctx.pim.getState();
  pim.select({ eventId: instance.event_id, recurrenceId: instance.recurrence_id });
  pim.editEvent({
    mode: "edit",
    eventId: instance.event_id,
    recurrenceId: instance.recurrence_id,
    start: instance.start,
    end: instance.end,
  });
  ctx.store.getState().openWindow(EVENT_DIALOG);
}

/**
 * The fields of a copy of an occurrence (R10 `event.duplicate`): the same
 * content at the same time, as a single event of its own — without the
 * organizer and the attendees, so saving the copy never invites anyone.
 */
export function duplicateFields(event: CalendarEvent, instance: EventInstance): EventFields {
  return {
    ...occurrenceFields(event, instance),
    start: instance.start,
    end: instance.end,
    organizer: null,
    attendees: [],
  };
}

/** Opens the editor on a new event holding a copy of `instance` (saved only when the user saves). */
export function openDuplicate(
  ctx: Context,
  event: CalendarEvent,
  instance: EventInstance,
  calendar: Calendar | null,
  tz: string,
): void {
  const calendarId = calendar !== null && !calendar.read_only ? calendar.id : null;
  openNewEvent(ctx, todayIn(tz), null, tz, calendarId, duplicateFields(event, instance));
}

/** Opens the contact editor on a contact. */
export function editContact(ctx: Context, contactId: string): void {
  ctx.pim.getState().editContact({ mode: "edit", contactId });
  ctx.store.getState().openWindow(CONTACT_DIALOG);
}

/** Shows a contact on the card, alone in the selection. */
export function showContact(ctx: Context, contactId: string): void {
  const pim = ctx.pim.getState();
  pim.setSelectedContacts([contactId]);
  pim.showContact(contactId);
}

/** Opens the task editor on a task. */
export function editTask(ctx: Context, task: Task): void {
  ctx.pim.getState().showTask(task.id);
  ctx.pim.getState().editTask({ mode: "edit", taskId: task.id });
  ctx.store.getState().openWindow(TASK_DIALOG);
}

/** Marks a task done (`completed`) or not done again. */
export function completeTask(ctx: ChangeContext, task: Task, completed: boolean) {
  return pimWrite(ctx, { type: "CompleteTask", task_id: task.id, completed }, "TaskSaved");
}

/** Deletes a task with its subtasks (the undo notice offers it back, R9). */
export function deleteTask(ctx: ChangeContext, task: Task) {
  return pimWrite(ctx, { type: "DeleteTask", task_id: task.id, with_subtasks: true }, "PimDeleted");
}

/**
 * A task's fields due on `today` (`YYYY-MM-DD`, a date without a time); a
 * start after that day goes, so the task stays valid.
 */
export function dueOn(fields: TaskFields, today: string, tz: string): TaskFields {
  const startDay = fields.start === null ? null : dateString(pimTimeIn(fields.start, tz));
  return {
    ...fields,
    due: { type: "date", date: today },
    start: startDay !== null && startDay > today ? null : fields.start,
  };
}

/** Makes a task due today (R10 `task.due-today`). */
export function dueToday(ctx: ChangeContext, task: Task, tz: string) {
  return pimWrite(
    ctx,
    {
      type: "UpdateTask",
      task_id: task.id,
      fields: dueOn(task.fields, dateString(todayIn(tz)), tz),
      recurrence: task.recurrence,
    },
    "TaskSaved",
  );
}

/** Opens a calendar's settings dialog. */
export function editCalendarSettings(ctx: Context, calendar: Calendar): void {
  ctx.pim.getState().editCalendar(calendar.id);
  ctx.store.getState().openWindow(CALENDAR_SETTINGS_DIALOG);
}

/** Asks before removing (or unsubscribing from) a calendar. */
export function askRemoveCalendar(ctx: Context, calendar: Calendar): void {
  ctx.pim.getState().setRemoveCalendar(calendar.id);
  ctx.store.getState().openWindow(REMOVE_CALENDAR_DIALOG);
}

/** Saves a calendar's settings (shown, colour). */
export function saveCalendar(
  ctx: ChangeContext,
  calendar: Calendar,
  settings: Calendar["settings"],
) {
  return pimWrite(
    ctx,
    { type: "UpdateCalendar", calendar_id: calendar.id, settings },
    "CalendarSaved",
  );
}
