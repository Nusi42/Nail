/**
 * The notice store shared by the mail-action toast and the undo notice.
 */
import { describe, expect, it } from "vitest";
import { createNoticeStore } from "./notice";

type Note = { kind: "a"; seq: number; text: string } | { kind: "b"; seq: number };

describe("createNoticeStore", () => {
  it("numbers every notice, so the same notice again is a new one", () => {
    const store = createNoticeStore<Note>();
    expect(store.getState().notice).toBeNull();
    store.getState().show({ kind: "a", text: "x" });
    expect(store.getState().notice).toEqual({ kind: "a", text: "x", seq: 1 });
    store.getState().show({ kind: "a", text: "x" });
    expect(store.getState().notice?.seq).toBe(2);
    store.getState().dismiss();
    expect(store.getState().notice).toBeNull();
    store.getState().show({ kind: "b" });
    expect(store.getState().notice).toEqual({ kind: "b", seq: 3 });
  });

  it("keeps what the feature adds", () => {
    const store = createNoticeStore<Note, { last: number; setLast: (n: number) => void }>(
      (set) => ({
        last: 0,
        setLast: (last) => {
          set({ last });
        },
      }),
    );
    store.getState().setLast(4);
    store.getState().show({ kind: "b" });
    expect(store.getState().last).toBe(4);
    expect(store.getState().notice?.kind).toBe("b");
  });
});
