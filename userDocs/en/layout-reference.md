# Layout reference (`layout.kdl`)

What Nail shows and where — panes, widgets, message list rows, toolbars,
menus and keyboard shortcuts — comes from one file, `layout.kdl`, in your
Nail configuration folder. How things look is set in
[`theme.kdl`](theme-reference.md).

This page covers what works in the current version (M1).

## The short version

Create `layout.kdl` in your configuration folder and change only what you
want; everything else comes from the built-in default layout:

```kdl
layout "My layout" extends="default" {
    keys context="list" {
        bind "e" "mail.archive"
        unbind "k"
    }
}
```

Save the file and Nail updates immediately. If the file has a mistake, Nail
keeps the last working layout and tells you the line and column of the
problem.

The complete default layout ships with Nail as `defaults/layout.kdl`.

## File structure

```kdl
layout "<name>" extends="default" {
    breakpoint min-width=900 {
        window "main" { … }
    }
    window "composer" { … }
    actions { action "<id>" … }
    keys context="<context>" { bind "<key>" "<action>" }
    toolbar "<name>" { item "<action>" }
    menu "<name>" { item "<action>" }
}
```

`extends="default"` starts from the default layout. Without it, the file
must be complete; it needs at least a `main` window.

The file format is [KDL](https://kdl.dev) version 2. A long node can
continue on the next line after a `\`.

## Windows and breakpoints

A `window` holds exactly one root node: a container or a widget. The main
window is called `main`.

`breakpoint` chooses a different tree depending on the window width (in CSS
pixels, both bounds inclusive). The first breakpoint that fits wins; a
`window` outside any breakpoint fits every width.

```kdl
breakpoint min-width=900 {
    window "main" { split "horizontal" { folder-tree; message-list; message-view } }
}
breakpoint max-width=899 {
    window "main" { tabs { folder-tree; message-list; message-view } }
}
```

If your file defines a window (in any breakpoint), it replaces all of the
default's trees for that window.

Besides `main`, the default layout has these windows. The ones named in
the `views` section (`mail`, `calendar`, `contacts`, `tasks`, `settings`)
show as views inside `main`, behind the navigation rail (see
[Views and the navigation rail](#views-and-the-navigation-rail)); in a
layout without a `view-host` they open over the main window instead. The
others always open over the main window (Escape or the close button closes
them). Their content is laid out like any other window:

| Window | Opened by | Default content |
| --- | --- | --- |
| `mail` | the rail, `view.mail` (Ctrl+1) | the folder pane, the list header and list, and the reader (a `split`, `tabs` when narrow) |
| `calendar` | the rail, `view.calendar`, `pim.calendar.open` (Ctrl+2) | a `toolbar`, then the mini month and `calendar-list` beside the `calendar` |
| `contacts` | the rail, `view.contacts`, `pim.contacts.open` (Ctrl+3) | `contact-list header=#true` beside `contact-card` |
| `tasks` | the rail, `view.tasks`, `pim.tasks.open` (Ctrl+4) | `task-list header=#true` |
| `settings` | the rail, `settings.open` (Ctrl+,) | `settings-page` (its sections come from the `settings-page` section) |
| `composer` | `mail.compose`, `mail.reply`, `mail.reply-all`, `mail.forward` | `composer` with `security-composer` below it |
| `outbox` | `outbox.open` | `outbox` |
| `move` | `mail.move` | `folder-picker` |
| `account-setup` | `account.add` | `account-setup` |
| `rules` | `rules.open`, `rules.create-from-message` | `rule-manager` (also in Settings → Mail & junk) |
| `snoozed` | `snooze.list` | `snooze-list` |

```kdl
window "settings" {
    settings-page id="settings-page"
}
```

### Window size and behaviour

A `window` node can say how the window behaves when it opens over the main
window (or, in the desktop app, in a window of its own):

| Property | Meaning | Default |
| --- | --- | --- |
| `size="<width>x<height>"` | size when it first opens, in pixels | `720x520` |
| `min-size="<width>x<height>"` | the smallest size you can resize it to | `360x240` |
| `modal=#true` | blocks the rest of Nail while open (meant for confirmations) | `#false` |
| `resizable=#false` | fixed size: no resize handles, no maximize or snap | `#true` |
| `pop-out=#true` | the desktop app offers **Open in new window** for it — only for windows that show what Nail stores (the default layout: composer, settings, rules, outbox, snoozed); an editor of what is selected in the main window opens empty in a window of its own | `#false` |
| `instances="multiple"` | several can be open at once (one composer per draft) | `"single"` |

Sizes are between 120 and 16384 pixels, and `size` cannot be smaller than
`min-size`. A window in several breakpoints takes its properties from all
of them. If your file redefines a window without these properties, it keeps
the default's; the ones you set replace the default's one by one.

```kdl
window "composer" size="900x700" min-size="520x400" instances="multiple" {
    composer id="composer"
}
```

Where you moved or resized a window is remembered separately (in
`window-state.json` next to your configuration files), not in `layout.kdl`.

## Containers

Every node can have an `id` (lowercase words, unique within one window
tree) and a `label`.

Any node, container or widget, can be hidden with `hidden=#true`: it keeps
its place and options, but Nail does not show it, and its neighbours take
its space. Remove the property (or set `hidden=#false`) to show it again.

```kdl
split "horizontal" id="panes" sizes="260px 1fr" {
    stack id="sidebar" hidden=#true {
        folder-tree id="folders"
    }
    message-list id="list"
}
```

### `split`

Panes next to each other (`"horizontal"`, the default) or on top of each
other (`"vertical"`), with draggable dividers.

```kdl
split "horizontal" sizes="240px 1fr 1.4fr" \
    min-sizes="160px 280px 320px" max-sizes="480px none none" \
    collapsible="true false true" {
    folder-tree
    message-list
    message-view
}
```

| Property | Meaning |
| --- | --- |
| `sizes` | Starting size of each pane: `px`, `%`, `fr` (share of the free space), or `auto` (as wide as its content, like the navigation rail). One value per pane. |
| `min-sizes`, `max-sizes` | Limits per pane; `none` for no limit. |
| `collapsible` | `true` or `false` per pane. |
| `resizable` | `#false` for fixed sizes: the panes cannot be resized and no divider is drawn between them (each pane keeps its own border, like the navigation rail's). |

### `stack`

Children from top to bottom. `sizes` works like for `split`; `auto` means
"as tall as its content". Without `sizes`, bars (toolbar, status bar,
account switcher, text) take their natural height and everything else
shares the rest.

```kdl
stack sizes="auto 1fr" {
    toolbar toolbar="reader"
    message-view
}
```

### `tabs`

One child at a time with a tab strip. `active` is the tab shown first
(counting from 0). Tab titles come from the children's `label`.

```kdl
tabs active=1 {
    folder-tree label="@layout.pane.folders"
    message-list label="@layout.pane.messages"
}
```

## Widgets

A widget is a node named after its kind. Its properties are its options.

| Widget | Options |
| --- | --- |
| `account-switcher` | `show-status` (`#true`/`#false`): a dot per account showing its connection state |
| `folder-tree` | `show-unread` (`#true`/`#false`), `show-account-badges` (`#true`/`#false`), `sections` (any of `favorites accounts smart-folders`, in the order shown; default all three), `favorites` (the unified folders under Favorites: any of `all-inboxes unread flagged snoozed drafts sent outbox`; default `all-inboxes flagged snoozed drafts`), `collapsible` (`#true`/`#false`: sections fold away; Nail remembers which), `account-colors` (`#true`/`#false`: a colour dot per account), `compose` (`#true`/`#false`, default `#true`: the **New message** button on top), `check-mail` (`#true`/`#false`, default `#true`: the **Check for new mail** button beside it). The grouped pane (New message, Favorites, one section per account, smart folders) appears as soon as one of `sections`, `favorites`, `collapsible`, `account-colors` or `compose` is set; without them the older single-account tree is shown |
| `list-header` | above the message list: `search` and `hint` (the search field with the key that focuses it — the default layout binds `/` to `search.focus`), `title` and `counts` (the folder's name with its counts, e.g. "All inboxes · 102 unread · 4 accounts"), `chips` (filter chips: any of `all unread flagged attachments`; they search with `is:unread`, `is:flagged`, `has:attachment` inside the shown folder) — each `#true`/`#false` except `chips` |
| `nav-rail` | the navigation rail (see [Views and the navigation rail](#views-and-the-navigation-rail)): `show-labels` (`#true`/`#false`, default `#false`: visible labels under the icons; screen readers always hear them), `show-logo` (`#true`/`#false`, default `#true`) |
| `view-host` | — (shows the active view, remembers the last one; see [Views and the navigation rail](#views-and-the-navigation-rail)) |
| `settings-page` | `search` (`#true`/`#false`): the settings page of the `settings-page` section (see [The settings page](#the-settings-page)) |
| `message-list` | `page-size` (number), `group-by` (`none`, `date`, `sender`), `threads` (`off`: one row per message, `collapsed`: one row per conversation (the default layout's), `expandable`: one row per conversation that opens into its messages; `expanded`, an older value, still means one row per message like `off`), `follow-search` (`#true`/`#false`: show search results while a search is active), `columns` (column order, written back by Nail); `row` templates |
| `message-view` | `headers` (e.g. `"from to cc date"`), `mark-read` (`#true`/`#false`: mark a message read when it is shown); `row` templates |
| `thread-view` | `mode` (`cards`: the conversation as a feed of cards, oldest first — the default layout's; `strip`, or no `mode`: the older strip above a separate `message-view`), `card` (with `mode="cards"`: which per-message widgets an open card shows, in order — any of `security-message security-warnings remote-content junk-verdict sync-message-body message-view`; default all), `headers` and `mark-read` (passed to the card's `message-view`), `expand` (strip only: `latest`, `unread`, `all`, `none`: which messages start opened), `hide-single` (strip only: `#true`/`#false`, hide for messages without replies) |
| `search-bar` | `scope` (`account`, `folder`, `all`), `hints` (`#true`/`#false`: suggest search fields while typing), `live-check` (`#true`/`#false`: point out mistakes while typing) |
| `composer` | `send-later` (`#true`/`#false`: offer "Send later") |
| `outbox` | — |
| `folder-picker` | — (the "Move to folder" list) |
| `account-setup` | — (the "Add account" assistant) |
| `account-settings` | — |
| `virtual-account-editor` | — |
| `rule-manager` | — (the filter rules: list, editor, test and run history; see [Filter rules](rules.md)) |
| `mcp-clients` | — (MCP clients, their access and the activity log; see [Connecting AI agents](mcp.md)) |
| `mcp-context-indicator` | — (the notice shown while an agent reads what is on screen) |
| `security-keys` | — (keys and certificates: import, create, export, trust, find online; see [Signing and encryption](security.md)) |
| `security-identities` | — (signing and encryption defaults per sender address) |
| `security-settings` | — (encryption at rest, online key lookup, searching encrypted mail) |
| `security-autocrypt` | — (Autocrypt setup message: send to your other devices, import) |
| `security-message` | — (the signature / encryption badge and the sender check badge of the shown message, each with details) |
| `security-warnings` | — (warnings about deceptive links and risky attachments of the shown message) |
| `security-composer` | — (Sign and Encrypt switches with the key status of every recipient) |
| `config-errors` | `hide-when-valid` (`#true`/`#false`): show nothing while every config file is valid (see [Customizing](customization.md#all-configuration-errors-at-once)) |
| `toolbar-editor`, `key-binding-editor`, `column-editor` | — (the Customize editors for toolbars, shortcuts and list columns; see [Customizing](customization.md#editing-toolbars-shortcuts-and-columns)) |
| `sieve-status` | — (server-side rules: ManageSieve per account, the script's state, where each rule runs; see [Server-side rules and vacation replies](server-side-rules.md)) |
| `vacation-editor` | — (the vacation reply of an account) |
| `junk-settings` | — (Nail's junk filter per account and its training; see [Junk mail, snooze and notifications](junk-snooze-notifications.md#junk-mail)) |
| `junk-verdict` | — (in the reader: "This message is junk" with **Not junk**) |
| `snooze-list` | — (the snoozed messages with **Wake up now**) |
| `notification-settings` | — (new-mail notifications, per account and folder, quiet hours, a test notification, allowing them in the browser; see [Junk mail, snooze and notifications](junk-snooze-notifications.md#new-mail-notifications)) |
| `sync-folder-policies` | — (what each folder downloads; see [Reading and organizing mail](mail.md#messages-that-are-not-downloaded-yet)) |
| `sync-message-body` | — (in the reader: "Only the headers are stored" with **Download full message**) |
| `smart-folders` | `editable` (`#true`/`#false`): offer "Save current search" and remove buttons (see [Customizing](customization.md#smart-folders-saved-searches)) |
| `toolbar` | `toolbar`: the name of a `toolbar` definition (required) |
| `status-bar` | `items`: any of `sync-progress`, `account-status`, `ops` (changes being saved), `send-status` (undo send), `folder-counts` |
| `text` | `text`: literal text or `@message.id` |
| `spacer` | — |
| `plugin-panel` | the panel as argument: `plugin-panel "<plugin-id>.<panel>"` (or `panel="…"`); see [Plug-ins](plugins/README.md) |
| `plugin-manager` | — (the installed plug-ins; the Plug-ins tab of the settings window) |
| `import-export` | `show-jobs` (`#true`/`#false`, default `#true`): the recent imports and exports with their reports (see [Importing and exporting](import-export.md)) |
| `backup-restore` | `show-jobs` (`#true`/`#false`, default `#true`): the recent backups, checks and restores (see [Backups and restoring](backup-restore.md)) |
| `diagnostics` | — (the diagnostics bundle for support; see [Diagnostics bundle](diagnostics.md)) |
| `security-recovery-key` | — (the recovery key of encrypted data: create, check, replace, remove; see [Recovery key](recovery-key.md)) |
| `security-smartcards` | — (PKCS#11 modules, the PIN cache, cards and their keys; see [Smartcards](smartcards.md)) |

The calendar, contact and task widgets (`calendar`, `agenda`,
`mini-month`, `task-list`, `contact-list`, `contact-card`, `calendar-list`)
and their options are described in
[Calendar, contacts and tasks](calendar-contacts-tasks.md#layout-options); the invitation,
free/busy, Gmail label and category widgets in
[Invitations, scheduling and Gmail labels](invitations-and-gmail-labels.md#layout-options); the desktop app's
`update-settings`, `desktop-settings`, `default-apps` and `about-nail` (and the `system.*`
actions) in [The desktop app on Windows](desktop-app.md#layout-options). Plug-in panels are written `plugin-panel "<plugin-id>.<panel>"`;
the older form `plugin.<plugin-id>.<panel>` is refused with a hint to it.

```kdl
stack sizes="auto auto 1fr" {
    toolbar toolbar="reader"
    thread-view expand="unread"
    message-view headers="from date" mark-read=#false
}
```

### Row templates

`message-list` rows are built from templates, one `row` per line:

```kdl
message-list {
    row "{from.name}  {date | relative}"
    row "{subject}"
    row "{preview}"
}
```

`{…}` inserts a field, optionally passed through filters with `|`.
Braces must be balanced.

## Labels and languages

A `label` is either literal text (`label="Mail"`) or a message id from
Nail's translations, written with `@` (`label="@layout.pane.messages"`). Use
message ids so the label follows your language.

## Actions

Every command has an id such as `mail.reply` or `view.toggle`. Toolbars,
menus and keys refer to these ids. The `actions` section sets how an action
is shown, and can define your own aliases:

```kdl
actions {
    action "mail.reply" label="@mail.action.reply" icon="reply"
    action "goto.inbox" alias-of="nav.goto-folder" "Inbox" label="Inbox"
}
```

| Property | Meaning |
| --- | --- |
| `label` | Text or `@message.id` |
| `icon` | An icon name from the theme |
| `alias-of` | Makes this action run another one; further values after the id are its arguments |

In a sparse file only the properties you write change.

Actions in the default layout:

| Action | What it does |
| --- | --- |
| `mail.next`, `mail.previous` | Select the next / previous message |
| `list.select-all` | Select the whole message list, rows not loaded yet included (default `ctrl+a` / `meta+a` in the list) |
| `list.clear-selection` | End "select all" (default `escape` in the list) |
| `mail.compose` | New message (continues an unfinished one) |
| `mail.reply`, `mail.reply-all`, `mail.forward` | Answer or forward the selected message |
| `mail.archive` | Move the selected message to the account's Archive |
| `mail.move` | Open "Move to folder" |
| `mail.move-to` | Move to a folder; argument: a folder role (`"archive"`, `"trash"`, …) or folder id |
| `mail.delete`, `mail.delete-permanently` | Move to Trash / delete for good |
| `mail.toggle-read`, `mail.toggle-flag` | Mark read or unread, flag or unflag |
| `composer.send`, `composer.save`, `composer.discard` | In the composer: send, save the draft, throw the message away |
| `composer.set-mode` | Switch the composer's format; argument `"plain"`, `"html"` or `"markdown"` |
| `composer.toggle-preview`, `composer.toggle-source`, `composer.attach` | Show or hide the Markdown preview, show or hide the HTML source, attach a file |
| `rules.open`, `rules.create-from-message` | Open the filter rules; start a rule from the selected message |
| `inspector.toggle`, `customize.merge`, `customize.errors` | Inspector on or off; the merge dialog; the list of configuration errors (see [Customizing](customization.md)) |
| `mcp.indicator.dismiss` | Hide the "agent is reading" notice |
| `security.autocrypt.import` | Import the selected Autocrypt setup message (asks for its setup code; see [Signing and encryption](security.md)) |
| `outbox.open`, `outbox.undo` | Show the outbox; take back the message being sent |
| `search.focus`, `search.clear` | Jump to the search bar; end the search |
| `account.add`, `settings.open` | Add an account; open the settings |
| `window.open`, `window.close` | Open a window by name (argument); close the topmost window |
| `popout.open`, `popout.return` | Open the window in front (a composer) in its own window; bring a popped-out window back into the main window (default keys `ctrl+shift+o` and `ctrl+shift+m` in windows; see [Windows](windows.md)) |
| `view.toggle` | Show or hide a pane; argument: its `id`, e.g. `"sidebar"` |
| `sync.now` | Check for new mail: every account, or the account whose folder pane menu it was chosen from (default keys `f5` and `ctrl+r`; F5, Ctrl+R and the other reload keys never reload Nail by themselves) |
| `system.reload` | Reload the window, for a window that shows nothing or seems stuck (default key `ctrl+shift+r`). The desktop app also reloads a window whose content stopped working by itself |
| `edit.cut`, `edit.copy`, `edit.paste`, `edit.select-all` | Cut, Copy, Paste and Select all on the text the `context:text` menu was opened on |
| `menu.context` | Open the context menu of the focused item (default keys `shift+f10` and `contextmenu`, the menu key) |
| `junk.mark`, `junk.not-junk` | Mark the selected message as junk / not junk (trains the junk filter, moves the message) |
| `snooze.open`, `snooze.list` | Snooze the selected message; show the snoozed messages |
| `sync.download-message` | Download the full message when only its headers are stored |
| `sync.folder-policy` | What a folder downloads (in a folder's menu: that folder; elsewhere the open folder) |
| `palette.open` | Open (or close) the command palette (default `ctrl+k` and `ctrl+shift+p`, also over dialogs; see [Command palette](command-palette.md)) |
| `print.message`, `print.thread`, `print.event`, `print.agenda`, `print.save-pdf` | Print the selected message, its conversation, the selected event or an agenda; save the message as PDF (default `ctrl+p` in the list and the reader; see [Printing](printing.md)) |
| `import.open`, `export.open` | The import and export assistants |
| `backup.create`, `backup.restore` | Back up Nail; restore from a backup |
| `diagnostics.open` | Create a diagnostics bundle |
| `folder.mark-all-read`, `folder.empty`, `folder.toggle-favorite`, `folder.properties` | In a folder's menu: mark every message read (Undo), empty Trash or Junk (asks; permanent), add the folder's favorite to the folder pane or take it out, show the folder's properties (see [Mail](mail.md#folders)) |
| `junk.run`, `junk.run-folder` | Run the junk filter on the selected messages / the folder, without training it (shown once it is trained; see [Junk mail](junk-snooze-notifications.md)) |
| `mail.open-window` | Open the message in a window of its own (window `message`) |
| `search.from-sender`, `search.same-subject` | Search for messages from the sender / with the same subject |
| `attachment.open`, `attachment.save`, `attachment.save-all` | In an attachment's menu: open it, save it, save every attachment of the message |
| `link.open`, `link.copy` | In a link's menu: open it, copy its address |
| `address.compose`, `address.copy`, `address.add-contact` | In an address's menu: new message to it, copy it, add it to the contacts |
| `event.open`, `event.edit`, `event.duplicate`, `event.delete`, `event.accept`, `event.tentative`, `event.decline` | In an event's menu: quick look, editor, a copy in the editor, delete, answer its invitation (the whole series) |
| `contact.open`, `contact.edit`, `contact.compose`, `contact.export`, `contact.delete` | In a contact's menu: show, edit, new message, export as vCard, delete (`contacts.merge` merges the selection) |
| `task.edit`, `task.complete`, `task.due-today`, `task.delete` | In a task's menu: edit, mark complete, set the due date to today, delete |
| `calendars.settings`, `calendars.show`, `calendars.hide`, `calendars.color`, `calendars.set-color`, `calendars.remove`, `calendars.unsubscribe` | In a calendar's menu: its settings, show or hide it, the colour submenu (its entries are `calendars.set-color "<colour>"`), remove it or end the subscription |
| `menu.customize` | Open the menu editor; argument: the menu's name (none: choose one; see [Customize menus](customization.md#customize-menus)) |

```kdl
actions {
    action "mail.spam" alias-of="mail.move-to" "junk" label="Spam" icon="junk"
}
keys {
    bind "shift+j" "mail.spam"
}
```

## Keys

```kdl
keys context="list" {
    bind "j" "mail.next"
    bind "g i" "nav.goto-folder \"Inbox\""
    bind "ctrl+shift+b" "view.toggle" "sidebar"
    unbind "k"
}
```

- `context` is where the keys work: `list` (message list), `reader`
  (message and conversation), `folders`, `search` (search bar), `composer`,
  `calendar` (calendar and agenda), `contacts`, `tasks`, `window` (any
  window over the main window), `menu` (an open context menu),
  `plugin-dialog` (a plug-in's dialog) and `plugin-veto` (a message a
  plug-in held back). Without `context` they work everywhere in the main
  window (`global`).
- While you type in a text field, only combinations with `Ctrl`, `Alt` or
  `Meta` and `escape` work, and only in that field's contexts (for example
  `ctrl+enter` in the composer). Global shortcuts do not work inside
  windows such as the composer.
- Keys are written like `j`, `enter`, `arrowdown`, `f5`, `delete`.
  Combinations join keys with `+` (`ctrl+b`); sequences separate steps with
  a space (`g i` = press `g`, then `i`).
- The action may include arguments inside the string (quoted text or plain
  words and numbers), or as further values after it.
- Binding a key again in the same context replaces the earlier binding.
  `unbind` removes a binding, including one from the default layout.

## Toolbars

```kdl
toolbar "reader" {
    item "mail.reply"
    item "mail.forward" label="Pass on"
    spacer
    item "mail.archive"
    separator
    item "mail.toggle-flag"
}
```

`item` shows an action (with optional `label` and `icon` overrides),
`spacer` pushes the rest to the end, `separator` draws a line. A `toolbar`
widget shows a toolbar by name. Defining a toolbar with an existing name
replaces it.

### Ranked items and the "More" menu

When a toolbar is too narrow for its items, they move into a **More** menu
at its end instead of wrapping onto a second line:

```kdl
toolbar "reader" hide-disabled=#true {
    item "mail.reply" rank=1 display="icon-label"
    item "mail.reply-all" rank=2 display="icon-label"
    item "mail.forward" rank=3 display="icon-label"
    separator
    item "mail.archive" rank=4 display="icon"
    item "mail.delete" rank=4 display="icon"
    spacer
    more {
        header "@toolbar.group.message"
        item "mail.toggle-read"
        item "junk.mark"
        separator
        header "@toolbar.group.turn-into"
        item "calendar.event-from-message"
        item "tasks.from-message"
    }
}
```

- `rank=` decides what moves first: items without a rank go first (from the
  end of the bar), then the highest rank; `rank=1` stays longest.
- `display=` shows the `icon`, the `label` or both (`icon-label`, the
  default). Icon-only buttons keep their label as tooltip (with the key, for
  example "Archive (E)") and for screen readers. The item with `rank=1` gets
  the primary look (the reader's **Reply** in the default layout).
- `more { … }` is the **More** menu with its own entries (`item`,
  `separator`, `submenu`, and `header "<label>"` for a group heading); items
  that do not fit come first, in rank order, above its own entries. A toolbar has at most one `more`;
  without one, Nail adds it when something does not fit. The menu shows the
  key bound to each action.
- `hide-disabled=#true` hides actions that cannot run right now (for
  example Gmail labels on a non-Gmail message) instead of showing them
  dimmed — in the **More** menu too.
- `overflow="wrap"` keeps the old behaviour: items wrap onto further lines.

## Menus

```kdl
menu "context:message-list.row" {
    item "mail.reply"
    separator
    submenu "@menu.more" {
        item "mail.toggle-flag"
    }
}
```

`"app"` is the application menu; `"context:<part>"` is the right-click menu
of a part. Defining a menu with an existing name replaces it. `header
"<label>"` adds a group heading; a heading without an entry below it is
left out. Two more nodes:

- `slot "plugins"` — where the commands of your plug-ins for this menu
  appear. A plug-in names the menus its commands belong in (its manifest);
  they show up there while the plug-in is enabled, without any change to
  your `layout.kdl`. One or two commands of a plug-in show directly under a
  heading with the plug-in's name, more go
  into a submenu named after the plug-in, and with more than four plug-in
  commands in one menu they all go into one **Plug-ins** submenu. Every
  default context menu has this slot; a menu without it shows no plug-in
  commands.
- `hide "<action> <args>…"` — leaves out every entry of that action (with
  these arguments, if any), wherever it is in the menu, plug-in commands
  too: `hide "plugin.translate.translate"`.

### Changing a default menu

To change a default menu without copying it, name only what differs, with
`extends="default"` on the menu (in a layout that extends the defaults):

```kdl
layout "Mine" extends="default" {
    menu "context:message-list.row" extends="default" {
        hide "mail.forward"
        hide "plugin.translate.translate"
        move "mail.archive" before="mail.reply"
        move "print.message" after="mail.delete"
    }
}
```

`hide` leaves an entry out; `move "<action>" before="<action>"` (or
`after=`) takes the entry out of its place and puts it directly before (or
after) the other one — also into or out of a submenu. The moves run in
order; one whose entry or anchor the menu no longer has is skipped. Because
the menu stays the default's, entries Nail adds to it later still appear.
Such a menu holds only `hide` and `move`. **Customize menus…** (the rail's
View menu, the command palette, or **Customize this menu…** at the end of a
menu opened with Shift+right-click) writes exactly this form for you.
Defining the whole menu again (without `extends`) replaces the default
menu instead, and later default entries do not arrive.

When you customize a menu, Nail compares your order with the default menu
and writes as few `move` lines as it can: the entries that kept their
default order stay, the others move next to their new neighbours.
Separators, headings and the plug-in slot stay where the default has them.
Choosing the default order and no hidden entries again removes the node;
**Reset** removes it too. In a layout without `extends="default"`, or for a
menu your layout defines whole, the menu is written whole instead (with its
`hide` lines).

An action that `hide` or `move` names must exist: an action of the layout
(defined in `actions`, or used by an item, key or the rail) or a plug-in
command (`plugin.<id>.<command>`, which is never checked, since the plug-in
may be off). A misspelt one is reported as an error of the file, with the
menu it is in.

Plug-in items that earlier versions of Nail wrote into a menu on install
(`item "plugin.<id>.<command>"`) stay ordinary items and keep working. You
can delete them: in a menu with `slot "plugins"` the command now shows
there anyway while its plug-in is on.

Parts with a context menu:

| Part | Where | Shortcuts shown from context |
| --- | --- | --- |
| `message-list.row` | A message in the list (it becomes the selected message) | `list`, then global |
| `thread-view.message` | A card of the reader's conversation (or a message of the older strip) | `reader` |
| `message-view` | The shown message | `reader` |
| `message-view.attachment` | An attachment of the shown message | `reader` |
| `message-view.link` | A link in the shown message | `reader` |
| `message-view.address` | An e-mail address in the shown message (its header, or a `mailto:` link) | `reader` |
| `folder-tree.folder` | A folder (the folder is not opened; its actions use it) | global |
| `folder-tree.account` | An account's heading in the folder pane | global |
| `composer` | The composer outside its text fields | `composer` |
| `calendar-list.calendar` | A calendar in the calendar list (its "…" button) | `calendar` |
| `calendar.event` | An event in the calendar | `calendar` |
| `contacts.row` | A contact in the contact list | `contacts` |
| `tasks.row` | A task in the task list | `tasks` |
| `nav-rail` | The navigation rail (the default menu is the View menu: Customize layout, Edit theme, the command palette, About Nail) | global |
| `nav-rail.account` | The account button at the bottom of the rail, on a click as well as a right-click: the accounts to show come first (Nail lists them itself), then this menu (by default Accounts…, Add account, What's new, Check for updates — only in the desktop app — and About Nail) | global |
| `folder-tree` | The folder pane around its folders and accounts (by default Check for new mail, New message, Add account) | global |
| `text` | A text field or editor, selected text, or text you can select — mail, the reader's subject, contact details, keys, error details (by default `edit.cut`, `edit.copy`, `edit.paste`, `edit.select-all`; the menu shows Ctrl+X / C / V / A) | global |

Toolbars have a right-click menu too, `menu "context:toolbar"` (by default
**Customize toolbar**); its actions get the toolbar's name as their argument
when the item names none.

A right-click never opens the browser's own menu: where no part has a menu, it
does nothing. Each entry shows the
action's label and icon (or the item's `label` / `icon`) and the key bound
to it. Actions that do not apply to what you right-clicked (for example
**Not junk** outside the Junk folder, or Gmail labels on other mail) are
left out, like in a toolbar with `hide-disabled=#true`; when nothing
applies, no menu opens. Separators at the start, at the end or twice in a row are dropped,
and so are empty submenus. The menu opens on a right-click and, from the
keyboard, with the action `menu.context` (Shift+F10 and the menu key by
default); see [Accessibility](accessibility.md#context-menus) for its keys.

## Views and the navigation rail

Mail, Calendar, Contacts, Tasks and Settings are **views**. Each view shows
one of the layout's windows; the `view-host` widget shows the active one,
and the `nav-rail` widget switches between them:

```kdl
layout "With a rail" extends="default" {
    window "main" {
        split "horizontal" id="shell" sizes="auto 1fr" resizable=#false {
            nav-rail id="rail"
            view-host id="views"
        }
    }
    window "mail" {
        split "horizontal" id="panes" sizes="240px 1fr 1.4fr" {
            folder-tree id="folders" sections="favorites accounts smart-folders"
            stack id="list-pane" sizes="auto 1fr" {
                list-header id="list-header" chips="all unread flagged attachments"
                message-list id="list"
            }
            message-view id="message"
        }
    }
    views default="mail" {
        view "mail"     label="@view.mail" icon="mail" window="mail" badge="unread"
        view "calendar" label="@view.calendar" icon="calendar" window="calendar"
        view "contacts" label="@view.contacts" icon="users" window="contacts"
        view "tasks"    label="@view.tasks" icon="square-check-big" window="tasks"
        view "settings" label="@view.settings" icon="settings" window="settings"
    }
}
```

```kdl
rail {
    view "mail"
    view "calendar"
    view "contacts"
    view "tasks"
    spacer
    item "agents.open-center" icon="shield-check" badge="confirmations"
    view "settings"
}
```

- `view "<id>"` needs `window=` (a window of the layout that does not itself
  contain a `view-host`); `label`, `icon` (a Lucide name) and `badge` are
  optional. `default=` names the view shown at start (else the first one).
- `badge="unread"` counts unread mail in the inboxes, `badge="confirmations"`
  the changes by agents or plug-ins waiting for your approval.
- The rail lists views and actions (`item`, with optional `label`, `icon`,
  `badge`), `spacer` (the rest goes to the bottom) and `separator`.
- The action `view.show "<view>"` switches views; the default layout binds
  `ctrl+1` … `ctrl+4` (and `g m`) through the aliases `view.mail`,
  `view.calendar`, `view.contacts`, `view.tasks` and `view.settings`;
  `view.next` / `view.previous` step through the rail. Without a
  `view-host` in the main window, switching to a view opens its window
  instead. The default layout's `pim.calendar.open`, `pim.contacts.open`,
  `pim.tasks.open` and `settings.open` show their view, too.
- The rail's badges: `unread` is the unread mail in the inboxes of all
  accounts, `confirmations` the changes waiting for your approval; numbers
  above 99 show as "99+".
- The view host remembers the last view and shows it again at the next
  start. Every view stays loaded once you opened it, so switching back keeps
  the selected message, scroll positions and the calendar's dates.
- Each view has its own keyboard context: `calendar`, `contacts`, `tasks`,
  else the global keys (with the mail view's `list` / `reader` contexts
  inside it). The keys of a hidden view never fire. The rail is one Tab
  stop (the shown view's button); Up / Down / Home / End move between its
  buttons. Each button shows a tooltip with its name and key when you point
  at it or move the focus to it (Escape hides it).
- The account button at the bottom of the rail shows the account the mail
  view shows (a group icon for "All accounts", else the account's initials
  in its colour from the folder pane) and opens the menu
  `context:nav-rail.account` (see [Menus](#menus)).
- A `views`, `rail` or `settings-page` section in your file replaces the
  default's as a whole; files without them keep the defaults.

### Layouts from before the rail

A `layout.kdl` written for an older Nail keeps working: its own
`window "main"` still shows, the views, rail and settings page come from the
default, and switching to a view (Ctrl+2, the command palette) opens the
view's window over the main window. When Nail starts and your file defines
its own main window without a `view-host`, it offers the new default once
(**Review the new layout** opens the merge dialog with it, see
[Customizing](customization.md#the-new-default-layout-for-layouts-of-your-own)),
where you pick what to take over; nothing changes until you apply it.

## The settings page

The `settings-page` section groups the settings widgets into sections; the
`settings-page` widget shows them with a navigation and a search over every
setting's label:

```kdl
settings-page {
    group "general" label="@settings.group.general" {
        section "accounts" label="@settings.section.accounts" icon="user-round" {
            account-settings
            virtual-account-editor
        }
    }
    group "look-and-feel" label="@settings.group.look-and-feel" {
        section "appearance" label="@settings.section.appearance" icon="palette" keywords="theme dark" {
            appearance-settings
        }
    }
}
```

Group and section ids are unique on the page, and so are the `id`s of the
widgets in it. A section with several widgets shows them top to bottom;
`keywords=` adds search words. The default layout has the groups General,
Look & feel, Security and Extensions.

## Layout presets

The `presets` section lists ready-made pane arrangements that **Customize
layout** offers for a window. A preset names the window it arranges and
the panes of that window by their `id` (`pane "<id>"`), inside `split`,
`stack` and `tabs` containers with their sizes:

```kdl
presets {
    preset "reader-below" window="mail" label="@layout.preset.reader-below" icon="rows-2" {
        split "horizontal" sizes="260px 1fr" {
            pane "sidebar"
            split "vertical" sizes="1fr 1.2fr" {
                pane "list-pane"
                pane "reader"
            }
        }
    }
}
```

Applying a preset rearranges those panes, everything inside them included;
panes it does not name stay in the window, hidden. The default layout has
Three panes, Reader below, Wide reader and Focus for the mail view. A
`presets` section in your own file replaces the default presets as a whole.

## Error messages

A mistake is reported with the file, line and column, for example:

```text
layout.kdl:8:17: unknown option `show-unreed` for `folder-tree` (options: show-unread, show-account-badges)
```

Until you fix it, Nail keeps using the last layout that worked.
