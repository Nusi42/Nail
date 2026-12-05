# Junk mail, snooze and notifications

This page explains how Nail decides what is junk, how snoozed messages come
back, and when you get a new-mail notification.

## Junk mail

Nail uses two sources to decide whether a message is junk:

1. **Your server.** If **Trust the server's Junk flags** is on (the default),
   a message the server delivered into its Junk folder or marked as junk
   counts as junk. A message marked as not junk counts as not junk, even when
   it is in the Junk folder. These decisions also teach Nail's own filter.
2. **Nail's own filter** (optional, off by default). It learns from you.
   Every time you choose **Mark as junk** or **Not junk**, it learns
   which words, senders and links show up in your junk and in your normal
   mail. Each account has its own filter: choose the account at the top of
   Settings → Junk mail (type its name or pick it from the list).

Nail's filter gives each arriving message a junk score from 0 to 100:

| Score | What happens |
| --- | --- |
| At or above your threshold (default 90) | The message is marked as junk and, if **Move junk to the Junk folder** is on, moved there. |
| At or below your "not junk" limit (default 20) | The message is treated as normal mail. |
| In between | Nail is **unsure**. The message stays where it is. You can see the score in the reader. |

The filter starts working only after you have marked enough messages as junk
**and** as not junk (10 of each by default). Until then it does nothing.

Junk decisions travel to the server as message keywords (`$Junk`,
`$NotJunk`; older programs also write `Junk` or `NonJunk`), next to other
keywords mail programs keep for themselves, such as `$Forwarded` or
`$MDNSent`. Nail reads and keeps them, but they are never your tags: they
do not appear as tags on messages, in the tag picker or in search
suggestions, rules and agents (MCP) and plug-ins do not see them as tags,
and adding or removing tags never changes them.

### Running the junk filter on mail you already have

The filter normally looks only at arriving mail. To check mail that is
already there — for example after the filter learned enough — right-click
messages and choose **Run junk filter**, or right-click a folder and choose
**Run junk filter on this folder**. Both appear once the filter of the
account has enough training.

- Nail scores each message **without learning from it**, so running the
  filter again never makes it more sure of its own mistakes.
- Messages you decided about yourself (**Mark as junk** / **Not junk**, here
  or in another mail program) are left alone, and so is mail already in
  Junk or Trash. Messages of an account whose filter is not trained enough
  are left alone too.
- Junk is moved to the Junk folder (or only marked as junk when **Move junk
  to the Junk folder** is off or the account has no Junk folder). An unsure
  score is not junk.
- Nail tells you how many messages it checked, how many it found and moved
  or marked, and how many it left alone. **Undo** puts the whole run back.
- This works whether or not the filter checks arriving mail (the
  **Classify arriving mail with Nail's junk filter** switch). When no
  account of the messages has a trained filter, Nail says so and changes
  nothing.

**Nail never deletes mail.** Junk is only marked and moved, so you can always
get a message back. **Not junk** moves a message from the Junk folder
back to the Inbox. You can undo a mark, and the filter forgets what it
learned from that mark.

Nail does not store the text of your mail in its filter. It keeps only
scrambled fingerprints of the words, and counts for each one. The filter
does not grow without end: it remembers the words of your latest 1,000
marks (so you can change your mind about them), and when it holds very many
words it forgets the ones seen in only one message.

## Snooze

Snoozing hides a message until a time you pick. **Snooze…** offers quick
choices (later today, tomorrow, next week, …): choosing one snoozes at once
and closes the window. For another time, fill in the date and time and
choose **Snooze** (or press `Enter`); **Cancel** snoozes nothing. The message moves to a
hidden folder called **Snoozed** on your server, and it gets a `$Snoozed`
mark so other mail programs can recognize it. At the time you picked, Nail
moves it back to the folder it came from. If that folder no longer exists,
the message goes to the Inbox.

- If you already have a folder called **Snoozed** (made by you or another
  mail program), Nail leaves it alone and keeps showing it; its own hidden
  folder is then called **Nail Snoozed**.
- On Exchange the hidden folder is hidden on the server too: Outlook and
  other mail programs do not show it. Nail creates it with the first
  snooze and finds it again on every computer.
- A snooze is saved together with the change that hides the message, so a
  message snoozed just before Nail closes keeps its wake-up time and the
  folder it returns to.
- Mail that ends up in Nail's hidden folder without a wake-up time (for
  example moved there by another program) comes back to the Inbox the next
  time Nail starts, so nothing stays hidden for good. Nail only does this
  where the server keeps marks like `$Snoozed` and new ones like the
  wake-up time: always on Gmail and Exchange, and on an IMAP server when
  the server says so for the hidden folder (it allows any new mark there,
  or names no limits at all, which the IMAP standard reads as "every mark
  is kept"). Elsewhere such mail stays in the hidden folder and keeps being
  listed as snoozed.

### Snoozing on several computers

The wake-up time also travels with the message, as a mark
`$NailSnoozeUntil-…` on the server. When you use Nail on two computers
with the same account, each one keeps the other's snoozed mail hidden until
its time, lists it under **Snoozed** with that time, and brings it back
then, even when the computer that snoozed it is off. Snoozing it again on
either computer changes the time for both. Whichever computer is first
brings the message back; when that is not the one that snoozed it, the
message goes to the Inbox, because only the computer that snoozed it knows
the folder it came from. Mail snoozed with a Nail version before 0.8.17 has no such mark;
the computer that snoozed it adds the mark when it starts with 0.8.17 or
later, so update Nail on every computer. The mark never shows up as a tag.

If the two computers ended up with different hidden folders (for example
**Snoozed** and **Nail Snoozed**), each one hides and reads both. When both
bring the same message back at the same time, the second finds it already
back and shows no failed operation.

On Gmail the wake-up time is a label, on Exchange a category. Nail removes
such a label or category a day after its time, once no message carries it,
so they do not pile up in your label and category lists.

- Nail keeps the wake-up times on your computer. Snoozed mail comes back on
  time even without a connection. The move on the server happens when you
  are online again.
- If Nail was closed when a message was due, it comes back as soon as Nail
  starts.
- Times follow your computer's clock and time zone. "Tomorrow at 8:00" means
  8:00 on your clock, also on the night the clocks change. If you pick a
  time that the clock skips (for example 2:30 on the night the clocks go
  forward), the message comes back at 3:30.
- You can snooze a message for at most ten years.

## New-mail notifications

Nail checks the following, in this order, to decide whether a new message
shows a notification:

1. **Notifications off:** no notification.
2. **Quiet hours:** no notification. Messages that arrive during quiet hours
   do not notify later either.
3. **Rules:** a rule with the action "Notify" or "Don't notify" decides.
4. **Junk:** messages filed as junk do not notify, unless a rule says so.
5. **Folder setting:** a notification setting for the folder decides.
6. **Account setting:** a notification setting for the account decides.
7. **Default:** new mail in the Inbox notifies. If you choose "All folders",
   every folder notifies except Sent, Drafts, Trash and Junk.

To give a folder its own setting, use **Add a folder of …** under the
account in Settings → Notifications: type part of the folder's name or open
the list with **▾** and pick it from the account's folder tree (see
[choosing a folder](settings.md#choosing-a-folder-an-account-or-an-address)).

**Quiet hours** use your computer's time zone. A range like 22:00–07:00
crosses midnight. It belongs to the day it starts on: if you choose Friday
only, Saturday 03:00 is quiet and Friday 03:00 is not. The end time is not
included, so at 07:00 notifications start again. On the nights the clocks
change, quiet hours still end at 07:00 on your clock.

**Bursts:** when several messages arrive in the same folder within a few
seconds, you get one notification ("5 new messages in Work") instead of
five. It shows the newest message's sender and subject if previews are on.

**Where they appear:** the desktop app shows Windows notifications. In a
browser (remote access), Nail shows the browser's notifications once you
allow them (**Allow notifications in this browser** in Settings →
Notifications).

When snoozed messages come back, you also get a notification (one per
folder they return to), unless notifications are off or it is quiet time.
