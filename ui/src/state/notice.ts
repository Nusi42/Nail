/**
 * The state of a notice shown in the app's shared `Toast` (P3, R9): the
 * notice now (`null` = none) and a counter, so the same text again is a new
 * notice and restarts the toast's timer. The mail-action toast
 * (`features/mail-actions/store.ts`) and the undo notice
 * (`features/undo/store.ts`) are made by {@link createNoticeStore}.
 *
 * **Who owns a notice (R11).** A notice belongs to the view it appeared in
 * (the view the main window shows, `currentView`): when the user switches
 * to another view, the notice ends — it is dismissed from its store, so
 * coming back never brings an expired or stale one back. Every host follows
 * the one rule {@link useNoticeOwnership}: the shared `Toast` (mail actions,
 * agent and PIM undo notices, rule runs) and the PIM toasts of refused
 * writes and invitation answers. A pop-out window is a page of its own with
 * its own notices; windows inside the main window float above the view
 * they were opened from and belong to it. Notices about the app as a whole
 * (reminders, plug-in notifications, remote-access alerts) have no view.
 */
import { useContext, useEffect, useState } from "react";
import { createStore, type StateCreator, type StoreApi } from "zustand/vanilla";
import { LayoutContext } from "../layout/LayoutContext";
import { currentView } from "../layout/views";
import { useUi } from "./uiStore";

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

/**
 * The scope a notice belongs to: the view the main window shows (the
 * layout's start view while none was chosen); without a layout (tests) the
 * chosen view as stored.
 */
export function useNoticeScope(): string | null {
  const layout = useContext(LayoutContext);
  return useUi((s) => (layout === null ? s.activeView : currentView(layout, s.activeView)));
}

/**
 * The ownership rule of every notice host: the notice named `token` (a new
 * token is a new notice) belongs to the scope shown when it appeared, and
 * `end` dismisses it as soon as another scope is shown. `end` removes it
 * from its store, so switching back shows nothing.
 */
export function useNoticeOwnership(token: string, end: () => void): void {
  const scope = useNoticeScope();
  const [owner, setOwner] = useState({ token, scope });
  // A new notice takes the scope of now (React's "adjust state on a prop
  // change" pattern: re-rendered at once, before any effect runs).
  if (owner.token !== token) setOwner({ token, scope });
  const ownScope = owner.token === token ? owner.scope : scope;
  useEffect(() => {
    if (ownScope !== scope) end();
  }, [ownScope, scope, end]);
}
