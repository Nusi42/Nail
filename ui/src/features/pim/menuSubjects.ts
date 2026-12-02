/**
 * What a PIM right-click menu is about (R10, ADR 0264). The menus of
 * events, contacts, tasks and calendars come from `layout.kdl`
 * (`context:calendar.event`, `context:contacts.row`, `context:tasks.row`,
 * `context:calendar-list.calendar`) and open through the app's one context
 * menu host, whose target names the element the menu belongs to
 * (`features/menus` `contextTarget`). Each item element registers the data
 * it shows here (`subjectRef`), so the actions act on exactly that
 * occurrence, contact, task or calendar as it was drawn.
 */
import type { Calendar, ContactSummary, EventInstance, Task } from "../../api/generated";
import type { UiStore } from "../../state/uiStore";
import type { Removal } from "./calendarGroups";
import { contextTarget } from "../menus";

/** The data of an item a PIM menu can be opened on. */
export type PimSubject =
  | { kind: "event"; instance: EventInstance }
  | { kind: "contact"; contact: ContactSummary }
  | { kind: "task"; task: Task }
  | { kind: "calendar"; calendar: Calendar; removal: Removal };

export type PimSubjectKind = PimSubject["kind"];

const subjects = new WeakMap<Element, PimSubject>();

/** A ref callback that registers `subject` as what the element shows. */
export function subjectRef(subject: PimSubject): (element: HTMLElement | null) => void {
  return (element) => {
    if (element !== null) subjects.set(element, subject);
  };
}

/** The item element at or around `element` that registered its data, or `null`. */
export function subjectElement(element: Element | null): HTMLElement | null {
  for (let current = element; current !== null; current = current.parentElement) {
    if (subjects.has(current) && current instanceof HTMLElement) return current;
  }
  return null;
}

/** What `element` (or the item around it) shows, or `null`. */
export function subjectOf(element: Element | null): PimSubject | null {
  const item = subjectElement(element);
  return item === null ? null : (subjects.get(item) ?? null);
}

/**
 * The subject of the open context menu when it is of `kind` (an action's
 * handler reads it synchronously, before the menu closes), else `null`.
 */
export function menuSubject<K extends PimSubjectKind>(
  ui: UiStore,
  kind: K,
): Extract<PimSubject, { kind: K }> | null {
  const subject = subjectOf(contextTarget(ui)?.element ?? null);
  return subject?.kind === kind ? (subject as Extract<PimSubject, { kind: K }>) : null;
}

/** The element of the open context menu (the item it was opened on), or `null`. */
export function menuElement(ui: UiStore): HTMLElement | null {
  return contextTarget(ui)?.element ?? null;
}
