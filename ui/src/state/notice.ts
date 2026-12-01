/**
 * The state of a notice shown in the app's shared `Toast` (P3, R9): the
 * notice now (`null` = none) and a counter, so the same text again is a new
 * notice and restarts the toast's timer. The mail-action toast
 * (`features/mail-actions/store.ts`) and the undo notice
 * (`features/undo/store.ts`) are made by {@link createNoticeStore}.
 */
import { createStore, type StateCreator, type StoreApi } from "zustand/vanilla";

/** `Omit` applied to each member of a union. */
export type DistributiveOmit<T, K extends PropertyKey> = T extends unknown ? Omit<T, K> : never;

/** A notice before the store numbers it. */
export type Unnumbered<N extends { seq: number }> = DistributiveOmit<N, "seq">;

/** The notice part of a store. */
export interface NoticeState<N extends { seq: number }> {
  notice: N | null;
  seq: number;
  /** Shows `notice`, numbered. */
  show: (notice: Unnumbered<N>) => void;
  dismiss: () => void;
}

/**
 * A store holding a notice of type `N`, plus what `more` adds (state and
 * actions of the feature).
 */
export function createNoticeStore<N extends { seq: number }, X extends object = object>(
  more?: StateCreator<NoticeState<N> & X, [], [], X>,
): StoreApi<NoticeState<N> & X> {
  return createStore<NoticeState<N> & X>()((set, get, api) => ({
    ...(more?.(set, get, api) ?? ({} as X)),
    notice: null,
    seq: 0,
    show: (notice) => {
      const seq = get().seq + 1;
      // A member of `N` without its number, numbered again.
      set({ seq, notice: { ...notice, seq } as unknown as N } as Partial<NoticeState<N> & X>);
    },
    dismiss: () => {
      set({ notice: null } as Partial<NoticeState<N> & X>);
    },
  }));
}
