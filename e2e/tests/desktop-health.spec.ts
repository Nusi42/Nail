import { chromium, expect, test, type Browser, type Page } from "@playwright/test";
import { desktopPerTest, desktopTests, shellControl } from "../support/desktop";
import { messageRows } from "../support/views";
import { defined } from "../support/defined";
import { UI_LOG_TARGET } from "../../ui/src/api/generated/constants";

/**
 * The desktop app keeps its window alive (ADR 0207): when WebView2's
 * render process of the main window dies, the shell logs it and reloads
 * the page, which comes back showing the mail; the page's own start
 * reports reach the core's app.log.
 *
 * Needs Windows with the WebView2 runtime and `npm run build:desktop`. In
 * CI it runs only with `NAIL_E2E_DESKTOP=1`; locally it always runs.
 */

desktopTests();

const launchApp = desktopPerTest();

interface Health {
  reloads: number;
  gave_up: boolean;
}

/** The page's lines of the app log (`GetAppLog` through Tauri IPC). */
async function pageLogLines(page: Page): Promise<string[]> {
  const answer = (await page.evaluate(async () => {
    const internals = (
      window as unknown as {
        __TAURI_INTERNALS__: { invoke(cmd: string, args: unknown): Promise<unknown> };
      }
    ).__TAURI_INTERNALS__;
    return internals.invoke("nail_call", { request: { type: "GetAppLog" } });
  })) as { log?: { lines: string[] } };
  return (answer.log?.lines ?? []).filter((line) => line.includes(UI_LOG_TARGET));
}

/** How many page starts the lines name. */
const starts = (lines: string[]) => lines.filter((line) => line.includes("page started")).length;

/** A connection to the app and its page that shows the mail. */
interface Connected {
  browser: Browser;
  page: Page;
}

/** How long one connection attempt may take (the poll then tries again). */
const CONNECT_MS = 15_000;

/** How long one look at a page may take before it counts as not there yet. */
const PROBE_MS = 5_000;

/** How Playwright reports a target that crashed or closed while it attached. */
const GONE_TARGET =
  /Target crashed|Target page, context or browser has been closed|Page crashed|Timeout \d+ms exceeded/;

/**
 * Connects to the app and answers its page that lists messages, or `null`
 * (the connection closed again) while no such page is there yet or the
 * crashed target makes the connection fail.
 */
async function connectToMail(cdpUrl: string): Promise<Connected | null> {
  let browser: Browser;
  try {
    browser = await chromium.connectOverCDP(cdpUrl, { timeout: CONNECT_MS });
  } catch (error) {
    if (error instanceof Error && GONE_TARGET.test(error.message)) return null;
    throw error;
  }
  for (const page of browser.contexts().flatMap((c) => c.pages())) {
    // The crashed target may never get a context to evaluate in: a page that
    // does not answer within PROBE_MS counts as not there yet.
    const rows = await Promise.race([
      page
        .evaluate(() => document.querySelectorAll('[data-part="message-list.row"]').length)
        .catch(() => 0),
      new Promise<number>((resolve) => {
        setTimeout(() => {
          resolve(0);
        }, PROBE_MS);
      }),
    ]);
    if (rows > 0) return { browser, page };
  }
  await browser.close().catch(() => undefined);
  return null;
}

test("a crashed page is logged and reloaded", async () => {
  // The page's reports are info lines.
  const { app, page } = await launchApp({ env: { NAIL_LOG: `warn,${UI_LOG_TARGET}=info` } });
  await expect(messageRows(page).first()).toBeVisible({ timeout: 60_000 });
  await expect.poll(async () => starts(await pageLogLines(page))).toBeGreaterThanOrEqual(1);

  // Kill the main window's render process, as a crash or the OS would.
  // Playwright gives up on a crashed page: a new connection finds the
  // reloaded one.
  const cdp = await page.context().newCDPSession(page);
  void cdp.send("Page.crash").catch(() => undefined);
  await page.waitForEvent("crash").catch(() => undefined);

  // A new connection whose page shows the mail again. Until the shell has
  // reloaded the window, the crashed target is still listed: connecting
  // then fails ("Target crashed") or finds only the dead page, so each
  // attempt connects afresh (R11: connecting once right after the crash
  // failed now and then on a busy machine).
  let found: Connected | null = null;
  await expect
    .poll(async () => (found = await connectToMail(app.cdpUrl)) !== null, { timeout: 60_000 })
    .toBe(true);
  const { browser, page: reloaded } = defined<Connected>(found, "the reloaded page");
  try {
    const health = (await shellControl(reloaded, "webview-health")) as Record<string, Health>;
    expect(health.main).toEqual({ reloads: 1, gave_up: false });
    // The reloaded page reported its start again.
    await expect.poll(async () => starts(await pageLogLines(reloaded))).toBeGreaterThanOrEqual(2);
  } finally {
    await browser.close().catch(() => undefined);
  }
});
