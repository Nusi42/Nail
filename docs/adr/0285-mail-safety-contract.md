# 0285 — Mail safety: rules in their old form, copies of a move, failed writes of every queue

Status: accepted (2026-12-24)

## Context

`docs/plan.md` "V1 — Mail safety" closes four gaps: Sieve rules while uploads fail, moves of mail without a
Message-ID into another account, failed folder / label / Exchange writes nobody counts, and encrypted attachments
over MCP. This ADR fixes what the packages build against. The types, columns and accessors named here exist with
tests; behaviour is unchanged until the packages wire them.

What the code did before:

- **Sieve.** `sieve_state.server_rules` kept only the ids of the last upload. The digest of what was uploaded was
  forgotten after a failure, so Nail could not say which rules changed since. A message is handled by the script that
  is active when the server **delivers** it, but the arrival rules decided by the script known when Nail **fetches**
  it: a rule moved to or from the server between the two ran twice or not at all.
- **Moves.** `replay.rs` `append_once` looks for an earlier copy only when `op.attempts > 1` and the mail has a
  Message-ID. The user's Retry sets the attempts to 0, so a lost answer followed by Retry files a second copy.
- **Other queues.** `folder_ops`, `gmail_label_ops` and `exchange_ops` stored only a text of the failure;
  `OpsSummary.failed` and bulk Retry / Dismiss covered message writes alone (ADR 0231).

## Decision

### 1. Rules still running in their old form (V1-1)

**What is kept of an upload.** Not the script and not the rules' text: `sieve_state.history` (JSON,
`nail_store::SieveHistory`) replaces `server_rules`. It lists the last 32 scripts, oldest first, each with the time it
became active, whether the server confirmed it, its rules as `UploadedRule { id, name, digest }` and, for an
unconfirmed one, the places (host, port, script name) it was sent to. The digest
(`rule_digest`) covers triggers, scope, conditions and actions; not the name, the switch or the line in `rules.kdl`.
Uploads recorded before schema v36 have ids only; the core uploads such a script once more, so that
later edits can be told (V1-1).

**What counts.** `SieveHistory::stale(rules)` compares the last confirmed script with the rules on disk and gives
`StaleServerRule { rule_id, name, change }` for the status field `SieveAccountStatus.stale_rules`:

| Change | When |
| --- | --- |
| `deleted` | neither the id nor a rule under a new id with the same digest is in `rules.kdl` |
| `disabled` | the rule is switched off |
| `edited` | the digest differs (never claimed for an upload without digest) |

A new name or a new order is not a change. A folder or alias that a rule refers to, the vacation answer and Exchange
inbox rules are out of scope. The core also fills `SieveAccountStatus.rules` with these rules as the server runs
them (placement `server`, the reason names an edit or a rule that is switched off); the UI only renders both lists.
The status fills the field in every state but `in-sync`, as long as the server still
holds a script, so it does not flicker during retries; after a successful upload the list is empty by itself.

**How arrival rules treat them.** Rule identity is the id, or the same digest: a rule renamed by hand without an `id`
gets a new id from its new name, but does what the server still runs. (Renamed and edited at once, it counts as a
new rule.) A rule that ran, or may have run, on the server for a
message is left out for that message, **whatever its form on disk is now**. `SieveHistory::ran_at(rule, delivered)`
answers it:

- `rule_inbox.delivered_at` (new, `nail_store::Arrival`) carries the server's delivery time (IMAP `INTERNALDATE`);
  unknown means "now".
- Every script active within `SIEVE_CLOCK_SLACK_SECS` (120 s) of the delivery counts, so differing clocks lead to a
  rule that does not run, never to one that runs twice.
- An unconfirmed script counts beside the confirmed one it may have replaced.

The price is accepted: near a change of scripts a rule may not act on a message, which the user can repair with a
manual run; two actions on one message cannot be taken back. A rule edited or created while uploads fail runs
in its new form only if the server does not run it at all: a new rule therefore works at once on this computer, an
edited one keeps its old effect until the upload succeeds, and the status says so.

**Uploads with a lost answer.** `Store::start_sieve_upload` records the script as unconfirmed before the first
command that may change the active script; `record_sieve_upload` confirms it; `drop_sieve_upload` forgets it when the
server is seen to still hold the earlier script (or refused the new one). An attempt that joins an earlier lost one
does not forget the rules only that one had. Every place an unconfirmed upload went to counts as holding the script
(`SieveRecord::places`): switching ManageSieve off, moving the script and deleting the account remove it there too.
`clear_sieve_upload(account, place, now)` records that it left a place, and "no script" once it left every one; it
keeps the history for mail delivered before. A crash leaves the unconfirmed entry, so everything is
known after a restart.

### 2. What a move records before it files a copy (V1-2)

`op_queue.copy_attempt` (JSON, `nail_store::CopyAttempt`, read as `QueuedOp.copy_attempt`) holds the state of the
target just before the first attempt. It is written with `Store::record_copy_attempt` **before** the copy is sent; if
that fails, nothing is sent and the operation is retried later. It stays through retries, restarts and the user's
Retry, and goes when `update_op` replaces the operation (the copy is filed, the deletion remains). The presence of the
record, not the number of attempts, says that a copy may exist. It applies to every operation that files a copy on
another server (moves between accounts and `AppendMessage`).

- **IMAP:** `Imap { uid_validity, uid_next }` from the `SELECT` / `STATUS` of the target folder. Candidates are the
  messages with a UID of at least `uid_next`.
- **Gmail and Exchange:** `Api { baseline }`, a mark only the engine understands. Gmail: the mailbox's history id;
  candidates are the messages `history.list` reports as added since. Exchange: the folder's delta cursor; candidates
  are the items the delta lists after it (ADR 0286).

A retry with a record looks at the candidates: the Message-ID where there is one, else the size and then the content.

| Found | Result |
| --- | --- |
| exactly one identical candidate | it is the copy: go on with the deletion of the source |
| none | file the copy again; the record stays as it is |
| several, or an identical message while the mark is no longer valid (UIDVALIDITY changed, history expired) | cannot tell |

"Cannot tell" fails the operation for good with `ErrorCode::Conflict` and a localized text: the source stays, the
failure counts in the summary, and nothing is filed or deleted. An invalid mark without any identical message files
the copy again with a new mark. Servers may change a message while filing it (line ends, added headers), so the
comparison ignores what the engine is known to change; when unsure, the messages are different, which leads to a
duplicate and never to a loss.

Operations queued before v36 have no record; for them the search by Message-ID of today stays. Dismissing a failed
move leaves both servers as they are, and the local rows follow them (ADR 0286).

### 3. Failed writes of the other queues (V1-3)

**Identity.** `nail_api::WriteQueue` (`message`, `folder`, `gmail-label`, `exchange`) is the one definition of the
queues and of their operation ids (`op_id` / `parse_op_id`: `op-7`, `folder-7`, `gmail-label-7`, `exchange-7`; the id
formats are unchanged). `OpFailure.queue` tells the UI what kind of change failed.

**Recording.** The three tables get `error_code` and `error_localized` like `op_queue`; their outcomes carry
`nail_store::OpError`, stored by one shared function. `Store::failed_writes(account)` lists the failures of all four
queues, the newest first. A failure from before v36 has no class and reads as `internal`.

**Rules for the package.**

- *Counted:* `OpsSummary` counts pending and failed writes of all four queues per account; `newest_failure` is the
  newest over all of them.
- *Superseded:* a later write that succeeded on the same target (the same label, category, rule or folder, or the
  automatic replies) removes an older failed one, so Retry can never bring back an older value.
- *Retried:* `RetryFailedOps` sets the failed rows back to pending with 0 attempts, keeps their order and wakes the
  account's engine; `Queued` answers the ids of all queues. `RetryOp` accepts an id of any queue. The access check
  for remote and MCP callers resolves the account through the same id.
- *Dismissed:* `DismissFailedOps` deletes the rows and starts a sync of the accounts; after it the local state equals
  the server's. Folder changes changed nothing locally. A Gmail label that was only created locally goes with its
  tag; a changed or deleted label is marked synced, so the next label listing restores it. A failed Exchange write
  already rolled back or marked its record as synced when it failed; retrying a category creation inserts the
  local category again from the payload.

There is no request to dismiss a single failure: the UI lists none.

This replaces the part of ADR 0231 that limits Retry, Dismiss and the failed count to message writes.

### 4. Encrypted attachments over MCP (V1-4)

No contract type and no new `nail_mcp::CoreAccess` call is needed. `CoreData::attachment` uses the requests
`GetMessage` and `GetMessageAttachment`, which `nail-core` `attachments.rs` answers and which number the parts as the
reader does. Headers alone do not tell whether a message is encrypted, so without the `encrypted` grant a body synced
headers-only is downloaded before the grant is checked, and an attachment call never decrypts a body it had to
download itself. Whether a forward needs the `attachments` grant is decided by the message as the reader shows it,
not by its summary.

### Slots

Shared files were split only where two packages would have edited the same one:

| Package | Files |
| --- | --- |
| V1-1 | `nail-store` `sieve_history.rs` and the Sieve part of `triage.rs`; `nail-core` `sieve.rs`, `rules.rs` (arrivals); `ui/src/features/sieve/`; `sieve.ftl` |
| V1-2 | `nail-store` `copy_attempt.rs`; `nail-core` `replay.rs`, `api_moves.rs`; the engines' search and fetch helpers |
| V1-3 | `nail-store` `write_failures.rs`, `folder_ops.rs`, label and Exchange queue accessors; `nail-core` `ops_summary.rs`, `folders.rs`, `gmail_labels.rs` (split from `gmail.rs`), `exchange/ops.rs` (split from `exchange/sync.rs`); `ui/src/api/mockOps.ts` |
| V1-4 | `nail-mcp`; `nail-core` `attachments.rs`, `mcp.rs` |

## Consequences

- Schema v36: `sieve_state.history` (filled from `server_rules`, which is dropped), `rule_inbox.delivered_at`,
  `op_queue.copy_attempt`, `error_code` / `error_localized` on three queues.
- The history costs a few hundred bytes per script. When more than 32 scripts were uploaded, the oldest one kept
  stands for the ones dropped before it.
- A rule may skip a message near a change of scripts, and a move may end as a visible failure although its copy
  was filed. Both are the safe side of an answer Nail cannot know.
