---
name: r12-status
description: "Wave R12 (mail and sending gaps before v1.0: partial sends, snoozes across installations, tag line facts, list tag states, HTML printing, link actions, plain-text reflow; release 0.8.17): what was integrated (ADRs 0272-0275) and the pitfalls met"
metadata:
  type: project
---

**Integrated (ADR 0272 contract, 0273 sending and snooze, 0274 printing and forwards, 0275 mail UI), release notes
"Nail 0.8.17":**

- Tag line facts: one core function for every engine, `ingest::summary_facts` (store v30). Headers-only rows and
  encrypted mail have an unknown count (`attachment_count` absent); the UI keeps the plain attachment marker then,
  and a known count of 0 hides the tag (`MessageList.tsx` `factTags`). Rows from before v30 are filled once at
  start-up (`ingest::backfill_facts` from `search::run_maintenance`).
- `GetTagStates` and `ResolveMailTargets` share the target helpers in `mail_actions.rs` (`answer_mark`: a given
  list mark is echoed). The UI mock does the same (`mockMailActions.ts` `answerMark`).
- Partial sends: copies recorded per attempt (store v31); `RetrySend` sends only missing copies, `DismissSend`
  gives them up, `CancelSend` refuses an entry with a copy out (the UI offers no Edit there). Unencrypted mail is
  one copy (Bcc included), so it is never partly sent. The UI's reading is pinned by vectors `send-copies.json`.
- Snoozes: `$NailSnoozeUntil-<secs>` next to `$Snoozed`; every installation follows the others
  (`snooze.rs` `follow_other_installations`); the IMAP sweep runs only when the hidden folder shows keyword
  support (heuristic, no `PERMANENTFLAGS`). An account may have several hidden Snoozed folders (store v32:
  `snoozed` = this installation's, `snoozed-other` = followed); `snoozed_folders_of` lists all, `is_snoozed_folder`
  matches either. Pre-R12 snoozes get their keyword at the first poll (`untagged_snoozes`).
- Sent-message side effects are claimed once per entry (`outbox.side_effects_done`, store v33,
  `Service::run_side_effects`), after any copy went out; `DismissSend` runs owed ones.
- The facts backfill is done once per store (setting `mail.summary-facts-backfilled`).
- Printing: `GetPrintMessage` = the reader's HTML self-contained, shown in a shadow root. Forwards keep inline
  `Content-ID`s; a new forward with inline images is saved once so `GetDraftAttachment` can serve previews.
- Demo controls `smtp-reject` / `smtp-accept` (e2e `r12-p4-sending`).

**Pitfalls:**

- A fresh work folder needs `npm run build` before clippy / rustdoc of the workspace (`nail-app` embeds `ui/dist`).
- The nail-mime corpus snapshots carry `attachment_count`; a change to the facts regenerates them (review the diff).
- A theme change regenerates `crates/nail-api/fixtures/default-theme.json` (`NAIL_UPDATE_SNAPSHOTS=1 cargo test -p
  nail-config --test integration`, prettier, then `NAIL_UPDATE_SNAPSHOTS=1 cargo test -p nail-api`).
- Encrypted copies hide their subject: tests count the Sent folder against a baseline instead of matching subjects.
- The print view's `data-state` still reads `loading` when `window.print()` runs; e2e checks decoded images.
- Tests that fake a crash mid-send use the store directly (`claim_due_sends` far ahead, then
  `finish_send_with_copies`) on an entry sent with a far `send_at` (`tests/security.rs` `cut_short`).
