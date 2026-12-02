# Nail — English texts shared by several features (wave Q2, SSOT / ODR /
# DRY, ADR 0171): one id per meaning for generic labels that features
# repeated under their own ids ("Cancel", "Save", "Back", ...). A feature
# uses a `common-*` id when its text means exactly this; a text that reads
# the same but means something else keeps its own id (and an entry in
# scripts/duplicates/allow.json). Message ids `common-*`.

common-microsoft-exchange = Microsoft Exchange
common-server = Server
common-port = Port
common-user-name = User name
common-password = Password
common-setup-steps = Setup steps
common-email-address-short = Address
common-test = Test
common-state-done = Done
common-done = Done
common-email-address = Email address
common-continue = Continue
common-try-again = Try again
common-back = Back
common-add-account = Add account
common-accounts = Accounts
common-account = Account
common-new-password = New password
common-save = Save
common-settings-saved = Settings saved.
common-remove = Remove
common-cancel = Cancel
common-virtual-accounts = Virtual accounts
common-name = Name
common-folders = Folders
common-disk-folder = Folder
common-folder = Folder
common-choose = Choose…
# A Delete button that asks first.
common-delete-ask = Delete…
common-create = Create
common-choose-account = Choose at least one account.
common-confirmations = Confirmations
common-visibility-show = Show
common-show = Show
common-message-body = Message
common-message = Message
common-draft = Draft
common-event = Event
common-contact = Contact
common-task = Task
common-rule = Rule
common-field = Field
common-copy = Copy
common-deny = Deny
common-review = Review
common-saved = Saved.
common-nail = Nail
common-messages = Messages
common-view = View
common-reply = Reply
common-forward = Forward
common-folder-archive = Archive
common-archive = Archive
common-delete = Delete
common-flag = Flag
common-new-message = New message
common-send = Send
common-save-draft = Save draft
common-discard = Discard
common-outbox = Outbox
common-search-noun = Search
common-search = Search
common-settings = Settings
common-loading = Loading…
common-all-accounts = All accounts
common-inbox = Inbox
common-drafts = Drafts
common-folder-sent = Sent
common-junk = Junk
common-trash = Trash
common-range-from = From
common-header-from = From
common-subject = Subject
common-date = Date
common-preview = Preview
common-message-count-spelled = { $count ->
    [one] One message
   *[other] { $count } messages
}
common-open = Open
common-search-mail = Search mail
common-move-to-folder = Move to folder
common-close = Close
common-mail = Mail
common-attachments = Attachments
common-unnamed-attachment = Unnamed attachment
common-no-subject = (no subject)
common-header-to = To
common-cc = Cc
common-reply-to = Reply to
common-message-actions = Message actions
common-status = Status
common-dismiss = Dismiss
common-undo = Undo
common-operation-cancelled = The operation was cancelled.
common-tooltip-shortcut = { $label } ({ $shortcut })
common-message-list = Message list
common-search-results = Search results
common-saving = Saving…
common-opening = Opening…
common-appearance = Appearance
common-redo = Redo
common-type = Type
common-more = More
common-high-contrast = High contrast
common-rename = Rename
common-add = Add
common-preview-of = Preview of { $name }
common-work = Work
common-attachment = Attachment
common-invitation = Invitation
common-warning = Warning
common-flagged = Flagged
common-schedule = Schedule
common-unknown-sender = Unknown sender
common-edit = Edit
common-edit-ask = Edit…
common-failed = Failed
common-cancelled = Cancelled
common-format = Format
common-keep-editing = Keep editing
common-discard-changes = Discard changes
common-unsaved-changes = Unsaved changes
common-table = Table
common-add-column = Add column
common-link = Link
common-remove-named = Remove { $name }
common-send-anyway = Send anyway
common-next = Next
common-remove-question = Remove “{ $name }”?
common-not-now = Not now
common-denied = Denied
common-start = Start
common-end = End
common-attendees = Attendees
common-not-autocrypt-setup = { pgp-problem-not-setup-message }
common-layout = Layout
common-red = Red
common-orange = Orange
common-green = Green
common-blue = Blue
common-purple = Purple
common-end-after-start = The end must be after the start.
common-updates = Updates
common-tentative = Tentative
common-repeats = Repeats
common-notes = Notes
common-end-before-start = The end is before the start.
common-time-in-future = Choose a time in the future.
common-new-mail = New mail
common-calendar = Calendar
common-task-list = Task list
common-import = Import
common-restore = Restore
common-plug-ins = Plug-ins
common-path-missing = There is no file or folder at this path.
common-contacts = Contacts
common-tasks = Tasks
common-all = All
common-smart-folders = Smart folders
common-pin-request-gone = This PIN request is no longer waiting.
common-error-at-line = Line { $line }, column { $column }: { $message }
common-actions = Actions
common-move-up = Up
common-move-down = Down
common-action = Action
common-add-action = Add action
common-where = { itip-label-where }
common-list = List
common-not-synced-yet = (not synced yet)
common-unread-count =
    { $count ->
        [one] 1 unread
       *[other] { $count } unread
    }
common-colour = Colour
common-hide = Hide
common-when = { itip-label-when }
common-turn-off = Turn off
common-sync-now = Sync now
common-why = Why
common-free = Free
common-busy = Busy
common-time-range-tight = { $start }–{ $end }
common-not-answered-yet = Not answered yet
common-accepted = Accepted
common-declined = Declined
common-delegated = Delegated
common-sign-in = Sign in
common-exchange = Exchange
common-never-inline = never
common-pink = Pink
common-organizer = { itip-label-organizer }
common-time-range = { itip-when-range }
common-time-range-all-day = { itip-when-all-day-range }
common-no-title = { itip-untitled }
common-reset-to-default = Reset to default
common-calendars = Calendars
common-mark-as-read = Mark as read
common-mark-as-unread = Mark as unread
common-revoked = Revoked
common-revoke = Revoke
common-copied = Copied
common-permissions = Permissions
common-access-saved = Access saved.
common-refresh = Refresh
common-time = Time
common-result = Result
common-filter-rules = Filter rules
common-calendar-actions = Calendar actions
common-snooze = Snooze
common-pim-sources = Calendars and address books
common-all-day = All day
common-next-period = Next
common-today = Today
common-day = Day
common-days = Days
common-week = Week
common-month = Month
common-all-occurrences = All occurrences
common-on = On
common-never = Never
common-name-email = { $name } <{ $email }>
common-maybe = Maybe
common-remove-attendee = Remove { $email }
common-attendee-suggestions = Suggestions from your contacts
common-play-a-sound = Play a sound
common-import-open = Import…
common-kind = Kind
common-file = File
common-person = Person
common-off = Off
common-progress = Progress
common-message-count = { $count ->
    [one] 1 message
   *[other] { $count } messages
}
common-problems = Problems
common-default-calendar = The default calendar
common-passphrase = Passphrase
common-saved-to-path = Saved to { $path } ({ $size }).
common-print = Print
common-occurrence = Occurrence
common-unknown = unknown
common-state = State
common-spf = SPF
common-dmarc = DMARC
common-soft-fail = soft fail
common-neutral = neutral
common-temporary-error = temporary error
common-permanent-error = permanent error
common-saved-to-accounts = Saved to accounts.kdl.
common-no-accounts-yet = Add an account first.
common-protocol = Protocol
common-connection = Connection
common-managesieve = ManageSieve
common-note = Note
common-error = Error
common-export-ellipsis = Export…
common-text-files = Text files

## The system's own parts (ADR 0202). Every message gets $os (string): the
## core's system, "windows", "macos", "linux" or "other".

# Where passwords and the data key are kept, inside a sentence.
common-keychain =
    { $os ->
        [windows] the Windows Credential Manager
        [macos] the macOS Keychain
       *[other] the system keyring
    }
# The same, short, after it was named once.
common-keychain-short =
    { $os ->
        [windows] the Credential Manager
        [macos] the Keychain
       *[other] the keyring
    }
# The same as a label.
common-keychain-name =
    { $os ->
        [windows] Windows Credential Manager
        [macos] macOS Keychain
       *[other] System keyring
    }
# The system's name inside a sentence.
common-system-name =
    { $os ->
        [windows] Windows
        [macos] macOS
        [linux] Linux
       *[other] the system
    }
