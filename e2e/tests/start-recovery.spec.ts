import { expect, test } from "@playwright/test";
import { messageRows } from "../support/views";

/**
 * A start-up script that got lost (`ui/public/start.js`): the browser never
 * asks again for a module whose request failed, so the page loads again.
 * Against the shared `nail serve --seed demo`.
 */

/** One of the app's own modules the page loads at start. */
const START_MODULE = "**/assets/app-*.js";

/** Reloads `start.js` allows, plus the first load. */
const MAX_LOADS = 4;

test("a start-up script lost once: the page loads again and the app starts", async ({ page }) => {
  let lost = 0;
  await page.route(START_MODULE, async (route) => {
    if (lost > 0) return route.continue();
    lost += 1;
    return route.abort("connectionfailed");
  });
  await page.goto("/");
  await expect(messageRows(page).first()).toBeVisible({ timeout: 15_000 });
  expect(lost).toBe(1);
  // The next loss counts from the start again.
  expect(await page.evaluate(() => sessionStorage.getItem("nail-start-reloads"))).toBeNull();
});

test("a start-up script that stays lost: the page stops loading again", async ({ page }) => {
  let loads = 0;
  page.on("request", (request) => {
    if (request.isNavigationRequest()) loads += 1;
  });
  await page.route(START_MODULE, (route) => route.abort("connectionfailed"));
  await page.goto("/");
  await expect.poll(() => loads, { timeout: 15_000 }).toBe(MAX_LOADS);
  // Longer than the wait before a reload.
  await page.waitForTimeout(1_500);
  expect(loads).toBe(MAX_LOADS);
});
