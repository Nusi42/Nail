# Nail — English UI strings: calendars, contacts and tasks (calendar
# views, mini-month, agenda, event / contact / task editors, groups, merge
# dialog, task list, reminders, sources, import; M3a WP74; contract
# ADR 0058).
#
# Owned by WP74; message ids start with the prefixes listed in
# ui/src/features/pim/messages.ts. Texts the core builds (validation
# issues, source states, reminder notifications) are in core-pim.ftl.

## Dialog titles (window-<dialog name>)

window-pim-event-editor = { common-event }
window-pim-edit-scope = Change a repeating event
window-pim-contact-editor = { common-contact }
window-pim-contact-groups = { pim-action-contact-groups }
window-pim-merge-contacts = { pim-action-merge-contacts }
window-pim-task-editor = { common-task }
window-pim-import = { pim-action-import }
window-pim-sources = { common-pim-sources }
window-pim-calendar-settings = Calendar settings
window-pim-new-calendar = New calendar or task list
pim-calendar-remove = Remove calendar
window-pim-remove-calendar = { pim-calendar-remove }
pim-calendar-remove-task-list = Remove task list
# The questions before something is lost (R6: modal confirmations).
window-pim-delete-event = { pim-delete-event }
window-pim-delete-task = { pim-delete-task }
window-pim-delete-contacts = Delete contacts
window-pim-delete-group = { pim-group-delete }
window-pim-remove-source = { pim-remove-source }

## Common

pim-delete = { common-delete }
# An editor's Delete… (it asks first).
pim-delete-ask = { common-delete-ask }
pim-delete-event = Delete event
pim-delete-event-question = Delete the event “{ $title }”?
pim-delete-task = Delete task
pim-delete-task-question = Delete the task “{ $title }”?
pim-editor-nothing = Nothing to edit.
pim-editor-read-only = This item is read-only.
pim-categories = Categories (separated by commas)
pim-categories-list = Categories: { $list }
pim-kind =
    { $kind ->
        [home] Home
        [work] Work
        [cell] Mobile
        [fax] Fax
        [voice] Phone
        [pager] Pager
        [text] Text
        [video] Video
        [internet] Internet
        [pref] Preferred
       *[other] Other
    }
pim-op-failed = A change could not be saved on the server. It is kept on this computer.
pim-move-failed = The event could not be moved.
pim-sync-synced = Saved on the server.
pim-sync-pending = Waiting to be saved on the server.
pim-sync-conflict = Changed here and on the server. Choose which version to keep.
pim-conflict-keep-server = Keep the server's version
pim-conflict-keep-local = Keep my version
pim-today-with-date = Today, { $date }

## Date and time picker

pim-datetime-date = { $field }, date
pim-datetime-time = { $field }, time
pim-datetime-pick = Choose the date for { $field }
pim-month-previous = Previous month
pim-month-next = Next month
pim-nav-previous-short = ‹
pim-nav-next-short = ›

## Calendar views

pim-calendar-label = Calendar, { $view }: { $range }
pim-nav-label = Navigate
pim-nav-previous = Previous
pim-view-day = { common-day }
pim-view-multi-day = { common-days }
pim-view-week = { common-week }
pim-view-work-week = Work week
pim-view-month = { common-month }
pim-view-year = Year
pim-view-agenda = Agenda
pim-view-free-time = Free time
pim-go-to-day = Show { $day }
pim-all-day-events = All-day events
pim-new-all-day-event = New all-day event on { $day }
pim-slots-label = Times of day (press Enter to create an event)
pim-slot-label = { $day }, { $time }
pim-events-of-day =
    { $count ->
        [0] No events on { $day }
        [one] One event on { $day }
       *[other] { $count } events on { $day }
    }
pim-event-label =
    { $title }, { $time }, { $day }{ $calendar ->
        [none] {""}
       *[other] , { $calendar }
    }{ $recurring ->
        [yes] , repeats
       *[no] {""}
    }
pim-month-day-label =
    { $count ->
        [0] { $day }
        [one] { $day }, one event
       *[other] { $day }, { $count } events
    }
pim-more-events = +{ $count } more
pim-more-events-label = Show all events on { $day } ({ $count } more)
pim-agenda-empty = Nothing planned.
pim-agenda-today = Today's agenda
pim-agenda-next =
    { $days ->
        [one] Agenda for today
       *[other] Agenda for the next { $days } days
    }
pim-mini-month-label = Mini calendar, { $month }
pim-free-time-intro = Free stretches of at least { $minutes } minutes during the working day. Choose one to plan an event.
pim-free-time-none = No free time.
pim-free-slot-label = Free on { $day }, { $time }: plan an event

## Event editor

pim-event-title = { action-field-title }
# The empty title field of a new event (the inline title on the grid, the editor).
pim-event-title-placeholder = Add a title
# Opens the full event editor from a shorter form.
pim-more-options = More options
pim-event-time-zone = Time zone
pim-time-zone-floating = No time zone (same clock time everywhere)
pim-event-end-zone-toggle = The end is in another time zone
pim-event-end-time-zone = Time zone of the end
pim-event-secondary-zone = Also show the times in
pim-secondary-zone-none = No other time zone
pim-secondary-time = In { $zone }: { $time }
pim-event-location = { action-field-location }
pim-event-description = { mcp-tool-field-description }
pim-event-url = Web page
pim-event-flags = Status and visibility
pim-event-transparency = Show me as
pim-event-visibility = Visibility
pim-status-confirmed = Confirmed
pim-status-tentative = { common-tentative }
pim-status-cancelled = { common-cancelled }
pim-transparency-busy = { common-busy }
pim-transparency-free = { common-free }
pim-visibility-public = Public
pim-visibility-private = Private
pim-visibility-confidential = Confidential
pim-delete-scope-this = Delete this occurrence
pim-delete-scope-this-and-following = Delete this and following
pim-delete-scope-all = Delete all occurrences

## Edit scope

pim-scope-legend = Change which occurrences?
pim-scope-this = This occurrence
pim-scope-this-and-following = This and following occurrences
pim-scope-all = { common-all-occurrences }
pim-scope-nothing = There is no change to apply.
pim-scope-move-intro = Move “{ $title }” to { $time }?
pim-scope-delete-intro = Delete “{ $title }”?
# The verbs of the scope question (R6).
pim-scope-save = Save changes
pim-scope-delete = Delete events

## Recurrence

pim-recurrence-legend = Repeat
pim-recurrence-freq-none = Does not repeat
pim-recurrence-freq-daily = Daily
pim-recurrence-freq-weekly = Weekly
pim-recurrence-freq-monthly = Monthly
pim-recurrence-freq-yearly = Yearly
pim-recurrence-freq-custom = Custom rule
pim-recurrence-every =
    { $freq ->
        [daily] Every how many days
        [weekly] Every how many weeks
        [monthly] Every how many months
       *[yearly] Every how many years
    }
pim-recurrence-monthly-legend = On which day
pim-recurrence-monthly-day = On day { $day }
pim-recurrence-monthly-weekday =
    On the { $ordinal ->
        [1] first
        [2] second
        [3] third
        [4] fourth
       *[-1] last
    } { $weekday }
pim-recurrence-ends = Ends
pim-recurrence-end-count = After a number of times
pim-recurrence-count = Number of times
pim-recurrence-end-until = On a date
pim-recurrence-until = Last date
pim-recurrence-none = Does not repeat.
pim-recurrence-custom = Repeats with a custom rule (kept as it is).
pim-recurrence-replace = Replace with a simple rule
pim-recurrence-locked = Only the whole series can change how it repeats. Choose “This and following” or “All occurrences” to change it.
pim-recurrence-summary =
    { $freq ->
        [daily] { $interval ->
            [1] Every day
           *[other] Every { $interval } days
        }
        [weekly] { $interval ->
            [1] Every week on { $days }
           *[other] Every { $interval } weeks on { $days }
        }
        [monthly] { $interval ->
            [1] Every month
           *[other] Every { $interval } months
        }{ $mode ->
            [weekday] { $ordinal ->
                [1] {" "}on the first { $weekday }
                [2] {" "}on the second { $weekday }
                [3] {" "}on the third { $weekday }
                [4] {" "}on the fourth { $weekday }
               *[-1] {" "}on the last { $weekday }
            }
           *[day] {" "}on day { $monthday }
        }
       *[yearly] { $interval ->
            [1] Every year
           *[other] Every { $interval } years
        }{ $mode ->
            [weekday] { $ordinal ->
                [1] {" "}on the first { $weekday } of the month
                [2] {" "}on the second { $weekday } of the month
                [3] {" "}on the third { $weekday } of the month
                [4] {" "}on the fourth { $weekday } of the month
               *[-1] {" "}on the last { $weekday } of the month
            }
           *[day] {""}
        }
    }{ $end ->
        [count] { $count ->
            [one] , once
           *[other] , { $count } times
        }
        [until] , until { $until }
       *[never] {""}
    }.

## Conferencing

pim-conference-legend = Video calls and dial-in
pim-conference-label = Label
pim-conference-join = { itip-label-join }
pim-conference-add = Add a call link
pim-conference-remove = Remove the call link { $uri }

## Attendees

pim-attendees-legend = { common-attendees }
pim-attendees-none = No attendees.
pim-attendee-named = { common-name-email }
pim-attendee-role = Role
pim-role-chair = Chair
pim-role-required = Required
pim-role-optional = Optional
pim-role-non-participant = For information
pim-partstat-needs-action = No answer yet
pim-partstat-accepted = { common-accepted }
pim-partstat-declined = { common-declined }
pim-partstat-tentative = { common-maybe }
pim-partstat-delegated = { common-delegated }
pim-attendee-remove = { common-remove-attendee }
pim-attendee-email = { common-email-address }
pim-attendee-name = { common-name }
pim-attendee-add = Add attendee
pim-attendee-suggestions = { common-attendee-suggestions }
pim-attendee-suggestion = Add { $name } <{ $email }>

## Alarms

pim-alarms-legend = Reminders
pim-alarms-none = No reminders.
pim-alarm-at = At { $time }
pim-alarm-amount = Reminder { $index }: how long
pim-alarm-unit = Unit
pim-alarm-unit-minutes =
    { $count ->
        [one] minute
       *[other] minutes
    }
pim-alarm-unit-hours =
    { $count ->
        [one] hour
       *[other] hours
    }
pim-alarm-unit-days =
    { $count ->
        [one] day
       *[other] days
    }
pim-alarm-unit-weeks =
    { $count ->
        [one] week
       *[other] weeks
    }
pim-alarm-before-start = before the start
pim-alarm-after-start = after the start
pim-alarm-before-end = before the end (due)
pim-alarm-after-end = after the end (due)
pim-alarm-action = How
pim-alarm-action-display = Show a reminder
pim-alarm-action-audio = { common-play-a-sound }
pim-alarm-action-email = Email (sent by the server)
pim-alarm-add = Add a reminder
pim-alarm-remove = Remove reminder { $index }

## Reminders

pim-reminder-label = Reminder: { $title }
pim-reminder-event = { $title }
pim-reminder-task = Task due: { $title }
pim-reminder-when = { $time }
pim-reminder-snooze-for = Remind me again in
pim-reminder-dismiss-all = Dismiss all { $count }
pim-snooze-minutes =
    { $minutes ->
        [60] 1 hour
       *[other] { $minutes } minutes
    }
pim-snooze-tomorrow = Tomorrow morning

## Calendars and sources

pim-calendars-label = { common-calendars }
pim-calendar-settings-of = Settings of { $name }
pim-calendar-name = { common-name }
pim-calendar-color = Colour (for example #3b82f6)
pim-calendar-reminders = Show reminders
pim-sources-open = Calendars and address books…
pim-sources-label = Sources
pim-source-local = On this computer
pim-source-kind-local = Local
pim-source-kind-ics = Subscription (ICS / webcal)
pim-source-kind-caldav = CalDAV server
pim-source-kind-carddav = CardDAV server
pim-source-kind-exchange = Exchange account
pim-source-synced = Last synced { $time }
pim-source-sync-label = Sync { $name } now
pim-sources-sync-all = Sync everything
pim-remove-source-ask = { pim-calendar-remove-menu }
pim-remove-source = Remove source
pim-remove-source-question = { common-remove-question }
pim-remove-source-note = Its calendars, address books and task lists leave Nail. The server keeps them; you can add the source again.
pim-source-add = Add a subscription or server
pim-source-account = Use the login of
pim-source-account-none = No mail account (enter a login)
pim-source-feed-url = Address of the calendar feed
pim-source-server-url = Server address (empty: find it from the account)
pim-source-username = { common-user-name }
pim-source-refresh = Refresh every … minutes (empty: default)
pim-source-test-ok =
    { $count ->
        [0] Connected. No calendars or address books found yet.
        [one] Connected. Found one calendar or address book.
       *[other] Connected. Found { $count } calendars and address books.
    }
pim-source-added = Added. Nail is syncing it now.

## Import

pim-import-intro = Import events and tasks from an iCalendar file (.ics) or contacts from a vCard file (.vcf).
pim-import-too-large = The file is too large to import.
pim-import-preview = What the file holds
pim-import-summary =
    { $name ->
        [none] {""}
       *[other] { $name }:{" "}
    }events: { $events }, tasks: { $tasks }, contacts: { $contacts }, groups: { $groups }.
pim-import-sample = First items
pim-import-issues = Problems in the file
pim-import-issue-item = { $message } ({ $item })
pim-import-calendar = Import events and tasks into
pim-import-address-book = Import contacts into
pim-import-result = Imported: { $created } new, { $updated } updated, { $skipped } skipped.

## Contacts

pim-contacts-search = Search contacts
pim-contacts-book = { import-collection-address-book }
pim-contacts-all-books = All address books
pim-contacts-group = Group
pim-contacts-all-groups = All contacts
pim-contacts-count =
    { $count ->
        [0] No contacts
        [one] One contact
       *[other] { $count } contacts
    }
pim-contacts-empty = No contacts yet.
pim-contacts-no-match = No contact matches.
pim-contacts-more = Show more ({ $count } left)
pim-contacts-delete =
    { $count ->
        [one] Delete
       *[other] Delete { $count }
    }
pim-contact-unnamed = (No name)
# The question before contacts are deleted (card, list, editor); $name is the one contact's name.
pim-delete-contacts-question =
    { $count ->
        [one] Delete the contact “{ $name }”?
       *[other] Delete { $count } contacts?
    }
pim-delete-contacts-action =
    { $count ->
        [one] Delete contact
       *[other] Delete { $count } contacts
    }
pim-contact-linked-count =
    { $count ->
        [one] Linked with one more contact
       *[other] Linked with { $count } more contacts
    }
pim-book-collected = Collected addresses
pim-groups-open = Groups…
pim-merge-find = Find duplicates…
pim-merge-selected = Merge { $count } contacts…

## Contact card

pim-contact-card-of = Contact: { $name }
pim-contact-none = Choose a contact to see it here.
pim-contact-photo-of = Photo of { $name }
pim-contact-in-book = In { $book } (vCard { $version })
pim-contact-actions = Contact actions
pim-contact-emails = Email
pim-contact-phones = Phone
pim-contact-addresses = Addresses
pim-contact-urls = Web pages
pim-contact-impp = Chat
pim-contact-related = Related people
pim-contact-dates = Dates
pim-contact-birthday = Birthday
pim-contact-anniversary = Anniversary
pim-contact-custom = More fields
pim-contact-groups-list = Groups: { $list }
pim-contact-linked = Linked contacts in other address books
pim-contact-linked-item = { $name } ({ $book })
pim-contact-unlink = Unlink
pim-contact-unlink-label = Unlink { $name }
pim-contact-meetings = Meetings with this person

## Contact editor

pim-contact-book = { import-collection-address-book }
pim-contact-move-to = Address book (choose another to move the contact)
pim-contact-kind-individual = { common-person }
pim-contact-kind-organization = { mcp-tool-field-organization }
pim-contact-kind-location = Place
pim-contact-prefix = Title before the name
pim-contact-given = First name
pim-contact-additional = Middle name
pim-contact-family = Last name
pim-contact-suffix = Suffix
pim-contact-display-name = Shown as
pim-contact-nicknames = Nicknames (separated by commas)
pim-contact-organization = { mcp-tool-field-organization }
pim-contact-unit = Department (separated by commas)
pim-contact-title = { mcp-tool-field-job-title }
pim-contact-role = Role
pim-contact-photo = Photo
pim-contact-photo-choose = Choose a picture
pim-contact-photo-remove = Remove the photo
pim-contact-photo-too-large = Choose a picture (at most 512 KB).
pim-contact-date-known = { $field } is known
pim-contact-date-no-year = The year is not known
pim-entry-value = { $field } { $index }
pim-entry-preferred = Preferred
pim-entry-remove = Remove { $field } { $index }
pim-entry-add = Add ({ $field })
pim-address-number = Address { $index }
pim-address-street = Street
pim-address-extended = Address line 2
pim-address-po-box = PO box
pim-address-postal-code = Postal code
pim-address-locality = City
pim-address-region = Region
pim-address-country = Country
pim-address-remove = Remove address { $index }
pim-address-add = Add an address
pim-custom-name = Field { $index }: name
pim-custom-value = Field { $index }: value
pim-custom-remove = Remove field { $index }
pim-custom-add = Add a field

## Groups

pim-groups-empty = No groups yet.
pim-group-entry =
    { $count ->
        [one] { $name } (one member)
       *[other] { $name } ({ $count } members)
    }
pim-group-new = New group
pim-group-name = Group name
pim-group-create = Create group
# Under the close question about a group's edits when a New group name is typed too.
pim-group-close-also-new = Save also creates the new group “{ $name }”; Don't save drops it.
pim-group-edit = Edit the group { $name }
pim-group-members = Members
pim-group-member-emails = Other addresses (one per line)
pim-group-saved = Group saved.
pim-group-delete = Delete group
pim-group-delete-ask = Delete group…
pim-delete-group-question = Delete the group “{ $name }”?
pim-delete-group-note = Its contacts stay in the address book.

## Merging

pim-merge-duplicates-intro = These contacts look like the same person. Choose a set to merge.
pim-merge-duplicates = Possible duplicates
pim-merge-no-duplicates = No duplicates found.
pim-merge-reasons = Same { $list }
pim-duplicate-email = email address
pim-duplicate-phone = phone number
pim-duplicate-name = name
pim-merge-choose = Merge these
pim-merge-too-few = Choose at least two contacts to merge.
pim-merge-primary = Keep as the main contact
pim-merge-effect =
    { $folded ->
        [0] {""}
        [one] One contact in the same address book is merged into it.{" "}
       *[other] { $folded } contacts in the same address book are merged into it.{" "}
    }{ $linked ->
        [0] {""}
        [one] One contact in another address book stays there, linked to it.
       *[other] { $linked } contacts in other address books stay there, linked to it.
    }
pim-merge-field-display_name = { pim-contact-display-name }
pim-merge-field-organization = { mcp-tool-field-organization }
pim-merge-field-title = { mcp-tool-field-job-title }
pim-merge-field-role = { pim-contact-role }
pim-merge-field-birthday = { pim-contact-birthday }
pim-merge-field-anniversary = { pim-contact-anniversary }
pim-merge-field-notes = { common-notes }
pim-merge-field-photo = { pim-contact-photo }
pim-merge-field-emails = Email addresses to keep
pim-merge-field-phones = Phone numbers to keep
pim-merge-field-urls = Web pages to keep
pim-merge-field-impp = Chat addresses to keep
pim-merge-field-related = Related people to keep
pim-merge-field-addresses = Addresses to keep
pim-merge-submit = Merge { $count } contacts

## Tasks

pim-tasks-all-lists = All task lists
pim-tasks-show-completed = Show completed
pim-task-quick-add = Add a task to { $list }
pim-tasks-empty = No tasks.
pim-task-label =
    { $title }{ $status ->
        [completed] , done
        [cancelled] , cancelled
        [in-process] , in progress
       *[needs-action] {""}
    }{ $due ->
        [none] {""}
       *[other] , due { $due }
    }{ $priority ->
        [high] , high priority
        [low] , low priority
       *[other] {""}
    }
pim-task-complete = Mark “{ $title }” as done
pim-task-reopen = Mark “{ $title }” as not done
pim-task-expand = Show the subtasks of { $title }
pim-task-collapse = Hide the subtasks of { $title }
pim-task-subtask-count = { $done } of { $count } subtasks done
pim-priority-none = No priority
pim-priority-high = High
pim-priority-medium = Medium
pim-priority-low = Low
pim-priority-custom = Priority { $value }
pim-task-title = { action-field-title }
pim-task-parent = Subtask of
pim-task-no-parent = (Not a subtask)
pim-task-status-needs-action = To do
pim-task-status-in-process = In progress
pim-task-status-completed = { common-state-done }
pim-task-status-cancelled = { common-cancelled }
pim-task-percent = Percent done
pim-task-priority = { mcp-tool-field-priority }
pim-task-due = { action-field-due }
pim-task-has-date = { $field } date set
pim-task-with-time = At a time of day
pim-task-recurrence-needs-date = Set a due date to make the task repeat.
pim-task-subtasks = Subtasks
pim-task-no-subtasks = No subtasks.
pim-task-open = Edit { $title }
pim-task-subtask-new = New subtask
pim-task-delete-with-subtasks =
    { $count ->
        [one] Delete with its subtask
       *[other] Delete with its { $count } subtasks
    }
pim-linked-message = Created from the email “{ $subject }”.
pim-linked-message-show = Show the email

## Layout labels for the default layout (WP75): actions ("@pim.action.…"),
## windows and panes

window-calendar = { common-calendar }
window-contacts = { common-contacts }
window-tasks = { common-tasks }
pim-pane-calendars = Calendars and tasks
pim-toolbar-calendar = { common-calendar-actions }
pim-pane-contacts = { common-contacts }
pim-pane-contact = { common-contact }
pim-tab-calendar = { common-calendar }
pim-tab-contacts = { common-contacts }
pim-tab-tasks = { common-tasks }
pim-action-open-calendar = { common-calendar }
pim-action-open-contacts = { common-contacts }
pim-action-open-tasks = { common-tasks }
pim-action-calendar-today = { common-today }
pim-action-calendar-next = { common-next-period }
pim-action-calendar-previous = { pim-nav-previous }
pim-action-calendar-view = Calendar view
pim-action-new-event = New event
pim-action-event-from-message = Create event from email
pim-action-new-task = New task
pim-action-task-from-message = Create task from email
pim-action-new-contact = New contact
pim-action-contact-groups = Contact groups
pim-action-merge-contacts = Merge contacts
pim-action-import = Import calendar or contacts
pim-action-sources = { common-pim-sources }
pim-action-sync = Sync calendars and contacts

## Calendar view, calendar list and settings section (M5b, WP164)

# The calendar list's group of all ICS / webcal subscriptions.
pim-calendar-group-subscriptions = Subscriptions
# The "+" menu of a group in the calendar list.
pim-calendar-add-to = Add to { $group }
pim-calendar-new-calendar = New calendar
pim-calendar-new-task-list = New task list
pim-calendar-new-subscription = New subscription…
pim-calendar-new-calendar-in = A new calendar in { $source }
pim-calendar-new-task-list-in = A new task list in { $source }
# The "…" menu of a calendar in the calendar list.
pim-calendar-actions-of = Actions for { $name }
pim-calendar-settings-open = Settings…
pim-calendar-hide = Hide in the calendar
pim-calendar-show = Show in the calendar
pim-calendar-color-label = { common-colour }
pim-calendar-color-other = Other colour (for example #3b82f6)
pim-calendar-color-invalid = Enter a colour such as #3b82f6, or choose one above.
pim-calendar-remove-menu = Remove…
pim-calendar-unsubscribe-menu = Unsubscribe…
pim-calendar-unsubscribe = Unsubscribe
pim-calendar-remove-question = Remove the calendar “{ $name }” with all its events? This cannot be undone.
pim-calendar-remove-task-list-question = Remove the task list “{ $name }” with all its tasks? This cannot be undone.
pim-calendar-unsubscribe-question = Unsubscribe from “{ $name }”? Its events disappear from Nail; you can subscribe again at any time.
pim-calendar-cannot-remove = This calendar cannot be removed here.
pim-calendar-gone = This calendar no longer exists.
pim-calendar-read-only-hint = This calendar is read-only: name, colour and reminders change only on this computer.
# Colours offered for calendars and task lists.
pim-color-blue = { common-blue }
pim-color-cyan = Cyan
pim-color-green = { common-green }
pim-color-amber = Amber
pim-color-orange = { common-orange }
pim-color-red = { common-red }
pim-color-pink = { common-pink }
pim-color-purple = { common-purple }
pim-color-slate = Slate
# The settings page's "Calendar & contacts" section (layout label "@pim.settings.section").
pim-settings-section = { settings-section-calendar }
pim-settings-calendars = Calendars and task lists
pim-settings-sources = Subscriptions and servers
pim-settings-import = { common-import }
pim-settings-import-hint = Add events, tasks and contacts from .ics and .vcf files.
pim-settings-keywords = calendar contacts tasks address book subscription webcal ics vcf caldav carddav colour reminders import

## R9 (ADR 0259): the Undo notices of calendar, contact and task changes

pim-undo-event-created = Event created.
pim-undo-event-changed = Event changed.
pim-undo-event-deleted = Event deleted.
pim-undo-contact-created = Contact created.
pim-undo-contact-changed = Contact changed.
# $count (number) — contacts deleted
pim-undo-contacts-deleted = { $count ->
    [one] Contact deleted.
   *[other] { $count } contacts deleted.
    }
pim-undo-task-created = Task created.
pim-undo-task-changed = Task changed.
pim-undo-task-completed = Task completed.
pim-undo-task-reopened = Task marked as not done.
pim-undo-task-deleted = Task deleted.
pim-undo-saved = Change saved.
pim-undo-deleted = Deleted.
