/**
 * The command palette's model (M4c, ADR 0094): every action the app can run
 * — built-in and feature actions, the layout's aliases, plug-in commands —
 * with a title, search keywords, the layout's key bindings, whether it is
 * available in the current context, and its place among the recently used
 * ones (kept by the core: `GetRecentActions` / `RecordActionUsed`).
 *
 * Features describe their actions with `Feature.actionInfo` (merged by
 * `features/registry.ts`); the palette feature (`features/palette/`, WP124)
 * adds descriptions of the built-ins, renders the list, does the fuzzy
 * search and runs the chosen action. This module is pure.
 */
import type { ActionAvailability, JsonValue, RecentAction, ResolvedLayout } from "../api/generated";
import { labelMessageId } from "../i18n/localizer";

/** Where mail actions work: on the selected messages of the list or the reader. */
export const MAIL_AVAILABILITY: readonly ActionAvailability[] = ["list", "reader"];

/** How a feature describes one of its actions for the palette. */
export interface ActionInfo {
  /** Fluent id of the title ("Reply to all"). */
  title: string;
  /** Fluent id of extra search words ("answer respond"), space separated. */
  keywords?: string;
  /**
   * Where the action makes sense; absent = anywhere (`global`). The palette
   * shows unavailable actions dimmed at the end (or hides them, WP124).
   */
  availability?: readonly ActionAvailability[];
  /** Not listed (actions that only make sense with arguments, internals). */
  hidden?: boolean;
  /**
   * Lucide icon name (M5b, ADR 0109) for an action the default layout's
   * `actions` section does not describe: every registered action has an
   * icon in one of the two (`features/registry.test.tsx`).
   */
  icon?: string;
}

/** Where an entry comes from. */
export type PaletteSource = "app" | "layout" | "plugin";

/** One palette row. */
export interface PaletteEntry {
  /** The action id to run. */
  id: string;
  /** Arguments to run it with (layout aliases carry their own). */
  args: readonly JsonValue[];
  /** Display title. */
  title: string;
  /** Lowercased search words: the title's words plus the keywords. */
  keywords: string[];
  /** Key sequences bound to it (`ctrl+shift+m`, `g i`), layout order. */
  shortcuts: string[];
  /** Whether it can run in the current context. */
  available: boolean;
  /** Position among the recent actions (0 = most recent), else `null`. */
  recentRank: number | null;
  /** Where it comes from. */
  source: PaletteSource;
}

/** What `buildPalette` needs. */
export interface PaletteInput {
  /** Every registered action id (built-ins, features, plug-in commands). */
  actionIds: readonly string[];
  /** Descriptions by action id. */
  infos: Readonly<Record<string, ActionInfo>>;
  /** Plug-in command ids (their titles come from `pluginTitles`). */
  pluginTitles?: Readonly<Record<string, string>>;
  /** The resolved layout (labels, aliases, key bindings). */
  layout: ResolvedLayout;
  /** The contexts that apply now (`global` is always added). */
  contexts: ReadonlySet<ActionAvailability>;
  /** Recently used actions, most recent first. */
  recent: readonly RecentAction[];
  /** Translation. */
  t: (id: string) => string;
  /** Whether the handler can run now (`ActionHandler.enabled`). */
  enabled?: (id: string) => boolean;
}

/** The key sequences the layout binds to `id` (bindings without arguments). */
export function shortcutsFor(layout: ResolvedLayout, id: string): string[] {
  const out: string[] = [];
  for (const binding of layout.keys) {
    if (binding.action === id && binding.args.length === 0 && !out.includes(binding.key)) {
      out.push(binding.key);
    }
  }
  return out;
}

function words(text: string): string[] {
  return text
    .toLowerCase()
    .split(/[\s,.;:/()-]+/)
    .filter((w) => w.length > 0);
}

function availableIn(info: ActionInfo | undefined, contexts: ReadonlySet<ActionAvailability>) {
  const wanted = info?.availability ?? ["global"];
  return wanted.some((a) => a === "global" || contexts.has(a));
}

/** What an entry runs: the action (an alias: its target) with its arguments. */
function commandKey(action: string, args: readonly JsonValue[]): string {
  return JSON.stringify([action, args]);
}

/**
 * The palette's rows: recent actions first (most recent first), then the
 * rest by title. Hidden actions and actions without any title are left
 * out. Entries that run the same command (an action and the layout's
 * aliases of it, or two aliases with the same target and arguments) are one
 * row: the first one's title and id, every one's shortcuts.
 */
export function buildPalette(input: PaletteInput): PaletteEntry[] {
  const { layout, t, recent } = input;
  const contexts = new Set(input.contexts);
  contexts.add("global");
  const rank = new Map(recent.map((r, i) => [r.action_id, i]));
  const entries: PaletteEntry[] = [];
  const seen = new Set<string>();
  const byCommand = new Map<string, PaletteEntry>();

  const push = (entry: Omit<PaletteEntry, "keywords">, command: string, keywordText: string) => {
    if (entry.title.trim() === "" || seen.has(entry.id)) return;
    seen.add(entry.id);
    const keywords = [...words(entry.title), ...words(keywordText)];
    const same = byCommand.get(command);
    if (same) {
      same.shortcuts = [...new Set([...same.shortcuts, ...entry.shortcuts])];
      same.keywords = [...new Set([...same.keywords, ...keywords])];
      same.available ||= entry.available;
      if (
        entry.recentRank !== null &&
        (same.recentRank === null || entry.recentRank < same.recentRank)
      ) {
        same.recentRank = entry.recentRank;
      }
      return;
    }
    const added = { ...entry, keywords: [...new Set(keywords)] };
    byCommand.set(command, added);
    entries.push(added);
  };

  for (const id of input.actionIds) {
    const info = input.infos[id];
    if (info?.hidden) continue;
    const plugin = input.pluginTitles?.[id];
    const label = layout.actions[id]?.label;
    const title =
      label != null
        ? label.startsWith("@")
          ? t(labelMessageId(label))
          : label
        : info
          ? t(info.title)
          : (plugin ?? "");
    const enabled = input.enabled ? input.enabled(id) : true;
    push(
      {
        id,
        args: [],
        title,
        shortcuts: shortcutsFor(layout, id),
        available: enabled && availableIn(info, contexts),
        recentRank: rank.get(id) ?? null,
        source: plugin !== undefined ? "plugin" : "app",
      },
      commandKey(id, []),
      info?.keywords ? t(info.keywords) : "",
    );
  }
  // Layout aliases (`actions { my-thing "nav.goto-folder" … }`).
  for (const [id, def] of Object.entries(layout.actions)) {
    if (def.alias_of == null || def.label == null) continue;
    const target = input.infos[def.alias_of];
    push(
      {
        id,
        args: [],
        title: def.label.startsWith("@") ? t(labelMessageId(def.label)) : def.label,
        shortcuts: shortcutsFor(layout, id),
        // The alias itself: the dispatcher adds the alias's arguments
        // (`window.open "settings"` is only enabled with its window).
        available: (input.enabled ? input.enabled(id) : true) && availableIn(target, contexts),
        recentRank: rank.get(id) ?? null,
        source: "layout",
      },
      commandKey(def.alias_of, def.args),
      "",
    );
  }
  return entries.sort((a, b) => {
    if (a.recentRank !== null || b.recentRank !== null) {
      if (a.recentRank === null) return 1;
      if (b.recentRank === null) return -1;
      return a.recentRank - b.recentRank;
    }
    return a.title.localeCompare(b.title);
  });
}
