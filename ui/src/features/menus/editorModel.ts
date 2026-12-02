/**
 * The menu editor's model (R10, ADR 0264). The editor reads the menu as
 * the core merged it (`ResolvedLayout.menus[name]`): the default menu with
 * the user's moves applied and their `hide` entries appended, so hidden
 * items are still there (shown unchecked). Every change is one
 * `customize-menu` patch naming the whole wish — every action item in the
 * wished order, depth first, and every entry to hide — from which the
 * core writes only the differences to the default menu (a sparse override,
 * so later changes of the default still arrive); "Reset to default" is
 * `reset-menu`.
 *
 * Plug-in entries (`slot "plugins"`) can be hidden, not moved: they come
 * and go with their plug-ins and always sit in the slot.
 */
import type { JsonValue, LayoutPatch, MenuItem, MenuItemRef } from "../../api/generated";
import { sameJson } from "../../text/json";
import { collectHidden, menuItemRefMatches } from "./resolve";

/** One row of the editor, in the menu's order (depth first). */
export type EditorRow =
  | {
      kind: "item";
      /** The item's position among the menu's action items (what moves). */
      index: number;
      ref: MenuItemRef;
      /** The item's own label (else the action's). */
      label: string | null;
      icon: string | null;
      depth: number;
      hidden: boolean;
    }
  | { kind: "separator"; depth: number }
  | { kind: "header"; label: string; depth: number }
  | { kind: "submenu"; label: string; depth: number }
  | { kind: "slot"; name: string; depth: number };

/** A stable key of an item reference (rows, focus). */
export function refKey(ref: MenuItemRef): string {
  return JSON.stringify([ref.action, ref.args]);
}

/** Whether one of `hidden` hides an item of `action` with `args`. */
export function isHidden(
  hidden: readonly MenuItemRef[],
  action: string,
  args: readonly JsonValue[],
): boolean {
  return hidden.some((h) => menuItemRefMatches(h, action, args));
}

/** The editor's rows of a merged menu (without its `hide` entries). */
export function editorRows(items: readonly MenuItem[]): EditorRow[] {
  const hidden = collectHidden(items);
  const rows: EditorRow[] = [];
  let index = 0;
  const walk = (list: readonly MenuItem[], depth: number) => {
    for (const item of list) {
      switch (item.type) {
        case "action":
          rows.push({
            kind: "item",
            index: index++,
            ref: { action: item.action, args: item.args },
            label: item.label,
            icon: item.icon,
            depth,
            hidden: isHidden(hidden, item.action, item.args),
          });
          break;
        case "separator":
          rows.push({ kind: "separator", depth });
          break;
        case "header":
          rows.push({ kind: "header", label: item.label, depth });
          break;
        case "slot":
          rows.push({ kind: "slot", name: item.name, depth });
          break;
        case "submenu":
          rows.push({ kind: "submenu", label: item.label, depth });
          walk(item.items, depth + 1);
          break;
        case "hide":
          break;
      }
    }
  };
  walk(items, 0);
  return rows;
}

/** The menu's action items in order, depth first (the patch's `order`). */
export function itemOrder(rows: readonly EditorRow[]): MenuItemRef[] {
  return rows.flatMap((row) => (row.kind === "item" ? [row.ref] : []));
}

/** `order` with the item at `from` moved to `to` (both clamped; a copy). */
export function moveRef(order: readonly MenuItemRef[], from: number, to: number): MenuItemRef[] {
  const next = [...order];
  if (from < 0 || from >= next.length) return next;
  const [moved] = next.splice(from, 1);
  if (moved === undefined) return next;
  next.splice(Math.max(0, Math.min(to, next.length)), 0, moved);
  return next;
}

/**
 * The hide list after showing (`shown: true`) or hiding an entry: showing
 * drops every reference that hides it, hiding adds its own reference.
 */
export function toggledHide(
  hidden: readonly MenuItemRef[],
  ref: MenuItemRef,
  shown: boolean,
): MenuItemRef[] {
  if (shown) return hidden.filter((h) => !menuItemRefMatches(h, ref.action, ref.args));
  if (hidden.some((h) => h.action === ref.action && sameJson(h.args, ref.args))) return [...hidden];
  return [...hidden, { action: ref.action, args: [...ref.args] }];
}

/** The patch writing the wish: `order` and `hide` for `menu`. */
export function customizePatch(
  menu: string,
  order: readonly MenuItemRef[],
  hide: readonly MenuItemRef[],
): LayoutPatch {
  return { op: "customize-menu", menu, order: [...order], hide: [...hide] };
}

/** The patch of "Reset to default". */
export function resetPatch(menu: string): LayoutPatch {
  return { op: "reset-menu", menu };
}
