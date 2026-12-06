# 0283 — R15 P2: Gmail API for every new account, Exchange calendar group names, e2e flakes under load

Status: accepted (2026-12-05)

## Context

ADR 0281 §5–§7 leaves three points to the UI package: the server editor's Gmail API choice for every new account,
the calendar list's fallback name for a group whose source is missing or unnamed, and the cause of three e2e
flakes seen next to the long sweep specs (`r13-p2-fixes` "groups close question" and "recent mail on an open
contact card", the `a11y-windows` High contrast theme editor step; ADR 0281 §7).

## Decision

1. **Gmail API for every new account.** The account setup always passes `offerGmail` to the server editor (the
   R14 `offersGmail` check goes). `withSetupProtocol` takes discovery's Gmail proposal when there is one, else
   `gmailIncoming(email)`: host `GMAIL_API_HOST` (generated constant), port `defaultPort("gmail", "implicit")`,
   implicit TLS, OAuth2 with `google` for the address; no SMTP server. Back to IMAP / POP3 takes the first proposal
   of that protocol, else the guess (unchanged). Accounts that exist keep their kind.
2. **Group names from the account.** `CalendarGroup` carries `sourceId` (also when the core lists no source for
   it) and `accountId` (the source's account, else the calendars'). `sourceName(t, source, id, account?)` names a
   source: this computer's text, its own name, else its account's name (`accountName`, name else email), else its
   id. The calendar list passes the group's account, so an Exchange group's heading and its "Add to …" button are
   never empty, before and after the core lists `exchange:<account>` (§5 of ADR 0281). `data-source` names the
   group's source id also without a listed source.
3. **The groups close question flake was the test reading the screen too early.** After "Create group" the test
   took the first "Group name" field as the new group's editor. Until the core answers, that field is the New group
   field, which still holds the typed name, so `toHaveValue("Choir")` passed at once and the rename was typed into
   the New group field; the answer then cleared it and showed an editor without edits, and the close question named
   only the new group. Reproduced every time by holding the core's answer to `CreateContactGroup` back for 1.5 s
   (`e2e/support/slowCore.ts` `slowAnswers`, Playwright `routeWebSocket`): 3 of 3 runs failed with "Save changes
   to “Band”?" instead of "“Choir renamed”". The test now finds the editor by its own form ("Edit the group
   Choir"), waits for the New group field to be cleared, and always runs with the slow answer, so it checks the
   state in between on every run.
4. **Recent mail: a UI race, and mail delivered during start-up.**
   - **The race (fixed in the UI).** With the page's WebSocket frames logged beside 8 busy threads, a failing run
     showed: the card sent its first `Search`, then `MailChanged` and `NewMail` for the new message arrived, then
     the answer to that `Search` (without the message), and no `Search` followed; the core's own search found the
     message 0.4 s later and the card never did. TanStack Query does not cancel a query's *first* fetch on
     `invalidateQueries` (only a fetch over existing data, `cancelRefetch`); it hands the query the answer already
     on its way, so a change announced meanwhile is lost until the next event. The PIM event handler now uses
     `invalidateWhileLoading` (`features/pim/queries.ts`): it cancels such first fetches, then invalidates, so the
     card reads again. Vitest pins it (fails without the fix), and `r15-p2-ui` holds the card's `Search` answer
     back 1.5 s while the mail arrives (3 of 3 failed before, passes since).
   - **Start-up.** A fresh server's IMAP engine shows "online" once it logged in, then syncs every folder and only
     afterwards follows the inbox. Beside 16 busy threads mail delivered at 1.3 s waited for the pass (ended at
     10.4 s), `NewMail` came at 13.6 s and the card showed it at 17.9 s; the failing run had only 24 s of its
     budget left. The test now first waits until Work follows its inbox (`e2e/support/mailArrival.ts`
     `waitUntilWorkWatches`: one delivered message's row, start-up work with its own budget), then delivers.
   - Other queries invalidated by events have the same first-fetch gap; a shared helper for every event handler
     is a follow-up.
5. **The sweep's first load waited 5 s.** `a11y-windows` opened the app with `page.goto` and waited for the 17
   message rows with the default 5 s, while every other spec's first load waits `FIRST_LOAD_TIMEOUT` (`openMail`).
   Reproduced in the High contrast pass beside 16 busy threads ("17 expected, 3 received": the list still filling
   on a fresh server), and the contract run's default-theme failure is the same. The sweep opens the app through
   `openMail`.
6. **The theme editor step: the core's `DuplicateTheme` answered late.** Reproduced (dark mode) beside 16 busy
   threads: after Create the editor was not there within 5 s, and the page showed the New theme dialog still busy
   (Create disabled). With the page's WebSocket frames logged, `DuplicateTheme` took 0.2 s on a quiet machine and
   1.3–4.0 s beside the sweeps; the UI's following `GetConfig` and `GetThemeDetails` took 0.01–0.7 s. The cause
   was CPU work on every theme write: re-reading the themes rebuilt the whole catalog, merging and resolving
   every built-in theme again (its chain, its previews) although the built-ins never depend on user themes.
   The catalog now checks the built-ins once per process and shares their files (`Arc`), re-checks only the
   user themes, and merges a user theme onto its parent's already checked file. Measured in a debug build,
   one `DuplicateTheme` went from 145–168 ms to 38–64 ms (building a catalog without user themes from 96 ms to
   under 0.1 ms).
7. **Longer waits that stay (decision).** With the cause above fixed, the default 5 s wait for the dialog still
   failed in all three sweep modes in one full e2e run on a heavily loaded machine (other tests' servers took
   over 30 s to start in the same run), while two other full runs passed. Under the sweep's load every core
   answer can take seconds, so this step keeps its own deadline (`withOwnBudget`, `SWEEP_STEP_DEADLINE`, ADR
   0271): it is the sweep-step rule, not a cover for a slow `DuplicateTheme`. Likewise a freshly started server
   fills the message list while its accounts' first sync runs, so every spec's first load, the sweep's
   included, waits the shared first-load timeout (`openMail`).

## Evidence

- Groups: deterministic reproduction as in 3 (3 of 3 failed); the fixed test passed 6 of 6 with the slow answer.
  Beside 16 busy threads the unchanged test failed 2 of 16 runs with the same text.
- Recent mail: the probe above caught the race in 2 of 26 runs beside 8 busy threads after the start-up wait.
- Stress runs (`scripts/stress.mjs`, Chromium): the unchanged specs six times each beside 8 busy threads: 126 of
  126 passed; beside 16 busy threads with `p1-windows` and `p2-list` (204 tests): groups 2, recent mail 1, first
  load 1, the account save below 2 and one `p1-windows` step failed; the theme step failed once in a further 48
  tests (12 sweeps per mode beside 16 busy threads).
- Not fixed here, same kind: the sweep's Gmail step (`syncAccount` → `saveSettings`) waited over 5 s for the
  save bar to close after `UpdateAccount` beside 16 busy threads (2 runs); `support/settings.ts` is shared by
  many specs (follow-up).

## Consequences

- A Google Workspace address discovery cannot place can be set up as a Gmail API account by hand.
- Exchange calendar groups are named after their account wherever the source gives no name.
- `slowAnswers` is the e2e helper for steps that must hold while the core has not answered yet.
- A contact card that opens while mail arrives shows the new mail.
