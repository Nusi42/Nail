# 0278 — R14 contract: Message-ID across retries, keyword support, wake-time labels, flowed backfill, UI follow-ups

Status: accepted (2026-12-05)

## Context

Wave R14 closes small follow-ups of R8–R13 (`docs/plan.md` section 10, "Wave R14"; the matching rows of
`docs/backlog.md`): the R12 sending and snooze follow-ups (ADRs 0272, 0273), the R13 flowed-text follow-up (ADR
0277), five small UI rows (ADRs 0076, 0252, 0277) and two flaky core tests. This ADR fixes what the two parallel
packages (P1 core mail, P2 UI) build against. The store columns, the API field, the UI-state key and the Fluent
texts below exist already (this contract); the packages wire them.

## Decision

### 1. One Message-ID per outbox entry (`nail-store` v34, P1)

1. **Stored with the entry.** `outbox.message_id TEXT` (schema **v34**, `nail-store` `send_copies.rs` `V34`) holds
   the `Message-ID` (without angle brackets) of the entry's message; `NULL` until the first attempt builds it. It is
   internal: `OutboxEntry` (API) does not carry it; no generated TypeScript changes.
2. **The first build wins.** `Store::claim_outbox_message_id(&OutboxId, candidate) -> String` stores `candidate`
   when the entry has no id yet and returns the stored one. The sender (`nail-core` `outbox.rs` `build_copies`,
   through `composer.rs` `build_draft_message` and `rule_mail.rs` `redirect_message`) makes a candidate with
   `nail_compose::new_message_id` as today, claims it, and builds with the claimed id. Every copy of one attempt
   (the visible copy and each Bcc copy, ADR 0272) and every later attempt (`RetrySend`, a retry after a crash)
   carry the same id. Prepared messages (Autocrypt setup, iMIP) keep the id their builder wrote.
3. **Gate:** a retried Bcc copy carries the first attempt's Message-ID (mock SMTP round trip).

### 2. Keyword support from `PERMANENTFLAGS` (`nail-store` v35, P1)

1. `folders.keeps_keywords INTEGER NULL` (schema **v35**, `nail-store` `triage.rs` `V35`):
   `Store::set_folder_keeps_keywords(&FolderId, Option<bool>)`, `Store::folder_keeps_keywords(&FolderId)`. The
   IMAP sync records it for every folder it selects or examines: `Some(true)` when the untagged
   `PERMANENTFLAGS` lists `\*`, `Some(false)` when it does not, `None` when the server sent none
   (`nail-proto-imap` `FolderStatus` gains the parsed fact; P1 names the field).
2. The snooze sweep (`snooze.rs` `stray_snoozes`) returns mail from a hidden Snoozed folder of an IMAP account only
   when that folder's `keeps_keywords` is `Some(true)`; `None` and `Some(false)` sweep nothing (a lost snooze
   stays hidden, as on a server that drops keywords). Gmail and Exchange always keep keywords. The guess from the
   keywords of other messages in the folder goes.

### 3. Two installations waking one message (P1)

A wake write (`RemoveKeyword` `$Snoozed` / the wake-time keyword, the move back) whose message the other
installation already moved out of the hidden folder, or whose keyword, label or category is already gone, is
**done**, not failed: replay treats "message not found in that folder" and "nothing to remove" as success for
these writes, and the local snooze record is removed. Test: two cores against one mock server wake the same
message; neither leaves a failed operation.

### 4. Wake-time labels and categories (P1)

1. Gmail maps each wake-time keyword `$NailSnoozeUntil-<secs>` to a label, Exchange to a category (ADR 0273). A
   label / category **counts as empty** when its name parses as a wake-time keyword
   (`nail_api::triage::parse_snooze_until_keyword`), its time lies more than `WAKE_LABEL_GRACE_SECS` (24 h, a
   constant in `nail-core` `snooze.rs`) in the past, and no stored message of the account carries it.
2. **The sweep removes it.** Each snooze poll queues the existing delete write of each empty one (the operations
   behind `DeleteGmailLabel` / `DeleteExchangeCategory`, actor: Nail itself, not undoable, no toast). Any
   installation may do it; a delete that finds the label / category gone is done.
3. **Safe with two installations:** a snooze always sets a future time and a wake removes the keyword in the same
   batch, so no installation still needs a label whose time passed a day ago; the grace covers wake writes of an
   installation that was offline and has not replayed yet (and §3 makes their replay succeed once the label is
   gone).

### 5. Flowed preview backfill (P1)

Previews and search entries of `format=flowed` mail stored before R13 are rebuilt once from the stored bodies (the
decoded text of ADR 0277), like R12's facts backfill (ADR 0272): `nail-core` `ingest.rs`, run from
`search::run_maintenance` after `backfill_facts` and after a search index rebuild (which never waits behind it), in
batches, until it reaches the end once. The marker is the store setting `mail.flowed-previews-backfilled`
(`nail-store` `flowed_backfill.rs`: `Store::flowed_previews_backfilled`, `Store::mark_flowed_previews_backfilled`);
each finished batch commits its search entries and records its last row in the setting
`mail.flowed-previews-resume` (`Store::flowed_previews_resume`), so a start after an interrupted pass goes on where
it stopped instead of reading every stored body again; no migration. P1 picks the rows
(e.g. text bodies whose `Content-Type` has `format=flowed`) and re-indexes the changed ones.

### 6. Label windows when `GetTagStates` fails (P2)

The Gmail / Exchange label windows (`features/mail-actions/tags.ts` `useTargetTags` / `useTagWindow`) expose the
failure; the window shows it in its existing problem line (`gmail.problem` / `exchange.problem`, the line that
shows a refused apply) with the Fluent text **`tag-states-failed`** (`locales/en/mail-actions.ftl`, argument
`noun` = `label` | `category`). While the states are unknown every box shows as mixed (`some`), so a checked box
adds the tag to every target, a cleared one removes it from every target, an untouched one changes nothing
(`tagChange` with mixed marks); never all boxes unchecked without a word.

### 7. Focused Inbox per account (P2)

The switch is kept in the UI state (ADR 0109), one key: **`UI_STATE_FOCUSED_INBOX_OFF`** =
`"exchange.focused-inbox-off"` (`nail_api::views`, generated into `constants.ts`), a JSON array of the account
ids whose switch is off (an account not listed shows the tabs, Outlook's default). The exchange feature store's
`focusedOff` goes; the widget, the `exchange.toggle-focused` action and the menu read and write the key
(`useUiStateValue` / `useSetUiState`), so every window and session follows. Nothing is written to the server.

### 8. Colours picked in Nail (P2)

`CalendarSettings.color_picked: bool` (`#[serde(default)]`, stored in the calendar's settings JSON, so no
migration; generated `CalendarSettings.ts`). The UI sets it to `true` whenever the user picks a colour in Nail —
a palette colour or one typed as "Other colour", in the new-calendar and the settings dialogs alike — and keeps
the stored value on other edits. A calendar with no colour has `color_picked: false` (`UpdateCalendarSettings` /
`CreateCalendar` store `false` with `color: null`; P2 adds the check in `nail-core` `pim` and the UI mock). Colours
from a server, a subscription or the default palette rotation (ADR 0246) are not picked. The display rule of ADR
0252 (`features/pim/colors.ts` `displayColors`) treats a picked colour like a palette colour: shown as stored and
placed first. Literals of `CalendarSettings` in the UI mock and tests set `false` (this contract).

### 9. Key names on macOS (P2)

1. **The keyboard's system.** A key name in a shortcut is read for the keyboard that types it: the viewer's system
   (`widgets/dialog` `viewerOs` / `useDialogOs`, pinnable in tests), in web mode too, never the core's `$os`. The
   Fluent text **`context-menu-key-meta`** (`locales/en/menus.ftl`) selects on `$os`: `macos` "Cmd", `linux`
   "Super", otherwise "Win".
2. **One source.** `features/menus/keyLabels.ts` stays the one formatter: `chordText` / `keyLabel` take the
   viewer's `Os` and pass it as `os` to every `context-menu-key-*` text (the argument wins over the localizer's
   core default, ADR 0202); the palette, menus and the key binding editor call it with `useDialogOs()`.
   `shownOn` (R13) keeps hiding Meta chords except on macOS. Ctrl, Alt and `aria-keyshortcuts` are unchanged.

### 10. Small UI rows (P2, no contract change)

- **Busy / Free select:** no `undersized-control` in the compact event editor at any width. `pim.compact.chip` is
  styled by the PIM skin, so its fix goes into `features/pim/lookStyle.ts` `LOOK_BASE_CSS` (R13 pitfall); the
  theme block `// ---- R14 P2 (ADR 0278) ----` in `defaults/theme.kdl` is for parts the theme owns (a change there
  regenerates `crates/nail-api/fixtures/default-theme.json`).
- **Gmail API in the server editor:** the protocol choice offers `server-protocol-gmail` (exists) for
  `IncomingServer::Gmail`; no API change.
- **Shared e2e helpers:** `e2e/support` gets helpers to open a contact card and to set the calendar's work days;
  `r13-p2-fixes`, `r8-p1-pim` and `r6-review-dialogs` use them.

### 11. Slots and ownership

- **P1 — core mail:** `nail-core` `outbox.rs` / `composer.rs` / `rule_mail.rs` / `send_copies.rs` (§1), `nail-proto-imap`
  `client.rs` and `nail-core` `imap_engine.rs` / `sync.rs` (§2), `snooze.rs` / `replay.rs` (§2–§4), `gmail.rs`
  and `exchange/` wake-label clean-up (§4), `ingest.rs` / `search.rs` (§5), `nail-store` `send_copies.rs`,
  `triage.rs`, `flowed_backfill.rs`; the flaky tests `tests/m1b.rs` `nails_own_draft_copy_continues_its_draft` and
  `tests/mcp_mail.rs` `read_tools_answer_like_the_core_and_hide_what_the_grant_leaves_out` (find the cause; fix the
  code or the test); Rust tests incl. mock-server round trips; `userDocs/en` (composer, junk / snooze pages).
- **P2 — UI:** §6–§10 in `ui/src` (`features/mail-actions`, `gmail`, `exchange`, `pim`, `menus`, `palette`,
  `customization`, the account setup), `nail-core` `pim` for the `color_picked` check, `locales/en/*.ftl`, the
  theme block, `e2e/support` and `e2e/tests/r14-p2-*.spec.ts`; Vitest; visual baselines only for intended changes.
- **Release notes:** the items under "Nail 0.8.17" in `userDocs/en/release-notes.md` and the `[Unreleased]`
  entries of `CHANGELOG.md` are written by this contract; packages adjust their wording only if behaviour differs.
- No new crates, features or locale files are needed: both packages work in existing ones.

## Consequences

- Recipients of a message that needed a retry see one Message-ID, so replies thread as one conversation.
- Snoozed mail on an IMAP server is returned from a hidden folder only where the server says it keeps keywords.
- Wake-time labels and categories no longer pile up on Gmail and Exchange.
- Older flowed mail reads as paragraphs in the list's previews and is found by its words.
- The Focused Inbox switch and a calendar colour the user typed survive restarts; Mac users read "Cmd".
