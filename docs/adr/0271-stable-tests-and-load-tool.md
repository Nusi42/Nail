# 0271 — R11: stable tests, time budgets and a load tool

Status: accepted (2026-12-02)

## Context

ADR 0255 fixed most flaky tests at their causes and left the rest in `docs/backlog.md` "Tests and flaky tests":
the WebKit specs under load, long specs lost when the whole Playwright suite runs beside `cargo test --workspace`,
the desktop shell's `notification_texts_are_rendered` hang, the Exchange categories test, a lost start-up asset of
`nail serve`, the failed-operations count and WebKit's "Check for new mail". The R9 / R10 runs added
`send.spec.ts` (Sent copy), `vault-recovery.spec.ts:42`, `desktop-health.spec.ts:42` and more WebKit load
failures (`mail-links`, `p3-card-height`, `remote-content`, `app-chrome`). The method stays ADR 0255's: reproduce
under parallel load, read the trace or output, fix the cause, never retry, skip or bump a timeout blindly; prove
each fix with ten runs in a row under load.

## Decision

### A load tool (`scripts/stress.mjs`)

The R8 load was `cargo test --workspace` in a second target directory, which needs many gigabytes of disk. The
load is now made by `node scripts/stress.mjs`: it runs a test command in `--copies` parallel copies for
`--rounds` rounds beside `--load-cpus` busy threads and, with `--load-disk`, a thread that writes and syncs a file
over and over. A copy past `--timeout-s` is killed with its children and counted as hung, so a deadlock shows as
one. Pure parts (options, verdicts, summary) are in `scripts/lib/stress.mjs` with tests. Usage:
`docs/dev-setup.md` "Flaky tests and time budgets".

### Causes and fixes

1. **WebKit runs the same steps about three times slower (test budget).** Measured on the four WebKit specs, three
   repeats each at the default workers and without other load: Chromium took 8–12 s per test, WebKit 19–30 s (page
   creation, navigation and every click cost two to three times as much), so WebKit tests ran into the 30 s budget
   even without load, and under load most of them did (26 of 60 beside 16 busy cores). The `webkit` project now
   has three times the test and `expect` budgets (`WEBKIT_SLOWDOWN` in `e2e/support/budget.ts`), the same margin
   Chromium has over its own work; the per-test WebKit `test.slow` in `mail-links.spec.ts` (which did not take
   effect) is gone. This closes the WebKit rows (`mail-links` 214 / 306, `p3-card-height` 285, `remote-content`
   90, `app-chrome` 93 / 343, "Check for new mail").
2. **Setup with its own deadline ate the test's budget (test).** Starting a `nail serve` took 1 s alone and 7 s on
   a busy machine, inside the 30 s of the test that started it; `vault-recovery` starts three. `withOwnBudget`
   (`e2e/support/budget.ts`) runs such work with its own deadline: the test's timeout grows by the deadline while
   it runs and keeps only the time it took; past the deadline it fails with "… took longer than …". It wraps
   `startNail` (the server's 30 s start deadline), `desktopPerTest` (the desktop start deadline).
3. **Sweeps ran out of a fixed total (test).** The window sweep `a11y-windows` spent 203 s of its 300 s in 699 axe
   `evaluate` calls under the full suite beside 16 busy cores and timed out; `a11y.spec.ts`'s theme sweep and
   `p1-views`' size sweeps did the same. Each axe scan (`axeViolations`) and each size of a responsive sweep
   (`checkResponsive`) now has its own budget with `SWEEP_STEP_DEADLINE` (60 s; the longest scan step seen was
   5 s), so a sweep's budget grows with its steps and a stuck step still fails.
4. **Connecting during the crash (test, `desktop-health.spec.ts:42`).** Right after `Page.crash` the test
   connected over CDP once. While the crashed target was still listed, the connection failed ("Target crashed",
   reported without a stack) or found only the dead page and waited 60 s for rows that never came (2 of 10 beside
   20 busy cores; once more in a full run, where a look at the dead page never returned). The test now connects
   afresh until a page lists messages (`connectToMail`): a connection the dying target refuses, or a page that
   does not answer a look within 5 s, counts as "not yet".
5. **A pop-out's OS window takes seconds (test, `desktop-m5c.spec.ts`).** The in-page composer leaves once
   `PopOutWindow` answered, after the shell opened a new WebView2 window; the spec waited 5 s for that while its
   other pop-out waits had 30 s. One `POP_OUT_TIMEOUT` now covers every wait for a pop-out window. The resize
   test checked the composer's size at once after the main window grew and found the smaller size (2 of 20
   beside 20 busy cores); it now waits for the page's whole new size and then for the composer to follow.
6. **A hover before the frame was ready (test, `mail-links.spec.ts:306`, Chromium once).** The remote UI test
   hovered a link 0.1 s after the frame's text appeared; the link status never showed. The reader takes link
   reports only from the frame window it measured, and a lost hover is not sent again while the pointer rests.
   The specs now wait for the frame to be measured first (`expectFrameMeasured`, shared with `p1-mail` and
   `p3-card-height`).

### Not fixed or not reproduced

- **`notification_texts_are_rendered` (app/src-tauri):** reproduced, about once in 500 runs with 32 copies beside
  24 busy cores. Instrumented runs showed the test body finishing and the service dropped; the hang is in removing
  the test's temporary data directory: a directory enumeration right after its last entry was deleted waits in the
  kernel (thread state Executive, no CPU) for more than ten minutes. A plain program that creates and removes
  similar trees under the same load did not hang in 9 600 removals. Finding out what holds the directory needs a
  kernel stack of a hung copy; the row stays in the backlog with these findings.
- **Exchange `categories_automatic_replies_and_rooms`:** 160 runs of the whole binary, 16 copies beside 16 busy
  cores (each run 70–90 s instead of 16 s), all passed. Once another test of a copy failed because the OS had no
  socket buffers left (`WSAENOBUFS` binding a mock server).
- **Lost start-up asset, `r4-status-failures:86`, the `a11y-windows` connection-log step, `send.spec.ts`:** not
  reproduced (three full suites beside 8 and 16 busy cores; 20 runs of `r4-status-failures`, `send.spec.ts`,
  `vault-recovery` and `desktop-health` beside 8 and 20 busy cores). Sockets in TIME_WAIT stayed below 1 200 during
  the full suites, so the lost asset is not ephemeral-port exhaustion.

### Fixed during integration

- **`nail-store` `queue::a_cancelled_pass_puts_the_op_back`** (seen once under load): a product race. A replay
  pass claims its operations on the blocking pool; a pass dropped while that claim ran had no guard yet, so the
  claimed operation stayed `in_flight` until the next start. The guard (`ClaimGuard`) now exists before the claim
  and shares a slot with it: the claim holds the slot's lock while it claims and claims nothing once the guard is
  dropped, and the drop puts back what was claimed. Regression test
  `a_pass_cancelled_during_its_claim_leaves_nothing_in_flight` (drops a pass at 50 points, 200 rounds) failed 3 of 3
  runs before the fix and passes after it.
- **`nail-mcp` `writes::sending_waits_for_the_users_approval_in_nail`** (seen once under load): the broker stores
  a confirmation and emits `ConfirmationRequested` right after, so the test could see the row before the event; it
  now waits for the event.

## Consequences

The suite's budgets have one home (`e2e/support/budget.ts`); new setup with a deadline of its own and new sweep
steps go through `withOwnBudget` instead of a larger `test.setTimeout`. Proof: the full Playwright suite passed
beside 16 busy cores and a disk writer; the WebKit project passed 200 of 200 (ten repeats) beside 8 busy cores;
the fixed Chromium specs passed ten repeats each beside 8 busy cores (see the R11 report).
