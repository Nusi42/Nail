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
 * - R10 (ADR 0264): `slot "plugins"` is filled with the enabled plug-ins'
 *   commands for the menu (`./pluginSlot.ts`), `hide` leaves out matching
 *   entries; `menu.customize [menu]` opens the menu editor
 *   (`./MenuEditor.tsx`, window `menu-editor`), also from "Customize this
 *   menu…" at the end of a menu opened with Shift+right-click.
 *
 * Only WP54 edits the files in this directory (plus
 * `locales/{en,de}/menus.ftl`). The central registry (`../registry.ts`)
 * merges these exports into the app; see `../README.md`.
 */
import type { ActionInfo } from "../../actions/palette";
import type { Feature } from "../types";
import { ContextMenuHost } from "./ContextMenuHost";
import { MENU_CUSTOMIZE_ACTION, MENU_EDITOR_KIND } from "./customize";
import { MenuEditor } from "./MenuEditor";
import { editActions } from "./editing";
import { r10MenuActions } from "./r10";
import { openContextMenu } from "./store";

/** Layout widget kinds → components. */
export const widgets: Feature["widgets"] = {};

/** Action ids → handlers. */
export const actions: Feature["actions"] = {
  // R10 (ADR 0264): `menu.customize`.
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

/** Command-palette descriptions. */
export const actionInfo: Readonly<Record<string, ActionInfo>> = {
  [MENU_CUSTOMIZE_ACTION]: {
    title: "menus-editor-action-customize",
    keywords: "menus-editor-action-keywords",
  },
};

/** Dialogs by name: the menu editor. */
export const dialogs: NonNullable<Feature["dialogs"]> = {
  [MENU_EDITOR_KIND]: MenuEditor,
};

/** The menu editor is a tool window (ADR 0239 rule 4): non-modal, one at a time. */
export const windows: NonNullable<Feature["windows"]> = {
  [MENU_EDITOR_KIND]: {
    modal: false,
    size: { width: 560, height: 640 },
    min_size: { width: 380, height: 360 },
    instances: "single",
    pop_out: false,
  },
};

export { contextMenuName, keyContextOf, resolveMenu } from "./resolve";
export { contextTarget, menuStoreFor, openContextMenu, openTargetMenu } from "./store";
export { elementTarget, menuLinkUrl } from "./targets";
export type { ContextTarget } from "./targets";
export { ariaShortcut, chordText, keyLabel, useKeyLabel } from "./keyLabels";
export {
  literalMenuLabel,
  menuLabelText,
  menuSourceFor,
  MenuSourcesContext,
  type MenuSource,
  type MenuSourceRegistry,
} from "./sources";
export { MENU_CUSTOMIZE_ACTION, MENU_EDITOR_KIND } from "./customize";
