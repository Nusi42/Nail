/**
 * The undo notice (R9, ADR 0259), one store per UI store (tests create many
 * apps): what an agent or plug-in just did to mail ("Claude archived 20
 * messages", from `AgentChangedMail`) or what the user's own calendar,
 * contact or task change did ("Event deleted"), with Undo while it can be
 * undone; then whether the undo worked. The app's shared `Toast` shows it
 * (`./Notice.tsx`), one at a time with every other toast. While it offers
 * Undo, `mail.undo` (`z`) undoes what it offers ({@link offeredUndo}).
 */
import { useStore } from "zustand";
import type { StoreApi } from "zustand/vanilla";
import type { LocalizedMessage, UndoHandle } from "../../api/generated";
import { createNoticeStore, type NoticeState, type Unnumbered } from "../../state/notice";
import { useUiStoreApi, type UiStore, UiStoreMap } from "../../state/uiStore";
import { mailActionsStoreFor } from "../mail-actions/store";

/** Where a notice comes from (`data-source` of the toast). */
export type UndoNoticeSource = "agent" | "pim";

/** What the notice says. */
export type UndoNotice =
  | {
      kind: "done";
      /** Counter, so the same text again restarts the timer. */
      seq: number;
      source: UndoNoticeSource;
      /** What was done (Fluent id and arguments). */
      text: LocalizedMessage;
      /** What Undo undoes. */
      handle: UndoHandle;
      /** Until when it can be undone (ms since the epoch). */
      until: number;
      /** `data-action` of the toast: the kind of change (tests and themes). */
      action: string;
    }
  | { kind: "undone"; seq: number; source: UndoNoticeSource; text: LocalizedMessage }
  | { kind: "error"; seq: number; source: UndoNoticeSource; text: LocalizedMessage };

/** A notice before it is numbered. */
export type NewUndoNotice = Unnumbered<UndoNotice>;

/** A notice offering Undo. */
export type OfferedUndo = Extract<UndoNotice, { kind: "done" }>;

export type UndoNoticeState = NoticeState<UndoNotice>;

export type UndoNoticeStore = StoreApi<UndoNoticeState>;

const stores = new UiStoreMap<UndoNoticeStore>();

/** The undo notice store of a UI store (created on first use). */
export function undoNoticeStoreFor(ui: UiStore): UndoNoticeStore {
  return stores.obtain(ui, () => createNoticeStore<UndoNotice>());
}

/** The notice shown now when it offers Undo still in its window. */
export function offeredUndo(ui: UiStore, now = Date.now()): OfferedUndo | null {
  const { notice } = undoNoticeStoreFor(ui).getState();
  return notice !== null && notice.kind === "done" && notice.until > now ? notice : null;
}

export function useUndoNotice<T>(selector: (state: UndoNoticeState) => T): T {
  return useStore(undoNoticeStoreFor(useUiStoreApi()), selector);
}

/**
 * Offers Undo for a change in the notice: `text` says what was done,
 * `until` (RFC 3339) ends the offer. A change whose window already passed
 * is not offered. The notice takes the toast's place, so the user's earlier
 * mail action (no longer shown) is no longer what `mail.undo` undoes.
 */
export function offerUndo(
  ui: UiStore,
  offer: {
    source: UndoNoticeSource;
    text: LocalizedMessage;
    handle: UndoHandle;
    until: string;
    action: string;
  },
  now = Date.now(),
): void {
  const until = Date.parse(offer.until);
  if (!(until > now)) return;
  mailActionsStoreFor(ui).getState().setLast(null);
  undoNoticeStoreFor(ui)
    .getState()
    .show({ kind: "done", ...offer, until });
}

/** Whether two undo handles name the same change. */
export function sameUndoHandle(a: UndoHandle, b: UndoHandle): boolean {
  return a.kind === "mail"
    ? b.kind === "mail" && a.batch_id === b.batch_id
    : b.kind === "pim" && a.change_id === b.change_id;
}

/**
 * Ends the notice when it offers to undo `handle`: the change was undone (or
 * refused) through another Undo (the activity log, the confirmation center),
 * so the notice's own Undo has nothing left to do.
 */
export function endOfferOf(ui: UiStore, handle: UndoHandle): void {
  const notices = undoNoticeStoreFor(ui);
  const { notice } = notices.getState();
  if (notice?.kind === "done" && sameUndoHandle(notice.handle, handle)) {
    notices.getState().dismiss();
  }
}
