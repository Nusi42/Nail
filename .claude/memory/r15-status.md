---
name: r15-status
description: "Wave R15 (R14 follow-ups that touch data: snoozes kept across stops, Exchange Snoozed folder, PERMANENTFLAGS default, tags across accounts, Exchange PIM source, Gmail API for every new account, e2e load flakes; release 0.8.17): what was integrated (ADRs 0281-0283) and the pitfalls met"
metadata:
  type: project
---

**Integrated (ADR 0281 contract, 0282 core, 0283 UI and e2e), release notes "Nail 0.8.17":**

- Snoozes are stored in the transaction that queues their hiding writes: `Service::snooze_now` holds the scheduler
  lock from `SnoozeScheduler::plan` (no save) to the commit, then `take`; `triage::snooze_in_tx` is shared by
  `Store::snooze_hidden` (the `SnoozeMessages` request) and `apply_mail_batch_part` (`MailBatchPlan::snoozes`,
  `NewSnooze`). A failed part no longer deletes an existing snooze.
- Exchange: `nail_exchange::engine_glue::hidden_folder` finds or creates the hidden Snoozed folder (Graph
  `includeHiddenFolders` / `isHidden`, EWS shallow `FindFolder` / `PR_ATTR_HIDDEN`, which `FOLDER_SHAPE` asks for);
  the Exchange folder tree skips hidden folders and keeps the records of marked Snoozed folders
  (`exchange/snoozed.rs`). Wake-time keywords now go to Exchange as categories (`category_change` dropped them).
- IMAP: a SELECT without `PERMANENTFLAGS` keeps keywords (RFC 3501); EXAMINE without it stays unknown.
- Tags across accounts: `RemoteWrite::Append { tags }`, `transfer(…, tags)`; `carried_tags` / `TagTarget` decide
  them (user tags only). Moves inside one Exchange account and rule copies into Gmail / Exchange carry none yet.
- `ListPimSources` lists `exchange:<account>`; the UI's `sourceName` also falls back to the account's name.
- Review fixes: tags never fail the copy (IMAP sends the `APPEND` again without keywords on `NO` / `BAD`; Gmail / Graph / EWS
  log refused labels / categories and answer the new id); `carried_tags` uses `gmail::is_label_name` and
  `exchange::is_category_name`; `gmail::incoming_server` is the one Gmail API server (TS `GMAIL_INCOMING_SERVER`,
  `features/gmail/model.ts` `gmailIncoming`); the theme catalog checks built-ins once (`checked_builtins`, files in
  `Arc`); `[data-part="calendar-list"]` scrolls; `offersAdd` hides "Add to …" where nothing can be made.
- UI: the account setup always offers the Gmail API (`gmailIncoming`); `invalidateWhileLoading`
  (`features/pim/queries.ts`) cancels a query's first fetch before invalidating.
- e2e: `slowAnswers` (`support/slowCore.ts`) holds a core answer on every run; `waitUntilWorkWatches` before
  delivering mail on a fresh server; sweeps open with `openMail`.

**Pitfalls:**

- TanStack Query does not cancel a query's first fetch on `invalidateQueries`: an event that arrives during it is
  lost. Only the PIM handler uses `invalidateWhileLoading` so far (backlog row "Events during a first fetch").
- A test that reads a field "after Create" may read the old form until the core answers; hold the answer back
  (`slowAnswers`) to make the state in between visible on every run.
- A fresh `nail serve` IMAP account shows online before its first sync pass ends; mail delivered then waits for
  the whole pass.
- The pre-push check needs `ui/dist` (`npm run build`) in a fresh work folder (clippy / rustdoc of the Tauri app).
- A flake that loses a record across a stop was again a race in the code (record stored before its writes were
  queued), as the R14 draft flakes were.
- `nail-mcp` `writes.rs` `declining_the_form_leaves_the_decision_to_nail` failed once under load: the MCP form is
  sent after the confirmation is raised, and `still_pending` checked after a fixed 300 ms. It now waits for the
  client's question first (`Answering::asked_at_least`).
- `nail-proto-smtp` `implicit_tls_and_starttls` timed out (5 s) once in the full run: the TLS tests connected to
  `localhost`, and on Windows the connect to `::1` (nothing listens) retries about 2 s before 127.0.0.1, so each
  session took 2 s. SMTP and POP3 TLS tests now connect to `127.0.0.1` (the mock certificate names it).
- e2e `icalTime` dates are UTC: shortly after local midnight the UTC date is yesterday's, so an event "today" lands
  outside a week view that starts today (`r7-p3-tasks` declined test). Pages in the machine's time zone that need
  the local day pass `icalTime(days, hour, minute, "local")` (local day and local wall-clock hour); pages run in
  UTC or on a controlled clock keep UTC.
- A folder's keyword support is mostly unknown (`None`: only hidden Snoozed folders get a `SELECT`), so an IMAP
  target can refuse an APPEND's keywords: anything optional sent along with an upload needs a retry without it.
- Mock helpers for refusals: `MockImapServer::refuse_append_keywords`, Graph `Mailbox::refuse_message_categories`,
  EWS `InjectedFault` on `UpdateItem`, Gmail `InjectedError` on `POST /labels`.
