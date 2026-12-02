/**
 * Undoes one recorded change (R9, ADR 0259) — the one place the MCP
 * activity log, the plug-in activity view and the undo notices go through:
 * a mail batch with `UndoMailAction` (the local user may undo any actor's
 * batch), a calendar, contact or task change with `UndoPimChange`, asking
 * first when the core says mail went out with it (`./Question.tsx`).
 * Refusals come back as the core's reason, never as an exception.
 */
import { errorMessageOf } from "../../api/client";
import type { LocalizedMessage, PimChangeId, UndoHandle } from "../../api/generated";
import { refreshAfterAction, type WriteContext } from "../../state/mailOps";
import { mcpKeys } from "../mcp/queries";
import { invalidatePim } from "../pim/queries";
import { askPimUndo } from "./Question";
import { endOfferOf, type OfferedUndo, undoNoticeStoreFor } from "./store";

/** What an undo did. */
export type UndoOutcome =
  /** Undone; `mailSent`: the attendees got an update or a cancellation. */
  | { kind: "undone"; mailSent: boolean }
  /** The user kept the change when asked. */
  | { kind: "kept" }
  /** The core refused (expired, undone already, changed since, …). */
  | { kind: "refused"; message: LocalizedMessage };

/** Undoes a calendar, contact or task change, asking first when mail went out. */
async function undoPimChange(ctx: WriteContext, changeId: PimChangeId): Promise<UndoOutcome> {
  const request = (send_update: boolean | null) =>
    ctx.client.request(
      { type: "UndoPimChange", change_id: changeId, send_update },
      "PimChangeUndone",
    );
  let { result } = await request(null);
  if (result.outcome === "ask") {
    const answer = await askPimUndo(ctx.store, result.question);
    if (answer === null) return { kind: "kept" };
    ({ result } = await request(answer));
  }
  // Asked again after an answer: nothing was changed.
  if (result.outcome === "ask") return { kind: "kept" };
  return { kind: "undone", mailSent: result.mail_sent };
}

/**
 * Undoes the change `handle` names and refreshes what it touched. Unless
 * the user kept the change, an undo notice still offering the same change
 * ends: one change never has two Undo controls that disagree.
 */
export async function undoChange(ctx: WriteContext, handle: UndoHandle): Promise<UndoOutcome> {
  const outcome = await runUndo(ctx, handle);
  if (outcome.kind !== "kept") endOfferOf(ctx.store, handle);
  return outcome;
}

async function runUndo(ctx: WriteContext, handle: UndoHandle): Promise<UndoOutcome> {
  try {
    if (handle.kind === "pim") return await undoPimChange(ctx, handle.change_id);
    const { op_ids } = await ctx.client.request(
      { type: "UndoMailAction", batch_id: handle.batch_id },
      "Queued",
    );
    ctx.store.getState().opQueued(op_ids);
    return { kind: "undone", mailSent: false };
  } catch (error) {
    return { kind: "refused", message: errorMessageOf(error) };
  } finally {
    if (handle.kind === "mail") refreshAfterAction(ctx.queryClient);
    else invalidatePim(ctx.queryClient);
    void ctx.queryClient.invalidateQueries({ queryKey: mcpKeys.allAudit });
  }
}

/**
 * Undoes what the undo notice offers (its Undo, `mail.undo` while it is
 * shown) and says how it went in the notice.
 */
export async function undoOffered(ctx: WriteContext, notice: OfferedUndo): Promise<void> {
  const notices = undoNoticeStoreFor(ctx.store);
  notices.getState().dismiss();
  const outcome = await undoChange(ctx, notice.handle);
  const text = outcomeText(outcome);
  if (text === null) return;
  notices
    .getState()
    .show({ kind: outcome.kind === "undone" ? "undone" : "error", source: notice.source, text });
}

/** The text of an undo's outcome (`null` when the change was kept). */
export function outcomeText(outcome: UndoOutcome): LocalizedMessage | null {
  switch (outcome.kind) {
    case "undone":
      return { id: outcome.mailSent ? "undo-result-undone-mail" : "undo-result-undone" };
    case "kept":
      return null;
    case "refused":
      return outcome.message;
  }
}
