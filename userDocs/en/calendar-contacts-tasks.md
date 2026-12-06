# Calendar, contacts and tasks

This page explains Nail's calendar views, the event editor (including
repeating events), contacts and groups, merging duplicate contacts, tasks,
reminders, and where calendars and address books come from.

Calendars, contacts and tasks are **widgets** like the message list, so your
`layout.kdl` decides where they appear (see [Layout options](#layout-options)
below). Every change you make is saved on this computer at once and sent to
the server in the background, also when you are offline for a while.

## Opening the calendar, contacts and tasks

**Calendar**, **Contacts** and **Tasks** are views of their own: click them
on the navigation rail, or press **Ctrl+2**, **Ctrl+3** and **Ctrl+4**
(also **g c**, **g p** and **g t**; **Ctrl+1** or **g m** goes back to
Mail). A view stays as you left it when you switch away and back. The
calendar view shows the mini-month and your calendars beside the calendar
views, with a toolbar for **Find a time** and **Sync calendars and
contacts**; **New task**, **New contact**, printing, importing and
**Calendars and address books** are under its **More**. **New event** in
the calendar's own header is the view's main button. In the calendar
view the keys **t** (today), **n** / **p** (next / previous), **d**, **w**,
**m**, **y**, **a** (day, week, month, year, agenda) and **c** (new event)
work.

## Calendar views

A calendar widget shows one of these views. The toolbar shows **Today**,
**Previous** and **Next**, the days shown, a switch for the views (Day,
Week, Month, Year, Agenda, Free time), the time zone chip and **New
event**; the row below has the quick-add field and the search field. When
the calendar is too narrow for the switch and the whole range, a **View**
menu takes the switch's place. Events show their
title, time and place on a tint of their calendar's colour with a solid
bar in the colour on their leading edge.

- **Quick add:** the field under the toolbar reads a sentence such as
  “Lunch with Bob tomorrow 12:30 at Corner café”. While you type, chips
  show what Nail understood, worked out: the title, the day (“Thu, Nov 26”),
  the start and end (“12:30 – 1:30 PM”, or all day), the repetition, the
  place and the calendar the event goes to. **Enter** adds the event to your default calendar and shows its
  day, **Tab** opens the event editor with everything filled in, **Esc**
  empties the field. Without a date or time the event goes on the shown day
  at 9:00. The same field is in the command palette (`Ctrl+K`): **New
  event from text** opens it in a small window from anywhere in Nail; it
  stays open for the next event, and **Tab** closes it as the editor opens.
- **Search:** the search field (**/** puts the cursor there) finds events
  by title, place and notes. A repeating event is listed by its next
  occurrence (or its last, once the series has ended). The results are
  grouped into **Upcoming** (soonest first) and **Past** (latest first); **↓ / ↑** and **Enter**, or
  a click, show the event's day.
- **Time zones:** the chip with the globe names the zone the views show
  (and a second zone, if you added one). Choose it to show the calendar in
  another zone or to add a second zone as an extra hour column; the choice
  is saved with your calendar preferences. A calendar whose layout sets
  `time-zone` or `secondary-zone` keeps those.

| View | What it shows |
| --- | --- |
| Day, Days, Week, Work week | A time grid: the hours of the day from top to bottom, one column per day, all-day events in a row on top |
| Month | Every day of the month (days of the months before and after are dimmed, today's date is a filled circle). Events of a day or more are one bar across their days; other events are lines with a dot in the calendar's colour, the start time and the title. **n more** opens the day when not all fit |
| Year | Twelve small months with their names. Each day is shaded by how many hours are booked (the darker, the busier), today is ringed. Choose a day to see it |
| Agenda | The events of the next days as a list: a time column, the calendar's colour as a dot, the title and the place. The day headers (**Today**, **Tomorrow**, then the date) stay on top while you scroll, past events are faded and a red line marks now. An event that runs past midnight shows **until 1:00 AM** on its second day |
| Free time | When you are free during the working hours (from your calendar preferences, at least 30 minutes by default) of the next five work days of your calendar preferences, starting with the shown day; the other days are left out, and the next and previous pages follow on from the shown days. An hour axis runs above the days, busy times show their titles (overlapping meetings as one block), each day says how much time is free, and a day without free time says why (for example **Busy all day: Team offsite**). Choose a free stretch to plan an event there |

When there is nothing in the days shown, the view says so and offers **Back
to today** and **New event**, and names the nearest event before or after
(choose it to see its day).

### Narrow windows and phones

In a window narrower than 900 pixels (or the web mode on a phone) the
calendar uses the whole width: **Show calendars** (the panel button in the
toolbar) opens the mini-month, the calendar list and **Due this week** as a
drawer (**Esc**, **Close** or choosing a day closes it), and **New event**
is a round button floating in the corner. A week whose day columns would get
narrower than about 90 pixels shows three days, then one day; **Previous**
and **Next** then move by the days shown. On touch screens **New event**
floats in any window.

Events are shown in their calendar's colour. When two calendars you show
have colours too close to tell apart (for example a blue a server set next to
Nail's blue), the one whose colour came from the server is shown in the next
clearly different colour of Nail's palette; nothing is changed on the server.
A colour you pick in Nail, from the palette or typed as **Other colour**, is
always shown as you picked it. An event that
repeats says so when you move to it with a screen reader.

Right-click an event (or press the menu key or **Shift+F10** on it) for
**Open** (its quick look), **Edit** and **Delete**. Contacts in the contact
list have **Open**, **Edit** and **Delete…**, tasks **Edit**, **Mark as done**
(or not done) and **Delete**.

### What the time grid shows

- **Overlapping events** cascade: each later event is indented a little and
  drawn on top of the earlier ones with a thin outline, so every title stays
  readable (each keeps at least 60 % of the day's width). Events that start
  at the same time stand side by side, and an event with free room beside
  it uses that room.
- **Short events** (under 45 minutes) show on one line: the title, then the
  start time.
- **Small icons** on an event show that it repeats, has other people, has a
  reminder, or is read-only; they make room for the title when the event is
  narrow. Time you marked as **free** is hatched.
- **Invitations you have not answered** look provisional: a dashed outline,
  no fill and a question mark. **Declined** events are struck through, or
  hidden when you switch off showing declined events in **Settings →
  Calendar & contacts**.
- **Today** has its date in a filled circle. The **now line** runs across
  today with a dot at its start, faintly across the other days, and shows
  the time in the hour column; it lies under the events, so it never crosses
  their text.
- **Working hours:** time outside your working hours (8:00 to 18:00, Monday
  to Friday by default) is hatched and days off are tinted; the grid opens
  scrolled to the start of your working day. With **week numbers** switched
  on, the week's number (ISO 8601) shows in the top-left corner.
- **Tasks due** on a shown day appear in the all-day row with a check box:
  tick it to mark the task done.

### Creating events on the grid

- **Drag on empty time** to draw a new event: it snaps to 15-minute steps,
  and a label shows its times and length while you drag. When you let go, a
  small window asks for the title: **Enter** (or **Save**) adds the event to
  your default calendar, **More options** opens the full editor with the
  times and the title, **Esc** drops it.
- **Click empty time** to start an hour-long event at the 15-minute step
  under the pointer; **double-click** opens the editor there at once.
- **On a touch screen**, hold a finger still on empty time for a moment,
  then drag to draw the event; a finger that moves at once scrolls the
  grid, and a short tap works like a click.
- **With the keyboard:** in the hours of the grid, **Shift + ↑ / ↓** extend
  the range by an hour, **Enter** asks for the title of an event over it.
- **Drag a task** (from the all-day row or the **Due this week** list) onto
  a time to block that time for it: an event with the task's title and a length of an
  hour; the task stays. Without a mouse, or on a touch screen, use the task's
  **Plan** button (the calendar with a plus): it puts the event at the slot
  you last chose in the grid, or at the next whole hour today.

The **mini-month** (a small calendar for any window) and **today's agenda**
follow the same day: choosing a day in the mini-month shows it in every
calendar view. The mini-month marks the days the calendar shows as a band,
puts a dot in each calendar's colour under days with events, keeps today
marked when you page to other months and shows week numbers when you turn
them on. Weeks start on the day your language uses (Monday in German, Sunday
in American English), unless you choose another day in the calendar
preferences.

### Calendar preferences

**Settings → Calendar & contacts → Calendar preferences** sets the working
day (**Working day starts** / **ends**, 8:00 to 18:00 by default), the
**Work days** (Monday to Friday), the day the **Week starts on**, **Show
week numbers** (ISO weeks, as printed in European calendars) and **Show
declined invitations** (struck through; off leaves them out). Changes apply
with the page's **Save**. The free-time view, the scheduling grid and **Find
a time** use the working day; the time grid shades the time outside it.

### Due this week

Below the calendars, **Due this week** lists the open tasks due this week.
Tick one to complete it, or add a task due today with the field below the
list. Drag a task onto the week, or press its **Plan** button, to block time
for it (the task stays).

### Moving events

- **With the mouse:** drag an event to another time or day; drag its bottom
  edge to make it longer or shorter. In the month view and the all-day row,
  drag an event to another day.
- **With the keyboard:** move to the event and press **Alt + ↑ / ↓** (15
  minutes earlier / later), **Alt + ← / →** (a day earlier / later; in the
  month view **Alt + ↑ / ↓** move by a week), **Alt + Shift + ↑ / ↓**
  (shorter / longer). **Delete** deletes the event.

Moving or deleting one occurrence of a repeating event asks whether the
change is for **this occurrence**, **this and following occurrences** or
**all occurrences**; the button names what happens (**Save changes**, or the
red **Delete events**, which `Enter` never presses).

### The event, task and contact editors

The editors' buttons stay at the bottom of the window while you scroll:
**Delete…** on the left (it asks first, for example **Delete the event
“Lunch”?** with **Delete event** and **Cancel**), **Save** and **Cancel** on
the right, in your system's order. `Ctrl+Enter` in the notes saves. ×, `Esc`
and **Cancel** with unsaved changes ask **Save changes to “…”?** (**Save**,
**Don't save**, **Cancel**).

Events of read-only calendars (subscriptions, shared calendars you cannot
change) cannot be moved.

### Keyboard in the calendar

| Where | Keys |
| --- | --- |
| Hours of the time grid | Arrow keys move between hours and days, **Home** / **End** to the first / last hour, **Shift + ↑ / ↓** extend the range, **Enter** asks for the title of a new event there |
| Month view | Arrow keys move between days, **Home** / **End** to the start / end of the week, **Enter** shows the day |
| Mini-month, year view, date picker | As in the month view; **Page Up** / **Page Down** go to the previous / next month, with **Shift** a year |
| An event | **Enter** opens its quick look (double-click opens the editor), **Delete** deletes it, **Alt** + arrows move it |
| Anywhere in the calendar | **/** puts the cursor in the search field |
| Quick add | **Enter** adds the event, **Tab** opens the editor, **Esc** empties the field |

Your layout can also bind keys to the calendar actions (for example **t** for
today); see [Layout options](#layout-options).

## The quick look

Click an event (or press **Enter** or **Space** on it) to see it at a glance
in a small window beside it, without leaving the week:

- the title with its calendar's colour, the day, the time with its length
  and time zone ("3:00 – 4:00 PM · 1 hour · UTC"), the calendar and the
  place;
- the people: how many answered what ("3 people · 2 accepted, 1 not
  answered") and the first few names with their answers;
- **Join** when the event has a call link;
- **Edit** opens the full editor, **Delete** deletes the event (a repeating
  event asks which occurrences first; a deleted event can be brought back
  with **Undo**), and **Send update** sends your changes to everyone when you
  organize the meeting;
- for an invitation, **Accept**, **Maybe** or **Decline** answer it there and
  then. An invitation you have not answered yet also says which of your
  events it overlaps. For a repeating invitation, **Answer for** chooses
  **All occurrences** or **One occurrence** (the one you clicked).
- an answer that goes to the organizer as an email waits a few seconds in
  the outbox, like any mail you send: **Undo** in the notice that appears
  keeps it from going out. Your calendar keeps the answer.

Keys: **Enter** edits (the **Edit** button has the focus), **Delete** deletes,
**Esc** or a click elsewhere closes it, and the focus goes back to the event.
A double-click on an event opens the editor directly.

## The event editor

Open an event from its quick look (**Edit** or **Enter**) or by
double-clicking it, or create one with **New event**, by double-clicking an
hour or a day, or with **More options** after drawing it on the grid (see
[Creating events on the grid](#creating-events-on-the-grid)). The editor shows
the common things first:

- **Title** in a large field at the top.
- **When** on one line: the day as text in Nail's language ("Fri, Nov 27,
  2026"; click it to pick another day from a month), the start and end
  times, how long the event is ("Length: 1 hour") and its **time zone**.
  The end's day shows only when it differs from the start's (an event over
  midnight or over several days); **All day** turns the times off. Times are
  typed or changed part by part with the arrow keys; the 12- or 24-hour
  clock follows Nail's language, not the system's. An event can have **no
  time zone** (the same clock time everywhere, for example "lunch at noon"
  while travelling).
- **Options** as a row of small choices:
  - **Repeats:** never, daily, weekly, monthly or yearly. While the event
    repeats, the details appear below: every n days / weeks / months / years,
    the weekdays, monthly on the same day or on the first / second / … / last
    weekday, ending never, after a number of times or on a date, and a
    sentence that says what you chose ("Every 2 weeks on Monday, Thursday,
    until 31 Dec 2026"). Repetitions made in other programs that this editor
    cannot show are kept as they are ("custom rule") unless you replace
    them.
  - **Reminder:** none, at the start, or 5, 10, 15 or 30 minutes, an hour
    or a day before. Other reminders show as **Custom reminders**; edit them
    under **More options**.
  - **Calendar**, with its colour.
  - **Show me as** busy or free.
  - **Call link:** links to join a video call or dial in.
- **Place:** where the event is ("Add a place or room"), marked with a map pin.
- **Changed here and on the server:** when an event was changed in Nail and
  on the server before Nail could save it, the editor says so and offers
  **Keep the server's version** or **Keep my version**; the editor closes once
  you chose, so open the event again to see the version you kept.
- **People:** a line that says who answered what, the attendees (add people
  by address; suggestions come from your contacts; each attendee has a role
  and shows their answer) and when everyone is free (see
  [Finding a time](invitations-and-gmail-labels.md#finding-a-time)).
- **Notes.**
- **More options:** the end's day, a different time zone for the end (a
  flight), **Also show the times in** (the start and end in a second zone
  while you edit), **Status** (confirmed, tentative, cancelled),
  **Visibility**, the **Web page** and every reminder in detail (any number,
  a time before or after the start or end).

When you open one occurrence of a repeating event, choose what to change:

| Choice | What happens |
| --- | --- |
| This occurrence | Only this occurrence changes. The repetition itself cannot be changed here |
| This and following occurrences | The series ends before this occurrence and a new series with your changes starts with it |
| All occurrences | The whole series changes. Moving this occurrence moves every occurrence by the same amount |

The delete button follows the same choice.

## Right-click menus

Right-click an item (or press Shift+F10 or the menu key on it) for its
menu. The menus are the layout's (`context:calendar.event`,
`context:contacts.row`, `context:tasks.row`,
`context:calendar-list.calendar`), so you can change them with
[Customize menus](customization.md#customize-menus).

- **An event:** **Open** (the quick look), **Edit…**, **Accept**,
  **Maybe** and **Decline** for an invitation you have not answered that
  way yet (the whole series), **Duplicate** (the editor opens on a copy
  without the people, at the same time), **Print the event…** and
  **Delete** (not for read-only events; Undo in the notice).
- **A contact:** **Open**, **Edit…**, **New message**, **Merge
  contacts** (the selection), **Export vCard…** (the export assistant on
  the contact, or on the selection when it holds the contact: one `.vcf`
  file) and **Delete…**.
- **A task:** **Edit…**, **Mark as complete**, **Due today** and
  **Delete**.
- **A calendar** in the calendar list (also its **…** button): its
  settings, show or hide it, a **Colour** submenu, and remove or
  unsubscribe.

## Undoing a change

Every event, contact and task you create, change, move or delete can be
undone for an hour: the notice that appears after saving or deleting has
**Undo**. One save is one change, also when it touched several items (one
occurrence, a series split in two, a task with its subtasks, several
contacts deleted at once); **Undo** puts all of them back as they were.

- The earlier version goes back through the same queue as your own edits,
  so it reaches your CalDAV, CardDAV or Exchange server the same way. An
  item you created is deleted again; a deleted one comes back, also when
  the server has deleted it already.
- If the item was changed again since — by you, on another device or by
  someone else on the server — Nail does not overwrite the newer version:
  the undo is refused and says so.
- Invitations, updates and cancellations that went out cannot be taken
  back. Undoing a change whose mail went out asks first: send the attendees
  an update with the earlier version (or a cancellation, when you undo
  creating the meeting), or change only your calendar and leave them alone.
  Nail never mails them without asking. Answers to invitations are not
  undone here.
- Changes an AI agent or a plug-in made are undone the same way, from
  **Settings → Agents (MCP)** (the activity log) or the plug-in's activity
  (see [Connecting AI agents](mcp.md#what-agents-can-change)).
- The undo still works after you restart Nail, until the hour is over.

## Reminders

When a reminder is due, Nail shows it in a small box at the bottom of the
window (the desktop app also shows a system notification). It says how soon
the event starts ("in 30 minutes"), its time and calendar, with the
calendar's colour on its edge. **Dismiss** comes first; **Snooze 10 minutes**
reminds you again in ten minutes, and the arrow beside it offers 5, 15 or 30
minutes, an hour or tomorrow morning; **Open** shows the event or task. Dismissing is saved in the
event or task (on the server too), so your other devices stop reminding you;
snoozing applies to this computer.

- Reminders follow your [notification settings](junk-snooze-notifications.md):
  with notifications switched off you see the box in Nail but no system
  notification. During **quiet hours** reminders still appear, without a
  sound.
- Reminders that came due while Nail was not running appear when it starts.
  Those more than two hours late are listed but do not pop up a notification.
- When more than three reminders are due at the same moment (for example
  after Nail was closed for a while), you get one notification that says how
  many there are instead of one each; every reminder still shows in Nail.
- Events that repeat every minute or every second do not remind you. For one
  event or task Nail keeps the next 20 reminders and the last 3 missed ones;
  later ones follow as time goes on.
- All-day events and events without a time zone remind at the clock time of
  the computer's time zone; when you travel, they follow.
- Turn a calendar's reminders off in its settings in the calendar list.
  Subscriptions do not remind you unless you ask for it
  (`alarms=#true`, see the [accounts reference](accounts-reference.md)).

## Contacts

The Contacts view has a header with the search, **New contact** and a
**More** menu (**Groups…**, **Find duplicates…**, and **Delete** while a
contact is chosen). The contact list searches by name, address, phone number or organization,
and filters by address book and group. Choose a contact to see its card:
photo, every email address, phone number, address, web page and extra field,
birthday and anniversary, notes, groups, the contacts it is linked with,
**Recent mail** with that person (the newest messages from or to the
contact's main address; click one to open it in Mail) and upcoming meetings
with that person. A contact changed in Nail and on the server at the same
time offers **Keep the server's version** and **Keep my version**.

- **New contact** / **Edit** open the contact editor: name parts and how the
  name is shown, nicknames, organization and job title, any number of email
  addresses, phone numbers, addresses, web pages and chat addresses (each
  with a kind such as home or work, and one marked as preferred), birthday
  and anniversary (the year may be unknown), notes, categories, extra fields
  and a photo. Choose another address book to move the contact.
- **Select several contacts** with **Ctrl**-click or **Shift**-click, or with
  **Shift + ↑ / ↓** in the list; **Space** adds or removes the contact you
  are on. **Delete** deletes the selection after a question (**Delete 3
  contacts?**; **Cancel** has the focus), **Enter** edits. The card's and
  the editor's **Delete…** ask the same way.
- **Groups…** manages contact groups: create, rename, delete, choose
  members (contacts of the same address book) and extra addresses. Each
  group saves on its own; **Delete group…** asks first (the contacts stay).
  Close the window with × or `Esc`; with unsaved changes to a group, that
  and choosing another group ask **Save changes to “…”?** first.
- **Find duplicates…** merges contacts step by step: pick a group of
  duplicates, choose what the merged card keeps, then **Merge N contacts**;
  **Back** and **Cancel** are there on every step.
- The **Collected addresses** book holds addresses Nail collected from
  mail you sent. It stays separate, so your real address books stay clean.
- When you write an email, the **To**, **Cc** and **Bcc** fields suggest
  addresses from your contacts (address books with suggestions on), the
  Collected addresses and the people you wrote to recently, best matches
  first. A contact's address beats a collected one; addresses you use often
  and recently rank higher.

### Merging duplicates

**Find duplicates…** lists contacts that look like the same person (same
email address, phone number or name). With two or more contacts selected,
the button merges those instead. Choose the main contact and, where the
contacts differ, which name, organization, birthday and so on to keep;
email addresses, phone numbers and addresses are combined (untick the ones
you do not want).

Contacts in the **same address book** as the main contact are merged into it.
Contacts in **other address books** stay where they are, **linked** to the
main contact, so each account keeps its own card. The card lists linked
contacts; **Unlink** separates one again.

## Tasks

The Tasks view has a header with **New task**. The task list shows open
tasks of your task lists, subtasks below their
task. Tick a task to complete it; a repeating task moves on to its next
date instead. Overdue tasks are marked.

- **Add a task to …** adds a task quickly; **New task** opens the editor.
- Without open tasks the list says so and points to the field and **New
  task**.
- The task editor has the title, task list, **Subtask of**, status, percent
  done, priority, start and due date (each with or without a time), notes,
  location, web page, categories, repetition (needs a due date) and
  reminders. Its **Subtasks** section completes, opens and adds subtasks.
- A task created from an email links back to it (**Show the email**).

Keyboard: **↑ / ↓** move between tasks, **← / →** hide / show subtasks,
**Space** completes, **Enter** opens the editor, **Delete** deletes the task
and its subtasks.

## Calendars, address books and subscriptions

The calendar list shows your calendars and task lists by where they come
from: this computer, each account, and your subscriptions together. Click a
calendar's colour square to hide or show it in the views (hidden calendars
still sync and remind). Its **…** menu opens **Settings…** (name, colour,
reminders), hides or shows it, picks a colour, and removes it (a
subscription is unsubscribed; Nail asks first). The **+** next to a group
creates a **New calendar** or **New task list** there (on this computer and
on CalDAV servers), or adds a **New subscription…**, and opens **Calendars
and address books…** and **Import…**. An Exchange account's group has no
**+**: Nail cannot create calendars there. When the list is longer than the
sidebar, it scrolls above the tasks due this week. The same is in
**Settings → Calendar & contacts**. Closing **Settings…**, **New calendar** or **New task list** with
×, `Esc` or **Cancel** after changing something asks **Save changes to
“…”?** first.

**Calendars and address books…** shows every source with its state (up to
date, syncing, offline, sign-in failed) and the last sync; **Sync now** and
**Remove…** work per source (**Remove…** asks first: the server keeps the
calendars, you can add the source again). The window has no Close button;
close it with × or `Esc`. To add one, choose:

- **Subscription (ICS / webcal):** the address of a calendar feed, such as
  public holidays. Subscriptions are read-only. Nail fetches them only over
  encrypted connections (`https:`; a `webcal:` link is fetched that way) and
  never from this computer or your local network (addresses such as
  `localhost` or `192.168.…`), also not when a feed forwards Nail there. A
  feed that has moved and forwards to its new address keeps working.
- **CalDAV server** or **CardDAV server:** choose the mail account whose login
  to use (Nail finds the server from the account's domain), or enter the
  server address, user name and password.

**Test** checks the connection and lists what it found; **Add** saves the
source in `accounts.kdl` (see the [accounts reference](accounts-reference.md)).

**Import…** reads an iCalendar file (`.ics`) or a vCard file (`.vcf`), shows
what it holds, and imports it into the calendar or address book you choose.

### Opening files and links with Nail

When Nail is your app for `.ics` and `.vcf` files and `webcal:` links (see
[Installing Nail](installing.md)), opening one starts Nail (or uses the
running one):

- an `.ics` or `.vcf` file opens the import window with its preview —
  choose the calendar or address book and **Import**;
- a `webcal:` link opens **Calendars and address books** with the address
  filled in as a new subscription — **Test**, then **Add**.

Importing an item that is already in the chosen calendar or address book
(the same `UID`) updates it instead of adding it twice.

### Create an event or task from an email

**Create event from email** and **Create task from email** (reader toolbar
and the message's right-click menu) open the editor filled in from the
selected message: its subject as the title, the sender and recipients as
attendees (not you), and a link back to the message. When the message
carries an invitation or event (`.ics`), its details are used instead.

## CalDAV and CardDAV servers

**Finding the server.** With a mail account chosen, Nail looks for the
calendar and contact server of the account's domain; with an address
entered, it starts there. In order it tries: the address you entered (and
its `/.well-known/caldav` or `/.well-known/carddav`), the domain's DNS
service records (`_caldavs._tcp` / `_carddavs._tcp`, asked through your
system's DNS), the domain's `/.well-known/` address, and for Gmail
addresses Google's servers. **Test** shows what it found.

**Signing in.** Passwords are sent only over encrypted connections
(`https:`); plain `http:` is accepted only for a server on this computer.
Your password goes only to the server you entered or Nail found: when that
server sends Nail on to another server that asks for the password, Nail
does not send it there and says so — enter that server's address yourself
if you trust it.
Google calendars and contacts use Google sign-in (OAuth2) instead of a
password. Passwords and sign-ins stay in the Windows credential store.

**Syncing.** Nail checks each source every 15 minutes (subscriptions every
6 hours, or what the feed asks for; at least 5 minutes, see `refresh=`) and
right after you change something. While the server cannot be reached the
source shows **Offline** and Nail tries again, waiting longer each time; your
changes wait on this computer. **Sign-in failed** means the server refused
the password or sign-in: correct it in the source's settings.

**When the same item changed on the server and here**, the server's version
wins and is shown; your version is kept. The contact card
says **Changed here and on the server** — choose **Keep the server's
version** or **Keep my version** (which then replaces the server's).

Messages you may see:

| Message | Meaning |
| --- | --- |
| The server could not be reached / did not answer in time | No connection; Nail tries again |
| The secure connection to the server failed | The server's certificate is not trusted (or the address is wrong) |
| The server refused the sign-in | Wrong user name or password, or the sign-in expired |
| No calendar or contact server was found | Discovery found nothing: enter the server's address |
| The item changed on the server | Another device changed it first; see conflicts above |
| The server's sync information expired | Nail lists the collection again from the start (nothing is lost) |

## Calendar and contact files

Nail keeps every calendar item and contact **as it came** (the original
iCalendar or vCard text) and changes only what you edit, so properties
other programs added (and Nail does not show) survive your edits and the
next sync. Some details:

- vCard 2.1 files (older Outlook and phones) are read; a 2.1 card that you
  edit is saved as vCard 3.0. vCard 3.0 and 4.0 stay in their version.
- Time zones are recognized by their names (IANA names such as
  `Europe/Berlin`, Windows / Outlook names such as "W. Europe Standard
  Time", and the zone definitions in the file). A zone Nail does not
  recognize gives a warning in the import preview; its times are converted
  using the definition in the file.
- Subscriptions that give times without a zone are read in the feed's own
  time zone (`X-WR-TIMEZONE`), as Google and Outlook.com publish them.
- Characters in Windows (ANSI) and UTF-16 files are converted.
- Items that repeat every minute or every second (other programs can make
  them; Nail's editor cannot) show at most their first 2,000 occurrences.
- Blocks nested more than 32 levels deep in a file are skipped and reported
  as unreadable lines (real calendars nest four levels at most).

## Layout options

The widgets and their options (all optional):

| Widget | Options |
| --- | --- |
| `calendar` | `view` (`day`, `multi-day`, `week`, `work-week`, `month`, `year`, `agenda`, `free-time`), `views` (the views the switcher offers, separated by spaces), `days` (days of `multi-day`, `agenda`, `free-time`), `calendars` (calendar ids; default all shown), `time-zone`, `secondary-zone` (a second hour column), `hour-start`, `hour-end`, `scroll-to` (hour shown first), `max-events` (month), `duration` (free-time minutes), `work-start`, `work-end` (free-time hours; default: the working day of the calendar preferences), `header=#false` (no navigation bar), `view-switch` (`segmented`, the default, or `menu`: a drop-down) |
| `mini-month` | `time-zone`, `calendars` |
| `agenda` | `days` (default 1: today), `time-zone`, `calendars` |
| `task-list` | `lists` (task list ids), `show-completed`, `sort` (`due`, `priority`, `title`, `manual`), `quick-add`, `header=#true` (the Tasks view's header with the title and **New task**) |
| `contact-list` | `address-books` (ids), `page-size`, `header=#true` (the Contacts view's header with the title, the search, **New contact** and **More**) |
| `contact-card` | — |
| `calendar-list` | `actions` (`menu`, the default: a **…** menu per calendar, or `buttons`), `show-sources` (`#false` = one list without source headers); the list ends with **Due this week** |
| `pim-settings` | — (the settings page's Calendar & contacts section) |

Actions for toolbars, menus and keys: `calendar.goto-today`,
`calendar.next`, `calendar.previous`, `calendar.view "month"`,
`calendar.new-event`, `calendar.calendars`, `calendar.event-from-message`,
`tasks.new`, `tasks.from-message`, `contacts.new`, `contacts.groups`,
`contacts.merge`, `pim.import`, `pim.sources`, `pim.sync`, and
`pim.calendar.open`, `pim.contacts.open`, `pim.tasks.open` (they show the
view; `view.show "calendar"` does the same). The default layout's views show
the windows `calendar`, `contacts` and `tasks`, with the toolbar
`calendar`. Key bindings can use the contexts `calendar`,
`contacts` and `tasks`:

```kdl
keys context="calendar" {
    bind "t" "calendar.goto-today"
    bind "n" "calendar.next"
    bind "p" "calendar.previous"
    bind "m" "calendar.view \"month\""
}
```

Every part of these widgets can be styled in `theme.kdl` (parts such as
`calendar.event`, `calendar.month.day`, `calendar.month.bar`,
`calendar.month.line`, `calendar.agenda.entry`, `calendar.quick-add.chip`,
`calendar.search.hit`, `calendar.drawer`, `calendar.fab`, `due-tasks.item`,
`contact-list.item`,
`task-list.item`, `pim.datetime`, `pim.toast`; states such as `:today`,
`:selected`, `:outside`, `:busy`, `:recurring`, `:done`, `:overdue`). The
calendar colour reaches an event as its left border colour.
