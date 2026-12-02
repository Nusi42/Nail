/**
 * PIM menus: a menu button for the "+" menus of the calendar list's groups
 * and the contact list's "More" menu (WP164; also the rules' add menus),
 * and the right-click menus of events, contacts, tasks and calendars (R8,
 * ADR 0251; from `layout.kdl` since R10, ADR 0264: `usePimContextMenu`).
 * Menu buttons are the app's one menu popup (`features/menus`
 * `ContextMenu`, local items) opened by the one menu button
 * (`useMenuButton`); right-click menus are the layout's, shown by the app's
 * context menu host. Both have the same look, keyboard model and placement
 * as every other menu.
 *
 * Keyboard: Enter / Space / Down on the button open the menu on its first
 * item (Up: on the last); a right-click, the menu key or Shift+F10 on an
 * item open its menu on the first item; Escape closes and returns to where
 * the menu was opened from.
 */
import type { KeyboardEvent, MouseEvent } from "react";
import { useStore } from "zustand";
import type { StoreApi } from "zustand/vanilla";
import { comboFromEvent } from "../../actions/keys";
import { useLayoutConfig } from "../../layout/LayoutContext";
import { useUiStoreApi } from "../../state/uiStore";
import { Icon } from "../../widgets/Icon";
import { opensContextMenu } from "../../widgets/toolbarModel";
import { type MenuEntry } from "../menus/ContextMenu";
import { useMenuButton } from "../menus/MenuButton";
import { contextMenuName, keyContextOf, menuStoreFor, resolveMenu } from "../menus";
import { literalMenuLabel } from "../menus/sources";
import { Swatch } from "./common";
import { subjectElement, subjectOf, type PimSubject, type PimSubjectKind } from "./menuSubjects";
import { usePimStore, type PimState } from "./store";

/** One entry of a menu. Texts come in localized. */
export type PimMenuEntry =
  | {
      type: "item";
      id: string;
      label: string;
      icon?: string;
      /** A colour square instead of an icon (colour choices). */
      color?: string;
      /** A choice (`menuitemradio`): whether it is the current one. */
      checked?: boolean;
      danger?: boolean;
      onSelect: () => void;
    }
  | { type: "header"; id: string; label: string }
  | { type: "separator"; id: string };

/** The app menu's entries for PIM entries (`geom`: prefix of the colour swatches' geometry ids). */
function menuEntries(entries: readonly PimMenuEntry[], geom: string): MenuEntry[] {
  return entries.map((entry): MenuEntry => {
    if (entry.type === "separator") return { type: "separator" };
    if (entry.type === "header") return { type: "header", label: literalMenuLabel(entry.label) };
    const { color, ...item } = entry;
    if (color === undefined) return item;
    const id = `${geom}-${entry.id}`.replace(/[^a-zA-Z0-9_-]/g, "_");
    return { ...item, start: <Swatch geom={id} color={color} part="context-menu.item.swatch" /> };
  });
}

export interface PimMenuProps {
  /** Accessible name of the button (and the menu). */
  label: string;
  /** Lucide icon of the button. */
  icon: string;
  entries: readonly PimMenuEntry[];
  /** `data-field` of the button (tests, theme rules). */
  field?: string;
  /** Part of the button (default `pim.menu-button`). */
  part?: string;
  /** Show `label` beside the icon (`<part>.label`) instead of only as the name and hover text. */
  showLabel?: boolean;
}

export function PimMenu({
  label,
  icon,
  entries,
  field,
  part = "pim.menu-button",
  showLabel = false,
}: PimMenuProps) {
  // Below the button, its left edge at the button's.
  const { buttonProps, menu } = useMenuButton(
    (button) => {
      const rect = button.getBoundingClientRect();
      return { x: rect.left, y: rect.bottom };
    },
    "ArrowDown",
    "ArrowUp",
  );
  return (
    <>
      <button
        {...buttonProps}
        type="button"
        data-part={part}
        data-field={field}
        aria-label={showLabel ? undefined : label}
        title={showLabel ? undefined : label}
      >
        <Icon name={icon} part={`${part}.icon`} />
        {showLabel && <span data-part={`${part}.label`}>{label}</span>}
      </button>
      {menu(menuEntries(entries, `pim-menu-${field ?? part}`), label)}
    </>
  );
}

/** What a list or an item with right-click menus wires up (`usePimContextMenu`). */
export interface PimContextMenu {
  /** For `onContextMenu`: a right-click (or the menu key) opens the menu. */
  onContextMenu: (event: MouseEvent<HTMLElement>) => void;
  /** For `onKeyDown`: Shift+F10 (the layout's `menu.context` keys) opens it; `true` = handled. */
  onKeyDown: (event: KeyboardEvent<HTMLElement>) => boolean;
  /**
   * Opens the menu of the item around `element` under it (a "…" button;
   * `keyboard`: activated with Enter / Space, the first item gets the focus).
   */
  openBelow: (element: HTMLElement, keyboard: boolean) => boolean;
}

/** The context-menu part (`context:<part>` in `layout.kdl`) of each PIM item (R10, ADR 0264). */
export const PIM_MENU_PARTS: Readonly<Record<PimSubjectKind, string>> = {
  event: "calendar.event",
  contact: "contacts.row",
  task: "tasks.row",
  calendar: "calendar-list.calendar",
};

/** Makes the item a menu opens on the current one, as a click would (actions read the selection too). */
function selectSubject(pim: StoreApi<PimState>, subject: PimSubject): void {
  const state = pim.getState();
  switch (subject.kind) {
    case "event":
      state.select({
        eventId: subject.instance.event_id,
        recurrenceId: subject.instance.recurrence_id,
      });
      break;
    case "contact":
      // A contact outside the selection becomes the selection; inside, the selection stays.
      if (!state.selectedContacts.includes(subject.contact.id)) {
        state.setSelectedContacts([subject.contact.id]);
        state.showContact(subject.contact.id);
      }
      break;
    case "task":
      state.showTask(subject.task.id);
      break;
    case "calendar":
      break;
  }
}

/**
 * Right-click menus for PIM items (R8, ADR 0251; from `layout.kdl` since
 * R10, ADR 0264): events, contacts, tasks and the calendar list's
 * calendars. The item under the pointer (or the focus) is the one whose
 * element registered its data (`subjectRef`); its part's layout menu opens
 * through the app's one context menu host (`features/menus`), with the
 * item as the menu's target, so the plug-in slot and every layout rule
 * apply. The handler takes the event before the app's own `contextmenu`
 * handler (ADR 0184), opens at the pointer — or under the item from the
 * keyboard — on its first item, and gives the focus back when it closes.
 */
export function usePimContextMenu(): PimContextMenu {
  const layout = useLayoutConfig();
  const ui = useUiStoreApi();
  const pim = usePimStore();

  const show = (
    from: EventTarget,
    point: { x: number; y: number } | null,
    keyboard: boolean,
  ): boolean => {
    const element = from instanceof Element ? subjectElement(from) : null;
    const subject = subjectOf(element);
    if (element === null || subject === null) return false;
    const part = PIM_MENU_PARTS[subject.kind];
    const menu = resolveMenu(layout, contextMenuName(part), keyContextOf(part));
    if (!menu) return false;
    selectSubject(pim, subject);
    const rect = element.getBoundingClientRect();
    const active = element.ownerDocument.activeElement;
    const focused = active instanceof HTMLElement && active !== element.ownerDocument.body;
    // By keyboard: back to what had focus; by pointer: the item when it takes the focus.
    const focusable = element.hasAttribute("tabindex") || element.tabIndex >= 0;
    const returnFocus = keyboard && focused ? active : focusable ? element : null;
    menuStoreFor(ui)
      .getState()
      .show({
        menu,
        target: {
          part,
          element,
          messageId: null,
          threadId: null,
          folderId: null,
          accountId: null,
          attachment: null,
          child: false,
          card: false,
        },
        x: Math.round(point?.x ?? rect.left),
        y: Math.round(point?.y ?? rect.bottom),
        returnFocus,
        keyboard,
      });
    return true;
  };

  const onContextMenu = (event: MouseEvent<HTMLElement>) => {
    if (event.defaultPrevented) return;
    // A keyboard-invoked event (the menu key) has no pointer position.
    const keyboard = event.clientX === 0 && event.clientY === 0 && event.button !== 2;
    const point = keyboard ? null : { x: event.clientX, y: event.clientY };
    if (show(event.target, point, keyboard)) event.preventDefault();
  };
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (!opensContextMenu(layout, comboFromEvent(event))) return false;
    if (!show(event.target, null, true)) return false;
    event.preventDefault();
    event.stopPropagation();
    return true;
  };
  const openBelow = (element: HTMLElement, keyboard: boolean) => {
    const rect = element.getBoundingClientRect();
    return show(element, { x: rect.left, y: rect.bottom }, keyboard);
  };
  return { onContextMenu, onKeyDown, openBelow };
}

/** Whether the open context menu was opened on `element` (a "…" button's `aria-expanded`). */
export function useMenuOpenOn(element: HTMLElement | null): boolean {
  const ui = useUiStoreApi();
  return useStore(
    menuStoreFor(ui),
    (s) => element !== null && s.open !== null && s.open.target.element === element,
  );
}
