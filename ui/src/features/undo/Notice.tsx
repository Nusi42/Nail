/**
 * The undo notice (R9, ADR 0259): "Claude archived 20 messages." when an
 * agent or plug-in changed mail, "Event deleted." after the user's own
 * calendar, contact or task change — with Undo while it can be undone, then
 * "Undone." or why the core refused. The app's shared `Toast` shows it
 * (look, timing, Dismiss, one toast at a time, a live region: `status`, an
 * error `alert`), like the user's own mail-action notice;
 * `data-source="agent"` / `"pim"` tells them apart.
 */
import { useQueryClient } from "@tanstack/react-query";
import { useT } from "../../i18n/I18nProvider";
import { useClient } from "../../state/queries";
import { useUiStoreApi } from "../../state/uiStore";
import { Toast } from "../../widgets/Toast";
import { outcomeText, undoChange } from "./run";
import { undoNoticeStoreFor, useUndoNotice } from "./store";

export function UndoNoticeToast() {
  const t = useT();
  const notice = useUndoNotice((s) => s.notice);
  const dismiss = useUndoNotice((s) => s.dismiss);
  const client = useClient();
  const store = useUiStoreApi();
  const queryClient = useQueryClient();
  if (notice === null) return null;

  const undo = async (handle: Parameters<typeof undoChange>[1], source: typeof notice.source) => {
    const outcome = await undoChange({ client, store, queryClient }, handle);
    const text = outcomeText(outcome);
    if (text === null) return;
    undoNoticeStoreFor(store)
      .getState()
      .show({ kind: outcome.kind === "undone" ? "undone" : "error", source, text });
  };

  return (
    <Toast
      kind={notice.kind}
      seq={notice.seq}
      text={t(notice.text.id, notice.text.args)}
      source={notice.source}
      action={notice.kind === "done" ? notice.action : undefined}
      onDismiss={dismiss}
      undo={
        notice.kind === "done"
          ? {
              label: t("common-undo"),
              run: () => {
                dismiss();
                void undo(notice.handle, notice.source);
              },
            }
          : undefined
      }
    />
  );
}
