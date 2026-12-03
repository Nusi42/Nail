/**
 * The partial-send notice (R12, ADR 0272): a message reached only some of
 * its recipients (a Bcc copy was refused after the visible copy went out).
 * It names who did not get it; "Send the rest" sends only their copies
 * (`RetrySend`), "Don't send to them" gives them up (`DismissSend`). While
 * the core waits for its own retry (a `scheduled` entry) it only says so.
 *
 * Two forms: in an outbox row (`PartialSendNotice`) and in the status bar
 * (`PartialSendStatus`, for the last message sent).
 */
import type { OutboxEntry } from "../../api/generated";
import { useLocale, useT } from "../../i18n/I18nProvider";
import { useBusyAction } from "../../state/busyAction";
import { useComposeContext } from "../../state/hooks";
import { queryKeys } from "../../state/queries";
import { dismissSend, missingNames, nameList, partlySent, retrySend } from "./copies";

/** The notice's state and its two answers. */
function usePartialSend(entry: OutboxEntry) {
  const t = useT();
  const locale = useLocale();
  const ctx = useComposeContext();
  const { busy, problem, run } = useBusyAction();
  const names = missingNames(entry);
  const refresh = () => ctx.queryClient.invalidateQueries({ queryKey: queryKeys.outbox });
  return {
    busy,
    problem: problem ? t(problem.id, problem.args) : null,
    count: names.length,
    recipients: nameList(names, locale),
    /** Whether the user can answer now (the core is not retrying on its own). */
    answerable: entry.state === "failed",
    retry: () =>
      run(async () => {
        const queued = await retrySend(ctx.client, entry.id);
        if (ctx.store.getState().lastSend?.id === entry.id)
          ctx.store.getState().setLastSend(queued);
        await refresh();
      }),
    dismiss: () =>
      run(async () => {
        await dismissSend(ctx.client, entry.id);
        await refresh();
      }),
  };
}

/** The notice in an outbox row; nothing unless the entry is partly sent. */
export function PartialSendNotice({ entry }: { entry: OutboxEntry }) {
  if (!partlySent(entry)) return null;
  return <OutboxNotice entry={entry} />;
}

function OutboxNotice({ entry }: { entry: OutboxEntry }) {
  const t = useT();
  const notice = usePartialSend(entry);
  return (
    <div data-part="sending.notice" data-state={entry.state} aria-busy={notice.busy}>
      <p data-part="sending.notice.text">
        {t("sending-partly-sent", { count: notice.count, recipients: notice.recipients })}
      </p>
      {notice.answerable ? (
        <div data-part="sending.notice.actions">
          <button
            type="button"
            data-part="form.button"
            data-action="sending.retry"
            disabled={notice.busy}
            onClick={() => void notice.retry()}
          >
            {t("sending-retry")}
          </button>
          <button
            type="button"
            data-part="form.button"
            data-action="sending.dismiss"
            disabled={notice.busy}
            onClick={() => void notice.dismiss()}
          >
            {t("sending-dismiss")}
          </button>
        </div>
      ) : (
        <p data-part="sending.notice.hint">{t("sending-retry-later")}</p>
      )}
      {notice.problem !== null && (
        <p data-part="sending.notice.error" role="alert">
          {notice.problem}
        </p>
      )}
    </div>
  );
}

/** The status bar's form for the last message sent; nothing unless it is partly sent. */
export function PartialSendStatus({ entry }: { entry: OutboxEntry }) {
  if (!partlySent(entry)) return null;
  return <StatusNotice entry={entry} />;
}

function StatusNotice({ entry }: { entry: OutboxEntry }) {
  const t = useT();
  const notice = usePartialSend(entry);
  return (
    <span
      data-part="status-bar.item"
      data-item="send-status"
      data-state="partly-sent"
      aria-busy={notice.busy}
    >
      <span data-part="status-bar.text">
        {notice.problem ??
          t("sending-status-partly-sent", {
            count: notice.count,
            recipients: notice.recipients,
          })}
      </span>
      {notice.answerable && (
        <button
          type="button"
          data-part="status-bar.button"
          data-action="sending.retry"
          disabled={notice.busy}
          onClick={() => void notice.retry()}
        >
          {t("sending-retry")}
        </button>
      )}
    </span>
  );
}
