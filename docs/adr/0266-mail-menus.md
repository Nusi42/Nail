# 0266 — Mail menus and their actions

Status: accepted (2026-12-02)

## Context

The R10 contract (ADR 0264) defined the mail menus' new action ids, the context parts for links and addresses
and the mail frame's `link` report. This package builds the actions, the menus in `defaults/layout.kdl` and the
frame script's side. A few choices go beyond the contract.

## Decision

1. **Folder actions** (`ui/src/features/folders/folderActions.ts`) act on the folder pane menu's folder, else
   the active folder (`target.ts` `folderOf`).
   - *Mark all as read* resolves and applies one list target: the folder's **unread** messages
     (`MailList::Search` with `is:unread` and the folder). Undo then restores exactly what changed, the toast
     counts what was unread, and virtual folders work because search scopes them. It never asks; nothing
     unread is a toast.
   - *Empty folder* (Trash and Junk roles, with mail) is the shared "Delete permanently" confirmation in its
     own window kind `mail-empty-folder` ("Empty folder?"), naming the folder and saying it is permanent; it
     deletes the folder's whole list with the confirmation's `as_of`. Subfolders stay.
   - *Properties* is a small window (`folder-properties`): path, account, kind, counts, sync policy.
   - *Add to or remove from Favorites* (`folder.toggle-favorite`): the Favorites are the folder tree's
     `favorites=` option. A new layout patch `set-widget-option { node, option, value }` (value a string,
     boolean or number; `null` removes the option; the widget's option rules apply when the edited file is
     parsed again) writes it; the action sends one `UpdateLayout` with a patch per `folder-tree` of the layout
     (added or removed as the first folder tree has it), so the layout history undoes it. Folders no favorite
     stands for (user folders) do not show the entry. One toggling entry rather than two: a layout menu item has
     one label.
2. **Only the shown list's rows change at once.** `runMailAction` expands a list target into the list's loaded
   rows only when it is the list the message list shows; a folder's list run from its menu leaves another
   folder's rows alone (before, emptying Junk while the Inbox was shown removed the Inbox's rows until the
   refetch).
3. **The junk filter on demand** (`junk.run`, `junk.run-folder`) sends `RunJunkFilter` and reports the counts in
   the mail-action toast with Undo (a new toast kind `note`, also used for copied links and saved
   attachments). The actions are hidden until a classifier is ready: `JunkReadiness` keeps every account's
   `JunkStatus` cached; a virtual or unified view needs any ready account. Never on Junk or Trash.
4. **A message in its own window** (`mail.open-window`): the layout window `message` (`instances="multiple"`,
   `pop-out=#true`) shows the reader's `message-view` for the message its instance key names. The key is the
   message id in base64url (ids may hold characters a window key may not); ids too long for a key cannot open
   a window. In the desktop app the window pops out at once. Inside, the reader reads that message, selects it
   when used (never a conversation of the list) and its menus act on it like a card's.
5. **Links and addresses.** The frame script reports the link under the pointer with every right-click
   (`link: null` when none; its text collapsed and cut to `MAX_FRAME_LINK_TEXT`); the desktop CSP pin follows
   the new hash. The menu host opens the link's menu (or a `mailto:` address's) when nothing is selected, else
   the text menu. A plain-text mail's links (`message-view.text-link`), the reader header's addresses (each
   its own `message-view.address` with `data-address` / `data-name`) and a card's sender get the same menus.
6. **Attachments.** The card (`attachment-card`, `data-index`) is the part `message-view.attachment`;
   *Open* and *Save as…* press the card's own buttons (its flagged-attachment question and status included);
   *Save all attachments…* saves them one after the other through the Save dialog (downloads in the browser);
   a cancelled dialog stops. Saving into one picked folder needs a core request that names the files safely
   (`nail_util::file_name::safe_attachment_name`).
7. **Palette and keyboard.** Folder actions, the junk filter, *Open in new window*, *Find…* and *Save all
   attachments…* are in the palette; the actions of an attachment, a link or an address need the thing the
   menu was opened on, so they are menu-only and the keyboard reaches them with Shift+F10 or the menu key on
   the focused attachment or link.

## Consequences

- The window `message` and the menus are in the default layout; a user's layout with its own menus keeps them.
- *Save all into a folder* waits for a multi-attachment save in the core.
- `set-widget-option` is a general patch: other menu or settings entries that change one widget option can use it.
- The message window shows the reader alone: the security badges, the remote-content bar and the junk verdict
  read the main selection and are not in it.
