import { expect, test } from "@playwright/test";
import { startNewEvent, sweepEditorLayout } from "../support/eventEditor";
import { nailPerTest } from "../support/nail";
import { DEMO_MULTI_CONVERSATIONS, openMail } from "../support/views";

/**
 * Wave R14 (ADR 0278): the compact event editor's Options row (Repeat,
 * reminder, calendar, Busy / Free, call link) leaves no select at its
 * intrinsic width beside free room (`undersized-control`) at any window
 * width; R13 saw it on the Busy / Free select at about 568–584 px, so that
 * range is walked every 2 px.
 */

const server = nailPerTest({ seed: "demo-multi" });

test("the compact editor's Options row has no undersized select at any width", async ({ page }) => {
  await openMail(page, server.url, { rows: DEMO_MULTI_CONVERSATIONS });
  const { editor } = await startNewEvent(page, "Options row");
  await expect(editor.getByRole("combobox", { name: "Show me as" })).toBeVisible();
  const failing = await sweepEditorLayout(
    page,
    (issue) => issue.element.includes("pim.compact.chips"),
    (width) => (width >= 540 && width <= 620 ? 2 : 8),
  );
  expect(failing, failing.join("\n\n")).toEqual([]);
});
