---
name: r14-status
description: "Wave R14 (small follow-ups of R8-R13: one Message-ID across retries, PERMANENTFLAGS keyword support, wake-time label clean-up, flowed preview backfill, drafts keep \\Draft, label window errors, Focused Inbox kept, picked colours, Cmd on macOS; release 0.8.17): what was integrated (ADRs 0278-0280) and the pitfalls met"
metadata:
  type: project
---

**Integrated (ADR 0278 contract, 0279 core mail, 0280 UI), release notes "Nail 0.8.17":**

- Sending: `outbox::entry_message_id` claims the outbox entry's Message-ID (store v34); every copy and retry
  carries it. Prepared messages (Autocrypt setup, iMIP) keep their own.
- Snooze: `FolderStatus::keeps_keywords` from `PERMANENTFLAGS` (store v35); the sync opens a hidden
  Snoozed folder once with SELECT while unknown (EXAMINE without `\*` = unknown). Empty wake-time Gmail labels /
  Exchange categories go after `WAKE_LABEL_GRACE_SECS`, only once the account's first full listing has finished. Two installations
  waking one message needed no replay change (engines treat a gone message as done; pinned by tests).
- `ingest::backfill_flowed_previews` runs once from `run_maintenance` after the facts backfill and after a search
  index rebuild; it resumes after its last finished batch (`Store::flowed_previews_resume`).
- `EditDraftMessage` and the replacement of a draft's server copy share the `draft_copies` lock (review fix).
- UI: `writeUiState` is the one UI-state write; `useKeyLabel()` the one key formatter (viewer's `Os`);
  `colorPicked` mirrors `CalendarSettings::is_color_picked` and is pinned by the `calendar-colors` vectors
  (`nail-core` `demo.rs` `calendar_color_vectors`); the core stores settings through `CalendarSettings::stored`.
- e2e helpers `support/pim.ts`, `support/palette.ts`, `sweepEditorLayout`.

**Pitfalls:**

- The m1b draft flakes were code bugs: APPEND dropped `\Draft` (Nail's copy then looked like received mail and
  `EditDraftMessage` started a second draft), and the server copy's link was written after the copy. A flake that
  "makes a second X" is worth reading as a race in the code, not the test.
- The `mcp_mail` search-total flake was the index still growing between calls: compare a total with pages read
  while the index is stable.
- A ts-vector file can hold cases of several functions: a consumer that reads one function's `out` must filter
  by `fn` and cast (`c.out as string[]`), or `tsc -b` fails on the mixed union.
- An empty package theme block is removed at integration (as in R13).
- Exchange snooze against the mock Graph server fails: nothing creates the hidden Snoozed folder (backlog row).
- A start-up pass over every stored row needs a resume point, or an early close repeats it all at the next start.
- Theme states map to `data-state`, not ARIA attributes: style a switch through its owner's `:on` state (as the
  Focused Inbox switch does) or a `data-state` of its own.
