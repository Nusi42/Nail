---
name: r13-status
description: "Wave R13 (small visible fixes before v1.0: system keywords in rule conditions, throttle window from the last failure, flowed plain text, free-time work days, recent mail refresh, palette names, picker chips, groups close guard, event date line, label window units; release 0.8.17): what was integrated (ADR 0277) and the pitfalls met"
metadata:
  type: project
---

**Integrated (ADR 0277 contract with integration notes; no package ADRs), release notes "Nail 0.8.17":**

- Rules: a `tag` condition naming a system keyword (`nail_api::keywords::is_system_keyword`, incl. legacy `Junk`)
  is refused when compiled (`rule-issue-system-keyword`), so the rule does not run and shows the problem.
- Throttle: `nail_store::ThrottleWindowFrom` (4th argument of `Store::record_auth_failure`), chosen by
  `ThrottlePolicy::window_of`; address / account keys from the last failure, the global pairing key from the first.
  Rule pinned by a test: `window_secs > max(max_delay_secs, max_lockout_secs)`.
- Flowed text: `nail_mime::flowed` (decoder + RFC 3676 facts) shared with the `nail-compose` encoder
  (`SIGNATURE_SEPARATOR` re-exported). Decoded text uses LF; fixed text keeps the source's line ends.
- UI: one `weekdayOf` in `features/pim/time.ts`; `RECENT_MAIL_EVENTS`; "Select all in list"; `useFolderPlaces` /
  `folderIdName`; groups window guard covers a typed new name; label windows' `tagSelection` / `tag-selection-name`.

- Review fixes: `query` conditions refuse `tag:` system keywords too; the flowed encoder keeps a lone `--` with
  the next word; free-time paging by the shown range; `prefs.ts` `calendarViewOptions` /
  `cachedCalendarPreferences` are the one source of the calendar views' options; `time.ts` `isWorkingDay`;
  palette `shownOn` hides Meta chords except on macOS.

**Pitfalls:**

- Parts the PIM skin styles (e.g. `pim.compact.chip`) cannot get `theme.kdl` rules (`skin.test.ts`); their layout
  fixes go into `features/pim/lookStyle.ts` `LOOK_BASE_CSS`.
- A change to decoded body text changes nail-mime corpus snapshots (here `Archive/03-mailing-list`, CRLF to LF):
  review the diff.
- Responsive bugs that depend on the date or the window width need a sweep (`r13-p2-event-dates` steps every 16 px
  up to 1200 px); a fixed date and size hid the gap.
- A fresh work folder needs `npm run build` before the pre-push `npm run check` (rustdoc embeds `ui/dist`).
- Seen once in the integration's full runs (pass alone): `m1b` `nails_own_draft_copy_continues_its_draft` (backlog
  row) and e2e `r10-p2-folders` junk run, whose result toast now waits 20 s like the test's other steps.
- Seen once under full-suite load in the review-fix runs (pass alone, 3 of 3): nail-core `gmail`
  `a_resumed_full_listing_still_removes_deleted_messages` (wait timed out) and e2e `security` "sender checks count
  only for a receiving server the user configured" (click timed out).
