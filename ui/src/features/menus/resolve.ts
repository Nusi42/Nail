/**
 * Context menus resolved from `layout.kdl` — the UI side of
 * `nail_api::menus::resolve_menu` (ADR 0043): a port pinned by
 * `crates/nail-api/tests/integration/ts_vectors.rs` (vectors run in `resolve.test.ts`):
 *
 * - label and icon: the item's override, else the layout's action metadata,
 *   else `null` (the action's built-in label);
 * - shortcut: the last key binding of the same action and arguments in the
 *   part's key context, else the last `global` one;
 * - separators are normalized (no leading, trailing or doubled ones) and
 *   empty submenus are dropped; a menu without any action is `null`;
 * - headings (M5b) are kept only when an action or submenu follows them
 *   before the next heading or separator;
 * - R10 (ADR 0264): a `slot` stays in place (it counts as an entry) for
 *   {@link expandSlots}; `hide` entries leave out the actions they match
 *   anywhere in the menu and are passed on as `hidden`.
 */
import {
  CONTEXT_MENU_PARTS,
  CONTEXT_MENU_PREFIX,
  type JsonValue,
  type MenuItem,
  type MenuItemRef,
  type ResolvedLayout,
  type ResolvedMenu,
  type ResolvedMenuEntry,
} from "../../api/generated";
import { sameJson } from "../../text/json";
import { literalMenuLabel } from "./sources";
export { CONTEXT_MENU_PARTS, CONTEXT_MENU_PREFIX } from "../../api/generated";

/** `context:<part>`. */
export function contextMenuName(part: string): string {
  return `${CONTEXT_MENU_PREFIX}${part}`;
}

const KEY_CONTEXT_OF_PART: Readonly<Record<string, string | undefined>> = CONTEXT_MENU_PARTS;

/** The key context of a part's context menu (`global` when unknown). */
export function keyContextOf(part: string): string {
  return KEY_CONTEXT_OF_PART[part] ?? "global";
}

/** The key bound to `action` + `args` in `keyContext`, else in `global`. */
export function shortcut(
  layout: ResolvedLayout,
  action: string,
  args: readonly JsonValue[],
  keyContext: string,
): string | null {
  const find = (context: string) =>
    [...layout.keys]
      .reverse()
      .find((k) => k.context === context && k.action === action && sameJson(k.args, args))?.key ??
    null;
  return find(keyContext) ?? find("global");
}

/** A separator between groups: never first, never twice in a row. */
function pushSeparator(out: ResolvedMenuEntry[]): void {
  dropOrphanHeader(out);
  const last = out[out.length - 1];
  if (last !== undefined && last.type !== "separator") out.push({ type: "separator" });
}

/** The entries with tidy ends; headings and separators alone have nothing to run. */
function finished(out: ResolvedMenuEntry[]): ResolvedMenuEntry[] {
  dropOrphanHeader(out);
  if (out[out.length - 1]?.type === "separator") out.pop();
  if (!out.some((e) => e.type === "action" || e.type === "submenu" || e.type === "slot")) {
    return [];
  }
  return out;
}

/**
 * Whether a `hide` / `move` reference means an item of `action` with
 * `args`: the same action, and the same arguments unless it names none
 * (`MenuItemRef::matches`, R10).
 */
export function menuItemRefMatches(
  ref: MenuItemRef,
  action: string,
  args: readonly JsonValue[],
): boolean {
  return ref.action === action && (ref.args.length === 0 || sameJson(ref.args, args));
}

/** The `hide` references of a menu and its submenus, in file order without repeats. */
export function collectHidden(items: readonly MenuItem[], out: MenuItemRef[] = []): MenuItemRef[] {
  for (const item of items) {
    if (item.type === "hide") {
      const ref: MenuItemRef = { action: item.action, args: item.args };
      if (!out.some((h) => h.action === ref.action && sameJson(h.args, ref.args))) out.push(ref);
    } else if (item.type === "submenu") {
      collectHidden(item.items, out);
    }
  }
  return out;
}

/** Removes a trailing heading nothing follows (`drop_orphan_header`). */
function dropOrphanHeader(out: ResolvedMenuEntry[]): void {
  if (out[out.length - 1]?.type === "header") out.pop();
}

function resolveItems(
  layout: ResolvedLayout,
  items: readonly MenuItem[],
  keyContext: string,
  hidden: readonly MenuItemRef[],
): ResolvedMenuEntry[] {
  const out: ResolvedMenuEntry[] = [];
  for (const item of items) {
    if (item.type === "action") {
      if (hidden.some((h) => menuItemRefMatches(h, item.action, item.args))) continue;
      const def = layout.actions[item.action];
      out.push({
        type: "action",
        action: item.action,
        args: item.args,
        label: item.label ?? def?.label ?? null,
        icon: item.icon ?? def?.icon ?? null,
        shortcut: shortcut(layout, item.action, item.args, keyContext),
      });
    } else if (item.type === "separator") {
      pushSeparator(out);
    } else if (item.type === "header") {
      dropOrphanHeader(out);
      out.push({ type: "header", label: item.label });
    } else if (item.type === "slot") {
      out.push({ type: "slot", name: item.name });
    } else if (item.type === "submenu") {
      const children = resolveItems(layout, item.items, keyContext, hidden);
      if (children.length > 0) out.push({ type: "submenu", label: item.label, items: children });
    }
  }
  return finished(out);
}

/** Resolves the layout menu `name`; `null` when missing or without actions. */
export function resolveMenu(
  layout: ResolvedLayout,
  name: string,
  keyContext: string,
): ResolvedMenu | null {
  const items = layout.menus[name];
  if (!items) return null;
  const hidden = collectHidden(items, []);
  const resolved = resolveItems(layout, items, keyContext, hidden);
  return resolved.length > 0 ? { name, items: resolved, hidden } : null;
}

/**
 * The entries with every slot replaced by what `fill` gives for its name
 * (R10, ADR 0264: `slot "plugins"` = the plug-ins' commands for the menu),
 * leaving out the actions `hidden` matches; separators and headings are
 * tidied again and submenus left empty dropped. A slot `fill` has nothing
 * for disappears.
 */
export function expandSlots(
  items: readonly ResolvedMenuEntry[],
  fill: (name: string) => readonly ResolvedMenuEntry[],
  hidden: readonly MenuItemRef[],
): ResolvedMenuEntry[] {
  return rebuild(items, (entry) => {
    if (entry.type === "slot") return fill(entry.name).filter((e) => e.type !== "slot");
    const shown = !hidden.some((h) => menuItemRefMatches(h, entry.action, entry.args));
    return shown ? [entry] : [];
  });
}

/**
 * A resolved menu without the actions that do not apply now (M5b review:
 * right-click menus hide disabled actions like the reader's bar does);
 * submenus left empty are dropped and separators / headings normalized as
 * in {@link resolveMenu}. Empty when nothing applies. A slot not expanded
 * ({@link expandSlots}) shows nothing.
 */
export function withoutDisabled(
  items: readonly ResolvedMenuEntry[],
  isEnabled: (action: string, args: readonly JsonValue[]) => boolean,
): ResolvedMenuEntry[] {
  return rebuild(items, (entry) =>
    entry.type === "action" && isEnabled(entry.action, entry.args) ? [entry] : [],
  );
}

/**
 * `items` with the state-aware label of each action (`labelOf`, e.g.
 * "Remove “All inboxes” from Favorites") where the layout's item gives no
 * label of its own (its label is the action's usual one).
 */
export function withStateLabels(
  items: readonly ResolvedMenuEntry[],
  layout: ResolvedLayout,
  labelOf: (action: string, args: readonly JsonValue[]) => string | null,
): ResolvedMenuEntry[] {
  return rebuild(items, (entry) => {
    if (entry.type !== "action") return [entry];
    const usual = Object.hasOwn(layout.actions, entry.action)
      ? (layout.actions[entry.action]?.label ?? null)
      : null;
    if (entry.label !== null && entry.label !== usual) return [entry];
    const text = labelOf(entry.action, entry.args);
    return [text === null ? entry : { ...entry, label: literalMenuLabel(text) }];
  });
}

/**
 * The entries with each action and slot replaced by what `leaf` gives for
 * it (none, itself, or a slot's entries), submenus rebuilt the same way and
 * dropped when left empty, separators and headings tidied.
 */
function rebuild(
  items: readonly ResolvedMenuEntry[],
  leaf: (
    entry: Extract<ResolvedMenuEntry, { type: "action" | "slot" }>,
  ) => readonly ResolvedMenuEntry[],
): ResolvedMenuEntry[] {
  const out: ResolvedMenuEntry[] = [];
  const add = (entry: ResolvedMenuEntry): void => {
    if (entry.type === "separator") {
      pushSeparator(out);
    } else if (entry.type === "header") {
      dropOrphanHeader(out);
      out.push(entry);
    } else if (entry.type === "submenu") {
      const children = rebuild(entry.items, leaf);
      if (children.length > 0) out.push({ ...entry, items: children });
    } else {
      for (const replaced of leaf(entry)) {
        if (replaced === entry) out.push(entry);
        else add(replaced);
      }
    }
  };
  for (const entry of items) add(entry);
  return finished(out);
}

/**
 * Actions whose keys act on the whole selected conversation (P3, ADR 0164):
 * on a message card's menu, where they act on that one message, their key
 * would be misleading, so the card's menu shows none (ADR 0169). Reply,
 * reply all and forward keep theirs: their keys answer the card one is on.
 */
export const CONVERSATION_KEY_ACTIONS: ReadonlySet<string> = new Set([
  "mail.archive",
  "mail.delete",
  "mail.delete-permanently",
  "mail.move",
  "mail.move-to",
  "mail.toggle-flag",
  "mail.toggle-read",
  "mail.mark-read",
  "mail.mark-unread",
  "junk.mark",
  "junk.not-junk",
  "snooze.open",
  "gmail.apply-labels",
  "exchange.apply-categories",
]);

/** A card's menu: the entries without the keys of {@link CONVERSATION_KEY_ACTIONS}. */
export function withoutConversationShortcuts(
  items: readonly ResolvedMenuEntry[],
): ResolvedMenuEntry[] {
  return items.map((entry) => {
    if (entry.type === "action" && CONVERSATION_KEY_ACTIONS.has(entry.action)) {
      return { ...entry, shortcut: null };
    }
    if (entry.type === "submenu") {
      return { ...entry, items: withoutConversationShortcuts(entry.items) };
    }
    return entry;
  });
}
