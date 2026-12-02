/**
 * The calendar, contacts and tasks menus' actions of R10 (ADR 0264),
 * registered disabled until the PIM menus package implements them
 * (`../../actions/pending.ts`). Labels and icons: `defaults/layout.kdl`
 * (`@pim-menus.action.…`, `locales/en/pim-menus.ftl`).
 */
import { pendingActions } from "../../actions/pending";

/** The action ids (`defaults/layout.kdl` `actions`). */
export const R10_PIM_ACTIONS = [
  "event.open",
  "event.edit",
  "event.duplicate",
  "event.delete",
  "contact.open",
  "contact.edit",
  "contact.compose",
  "contact.export",
  "contact.delete",
  "task.edit",
  "task.complete",
  "task.due-today",
  "task.delete",
] as const;

/** Disabled handlers of {@link R10_PIM_ACTIONS}. */
export const r10PimActions = pendingActions(R10_PIM_ACTIONS);
