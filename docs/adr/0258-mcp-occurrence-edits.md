# 0258 — MCP: occurrence edits start from the occurrence, the split series is reported

Status: accepted (2026-12-01)

## Context

Running the calendar, contact and task tools through a real MCP client against the real core (not the test fake)
showed two gaps in `update_event` on repeating events:

- With `scope: "this"` or `"this-and-following"` the edit started from the series' fields, whose start is the first
  occurrence. The core takes the fields it gets as the occurrence's (or the new series') fields, so renaming one
  occurrence moved it to the series' first day, and changing "this and following" from the fourth week on made the
  new series start on the first day again, doubling the first weeks.
- A `this-and-following` edit splits off a new series with a new id, but the result named no id, so an agent could
  not change the new series without listing the calendar again.

The user manual also said every agent change can be undone; calendar, contact and task changes have no undo in the
Client API.

## Decision

1. **An occurrence's edit starts from what it shows.** `update_event` takes the fields to keep from the occurrence:
   for `this` its override, else the series' fields moved to the occurrence
   (`nail_ical::edit::occurrence_fields`); for `this-and-following` the series' fields moved to the occurrence
   (`nail_ical::edit::series_fields_at`, the same move `split_series` makes). Fields the agent leaves out keep those
   values.
2. **The split series is in `created`.** A write result's `created` also lists the series an `update_event` of the
   following occurrences split off. The tool description says so.
3. **The manual says what can be undone.** Agent changes go through the operation queue like the user's; calendar,
   contact and task changes have no undo.
4. **Real-core MCP tests for PIM.** `crates/nail-core/tests/mcp_pim.rs` runs the PIM resources and tools through a
   real MCP client against `demo-multi` (mock CalDAV / CardDAV, IMAP and SMTP): ids stay valid after the CalDAV /
   CardDAV write-back, reads right after writes, idempotency keys, grants, invitations and confirmations.
