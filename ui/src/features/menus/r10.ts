/**
 * The menu editor's action of R10 (ADR 0264): `menu.customize` (argument:
 * the menu name). Label and icon: `defaults/layout.kdl`
 * (`@menus-editor.action.customize`, `locales/en/menus-editor.ftl`); the
 * handler: `./customize.ts`.
 */
import type { ActionHandler } from "../../actions/registry";
import { customizeMenuHandler, MENU_CUSTOMIZE_ACTION } from "./customize";

/** The action ids (`defaults/layout.kdl` `actions`). */
export const R10_MENU_ACTIONS = [MENU_CUSTOMIZE_ACTION] as const;

/** The handlers of {@link R10_MENU_ACTIONS}. */
export const r10MenuActions: Record<(typeof R10_MENU_ACTIONS)[number], ActionHandler> = {
  [MENU_CUSTOMIZE_ACTION]: customizeMenuHandler,
};
