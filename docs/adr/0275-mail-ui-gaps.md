# 0275 — Tag line wording, list tag states, partial-send notice, reader link actions, plain-text reflow

Status: accepted (2026-12-03)

## Context

ADR 0272 fixed the R12 contract. P4 builds the UI on it: the rows' tag line
from `SummaryFacts`, the label / category window on `GetTagStates`, the
partial-send notice with `RetrySend` / `DismissSend`, plug-in link actions in
the reader, and the check of plain text in High contrast at 1280 px.

The check found the plain-text reader still broken: High contrast's reader
text is 16 px, and at 1280 px the reader column is about 470 px wide, less
than a 72-character line needs. Each hard-wrapped line wrapped once more,
so a paragraph read as long and short lines in turn (ADR 0115 "Not
changed").

## Decision

1. **Tag line wording.** `RowTags` carries the typed facts
   (`invitation: ItipMethod | null`, `warning: SummaryWarning | null`). The
   invitation tag names the method (`message-list-tag-invitation`, e.g.
   "Cancelled", "Answer"; "Invitation" for a request); the warning tag uses
   the core's `summary-warning-*` texts, with `data-tone="danger"` for a
   dangerous attachment and `warning` otherwise.
2. **Tag states.** The label / category window asks `GetTagStates` for the
   targets it opened with, whatever they are; the UI no longer counts tags.
   `tagMark` / `tagChange` read the answer (tags by key, every spelling
   removed). With a list among the targets the change is applied with the
   answer's `as_of` (`withAsOf`), still through `runMailAction`, so the
   whole-list question is asked as before; `ResolveMailTargets` keeps a
   given `as_of`.
3. **Partial sends.** `features/sending`: `partlySent` / `missingRecipients`
   read `OutboxEntry.copies` as the core's `OutboxEntry::partly_sent` /
   `missing_recipients` do; `missingNames` shows the entry's own spelling
   and name of each missing address. `PartialSendNotice` (outbox row:
   names, "Send the rest" = `RetrySend`, "Don't send to them" =
   `DismissSend`; only a hint while the entry is `scheduled` for the core's
   own retry) and `PartialSendStatus` (status bar, for the last message
   sent, read from the outbox query because `lastSend` keeps no copies). A
   partly sent entry has no Edit / Send now; "Send now" of any failed entry
   uses `RetrySend`.
4. **Link actions.** The link and address menus' `slot "plugins"`
   (`pluginSlot.ts`) also lists each enabled plug-in's `linkActions` that
   match the menu's link (`menuLinkUrl`: the link's address, a header
   address as `mailto:`), after its placed commands and within the same
   per-plug-in limit and heading. An entry runs the menu-only action
   `link.plugin-action` with the action id as its argument
   (`RunPluginAction`, target `{kind: "link", url, text, message_id}`);
   `hide "link.plugin-action" "<plugin>.<action>"` hides one.
5. **Plain-text reflow.** `ReflowedText` shows a plain-text block as sent,
   measures whether a hard line takes more than one line box
   (`hardLineWraps`, a `Range` per line), and only then shows it with the
   sender's breaks rejoined (`reflowPlainText`): a line runs on into the
   next when the next line's first word would not have fit at the wrap
   column (60–80 characters); blank, indented, list and signature lines
   keep their breaks. Quoted lines are rejoined the same way within their
   quote level, over the text after the `>` marks, and keep the marks
   (review fix: quoted paragraphs, the most common plain text of a reply,
   still wrapped twice). Another width, theme or mode measures again from
   the text as sent. Mail that fits the reader looks exactly as before.
6. **Tag windows over a selection.** A label / category window that acts
   on more than one conversation or message (picked rows, a whole list)
   names the selection (`gmail-apply-intro-selection`,
   `exchange-apply-intro-selection`: the counted messages) instead of the
   focused row's subject (review fix).

## Consequences

- Rows say what kind of invitation and warning a message has; the window
  shows checked / mixed / unchecked for a whole list.
- A partly sent message can be completed or given up without the visible
  recipients getting it twice.
- Plug-in link actions are reachable from the keyboard and the mouse in
  the reader, attributed to their plug-in.
- Narrow readers (High contrast, small windows) wrap plain-text paragraphs
  once; format=flowed is not read (the core hands over the text).
- The TS reading of copies and the copy-recipient rule
  (`sendCopyRecipients`, used by the mock and the notice) are pinned by the
  vectors `send-copies.json`.
