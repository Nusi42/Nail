/**
 * "Delete permanently?" (M5c, plan section 10; P3, ADR 0164):
 * `mail.delete-permanently` (and Delete in Trash) asks before it deletes, in
 * a modal confirmation window (`mail-delete-permanently`,
 * `{ confirmation: true }` in `./feature.ts`). The targets are the
 * selection when the action ran — the selected conversation, the picked
 * rows or a card's message (kept per UI store), so a selection change
 * behind the window cannot change what is deleted — and the question names
 * the number of messages the core resolved them to (`ResolveMailTargets`).
 * Confirming deletes exactly those messages: one that reached Trash or Junk
 * while the question was open (a sync, another window) was not counted and
 * stays.
 *
 * R6 (ADR 0239): the reference confirmation of the shared pattern — a
 * `ConfirmDialog` with a destructive verb ("Delete permanently"), the focus
 * on Cancel, Enter never deleting; ×, Esc and Cancel forget the question.
 *
 * R10 (ADR 0264): `folder.empty` asks here too, for the whole list of a
 * Trash or Junk folder, naming the folder ("Empty “Trash”?").
 */
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import type { ActionTargets } from "../actions/mailTargets";
import type { Folder, MailTargetResolution } from "../api/generated";
import { errorMessageOf } from "../api/client";
import { mailActionsStoreFor } from "../features/mail-actions/store";
import { runMailAction, runOptionsOf } from "../features/mail-actions/run";
import { useT } from "../i18n/I18nProvider";
import type { DialogProps } from "../layout/dialogRegistry";
import type { WriteContext } from "../state/mailOps";
import { useClient } from "../state/queries";
import { useUiStoreApi, type UiStore } from "../state/uiStore";
import { askInWindow, ConfirmDialog, pendingSlot, usePendingQuestion } from "./dialog";
import { folderDisplayName } from "./folderNames";

/** The confirmation's window kind (dialog name). */
export const DELETE_PERMANENTLY_DIALOG = "mail-delete-permanently";

/**
 * The same confirmation for emptying a folder (R10, `folder.empty`): its
 * own window kind, so its title says what it does ("Empty folder?").
 */
export const EMPTY_FOLDER_DIALOG = "mail-empty-folder";

/** The window of a pending deletion. */
const windowOf = (what: Pick<PendingDelete, "folder">) =>
  what.folder === undefined ? DELETE_PERMANENTLY_DIALOG : EMPTY_FOLDER_DIALOG;

/** What the open confirmation would delete. */
export interface PendingDelete {
  targets: ActionTargets;
  /** The messages the targets resolve to (what Delete permanently acts on). */
  resolution: MailTargetResolution;
  /**
   * The folder being emptied (R10: `folder.empty` on Trash or Junk, the
   * folder's whole list): the question names it; `undefined` otherwise.
   */
  folder?: Pick<Folder, "role" | "name"> | undefined;
}

const pending = pendingSlot<PendingDelete>();

/** What the open confirmation would delete (`null` = nothing). */
export function pendingPermanentDelete(store: UiStore): PendingDelete | null {
  return pending.get(store);
}

/**
 * Asks before deleting `targets` permanently: resolves them first (the
 * count; a refusal such as "not in Trash" shows in the toast instead).
 */
export async function askDeletePermanently(
  ctx: WriteContext,
  targets: ActionTargets,
  folder?: Pick<Folder, "role" | "name">,
): Promise<void> {
  if (targets.targets.length === 0) return;
  try {
    const { resolution } = await ctx.client.request(
      {
        type: "ResolveMailTargets",
        targets: [...targets.targets],
        action: { type: "delete-permanently" },
      },
      "MailTargets",
    );
    if (resolution.messages === 0) return;
    const what = { targets, resolution, folder };
    askInWindow(pending, ctx.store, windowOf(what), what);
  } catch (error) {
    mailActionsStoreFor(ctx.store)
      .getState()
      .show({ kind: "error", message: errorMessageOf(error) });
  }
}

/** Deletes the pending targets permanently and closes the confirmation. */
export async function confirmDeletePermanently(ctx: WriteContext): Promise<void> {
  const what = pendingPermanentDelete(ctx.store);
  pending.clear(ctx.store);
  if (what === null) return;
  ctx.store.getState().closeWindow(windowOf(what));
  // Emptying a folder counts messages in the toast, as its question did.
  await runMailAction(
    ctx,
    what.targets,
    { type: "delete-permanently" },
    { ...runOptionsOf(what.resolution), countMessages: what.folder !== undefined },
  );
}

/** The confirmation window's content. */
export function DeletePermanentlyDialog({ close }: DialogProps) {
  const t = useT();
  const store = useUiStoreApi();
  const client = useClient();
  const queryClient = useQueryClient();
  // However the question ends (Cancel, ×, Esc, the deletion), it is forgotten.
  const what = usePendingQuestion(pending, store);
  const [busy, setBusy] = useState(false);
  const messages = what?.resolution.messages ?? 0;
  const conversations = what?.resolution.conversations ?? 0;
  const folder = what?.folder;
  let question: string;
  if (folder !== undefined) {
    question = t("mail-menus-empty-question", { folder: folderDisplayName(folder, t) });
  } else if (conversations > 0 && messages > 1) {
    question = t("mail-actions-delete-permanently-conversations", { messages, conversations });
  } else question = t("mail-delete-permanently-question", { count: messages });
  return (
    <ConfirmDialog
      kind={folder === undefined ? "delete-permanently" : "empty-folder"}
      risk="destructive"
      question={question}
      detail={
        <p data-part="dialog.note">
          {folder === undefined
            ? t("mail-delete-permanently-note")
            : t("mail-menus-empty-note", { count: messages })}
        </p>
      }
      action={
        folder === undefined ? t("mail-action-delete-permanently") : t("mail-menus-empty-confirm")
      }
      canConfirm={messages > 0}
      busy={busy}
      onConfirm={() => {
        setBusy(true);
        void confirmDeletePermanently({ client, store, queryClient }).finally(() => {
          setBusy(false);
        });
      }}
      cancel={{ onClick: close }}
    />
  );
}
