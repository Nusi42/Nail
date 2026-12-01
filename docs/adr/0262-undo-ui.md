# 0262 — Undo in the UI: the activity log, the notices and the question before undoing sent mail

Status: accepted (2026-12-01)

## Context

The R9 contract (ADR 0259) records an undo handle for every write of an agent or plug-in and for the user's own
calendar, contact and task changes, and answers its state in the MCP activity log. The UI had to offer that undo
where the user sees the change: the activity log in Settings → MCP clients, the plug-in activity view, the mail
window (an agent changed mail while the user reads it) and the calendar, contacts and tasks (the user's own edits).
Undoing a calendar change whose invitations went out has to ask first, since mail already sent cannot be taken
back.

## Decision

1. **One undo path.** `ui/src/features/undo/run.ts` `undoChange(handle)` undoes a mail batch (`UndoMailAction`) or a
   PIM change (`UndoPimChange`) and answers what happened (undone, kept, or the core's refusal); the log and the
   notices only show the outcome. A refusal is never thrown.
2. **The log's Undo column.** Every write entry with an undo shows an **Undo** button and its state: enabled while
   undoable ("Can be undone until 10:41"), disabled with the reason once undone, expired or never undoable (the
   `NotUndoableReason` text). The state is the button's description, so a screen reader hears why. The outcome
   ("Undone.", or the refusal as an alert) stays in the row. Reads and entries from before R9 show nothing.
3. **The plug-in activity view is the same log.** Its "Changes" section is `AuditLog` filtered to the plug-in
   (`ListMcpAudit.plugin_id`), without the client column and with the operation as the call's name; no second
   log component.
4. **Notices use the app's one toast.** The agent's mail change ("Claude archived 20 messages.") and the user's own
   PIM change ("Event deleted.") show in the shared `Toast` widget like the user's mail-action notice (one at a
   time; a newer toast replaces an older one), `data-source="agent"` / `"pim"`. `pimWrite` offers the undo of every
   write whose answer names a change, so every PIM editor gets it without its own code. A change whose window
   passed is not offered.
   `mail.undo` (`z`) undoes what the toast shows: the undo notice's offer while one is shown, else the user's last
   mail batch; a new undo notice forgets that batch, so `z` never undoes an action the user can no longer see (review
   fix). Both toasts share one notice store (`state/notice.ts`), one `UndoToast` and one undo path (`undoChange`).
5. **The question before undoing sent mail.** When `UndoPimChange` asks, a modal confirmation window
   (`undo-pim-question`, the shared `ConfirmDialog`) offers: **Undo and send update** (or **cancellation** for a
   created event; the default), **Undo without mail**, and **Keep the change** (Cancel, ×, Esc). Nothing changes
   before the answer.

## Consequences

- The mock core records PIM changes and derives the log's undo state like the core
  (`ui/src/features/pim/mockChanges.ts`, `simulateAgentWrite` in `ui/src/features/mcp/mock.ts`), so the UI is tested
  without the core (ADRs 0260, 0261).
- `UndoMailAction` answers `Queued` without the number of messages skipped because they changed since, so the log
  says "Undone." without it.
