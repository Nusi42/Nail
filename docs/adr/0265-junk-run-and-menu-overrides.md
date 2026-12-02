# 0265 — Junk filter on demand, plug-in menu entries at run time, menu customization

Status: accepted (2026-12-02)

## Context

ADR 0264 fixed the shapes of wave R10. The core package implements `RunJunkFilter`, stops writing plug-in menu
placements into `layout.kdl`, and writes the menu editor's sparse menu changes. This ADR records the choices the
contract left open.

## Decision

### The junk filter on demand (`nail-core` `junk_run.rs`, `nail-triage` `classifier.rs`)

1. **Pure decisions in `nail-triage`.** `classifier::run_skips` decides what a run leaves alone without scoring it:
   a stored verdict of the user, a `$Junk` or `$NotJunk` keyword (set by "Mark as junk / not junk" here, by
   another client, or by the classifier marking without moving), or a message in Junk or Trash.
   `classifier::plan_run` turns a classification into `RunOutcome` (`NotReady`, `Clean`, `Moved`, `Marked`) and
   the writes: `$Junk`, plus a move to the Junk role when `JunkSettings::move_to_junk` is on and the account has a
   Junk folder (else only marked). An unsure score is clean. `JunkSettings::enabled` (classify arriving mail) does
   not matter for a run.
2. **One readiness rule.** `classifier::is_ready` (both classes trained `min_training` times, at least once) is used
   by `classify`, by `GetJunkStatus` (`JunkStatus::ready`) and by the run's refusal, so the status the UI shows
   (and hides `junk.run` by) is the classifier's own rule.
3. **Never trains, never writes verdicts.** A run reads token counts only. It stores no `JunkVerdict` either: the
   moved message carries `$Junk`, and an undone run leaves no stale "junk" verdict behind.
4. **Targets and parts.** The targets resolve with `Service::resolve_targets` and the reach of marking as junk
   (lists with `as_of`, a remote session's grant first). The messages are scored and applied in parts of
   `MAIL_ACTION_PART_MESSAGES` — one blocking scoring call and one store transaction
   (`Service::apply_planned`) per part — all joining one batch of kind `junk`, so the undo notice reads like Mark
   as junk and `UndoMailAction` restores the whole run. Undoing a `junk` batch also forgets training of its
   messages (ADR 0164); a run's messages normally carry no training of their own (they had no user verdict and no junk
   keyword), so nothing the user taught is lost. A later part that fails leaves the parts done applied; its messages count
   as skipped.
5. **Refusals.** No message reached: `mail-action-issue-no-messages` (like `ApplyMailAction`); no account of the
   messages has a ready classifier: `invalid_request` with `junk-run-issue-not-ready`. Remote sessions run it in
   `remote_access.rs` within their grant, as their own batch.

### Plug-in menu entries (`nail-config` `plugins.rs`)

`placement_layout` (`PreviewPluginPlacements`) proposes only toolbar items, key bindings and panels. Menu
placements stay data of the manifest: `ListPlugins` already returns each plug-in's resolved manifest
(`PluginInfo.manifest.contributes.placements`), which the UI reads to fill `slot "plugins"` for enabled plug-ins.
A manifest with only menu placements proposes nothing. Plug-in items earlier versions wrote into a user's menu
stay ordinary items (they keep working; the merge preview still knows installed plug-in commands). The whole-menu
writer moved to `LayoutEditor::set_menu` (`write_back.rs`), next to `remove_named`, shared with the toolbar reset.

### Menu customization (`nail-config` `menu_changes.rs`)

1. **What `order` means.** `order` names action items of the menu, depth first; a reference names the first
   unclaimed item with exactly its action and arguments, else the first unclaimed one it matches. References to
   entries the menu lacks (plug-in commands) are ignored; items left out stay where they are.
2. **Fewest moves.** The items of a longest run that kept its default order stay. Every other named item becomes
   a `move`, in the wished order: `after=` the item wished before it, or — first in the wish — `before=` the first
   item that stays. Separators, headings and slots never move; an item therefore lands in the group of the item it
   follows (what the editor shows when it drags an item below another). Applying the moves to the default menu
   gives exactly the wished order of the named items.

   *Review fix (groups):* with `fixed_before` (what the editor always sends) the wished menu is the items and the
   fixed entries (separators, headings, slots, submenu starts and ends) in one sequence. The run that stays is the
   heaviest increasing one in which every fixed entry stays (a fixed entry outweighs all items together); a moved
   item goes `after=` the item before it in its group, or `before=` the next item of its group that stays, so it
   changes group by passing a separator. A group left without an item to anchor to cannot be expressed by `move`
   (anchors are items): such an item keeps its order next to the nearest item, in a neighbouring group. Without
   `fixed_before` only the order counts, as before.
3. **Where it is written.** A file that extends the defaults and does not define the menu whole gets `menu "<name>"
   extends="default" { hide …; move … }` (earlier nodes of the menu removed; no difference removes the node). A file
   without `extends`, or one that defines the menu whole, gets the whole menu: its own (else the default's) with the
   moves applied and the `hide` entries in it (earlier `hide` entries replaced). `ResetMenu` removes the menu's
   nodes, and writes the default menu whole into a file without `extends`.
4. **Unknown actions are config errors.** After the merge, every action a menu's `hide` or a sparse `move` (item or
   anchor) names must be known to the layout: defined in `actions`, or used by an item, key or rail entry.
   `plugin.*` commands are never checked (the plug-in may be off or not installed). A misspelt id is reported as
   `config-menu-action-unknown` with the menu, like other layout errors. The merge keeps the applied
   `menu_changes` in the merged file for this check.

## Consequences

- Running the filter repeatedly is safe: no feedback loop, no verdicts, one undo per run.
- Installing or updating a plug-in never rewrites a menu, so default menus keep receiving new entries; a user hides
  a plug-in command with `hide "plugin.<id>.<cmd>"`.
- A `hide` or `move` with a typo shows as a layout error instead of silently doing nothing; removing an action from
  the defaults that a user's change names would also show as an error, so default action ids are kept stable.
