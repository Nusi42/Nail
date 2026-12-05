import { expect, test, type Locator, type Page } from "@playwright/test";
import type { Weekday } from "../../ui/src/api/generated";
import { openCalendar } from "../support/calendar";
import { deliverFromGrace, FROM_GRACE_SUBJECT, waitUntilWorkWatches } from "../support/mailArrival";
import { nailPerTest } from "../support/nail";
import { paletteShortcuts } from "../support/palette";
import { ALL_WEEKDAYS, openContactCard, recentMailButton, setWorkDays } from "../support/pim";
import {
  DEMO_MULTI_CONVERSATIONS,
  openMail,
  openPalette,
  runFromPalette,
  windowById,
} from "../support/views";
import { slowAnswers } from "../support/slowCore";
import { unsavedPrompt } from "../support/windowTour";

/**
 * Wave R13 (ADR 0277), the small visible fixes of the UI, against `nail
 * serve --seed demo-multi`:
 *
 * - the free-time view lists the work days of the calendar preferences, not
 *   the weekdays of the UI language;
 * - recent mail on an open contact card follows new mail;
 * - the command palette tells the list's "Select all" from a text field's;
 * - closing the contact groups window asks about a typed "New group" name.
 *
 * The review fixes: free-time paging follows on from the shown days whatever
 * the work days; the palette shows no Win+ key off macOS; the groups close
 * question names a typed new group when a group has unsaved edits too.
 */

const server = nailPerTest({ seed: "demo-multi" });

const openApp = (page: Page) => openMail(page, server.url, { rows: DEMO_MULTI_CONVERSATIONS });

const WEEK = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/** Sets the calendar's work days to `workDays` and opens the free-time view. */
async function freeTimeWith(page: Page, workDays: readonly Weekday[]): Promise<Locator> {
  await openApp(page);
  await setWorkDays(server, workDays);
  const calendar = await openCalendar(page);
  await calendar.getByRole("button", { name: "Free time", exact: true }).click();
  return calendar;
}

/** The weekday names of the free-time days on screen. */
async function shownWeekdays(calendar: Locator): Promise<string[]> {
  const listed = calendar.locator('[data-part="calendar.free-time.day"]');
  await expect(listed.first()).toBeVisible({ timeout: 15_000 });
  const labels = await listed.evaluateAll((els) => els.map((el) => el.getAttribute("aria-label")));
  return labels.map((label) => (label ?? "").split(",")[0] ?? "");
}

test("the free-time view lists the work days of the calendar settings", async ({ page }) => {
  // Work days Saturday and Sunday only: the locale's weekend.
  const calendar = await freeTimeWith(page, ["sat", "sun"]);
  const shown = await shownWeekdays(calendar);
  expect(shown.length).toBeGreaterThan(0);
  for (const day of shown) expect(["Saturday", "Sunday"]).toContain(day);
});

test("free-time pages follow on from the shown days with seven work days", async ({ page }) => {
  const calendar = await freeTimeWith(page, ALL_WEEKDAYS);
  const first = await shownWeekdays(calendar);
  expect(first.length).toBeGreaterThan(0);
  const heading = calendar.locator('[data-part="calendar.title"]');
  const firstTitle = (await heading.textContent()) ?? "";
  await calendar.getByRole("button", { name: "Next", exact: true }).click();
  await expect(heading).not.toHaveText(firstTitle);
  // Seven work days: the next page starts the day after the last shown one.
  const second = await shownWeekdays(calendar);
  expect(second[0]).toBe(WEEK[(WEEK.indexOf(first.at(-1) ?? "") + 1) % 7]);
  // Back again shows the first page.
  await calendar.getByRole("button", { name: "Previous", exact: true }).click();
  await expect(heading).toHaveText(firstTitle);
  expect(await shownWeekdays(calendar)).toEqual(first);
});

test("recent mail on an open contact card follows new mail", async ({ page }) => {
  await openApp(page);
  // R15: mail delivered during Work's first sync pass waited for all of it;
  // deliver once Work follows its inbox.
  await waitUntilWorkWatches(page, server);
  const { card } = await openContactCard(page, "Grace Hopper");
  const fresh = recentMailButton(card, FROM_GRACE_SUBJECT);
  await expect(fresh).toHaveCount(0);
  // New mail from her arrives while the card stays open.
  await deliverFromGrace(server);
  await expect(fresh).toBeVisible({ timeout: 30_000 });
});

test("the command palette names the two Select all commands apart", async ({ page }) => {
  await openApp(page);
  // The list's command runs from the palette under its own name.
  await runFromPalette(page, "select all in list", "Select all in list");
  await expect(page.getByText(/^All \d+ selected$/).first()).toBeVisible();
  // Both commands are listed, each under a name of its own.
  const palette = await openPalette(page, "select all");
  const rows = palette.getByRole("option").filter({ hasText: /^Select all/ });
  await expect(rows.filter({ hasText: /^Select all in list/ })).toHaveCount(1);
  await expect(rows.filter({ hasNotText: /^Select all in list/ })).toHaveCount(1);
});

test("the palette shows no Win+ key off macOS", async ({ page }) => {
  test.skip(process.platform === "darwin", "macOS keeps the Cmd key");
  await openApp(page);
  const keys = await paletteShortcuts(page, "select all in list", "Select all in list");
  await expect(keys).toHaveText(["Ctrl+A"]);
});

/** Opens the contact groups window with `typed` in its New group name. */
async function groupsWithNewName(page: Page, typed: string) {
  await openApp(page);
  await runFromPalette(page, "contact groups", "Contact groups");
  const groups = windowById(page, "pim-contact-groups");
  const newGroup = groups.locator('[data-part="pim.groups.new"]');
  const name = newGroup.getByLabel("Group name");
  await name.fill(typed);
  return { groups, newGroup, name };
}

test("closing the contact groups window asks about a typed New group name", async ({ page }) => {
  const { groups, name } = await groupsWithNewName(page, "Choir");

  // Escape keeps the window and asks; Cancel keeps the typed name.
  await page.keyboard.press("Escape");
  const prompt = unsavedPrompt(page);
  await expect(prompt).toContainText("Save changes to “Choir”?");
  await prompt.getByRole("button", { name: "Cancel" }).click();
  await expect(name).toHaveValue("Choir");

  // The prompt's Create group creates it, then the window closes.
  await page.keyboard.press("Escape");
  await unsavedPrompt(page).getByRole("button", { name: "Create group" }).click();
  await expect(groups).toBeHidden();
  await runFromPalette(page, "contact groups", "Contact groups");
  await expect(groups.getByRole("button", { name: /^Choir/ })).toBeVisible();
});

test("the groups close question names a typed new group too", async ({ page }) => {
  // The core answers Create group late, as on a busy machine (R15): the
  // steps below must wait for the created group's editor.
  await slowAnswers(page, "CreateContactGroup", 1500);
  const { groups, newGroup, name } = await groupsWithNewName(page, "Choir");
  // A group with unsaved edits, then a typed new group. The created group's
  // editor is its own form: until the core answered, the first "Group name"
  // field was the New group field, still holding "Choir", and the rename
  // went there (R15, the flake under load).
  await newGroup.getByRole("button", { name: "Create group" }).click();
  const editor = groups
    .getByRole("form", { name: "Edit the group Choir" })
    .getByLabel("Group name");
  await expect(editor).toHaveValue("Choir");
  await expect(name).toHaveValue("");
  await editor.fill("Choir renamed");
  await name.fill("Band");

  await page.keyboard.press("Escape");
  const prompt = unsavedPrompt(page);
  await expect(prompt).toContainText("Save changes to “Choir renamed”?");
  await expect(prompt).toContainText(
    "Save also creates the new group “Band”; Don't save drops it.",
  );
  await prompt.getByRole("button", { name: "Save", exact: true }).click();
  await expect(groups).toBeHidden();
  await runFromPalette(page, "contact groups", "Contact groups");
  await expect(groups.getByRole("button", { name: /^Band/ })).toBeVisible();
  await expect(groups.getByRole("button", { name: /^Choir renamed/ })).toBeVisible();
});
