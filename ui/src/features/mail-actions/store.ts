/**
 * The undo toast and the last undoable batch, one store per UI store (tests
 * create many apps). The toast's state is the shared notice store's
 * (`../../state/notice.ts`).
 */
import { useStore } from "zustand";
import type { StoreApi } from "zustand/vanilla";
import type {
  LocalizedMessage,
  MailActionKind,
  MailBatchId,
  MessageId,
  ThreadId,
} from "../../api/generated";
import { createNoticeStore, type NoticeState } from "../../state/notice";
import { useUiStoreApi, type UiStore, UiStoreMap } from "../../state/uiStore";

/** What a tag change did, for the toast. */
export interface TagToast {
  change: "added" | "removed" | "changed";
  noun: "label" | "category" | "tag";
  /** Tags added and removed. */
  count: number;
}

/** What the toast says. */
export type MailToast =
  | {
      kind: "done";
      /** Counter, so the same text again restarts the timer. */
      seq: number;
      action: MailActionKind;
      conversations: number;
      messages: number;
      /** `null` = nothing to undo (Delete permanently). */
      batchId: MailBatchId | null;
      /** A tag change: what it did, to how many tags, and what they are called. */
      tags?: TagToast | undefined;
      /**
       * Messages a large action did not reach because a later part failed
       * (`MailActionResult::left_out`); they stay as they were.
       */
      leftOut?: number | undefined;
    }
  | { kind: "undone"; seq: number }
  | { kind: "error"; seq: number; message: LocalizedMessage }
  | {
      /**
       * What one of the R10 menu actions did (ADR 0264): the junk filter's
       * counts, a copied link, saved attachments. Undo while `batchId`
       * can be undone.
       */
      kind: "note";
      seq: number;
      /** The Fluent id and arguments of the text. */
      message: LocalizedMessage;
      batchId: MailBatchId | null;
    };

/** The selection before an action, restored by its undo. */
export interface SelectionBefore {
  messageId: MessageId | null;
  threadId: ThreadId | null;
}

/** The last batch `mail.undo` undoes. */
export interface LastBatch {
  batchId: MailBatchId;
  /** Until when the core keeps it (ms since the epoch). */
  until: number;
  selection: SelectionBefore | null;
}

/** The toast (`notice`) and the last batch. */
export interface MailActionsState extends NoticeState<MailToast> {
  last: LastBatch | null;
  setLast: (last: LastBatch | null) => void;
}

export type MailActionsStore = StoreApi<MailActionsState>;

const stores = new UiStoreMap<MailActionsStore>();

/** The mail-actions store of a UI store (created on first use). */
export function mailActionsStoreFor(ui: UiStore): MailActionsStore {
  return stores.obtain(ui, () =>
    createNoticeStore<MailToast, Pick<MailActionsState, "last" | "setLast">>((set) => ({
      last: null,
      setLast: (last) => {
        set({ last });
      },
    })),
  );
}

export function useMailActions<T>(selector: (state: MailActionsState) => T): T {
  return useStore(mailActionsStoreFor(useUiStoreApi()), selector);
}
