# 0277 — R13 contract: system keywords in rule conditions, throttle window, composer instances, flowed plain text

Status: accepted (2026-12-04)

## Context

Wave R13 closes the "Small visible fixes" of `docs/backlog.md` "Before v1.0" (all but the MAPI registry values)
and two R12 follow-ups (`format=flowed`, the label window wording); `docs/plan.md` section 10, "Wave R13". Most
fixes are UI-only. This ADR fixes what the two parallel packages (P1 core, P2 UI) build against and records which
fixes need no core change.

## Decision

### 1. System keywords in rule conditions (`nail-rules`)

1. **Conditions ignore system keywords.** A `tag` condition compares against the message's user tags only: the
   tags `nail_api::keywords::is_system_keyword` rejects (ADR 0270: `$Junk`, `$NotJunk`, the snooze wake-time
   keyword `$NailSnoozeUntil-<secs>`, the other registered ones) never match. The predicate is the one of ADR 0270;
   no second list, no copy in `nail-rules` (it already depends on `nail-api`).
2. **The rule check reports it.** A `tag` condition whose value is a system keyword is a `RuleIssue` at the
   condition's path (`IssueLocation::Condition`), Fluent id **`rule-issue-system-keyword`** in
   `locales/en/core.ftl` (arguments `condition` = the path label as for the other condition issues, `tag` = the
   value as written). It goes through the existing issue path: `nail_rules::validate` / `validate_draft`, so
   `SaveRule` refuses it, `RuleFromText` lists it, and a hand-written rule in `rules.kdl` that has it is a broken
   rule (it does not run; the rules list shows the problem like any other issue). No API shape changes: the check
   answers through the existing `ConfigIssue` / `ApiError.localized`.
3. Sieve is unaffected: tag conditions never become Sieve tests (keywords do not exist before delivery,
   `nail-sieve` `reasons::TAG`). The UI mock does not evaluate conditions and needs no change.

### 2. Login throttle window (`nail-remote-auth`, `nail-store`)

1. **Address and account keys count from the last failure.** A key's count starts over when its *last* failure is
   older than `ThrottlePolicy::window_secs` (today: the first failure). Both the reset in
   `Store::record_auth_failure` and the expiry test in `ThrottlePolicy::check` use `last_failure_at`. The store
   call says which instant the window runs from (a small `nail-store` enum, e.g. `ThrottleWindowFrom::{First,
   Last}`, passed by `record_failure`); P1 names it.
2. **The global pairing key keeps counting from its first failure** within `global_window_secs`: counting from the
   last failure would let a trickle of wrong codes keep pairing paused (the reason ADR 0041 gave it a window of its
   own).
3. **No migration.** `remote_throttle` already stores `first_failure_at` and `last_failure_at`;
   the schema version stays.
4. **The default stays 7 days.** With the window counted from the last failure the rule is
   `window_secs > max(max_delay_secs, max_lockout_secs)`: waiting out a backoff or a lockout must not age the count
   out, or the lockout would never escalate. A test pins this for the default policy; a deployment may now use a
   window of hours above that bound. The module docs of `throttle.rs` say so.

### 3. Composer instances (`defaults/layout.kdl`)

`window "composer" … instances="multiple"` in `defaults/layout.kdl` is the one source. The composer feature's
window registration (`ui/src/features/composer/index.ts`) no longer repeats `modal: false, instances: "multiple"`
(done in this contract; the Vitest test pins that the registration adds nothing to `DEFAULT_WINDOW_SPEC`). The
Rust side never had a second default (`nail-config` tests pin the layout's value). The UI mock reads the same file
through `crates/nail-api/fixtures/default-layout.json`.

### 4. `format=flowed` plain text (`nail-mime`)

1. **Decoded once, in the core.** `nail-mime` decodes every `text/plain` body part whose `Content-Type` has
   `format=flowed` (RFC 3676) before it becomes `MessageBody.text` / `ParsedMessage.text`: soft line breaks (a
   line ending in a space, after space-unstuffing, not the signature separator, dash dash space) join the next line of the
   same quote depth; with `DelSp=yes` the trailing space is removed at the join. Quoted lines keep one `>` prefix
   run per line, written as the encoder writes it (`>` marks then one space); fixed lines (no trailing space) and all
   `format=fixed` / unmarked text keep their breaks.
2. **Shared, not copied.** The decoder lives in a new `nail-mime` module `flowed` with the RFC 3676 facts the
   encoder needs too (the signature separator, quote-depth parsing, space-stuffing rules); `nail-compose`'s
   `flowed.rs` encoder imports them from there (`nail-compose` already depends on `nail-mime`). A round-trip test
   (`encode_flowed` → decode) pins both.
3. **No API field.** The reader receives paragraphs as single long lines, so the UI's hard-wrap reflow (ADR 0275,
   `widgets/plainReflow.ts`) finds no hard-wrap column and leaves them to the browser's wrapping; fixed lines
   still go through it. Quoting a reply, previews, MCP and the search index read the same decoded text (a reply
   is encoded as flowed again on send). No generated TypeScript or mock change; stored previews of mail ingested
   before R13 keep their old text until the message is parsed again.

### 5. Free-time days and recent mail (no core change)

- **Free-time days:** the core already cuts `FindFreeTime` by `CalendarPreferences.work_days`, which the UI holds
  (`GetCalendarPreferences`, `CalendarPreferencesChanged`). The view lists those days instead of the locale's
  weekend (`features/pim/time.ts` `workingDaysOf`): UI only.
- **Recent mail on the contact card:** the existing `Event::MailChanged` / `Event::NewMail` suffice; the card's
  `Search` query is refreshed on them. UI only.
- **Ungranted account in a picker:** the folder still exists in the store; the picker resolves its name from the
  folder list of every account (not only the granted ones). UI only.

### 6. Slots and ownership

- **P1 — core:** `nail-rules` (`condition.rs` tag matching, `engine.rs` / `condition.rs` issue), `nail-remote-auth`
  `throttle.rs`, `nail-store` `remote.rs` (throttle), `nail-mime` (new `flowed.rs`, `body_text`), `nail-compose`
  `flowed.rs`; Rust tests; `userDocs/en` rules and remote-access pages. The Fluent text
  `rule-issue-system-keyword` exists (this contract).
- **P2 — UI:** free-time days, recent mail refresh, palette names (`locales/en/*.ftl` of the actions), picker
  chips, the contact groups close guard (`useSettingsForm` / close guard, ADR 0244), the compact event editor date
  line (theme parts in the block `// ---- R13 P2 (ADR 0277) ----` of `defaults/theme.kdl`), the label / category
  window wording in the list's units (check what R12's review fixes already cover), a Vitest check that decoded
  flowed text reads as paragraphs; Vitest, e2e `e2e/tests/r13-p2-*.spec.ts`, visual baselines only for intended
  changes. Theme changes regenerate `crates/nail-api/fixtures/default-theme.json` (R12 pitfall).
- **Release notes:** the items under "Nail 0.8.17" in `userDocs/en/release-notes.md` and the `[Unreleased]`
  entries of `CHANGELOG.md` are written by this contract; packages adjust their wording only if behaviour differs.
- No new crates, features or locale files are needed.

## Integration notes

- **Throttle:** the store enum is `nail_store::ThrottleWindowFrom::{FirstFailure, LastFailure}` (with
  `start(&ThrottleRecord)`); `ThrottlePolicy::window_of(key)` chooses it for `record_failure` and `check` alike.
- **Rules:** the issue is raised when a condition is compiled, so `validate`, `validate_draft` and
  `CompiledRule::new` refuse it; the legacy keyword `Junk` (no `$`) counts as a system keyword too.
- **Flowed text:** decoded text has LF line ends, while fixed `text/plain` keeps the source's (often CRLF); the UI
  reflow treats both the same (Vitest pins that decoded paragraphs, quoted runs, fixed lines and the signature pass
  `reflowPlainText` unchanged). The corpus snapshot `Archive/03-mailing-list` changed from CRLF to LF for that
  reason. The round-trip test found an encoder bug, fixed: a wrapped long line that started with a space lost it.
- **Event editor date line:** the fix is in `ui/src/features/pim/lookStyle.ts` `LOOK_BASE_CSS` (the time-zone chip
  `flex: 1 1 16em`, its select `flex: 1 1 auto; max-width: none`), not in `defaults/theme.kdl`: the PIM skin owns
  `pim.compact.chip`, and `skin.test.ts` forbids `theme.kdl` rules for the parts it styles. The empty theme block
  `R13 P2` was removed; `default-theme.json` is unchanged.
- **Label window units:** the Gmail / Exchange intros take `$selection` instead of `$messages`
  (`gmail-apply-intro-selection`, `exchange-apply-intro-selection`), filled from the shared Fluent texts
  `tag-selection-name` / `tag-selection-name-counting` (`locales/en/mail-actions.ftl`); the close prompt names the
  same. An error line for a failed `GetTagStates` stays open (`docs/backlog.md`).
- **Pickers:** new texts `pickers-folder-of-account` (refers to `notification-override-folder`) and
  `pickers-unknown-folder`.
- **Palette:** the list command is `message-list-action-select-all` = "Select all in list"; the text-field command
  stays "Select all".
- **Review fixes:** a `query` condition with a `tag:` term naming a system keyword is refused like the `tag`
  condition (one helper in `condition.rs`, same issue id), so both condition paths compare user tags only. The
  flowed encoder never ends a wrapped piece with a lone `--` (it would go out as the signature separator; the
  dashes keep the next word), pinned by the round-trip test. The free-time view pages by the range it shows (the
  next page starts the day after it ends, the previous one ends the day before it starts), and its view options
  come from one helper, `prefs.ts` `calendarViewOptions` (main view, mini month band, due tasks, the paging
  actions through `cachedCalendarPreferences`); `time.ts` `isWorkingDay` is the one work-day rule. The groups
  window's close question names a typed new group in its detail line when a group has unsaved edits too. The
  palette hides Meta (Win) chords except on macOS (`keyLabels.ts` `shownOn`, the viewer's system).

## Consequences

- A hand-written `tag "$Junk"` condition no longer matches and the rule shows a problem until it is changed.
- A deployment can shorten the login throttle window to hours without losing the lockout escalation.
- One place sets how many composers may be open.
- Flowed plain text reads as paragraphs in the reader, in quotes and in previews; the encoder and decoder share
  their RFC 3676 rules.
