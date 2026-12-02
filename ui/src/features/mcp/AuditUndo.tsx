/**
 * The Undo cell of an activity log entry (R9, ADR 0259): a write's recorded
 * change with its state — Undo while it can be undone ("Can be undone until
 * 10:41"), disabled with the reason once it was undone, expired or never
 * could be ("Sent mail cannot be taken back.") — and what the undo did
 * ("Undone.", or the core's refusal). Reads and entries from before R9 have
 * no undo and show nothing. The MCP clients' log and the plug-in activity
 * view (the same log, `./AuditLog.tsx`) both use it; the undo itself is the
 * undo feature's (`../undo/run.ts`, which asks first when mail went out).
 *
 * `ChangeUndoControl` is the control itself, for any recorded change: the
 * confirmation center shows it for approved writes too (R11), so both say
 * and do exactly the same.
 */
import { useQueryClient } from "@tanstack/react-query";
import { useId, useState } from "react";
import {
  NOT_UNDOABLE_REASON_MESSAGE_IDS,
  type ChangeUndo,
  type LocalizedMessage,
  type McpAuditEntry,
} from "../../api/generated";
import { useLocale, useT } from "../../i18n/I18nProvider";
import { useClient } from "../../state/queries";
import { useUiStoreApi } from "../../state/uiStore";
import { outcomeText, undoChange, type UndoOutcome } from "../undo/run";
import { formatAuditTime } from "./auditTime";

/** The state the cell shows: an undo whose window passed counts as expired. */
export function shownUndoState(undo: ChangeUndo, now: number): ChangeUndo["state"] {
  return undo.state === "undoable" && !(Date.parse(undo.until) > now) ? "expired" : undo.state;
}

/** Why the button is (not) enabled, as a text. */
function stateText(undo: ChangeUndo, state: ChangeUndo["state"], locale: string): LocalizedMessage {
  switch (state) {
    case "undoable":
      return {
        id: "undo-state-undoable",
        args: { until: undo.state === "undoable" ? formatAuditTime(undo.until, locale) : "" },
      };
    case "done":
      return { id: "undo-state-done" };
    case "expired":
      return { id: "undo-state-expired" };
    case "not-undoable":
      return {
        id: NOT_UNDOABLE_REASON_MESSAGE_IDS[
          undo.state === "not-undoable" ? undo.reason : "unsupported"
        ],
      };
  }
}

/** The activity log's Undo cell of `entry` (nothing for entries without an undo). */
export function AuditUndo({ entry, call }: { entry: McpAuditEntry; call: string }) {
  const t = useT();
  const locale = useLocale();
  if (entry.undo === undefined) return null;
  return (
    <ChangeUndoControl
      undo={entry.undo}
      label={t("mcp-audit-undo-label", { call, time: formatAuditTime(entry.at, locale) })}
    />
  );
}

/**
 * Undo of a recorded change with its state and result (parts
 * `mcp-audit.undo`, `.state`, `.result`); `label` names what it undoes for
 * assistive technology.
 */
export function ChangeUndoControl({ undo, label }: { undo: ChangeUndo; label: string }) {
  const t = useT();
  const locale = useLocale();
  const id = useId();
  const client = useClient();
  const store = useUiStoreApi();
  const queryClient = useQueryClient();
  const [busy, setBusy] = useState(false);
  const [outcome, setOutcome] = useState<UndoOutcome | null>(null);
  const [now] = useState(Date.now);
  const state = shownUndoState(undo, now);
  const text = stateText(undo, state, locale);
  const result = outcome === null ? null : outcomeText(outcome);
  // Undone here: the result ("Undone.", or with the attendees' mail) says
  // what the state would ("Undone") — one text, not both.
  const undone = outcome?.kind === "undone";
  const blocked = state !== "undoable" || busy;
  // The button the user just pressed stays focusable (aria-disabled), so
  // the focus stays in the log while it works and after it is done.
  const pressed = busy || outcome !== null;
  const run = async () => {
    if (undo.state !== "undoable" || blocked) return;
    setBusy(true);
    setOutcome(null);
    setOutcome(await undoChange({ client, store, queryClient }, undo.handle));
    setBusy(false);
  };
  return (
    <div data-part="mcp-audit.undo" data-state={state} aria-busy={busy || undefined}>
      <button
        type="button"
        data-part="form.button"
        data-action="undo"
        disabled={blocked && !pressed}
        aria-disabled={blocked && pressed ? true : undefined}
        aria-label={label}
        aria-describedby={`${id}-state`}
        onClick={() => void run()}
      >
        {t("common-undo")}
      </button>
      {!undone && (
        <span data-part="mcp-audit.undo.state" id={`${id}-state`}>
          {t(text.id, text.args)}
        </span>
      )}
      {result !== null && outcome !== null && (
        <span
          data-part="mcp-audit.undo.result"
          id={undone ? `${id}-state` : undefined}
          data-outcome={outcome.kind}
          role={outcome.kind === "refused" ? "alert" : "status"}
        >
          {t(result.id, result.args)}
        </span>
      )}
    </div>
  );
}
