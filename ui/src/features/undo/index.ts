/**
 * Feature slot of R9 (contract ADR 0259): undo of what agents, plug-ins and
 * calendar edits changed — the shared pieces the MCP activity log
 * (`../mcp/AuditUndo.tsx`), the plug-in activity view (`../plugins`, the
 * same log filtered to the plug-in), the mail window's notice of an agent's
 * mail change and the Undo notices of calendar, contact and task changes
 * build on:
 *
 * - `./run.ts` `undoChange`: undoes a mail batch (`UndoMailAction`) or a PIM
 *   change (`UndoPimChange`), asking first when mail went out with it
 *   (`./Question.tsx`, window `undo-pim-question`: send an update or a
 *   cancellation, undo without mail, or keep the change).
 * - `./store.ts` + `./Notice.tsx`: the undo notice in the app's shared
 *   `Toast` (one at a time with the mail-action toast). `AgentChangedMail`
 *   offers the agent's batch ("Claude archived 20 messages.", Undo); the PIM
 *   writes offer the user's own changes (`../pim/queries.ts` `pimWrite`
 *   with `../pim/undoNotice.ts`).
 *
 * Texts: `locales/{en,de}/undo.ftl` (the core's in `core-undo.ftl`). The
 * central registry (`../registry.ts`) merges these exports into the app;
 * see `../README.md`.
 */
import type { Feature, FeatureEventHandler } from "../types";
import { UndoNoticeToast } from "./Notice";
import { PIM_UNDO_QUESTION_DIALOG, PimUndoQuestionDialog } from "./Question";
import { offerUndo } from "./store";

/** Layout widget kinds → components. */
export const widgets: Feature["widgets"] = {};

/** Action ids → handlers. */
export const actions: Feature["actions"] = {};

/** The question before undoing a change whose mail went out. */
export const dialogs: NonNullable<Feature["dialogs"]> = {
  [PIM_UNDO_QUESTION_DIALOG]: PimUndoQuestionDialog,
};
export const windows: NonNullable<Feature["windows"]> = {
  [PIM_UNDO_QUESTION_DIALOG]: { confirmation: true },
};

/** An agent's or plug-in's mail batch: the mail window's notice with Undo. */
export const handleUndoEvent: FeatureEventHandler = (event, { store }) => {
  if (event.type !== "AgentChangedMail") return;
  const { change } = event;
  offerUndo(store, {
    source: "agent",
    text: change.summary,
    handle: { kind: "mail", batch_id: change.batch_id },
    until: change.undo_until,
    action: change.kind,
  });
};

export const events: NonNullable<Feature["events"]> = [handleUndoEvent];

/** The undo notice. */
export const effects: NonNullable<Feature["effects"]> = [UndoNoticeToast];
