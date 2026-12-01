/**
 * The question before undoing a calendar change whose mail went out (R9,
 * ADR 0259: `PimUndoResult::Ask`): mail already sent cannot be taken back,
 * so the user decides whether the attendees get an update (or, for a
 * created event, a cancellation) with the undo, the undo runs without
 * mail, or the change stays. Nothing changes before the answer.
 *
 * The shared `ConfirmDialog` in its own modal confirmation window
 * (`PIM_UNDO_QUESTION_DIALOG`, title `window-undo-pim-question`): the verb
 * sends the mail, "Undo without mail" is the second choice, Cancel ("Keep
 * the change") — also × and Esc — keeps it.
 */
import { PIM_UNDO_QUESTION_MESSAGE_IDS, type PimUndoQuestion } from "../../api/generated";
import { useT } from "../../i18n/I18nProvider";
import type { DialogProps } from "../../layout/dialogRegistry";
import { useUiStoreApi, type UiStore } from "../../state/uiStore";
import {
  askInWindow,
  ConfirmDialog,
  ConfirmGone,
  pendingSlot,
  usePendingQuestion,
} from "../../widgets/dialog";

/** The window of the question. */
export const PIM_UNDO_QUESTION_DIALOG = "undo-pim-question";

/**
 * The user's answer: send the attendees mail with the undo (`true`), undo
 * without mail (`false`), or keep the change (`null`).
 */
export type PimUndoAnswer = boolean | null;

interface PendingQuestion {
  question: PimUndoQuestion;
  answer: (answer: PimUndoAnswer) => void;
}

const slot = pendingSlot<PendingQuestion>();

/** The verb of a question: what the mail with the undo is. */
export function sendLabelId(question: PimUndoQuestion): string {
  return question === "send-cancellation" ? "undo-pim-send-cancellation" : "undo-pim-send-update";
}

/**
 * Asks `question` in its window and resolves with the answer; the window
 * closed without one (×, Esc, Cancel) keeps the change. A question still
 * open is answered "keep" first (one window).
 */
export function askPimUndo(ui: UiStore, question: PimUndoQuestion): Promise<PimUndoAnswer> {
  slot.get(ui)?.answer(null);
  return new Promise((resolve) => {
    let answered = false;
    const stops: (() => void)[] = [];
    const pending: PendingQuestion = {
      question,
      answer: (value) => {
        if (answered) return;
        answered = true;
        for (const stop of stops) stop();
        slot.forget(ui, pending);
        resolve(value);
      },
    };
    askInWindow(slot, ui, PIM_UNDO_QUESTION_DIALOG, pending);
    stops.push(
      ui.subscribe((state) => {
        if (!state.windows.includes(PIM_UNDO_QUESTION_DIALOG)) pending.answer(null);
      }),
    );
  });
}

/** The window's content. */
export function PimUndoQuestionDialog({ name, close }: DialogProps) {
  const t = useT();
  const ui = useUiStoreApi();
  const pending = usePendingQuestion(slot, ui);
  if (pending === null) {
    return <ConfirmGone kind={name} text={t("dialog-question-gone")} close={close} />;
  }
  const choose = (answer: boolean) => {
    pending.answer(answer);
    close();
  };
  return (
    <ConfirmDialog
      kind={name}
      question={t(PIM_UNDO_QUESTION_MESSAGE_IDS[pending.question])}
      detail={<p data-part="dialog.note">{t("undo-pim-question-note")}</p>}
      action={t(sendLabelId(pending.question))}
      onConfirm={() => {
        choose(true);
      }}
      secondary={{
        label: t("undo-pim-without-mail"),
        action: "undo-without-mail",
        onClick: () => {
          choose(false);
        },
      }}
      cancel={{ label: t("undo-pim-keep"), onClick: close }}
    />
  );
}
