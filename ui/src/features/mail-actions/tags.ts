/**
 * Label / category windows (`gmail.apply-labels`, `exchange.apply-categories`)
 * act like Gmail's label menu: on what was the target when they opened —
 * the selected conversation (every message of it), the picked rows, or a
 * card's message (P3, ADR 0169) — or a whole list (R12, ADR 0272: the core
 * counts the tag states, `GetTagStates`).
 */
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { currentTargets, withAsOf, type ActionTargets } from "../../actions/mailTargets";
import type { MailActionResult, TagMark, TagState, TagStateCounts } from "../../api/generated";
import { findSummary, type WriteContext } from "../../state/mailOps";
import { useBusyAction } from "../../state/busyAction";
import { useClient } from "../../state/queries";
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

/** The counted state of `tag` (by its key, as the core groups tags). */
function stateOf(counts: TagStateCounts, tag: string): TagState | undefined {
  const key = tag.toLowerCase();
  return counts.tags.find((s) => s.tag === key);
}

/** Whether all, some or none of the counted messages carry `tag`. */
export function tagMark(counts: TagStateCounts, tag: string): TagMark {
  return stateOf(counts, tag)?.mark ?? "none";
}

/**
 * The change the window's check boxes ask for: a tag the user checked is
 * added where it is missing, one the user cleared is removed where it is;
 * an untouched mixed tag stays as it is on each message.
 */
export function tagChange(
  tags: readonly string[],
  counts: TagStateCounts,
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
export function useTargetTags(): { targets: ActionTargets; counts: TagStateCounts | undefined } {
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
  return { targets, counts: query.data };
}

/** Whether targets are more than one conversation or message (picked rows, a whole list). */
export function actsOnSelection({ targets }: ActionTargets): boolean {
  return targets.length > 1 || targets.some((t) => t.kind === "list");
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
  const { targets, counts } = useTargetTags();
  const [decided, setDecided] = useState<ReadonlyMap<string, boolean>>(new Map());
  const { busy, problem, run } = useBusyAction();
  return {
    store,
    summary,
    /**
     * How many messages the window acts on when that is more than the one
     * conversation or message it shows the subject of (picked rows, a whole
     * list); `null` otherwise. The window's intro names the selection then.
     */
    selection: actsOnSelection(targets) ? (counts?.messages ?? targets.targets.length) : null,
    busy,
    problem,
    /** Whether all, some or none of the targets carry `tag`. */
    mark: (tag: string) => tagMark(counts ?? NO_TAGS, tag),
    /** What the user chose for `tag`, if anything. */
    decision: (tag: string) => decided.get(tag),
    decide: (tag: string, checked: boolean) => {
      setDecided(new Map(decided).set(tag, checked));
    },
    /** Applies the decisions over `tags` (closes at once when nothing changes). */
    apply: async (tags: readonly string[]) => {
      const { add, remove } = tagChange(tags, counts ?? NO_TAGS, decided);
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
