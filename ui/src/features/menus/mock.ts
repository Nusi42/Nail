/**
 * The mock core's menu editor patches (R10, ADR 0264): `customize-menu`
 * and `reset-menu` of `UpdateLayout`, routed here by the customization
 * mock. Like the core, a customized menu is the default menu with the
 * wished order and groups and `hide` entries appended (the hidden items stay, so the
 * editor shows them unchecked; resolving leaves them out); a reset brings
 * the default menu back. The core writes the differences as a sparse
 * override (`menu "<name>" extends="default" { hide …; move … }`); the
 * mock keeps only the merged result.
 */
import type { LayoutPatch, MenuItem, MenuItemRef, ResolvedLayout } from "../../api/generated";
import { sameJson } from "../../text/json";
import { menuFixedBefore } from "./editorModel";
import { menuItemRefMatches } from "./resolve";

/** The menu editor's patches. */
export type MenuEditPatch = Extract<LayoutPatch, { op: "customize-menu" | "reset-menu" }>;

export function isMenuEditPatch(patch: LayoutPatch): patch is MenuEditPatch {
  return patch.op === "customize-menu" || patch.op === "reset-menu";
}

type ActionEntry = Extract<MenuItem, { type: "action" }>;

/** The action items of `items`, depth first. */
function actionItems(items: readonly MenuItem[]): ActionEntry[] {
  return items.flatMap((item): ActionEntry[] =>
    item.type === "action" ? [item] : item.type === "submenu" ? actionItems(item.items) : [],
  );
}

/**
 * The default menu `base` as wished: its fixed entries (separators,
 * headings, slots, submenus) where they stand, the items `order` names in
 * its order, each in its group (`fixedBefore`, never going back; unknown
 * items are skipped), the items it leaves out at the end of their default
 * group, and `hide` entries for `hide` appended.
 */
export function customizedMenu(
  base: readonly MenuItem[],
  order: readonly MenuItemRef[],
  fixedBefore: readonly number[],
  hide: readonly MenuItemRef[],
): MenuItem[] {
  const pool = actionItems(structuredClone(base));
  const groups = menuFixedBefore(base);
  const claimed = new Set<number>();
  const claim = (ref: MenuItemRef) => {
    const free = (i: number) => !claimed.has(i);
    let at = pool.findIndex(
      (p, i) => free(i) && p.action === ref.action && sameJson(p.args, ref.args),
    );
    if (at < 0) at = pool.findIndex((p, i) => free(i) && menuItemRefMatches(ref, p.action, p.args));
    if (at >= 0) claimed.add(at);
    return at;
  };
  const wished: { item: ActionEntry; group: number }[] = [];
  let group = 0;
  order.forEach((ref, i) => {
    const at = claim(ref);
    const item = pool[at];
    if (!item) return;
    group = Math.max(group, fixedBefore[i] ?? group);
    wished.push({ item, group });
  });
  pool.forEach((item, i) => {
    if (claimed.has(i)) return;
    const own = groups[i] ?? 0;
    const after = wished.findIndex((w) => w.group > own);
    wished.splice(after < 0 ? wished.length : after, 0, { item, group: own });
  });

  let fixed = 0;
  let next = 0;
  const emit = (out: MenuItem[]) => {
    for (let w = wished[next]; w !== undefined && w.group <= fixed; w = wished[++next]) {
      out.push(w.item);
    }
  };
  const build = (list: readonly MenuItem[]): MenuItem[] => {
    const out: MenuItem[] = [];
    for (const item of list) {
      if (item.type === "action" || item.type === "hide") continue;
      emit(out);
      fixed++;
      if (item.type === "submenu") {
        const items = build(item.items);
        emit(items);
        fixed++;
        out.push({ ...item, items });
      } else {
        out.push(item);
      }
    }
    return out;
  };
  const items = build(base);
  emit(items);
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
      : customizedMenu(base, patch.order, patch.fixed_before, patch.hide);
  return null;
}
