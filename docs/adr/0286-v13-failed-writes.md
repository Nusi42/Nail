# 0286 — Failed folder, label and Exchange writes: what Retry and Dismiss do

Status: accepted (2026-12-24)

## Context

ADR 0285 decides that failures of all four write queues count, and that Retry and Dismiss act on them. Building it
raised cases the decision left open.

## Decision

- **One implementation.** `nail-store` `write_failures.rs` counts, lists, retries and dismisses over
  `WriteQueue::ALL`; a queue adds only its local side. `RetryOp` and `RetryFailedOps` share it, and so does the access
  check (`Store::write_account`).
- **Retry shows the change again.** Between the failure and the Retry a label list or settings read may have restored
  the server's state. Label and Exchange writes are therefore applied locally again. This is skipped when a newer
  write of the same target waits, and undone when it is not possible any more (the target is gone, the name is
  taken); the queued write itself decides at the server.
- **Superseded writes go when the newer one succeeds**, also when the older one was retried while the newer one ran.
  "The same target" is the folder (for a new folder: the same parent and name), the label, the category (for a failed
  creation also its name, since the category is gone locally), the rule, the automatic replies, and for moves between
  Focused and Other each message.
- **A label or category the server never got** keeps its `local-…` id. Changing it creates it, and deleting it needs no
  request; both replace the failed creation. When the server lists a label of that name, the local one becomes it.
  Before, the unique tag made every label sync of the account fail.
- **Moves between Focused and Other** record where the server has each message (`ExchangeOp::Classify.previous`). A
  failure puts the messages back at once, because no later sync reports a message the server did not change.
- **A label that comes back** after a failed deletion gets its tag back on the messages Gmail lists under it
  (`gmail_messages.label_ids`).
- **Label writes replay one at a time**, as Exchange writes do, so that a change queued behind a creation uses the
  server's id.

## Consequences

- No schema change: `previous` is a new optional field of a stored payload. A move that failed before it existed is
  not put back.
- The status bar names the kind of change when a single one failed (`status-op-failed-in`).
