# 0265 — R10 P4: plug-in entries in menus and the menu editor

Status: accepted (2026-12-02)

## Context

The R10 contract (ADR 0264) defined `slot "plugins"`, `hide`, the sparse menu override and the editor's
`customize-menu` / `reset-menu` patches, and left the UI side to this package: filling the slot, the menu editor,
`menu.customize` and Shift+right-click. This ADR records the choices the contract left open.

## Decision

### Filling `slot "plugins"` (`ui/src/features/menus/pluginSlot.ts`)

- The source is `ListPlugins` (the query the plug-in feature already keeps): the commands of plug-ins that are on
  (`enabled`) whose `contributes.placements` name the menu (`menu` + `command`, the command defined in the same
  manifest). Placements of other kinds are ignored here.
- A command is offered only while it applies (the action's `enabled`, i.e. the plug-in runs and its contexts fit),
  is not hidden (`hide "plugin.<id>.<cmd>"`, also with arguments left out) and is not already an item of the menu
  (a placement an older install wrote into `layout.kdl` is not shown twice).
- The limits apply to what is left: at most 8 per plug-in, then by plug-in name (then id) and manifest order; a
  plug-in with 1–2 entries inline, with more a submenu named after it; more than 4 entries in total: one submenu
  "Plug-ins" (`context-menu-plugins`) with a heading per plug-in instead of nested submenus.
- Labels are the command titles as written (`literalMenuLabel`), unless the user's `layout.kdl` labels the action;
  shortcuts come from the menu's key context like any item.

### Shift+right-click

A `contextmenu` event from the pointer with Shift held opens the same menu and appends a separator and
"Customize this menu…" (`menu.customize "<menu>"`, label `@menus-editor.action.customize-this`). From the keyboard
(Shift+F10, the menu key) nothing is appended: Shift+F10 is the ordinary menu key binding.

### The menu editor (`MenuEditor.tsx`, window `menu-editor`)

- **A tool window** (ADR 0239 rule 4): every change is written at once as one `UpdateLayout` patch with the layout
  history's revision, Undo / Redo step through the `layout` history ("Undo anyway" after a conflict), "Reset to
  default" sends `reset-menu`; × closes, there is no Save / Cancel. Like the toolbar customizer, and because the UI
  never holds the default menu: the list always shows the menu as the core merged it (hidden items stay, unchecked),
  so a Save / Cancel draft could not show what Reset would give.
- Each patch names the whole wish: every action item of the menu in the shown order (depth first) and every hide
  reference (`./editorModel.ts`); the core reduces it to the sparse override. Plug-in entries can be hidden, not
  moved (they live in the slot).
- Moving: drag an entry onto another (before / after by the pointer), its Move up / Move down buttons, or
  Ctrl+Up / Ctrl+Down on its checkbox (the focus stays on the moved entry). A move past a group boundary puts the
  entry next to its new neighbour, also into or out of a submenu.
- `menu.customize` without an argument (the rail's View menu, the palette) shows only the picker. The picker
  names menus by their part (`menus-editor-menu-<part>`, every `CONTEXT_MENU_PARTS` part plus `toolbar` and
  `nav-rail.account`); a menu without a text shows its layout name.

### The mock core

`customizedMenu` (`ui/src/features/menus/mock.ts`) also moves the first wished item to where the earliest wished
item stands in the default, so moving an entry to the very top works in the mock as in the core.

## Consequences

- The plug-in manager's texts say that menu commands need no place in the layout and are hidden with Customize
  menus…; uninstalling removes them from the menus.
- The default-layout fixture changes (the View menu's `menu.customize` item) and the visual baselines gain the
  `menu-editor` screen.
