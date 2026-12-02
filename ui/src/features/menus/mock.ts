/**
 * The mock core's menu editor patches (R10, ADR 0264): `customize-menu`
 * and `reset-menu` of `UpdateLayout`, routed here by the customization
 * mock. Like the core, a customized menu is the default menu with the
 * wished order and `hide` entries appended (the hidden items stay, so the
 * editor shows them unchecked; resolving leaves them out); a reset brings
 * the default menu back. The core writes the differences as a sparse
 * override (`menu "<name>" extends="default" { hide …; move … }`); the
 * mock keeps only the merged result.
 */
import type { LayoutPatch, MenuItem, MenuItemRef, ResolvedLayout } from "../../api/generated";
import { menuItemRefMatches } from "./resolve";

/** The menu editor's patches. */
export type MenuEditPatch = Extract<LayoutPatch, { op: "customize-menu" | "reset-menu" }>;

export function isMenuEditPatch(patch: LayoutPatch): patch is MenuEditPatch {
  return patch.op === "customize-menu" || patch.op === "reset-menu";
}

const isItem = (item: MenuItem, ref: MenuItemRef) =>
  item.type === "action" && menuItemRefMatches(ref, item.action, item.args);

/** Takes the first item `ref` matches out of `items` (depth first). */
function take(items: MenuItem[], ref: MenuItemRef): MenuItem | null {
  const at = items.findIndex((item) => isItem(item, ref));
  if (at >= 0) return items.splice(at, 1)[0] ?? null;
  for (const item of items) {
    if (item.type === "submenu") {
      const found = take(item.items, ref);
      if (found) return found;
    }
  }
  return null;
}

/** Puts `moved` directly after the first item `anchor` matches; `false` when there is none. */
function insertAfter(items: MenuItem[], anchor: MenuItemRef, moved: MenuItem): boolean {
  const at = items.findIndex((item) => isItem(item, anchor));
  if (at >= 0) {
    items.splice(at + 1, 0, moved);
    return true;
  }
  return items.some((item) => item.type === "submenu" && insertAfter(item.items, anchor, moved));
}

/** Whether `items` (or a submenu) holds an item `ref` matches. */
function holds(items: readonly MenuItem[], ref: MenuItemRef): boolean {
  return items.some(
    (item) => isItem(item, ref) || (item.type === "submenu" && holds(item.items, ref)),
  );
}

/** The refs of the action items of `items`, depth first. */
function actionRefs(items: readonly MenuItem[]): MenuItemRef[] {
  return items.flatMap((item): MenuItemRef[] =>
    item.type === "action"
      ? [{ action: item.action, args: item.args }]
      : item.type === "submenu"
        ? actionRefs(item.items)
        : [],
  );
}

/** Puts `moved` directly before the first item `anchor` matches; `false` when there is none. */
function insertBefore(items: MenuItem[], anchor: MenuItemRef, moved: MenuItem): boolean {
  const at = items.findIndex((item) => isItem(item, anchor));
  if (at >= 0) {
    items.splice(at, 0, moved);
    return true;
  }
  return items.some((item) => item.type === "submenu" && insertBefore(item.items, anchor, moved));
}

/**
 * The default menu `base` in the wished `order` (the first listed item
 * where the earliest listed one stands in the default, each further one
 * after the one listed before it; unknown items are skipped) with `hide`
 * entries for `hide` appended.
 */
export function customizedMenu(
  base: readonly MenuItem[],
  order: readonly MenuItemRef[],
  hide: readonly MenuItemRef[],
): MenuItem[] {
  const items = structuredClone(base) as MenuItem[];
  const listed = order.filter((ref) => holds(items, ref));
  const [first] = listed;
  const earliest = actionRefs(items).find((r) =>
    listed.some((ref) => isItem({ type: "action", ...r, label: null, icon: null }, ref)),
  );
  if (first && earliest && !menuItemRefMatches(first, earliest.action, earliest.args)) {
    const moved = take(items, first);
    if (moved) insertBefore(items, earliest, moved);
  }
  for (let i = 1; i < order.length; i++) {
    const item = order[i];
    const anchor = order[i - 1];
    if (!item || !anchor || !holds(items, anchor) || !holds(items, item)) continue;
    const moved = take(items, item);
    if (moved) insertAfter(items, anchor, moved);
  }
  for (const ref of hide) items.push({ type: "hide", action: ref.action, args: [...ref.args] });
  return items;
}

/** Applies a menu editor patch to `layout`; an error message or `null`. */
export function applyMenuEditPatch(
  layout: ResolvedLayout,
  patch: MenuEditPatch,
  defaults: ResolvedLayout,
): string | null {
  const base = defaults.menus[patch.menu];
  if (!base) return `the default layout has no menu ${patch.menu}`;
  layout.menus[patch.menu] =
    patch.op === "reset-menu"
      ? structuredClone(base)
      : customizedMenu(base, patch.order, patch.hide);
  return null;
}
