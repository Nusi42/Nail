# 0261 — Undo of calendar, contact and task changes

Status: accepted (2026-12-01)

## Context

The R9 contract (ADR 0259) gave every calendar, contact and task save an optional undo (`PimUndo` on `EventSaved`,
`TaskSaved`, `ContactSaved` and `PimDeleted`), the request `UndoPimChange` with its question when mail went out, and
the table `pim_changes` (schema v28), which may still change before the release. What remained open:
how a write knows which items it touched, how one write that runs as several requests (an agent's task changed and then
completed, an event and its invitations) becomes one change, how an undo brings back an item whose server delete
already ran, and how an undo keeps the attendees out of it when the user says so although the server (Exchange,
RFC 6638 CalDAV) mails them on every write.

## Decision

1. **Recorded at the three write paths.** The write requests (create, update, move and delete of events, tasks and
   contacts) run with a task-local recording (`nail-core` `pim/undo.rs`). `Service::save_item`, `delete_item` and
   `move_item`, which every one of them goes through, note each item with its stored version (parsed and raw) before
   the first write. After the request the touched items, with a digest of what the change left, become one change;
   the answer names it. Scheduling (answers, cancellations), sync, imports and merges never record. Contact groups are
   recorded only as part of a change, never on their own.
2. **Schema v28 as three tables.** `pim_changes` keeps one row per change and names its main item (the request's, the
   first written for a create) and what was done to it; `pim_change_parts` holds every touched item in write order with
   its sealed previous version (`before`, `NULL` = created) and `after_digest` (`NULL` = deleted); `pim_quiet_ops` lists
   queued writes of an undo that must not mail attendees. Changes past `PIM_UNDO_SECS` are purged with the next
   record, at start and daily (`Store::purge_pim_changes`), and with their collection when a source, account or
   calendar is removed, so the sealed previous versions never outlive their data. The window has one rule for mail
   batches and PIM changes (`nail_store::undo_open` / `undo_until`: undoable while `created_at + window > now`).
3. **One call, one change.** Each activity-log row (one MCP tool call, one plug-in write call) undoes exactly what
   that call did. The MCP write path (`nail_mcp` `Shared::execute`, shared by tools and plug-in writes) passes the
   change its earlier requests recorded to each later request (`McpData::write` / `CoreAccess::handle_write`
   `joins`, then `pim::handle_as`); the store records that request's items into it (`NewPimChange.joins`) when the
   change is the same actor's, not undone, and every item it shares was left as the new request found it (the
   digests match), otherwise as a change of its own. Separate calls never join, however close in time: an agent's
   `update_event` right after its own `create_event` is undone without deleting the event. The local user's and a
   remote session's saves never join either. (First built as a 2 s time window, `PIM_CHANGE_MERGE_SECS`, which
   joined separate calls; replaced by grouping on the call.)
4. **Changed since = another digest.** The digest is a SHA-256 of the parsed item without what the store recomputes or
   the sync changes without a change (`sync`, `updated_at`, `read_only`, subtask, group and link lists) and the iTIP
   `sequence`, which an undo's own restore raises. An undo whose
   items no longer match is refused with `pim-undo-issue-changed-since`; it never overwrites a newer version. The undo
   checks before it asks or writes, and every store write of the undo (restore, delete, move back) checks again in its
   own transaction against the digest it expects (`UndoWrite`): a sync, an agent or another session that wrote in
   between makes it stop with the same answer. An undo that stops after some of its writes stays undone as far as it
   got (a retry would find those items changed); one that wrote nothing can be tried again.
5. **Undo runs backwards through the queue.** Created items are deleted, earlier versions written back like an edit (an
   event's `SEQUENCE` above both versions, so attendees take an update as news); a moved item is moved back first. A
   deleted item comes back with `Store::restore_pim_item`: a server delete not started is dropped (the server still has
   the item), after one that started the upload makes a new resource.
6. **Mail, never silently.** A change has its mail sent when `SendInvitations` mailed the event (its newest change) or
   when the event is a meeting the user organizes in an Exchange calendar (Exchange mails on every write). Such an undo
   asks first. With `send_update: true`, Nail sends through the scheduling paths: a cancellation for a created meeting
   (`CancelMeeting`), a cancellation to attendees the change added and an update with the restored version to the
   others (`SendInvitations`); Exchange mails them itself when the writes replay. With `false` the writes are quiet:
   CalDAV events are written `SCHEDULE-AGENT=CLIENT`, and the Exchange replayer sends nothing for a quiet operation.
7. **Who may undo.** The local user undoes any actor's change; another actor only its own (the core's
   `pim::handle_as`). The MCP and remote-session paths pass their actor once they route PIM requests through it.

## Consequences

- MCP and plug-in writes keep their result shape; the activity log shows the change, done or expired.
- A quiet undo of a meeting on a CalDAV server that schedules itself cannot stop the server's cancellation when it
  deletes a created meeting; Nail cannot take a DELETE back.
- After an Exchange or another server rewrote an item on its round trip, an undo may be refused as changed since —
  refused rather than overwritten.
- Each save of the user or a remote session is its own change and its own Undo; only an agent's or plug-in's
  requests of one call are undone together, and each call on its own.
