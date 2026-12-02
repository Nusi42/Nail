# Nail — English texts of the menu editor (R10, ADR 0264): "Customize
# menus…" in the rail's View menu and the palette, "Customize this menu…"
# on Shift+right-click, and the editor window (layout label
# "@menus-editor.action.customize").

## Action labels (defaults/layout.kdl `actions`)

menus-editor-action-customize = Customize menus…
# Keywords the command palette also finds "Customize menus…" by.
menus-editor-action-keywords = context menu right-click hide show reorder plug-in commands
# The last entry of a menu opened with Shift+right-click.
menus-editor-action-customize-this = Customize this menu…

## The editor window (a tool window: changes apply at once, Undo goes back)

window-menu-editor = Customize menus
menus-editor-choose = Menu to change
menus-editor-choose-placeholder = Choose a menu…
menus-editor-pick = Choose the menu to change. Right-click with Shift held down on any place to customize its menu directly.
menus-editor-intro = Clear a checkbox to hide an entry. Drag an entry, use its arrows or press Ctrl+Up / Ctrl+Down to move it. Only your changes are saved, so new entries of future versions still appear.
menus-editor-separator = { customize-toolbar-separator }
# A submenu's heading in the list; its entries follow, indented.
menus-editor-submenu = Submenu “{ $label }”
menus-editor-plugins = Plug-in commands
menus-editor-plugins-none = No plug-in adds commands to this menu. Commands of plug-ins you turn on appear here by themselves.
menus-editor-move-up = Move “{ $item }” up
menus-editor-move-down = Move “{ $item }” down

## Status line

menus-editor-moved = Moved.
menus-editor-hidden = Hidden.
menus-editor-shown = Shown again.
menus-editor-reset = The menu is back to its default.
menus-editor-undone = { undo-result-undone }
menus-editor-redone = Redone.
menus-editor-undo-anyway = { appearance-undo-anyway }
menus-editor-redo-anyway = { appearance-redo-anyway }

## Menu names in the picker (by the part they belong to)

menus-editor-menu-calendar-list-calendar = Calendar list: a calendar
menus-editor-menu-calendar-event = Calendar: an event
menus-editor-menu-composer = Composer: the message you write
menus-editor-menu-contacts-row = Contacts: a contact
menus-editor-menu-folder-tree = Folder pane
menus-editor-menu-folder-tree-account = Folder pane: an account
menus-editor-menu-folder-tree-folder = Folder pane: a folder
menus-editor-menu-message-list-row = Message list: a message
menus-editor-menu-message-view = Reader: the message
menus-editor-menu-message-view-address = Reader: an address
menus-editor-menu-message-view-attachment = Reader: an attachment
menus-editor-menu-message-view-link = Reader: a link
menus-editor-menu-nav-rail = Navigation rail: View menu
menus-editor-menu-nav-rail-account = Navigation rail: account menu
menus-editor-menu-tasks-row = Tasks: a task
menus-editor-menu-text = Text: cut, copy and paste
menus-editor-menu-thread-view-message = Conversation: a message card
menus-editor-menu-toolbar = Toolbars: any toolbar
