# Nail — English UI strings: context menus (right-click) resolved from
# layout.kdl (M2c WP54; contract ADR 0043).
#
# Owned by WP54; message ids start with the prefixes listed in
# ui/src/features/menus/messages.ts. Menu entries use the actions' labels.

## The action that opens the menu of the focused element (Shift+F10, menu key)

context-menu-action-open = Open context menu

## Accessible names of the menus, by part

context-menu-label-message-list-row = { common-message-actions }
context-menu-label-thread-view-message = Conversation message actions
context-menu-label-message-view = { common-message-actions }
context-menu-label-message-view-attachment = Attachment actions
context-menu-label-message-view-link = Link actions
context-menu-label-message-view-address = Address actions
context-menu-label-folder-tree-folder = Folder actions
context-menu-label-folder-tree-account = Account actions
context-menu-label-composer = Composer actions
context-menu-label-calendar-list-calendar = { common-calendar-actions }
context-menu-label-calendar-event = Event actions
context-menu-label-contacts-row = { pim-contact-actions }
context-menu-label-tasks-row = Task actions
context-menu-label-nav-rail = { common-view }
context-menu-label-folder-tree = { common-mail }
context-menu-label-text = { common-edit }

## The plug-ins' commands in a menu (R10): more than a few go into this submenu

context-menu-plugins = { common-plug-ins }

## The text menu (fields, editors, selectable text)

edit-action-cut = Cut
edit-action-copy = { common-copy }
edit-action-paste = Paste
edit-action-select-all = Select all

## Key names in shortcuts (menus, key binding editor)

context-menu-key-ctrl = Ctrl
context-menu-key-shift = Shift
context-menu-key-alt = Alt
# The Meta key (R14, ADR 0278): $os is the system of the keyboard that types
# it, the viewer's system (in web mode too), not the core's.
context-menu-key-meta = { $os ->
    [macos] Cmd
    [linux] Super
   *[other] Win
}
context-menu-key-enter = Enter
context-menu-key-escape = Esc
context-menu-key-delete = Del
context-menu-key-backspace = Backspace
context-menu-key-tab = Tab
context-menu-key-space = Space
context-menu-key-arrowup = Up
context-menu-key-arrowdown = Down
context-menu-key-arrowleft = Left
context-menu-key-arrowright = Right
context-menu-key-home = Home
context-menu-key-end = End
context-menu-key-pageup = Page Up
context-menu-key-pagedown = Page Down
context-menu-key-contextmenu = Menu
# A key sequence such as "G R": press G, then R.
context-menu-key-sequence = { $keys } (in sequence)
