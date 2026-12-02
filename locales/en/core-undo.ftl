# Nail — English texts of undo for agents, plug-ins and calendars named by
# the R9 contract (ADR 0259): why a write has no undo (the MCP activity log),
# what an agent or plug-in did to mail (the mail window's notice), and the
# question and refusals of undoing a calendar, contact or task change.
#
# The ids named by nail_api::undo are pre-filled; nail-api/tests/catalog.rs
# checks them. The UI's own undo texts are in undo.ftl.

## Why a write has no undo (NotUndoableReason)

undo-not-undoable-delete-permanently = { mail-action-issue-not-undoable }
undo-not-undoable-mail-sent = Sent mail cannot be taken back.
undo-not-undoable-draft = Drafts are not undone here: edit or delete the draft instead.
undo-not-undoable-invite-response = A reply to an invitation cannot be taken back.
undo-not-undoable-unsupported = This change cannot be undone.

## What an agent or plug-in did to mail (agent_mail_summary: $actor, $count)

undo-agent-mail-archive = { $actor } archived { $count ->
    [one] a message
   *[other] { $count } messages
    }.
undo-agent-mail-trash = { $actor } moved { $count ->
    [one] a message
   *[other] { $count } messages
    } to Trash.
undo-agent-mail-delete-permanently = { $actor } deleted { $count ->
    [one] a message
   *[other] { $count } messages
    } permanently.
undo-agent-mail-move = { $actor } moved { $count ->
    [one] a message
   *[other] { $count } messages
    }.
undo-agent-mail-mark-read = { $actor } marked { $count ->
    [one] a message
   *[other] { $count } messages
    } as read.
undo-agent-mail-mark-unread = { $actor } marked { $count ->
    [one] a message
   *[other] { $count } messages
    } as unread.
undo-agent-mail-flag = { $actor } flagged { $count ->
    [one] a message
   *[other] { $count } messages
    }.
undo-agent-mail-unflag = { $actor } unflagged { $count ->
    [one] a message
   *[other] { $count } messages
    }.
undo-agent-mail-tags = { $actor } changed the tags of { $count ->
    [one] a message
   *[other] { $count } messages
    }.
undo-agent-mail-snooze = { $actor } snoozed { $count ->
    [one] a message
   *[other] { $count } messages
    }.
undo-agent-mail-junk = { $actor } marked { $count ->
    [one] a message
   *[other] { $count } messages
    } as junk.
undo-agent-mail-not-junk = { $actor } marked { $count ->
    [one] a message
   *[other] { $count } messages
    } as not junk.
undo-agent-mail-junk-run = { $actor } checked { $count ->
    [one] a message
   *[other] { $count } messages
    } for junk.

## Undoing a calendar, contact or task change (PimUndoQuestion, PimUndoIssue)

pim-undo-question-send-update = Mail went out with this change. Send the attendees an update with the undo?
pim-undo-question-send-cancellation = Invitations went out for this event. Send the attendees a cancellation with the undo?
pim-undo-issue-expired = This change can no longer be undone.
pim-undo-issue-undone-already = This change was undone already.
pim-undo-issue-changed-since = The item was changed again since. Undoing would overwrite the newer change.
pim-undo-issue-not-undoable = { undo-not-undoable-unsupported }
