/**
 * The menu editor's names of the layout's menus (R10): `context:<part>`
 * → `menus-editor-menu-<part>` (dots as dashes) for every part with a
 * context menu and the menus their widgets open themselves; any other menu
 * shows its layout name.
 */
import { ACCOUNT_BUTTON_PART } from "../shell/accountMenu";
import { CONTEXT_MENU_PARTS, CONTEXT_MENU_PREFIX } from "./resolve";

/** Parts whose widgets open their own layout menu (not in `CONTEXT_MENU_PARTS`). */
export const WIDGET_MENU_PARTS = ["toolbar", ACCOUNT_BUTTON_PART] as const;

/** Every part with a title. */
export const TITLED_MENU_PARTS: readonly string[] = [
  ...Object.keys(CONTEXT_MENU_PARTS),
  ...WIDGET_MENU_PARTS,
];

/** The Fluent id of a part's menu title. */
export function partTitleId(part: string): string {
  return `menus-editor-menu-${part.replaceAll(".", "-")}`;
}

/** The Fluent id of a menu's title, `null` when Nail has none. */
export function menuTitleId(menu: string): string | null {
  if (!menu.startsWith(CONTEXT_MENU_PREFIX)) return null;
  const part = menu.slice(CONTEXT_MENU_PREFIX.length);
  return TITLED_MENU_PARTS.includes(part) ? partTitleId(part) : null;
}
