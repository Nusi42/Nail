/**
 * The Focused Inbox switch per account (R14, ADR 0278): kept in the UI
 * state (ADR 0109) under `UI_STATE_FOCUSED_INBOX_OFF`, a list of the
 * accounts whose tabs are switched off (an account not listed shows them,
 * Outlook's default). The widget, the `exchange.toggle-focused` action and
 * the menu read and write it here, so every window and session follows;
 * nothing goes to the server.
 */
import type { QueryClient } from "@tanstack/react-query";
import type { NailClient } from "../../api/client";
import { UI_STATE_FOCUSED_INBOX_OFF, type AccountId } from "../../api/generated";
import {
  stringList,
  uiStateKey,
  useUiStateValue,
  writeUiState,
  type UiStateMap,
} from "../../state/uiState";

/** The accounts switched off in a stored value, and `accountId` switched `on` or off. */
export function withFocusedInbox(
  off: readonly string[],
  accountId: AccountId,
  on: boolean,
): string[] {
  const others = off.filter((id) => id !== accountId);
  return on ? others : [...others, accountId];
}

/** The accounts whose tabs are switched off (cached UI state). */
function offAccounts(queryClient: QueryClient): string[] {
  const state = queryClient.getQueryData<UiStateMap>(uiStateKey) ?? {};
  return stringList(
    Object.hasOwn(state, UI_STATE_FOCUSED_INBOX_OFF)
      ? (state[UI_STATE_FOCUSED_INBOX_OFF] ?? null)
      : null,
  );
}

/** Whether the Focused Inbox tabs of `accountId` are switched off (cached UI state). */
export function focusedInboxOff(queryClient: QueryClient, accountId: AccountId): boolean {
  return offAccounts(queryClient).includes(accountId);
}

/** Whether the Focused Inbox tabs of `accountId` are switched off (follows changes). */
export function useFocusedInboxOff(accountId: AccountId | null): boolean {
  const off = stringList(useUiStateValue(UI_STATE_FOCUSED_INBOX_OFF));
  return accountId !== null && off.includes(accountId);
}

/**
 * Switches the Focused Inbox tabs of `accountId` on or off: the cached UI
 * state at once, then the core. A core that cannot store it keeps the
 * change for this session.
 */
export async function setFocusedInbox(
  client: NailClient,
  queryClient: QueryClient,
  accountId: AccountId,
  on: boolean,
): Promise<void> {
  const next = withFocusedInbox(offAccounts(queryClient), accountId, on);
  await writeUiState(
    client,
    queryClient,
    UI_STATE_FOCUSED_INBOX_OFF,
    next.length > 0 ? next : null,
  ).catch(() => undefined);
}

/** Switches the Focused Inbox tabs of `accountId` to the other state. */
export function toggleFocusedInbox(
  client: NailClient,
  queryClient: QueryClient,
  accountId: AccountId,
): Promise<void> {
  return setFocusedInbox(client, queryClient, accountId, focusedInboxOff(queryClient, accountId));
}
