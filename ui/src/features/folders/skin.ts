/**
 * The look of the folder windows (ADR 0196) on the token schema only
 * (`var(--nail-…)`), like `../../theme/skin.ts`; the theme compiler emits
 * it after the shared skin. The folder list is the shared `folder-picker`
 * one.
 *
 * Parts: `folder-dialog` (`data-dialog` = `name` / `move` / `delete` /
 * `properties`): `.intro`, `.note` (R6: the buttons are the shared
 * `dialog.footer`); R10's Properties: `.facts` (a two-column list) with
 * `.fact` (`data-fact`), `.label` and `.value`.
 */
import { p } from "../../theme/selectors";
import { T } from "../../theme/tokens";
import { FOLDER_DIALOG_PART } from "./names";

const d = (part: string) => p(`${FOLDER_DIALOG_PART}.${part}`);

export const FOLDERS_SKIN_CSS = `${p(FOLDER_DIALOG_PART)} {
  display: flex; flex-direction: column; gap: ${T.sm}; min-height: 0; height: 100%;
}
${d("intro")} { margin: 0; overflow-wrap: anywhere; }
${d("note")} { margin: 0; color: ${T.muted}; font-size: ${T.small}; }
${p(FOLDER_DIALOG_PART)} ${p("folder-picker.list")} { flex: 1 1 auto; min-height: 0; overflow: auto; }
${d("facts")} {
  display: grid; grid-template-columns: max-content 1fr; gap: ${T.xs} ${T.md};
  margin: 0; flex: 1 1 auto; min-height: 0; overflow: auto;
}
${d("fact")} { display: contents; }
${d("label")} { color: ${T.muted}; }
${d("value")} { margin: 0; overflow-wrap: anywhere; }
`;
