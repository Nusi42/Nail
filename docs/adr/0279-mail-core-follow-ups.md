# 0279 — R14 P1: keyword support, wake-time labels, drafts on the server, flaky core tests

Status: accepted (2026-12-05)

## Context

ADR 0278 fixed the contract of wave R14. Building it (package P1, core mail) needed a few decisions the contract
left open, and the two flaky core tests named there had causes in the code.

## Decision

1. **`PERMANENTFLAGS` and `EXAMINE`.** `nail-proto-imap` `FolderStatus::keeps_keywords` is `Some(true)` when the
   untagged `PERMANENTFLAGS` lists `\*`, `Some(false)` when a `SELECT` lists flags without it (only the listed
   keywords persist, so a new wake-time keyword would be lost), `None` when the server sent none. A read-only
   `EXAMINE` without `\*` gives `None`: servers list no permanent flags there. The sync opens folders with
   `EXAMINE`, so it records only `Some` values (`folders.keeps_keywords` keeps the last fact) and opens a hidden
   Snoozed folder whose fact is not known yet once with `SELECT` (again at each sync while the server sends no
   `PERMANENTFLAGS`).
2. **When the sweep runs.** Besides the first poll after a start and a forgotten snooze, the snooze poll sweeps
   when a hidden Snoozed folder becomes one it may read (the sync just learned that the server keeps keywords
   there), so a fresh installation does not wait for a restart.
3. **Wake writes another installation made moot.** No new replay rule was needed: every engine already treats a
   write whose message is gone as done (IMAP `UID STORE` / `UID MOVE` of a UID that is gone answer `OK`, Graph
   maps 404 to `WriteOutcome::Gone`, Gmail labels stay on a message that moved), and Graph / Gmail deletes of a
   label or category that is gone succeed. Tests pin it: two cores on one mock IMAP server
   (`snooze_restart.rs`), a category delete answered 404 (`exchange.rs`).
4. **Wake-time label clean-up waits for a complete listing.** The message counts that tell "no stored message
   carries it" are complete only after a whole sync (Gmail: a history cursor; Exchange: `last_sync_at`), so the
   clean-up skips an account until then; it reads the counts only when a label or category has a wake-time name.
5. **The flowed backfill** reads every row with a body once, parses only raw mail that has a `format=flowed`
   part, and writes a preview and search entry only where the decoded preview differs (`nail-store`
   `body_rows_after` is shared with the facts backfill).
6. **Drafts on the server.** `APPEND` carries `\Draft` (all system flags, through `MessageFlags::to_imap`): Nail's
   copy of a saved draft lost it, so after the next sync `EditDraftMessage` read it as received mail (drafts
   safety, ADR 0230) and started a second draft. The draft's pointer to its new server copy is written before
   the local copy (each is its own store transaction), so a reader that lists the copy finds its draft. Both
   were the causes of the flaky `m1b` drafts tests (`nails_own_draft_copy_continues_its_draft`,
   `a_draft_from_another_client_is_imported_and_replaced_on_save`,
   `a_draft_without_message_id_is_replaced_by_nails_copy_at_once`); `composer.rs`
   `a_draft_copy_is_findable_from_the_moment_it_is_listed` injects the reader between the two steps.
7. **`mcp_mail` search total.** The test waits only for the work Inbox; the account's other folders are still
   indexed between two calls. The test now compares a total with pages read while the index stood still (a
   test fix: a total that grows during a sync is correct).

## Consequences

- Stray mail in a hidden IMAP folder comes back only where the server allows new keywords there.
- Other mail programs see Nail's draft copies as drafts.
- Seen while testing, not changed here: against the mock Graph server, snoozing an Exchange message fails its
  move into the hidden Snoozed folder ("the target folder is not an Exchange folder": nothing creates that
  folder on Exchange, unlike IMAP's `ensure_snoozed_folder`). To be checked and, if real, a backlog row.
