# 0264 — R10 contract: right-click menus, junk filter on demand, menu changes

Status: accepted (2026-12-02)

## Context

A review of Nail's right-click menus against established mail clients found gaps: no way to run the junk filter on
mail that already arrived, no Mark all as read or Empty Trash / Junk on folders, no menus for attachments, links,
addresses or the composer, the calendar, contacts and tasks menus built in the components instead of `layout.kdl`,
plug-in menu entries copied into the user's `layout.kdl` at install (which freezes the whole menu, so later default
changes never arrive), and no way to change a menu short of copying it. Wave R10 (`docs/plan.md` section 10) fixes
them as this contract, four parallel packages (P1 core, P2 mail menus, P3 PIM menus, P4 menu infrastructure) and an
integration. This ADR fixes the shapes they build against and the slots each owns.

## Decision

### The junk filter on demand (`nail_api::triage`)

1. **`Request::RunJunkFilter { targets: Vec<MessageTarget> }`.** The targets are those of `ApplyMailAction`: rows
   named one by one, or a whole list as one `MessageTarget::List` with the `as_of` mark of `ResolveMailTargets`
   (ADR 0235), resolved with the reach of marking as junk. The core runs it in parts like a large mail action
   (ADR 0236) and records **one** mail batch (`UndoMailAction` undoes the run as a whole, `MAIL_UNDO_SECS`).
2. **What it does.** Each account's classifier scores the messages **without learning** from them. Messages with
   a verdict of the user (`$Junk` / `$NotJunk` set by Mark as junk / Not junk) or in Junk or Trash are skipped;
   messages of an account whose classifier is not ready (`JunkStatus::ready`) are left alone. Junk is moved to the
   account's Junk folder, or only gets `$Junk` when `JunkSettings::move_to_junk` is off or there is no Junk folder.
   Nothing is ever deleted. An unsure score (ADR 0251's `ham_cutoff`) is not junk.
3. **Answer `Response::JunkFilterRan { result: JunkRunResult }`**: `checked`, `found` (= `moved` + `marked`),
   `moved`, `marked`, `skipped`, `not_ready` (every message the targets stand for counted once), `batch_id` /
   `undo_until` (`null` when nothing changed), `op_ids`, `message_ids` (what changed). Refusals: the
   `mail-action-issue-*` errors of the targets; `invalid_request` with `junk-run-issue-not-ready`
   (`JUNK_RUN_NOT_READY`) when no account of the targets has a ready classifier. Remote sessions: scope
   `organize`, the targets within the grant like marking as junk.
4. Until P1 implements it, `nail-core` `junk_run.rs` answers `unsupported`; the UI mock
   (`ui/src/api/mockMailActions.ts`) already behaves like the contract (its "classifier" takes subjects with one
   of `MOCK_JUNK_WORDS` for junk). The actions `junk.run` (selection) and `junk.run-folder` are hidden until a
   classifier is ready.

### Context menu parts

`CONTEXT_MENU_PARTS` gains `message-view.link` and `message-view.address` (key context `reader`), `calendar.event`
(`calendar`), `contacts.row` (`contacts`) and `tasks.row` (`tasks`), with accessible names
`context-menu-label-<part>` in `menus.ftl`. `message-view.attachment`, `composer` and `calendar-list.calendar`
existed without default menus; P2 and P3 give every part its default menu.

### Menus in `layout.kdl`: `slot`, `hide` and sparse menu changes

1. **`slot "plugins"`** (`MenuItem::Slot`, `MENU_SLOTS`) in a `menu` node (never in a toolbar's "More") marks where
   the commands of enabled plug-ins whose manifest names this menu (`contributes.placements` with `menu`) appear,
   at run time. Resolution keeps it (`ResolvedMenuEntry::Slot`, counting as an entry when separators are tidied);
   the UI fills it (`expandSlots` in `ui/src/features/menus/resolve.ts`) and tidies again; an empty or unfilled
   slot shows nothing. Order: by plug-in name, then manifest order; a plug-in with at most
   `PLUGIN_SLOT_INLINE_MAX` (2) entries in a menu shows them inline under a heading with its name, with more in a
   submenu named after it (every plug-in entry is attributed to its plug-in, since no merge dialog approves it); with
   more than `PLUGIN_SLOT_FLAT_MAX` (4) plug-in entries in the menu all go into one "Plug-ins" submenu; at most
   `PLUGIN_SLOT_PER_PLUGIN_MAX` (8) per plug-in and menu. Every default context menu has the slot, placed as the
   last group before "Select all" / settings.
2. **`hide "<action> <args>…"`** (`MenuItem::Hide(MenuItemRef)`) leaves out every entry it matches anywhere in the
   menu: the same action and, when the reference names arguments, the same arguments
   (`MenuItemRef::matches`, `menuItemRefMatches`). Resolution drops matching items and lists the references in
   `ResolvedMenu::hidden`, so the UI leaves out matching plug-in entries (`hide "plugin.<id>.<cmd>"`). Hidden
   actions need no definition in `actions`.
3. **Sparse menu changes (decided form):**

   ```kdl
   layout "Mine" extends="default" {
       menu "context:message-list.row" extends="default" {
           hide "mail.forward"
           move "mail.archive" before="mail.reply"
           move "print.message" after="mail.delete"
       }
   }
   ```

   A menu with `extends="default"` holds only `hide` and `move` (`LayoutFile::menu_changes`,
   `nail_api::MenuChanges` with `MenuMove` / `MenuAnchor`); it is valid only in a file that extends the defaults
   (`config-menu-extends-needs-base`). A `move` names its item and exactly one of `before=` / `after=`, each an
   action spec like `item`'s (`config-menu-move-anchor`). The merge (`nail-config` `menu_changes::apply`, called
   by `LayoutFile::merge`) applies the moves in order to the base menu — the item is taken out of its place
   (depth first) and put directly before or after the anchor, also across submenus; a move whose item or anchor
   is missing, or that moves an item onto itself, is skipped — and appends each `hide` as a `MenuItem::Hide`
   entry. The hidden items therefore stay in the merged menu (the editor shows them unchecked) while the resolved
   menu leaves them out. A whole `menu` node and an `extends` node of the same name replace each other (the later
   wins in a file; an overlay's whole menu drops the base's changes). Changes of a menu the base lacks change
   nothing. Because only differences are stored, later changes of the default menu still arrive.
4. **The menu editor's write-back:** `LayoutPatch::CustomizeMenu { menu, order, fixed_before, hide }` — `order` is
   the menu's action items in the wished order, depth first; separators, headings and slots stay where the default
   has them; items left out keep their default place; `fixed_before` (review fix) gives each item's group: how many
   fixed entries (separators, headings, slots, submenu starts and ends, `menus::menu_fixed_before`) stand before it,
   so Move up on the first item of a group moves it into the group before — and `LayoutPatch::ResetMenu { menu }` (history kinds
   `customize-menu` / `reset-menu`, `EditIssue::UnknownMenu` for a menu the defaults lack). The core compares the
   wish with the default menu and writes only the differences as the sparse form above (moves for the items
   outside the heaviest run that kept its default order and groups, then the hides; nothing different removes the
   node); a
   file without `extends` gets the menu written whole. `nail-config` `render::menu_changes` writes the node;
   `menu_changes::customize_menu` / `reset_menu` refuse until P1 implements them. The UI mock
   (`ui/src/features/menus/mock.ts`) keeps only the merged result.

### The mail frame's right-click report

The frame's `FRAME_MENU_MESSAGE` gains `link` (`FrameMenuReport.link: FrameMenuLink { href, index, text }`, absent
when the menu was not asked on a link; `text` collapsed and at most `MAX_FRAME_LINK_TEXT` characters). The reader
opens `context:message-view.link` for a link and `context:message-view.address` for a `mailto:` link, whose address
is `mail_frame::mailto_address` (the first address of the path, percent-decoded; ported as `mailtoAddress`, pinned
by the ts-vectors `frame`) and whose name is the link's text unless it is the address itself
(`frameLinkAddress`). With selected text, or not on a link, the text menu opens as before. The frame script
itself (and with it its CSP hash) changes in P2; the UI already reads the field (`frameMenuOf`). A menu target
carries `ContextTarget.link` / `.address` (`MenuAddress`); the reader's header addresses use the same part.

### Actions

The ids of the plan are defined in `defaults/layout.kdl` (labels `@mail-menus.action.…`, `@pim-menus.action.…`,
`@menus-editor.action.customize`; bundled icons) and registered **disabled** (`ui/src/actions/pending.ts`
`pendingActions`) in their feature: `features/mail-actions/r10.ts` (`folder.mark-all-read`, `folder.empty`,
`folder.toggle-favorite`, `folder.properties`, `junk.run`, `junk.run-folder`, `mail.open-window`,
`search.from-sender`, `search.same-subject`, `attachment.open`, `attachment.save`, `attachment.save-all`,
`link.open`, `link.copy`, `address.compose`, `address.copy`, `address.add-contact`), `features/pim/r10.ts`
(`event.open`, `event.edit`, `event.duplicate`, `event.delete`, `contact.open`, `contact.edit`, `contact.compose`,
`contact.export`, `contact.delete`, `task.edit`, `task.complete`, `task.due-today`, `task.delete`) and
`features/menus/r10.ts` (`menu.customize`, argument: the menu name). A package replaces its stubs with handlers
and removes them from the stub list.

### Slots of the packages

- **P1 (core):** `nail-core` `junk_run.rs` (and `nail-triage` if the classifier needs a score-only entry point),
  its demo-multi test; `nail-plugins` / `nail-config` `plugins.rs` + `merge.rs`: install stops writing menu
  placements into `layout.kdl` (toolbar and panel placements stay), placements of existing user files keep
  working; `nail-config` `menu_changes.rs` (`customize_menu`, `reset_menu`; `apply` is done) and its tests.
- **P2 (mail menus):** `features/mail-actions` (`r10.ts`), `features/folders`, the reader's attachments,
  `nail-api` `mail_frame.rs` `FRAME_SCRIPT` (link report) with the desktop CSP it pins, the menus `context:
  message-list.row`, `thread-view.message`, `message-view`, `message-view.attachment`, `message-view.link`,
  `message-view.address`, `folder-tree.folder`, `folder-tree.account`, `composer` in `defaults/layout.kdl`,
  `locales/en/mail-menus.ftl`, the theme block "R10 mail menus", e2e `r10-p2-*.spec.ts`.
- **P3 (PIM menus):** `features/pim` (`r10.ts`; `EventItem`, `ContactList`, `TaskList`, `CalendarList` lose their
  local items for the layout parts and map their DOM parts in `features/menus/targets.ts` `DOM_PARTS`), the menus
  `context:calendar.event`, `contacts.row`, `tasks.row`, `calendar-list.calendar`, `locales/en/pim-menus.ftl`,
  the theme block "R10 PIM menus", e2e `r10-p3-*.spec.ts`.
- **P4 (menu infrastructure):** `features/menus` (`r10.ts`, filling the `plugins` slot in `ContextMenuHost`,
  Shift+right-click "Customize this menu…", the editor window, `mock.ts`), the View menu entry and the palette,
  the plug-in manager's wording about menu entries, `locales/en/menus-editor.ftl` (and `menus.ftl`), the theme
  block "R10 menu editor", e2e `r10-p4-*.spec.ts`, visual baselines of the editor.
- **Release slots:** "Nail 0.8.15" in `userDocs/en/release-notes.md` and the contract's entries under
  `CHANGELOG.md` `[Unreleased]`. No new crate is needed.

## Consequences

- A user's `layout.kdl` from before R10 keeps working: its whole menus still replace the defaults (and then show
  no plug-in slot unless they add one); the plug-in items install wrote stay ordinary items.
- Default menus can grow without overwriting anyone's changes: only the menu editor's differences are stored.
- A plug-in's menu commands follow its enabled state without a layout write; `hide` is the way to drop one.
- The junk filter never trains on its own verdicts, so running it repeatedly does not reinforce mistakes; its
  run is undone like any mail action.
