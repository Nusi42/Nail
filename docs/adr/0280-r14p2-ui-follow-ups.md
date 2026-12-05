# 0280 — R14 P2: UI follow-ups (Gmail API choice from discovery, content-sized Busy / Free, shared UI-state write)

Status: accepted (2026-12-05)

## Context

ADR 0278 §6–§10 settles the R14 UI rows. Three points were left to the package: where the account setup's
server editor gets a Gmail API server from, how the Busy / Free select stops being an `undersized-control`, and how
the Focused Inbox action writes the UI state outside a component.

## Decision

1. **Gmail API from discovery.** The account setup's server editor offers "Gmail API" beside IMAP and POP3 when
   discovery proposed the Gmail API for the address (`offersGmail`); choosing it takes that proposal's incoming
   server (the core's `gmail_candidate`: host, port, OAuth2 with `google`) and drops the SMTP server; choosing IMAP
   or POP3 again takes the first proposal of that protocol, else the guessed servers (`withSetupProtocol`). The UI
   writes no Gmail host of its own, so `nail_api::gmail::GMAIL_API_HOST` stays the one source. An address
   discovery did not place at Google keeps IMAP / POP3 only; an existing account keeps its kind (unchanged).
2. **Busy / Free keeps its text's width.** The select has two short words; it carries `data-width="content"`
   (the responsive check's marker for controls small on purpose, ADR 0160) instead of growing with the chips
   row. Nothing in `LOOK_BASE_CSS` changes: the chips keep their look. e2e `r14-p2-busy-free` walks the window
   widths (every 2 px around the 560–600 px range R13 saw).
3. **One UI-state writer.** `state/uiState.ts` `writeUiState(client, queryClient, key, value)` holds the
   cache-first write with the newest-write guard that `useSetUiState` had; the hook wraps it, and actions
   (Focused Inbox, the settings section) call it directly.
4. **Key names follow the viewer.** `useKeyLabel()` (`features/menus/keyLabels.ts`) is the one way components
   format a binding: `keyLabel(binding, t, useDialogOs())`. `chordText` / `keyLabel` take the `Os` as a required
   argument, so no caller falls back to the core's system.
5. **Picked colours.** `features/pim/colors.ts` `colorPicked(color, picked)` is the rule "picked only with a
   colour"; the dialogs (`formColor`) and the UI mock store by it. The colour menu's palette picks set
   `color_picked: true` too.

## Consequences

- A Google Workspace domain whose mail discovery cannot place at Google gets no Gmail API choice in the editor;
  generating `GMAIL_API_HOST` into `constants.ts` would allow offering it always (follow-up).
- The core's `UpdateCalendar` / `CreateCalendar` store by the same rule
  (`nail_api::pim::CalendarSettings::stored` / `is_color_picked`, added at integration); the `calendar-colors`
  test vectors pin the UI's `colorPicked` to it.
