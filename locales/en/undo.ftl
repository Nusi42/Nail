# Nail — English texts of the UI's undo for agents, plug-ins and calendars
# (R9, ADR 0259): the Undo column of the MCP activity log and the plug-in
# activity view, the mail window's notice of an agent's change, the Undo
# notices of calendar, contact and task changes and the question before
# undoing a change whose mail went out. The texts the core names (reasons,
# summaries, issues) are in core-undo.ftl; the button is `common-undo`.

## How long a change can be undone, inside other texts ($minutes: the
## core's MAIL_UNDO_SECS in minutes; `../../ui/src/features/undo/window.ts`)

undo-window = { $minutes ->
    [60] for an hour
    [1] for a minute
   *[other] for { $minutes } minutes
}

## The state of an undo (ChangeUndo)

undo-state-undoable = Can be undone until { $until }
undo-state-done = Undone
undo-state-expired = Can no longer be undone

## What an undo did (the activity log's Undo, the undo notice)

undo-result-undone = Undone.
undo-result-undone-mail = Undone. The attendees got mail about it.

## The question before undoing a change whose mail went out (PimUndoQuestion)

window-undo-pim-question = Undo a change
undo-pim-question-note = Mail that already went out cannot be taken back.
undo-pim-send-update = Undo and send update
undo-pim-send-cancellation = Undo and send cancellation
undo-pim-without-mail = Undo without mail
undo-pim-keep = Keep the change
