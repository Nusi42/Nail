# Release notes

What changed in each version of Nail, newest first. Earlier milestones (the
preview versions) are summarized in the project's `CHANGELOG.md`.

## Nail 0.8.17 (`0.8.17`)

The mail and sending gaps before 1.0: messages that reached only some
recipients, snoozed mail on several computers, more in the message list, and
printing HTML mail as you see it.

### New in 0.8.17

- **Partly sent messages** — an encrypted message goes out as one copy for
  its To and Cc recipients and one per Bcc recipient. When the server
  refuses some copies, Nail names who did not get the message, and **Send
  the rest** sends only their copies: nobody gets it twice. **Don't send to
  them** gives the rest up. See [the composer](composer.md).
- **Snoozed mail on several computers** — a snooze's wake time is stored
  with the message on the server, so every installation of Nail on the same
  account keeps it hidden until its time, and any of them brings it back.
  Update Nail on every computer: older versions do not store the time. See
  [junk, snooze and notifications](junk-snooze-notifications.md).
- **More in the message list** — a row shows how many attachments a message
  has, whether it is an invitation, a cancellation or an answer, and a
  warning for suspicious links, senders or attachments, without opening it.
- **Labels for a whole list** — after **Select all in list**, the label and
  category window shows which labels all, some or none of the messages
  carry.
- **Plug-in actions on links** — the menu of a link or an address in a
  message lists the actions of the plug-ins that handle it.
- **Printing HTML mail** — **Print** and **Save as PDF** show HTML mail as
  the reader does, with its inline images and the pictures you allowed for
  it; a note says how many images were left out. See
  [printing](printing.md).
- **Fonts of designed mail** — a mail that brings its own fonts, such as a
  shop's receipt, shows in them once you load its remote content, the same
  way and through the same allowance as its pictures. Until then the bar
  says that it blocked "images, fonts or other files". See
  [remote content](remote-access.md#remote-content-in-messages).

### Fixed in 0.8.17

- **Forwarding pictures** — a forward of HTML mail sends its inline
  pictures inside the message again, and the composer shows them, instead
  of attaching them as plain files.
- **Plain text in High contrast** — long lines of plain-text mail no longer
  wrap twice in a narrow reader; the sender's line breaks are rejoined
  where a line does not fit.
- **Designed mail keeps its layout** — amounts and short words in a
  mail's layout tables, such as a receipt's total, no longer stand one
  character per line.
- **Invitations are not attachments** — a mail that only carries an
  invitation no longer shows "1 attachment" in the message list.
- **A wider remote-content bar** — the bar that offers to load a mail's
  pictures spans the mail and takes less room.
- **Flowed plain text** — plain-text mail sent as "flowed" text reads as
  paragraphs in the reader, in quotes and in previews; lines the sender
  broke on purpose keep their breaks.
- **System keywords in rules** — a rule condition that names a system
  keyword such as `$Junk`, as a tag or as `tag:` in a search query, never
  matches it; the rule shows a problem until you change the condition. See
  [rules](rules.md).
- **Free time on your work days** — the free-time view lists the work days
  of your calendar settings instead of the weekdays of your language, and
  the next and previous pages follow on from the shown days.
- **Flowed text you send** — a long line with a lone `--` no longer
  reads as the start of a signature in other mail programs.
- **Recent mail on a contact card** — the list of recent mail updates when
  new mail arrives, also when it arrives while the card is still loading.
- **Two kinds of Select all** — the command that selects the messages of a
  list is now called **Select all in list**, apart from **Select all**,
  which selects a text field's text.
- **Folders of an account no longer shared** — a hidden folder of an
  account that an AI agent may no longer read shows its name, not an id.
- **Unsaved group names** — closing the contact groups window asks before
  it drops a new group's name you typed; when a group has unsaved changes
  too, the question says that Save also creates the new group.
- **Command keys in the palette** — Windows and Linux no longer show
  Win+A for **Select all in list**: that key never reaches Nail there.
- **No folder paths in the release files** — Nail's program files no
  longer contain the folder paths of the computer they were built on.
- **Event dates in a narrow editor** — short dates no longer leave a gap
  beside the time zone.
- **Label windows count the list** — the label and category windows say
  how many conversations or messages they change, in the list's own units.
- **Sign-in attempts** — wrong passwords for the remote UI are forgotten
  a week after the last wrong attempt instead of a week after the first,
  so slow guessing keeps its count and reaches the lockout. See
  [remote sign-in security](remote-sign-in-security.md).
- **One message, one Message-ID** — when a message needs a second attempt,
  every copy, also a Bcc copy sent by **Send the rest**, carries the same
  Message-ID, so replies stay in one conversation.
- **Snoozed mail on IMAP servers** — Nail asks the server whether it keeps
  the keywords that mark snoozed mail before it brings unmarked mail back
  from the hidden Snoozed folder. A server that does not say counts as
  keeping them, as the IMAP standard says.
- **Snoozes that are never lost** — a snooze is saved together with the
  change that hides the message, so a message snoozed just before Nail
  closes, or while Nail checks the snoozed mail, keeps its time and the
  folder it returns to.
- **Snoozing Exchange mail** — snoozing a message of an Exchange account
  works: Nail creates the hidden Snoozed folder on the server when it is
  missing. See [junk, snooze and notifications](junk-snooze-notifications.md).
- **Labels go along** — mail copied or moved to another account keeps its
  tags, as that account stores them: keywords on IMAP servers that keep
  them, labels on Gmail, categories on Exchange.
- **Two computers waking one message** — when two installations bring the
  same snoozed message back at once, neither shows a failed operation.
- **No pile of snooze labels** — the Gmail labels and Exchange categories
  that store wake times are removed once no message carries them.
- **Older flowed mail** — previews and search of plain-text mail stored
  before this version read as paragraphs too.
- **Drafts on the server stay drafts** — the copy of a saved draft in an
  IMAP Drafts folder is marked as a draft, so other mail programs, and Nail
  after the next sync, continue it as a draft instead of starting a new
  one.
- **Label windows that cannot read the labels** — when Nail cannot read which
  labels or categories the messages carry, the window says so and shows
  every box as mixed, instead of all boxes cleared.
- **Busy / Free in a narrow editor** — the Busy / Free choice of the compact
  event editor fits at every window width.
- **Cmd on a Mac** — shortcuts name the Command key "Cmd" on macOS, also
  in the browser when Nail runs on another computer.
- **Gmail API in the server settings** — the account setup's server
  editor offers the Gmail API as a protocol beside IMAP and POP3 for every
  new account, also for a Google Workspace address Nail could not place,
  so you can switch to it, or back to it after editing the servers.
- **Exchange calendars have a heading** — the calendar list names the
  group of an Exchange account's calendars after the account. The group
  has no **+** button, since Nail cannot create calendars there, and a
  long calendar list scrolls instead of covering the tasks due this week.
- **Focused Inbox remembered** — the Focused Inbox switch of each Exchange
  account stays as you set it after a restart.
- **Your own calendar colours** — a colour you pick in Nail, from the
  palette or typed as **Other colour**, stays exactly as you chose it, even
  when another calendar's colour is close to it.

## Nail 0.8.16 (`0.8.16`)

Polish after 0.8.15: notices that stay where they belong, no more system
keywords among your tags, a more accurate About window, and steadier
behaviour throughout.

### New in 0.8.16

- **Save all attachments into one folder** — in the desktop app, **Save
  all attachments…** asks for one folder and saves every attachment there;
  a name that is already taken gets a number, such as `report (2).pdf`, so
  nothing is replaced.
- **About Nail opens Nail's folders** — in the desktop app the install and
  data folders have an **Open** button that shows them in Explorer.
- **Third-party licences in the app** — a release lists every open-source
  package it is built with, with its version and licence, in a searchable
  window under About Nail. Builds without the list link the release page.
- **Undo in the confirmation center** — an approved change of an AI agent
  or plug-in shows **Undo** in the History, the same as in the activity log.

### Fixed in 0.8.16

- **Notices stay in their view** — a notice such as "Task created" or
  "Conversation archived" now ends when you switch to another view, and it
  does not come back when you return.
- **No system keywords among your tags** — keywords that mail programs keep
  for themselves (`$Junk`, `$NotJunk`, `$Forwarded`, `$MDNSent`, …) no
  longer appear as tags anywhere: not on rows or in the reader, not in tag
  pickers or suggestions, and not for rules, agents or plug-ins. Junk
  decisions keep working as before.
- **About Nail** — the "Send to → Mail recipient" row now says what
  Settings → Default apps says (whether Nail is registered and chosen as
  the mail program for other programs), and appears only where Windows
  offers it — not in the browser, not on Linux or macOS.
- **Steadier sending of changes** — a change Nail was just about to send
  to the server when that sending was cancelled could stay waiting until
  the next start; it is now sent with the next attempt.

## Nail 0.8.15 (`0.8.15`)

Right-click menus like in other mail programs: run the junk filter when you
want, mark a whole folder as read or empty Trash and Junk, act on
attachments, links and addresses in a message, and customize any menu.

### New in 0.8.15

- **Run the junk filter when you want** — right-click a message (or a
  selection) or a folder and choose **Run junk filter**: Nail checks the
  mail with what it has learned, moves the junk it finds to Junk and leaves
  your own Junk / Not junk decisions alone. It does not learn from the run,
  and **Undo** brings everything back. The entry shows once the filter is
  trained.
- **Folder actions** — a folder's menu has **Mark all as read** (with
  Undo), **Empty folder** for Trash and Junk (asks first; permanent),
  **Add to or remove from Favorites** and **Properties** (path, account,
  counts and sync).
- **Menus for what is in a message** — right-click an attachment (Open,
  Save as…, Save all attachments…), a link (Open link, Copy link address)
  or an address (New message, Copy address, Add to contacts, Find messages
  from it). Messages also offer **Open in new window** and **Find**
  messages from the sender or with the same subject.
- **Calendar, contacts and tasks menus** — events can be duplicated and
  answered (Accept, Maybe, Decline) from their menu, contacts get New
  message and **Export vCard…**, tasks **Due today**, and calendars a
  colour submenu.
- **Customize menus** — **Customize menus…** in the rail's View menu (or
  Shift+right-click → **Customize this menu…**) shows, hides and reorders
  menu entries. Nail stores only what you changed, so new entries of later
  versions still appear; **Reset to default** undoes it all.
- **Plug-in commands in menus** — a plug-in's menu commands appear in a
  plug-in group of the menu while the plug-in is on, without changing your
  layout; hide any of them in the menu editor.

### Fixed in 0.8.15

- Emptying Junk or Trash from its menu while another folder was shown no
  longer hid that folder's messages until the next reload.

## Nail 0.8.14 (`0.8.14`)

What AI agents and plug-ins change in your mail, calendar, contacts and
tasks can be undone, and so can your own calendar, contact and task edits.
A new About window, and clearer buttons in the rail.

### New in 0.8.14

- **Undo an agent's or plug-in's mail changes** — every flag, tag, move,
  archive, snooze or Trash an AI agent or plug-in makes in one call is one
  change you can undo for an hour: with **Undo** in the activity log
  (Settings → Agents (MCP), or a plug-in's **Activity → Changes**) or on
  the notice the mail window shows ("Claude archived 2 messages").
- **Undo calendar, contact and task changes** — your own edits and deletes
  of events, contacts and tasks show a notice with **Undo**, and an
  agent's or plug-in's changes can be undone from the activity log, for an
  hour. An item changed again since is not overwritten. When invitations
  went out with a change, Nail asks whether to send the attendees an
  update (or a cancellation) or to change only your calendar — never
  silently.
- **About Nail** — a compact window with the version, build commit and date,
  channel, system, data folder, components and licences, and **Copy
  details**. It opens from the account button's menu, the rail's
  right-click menu, F1, the command palette and **Settings → General →
  About Nail**, also in the browser.
- **Account menu** — the account button's menu now also has What's new,
  Check for updates and About Nail.

### Fixed in 0.8.14

- **Navigation rail** — its buttons show hover, pressed and selected states
  in every theme (the selected view gets a small accent bar), the account
  button looks like the others and is visible in High contrast, a tooltip
  appears on keyboard focus too, and only the selected button is a Tab
  stop.
- **Pointer** — everything clickable shows the hand pointer; a theme can
  set the arrow instead (`cursor "action"`).
- **No divider beside the rail** — a pane that cannot be resized no longer
  draws a divider that looks like it could be.
- **Toolbars at some window widths** — the message toolbar no longer runs
  past its edge by a few pixels: it now counts the space around its
  separators.
- **Activity log text** — the MCP settings say what can be undone and for
  how long, instead of claiming that every change can be.

## Nail 0.8.13 (`0.8.13`)

Agents connected over MCP can pick and change the sending identity of a
draft, read back what they just wrote, and get clearer answers. Every MCP
tool is now tested end to end against Nail itself.

### New in 0.8.13

- **Sending identities for agents** — `nail://accounts` lists each account's
  identities with the default marked, and `update_draft` can switch a draft
  to another identity of the same account.
- **Drafts by their own id** — `create_draft` and `update_draft` answer with
  the draft id (`draft-N`), which stays the same across saves; `get_message`
  with that id shows the draft as it is now. A read of the draft's copy in
  the Drafts folder names the draft id.

### Fixed in 0.8.13

- **Changing one occurrence of a repeating event** — an agent's change to one
  occurrence, or to it and the following ones, no longer moves it to the
  series' first day; the new series of a split is named in the answer.
- **Repeated requests** — an agent that reuses an idempotency key for a
  different request is refused instead of getting the first request's
  answer while nothing happens.
- **Clearer tool descriptions** — `update_draft` says that a new body
  replaces a reply's quoted original and the signature; forwards say that
  they carry the attachments; message changes no longer claim an undo that
  does not exist.
- **Agent writes in debug builds** — saving a draft through MCP no longer
  overflows the stack in a development build.

## Nail 0.8.12 (`0.8.12`)

Smaller improvements across mail, the calendar, rules and windows, taken from
the list of agreed follow-ups, and steadier automated tests.

### New in 0.8.12

- **Free time within your working hours** — finding free time (the free-time
  view, scheduling and agents asking Nail) offers only slots inside the working
  hours and work days set in Settings → Calendar & contacts.
- **New event from text, anywhere** — the command palette (`Ctrl+K`) has
  **New event from text**: type "Lunch with Bob tomorrow 12:30" and press
  `Enter`, with the same preview as the calendar's quick add.
- **Right-click menus for events, contacts and tasks** — **Open**, **Edit**
  and **Delete** (tasks: **Mark as done**), also with the menu key or
  `Shift+F10`.
- **One occurrence or the whole series** — the quick look answers a
  repeating invitation for all its occurrences or for the one you clicked.
- **Undo for invitation answers** — the answer to the organizer waits a few
  seconds like any sent mail; **Undo** in its notice keeps it from going
  out (your calendar keeps the answer).
- **Recent mail on the contact card** — the newest messages with the person;
  a click opens one.
- **Conflicts of events** — an event changed in Nail and on the server
  offers in its editor which version to keep, like contacts do.
- **Drawing events on touch screens** — hold a finger on empty time, then
  drag to draw an event; a finger that moves at once scrolls.
- **Icons for place and call** — the place field and the quick look show a
  map pin, the quick look's **Join** a camera.
- **Favorites that act like views** — **Snoozed** and **Outbox** are shown
  as selected while their window is in front, and **Unread** and **Flagged**
  leave out the mail in Trash and Junk.
- **The searched folder in the folder pane** — when a search runs in one
  folder, the folder pane marks that folder with a search icon.
- **Rules on a whole list** — after **Ctrl+A** in the message list, **Run
  rule** in a row's menu runs the rule on every message of the list, and
  **Undo** takes the whole run back.
- **An account menu on the rail** — the account picture at the bottom of
  the navigation rail opens a menu: show an account (or all of them) in Mail,
  the account settings, or **Add account**.
- **One question for several unsaved messages** — when several messages
  with unsaved changes would close at once, Nail asks once and lists them.
- **A preview as tall as your message** — the Markdown preview grows with
  what you write, up to a limit, then scrolls.
- **Layout presets save with the settings bar** — a preset chosen in
  Settings → Layout & toolbars is applied with **Save** like every other
  setting, and **Discard** forgets it; the settings navigation marks the
  section you have unsaved changes in.
- **A grouped list of actions to add to a toolbar** — the toolbar
  customizer lists every action, grouped by where it applies; the search
  narrows the groups.
- **Events from a sentence for agents** — an AI agent connected over MCP can
  create an event from text such as "Lunch with Bob tomorrow 12:30", read in
  your time zone; you confirm it like every other change an agent asks for.
- **Reminders on tasks from agents and plug-ins** — tasks an agent or a
  plug-in creates or changes can carry up to ten reminders.
- **Shortcuts for pop-out windows** — `Ctrl+Shift+O` opens the window in
  front in a window of its own, `Ctrl+Shift+M` puts it back.
- **A "not junk" limit** — Settings → Junk mail has a limit below the junk
  threshold: mail scored between the two is unsure instead of not junk. The
  reader says when Nail is unsure, with the score, and offers **Mark as
  junk** and **Not junk**.

### Fixed in 0.8.12

- Past events in the agenda stay readable: they are shown in a muted text
  colour instead of fading the whole entry.
- Right-click menus of events, contacts and tasks use the theme's font, like
  every other menu.
- The account button at the bottom of the rail names the account the mail
  view shows (also **All accounts**), the one its menu marks; screen readers
  hear which account is chosen.
- `Ctrl+Shift+M` in a popped-out composer keeps what you just typed, like
  **Return to main window**.
- The first `Ctrl+K` after starting Nail puts the cursor in the command
  palette's search field, so typing works at once.
- The notice of an invitation answer puts the focus on its **Undo**, so the
  keyboard reaches it while the answer waits.
- Find a time and the scheduling suggestions keep to the exact working hours
  (for example 8:30 to 17:30) and working days, also on days the clocks
  change.
- Changing only the repeat rule of an imported event keeps its extra
  occurrences with their own lengths.
- Calendars whose colours are too close to tell apart (for example a
  server's blue next to Nail's blue) are shown in clearly different colours;
  a colour you pick in Nail is always shown as picked.
- The title of a short meeting in the week view is no longer hidden behind
  its small icons when the event has room for it; the icons sit at the end
  of the time line.
- A toolbar's **More** menu opens under the button, ending at its right edge.
- When **Retry** or **Dismiss** of failed changes does not work, the status
  bar says so beside the reason of the failure instead of replacing it.
- A plug-in's dialog with several buttons shows them together, in the order
  of your system.
- A sign / encrypt check of a message in the background stays up to date, so
  it is right as soon as you switch to that message.
- The plug-in manager window keeps its unsaved changes apart from the
  Settings page.
- Settings → Appearance no longer repeats the section's title.
- Server rules: "Upload now" always uploads the rules again, also when an
  upload was still running when you asked.
- Removing a shared Exchange mailbox removes its folders for good; a sync
  that was running at that moment no longer brings them back.
- Unsaved changes in a settings section are no longer lost when the section
  is shown right after switching to Settings.
- Moving quickly through the Settings sections no longer shows sections you
  already left again.
- Customizing the layout: a change made right after another (for example
  Reset to default just after moving a pane) no longer reports that
  `layout.kdl` was changed outside Nail.
- **Move to Other** / **Move to Focused** on a message in the reader opens
  its question with the message (the window was empty).
- Calendar subscriptions that moved for good are fetched from their new
  address, and the refresh interval a subscription asks for is kept.
- Reminders follow a change of the computer's time zone right away.
- Lists over several accounts order a conversation by the replies from every
  listed account.
- The server rules' status is kept over a restart of Nail.
- Searching the server for attachments or file names shows only messages
  that really match.
- Repeating events with extra dates that have their own end keep that end.
- The junk filter treats look-alike characters alike, and a large number of
  failing changes no longer fills the log with one line each.

## Nail 0.8.11 (`0.8.11`)

A calendar that reads well: every calendar in its own colour, events you can
read even when they overlap, a quick look at an event with one click, and
new events drawn straight onto the week.

### New in 0.8.11

- **Every calendar in its own colour** — events get a stronger tint of their
  calendar's colour with a solid edge, and the colour squares in the
  calendar list are larger. A new or newly found calendar without a colour
  gets one that no other calendar has yet, calendars that all showed the
  same blue get distinct colours once, and colours set on the server
  (CalDAV, Microsoft 365) are kept.
- **Overlapping events you can read** — events that overlap cascade, each
  later one indented and on top, so every title shows; short events show on
  one line with their start time.
- **A quick look at an event** — one click on an event shows it beside the
  week: when (with its length and time zone), where, the calendar, who is
  invited and what they answered, and **Join** for a call. **Edit**
  (**Enter**) opens the editor, **Delete** deletes, **Esc** closes it, and an
  invitation is answered right there with **Accept**, **Maybe** or
  **Decline** — an unanswered one also says what it overlaps. Organizers
  get **Send update**. A double-click opens the editor directly.
- **Draw new events on the week** — drag on empty time to draw an event in
  15-minute steps, type its title and press `Enter`; **More options** opens
  the editor. A click starts an hour-long event at the 15-minute step under
  the pointer; `Shift+↑` / `Shift+↓` and `Enter` do the same from the
  keyboard.
- **Type an event as a sentence** — type “Lunch with Bob tomorrow 12:30 at
  Corner café”, “Yoga every Monday 7pm”, “Offsite Dec 4 all day” or “Sync
  3-4pm” in the quick-add field under the calendar toolbar: chips show what
  Nail understood, worked out (the day, the start and end, the repetition,
  the place and the calendar), `Enter` adds the
  event and `Tab` opens the editor with it filled in (English).
- **Today and now at a glance** — today's date in a filled circle, the now
  line with a dot and the time beside the hours, under the events instead of
  over their text.
- **What an event card knows** — icons for repeats, people, reminders and
  read-only events; free time hatched. Nail knows your own answer to each
  meeting, also when you answered from another of your addresses:
  unanswered invitations look provisional, and declined ones are struck
  through (or hidden).
- **Working hours, weekends and week numbers** — time outside your working
  hours is hatched, days off are tinted, the grid opens at the start of your
  working day, and the week number shows when you switch it on.
- **Calendar preferences** — working hours and days, the first day of the
  week, week numbers and declined invitations in Settings → Calendar &
  contacts; time zones from the chip in the calendar toolbar.
- **Tasks in the calendar** — tasks due on a shown day appear in the all-day
  row with a check box, and a **Due this week** list next to the calendar
  lets you tick them off, add one, or drag one onto a time to block it.
- **Search in the calendar** — find events from the toolbar (**/** jumps
  there), grouped into upcoming and past; choose one to see its day.
- **Easier to read views** — the month view draws events of several days as
  one bar and other events as “dot, time, title” lines; the agenda has a
  time column, Today / Tomorrow, faded past events and a now line; the year
  view shades busy days; the free-time view has an hour axis, labelled busy
  times and the free time per day; the mini-month marks the shown days,
  event days and week numbers. Empty views say what to do next.
- **Narrow windows and phones** — the calendar list becomes a drawer, New
  event floats in the corner, and the week shows three days or one day
  instead of squeezing seven columns.
- **A shorter event editor** — the title in a large field, the time on one
  line with the day as text ("Fri, Nov 27, 2026") and the length, small
  choices for repeat, reminder, calendar, busy / free and call link, then
  the place, the people and the notes; the rest waits behind **More
  options**.
- **Invitations in the reader read faster** — one answer control with
  Accept first, a small strip of the day that shows what the invitation
  overlaps, everyone's answer on one line and the other actions in a
  **More** menu. The calendar part of the message no longer shows as an
  "Unnamed attachment".
- **Finding a time** — a lane per person with where their availability
  comes from, the meeting as a frame you drag (or move with the arrow keys)
  and suggested times as buttons; the texts no longer contradict each
  other.
- **Reminders say how soon** — "in 30 minutes", with the calendar's name
  and colour; **Dismiss** comes first and snoozing is one button with a
  menu of other times.
- **Agents see your working hours** — `find_free_time` can keep to your
  working hours and days, and `list_tasks` can list tasks due in a range
  ([MCP](mcp.md)).

### Corrected in 0.8.11

- **Calendar review fixes** — titles of overlapping and short events stay
  readable (a later meeting only cascades when the earlier title stays
  visible, titles wrap onto a second line, the time gives way before the
  title); the quick look stays inside the window when its details load and
  `Delete` keeps your place; month dots have their calendar's colour;
  “tomorrow” in quick add follows Nail's clock; search lists a repeating
  event by its next occurrence; one people summary everywhere; the
  scheduling grid and **Find a time** follow your working hours; **Accept**
  is the primary answer; tasks can be planned with a **Plan** button (no
  drag needed); free-time labels no longer collide; lengths read the same
  everywhere.

- **Changes wait seconds, not minutes, after a slow answer** — when the
  server is busy or slow for a moment, Nail tries your queued changes
  (moves, flags, deletes) again within seconds instead of waiting for the
  next check for new mail.

## Nail 0.8.10 (`0.8.10`)

Select a whole message list and act on it at once, however large it is.
Every dialog now works the same way, and nothing you typed is lost by
closing a window.

### New in 0.8.10

- **Select all with `Ctrl+A`** — in the message list, `Ctrl+A` (`Cmd+A` on
  macOS) selects the whole list: every conversation or message of the
  folder, the unified inbox, a search or a filter, including rows that are
  not loaded yet. The list shows how many are selected. `Ctrl`+click or
  `Shift`+click leaves single rows out again (from the keyboard:
  `Ctrl+Space` on the selected row, `Shift+↑` / `Shift+↓` for a range), and
  `Esc` clears the selection. Screen readers announce the count and when the
  selection ends.
- **One question before acting on the whole list** — every action on a
  whole list (archive, move, delete, read, flag, labels, snooze, junk) asks
  once how many conversations and messages it affects, and its button names
  the action ("Archive all"). It then runs as one change with one **Undo**;
  mail that arrives or is moved into the list while the question is open is
  left alone. With a filter such as **Unread**, the action reaches the same
  messages as when you pick the rows one by one (only the folder you are
  looking at). **Select
  all** is also in the command palette.

- **One way for every dialog** — buttons name what they do ("Save",
  "Delete folder"; never "OK" or "Yes"), sit in the order your system uses
  (on macOS the main button is at the right), and a finished task offers one
  **Done**. ×, `Esc` and **Cancel** always mean the same and never save or
  delete. See [Windows](windows.md#buttons-esc-and-unsaved-changes).
- **Unsaved changes are no longer lost** — closing an editor, the New theme
  window or Settings with changes asks **Save changes to “…”?** (Save, Don't
  save, Cancel) instead of dropping them.
- **Settings save when you say so** — a section with changes shows a bar
  with **Save** and **Discard**; leaving the section asks first. See
  [Settings](settings.md#saving-your-changes). This holds for every
  setting, switches and what an assistant or plug-in may do without asking
  included, and for choosing another account, client or key inside a
  section; the sections' own Save and Undo buttons are gone.
- **Questions instead of inline "Are you sure"** — **Remove account…**,
  **Delete virtual account…**, **Reset the filter…**, **Revoke…**,
  **Delete key…** and the remote access actions ask in a window that names
  what happens.
- **Add account** — **Cancel** on every step and one **Done** at the end;
  closing the wizard after typing your address asks before it is thrown
  away.
- **Questions that delete never default to it** — the red button names the
  action, Cancel has the focus, and `Enter` never deletes ("Delete
  permanently?" first; also "Delete folder", "Delete label", the Exchange
  deletes, "Discard draft", the calendar and rule deletes and a plug-in's
  "Send anyway").
- **Mail dialogs in the same pattern** — closing a message with unsaved
  changes asks **Save changes to “…”?** with **Save draft**; `Enter` in
  **Subject** no longer sends (`Ctrl+Enter` does). Apply labels and
  categories save with **Save**, Automatic replies closes on **Save**, Print
  offers **Print**, **Save as PDF…** and **Cancel**, and discarding a draft
  in the Outbox asks first. See [Composing mail](composer.md).
- **Calendars, contacts and tasks ask before deleting** — the event and task
  editors keep their buttons in view, **Delete…** asks first, and so do
  deleting contacts (from the card, the list, the `Delete` key and the
  contact editor), deleting a contact group and removing a calendar source.
  Calendar settings, New calendar and a contact group's edits ask before
  they are lost. **Cancel
  meeting** is red and **Keep meeting** has the focus. The editors and the
  rules window ask before unsaved changes are lost. See [Calendar, contacts
  and tasks](calendar-contacts-tasks.md#the-event-task-and-contact-editors).
- **Appearance saves when you say so** — a picked theme, the accent, text
  size and corners apply with the section's **Save**; the toolbar and column
  editors save the same way. Applying someone else's theme is a wizard with
  **Next**, **Apply theme**, **Back** and **Cancel**.
- **Assistants end the same way** — import, export, back up, restore, the
  diagnostics bundle, the recovery key, pairing a device and installing a
  plug-in have **Cancel** on every step and end with one **Done**. **Restore
  now** is never the default button. The smartcard PIN prompt says
  **Unlock**; the welcome screen has one **Get started**, and × skips it.
- **Asked before it is gone** — clearing a connection log, removing a
  plug-in and removing the recovery key now ask first (Cancel is the
  default).
- **Plug-in dialogs look like Nail's** — their buttons sit in Nail's footer
  in your system's order, with a **Cancel** of their own.
- **Shortcuts, plug-ins and server rules save with the bar too** — new,
  removed and reset shortcuts, turning a plug-in on or off, its permissions
  and settings, and the Exchange inbox rule switches wait for **Save**;
  deleting an inbox rule on the server asks first.
- **Your own window keeps your changes** — opening Settings or the rules
  window in a window of its own, or returning it to the main window, asks
  first when it has unsaved changes.
- **Screen readers hear the save bar** — Settings announces unsaved, saved
  and discarded changes, and the focus moves to the section's title after
  **Save** or **Discard**.

### Corrected in 0.8.10

- **No more "Too many conversations at once"** — acting on many selected
  conversations (for example archiving or deleting several hundred) could
  fail with "Too many conversations at once; select fewer", although they
  held far fewer messages than Nail can handle. There is no limit on the
  number of conversations any more: a very large action runs in parts in
  the background and is still undone as one, and its confirmation shows the
  true number of messages.
- **Large actions are faster** — actions on very large selections (tens of
  thousands of messages) run in the background in parts and are still
  undone with a single **Undo**. Mail that arrives after you confirm a
  Delete or a move is left alone. Archiving and moving many messages is
  about four times faster.

## Nail 0.8.9 (`0.8.9`)

Moving or deleting hundreds of messages at once is reliable again: the
status bar shows what is really still being saved, message lists stay
right, and the Move window no longer moves mail somewhere you did not
mean.

### Corrected in 0.8.9

- **"Saving changes" ends when the changes are saved** — after moving or
  deleting many messages in a few steps, the status bar could keep saying
  "Saving 14 changes" until Nail was restarted, although everything had
  reached the server. It now shows the real number of changes still
  waiting, for all accounts together, including waiting folder changes,
  Gmail labels and Exchange changes, and it returns to idle once they are
  saved, even after very large bulk actions.
- **Failed changes say why** — when changes could not be saved, the status
  bar names the real reason (for example no connection, or the server
  refused), also after a restart, and with several failures how many there
  are. **Retry** and **Dismiss** act on all of them at once; after
  **Dismiss**, a message you moved or deleted shows again where the server
  still has it.
- **Lists stay right after large moves** — messages you moved could still
  show in their old folder, or in another folder, until a restart. Nail now
  refreshes the open lists and the selection when it notices it fell
  behind, and moved messages no longer linger as selected rows.
- **No moved messages back in their old folder** — when the server rebuilt
  a folder (a UIDVALIDITY change) while moves out of it were still being
  saved, the moved messages could show again in the old folder. They no
  longer do.
- **The Move window moves only where you choose** — `Enter` used to move to
  the first folder whose name merely contained what you typed. Now the
  arrow keys highlight a folder and `Enter` takes the highlighted one (or a
  folder whose name you typed in full); better matches come first, and the
  folder the mail is in is no longer offered. Moving into Drafts, Trash or
  Junk asks first, with the number of messages.
- **Received mail in Drafts opens in the reader** — any message in a Drafts
  folder used to open in the composer as a draft. Now only real drafts do;
  other messages there open in the reader, and **Move out of Drafts** (in
  the reader's toolbar, the message menu and the command palette) takes
  the selected message back to the Inbox (real drafts stay). Continuing such
  a message from another client or an agent now makes a new draft and never
  replaces or deletes the original.
- **Received mail in Drafts is no longer deleted** — in 0.8.8, continuing a
  received message that sat in a Drafts folder could delete that message
  for good when the draft was saved, sent or discarded. Nail now never
  deletes a message that is not a draft this way, and drafts linked like
  that in 0.8.8 are unlinked when you update.
- **No message hidden after a waiting move** — a second copy of a message
  (for example from a mailing list) that arrived while moving the first
  copy was still being saved now shows up once the move is done.

## Nail 0.8.8 (`0.8.8`)

Run your rules on exactly the mail you choose, a redesigned rules window,
and pickers instead of typing folder or account names. Search now runs while
you type, several rules run at once, and there is a new theme, Paper.

### New in 0.8.8

- **Run rules where you want** — right-click messages or a folder and pick
  **Run rule**, or choose **Run on** in the rules window: the selected
  messages, the current folder, or where the rule applies. A new rule can
  be saved and run in one step.
- **A clearer rules window** — the buttons stay at the bottom, problems
  show as a small badge you can hover, and **Test rule** shows its results
  right under the rule, with **Apply to these**. **Recent runs** show when
  and where each run happened, and Delete and closing with unsaved changes
  ask first.
- **Pick instead of type** — folders, accounts, tags, addresses, mailing
  lists and header names have a searchable list (folders as a tree). You
  can still type a value yourself.
- **Rules from a message** — **Create rule from message** and **Add to
  rule…** in the mail menu. Next to each condition, a button offers the
  mail's sender, domain, recipients, subject, list and folder.
- **Search while you type** — no need to press Enter. A mistake in the
  query shows as a small badge with an explanation, and the list stays
  where it is.
- **Several rules at once** — select rules in the rules window with
  Ctrl+click, Shift+click, Shift+arrows, Ctrl+arrows and Space, or Ctrl+A. **Run** runs them all in
  list order, and one Undo takes the whole run back. **Test** previews each
  rule, grouped by rule.
- **One Exchange badge per rule** — the number adds up the reasons over all
  your Exchange accounts. Hover it, or move the keyboard focus to the rule,
  to see each account.
- **Values button in the right place** — "Values from this mail" now sits
  right after a condition's value, before "Match upper and lower case".
- **Run on stays** — the Run on choice stays while you pick other rules.
- **Pickers everywhere** — account, folder and address fields in Settings
  use the same searchable picker: junk, server rules and vacation reply,
  Also my addresses, searchable decrypted mail, agent (MCP) accounts and
  hidden folders, import and export, key lookup and automatic replies.
  Fields that take several values show them as chips.
- **Your most-used addresses first** — an empty address field lists the
  addresses you use most, before you type anything. The vacation reply's
  "Reply from" and "Also my addresses" offer only your own addresses.
- **New theme: Paper** — a warm light theme with paper tones and a blue
  accent.

## Nail 0.8.6 (`0.8.6`)

AI agents can work with all your drafts again, and they ask before sending
or deleting instead of failing.

### Corrected in 0.8.6

- **Agents send and delete again** — when an agent (for example Claude
  Code) asked to send a draft or delete messages, the request was refused
  at once and the agent was told you had denied it, without any question.
  Now Nail asks you in its own window, as it should.
- **Agents find your drafts** — agents can change and send drafts you wrote
  in Nail, or that they wrote in an earlier session, using the id they see
  when they read your Drafts folder.

## Nail 0.8.5 (`0.8.5`)

Continue writing your drafts straight from the Drafts folder, plus security
updates for HTML mail and sending.

### Corrected in 0.8.5

- **Drafts open in the editor** — double-click a draft in the Drafts folder,
  or select it and press Enter, to go on writing it. The reader and the
  right-click menu offer **Continue writing** too.
- **Drafts from other mail programs** — a draft you started in webmail or on
  another device opens for editing as well. When Nail saves it, it replaces
  the old copy on the server, so you do not end up with two.
- **The Outbox in the sidebar** also appears while you have saved drafts,
  so they are easy to find.

### Security in 0.8.5

- **HTML mail is cleaned more thoroughly** — the part of Nail that removes
  scripts and other active content from HTML mail now also handles crafted
  SVG and MathML correctly.
- **Sending mail is safer** — a server or attacker on the network can no
  longer slip false replies past Nail when the connection is secured, mail
  text cannot be turned into server commands, and a recipient address in
  quotes reaches exactly that address.
- **Connections from AI tools (MCP)** are better protected against
  oversized requests and answers.

## Nail 0.8.4 (`0.8.4`)

Links in mail work on macOS and Linux, and opened attachments are safer.

### Corrected in 0.8.4

- **Links in HTML mail on macOS and Linux** — pointing at a link shows where
  it goes, a click opens it in your browser, and a link that looks
  suspicious asks first, as on Windows.
- **The right-click menu over a message** (Copy, Select all) appears on
  macOS and Linux, and in the browser version too.
- **Labels and buttons** on macOS and Linux can no longer be selected like
  text by accident.
- **Attachments in the browser version** — Open and Save download the file
  instead of showing an error.
- **Long attachment names** keep their file type when opened, so the right
  program starts.
- **Save as PDF on macOS and Linux** points straight to the print dialog's
  PDF printer instead of asking for a file it cannot write.
- **Web addresses with an apostrophe** in plain-text mail are one link.

### Security in 0.8.4

- **Opened attachments are marked as downloaded from the internet**, so
  Windows SmartScreen, Office's Protected View and macOS Gatekeeper check
  them like any downloaded file.

## Nail 0.8.3 (`0.8.3`)

Open attachments directly, and file dialogs on macOS and Linux.

### Added

- **Open an attachment** — click an attachment's name, or its new Open
  button, to open the file with your system's program. An attachment Nail
  flags as dangerous asks first. In a browser the file downloads.
- **Links in plain-text mail** — web addresses in plain-text messages are
  links now.

### Corrected

- **Save as on macOS and Linux** — saving an attachment shows the system's
  file dialog, like on Windows.
- **Links that could not be opened** on macOS are reported instead of being
  dropped silently.

## Nail 0.8.2 (`0.8.2`)

A security update of the preview.

### Security

- **Plug-in packages and backups** are checked more strictly: Nail refuses
  an archive whose entries disagree with each other or that contains a
  name twice, so a crafted file cannot hide content from Nail's checks.
- **Mail with HTML** is cleaned with an updated sanitizer that closes two
  ways to sneak scripts into a message.
- **Secure connections** and other components are updated for published
  security advisories.

### Changed

- **One update address** — Nail looks for updates in the latest release
  on GitHub; the choice of an update channel in Settings → Updates is gone.

## Nail 0.8.1 (`0.8.1`)

A bug-fix update of the preview: links in mail, a window that turned white,
and the warnings above a message.

### Fixed

- **Links in mail open in your browser** — clicking a link in an HTML
  message used to load it inside the message, where most sites show only
  "This content is blocked". Now a click opens your default browser
  (`mailto:` links open the composer).
- **See where a link goes** — while the pointer is over a link, or the
  keyboard is on it, a small bar at the bottom of the reader shows its
  target. When the link shows one address but leads to another, the bar
  says so, and Nail asks before opening it. See [Mail](mail.md).
- **Shorter warnings** — the list of things to be careful about shows at
  most three entries (with **Show all**), joins identical warnings into one
  with a count, and keeps long addresses on one line.
- **No more white window** — when the page inside Nail's window crashes or
  stops responding, Nail now reloads it by itself and writes what happened
  to its log; an error while drawing shows a screen with **Reload** instead
  of a white window. `Ctrl+Shift+R` reloads the window.
- **Narrow windows** — the buttons for pictures from the internet no
  longer run past the edge of a narrow reader; long labels end in "…".
- Calendar reminders can no longer pile up without end.

## Nail 0.8 (`0.8.0`)

This is a preview of Nail for Windows: mail,
calendar, contacts and tasks with IMAP, POP3, Gmail and Microsoft Exchange,
end-to-end encryption, a customizable look and layout, plug-ins, AI agents
through MCP, and the remote UI. A preview is meant for testing:
please keep a [backup](backup-restore.md) of your data.

### New in this version

- **Real windows** — every window over the main window can be moved,
  resized from any edge or corner, maximized (double-click the title bar),
  snapped to the left or right half and moved / resized from the keyboard
  (`Alt+F7` / `Alt+F8`, `Ctrl+F6` between windows). Nail remembers where
  you put each kind of window. Tool windows no longer block the main
  window; questions block only the window they came from. See
  [Windows](windows.md).
- **Several messages at once** — each message has its own composer window,
  titled by its subject; in the desktop app a window can pop out into its
  own window on your desktop.
- **Delete permanently?** now asks before deleting, with the number of
  messages.
- **Conversation actions like Gmail** — Archive, Delete, Move, Snooze,
  Junk, read / unread and flags on a conversation row act on the whole
  conversation (Delete takes your replies in Sent along); one **Undo** in
  the notice (or `Z`) puts every message back. Each message in the
  conversation has its own **More** menu for actions on that message only.
- **HTML mail at its own height** — in the conversation feed short HTML
  mail takes only the room it needs and long newsletters show in full.
- **HTML mail as designed** — newsletters and mail from Outlook or Gmail
  keep their style sheets, colours and pictures sent inside the message.
- **Every window size** — the views, windows, dialogs and Settings adapt
  when you make Nail's window smaller or larger: windows stay on screen,
  form fields line up, and each dialog keeps its buttons visible at the
  bottom.
- **Import from other programs** — Thunderbird profiles (local folders,
  address books, and your accounts and filters as suggestions; passwords
  are never imported), mbox and Maildir files, folders of `.eml` files,
  calendar (`.ics`) and contact (`.vcf`) files. Imported mail goes into
  **Local Folders** on this computer or into a folder of one of your
  accounts. See [Importing and exporting](import-export.md).
- **Export** folders to mbox, `.eml` or Maildir, calendars to `.ics`, address
  books to `.vcf`.
- **Backups** — one encrypted file with your settings, look, layout, rules,
  accounts (without passwords), Local Folders, local calendars and contacts,
  plug-ins and, if you choose, your keys. Check a backup at any time; see
  what a restore would change before it changes anything. See
  [Backups and restoring](backup-restore.md).
- **The whole database is encrypted** when encryption at rest is on, and a
  **recovery key** gets your data back if the key in the Windows Credential
  Manager is lost. See [Recovery key](recovery-key.md).
- **Smartcards and tokens** for signing and decrypting with S/MIME and
  OpenPGP; Nail asks for the PIN when it needs it and never stores it. See
  [Smartcards](smartcards.md).
- **Command palette** — press **Ctrl+K** and type: every action in one list,
  with its shortcut. See [Command palette](command-palette.md).
- **Printing** of messages, conversations, events and agendas, and **Save as
  PDF** in the desktop app. See [Printing](printing.md).
- **Diagnostics bundle** for support: you see exactly what goes in before it
  is saved, and nothing is sent anywhere. See [Diagnostics bundle](diagnostics.md).
- **Exchange**: large messages (over 4 MB) are uploaded in pieces with
  progress; sending as or on behalf of a shared mailbox; folder sync
  policies; moving messages between mailboxes and to Gmail accounts. See
  [Microsoft Exchange and Microsoft 365](exchange.md).
- **Gmail and Exchange conversations** are shown as the server groups them.
- **Faster first sync of large mailboxes**: tested with 100,000 messages.
- **Faster start of the app**: the code that only the built-in demo needs
  is no longer loaded when you use your own accounts, and the rest loads in
  parallel parts. In web mode without remote sign-in, the browser console no
  longer shows an error when Nail checks whether a sign-in is needed.

### Changes to existing data

- If you use encryption at rest, Nail encrypts the database file itself on
  the first start of this version (in the background). Create a recovery
  key afterwards (**Settings → Recovery key**).
- Imported mail creates a new local account, **Local Folders**, on first
  use.

### Known limits

- Smartcard keys that require the PIN for every single use, and EdDSA /
  Curve 25519 keys on OpenPGP cards, are not supported yet.
- Thunderbird calendars are not imported directly; export them from
  Thunderbird as `.ics` and import that file.
- HTML mail is printed as text.
- Importing into an account files mail into the account's existing folders
  only; new folders are created only in Local Folders.
- Signed or encrypted messages over 4 MB cannot be sent through Microsoft
  Graph.
- The installers of this preview are not code-signed yet:
  Windows SmartScreen may warn when you start them. Choose **More info**,
  then **Run anyway**.
