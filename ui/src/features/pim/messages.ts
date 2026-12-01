/**
 * Fluent message ids of this feature for the catalog coverage test
 * (`../../i18n/coverage.test.ts`): literal ids in the sources starting with
 * one of `prefixes` must exist in `locales/en/pim.ftl` (or, for texts the
 * core builds, `locales/en/core-pim.ftl`); ids built at runtime are listed
 * by `runtimeIds`.
 */
import {
  DUPLICATE_REASON_VALUES,
  PARTICIPATION_STATUS_VALUES,
  PIM_ISSUE_VALUES,
  PIM_ITEM_SYNC_VALUES,
  PIM_SOURCE_KIND_VALUES,
  PIM_SOURCE_STATE_VALUES,
} from "../../api/generated";
import type {
  DuplicateReason,
  PimIssue,
  PimSourceKind,
  PimSourceState,
  PimItemSync,
} from "../../api/generated";
import {
  ALARM_ACTIONS,
  ALARM_WHEN,
  ALARM_UNITS,
  ATTENDEE_ROLES,
  CONTACT_KINDS,
  EDIT_SCOPES,
  EVENT_STATUSES,
  TASK_STATUSES,
  TRANSPARENCIES,
  VISIBILITIES,
} from "./constants";
import { LIST_FIELDS, SINGLE_FIELDS } from "./merge";
import { CALENDAR_COLORS } from "./colors";
import { CONFLICT_CHOICES } from "./common";
import { DIALOGS, PIM_SETTINGS_WIDGET } from "./names";
import { SIMPLE_FREQUENCIES } from "./recurrence";
import { VIEW_KINDS } from "./time";
import { PIM_CHANGE_WHATS } from "./undoNotice";

/** Prefixes of message ids written literally in this feature's sources. */
export const prefixes: readonly string[] = ["pim-"];

/** Literals with those prefixes that are not message ids (dialog and widget names). */
export const notMessages: readonly string[] = [...DIALOGS, PIM_SETTINGS_WIDGET];

/** Validation issues the core reports (`PimIssue::message_id`). */
export const PIM_ISSUES: readonly PimIssue[] = PIM_ISSUE_VALUES;

/** Source states (`PimSourceState::message_id`). */
export const SOURCE_STATES: readonly PimSourceState[] = PIM_SOURCE_STATE_VALUES;

export const SOURCE_KINDS_ALL: readonly PimSourceKind[] = PIM_SOURCE_KIND_VALUES;
export const SYNC_STATES: readonly PimItemSync[] = PIM_ITEM_SYNC_VALUES;
export const DUPLICATE_REASONS: readonly DuplicateReason[] = DUPLICATE_REASON_VALUES;
export const PARTSTATS = PARTICIPATION_STATUS_VALUES;
export const PRIORITY_KEYS = ["none", "high", "medium", "low"] as const;

/** Message ids built at runtime. */
export function runtimeIds(): string[] {
  return [
    ...PIM_ISSUES.map((i) => `pim-issue-${i}`),
    ...SOURCE_STATES.map((s) => `pim-source-state-${s}`),
    ...SOURCE_KINDS_ALL.map((k) => `pim-source-kind-${k}`),
    ...SYNC_STATES.map((s) => `pim-sync-${s}`),
    ...CONFLICT_CHOICES.map((keep) => `pim-conflict-keep-${keep}`),
    ...DIALOGS.map((d) => `window-${d}`),
    ...VIEW_KINDS.map((v) => `pim-view-${v}`),
    ...EVENT_STATUSES.map((s) => `pim-status-${s}`),
    ...TRANSPARENCIES.map((s) => `pim-transparency-${s}`),
    ...VISIBILITIES.map((s) => `pim-visibility-${s}`),
    ...ATTENDEE_ROLES.map((r) => `pim-role-${r}`),
    ...PARTSTATS.map((p) => `pim-partstat-${p}`),
    ...ALARM_UNITS.map((u) => `pim-alarm-unit-${u}`),
    ...ALARM_WHEN.map((w) => `pim-alarm-${w}`),
    ...ALARM_ACTIONS.map((a) => `pim-alarm-action-${a}`),
    ...EDIT_SCOPES.flatMap((s) => [`pim-scope-${s}`, `pim-delete-scope-${s}`]),
    ...SIMPLE_FREQUENCIES.map((f) => `pim-recurrence-freq-${f}`),
    ...CONTACT_KINDS.map((k) => `pim-contact-kind-${k}`),
    ...DUPLICATE_REASONS.map((r) => `pim-duplicate-${r}`),
    ...[...SINGLE_FIELDS, ...LIST_FIELDS, "addresses"].map((f) => `pim-merge-field-${f}`),
    ...PRIORITY_KEYS.map((p) => `pim-priority-${p}`),
    ...TASK_STATUSES.map((s) => `pim-task-status-${s}`),
    ...CALENDAR_COLORS.map((c) => `pim-color-${c.id}`),
    // R9: the Undo notices of the user's own changes (`./undoNotice.ts`).
    ...PIM_CHANGE_WHATS.map((what) => `pim-undo-${what}`),
  ];
}
