/**
 * The event editor in end-to-end tests (R7, DRY): a new event from the
 * calendar's agenda with its title typed in, and a sweep of the compact
 * editor's layout over window widths (R13, R14).
 */
import type { Locator, Page } from "@playwright/test";
import { SWEEP_STEP_DEADLINE, withOwnBudget } from "./budget";
import { openCalendar } from "./calendar";
import {
  formatIssues,
  layoutIssues,
  resizeWindow,
  STANDARD_SIZES,
  type ResponsiveIssue,
  type Size,
} from "./responsive";
import { nextFrames, windowSelector } from "./views";

/** Shows the agenda, opens "New event" and types `title`; the calendar and the editor. */
export async function startNewEvent(
  page: Page,
  title: string,
): Promise<{ calendar: Locator; editor: Locator }> {
  const calendar = await openCalendar(page, { agenda: true });
  // The calendar's own button; an empty agenda offers one more.
  await calendar.locator('[data-field="calendar-new-event"]').click();
  const editor = page.getByRole("dialog", { name: "Event", exact: true });
  await editor.getByLabel("Title", { exact: true }).fill(title);
  return { calendar, editor };
}

/** The widest window the sweep walks to (px). */
const SWEEP_MAX_WIDTH = 1200;

/**
 * The open event editor's layout issues that `relevant` keeps, at the
 * standard sizes, at the window's smallest size and at each window width
 * from there up to 1200 px (`step(width)` px apart; responsive bugs that
 * depend on the width hide between fixed sizes). One text per failing size.
 */
export async function sweepEditorLayout(
  page: Page,
  relevant: (issue: ResponsiveIssue) => boolean,
  step: (width: number) => number = () => 16,
): Promise<string[]> {
  const frame = page.locator('[data-part="window"][data-window^="pim-event-editor"]').last();
  const scope = windowSelector((await frame.getAttribute("data-window")) ?? "");
  const failing: string[] = [];
  const check = async (label: string) => {
    await nextFrames(page);
    const issues = (await layoutIssues(page, { scope })).filter(relevant);
    if (issues.length > 0) failing.push(`${label}:\n${formatIssues(issues)}`);
  };
  for (const size of STANDARD_SIZES) {
    await sweepStep(async () => {
      await page.setViewportSize(size);
      await check(`${String(size.width)}×${String(size.height)}`);
    });
  }
  const min: Size = await sweepStep(async () => {
    const got = await resizeWindow(page, frame, { width: 1, height: 1 });
    await check(`min-size ${String(got.width)}×${String(got.height)}`);
    return got;
  });
  // The editor wraps differently at each width: walk them.
  await page.setViewportSize({ width: 1600, height: 1000 });
  for (let width = min.width; width <= SWEEP_MAX_WIDTH; width += step(width)) {
    await sweepStep(async () => {
      const got = await resizeWindow(page, frame, { width, height: 700 });
      await check(`window ${String(got.width)}×${String(got.height)}`);
    });
  }
  return failing;
}

/** One size of the sweep, with its own budget (a sweep step, ADR 0255). */
function sweepStep<T>(work: () => Promise<T>): Promise<T> {
  return withOwnBudget(
    { what: "one size of the event editor sweep", deadlineMs: SWEEP_STEP_DEADLINE },
    work,
  );
}
