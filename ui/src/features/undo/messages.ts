/**
 * Fluent message ids of this feature for the catalog coverage test
 * (`../../i18n/coverage.test.ts`): literal ids in the sources starting with
 * one of `prefixes` must exist in the English catalogs (`undo.ftl`,
 * `core-undo.ftl`); ids built at runtime are listed by `runtimeIds`.
 */
import {
  MAIL_ACTION_KIND_VALUES,
  NOT_UNDOABLE_REASON_MESSAGE_IDS,
  PIM_UNDO_ISSUE_MESSAGE_IDS,
  PIM_UNDO_QUESTION_MESSAGE_IDS,
} from "../../api/generated";
import { PIM_UNDO_QUESTION_DIALOG } from "./Question";

/** Prefixes of message ids written literally in this feature's sources. */
export const prefixes: readonly string[] = ["undo-"];

/** Literals with those prefixes that are not message ids (window kinds, actions, issues). */
export const notMessages: readonly string[] = [
  PIM_UNDO_QUESTION_DIALOG,
  "undo-without-mail",
  // The rules window's buttons (`data-action`).
  "undo-run",
  "undo-runs",
  // A `MailActionIssue` (the mock core's refusal).
  "undo-expired",
];

/** Message ids built at runtime. */
export function runtimeIds(): string[] {
  return [
    `window-${PIM_UNDO_QUESTION_DIALOG}`,
    ...Object.values(NOT_UNDOABLE_REASON_MESSAGE_IDS),
    ...Object.values(PIM_UNDO_QUESTION_MESSAGE_IDS),
    ...Object.values(PIM_UNDO_ISSUE_MESSAGE_IDS),
    // The core's notice texts of an agent's mail change (`agent_mail_summary`).
    ...MAIL_ACTION_KIND_VALUES.map((kind) => `undo-agent-mail-${kind}`),
  ];
}
