/**
 * Fluent message ids of this feature for the catalog coverage test
 * (`../../i18n/coverage.test.ts`): literal ids in the sources starting with
 * one of `prefixes` must exist in `locales/en` (`folders.ftl`; the core's
 * reasons are in `core-folders.ftl`); ids built at runtime are listed by
 * `runtimeIds`.
 */
import {
  FOLDER_DELETE_DIALOG,
  FOLDER_MOVE_DIALOG,
  FOLDER_NAME_DIALOG,
  FOLDER_PROPERTIES_DIALOG,
} from "./names";
import { EMPTY_FOLDER_DIALOG } from "../../widgets/DeletePermanently";

/**
 * Prefixes of message ids written literally in this feature's sources;
 * `mail-menus-` (R10) covers the mail menus' texts of this feature, the
 * mail actions and the reader (`mail-menus.ftl`).
 */
export const prefixes: readonly string[] = ["folders-", "folder-issue-", "mail-menus-"];

/** Literals with those prefixes that are not message ids. */
export const notMessages: readonly string[] = [];

/** Message ids built at runtime. */
export function runtimeIds(): string[] {
  return [
    FOLDER_NAME_DIALOG,
    FOLDER_MOVE_DIALOG,
    FOLDER_DELETE_DIALOG,
    FOLDER_PROPERTIES_DIALOG,
    EMPTY_FOLDER_DIALOG,
  ].map((k) => `window-${k}`);
}
