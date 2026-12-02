# Nail — English texts of the calendar, contacts and tasks right-click menus
# (R10, ADR 0264): the actions of `context:calendar.event`,
# `context:contacts.row`, `context:tasks.row` and
# `context:calendar-list.calendar` in defaults/layout.kdl (layout labels
# "@pim-menus.action.…").

## Action labels (defaults/layout.kdl `actions`)

pim-menus-action-event-open = { common-open }
pim-menus-action-event-edit = { common-edit-ask }
pim-menus-action-event-duplicate = Duplicate
pim-menus-action-event-delete = { common-delete }
pim-menus-action-contact-open = { common-open }
pim-menus-action-contact-edit = { common-edit-ask }
pim-menus-action-contact-compose = { common-new-message }
pim-menus-action-contact-export = Export vCard…
pim-menus-action-contact-delete = { common-delete-ask }
pim-menus-action-task-edit = { common-edit-ask }
pim-menus-action-task-complete = Mark as complete
pim-menus-action-task-due-today = Due today
pim-menus-action-task-delete = { common-delete }
pim-menus-action-event-accept = { mcp-tool-value-accept }
pim-menus-action-event-tentative = { common-maybe }
pim-menus-action-event-decline = { mcp-tool-value-decline }
pim-menus-action-calendars-settings = { pim-calendar-settings-open }
pim-menus-action-calendars-show = { pim-calendar-show }
pim-menus-action-calendars-hide = { pim-calendar-hide }
pim-menus-action-calendars-color = { common-colour }
pim-menus-action-calendars-set-color = Set colour
pim-menus-action-calendars-remove = { pim-calendar-remove-menu }
pim-menus-action-calendars-unsubscribe = { pim-calendar-unsubscribe-menu }

## A calendar's colour submenu: the colour it has now ($color: its name).

pim-menus-color-current = { $color } (current)
