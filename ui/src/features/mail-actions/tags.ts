/**
 * Label / category windows (`gmail.apply-labels`, `exchange.apply-categories`)
 * act like Gmail's label menu: on what was the target when they opened —
 * the selected conversation (every message of it), the picked rows, or a
 * card's message (P3, ADR 0169) — or a whole list (R12, ADR 0272: the core
 * counts the tag states, `GetTagStates`).
 */
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import {
  currentTargets,
  listShowsMessages,
  withAsOf,
  type ActionTargets,
} from "../../actions/mailTargets";
import type {
  LocalizedMessage,
  MailActionResult,
  MailTargetResolution,
  MessageTarget,
  TagMark,
  TagState,
  TagStateCounts,
} from "../../api/generated";
import type { MessageArgs } from "../../i18n/localizer";
import { findSummary, type WriteContext } from "../../state/mailOps";
import { useBusyAction } from "../../state/busyAction";
import { useClient, useListCount } from "../../state/queries";
import { useUiStoreApi, type UiStore, UiStoreMap } from "../../state/uiStore";
import { runMailAction, type TagNoun } from "./run";

const pending = new UiStoreMap<ActionTargets>();

/** Remembers the targets of the label window that opens now (the current ones). */
export function rememberTagTargets(store: UiStore): void {
  pending.set(store, currentTargets(store));
}

/** The targets the label window acts on: those it opened with, else the current ones. */
export function pendingTagTargets(store: UiStore): ActionTargets {
  return pending.get(store) ?? currentTargets(store);
}

/**
 * Adds and removes tags on the label window's targets as one undoable
 * batch; `null` when the core refused (the toast says why).
 */
export async function applyTags(
  ctx: WriteContext,
  add: string[],
  remove: string[],
  noun: TagNoun = "tag",
  /** The tag states' `as_of` mark (`GetTagStates`), for a list among the targets. */
  asOf: string | null = null,
): Promise<MailActionResult | null> {
  const opened = pendingTagTargets(ctx.store);
  pending.delete(ctx.store);
  // A whole list: the mail the tag states counted, not what arrived since.
  const targets = asOf === null ? opened : { ...opened, targets: withAsOf(opened.targets, asOf) };
  return runMailAction(ctx, targets, { type: "tags", add, remove }, { tagNoun: noun });
}

/** No messages (yet): every tag unchecked. */
export const NO_TAGS: TagStateCounts = { messages: 0, tags: [], as_of: null };

/**
 * The tag states a window works with: the core's counts, or `null` when
 * `GetTagStates` failed (R14, ADR 0278) — unknown, so every tag is mixed.
 */
export type KnownTagStates = TagStateCounts | null;

/** The counted state of `tag` (by its key, as the core groups tags). */
function stateOf(counts: KnownTagStates, tag: string): TagState | undefined {
  const key = tag.toLowerCase();
  return counts?.tags.find((s) => s.tag === key);
}

/**
 * Whether all, some or none of the counted messages carry `tag`; `some`
 * for every tag while the states are unknown (`null`), so checking adds
 * the tag everywhere and clearing removes it everywhere.
 */
export function tagMark(counts: KnownTagStates, tag: string): TagMark {
  if (counts === null) return "some";
  return stateOf(counts, tag)?.mark ?? "none";
}

/** The problem line's text when the tag states could not be read (`tag-states-failed`). */
export function tagStatesFailed(noun: TagNoun): LocalizedMessage {
  return { id: "tag-states-failed", args: { noun } };
}

/**
 * The change the window's check boxes ask for: a tag the user checked is
 * added where it is missing, one the user cleared is removed where it is;
 * an untouched mixed tag stays as it is on each message.
 */
export function tagChange(
  tags: readonly string[],
  counts: KnownTagStates,
  decided: ReadonlyMap<string, boolean>,
): { add: string[]; remove: string[] } {
  const add: string[] = [];
  const remove: string[] = [];
  for (const tag of tags) {
    const wanted = decided.get(tag);
    if (wanted === undefined) continue;
    const mark = tagMark(counts, tag);
    if (wanted && mark !== "all") add.push(tag);
    if (!wanted && mark !== "none") {
      for (const spelling of stateOf(counts, tag)?.spellings ?? [tag]) {
        if (!remove.includes(spelling)) remove.push(spelling);
      }
    }
  }
  return { add, remove };
}

/**
 * The label / category window's state: the targets it opened with (kept,
 * so a selection change behind the non-modal window changes nothing) and
 * the core's tag states over them (`GetTagStates`, R12 ADR 0272: a whole
 * list too, with the `as_of` mark the change is applied with).
 */
export function useTargetTags(): {
  targets: ActionTargets;
  counts: TagStateCounts | undefined;
  /** Whether `GetTagStates` failed (R14): the states are unknown. */
  failed: boolean;
} {
  const store = useUiStoreApi();
  const client = useClient();
  const [targets] = useState(() => pendingTagTargets(store));
  const query = useQuery({
    queryKey: ["tag-states", targets.targets],
    queryFn: async () =>
      (await client.request({ type: "GetTagStates", targets: targets.targets }, "TagStates"))
        .counts,
    gcTime: 0,
  });
  return { targets, counts: query.data, failed: query.isError };
}

/** Whether targets are more than one conversation or message (picked rows, a whole list). */
export function actsOnSelection({ targets }: ActionTargets): boolean {
  return targets.length > 1 || targets.some((t) => t.kind === "list");
}

/** What a selection's rows are: the list's own units (R13). */
export type SelectionUnit = "conversations" | "messages";

/**
 * How much a label / category window changes when it acts on more than
 * one row (R13, ADR 0277): in the list's own units — picked conversation
 * rows or a whole conversation list count conversations, message rows and
 * message lists messages. `count` is `null` while the core still counts a
 * whole list.
 */
export interface TagSelection {
  count: number | null;
  unit: SelectionUnit;
}

/** The one whole-list target among `targets`, if they are exactly that. */
function onlyList(targets: readonly MessageTarget[]) {
  const [first] = targets;
  return targets.length === 1 && first?.kind === "list" ? first : null;
}

/**
 * The selection a tag window names: `null` for one conversation or message
 * (the window names its subject); picked rows of one kind by their number;
 * a whole list by the core's count of its rows (`listCount`,
 * `ResolveMailTargets`); anything mixed by the messages the tag states
 * counted.
 */
export function tagSelection(
  targets: readonly MessageTarget[],
  listCount: MailTargetResolution | undefined,
  counts: TagStateCounts | undefined,
): TagSelection | null {
  if (!actsOnSelection({ targets: [...targets], source: "list" })) return null;
  const list = onlyList(targets);
  if (list !== null) {
    const unit = listShowsMessages(list.list) ? "messages" : "conversations";
    return { unit, count: listCount?.[unit] ?? null };
  }
  if (targets.every((t) => t.kind === "conversation")) {
    return { unit: "conversations", count: targets.length };
  }
  if (targets.every((t) => t.kind === "message")) {
    return { unit: "messages", count: targets.length };
  }
  return { unit: "messages", count: counts?.messages ?? null };
}

/** A selection's name ("3 selected conversations"; `tag-selection-name`, `-counting`). */
export function tagSelectionName(
  t: (id: string, args?: MessageArgs) => string,
  selection: TagSelection,
): string {
  return selection.count === null
    ? t("tag-selection-name-counting", { unit: selection.unit })
    : t("tag-selection-name", { unit: selection.unit, count: selection.count });
}

/**
 * A label / category window's state: the message it opened for (a selection
 * change behind it changes nothing), the user's decision per tag, and
 * `apply`, which writes the decisions as one undoable batch on the whole
 * conversation (or the picked rows / the card) and closes the window.
 */
export function useTagWindow(noun: TagNoun, close: () => void) {
  const client = useClient();
  const queryClient = useQueryClient();
  const store = useUiStoreApi();
  const [messageId] = useState(() => store.getState().selectedMessageId);
  const summary = useMemo(
    () => (messageId ? findSummary(queryClient, messageId) : undefined),
    [messageId, queryClient],
  );
  const { targets, counts, failed } = useTargetTags();
  // Unknown when the core could not count them; nothing checked while it still counts.
  const states: KnownTagStates = failed ? null : (counts ?? NO_TAGS);
  const listCount = useListCount(onlyList(targets.targets), null).data;
  const [decided, setDecided] = useState<ReadonlyMap<string, boolean>>(new Map());
  const { busy, problem, run } = useBusyAction();
  return {
    store,
    summary,
    /**
     * What the window acts on when that is more than the one conversation
     * or message it shows the subject of (picked rows, a whole list), in
     * the list's units; `null` otherwise. The window's intro names the
     * selection then.
     */
    selection: tagSelection(targets.targets, listCount, counts),
    busy,
    /** A refused apply, else the failed tag states (R14, ADR 0278), else `null`. */
    problem: problem ?? (failed ? tagStatesFailed(noun) : null),
    /** Whether all, some or none of the targets carry `tag` (all mixed while unknown). */
    mark: (tag: string) => tagMark(states, tag),
    /** What the user chose for `tag`, if anything. */
    decision: (tag: string) => decided.get(tag),
    decide: (tag: string, checked: boolean) => {
      setDecided(new Map(decided).set(tag, checked));
    },
    /** Applies the decisions over `tags` (closes at once when nothing changes). */
    apply: async (tags: readonly string[]) => {
      const { add, remove } = tagChange(tags, states, decided);
      if (add.length === 0 && remove.length === 0) {
        close();
        return;
      }
      await run(async () => {
        const ctx = { client, store, queryClient };
        if ((await applyTags(ctx, add, remove, noun, counts?.as_of ?? null)) !== null) close();
      });
    },
  };
}
