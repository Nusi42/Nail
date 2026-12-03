/**
 * The plug-ins' commands in a menu (R10, ADR 0264): `slot "plugins"` in a
 * `layout.kdl` menu is filled at run time with the commands of the enabled
 * plug-ins whose manifest places them in that menu
 * (`contributes.placements` with `menu`), so installing a plug-in writes
 * nothing into the layout and its commands follow its enabled state.
 *
 * - Order: by plug-in name, then manifest order; each command once.
 * - At most `PLUGIN_SLOT_PER_PLUGIN_MAX` per plug-in and menu (after the
 *   ones that do not apply or are hidden are left out).
 * - A plug-in with at most `PLUGIN_SLOT_INLINE_MAX` entries shows them
 *   inline under a heading with its name, with more in a submenu named
 *   after it: a plug-in's entries are always attributed, so a plug-in
 *   cannot pass its commands off as Nail's own (they are not approved one
 *   by one as the merge dialog did before R10).
 * - With more than `PLUGIN_SLOT_FLAT_MAX` entries in the menu in total,
 *   all go into one "Plug-ins" submenu (a heading per plug-in).
 *
 * A command the menu already holds as an item of its own (a placement an
 * older install wrote into `layout.kdl`) is not offered twice.
 *
 * R12 (ADR 0272): in the menu of a link or an address (`message-view.link`,
 * `message-view.address`) the slot also lists the plug-ins' link actions
 * that match the link (`contributes.linkActions`, `linkActionsFor`), under
 * the same heading per plug-in; they run as `link.plugin-action` with the
 * action's id ({@link LINK_PLUGIN_ACTION}).
 */
import {
  PLUGIN_MENU_SLOT,
  PLUGIN_SLOT_FLAT_MAX,
  PLUGIN_SLOT_INLINE_MAX,
  PLUGIN_SLOT_PER_PLUGIN_MAX,
  type JsonValue,
  type PluginInfo,
  type ResolvedLayout,
  type ResolvedMenu,
  type ResolvedMenuEntry,
} from "../../api/generated";
import { LINK_PLUGIN_ACTION } from "../plugins/ActionMenus";
import { linkActionsFor } from "../plugins/extensions";
import { pluginCommandId } from "../plugins/ids";
import { expandSlots, menuItemRefMatches, shortcut, withoutDisabled } from "./resolve";
import { literalMenuLabel } from "./sources";

/** The label of the "Plug-ins" submenu (`context-menu-plugins` in `menus.ftl`). */
export const PLUGINS_SUBMENU_LABEL = "@context-menu.plugins";

/** One plug-in command a menu offers. */
export interface PluginMenuCommand {
  /** The action, `plugin.<id>.<command>` (or {@link LINK_PLUGIN_ACTION}). */
  action: string;
  /** Its arguments (a link action's id). */
  args: JsonValue[];
  /** The command's title (already localized by the core). */
  title: string;
  icon: string | null;
}

/** A plug-in's commands for one menu. */
export interface PluginMenuGroup {
  pluginId: string;
  /** The plug-in's name (already localized by the core). */
  name: string;
  commands: PluginMenuCommand[];
}

/**
 * The commands the enabled `plugins` place in `menu`, grouped by plug-in
 * (by name, then manifest order), without the ones `keep` refuses, at most
 * {@link PLUGIN_SLOT_PER_PLUGIN_MAX} per plug-in. Plug-ins without any are
 * left out. With `linkUrl` (the menu of a link or an address) the link
 * actions matching it follow each plug-in's placed commands.
 */
export function pluginMenuGroups(
  menu: string,
  plugins: readonly PluginInfo[] | undefined,
  keep: (action: string, args: readonly JsonValue[]) => boolean = () => true,
  linkUrl: string | null = null,
): PluginMenuGroup[] {
  const groups: PluginMenuGroup[] = [];
  for (const plugin of plugins ?? []) {
    if (!plugin.enabled) continue;
    const contributes = plugin.manifest.contributes;
    const commands: PluginMenuCommand[] = [];
    const add = (command: PluginMenuCommand) => {
      if (commands.length >= PLUGIN_SLOT_PER_PLUGIN_MAX) return;
      if (commands.some((c) => c.action === command.action && sameArgs(c.args, command.args)))
        return;
      if (keep(command.action, command.args)) commands.push(command);
    };
    for (const placement of contributes?.placements ?? []) {
      if (placement.menu !== menu || placement.command === undefined) continue;
      const command = contributes?.commands?.find((c) => c.id === placement.command);
      if (!command) continue;
      const action = pluginCommandId(plugin.id, command.id);
      add({ action, args: [], title: command.title, icon: command.icon ?? null });
    }
    if (linkUrl !== null) {
      for (const offer of linkActionsFor([plugin], linkUrl)) {
        add({ action: LINK_PLUGIN_ACTION, args: [offer.id], title: offer.title, icon: offer.icon });
      }
    }
    if (commands.length > 0)
      groups.push({ pluginId: plugin.id, name: plugin.manifest.name, commands });
  }
  return groups.sort(
    (a, b) => a.name.localeCompare(b.name) || a.pluginId.localeCompare(b.pluginId),
  );
}

/** Whether two commands' arguments are the same (ids: strings). */
function sameArgs(a: readonly JsonValue[], b: readonly JsonValue[]): boolean {
  return a.length === b.length && a.every((v, i) => v === b[i]);
}

/**
 * The entries of a plug-in slot for `groups` (see the module comment);
 * `entry` makes a command's menu entry (label, icon, shortcut).
 */
export function pluginSlotEntries(
  groups: readonly PluginMenuGroup[],
  entry: (command: PluginMenuCommand) => ResolvedMenuEntry,
): ResolvedMenuEntry[] {
  const total = groups.reduce((sum, g) => sum + g.commands.length, 0);
  if (total > PLUGIN_SLOT_FLAT_MAX) {
    const items = groups.flatMap((g): ResolvedMenuEntry[] => [
      { type: "header", label: literalMenuLabel(g.name) },
      ...g.commands.map(entry),
    ]);
    return [{ type: "submenu", label: PLUGINS_SUBMENU_LABEL, items }];
  }
  return groups.flatMap((g): ResolvedMenuEntry[] =>
    g.commands.length <= PLUGIN_SLOT_INLINE_MAX
      ? [{ type: "header", label: literalMenuLabel(g.name) }, ...g.commands.map(entry)]
      : [{ type: "submenu", label: literalMenuLabel(g.name), items: g.commands.map(entry) }],
  );
}

/** The actions of a resolved menu's entries (submenus too). */
export function menuActions(
  items: readonly ResolvedMenuEntry[],
  out = new Set<string>(),
): Set<string> {
  for (const item of items) {
    if (item.type === "action") out.add(item.action);
    else if (item.type === "submenu") menuActions(item.items, out);
  }
  return out;
}

/**
 * A plug-in command's menu entry: the layout's own label for it when the
 * user gave one, else its title as written; its key in `keyContext`.
 */
export function pluginCommandEntry(
  layout: ResolvedLayout,
  command: PluginMenuCommand,
  keyContext: string,
): ResolvedMenuEntry {
  const def = Object.hasOwn(layout.actions, command.action)
    ? layout.actions[command.action]
    : undefined;
  const own = def?.label ?? null;
  return {
    type: "action",
    action: command.action,
    args: command.args,
    label: own !== null && own !== command.title ? own : literalMenuLabel(command.title),
    icon: def?.icon ?? command.icon,
    shortcut: shortcut(layout, command.action, command.args, keyContext),
  };
}

/**
 * What an open menu shows (R10): its slots filled — `slot "plugins"` with
 * the commands of `plugins` for it that apply now, are not hidden and are
 * not items of the menu already, plus the link actions matching `linkUrl`
 * (R12) — and the actions that do not apply left out (M5b), separators and
 * headings tidied.
 */
export function shownMenuEntries(
  menu: ResolvedMenu,
  layout: ResolvedLayout,
  plugins: readonly PluginInfo[] | undefined,
  keyContext: string,
  isEnabled: (action: string, args: readonly JsonValue[]) => boolean,
  linkUrl: string | null = null,
): ResolvedMenuEntry[] {
  const present = menuActions(menu.items);
  const keep = (action: string, args: readonly JsonValue[]) =>
    !present.has(action) &&
    !menu.hidden.some((h) => menuItemRefMatches(h, action, args)) &&
    isEnabled(action, args);
  const fill = (slot: string): ResolvedMenuEntry[] =>
    slot === PLUGIN_MENU_SLOT
      ? pluginSlotEntries(pluginMenuGroups(menu.name, plugins, keep, linkUrl), (command) =>
          pluginCommandEntry(layout, command, keyContext),
        )
      : [];
  return withoutDisabled(expandSlots(menu.items, fill, menu.hidden), isEnabled);
}
