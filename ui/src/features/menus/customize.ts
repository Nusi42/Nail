/**
 * The menu editor's names and state (R10, ADR 0264): the action
 * `menu.customize [menu]` opens the window `menu-editor` on that menu, or
 * on a menu picker without one. Opened from "Customize menus…" in the
 * rail's View menu, the command palette and "Customize this menu…" at the
 * end of a menu opened with Shift+right-click. The window is a tool window
 * (ADR 0239 rule 4): every change is written at once, Undo / Redo step
 * through the layout history (`./MenuEditor.tsx`).
 */
import { useStore } from "zustand";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { ActionHandler } from "../../actions/registry";
import type { JsonValue } from "../../api/generated";
import { useUiStoreApi, type UiStore, UiStoreMap } from "../../state/uiStore";

/** Customizes a menu (argument: its layout name, e.g. `context:message-list.row`). */
export const MENU_CUSTOMIZE_ACTION = "menu.customize";

/** The editor's window kind (`window-menu-editor` is its title). */
export const MENU_EDITOR_KIND = "menu-editor";

/** The label of the entry Shift+right-click appends (`menus-editor.ftl`). */
export const CUSTOMIZE_THIS_LABEL = "@menus-editor.action.customize-this";

/** Which menu the editor shows. */
interface EditorState {
  /** The menu's layout name; `null` = the picker alone. */
  menu: string | null;
  choose: (menu: string | null) => void;
}

const stores = new UiStoreMap<StoreApi<EditorState>>();

/** The editor's state of a UI store (created on first use). */
export function menuEditorStoreFor(ui: UiStore): StoreApi<EditorState> {
  return stores.obtain(ui, () =>
    createStore<EditorState>()((set) => ({
      menu: null,
      choose: (menu) => {
        set({ menu });
      },
    })),
  );
}

export function useMenuEditor<T>(selector: (state: EditorState) => T): T {
  return useStore(menuEditorStoreFor(useUiStoreApi()), selector);
}

/** The menu an invocation names: its first argument when it is a non-empty string. */
export function menuOfArgs(args: readonly JsonValue[]): string | null {
  const [first] = args;
  return typeof first === "string" && first !== "" ? first : null;
}

/** `menu.customize [menu]`: shows the editor on that menu (or the picker). */
export const customizeMenuHandler: ActionHandler = {
  run: (ctx, args) => {
    menuEditorStoreFor(ctx.store).getState().choose(menuOfArgs(args));
    ctx.store.getState().openWindow(MENU_EDITOR_KIND);
  },
};
