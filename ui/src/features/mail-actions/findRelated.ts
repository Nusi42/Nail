/**
 * Finding related mail (R10, ADR 0264): `search.from-sender` searches every
 * account for mail from the sender of the menu's (or the selected)
 * message — or from the address the menu was opened on —, and
 * `search.same-subject` for its subject without "Re:" / "Fwd:". The search
 * field shows the query (`from:…`, `subject:…`), so its chips can narrow it
 * further and Esc ends it.
 */
import type { MessageBody, MessageId } from "../../api/generated";
import type { ActionContext, ActionHandler } from "../../actions/registry";
import { findSummary } from "../../state/mailOps";
import { queryKeys } from "../../state/queries";
import { searchValueText } from "../../state/queryText";
import type { UiStore } from "../../state/uiStore";
import { subjectWithoutPrefixes } from "../../widgets/ThreadViewScope";
import { contextTarget } from "../menus";

/** Action: mail from the sender (or the menu's address). */
export const FROM_SENDER_ACTION = "search.from-sender";
/** Action: mail with the same subject. */
export const SAME_SUBJECT_ACTION = "search.same-subject";

/** The message the action is about: the menu's, else the selected one. */
function messageOf(ctx: ActionContext): MessageId | null {
  return contextTarget(ctx.store)?.messageId ?? ctx.store.getState().selectedMessageId;
}

/** Sender and subject of a message, from the list's or the reader's cache. */
function factsOf(ctx: ActionContext, id: MessageId): { from: string | null; subject: string } {
  const summary = findSummary(ctx.queryClient, id);
  if (summary !== undefined) return { from: summary.from?.email ?? null, subject: summary.subject };
  const body = ctx.queryClient.getQueryData<MessageBody>(queryKeys.message(id));
  return { from: body?.headers.from[0]?.email ?? null, subject: body?.headers.subject ?? "" };
}

/** The address "from sender" searches for, `null` when none is known. */
export function senderToFind(ctx: ActionContext): string | null {
  const address = contextTarget(ctx.store)?.address?.address;
  if (address !== undefined) return address;
  const id = messageOf(ctx);
  return id === null ? null : factsOf(ctx, id).from;
}

/** The subject "same subject" searches for, `null` when there is none. */
export function subjectToFind(ctx: ActionContext): string | null {
  const id = messageOf(ctx);
  if (id === null) return null;
  const subject = subjectWithoutPrefixes(factsOf(ctx, id).subject);
  return subject === "" ? null : subject;
}

/** The query of a field and value (`from:ann@example.com`, `subject:"Lunch plans"`). */
export function fieldQuery(field: "from" | "subject", value: string): string {
  return `${field}:${searchValueText(value)}`;
}

/** Runs `text` as the search of every account, shown in the search field. */
export function searchEverywhere(store: UiStore, text: string): void {
  const state = store.getState();
  state.setSearchInput(text);
  state.setSearch({ text, accountId: null, folderId: null, error: null });
}

function finder(field: "from" | "subject", value: (ctx: ActionContext) => string | null) {
  return {
    run: (ctx) => {
      const found = value(ctx);
      if (found !== null) searchEverywhere(ctx.store, fieldQuery(field, found));
    },
    enabled: (ctx) => value(ctx) !== null,
  } satisfies ActionHandler;
}

/** The handlers. */
export const findRelatedActions: Readonly<Record<string, ActionHandler>> = {
  [FROM_SENDER_ACTION]: finder("from", senderToFind),
  [SAME_SUBJECT_ACTION]: finder("subject", subjectToFind),
};
