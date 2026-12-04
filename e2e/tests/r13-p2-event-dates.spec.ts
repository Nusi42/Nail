import { expect, test, type Locator, type Page } from "@playwright/test";
import { startNewEvent } from "../support/eventEditor";
import { nailPerTest } from "../support/nail";
import {
  formatIssues,
  layoutIssues,
  resizeWindow,
  STANDARD_SIZES,
  type Size,
} from "../support/responsive";
import { DEMO_MULTI_CONVERSATIONS, nextFrames, openMail, windowSelector } from "../support/views";

/**
 * Wave R13 (ADR 0277): the compact event editor's date line leaves no gap
 * beside the time-zone select, for a short date ("Tue, Dec 1, 2026") and a
 * long one ("Wed, Sep 30, 2026"), at the standard sizes, at the window's
 * smallest size and at every 16 px of window width up to 1200 px (the
 * responsive check's `undersized-control`).
 */

const server = nailPerTest({ seed: "demo-multi" });

/** A short and a long day as the editor writes them. */
const DAYS = [
  { day: "2026-12-01", text: "Tue, Dec 1, 2026" },
  { day: "2026-09-30", text: "Wed, Sep 30, 2026" },
] as const;

/** Picks `day` (`YYYY-MM-DD`) as the start through the editor's date popup. */
async function pickStartDay(editor: Locator, day: string): Promise<void> {
  await editor.getByRole("button", { name: /^Start, date: / }).click();
  const popup = editor.getByRole("dialog", { name: "Choose the date for Start" });
  const grid = popup.getByRole("grid");
  for (let step = 0; step < 24; step++) {
    if ((await grid.locator(`[data-day="${day}"]`).count()) > 0) break;
    // A day in the middle of the grid lies in the month shown.
    const shown = (await grid.locator("[data-day]").nth(15).getAttribute("data-day")) ?? "";
    const later = day.slice(0, 7) > shown.slice(0, 7);
    await popup.getByRole("button", { name: later ? "Next month" : "Previous month" }).click();
  }
  await grid.locator(`[data-day="${day}"]`).click();
  await expect(popup).toBeHidden();
}

/** The issues of the editor's date line ("When", `pim.compact.when`) in the editor window. */
async function dateLineIssues(page: Page, scope: string) {
  await nextFrames(page);
  return (await layoutIssues(page, { scope })).filter((issue) =>
    issue.element.includes("pim.compact.when"),
  );
}

for (const { day, text } of DAYS) {
  test(`the compact editor's date line has no gap for ${text}`, async ({ page }) => {
    await openMail(page, server.url, { rows: DEMO_MULTI_CONVERSATIONS });
    const { editor } = await startNewEvent(page, "Date line");
    await pickStartDay(editor, day);
    await expect(editor.getByRole("button", { name: /^Start, date: / })).toHaveText(text);
    const frame = page.locator('[data-part="window"][data-window^="pim-event-editor"]').last();
    const scope = windowSelector((await frame.getAttribute("data-window")) ?? "");
    const failing: string[] = [];
    const check = async (label: string) => {
      const issues = await dateLineIssues(page, scope);
      if (issues.length > 0) failing.push(`${label}:\n${formatIssues(issues)}`);
    };
    for (const size of STANDARD_SIZES) {
      await page.setViewportSize(size);
      await check(`${String(size.width)}×${String(size.height)}`);
    }
    const min: Size = await resizeWindow(page, frame, { width: 1, height: 1 });
    await check(`min-size ${String(min.width)}×${String(min.height)}`);
    // The line wraps differently at each width: walk them.
    await page.setViewportSize({ width: 1600, height: 1000 });
    for (let width = min.width; width <= 1200; width += 16) {
      const got = await resizeWindow(page, frame, { width, height: 700 });
      await check(`window ${String(got.width)}×${String(got.height)}`);
    }
    expect(failing, failing.join("\n\n")).toEqual([]);
  });
}
