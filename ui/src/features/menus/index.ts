/**
 * Feature slot of M2c WP54 for right-click context menus rendered from
 * `layout.kdl` (`menu "context:<part>" { … }`; contract ADR 0043). The
 * model is `ResolvedMenu` / `ResolvedMenuEntry`; `./resolve.ts` resolves a
 * layout menu like `nail_api::menus::resolve_menu`.
 *
 * - `ContextMenuHost` (an effect) opens the menu of the part under a
 *   right-click and renders it (`ContextMenu`, keyboard accessible).
 * - `menu.context` opens the menu of the focused element; the default
 *   layout binds it to Shift+F10 and the menu key.
 * - Actions run with the menu's target as context (`contextTarget`): a
 *   message row is selected first, a folder's menu names the folder.
 * - ADR 0184: a right-click never shows the browser's menu — Nail's menu
 *   of the place, or nothing; text fields, editors, selectable text and
 *   mail documents get the text menu (`./editing.ts`).
 * - R2 (ADR 0222, 0226): an item whose action has a menu source
 *   (`./sources.ts`, `Feature.menuSources`) is a hover / arrow-key submenu
 *   of the source's entries; the app provides the sources as
 *   `MenuSourcesContext`. Labels that are user data go through
 *   `literalMenuLabel`.
 *
 * Only WP54 edits the files in this directory (plus
 * `locales/{en,de}/menus.ftl`). The central registry (`../registry.ts`)
 * merges these exports into the app; see `../README.md`.
 */
import type { Feature } from "../types";
import { ContextMenuHost } from "./ContextMenuHost";
import { editActions } from "./editing";
import { openContextMenu } from "./store";

/** Layout widget kinds → components. */
export const widgets: Feature["widgets"] = {};

/** Action ids → handlers. */
export const actions: Feature["actions"] = {
  // R10 (ADR 0264): disabled until the package implements them.
  ...r10MenuActions,
  /** Opens the context menu of the focused element (Shift+F10, menu key). */
  "menu.context": {
    run: (ctx) => {
      const focused = document.activeElement;
      openContextMenu(ctx.store, ctx.layout, focused, { point: null });
    },
  },
  // ADR 0184: Cut / Copy / Paste / Select all of the text menu.
  ...editActions,
};

/** Background components. */
export const effects: NonNullable<Feature["effects"]> = [ContextMenuHost];

export { contextMenuName, keyContextOf, resolveMenu } from "./resolve";
export { contextTarget, menuStoreFor, openContextMenu } from "./store";
export type { ContextTarget } from "./targets";
export { ariaShortcut, chordText, keyLabel } from "./keyLabels";
export {
  literalMenuLabel,
  menuLabelText,
  menuSourceFor,
  MenuSourcesContext,
  type MenuSource,
  type MenuSourceRegistry,
} from "./sources";
import { r10MenuActions } from "./r10";
