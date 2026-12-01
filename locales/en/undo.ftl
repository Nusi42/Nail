# Nail — English texts of the UI's undo for agents, plug-ins and calendars
# (R9, ADR 0259): the Undo column of the MCP activity log and the plug-in
# activity view, the mail window's notice of an agent's change, the Undo
# notices of calendar, contact and task changes and the question before
# undoing a change whose mail went out. The texts the core names (reasons,
# summaries, issues) are in core-undo.ftl; the button is `common-undo`.

## The state of an undo (ChangeUndo)

undo-state-undoable = Can be undone until { $until }
undo-state-done = Undone
undo-state-expired = Can no longer be undone
