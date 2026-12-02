/**
 * The menu editor's action of R10 (ADR 0264), registered disabled until the
 * menu infrastructure package implements it (`../../actions/pending.ts`):
 * `menu.customize` (argument: the menu name). Label and icon:
 * `defaults/layout.kdl` (`@menus-editor.action.customize`,
 * `locales/en/menus-editor.ftl`).
 */
import { pendingActions } from "../../actions/pending";

/** The action ids (`defaults/layout.kdl` `actions`). */
export const R10_MENU_ACTIONS = ["menu.customize"] as const;

/** Disabled handlers of {@link R10_MENU_ACTIONS}. */
export const r10MenuActions = pendingActions(R10_MENU_ACTIONS);
