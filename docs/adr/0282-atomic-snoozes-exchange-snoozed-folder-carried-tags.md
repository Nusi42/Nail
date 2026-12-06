# 0282 — R15 P1: atomic snoozes, the Exchange Snoozed folder and carried tags

Status: accepted (2026-12-05)

## Context

ADR 0281 (R15 contract) found that a snooze poll or a stop between storing a snooze record and queuing the writes
that hide its message forgets the snooze, and fixed the rules for the Exchange Snoozed folder, IMAP servers without
`PERMANENTFLAGS`, tags of mail moved or copied into another account and the Exchange PIM source. This ADR records
how the core implements them and the decisions the contract left open.

## Decision

1. **One transaction per snooze.** `SnoozeScheduler::plan` (`nail-triage`) plans a snooze without touching the store;
   `SnoozeScheduler::take` schedules entries the caller stored. `Service::snooze_now` (`nail-core` `snooze.rs`) holds
   the scheduler lock from the plan to the commit: it plans, turns the triage ops into queue operations
   (`junk::triage_operations_in`, the blocking form of `triage_operations`), lets the caller store the records with
   the operations in one store transaction, then takes the stored entries. `SnoozeMessages` commits through
   `Store::snooze_hidden`; a snooze mail action commits through `Store::apply_mail_batch_part`, whose
   `MailBatchPlan::snoozes` stores the records in the part's own transaction (records of messages gone in the
   transaction are left out). Both share `triage::snooze_in_tx`. A failed commit stores and schedules nothing, so the
   mail action path no longer forgets snoozes after a failed part (which also dropped an earlier snooze of the
   message). A snooze that only repeats a stored one plans no write and stores its record alone.
2. **Exchange Snoozed folder.** `nail_exchange::engine_glue::hidden_folder` holds the rule both engines follow
   (find the hidden top-level folder of the name, else create it hidden; a lost create race answers the winner; a
   visible folder of the name is the user's: `Conflict`). Graph lists with `includeHiddenFolders=true` and creates
   with `isHidden: true`; EWS lists with a shallow `FindFolder` below `msgfolderroot` and creates with
   `PR_ATTR_HIDDEN` (`types::ATTR_HIDDEN`), and its hierarchy skips folders with that property (the property is
   part of `FOLDER_SHAPE`). The core (`exchange/snoozed.rs`) records the answered id as the local folder's Exchange
   folder record when a move into the folder is replayed, and each sync pass of the own mailbox looks the folder up
   without creating it (one listing while the account has no record). The hierarchy never removes or rewrites the
   record of a folder marked as a Snoozed folder; its own sync removes it when the server folder is gone.
3. **Wake times as Exchange categories.** The replay of a flag change kept only names that are category names, which
   left out the wake-time keyword (it starts with `$`), so another installation could not follow an Exchange
   snooze. Wake-time keywords are now written as categories too (ADR 0272 meant them to be); other system keywords
   (`$Snoozed`, junk verdicts) stay local as before.
4. **No `PERMANENTFLAGS`.** `keeps_keywords` answers `Some(true)` for a `SELECT` without it, `None` for an
   `EXAMINE`.
5. **Carried tags.** `RemoteWrite::Append` carries `tags` (the engines store them as Gmail user labels, created when
   missing, or as Exchange categories, set after the create); `nail_exchange::transfer::transfer` takes them.
   `api_moves::flags_and_tags` answers the flags and `carried_tags` for an API target; an IMAP `APPEND` (a
   cross-account move, or an `AppendMessage` such as a rule's copy) sends the row's carried tags as keywords, none
   where the target folder keeps only listed keywords, and again without them when the server refuses them.
   Refused labels or categories never fail the copy (ADR 0281 §4). Sent copies and drafts have no tags, so they
   carry none.
6. **Exchange PIM source.** `ListPimSources` lists `exchange:<account>` for each Exchange account after the
   configured sources (name: the account's display name, else its address; enabled with the account).

## Consequences

- The R14 queue wait in `snooze_restart.rs` is gone; tests stop Nail at each step of a snooze and run snoozes while
  the poll runs every 50 ms.
- Exchange snoozes round-trip against the mock Graph and EWS servers, and a second installation follows them.
- One extra folder listing per Exchange sync pass while an account has no Snoozed folder record.
