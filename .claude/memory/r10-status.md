---
name: r10-status
description: "Wave R10 (right-click menus, junk filter on demand, folder actions, menu editor; release 0.8.15): what was integrated (ADRs 0264-0268), where the menu paths run and the pitfalls met"
metadata:
  type: project
---

**Integrated (ADR 0264 contract, 0265 junk run + sparse menus, 0266 mail menus, 0267 PIM menus, 0268 menu editor),
release notes "Nail 0.8.15":**

- `RunJunkFilter` (`nail-core` `junk_run.rs`): targets like `ApplyMailAction`, one `junk-run` batch for one Undo,
  never trains, so its undo untrains nothing (only `junk` / `not-junk` batches, the user's marks, untrain). The
  roles it skips are `nail_api::triage::JUNK_RUN_SKIPPED_ROLES` (generated for the UI). Readiness is one rule, `nail_triage::classifier::is_ready` (classify, `GetJunkStatus.ready`, the run);
  the UI shows `junk.run*` only when `GetJunkStatus.ready`.
- Menus: every default context menu ends with `slot "plugins"`; `features/menus/pluginSlot.ts` fills it from the
  `ListPlugins` manifests (plug-in install no longer writes menu items; old `item "plugin.…"` entries stay and are
  not shown twice). A plug-in's entries always show under its name (a heading, or a submenu named after it): no
  merge dialog approves them any more. A sparse override `menu … extends="default" { hide; move }` is written by `nail-config`
  `menu_changes.rs` (fewest moves; `CustomizeMenu.fixed_before` places each item in its group, the editor's moves
  swap an item with the entry next to it, `editorModel.ts` `steppedItem` / `droppedItem`); unknown `hide` / `move` actions are layout errors
  (`config-menu-action-unknown`), so a new `hide` in `defaults/layout.kdl` must name a known action.
- Every menu opens through `features/menus` `store.ts` (`openContextMenu`, `openTextMenu`, `openTargetMenu`);
  items whose menu acts on data they registered themselves (PIM: `features/pim/menuSubjects.ts` WeakMap) use
  `elementTarget(part, element)` + `openTargetMenu`, so Shift+right-click "Customize this menu…" works everywhere.
- Layout writes of the in-app editors go through `state/editHistory.ts` `writeLayoutEdit` (base revision +
  history refresh) and `isEditConflict`; don't add a fourth copy.
- `LayoutPatch::SetWidgetOption` sets / removes one widget option (the widget's rules are checked on the
  re-parse); `folder.toggle-favorite` patches every `folder-tree` (`customization/writeBack.ts` `widgetsOfKind`).
- State-aware menu labels: `ActionHandler.label(ctx, args)` (a localized text or `null`), applied by
  `ContextMenuHost` through `resolve.ts` `withStateLabels` unless the layout item has a label of its own
  (`folder.toggle-favorite`: "Show / Remove “All inboxes” …").
- `ExportSource::Contacts` exports chosen contacts into one vCard file; `contact.export` opens the export wizard
  with `portabilityStore.exportContacts` (the wizard's `contacts` source kind; `export.open` clears it).

**Pitfalls:**

- `ui` `npx tsc -p .` checks nothing (the tsconfig is a solution file); use `npx tsc -b` (or `npm run lint -w
  ui`). After changing a nail-api type run `npm run gen:api` again before trusting the UI typecheck.
- Changing `defaults/layout.kdl` / `theme.kdl` breaks `default_layout_matches_the_fixture` and Vitest tests that
  read the fixture until `NAIL_UPDATE_SNAPSHOTS=1 cargo test -p nail-config --test integration`, `npx prettier
  --write crates/nail-api/fixtures` and `NAIL_UPDATE_SNAPSHOTS=1 cargo test -p nail-api` ran.
- The default row / card menus have Find, Turn into and More submenus: e2e reaches their entries with
  `e2e/support/views.ts` `chooseMenuItem(page, "Turn into", "Create rule from message")`, and names a menu
  (`getByRole("menu", { name: "Message actions" })`) because a resting pointer can open a submenu.
- The menu editor's checkboxes follow the layout after the core's write: e2e clicks and then expects, never
  `uncheck()` (it checks the state at once).
- The mail frame script's hash is pinned in `app/src-tauri/tauri.conf.json` (CSP); a script change needs the
  regenerated `constants` and the desktop e2e (`mail-links`, `p3-card-height`).
