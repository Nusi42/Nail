import { test } from "@playwright/test";

/**
 * Time budgets of the suite (R11 stable tests, ADR 0255).
 *
 * A test's timeout is the budget of the test's own steps. Work with a
 * deadline of its own runs through {@link withOwnBudget} and does not count
 * against it: starting a `nail serve` or a desktop app (setup a busy machine
 * needs 7 s instead of 1 s for), and the steps of a sweep whose length grows
 * with what it covers (an axe scan, one size of a responsive sweep). Such
 * work still fails, at its own deadline, when it hangs.
 */

/** What runs with its own budget and how long it may take. */
export interface OwnBudget {
  /** Named in the error when the deadline passes, e.g. "an axe scan". */
  what: string;
  /** Its deadline. */
  deadlineMs: number;
}

/**
 * Runs `work` with its own budget: the running test's (or hook's) timeout
 * grows by `budget.deadlineMs` while it runs and keeps only the time it
 * took; past the deadline it fails ("… took longer than … ms").
 */
export async function withOwnBudget<T>(budget: OwnBudget, work: () => Promise<T>): Promise<T> {
  const started = Date.now();
  extendTimeout(budget.deadlineMs);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const deadline = new Promise<never>((_, reject) => {
    timer = setTimeout(() => {
      reject(new Error(`${budget.what} took longer than ${String(budget.deadlineMs)} ms`));
    }, budget.deadlineMs);
  });
  try {
    return await Promise.race([work(), deadline]);
  } finally {
    clearTimeout(timer);
    // Give back what the work did not use.
    extendTimeout(Math.min(0, Date.now() - started - budget.deadlineMs));
  }
}

/** Adds `ms` (or takes `-ms`) to the running test's timeout; nothing outside a test or when unlimited. */
function extendTimeout(ms: number): void {
  let info;
  try {
    info = test.info();
  } catch {
    // Not inside a test or hook (a script reusing the helpers): no budget to change.
    return;
  }
  if (info.timeout > 0) info.setTimeout(info.timeout + ms);
}

/**
 * The deadline of one step of a sweep: an axe scan, one size of a
 * responsive sweep. Under the full suite beside 16 busy cores one step took
 * up to 5 s (the longest axe `evaluate` of the window sweep); a step that
 * needs ten times as long is stuck.
 */
export const SWEEP_STEP_DEADLINE = 60_000;

/** The default budget of one test's own steps (Playwright's default, stated once). */
export const TEST_TIMEOUT = 30_000;

/** The default wait of one `expect` (Playwright's default, stated once). */
export const EXPECT_TIMEOUT = 5_000;

/**
 * How much slower Playwright's WebKit runs the same steps than Chromium on
 * this suite's machines. Measured on the four WebKit specs (`mail-links`,
 * `p3-card-height`, `remote-content`, `app-chrome`), three repeats each at
 * the default workers, nothing else running: Chromium took 8–12 s per test,
 * WebKit 19–30 s (page creation, navigation and every click cost two to
 * three times as much), so WebKit's tests ran into the 30 s budget even
 * without other load. WebKit gets the same margin over its work as
 * Chromium has over its own: three times the budgets.
 */
export const WEBKIT_SLOWDOWN = 3;

/**
 * The most tests that run at once. Each brings a browser and mostly its own
 * `nail serve` with mock servers. On a machine with 32 cores the whole suite
 * took 4.9 minutes with 8 workers and 4.0 to 5.4 with 16, where servers now
 * and then needed more than 30 s to start.
 */
export const MAX_WORKERS = 8;
