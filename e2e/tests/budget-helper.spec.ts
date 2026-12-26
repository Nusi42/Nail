import { expect, test } from "@playwright/test";
import { withOwnBudget } from "../support/budget";

/**
 * Self-test of the suite's time budgets (`e2e/support/budget.ts`): work
 * with its own budget adds only the time it took to the test's timeout,
 * and fails at its own deadline.
 */

/** A timer may fire a little early by the clock that measures it (199 ms of 200). */
const TIMER_SLACK = 20;

const pause = (ms: number) =>
  new Promise<void>((resolve) => {
    setTimeout(resolve, ms);
  });

test("work with its own budget adds the time it took to the test's timeout", async () => {
  const before = test.info().timeout;
  let during = 0;
  const answer = await withOwnBudget({ what: "a pause", deadlineMs: 5_000 }, async () => {
    during = test.info().timeout;
    await pause(200);
    return 42;
  });
  expect(answer).toBe(42);
  // While it runs, the test may take the whole deadline longer.
  expect(during).toBe(before + 5_000);
  // Afterwards only what it took is added.
  const added = test.info().timeout - before;
  expect(added).toBeGreaterThanOrEqual(200 - TIMER_SLACK);
  expect(added).toBeLessThan(5_000);
});

test("work past its deadline fails and gives the time back", async () => {
  const before = test.info().timeout;
  await expect(
    withOwnBudget({ what: "a stuck step", deadlineMs: 300 }, () => pause(5_000)),
  ).rejects.toThrow("a stuck step took longer than 300 ms");
  const added = test.info().timeout - before;
  // The deadline's time, not the stuck work's.
  expect(added).toBeGreaterThanOrEqual(300 - TIMER_SLACK);
  expect(added).toBeLessThan(5_000);
});

test("a failing step keeps its error", async () => {
  await expect(
    withOwnBudget({ what: "a step", deadlineMs: 1_000 }, () => Promise.reject(new Error("broken"))),
  ).rejects.toThrow("broken");
});
