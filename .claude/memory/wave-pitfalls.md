---
name: wave-pitfalls
description: "Pitfalls met in the waves R1-R15 and V1 and still true: fixture and snapshot regeneration, stale Vitest cache, e2e budgets and load flakes, races that look like flaky tests, test helpers to reuse, large-action timings"
metadata:
  type: project
---

What each wave built is in `docs/architecture.md` "Notes by milestone" and its ADRs; open follow-ups and known
flaky tests are rows of `docs/backlog.md`. This note keeps what is easy to trip over again. The integrator of a
wave adds new pitfalls here under the right heading, without repeating one.

**Fixtures and snapshots after `defaults/layout.kdl` / `theme.kdl` changes** (regenerate once after the rebase,
never merge them by hand):

- `NAIL_UPDATE_SNAPSHOTS=1 cargo test -p nail-config --test integration defaults::` writes
  `crates/nail-api/fixtures/default-layout.json` / `default-theme.json` (and the theme schema); then `npx prettier
  --write crates/nail-api/fixtures`; then `NAIL_UPDATE_SNAPSHOTS=1 cargo test -p nail-api` (ts-vectors such as
  `menus.json` / `views.json`); `NAIL_UPDATE_GOLDEN=1` for the write-back golden files that copy a default window
  (the `layout_edit` golden changes with a new reader-toolbar item).
- Packages that may not touch the fixtures leave Vitest tests that read the stale default layout green: they fail
  only at integration.
- Every layout menu item needs an `action` entry with a bundled Lucide icon in `defaults/layout.kdl`
  (`defaults::every_default_action_has_a_bundled_lucide_icon`), even when the feature's `actionInfo` has one.
- A renamed part loses its rules in `defaults/theme.kdl`, `features/pim/skin.ts` / `parts.ts`, `skin.test.ts` and
  `e2e/visual/screens.ts` together.
- Theme KDL accepts only the supported CSS subset (no `list-style`): such rules go into the base CSS in
  `ui/src/theme/compile.ts` or a feature's `*_BASE_CSS`. Parts the PIM skin styles (e.g. `pim.compact.chip`) get no
  `theme.kdl` rules; their fixes go into `features/pim/lookStyle.ts` `LOOK_BASE_CSS`.
- Theme states map to `data-state`, not ARIA attributes: style a switch through its owner's `:on` state or a
  `data-state` of its own.
- An empty package theme block is removed at integration. A user theme may not shadow a built-in id.
- nail-mime corpus snapshots carry decoded text and `attachment_count`: a change there regenerates them; review
  the diff.
- The mail frame script's hash is pinned in `app/src-tauri/tauri.conf.json` (CSP): a script change needs the
  regenerated `constants` and the desktop e2e (`mail-links`, `p3-card-height`).

**Build and tool traps:**

- A fresh work folder needs `npm run build` before clippy / rustdoc of the workspace and before the pre-push
  `npm run check` (the Tauri app embeds `ui/dist`).
- `ui` `npx tsc -p .` checks nothing (solution tsconfig): use `npx tsc -b` or `npm run lint -w ui`; after a nail-api
  type change run `npm run gen:api` first.
- Delete `node_modules/.vitest-cache` after a rebase that adds `.ftl` or theme files: `import.meta.glob` lists stay
  stale otherwise.
- Python on Windows writes CRLF in text mode: open files with `newline=''` (CRLF breaks golden tests, Prettier and
  the checks). The Bash tool collapses double backslashes inside heredocs: write such files with Write / Edit.
- Prettier must not run over `docs/**/*.md` (not Prettier-managed).
- A commit-msg hook refusal does not stop a `git push` chained with `;`: chain with `&&`.
- A ts-vector file can hold cases of several functions: filter by `fn` and cast `out`, or `tsc -b` fails on the
  mixed union.

**Integration and docs:**

- Two packages extracting the same helper in parallel: keep one at the rebase (the duplicate check catches it only
  when both land). The duplicate check also flags identical test fixtures in two test files.
- Parallel packages each take the next ADR number and each edit `docs/backlog.md`: on a backlog conflict both sides
  removed their own finished rows, so the resolution drops both sides of each block.
- A new table needs its name in `schema::tests::migrates_empty_database_to_latest`.
- A new modal confirmation goes into `CONFIRMATIONS` in `ui/src/features/composer/instances.test.tsx`; a new dialog
  in the a11y tour with a fixed focus into `TOUR_FOOTERS`.
- `ui/src/i18n/common.test.ts` fails on a `common-*` text no code uses any more: remove it with its last user.
- Package e2e specs written against the mock fail only at integration: run every new spec against the real core.

**Flakes are often races in the code:**

- A flake that "makes a second X" or loses a record across a stop was a race in the code each time (APPEND dropped
  `\Draft`; a server copy's link written after the copy; a snooze record stored before its writes were queued).
- A store row seen by a test does not mean the following event was emitted: wait for the event. Compare a search
  total with pages only while the index is stable.
- TanStack Query does not cancel a query's first fetch on `invalidateQueries`: an event during it is lost
  (`invalidateWhileLoading`). A test that reads a field "after Create" may see the old form until the core answers:
  hold the answer back with `slowAnswers`.
- Paged lists load through `ui/src/widgets/nextPage.ts` `useNextPageNearEnd`; an optimistic removal
  (`patchSummaries`) lowers each page's `total`, or the list asks again for rows it has.
- A fresh `nail serve` IMAP account shows online before its first sync pass ends.
- A start-up pass over every stored row needs a resume point.
- Anything optional sent with an upload (keywords on APPEND, labels, categories) needs a retry without it.
- A sync that removes unlisted rows must spare rows a waiting or failed move put there (`has_held_op`, `is_moved_in`):
  they carry no id of that server yet.
- Remote ids are unique per account: a sync may have stored a filed copy as a second row, so record the id with
  `Store::claim_remote_id`, never `set_message_remote_id` alone.
- A row moved into another account keeps the id derived at its source: a message stored again there needs a free id
  (`api_message_id`), or it overwrites the moved row.
- `sync_refetch` lists messages for two reasons: a dismissed write (known mail) or held back behind one (new mail).
- Rules in tests that share conditions and actions have the same digest: the Sieve history takes them for one rule.
- The Graph client repeats a refused request for about 8 s: a test looks for the operation in `pending` and `in_flight`.
- Headers do not tell whether mail is encrypted or has files: a grant check downloads the body of headers-only mail first.
- TLS tests connect to `127.0.0.1`, not `localhost` (Windows tries `::1` for about 2 s first).

**e2e:**

- Budgets live in `e2e/support/budget.ts`: WebKit already gets 3x (`WEBKIT_SLOWDOWN`); server starts, desktop setup,
  axe scans and sweep steps use `withOwnBudget`, not a bigger `test.setTimeout`.
- The full run is load-sensitive: judge it at the default workers without other suites running; rerun a failure
  alone before suspecting the code. Reproduce flakes with `node scripts/stress.mjs` and copies of the test
  binaries, never a second `CARGO_TARGET_DIR`.
- Dates: `icalTime` is UTC; pages in the machine's zone that need the local day pass `"local"`. Pin dates with
  `demoNow` + `page.clock.setFixedTime` or `timezoneId: "UTC"`. Responsive bugs need a width sweep.
- A scenario closing a composer with unsaved changes calls `lengthenAutosave(page)` first. A Sent copy waits with
  `SEND_TIMEOUT`. Encrypted copies hide their subject: count the Sent folder against a baseline.
- Menus: reach submenu entries with `chooseMenuItem` (`e2e/support/views.ts`) and name the menu; menu editor
  checkboxes are clicked, then expected (never `uncheck()`).
- Hover inside a mail frame only after `expectFrameMeasured`; README stills after a rail click `parkPointer` first.
- The `demo` seed has no Trash (Delete fails there): use demo-multi's Work account.
- Mock refusal helpers: `MockImapServer::refuse_append_keywords`, `lose_answer_to` (carried out, answer lost; `disconnect_on`
  = not carried out), Graph `Mailbox::refuse_message_categories`, EWS
  `InjectedFault`, Gmail `InjectedError`.

**Test helpers to reuse (dialogs and settings):** Vitest `confirmQuestion` (`widgets/dialog/testing.tsx`),
`saveThroughGuard` (`test/closeGuard.ts`), `renderSettings` / `saveSettings` / `discardSettings` /
`confirmSettingsQuestion` (`features/settings/testing.tsx`); e2e `expectDestructiveConfirm`, `saveSettings` /
`discardSettings` / `answerQuestion` (`e2e/support/settings.ts`), `pickTheme`, `openMailAs`, `unsavedPrompt`,
`emulateViewerOs`, `expectDialogFooter` (`e2e/support/windowTour.ts`). The a11y window sweep checks every visited
window's ×, footer order and focus, and fails on a `[data-confirm]` outside `dialog.confirm`.

**Large actions (25 000 messages; release, debug in brackets):** resolve 0.5 s (0.6 s), apply in three parts 4.8 s
(5.4 s), undo queued 4.7 s (5.2 s); each part holds the store about 1.6 s. The `sync.rs` 25 000-message test runs
about 4 minutes in debug.

Related: [[zero-warnings-policy]], [[ssot-odr-dry]], [[rebase-not-merge]]
