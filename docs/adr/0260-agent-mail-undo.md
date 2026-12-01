# 0260 — Agent and plug-in mail writes as one undoable batch

Status: accepted (2026-12-01)

## Context

ADR 0259 decided that every mail write of an MCP client or plug-in (`update_messages`, `delete_messages` to Trash,
by message id or by conversation) runs as one mail action batch (ADR 0164) the local user can undo for
`MAIL_UNDO_SECS`, and that the audit entry records the batch. Before, writes by message id ran as per-message
requests (`UpdateFlags`, `MoveMessages`, `SnoozeMessages`, `DeleteMessages`) without undo, and a conversation call
with several changes (read state, tags and a move) ran one `ApplyMailAction` per change: several batches, of which
only the agent's actor could undo any.

The Client API's `ApplyMailAction` carries one `MailAction`, so one call with several changes cannot be one request.

## Decision

1. **Steps of one batch.** A mail write is a list of `nail_mcp::MailStep`s (`crates/nail-mcp/src/mail_steps.rs`):
   one `MailAction` per change of the call, on the messages it reaches, always named one by one
   (`MessageTarget::message`; conversations are resolved within the grant before, as ADR 0257 does) and with the number of
   conversations they came from. The plan's action is `Action::MailSteps` (a new variant of the sealed
   confirmation payload; older payloads still parse). The flag changes come first and the move, archive, snooze or
   Trash last.
2. **The core joins them.** `CoreAccess::handle_mail_write` (default: one `handle_write` per step, the answers merged
   by `merge_mail_results`) and `McpData::write_mail` carry the steps to the core, which runs them with
   `Service::apply_mail_steps`: every step is resolved first (an invalid one changes nothing), then each is applied
   with the batch of the steps before as `into` (`Store::apply_mail_batch_part`, R5), so the call is one batch. The
   batch is named after the last step (its main action: "archived" after the flag changes); its kind decides the
   extra work of the undo (a snooze's wake timer). A step with nothing to do (archiving archived mail) is left out;
   a call where nothing is left answers `mail-action-issue-no-messages` like the user's action. When a later step
   fails, the steps done stay applied and undoable and the answer counts the step's messages in `left_out`.
3. **Permanent delete by id stays `DeleteMessages`.** It reaches any message the agent names, also outside Trash
   (`DeletePermanently` of a mail action refuses those), and is never undoable; the audit records
   `not-undoable` / `delete-permanently`. A permanent delete of conversations is a step like any other (no batch).
4. **The user undoes any batch.** `undo_mail_action` passes the store `only_of = None` for the local user's actor
   (`user`): `Store::undo_mail_batch*` then undo a batch of any actor. Agents, plug-ins and remote sessions pass
   their own actor and still undo only their own batches; another actor's answers like an expired one. Messages
   changed since are skipped, as in a rule run's undo.
5. **The notice.** After a batch of an agent or plug-in the core broadcasts `Event::AgentChangedMail` (actor and
   name, kind, message and conversation counts, the batch and its window, `agent_mail_summary`); nothing for a
   write without a batch.
6. **Truthful texts.** The tool descriptions, the server instructions, `userDocs/en/mcp.md` and the plug-in guides
   say that the user can undo each mail call for one hour (activity log, mail window's notice), that a permanent
   delete and sent mail cannot be undone, and that agents have no undo tool.

## Consequences

- An agent's result keeps its shape; the audit entry names the batch (`McpWriteResult::Done.undo`).
- A by-id move from Trash to the Inbox now restores the user's own messages to Sent, like the user's own action
  (`MailAction::Move`).
- Calendar, contact and task writes of agents are not part of this; they record PIM changes (ADR 0261).
