# 0281 — R15 contract: lost snoozes, Exchange Snoozed folder, PERMANENTFLAGS default, tags across accounts, Exchange PIM source

Status: accepted (2026-12-05)

## Context

Wave R15 closes the R14 follow-ups that touch data (`docs/plan.md` section 10, "Wave R15"; the matching rows of
`docs/backlog.md`): the snooze-restart flake, snoozing Exchange mail, IMAP servers without `PERMANENTFLAGS`,
keywords on APPEND, the Exchange calendar group name, the Gmail API for every new account and two e2e flakes under
sweep load. This ADR records what the investigation found and fixes what the two parallel packages (P1 core, P2 UI
and e2e) build against. The shared helper, the engine slot and the generated constant below exist already (this
contract); the packages wire them.

## Decision

### 1. Snoozes lost between their record and their writes (P1)

**Finding.** `nail-core` `tests/snooze_restart.rs` was run without the queue wait R14 added (in 16 parallel copies
of the whole file, `--test-threads 4`, and in 12 parallel copies of the one test): 28 of 128 file runs failed, in
`pending_snoozes_survive_restarts_and_wake_on_time` and in three other tests of the file. A temporary trace in
`snooze.rs` `rebind_moved` showed the same cause in every failure: the snooze poll **forgot** the new snooze while
its message was still in the Inbox with no queued write. The R14 wait did not help: the failures happen before the
point where the test waits, mostly at the first `ListSnoozed` right after the snoozes.

**Cause.** `Service::plan_snooze` stores the snooze records (the scheduler persists them) in one blocking call and
releases the scheduler lock; `run_triage_ops` applies the local move into the hidden folder and queues the writes
in a later, separate call. A snooze poll that runs in between (`poll_snoozes` → `rebind_moved`) sees a record
whose message is outside the hidden folder with no queued write, which is exactly how a snooze looks that another
installation woke (R12, ADR 0272), and forgets it. Then the writes are queued and the message is hidden anyway.
The row was never missing: `ListSnoozed` skips a record it cannot show, and here the record itself was gone.

**What can be lost.**

- The snooze's own facts: the next poll adopts the hidden message again from its wake-time keyword (ADR 0272) as
  another installation's snooze, so it keeps its time but returns to the **Inbox**, not the wake folder the user
  chose.
- **The message itself, for the user**, on an IMAP server that does not keep the wake-time keyword (its
  `PERMANENTFLAGS` lists keywords without `\*`): nothing adopts it and the sweep does not run there (ADR 0278), so
  the message stays in the hidden Snoozed folder and never comes back. It is still on the server, but Nail never
  shows it.
- A stop between the two calls (closing Nail, a crash) leaves a record without writes: the next start forgets it
  and the message stays in the Inbox. The snooze is lost silently; the mail is not.

**Rule (P1).** Snoozing is atomic, as waking is (ADR 0049, `Store::wake_snoozed`): the snooze records are stored
in the **same store transaction** that applies and queues the writes that hide the messages (`$Snoozed`, the
wake-time keyword, the move into the hidden folder). P1 adds the store call next to `wake_snoozed` in `nail-store`
`triage.rs` (e.g. `Store::snooze_hidden(&[SnoozeRecord…], &[Operation]) -> Result<Vec<Enqueued>>`), and the
scheduler takes the new entries in memory only after that commit, under the scheduler lock held from the plan to
the commit, so no poll sees a record without its writes. When the transaction fails, nothing is stored or queued
and the request fails. `nail-triage` gains what the scheduler needs for this (plan a snooze without saving, take
the committed entries). The rule in `rebind_moved` stays: a record whose message left the hidden folder with no
queued write was woken elsewhere.

**Tests (P1).** The R14 queue wait in `pending_snoozes_survive_restarts_and_wake_on_time` goes (the cause was in
the code). A test stops the service at each step of a snooze (the transaction refused; committed with the move
still queued; the move done on the server before its operation finished; finished) and checks after the restart
that the snooze is listed with its time and wake folder, or, for the refused transaction, that nothing is stored
or queued and the message is still visible. A test runs snoozes while the poll runs (short `snooze_poll`) and finds
no snooze forgotten and every wake folder kept.

### 2. The Exchange Snoozed folder (P1)

1. **Same folder rule as IMAP.** `junk.rs` `snoozed_folder` keeps choosing the hidden folder's name locally (the
   first of `snoozed_folder_names()` not taken by a listed folder) and marking it. On Exchange the server folder
   is found or created when the first move into it is replayed, as `ensure_snoozed_folder` does on IMAP: the
   Exchange executor calls `ExchangeMailEngine::hidden_folder(mailbox, name, create: true)` (`nail-api`
   `exchange/engine.rs`, this contract; default `unsupported`) and records the answered remote id as the local
   folder's Exchange folder record, so the move and later syncs find it ("the target folder is not an Exchange
   folder" goes).
2. **Hidden on the server.** Graph creates it with `isHidden: true` and finds it with
   `GET …/mailFolders?includeHiddenFolders=true` (top level); EWS creates it with the extended property
   `PR_ATTR_HIDDEN` (tag `0x10F4`, Boolean) `true` and finds it with a shallow `FindFolder` under `msgfolderroot`.
   Other clients do not list it; Nail's own folder list hides it by its mark, as on IMAP.
3. **Two installations.** The engine answers an existing **hidden** top-level folder of that name (compared
   case-insensitively) before it creates one, and a create that loses a race answers the folder that won, so both
   installations share one folder. A visible folder of that name is the user's: never used (a create fails with
   `Conflict`). Each Exchange sync pass also looks the folder up without creating it (`create: false`), so an
   installation that never snoozed follows the other's snoozes (ADR 0272) and syncs the hidden folder's items, which
   the folder hierarchy leaves out.
4. **Tests:** snoozing and waking Exchange mail round trips against the mock Graph server and the mock EWS server;
   two installations share one hidden folder; the folder is created hidden.

### 3. No `PERMANENTFLAGS` means all flags persist (P1)

RFC 3501 §7.1: a server that sends no `PERMANENTFLAGS` lets the client assume that all flags can be changed
permanently. `nail-proto-imap` `client.rs` `keeps_keywords` answers `Some(true)` for a read-write open (`SELECT`)
without `PERMANENTFLAGS`; a read-only open (`EXAMINE`) without it stays `None` (it says nothing). So
`learn_keyword_support` learns the answer with one `SELECT` and no longer repeats it at every sync, and the sweep
runs on such servers. `stray_mail_stays_where_the_server_reports_no_permanent_flags` turns into a test that the
mail returns.

### 4. Tags of mail copied or moved into another account (P1)

1. **One rule.** `nail_api::keywords::carried_tags(keywords, TagTarget)` (this contract) answers the tags a
   message takes along: its user tags (never a system keyword, ADR 0269, so `$Snoozed`, wake-time keywords and junk
   verdicts never travel), each once (ASCII case-insensitively, first spelling wins), in order, as the target can
   store them. `TagTarget::Imap { keeps_keywords }` takes only valid keywords (`is_imap_keyword`, now the IMAP
   client's one keyword check too) and none when the target folder keeps only listed keywords (`Some(false)`; `None`
   counts as keeping them, §3). `TagTarget::Gmail` takes only names Gmail can store as user labels
   (`nail_api::gmail::is_label_name`, the rule of `GmailLabelSettings::issues` the engine also uses);
   `TagTarget::Exchange` only names Exchange can store as categories (`nail_api::exchange::is_category_name`,
   the rule every Exchange tag write uses). Review fix: one definition per target, no second rule here.
2. **Per target engine.** IMAP: the `APPEND` of a cross-account move or copy (`replay.rs` `append_to_account` /
   `append_once`) sends the carried tags as keywords beside the system flags (`keeps_keywords` of the target
   folder from the store). Gmail: each carried tag becomes a user label of that name on the inserted message,
   created when missing (as tagging does). Exchange: each carried tag becomes a category of the new item (as
   tagging does). P1 adds the tags to `RemoteWrite::Append` (from IMAP / POP3 / local sources, `api_moves.rs`
   `append_raw`) and to `nail_exchange::transfer::transfer` (API to API moves); the module note "tags are not
   carried over" goes.
   **Tags never fail the copy (review fix).** IMAP: when the server refuses the `APPEND` with the carried
   keywords (`NO` / `BAD`), it is sent once more without them (`replay.rs` `append_once`), since a folder's
   keyword support is mostly not known (`None`). Gmail: a label that cannot be created is logged and the message
   is inserted without the carried labels. Graph and EWS: the item is created first; a refused category write is
   logged and the append still answers the new id, so no failed operation leaves a stray copy behind.
3. Sent copies, drafts and the other uploads of Nail's own messages carry no tags (they have none).
4. **Tests:** a cross-account move and a copy keep their tags against the mock servers for IMAP → IMAP, IMAP →
   Gmail, IMAP → Exchange and Exchange → Gmail; system keywords never arrive. Targets that refuse the keywords,
   labels or categories still get the mail, without them (`tags_across_accounts.rs`, each engine's tests).

### 5. The Exchange PIM source (P1; P2 for the UI fallback)

`ListPimSources` lists, after the configured sources, one source per Exchange account: id
`nail_api::exchange::exchange_pim_source_id(account)` (`exchange:<account>`), kind `exchange`, **name = the
account's display name** (`AccountConfig::name`, else its email address), `account_id` the account, `enabled` the
account's, `config: null`, state, last sync and error from the source's stored record (`source_view`). The UI mock
already lists the same (`features/exchange/mockSeed.ts`). P2: `CalendarList` names a group whose source is missing
or has an empty name after the group's account (`useAccounts`), so the heading never stays empty. Review fix: a
group in which nothing new can be made (an Exchange account) shows no "Add to …" menu (`offersAdd`), and the
calendar list scrolls in its sidebar row instead of drawing over "Due this week".

### 6. The Gmail API for every new account (P2)

`GMAIL_API_HOST` (`nail_api::gmail`) is generated into `constants.ts` (this contract; the Gmail mock seed and the
account tests use it). The server editor (`widgets/forms.tsx` `protocolChoices`) offers the Gmail API
(`server-protocol-gmail`) for every **new** IMAP / POP3 account, not only when discovery proposed it; switching to
it sets the host to `GMAIL_API_HOST` and its default port (`DEFAULT_PORTS.gmail`). An account that exists keeps its
kind. Review fix: the whole Gmail API incoming server has one definition, `nail_api::gmail::incoming_server`
(discovery's Gmail proposal), generated as `GMAIL_INCOMING_SERVER` with an empty username; the UI's
`gmailIncoming` (`features/gmail/model.ts`, also used by the mock seed) fills in the address. The "Settings
found" radios mark only a proposal of the server being edited (`markedProposal`).

### 7. e2e flakes under sweep load (P2)

`r13-p2-fixes` ("groups close question", "recent mail on an open contact card follows new mail") and the
`a11y-windows` High contrast theme editor step fail only next to the long sweep specs. P2 finds the cause (run them
beside the sweeps, read the trace) and fixes it in the code or the test's synchronisation, not by a longer
timeout; the cause goes into the package's ADR.

### 8. Slots and ownership

- **P1 — core:** `nail-core` `snooze.rs`, `junk.rs` (snoozed folder), `replay.rs`, `api_moves.rs`, `exchange/`
  (executor, hidden folder sync), `pim/sources.rs`, `sync.rs`; `nail-store` `triage.rs`; `nail-triage`
  `snooze.rs`; `nail-proto-imap` `client.rs` (§3), `write.rs` if needed; `nail-proto-graph`, `nail-proto-ews` and
  their mock servers (`testing/`), `nail-exchange` `transfer.rs` and the engine glue, `nail-proto-gmail` (labels on
  insert), `nail-api` `engine.rs` (`RemoteWrite::Append` tags); tests in `crates/nail-core/tests/`
  (`snooze_restart.rs`, Exchange and cross-account tests); `userDocs/en` (junk / snooze page, moving mail).
- **P2 — UI and e2e:** `ui/src/widgets/forms.tsx` and the account setup, `ui/src/features/pim` (`CalendarList`,
  `calendarGroups.ts`), `e2e/tests/r13-p2-fixes.spec.ts`, `e2e/tests/a11y-windows.spec.ts`, `e2e/support`, new
  `e2e/tests/r15-p2-*.spec.ts`; `locales/en/*.ftl` if a text is needed; Vitest.
- **Release notes:** the items under "Nail 0.8.17" in `userDocs/en/release-notes.md` and the `[Unreleased]`
  entries of `CHANGELOG.md` are written by this contract; packages adjust their wording only if behaviour differs.
- No new crates, features or locale files are needed: both packages work in existing ones.

## Consequences

- A snooze is never forgotten because a poll or a stop fell between its record and its writes; the message comes
  back on time to the folder the user chose.
- Exchange mail can be snoozed; the hidden folder is shared by every installation and invisible to other clients.
- IMAP servers that say nothing about `PERMANENTFLAGS` get the snooze sweep, and their hidden folder is selected
  once.
- Tags survive moving or copying mail between accounts wherever the target can store them.
- Exchange calendars show their account's name as the group heading.
