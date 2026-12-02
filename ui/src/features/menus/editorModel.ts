/**
 * The menu editor's model (R10, ADR 0264). The editor reads the menu as
 * the core merged it (`ResolvedLayout.menus[name]`): the default menu with
 * the user's moves applied and their `hide` entries appended, so hidden
 * items are still there (shown unchecked). Every change is one
 * `customize-menu` patch naming the whole wish — every action item in the
 * wished order, depth first, with its group (how many separators,
 * headings, slots and submenu bounds stand before it: Move up on the first
 * item of a group moves it into the group before), and every entry to
 * hide — from which the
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

/**
 * One entry of a menu in the editor's order (`nail_api::menus::MenuToken`):
 * an action item, or a fixed entry customizing never moves — a separator,
 * a heading, a slot, or the start or the end of a submenu.
 */
export type MenuToken = { kind: "item"; ref: MenuItemRef } | { kind: "fixed" };

const FIXED_ENTRY: MenuToken = { kind: "fixed" };

/** The entries of a menu in order, depth first, without its `hide` entries. */
export function menuTokens(items: readonly MenuItem[]): MenuToken[] {
  const out: MenuToken[] = [];
  const walk = (list: readonly MenuItem[]) => {
    for (const item of list) {
      switch (item.type) {
        case "action":
          out.push({ kind: "item", ref: { action: item.action, args: item.args } });
          break;
        case "separator":
        case "header":
        case "slot":
          out.push(FIXED_ENTRY);
          break;
        case "submenu":
          out.push(FIXED_ENTRY);
          walk(item.items);
          out.push(FIXED_ENTRY);
          break;
        case "hide":
          break;
      }
    }
  };
  walk(items);
  return out;
}

/**
 * What a `customize-menu` patch says of the order: the action items in
 * order and, for each, how many fixed entries stand before it (its group
 * or submenu).
 */
export interface MenuWish {
  order: MenuItemRef[];
  fixedBefore: number[];
}

/** The wish `tokens` stand for. */
export function wishOf(tokens: readonly MenuToken[]): MenuWish {
  const wish: MenuWish = { order: [], fixedBefore: [] };
  let fixed = 0;
  for (const token of tokens) {
    if (token.kind === "fixed") {
      fixed++;
    } else {
      wish.order.push(token.ref);
      wish.fixedBefore.push(fixed);
    }
  }
  return wish;
}

/** `nail_api::menus::menu_fixed_before`: each action item's group. */
export function menuFixedBefore(items: readonly MenuItem[]): number[] {
  return wishOf(menuTokens(items)).fixedBefore;
}

/** Where the `index`-th action item stands in `tokens` (-1: nowhere). */
function tokenOf(tokens: readonly MenuToken[], index: number): number {
  let seen = -1;
  return tokens.findIndex((t) => t.kind === "item" && ++seen === index);
}

/**
 * Move up (`step` -1) or down (1): the `index`-th action item swaps places
 * with the entry next to it — another item, or a fixed entry it passes, so
 * the first item of a group moves up into the group before and the last
 * one down into the group after (or into and out of a submenu). `null` at
 * either end of the menu.
 */
export function steppedItem(
  tokens: readonly MenuToken[],
  index: number,
  step: -1 | 1,
): MenuToken[] | null {
  const at = tokenOf(tokens, index);
  const to = at + step;
  if (at < 0 || to < 0 || to >= tokens.length) return null;
  const next = [...tokens];
  [next[at], next[to]] = [tokens[to] ?? FIXED_ENTRY, tokens[at] ?? FIXED_ENTRY];
  return next;
}

/**
 * A drop: the `from`-th action item put directly before or after the
 * `onto`-th one, so it joins that item's group.
 */
export function droppedItem(
  tokens: readonly MenuToken[],
  from: number,
  onto: number,
  before: boolean,
): MenuToken[] {
  const at = tokenOf(tokens, from);
  const target = tokens[tokenOf(tokens, onto)];
  const moved = tokens[at];
  if (at < 0 || from === onto || target === undefined || moved === undefined) return [...tokens];
  const next = tokens.filter((_, i) => i !== at);
  const place = next.indexOf(target);
  next.splice(before ? place : place + 1, 0, moved);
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

/** The patch writing the wish: its order and groups, and `hide`, for `menu`. */
export function customizePatch(
  menu: string,
  wish: MenuWish,
  hide: readonly MenuItemRef[],
): LayoutPatch {
  return {
    op: "customize-menu",
    menu,
    order: [...wish.order],
    fixed_before: [...wish.fixedBefore],
    hide: [...hide],
  };
}

/** The patch of "Reset to default". */
export function resetPatch(menu: string): LayoutPatch {
  return { op: "reset-menu", menu };
}
