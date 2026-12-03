/**
 * The outbox (widget `outbox`): messages waiting to be sent (undo-send
 * countdowns, send-later, failures) and the saved drafts. R6 (ADR 0239):
 * a draft's Discard asks first, in the draft's row — a destructive
 * `ConfirmDialog` ("Discard draft", the focus on Cancel). R12 (ADR 0272):
 * "Send now" of a failed entry sends it again (`RetrySend`: only the copies
 * that did not go out); a partly sent entry shows the partial-send notice
 * instead of Edit / Send now (it can no longer become a draft).
 */
import { useState } from "react";
import { errorMessageId, errorMessageIdOf } from "../api/client";
import type { Draft, OutboxEntry } from "../api/generated";
import { useLabel, useLocale, useT } from "../i18n/I18nProvider";
import { type WidgetProps } from "../layout/widgetRegistry";
import { displayName } from "../state/addresses";
import { cancelRichSend, openRichDraft } from "../features/composer/flows";
import { useComposeContext } from "../state/hooks";
import { sendPercent, useUi, type SendProgressState } from "../state/uiStore";
import { queryKeys, useDrafts, useOutbox } from "../state/queries";
import { DATE_TIME, formatDateTime } from "../i18n/format";
import { ConfirmDialog } from "./dialog";
import { PartialSendNotice, partlySent, retrySend } from "../features/sending";

/**
 * Entries the user can still take back (edit) or send at once: waiting or
 * failed, with no copy out yet (R12: a partly sent one has its notice).
 */
export function canTakeBack(entry: OutboxEntry): boolean {
  return (entry.state === "scheduled" || entry.state === "failed") && !partlySent(entry);
}

/** Upload progress of a large message being sent (`SendProgress`). */
function UploadProgress({ progress }: { progress: SendProgressState | undefined }) {
  const t = useT();
  if (!progress) return null;
  const percent = sendPercent(progress);
  const text = t("outbox-upload-progress", { percent });
  return (
    <progress data-part="outbox.item.progress" max={100} value={percent} aria-label={text}>
      {text}
    </progress>
  );
}

/** Messages waiting to be sent: undo-send countdowns, send-later, failures. */
export function Outbox({ node }: WidgetProps) {
  const t = useT();
  const label = useLabel();
  const locale = useLocale();
  const ctx = useComposeContext();
  const outbox = useOutbox();
  const drafts = useDrafts();
  const progress = useUi((s) => s.sendProgress);
  const [error, setError] = useState<string | null>(null);
  /** The draft whose Discard asks (its id). */
  const [discarding, setDiscarding] = useState<string | null>(null);

  const run = async (work: () => Promise<void>) => {
    setError(null);
    try {
      await work();
    } catch (e) {
      setError(errorMessageIdOf(e));
      void ctx.queryClient.invalidateQueries({ queryKey: queryKeys.outbox });
    }
  };

  const edit = (entry: OutboxEntry) => run(() => cancelRichSend(ctx, entry.id));
  const continueDraft = (draft: Draft) =>
    run(async () => {
      if (draft.id === null) return;
      await openRichDraft(ctx, draft.id);
    });
  const discardDraft = (draft: Draft) =>
    run(async () => {
      setDiscarding(null);
      if (draft.id === null) return;
      await ctx.client.request({ type: "DeleteDraft", draft_id: draft.id }, "Done");
      await ctx.queryClient.invalidateQueries({ queryKey: queryKeys.drafts });
    });
  const sendNow = (entry: OutboxEntry) =>
    run(async () => {
      // A failed entry goes out again as it is (R12: only its missing copies).
      if (entry.state === "failed") {
        ctx.store.getState().setLastSend(await retrySend(ctx.client, entry.id));
        await ctx.queryClient.invalidateQueries({ queryKey: queryKeys.outbox });
        return;
      }
      const { draft_id } = await ctx.client.request(
        { type: "CancelSend", outbox_id: entry.id },
        "SendCancelled",
      );
      const { entry: queued } = await ctx.client.request(
        { type: "SendDraft", draft_id, delay_secs: 0, send_at: null },
        "SendQueued",
      );
      ctx.store.getState().setLastSend(queued);
      await ctx.queryClient.invalidateQueries({ queryKey: queryKeys.outbox });
    });

  const format = (iso: string) => formatDateTime(iso, locale, DATE_TIME);

  const entries = outbox.data ?? [];
  return (
    <section
      data-part="outbox"
      data-node-id={node.id ?? undefined}
      aria-label={node.label ? label(node.label) : t("common-outbox")}
      aria-busy={outbox.isFetching}
    >
      {outbox.isError && (
        <div data-part="outbox.error" role="alert">
          {t(errorMessageIdOf(outbox.error))}
        </div>
      )}
      {error && (
        <div data-part="outbox.error" role="alert">
          {t(error)}
        </div>
      )}
      {outbox.isSuccess && entries.length === 0 && (
        <div data-part="outbox.empty">{t("outbox-empty")}</div>
      )}
      <ul data-part="outbox.list">
        {entries.map((entry) => (
          <li
            key={entry.id}
            data-part="outbox.item"
            data-state={entry.state}
            data-partly-sent={partlySent(entry) ? "true" : undefined}
            data-account={entry.account_id}
          >
            <div data-part="outbox.item.subject">{entry.subject || t("common-no-subject")}</div>
            <div data-part="outbox.item.recipients">
              {t("outbox-recipients", {
                recipients: entry.recipients.map((a) => displayName(a)).join(", "),
              })}
            </div>
            <div data-part="outbox.item.status">
              <span data-part="outbox.item.state">
                {partlySent(entry)
                  ? t("sending-state-partly-sent")
                  : t(`outbox-state-${entry.state}`)}
              </span>
              <span data-part="outbox.item.time">
                {t("outbox-send-at", { time: format(entry.send_at) })}
              </span>
              {entry.state === "sending" && entry.id in progress && (
                <UploadProgress progress={progress[entry.id]} />
              )}
              {entry.error && !partlySent(entry) && (
                <span data-part="outbox.item.error">{t(errorMessageId(entry.error))}</span>
              )}
            </div>
            <PartialSendNotice entry={entry} />
            {canTakeBack(entry) && (
              <div data-part="outbox.item.actions">
                <button
                  type="button"
                  data-part="form.button"
                  data-action="edit"
                  onClick={() => void edit(entry)}
                >
                  {t("common-edit")}
                </button>
                <button
                  type="button"
                  data-part="form.button"
                  data-action="send-now"
                  onClick={() => void sendNow(entry)}
                >
                  {t("outbox-send-now")}
                </button>
              </div>
            )}
          </li>
        ))}
      </ul>
      {(drafts.data?.length ?? 0) > 0 && (
        <section data-part="outbox.drafts" aria-label={t("common-drafts")}>
          <h3 data-part="outbox.drafts.title">{t("common-drafts")}</h3>
          <ul data-part="outbox.list">
            {(drafts.data ?? []).map((draft) => (
              <li key={draft.id ?? ""} data-part="outbox.item" data-state="draft">
                <div data-part="outbox.item.subject">{draft.subject || t("common-no-subject")}</div>
                <div data-part="outbox.item.recipients">
                  {t("outbox-recipients", {
                    recipients: [...draft.to, ...draft.cc].map((a) => displayName(a)).join(", "),
                  })}
                </div>
                {draft.id !== null && discarding === draft.id ? (
                  <ConfirmDialog
                    kind="discard-draft"
                    risk="destructive"
                    question={t("outbox-discard-question", {
                      subject: draft.subject || t("common-no-subject"),
                    })}
                    action={t("composer-discard-draft")}
                    onConfirm={() => void discardDraft(draft)}
                    cancel={{
                      onClick: () => {
                        setDiscarding(null);
                      },
                    }}
                  />
                ) : (
                  <div data-part="outbox.item.actions">
                    <button
                      type="button"
                      data-part="form.button"
                      data-action="continue-draft"
                      onClick={() => void continueDraft(draft)}
                    >
                      {t("outbox-draft-continue")}
                    </button>
                    <button
                      type="button"
                      data-part="form.button"
                      data-action="discard-draft"
                      onClick={() => {
                        setDiscarding(draft.id);
                      }}
                    >
                      {t("common-discard")}
                    </button>
                  </div>
                )}
              </li>
            ))}
          </ul>
        </section>
      )}
    </section>
  );
}
