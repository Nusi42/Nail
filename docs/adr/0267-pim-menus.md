# 0267 — Calendar, contacts and tasks menus from `layout.kdl`

Status: accepted (2026-12-02)

## Context

ADR 0251 (R8) gave events, contacts and tasks right-click menus whose items were built in the components
(`EventItem`, `ContactList`, `TaskList`), and the calendar list had its own "…" menu of local items. They could not
be changed in `layout.kdl`, had no plug-in slot and did not follow the layout's rules. The R10 contract (ADR 0264)
added the context parts `calendar.event`, `contacts.row` and `tasks.row` (`calendar-list.calendar` existed) and
registered the PIM menu actions disabled.

## Decision

1. **Default menus in `defaults/layout.kdl`**, each ending with `slot "plugins"`:
   - `context:calendar.event`: `event.open`, `event.edit` | `event.accept`, `event.tentative`, `event.decline` |
     `event.duplicate`, `print.event` | `event.delete`;
   - `context:contacts.row`: `contact.open`, `contact.edit`, `contact.compose`, `contacts.merge` |
     `contact.export` | `contact.delete`;
   - `context:tasks.row`: `task.edit`, `task.complete`, `task.due-today` | `task.delete`;
   - `context:calendar-list.calendar`: `calendars.settings`, `calendars.show`, `calendars.hide`,
     `calendars.color` | `calendars.remove`, `calendars.unsubscribe`.
2. **What a menu acts on.** Each item element registers the data it shows (the occurrence, contact, task or
   calendar with how it can be removed) in a `WeakMap` keyed by the element (`features/pim/menuSubjects.ts`). A
   right-click, the menu key or Shift+F10 on the item opens its part's layout menu through the app's one context
   menu host (`features/menus`), with the item element as the menu's target; the actions read the subject of the
   open menu's target. Opening a menu selects the item as a click does (an event becomes the selected one, so
   `print.event` prints it; a contact outside the selection becomes the selection, inside it the selection stays).
3. **Hidden when not applicable.** An action's `enabled` decides per item: Delete not on read-only items, Complete
   and Due today not on finished or read-only tasks, Show / Hide by the calendar's state, Remove for local and
   CalDAV calendars, Unsubscribe for subscriptions, New message only with an address. The host leaves disabled
   entries out and tidies the separators.
4. **Answers from the event menu are PIM actions.** `scheduling.accept` / `tentative` / `decline` answer the
   selected message's invitation; in the calendar the selected message is unrelated to the event under the
   pointer, so the event menu uses `event.accept` / `event.tentative` / `event.decline`, which send
   `RespondToInvitation` with the event as target for the whole series (the quick look's default). They are offered
   when the user is an attendee, not the organizer (`EventInstance::my_status` is set), the event is writable and
   the answer differs from the current one.
5. **Duplicate opens the editor on a copy**: the occurrence's fields at its time, as a single event, without
   organizer and attendees (saving the copy never invites anyone), in the same calendar when it is writable. The
   copy is saved only when the user saves it.
6. **Due today** sets a date-only due date of today in the local zone and drops a start after that day.
7. **Calendar colours** are a dynamic submenu (`calendars.color` with a menu source, ADR 0222) of
   `calendars.set-color "<palette id>"` entries; the current colour is named "(current)" and has a check icon (a
   layout menu has no radio items). Run as an item, `calendars.color` opens the calendar's settings.
8. **Not in the palette.** The menu actions act only on a menu's item, so their palette descriptions are hidden.
9. **`contact.export` opens the export wizard** on the contacts the menu acts on (the selection when it holds
   the contact). The core gained `ExportSource::Contacts { contact_ids }` (one vCard file whatever the count;
   `StorePimSource::contacts`); the wizard got the source kind `contacts`, enabled only when a contact's menu
   opened it (`portabilityStore.exportContacts`), so the target path, the Save dialog, the job and its report
   are the wizard's as for every export.
10. The calendar list's "…" button opens the same layout menu under itself (`aria-expanded` follows the open menu);
    the `actions=buttons` option keeps its settings and remove buttons.

## Consequences

- The PIM menus can be changed, hidden and extended in `layout.kdl` like every other menu, and plug-in commands
  appear in their slot.
- PIM items open their menus with their own `contextmenu` and Shift+F10 handlers (the DOM parts of events vary by
  view and the context menu targets carry no PIM ids); they open the menu through `features/menus`
  `openTargetMenu` with `elementTarget(part, element)`, so position, focus return and Shift+right-click
  "Customize this menu…" are the host's.
- The Vitest helper `features/pim/menuTesting.tsx` renders PIM widgets with the host against the regenerated
  `default-layout.json`, so the tests read the shipped menus.
