/**
 * The undo notice (R9, ADR 0259), one store per UI store (tests create many
 * apps): what an agent or plug-in just did to mail ("Claude archived 20
 * messages", from `AgentChangedMail`) or what the user's own calendar,
 * contact or task change did ("Event deleted"), with Undo while it can be
 * undone; then whether the undo worked. The app's shared `Toast` shows it
 * (`./Notice.tsx`), one at a time with every other toast.
 */
import { useStore } from "zustand";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { LocalizedMessage, UndoHandle } from "../../api/generated";
import { useUiStoreApi, type UiStore, UiStoreMap } from "../../state/uiStore";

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

type DistributiveOmit<T, K extends PropertyKey> = T extends unknown ? Omit<T, K> : never;

/** A notice before it is numbered. */
export type NewUndoNotice = DistributiveOmit<UndoNotice, "seq">;

export interface UndoNoticeState {
  notice: UndoNotice | null;
  seq: number;
  show: (notice: NewUndoNotice) => void;
  dismiss: () => void;
}

export type UndoNoticeStore = StoreApi<UndoNoticeState>;

const stores = new UiStoreMap<UndoNoticeStore>();

/** The undo notice store of a UI store (created on first use). */
export function undoNoticeStoreFor(ui: UiStore): UndoNoticeStore {
  return stores.obtain(ui, () =>
    createStore<UndoNoticeState>()((set, get) => ({
      notice: null,
      seq: 0,
      show: (notice) => {
        const seq = get().seq + 1;
        set({ seq, notice: { ...notice, seq } });
      },
      dismiss: () => {
        set({ notice: null });
      },
    })),
  );
}

export function useUndoNotice<T>(selector: (state: UndoNoticeState) => T): T {
  return useStore(undoNoticeStoreFor(useUiStoreApi()), selector);
}

/**
 * Offers Undo for a change in the notice: `text` says what was done,
 * `until` (RFC 3339) ends the offer. A change whose window already passed
 * is not offered.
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
  undoNoticeStoreFor(ui)
    .getState()
    .show({ kind: "done", ...offer, until });
}
