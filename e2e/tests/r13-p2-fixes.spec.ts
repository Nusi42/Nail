import { expect, test, type Locator, type Page } from "@playwright/test";
import { openCalendar } from "../support/calendar";
import { WORK } from "../support/invitations";
import { control, nailPerTest } from "../support/nail";
import { saveSettings } from "../support/settings";
import {
  DEMO_MULTI_CONVERSATIONS,
  openMail,
  openSettings,
  runFromPalette,
  showView,
  windowById,
} from "../support/views";
import { unsavedPrompt } from "../support/windowTour";

/**
 * Wave R13 (ADR 0277), the small visible fixes of the UI, against `nail
 * serve --seed demo-multi`:
 *
 * - the free-time view lists the work days of the calendar settings, not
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

/** Sets the calendar settings' work days to `workDays` and opens the free-time view. */
async function freeTimeWith(page: Page, workDays: readonly string[]): Promise<Locator> {
  await openApp(page);
  const settings = await openSettings(page, "Calendar & contacts");
  const days = settings
    .getByRole("region", { name: "Calendar preferences" })
    .getByRole("group", { name: "Work days" });
  for (const name of WEEK) {
    const box = days.getByRole("checkbox", { name });
    await (workDays.includes(name) ? box.check() : box.uncheck());
  }
  await saveSettings(page);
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
  const calendar = await freeTimeWith(page, ["Saturday", "Sunday"]);
  const shown = await shownWeekdays(calendar);
  expect(shown.length).toBeGreaterThan(0);
  for (const day of shown) expect(["Saturday", "Sunday"]).toContain(day);
});

test("free-time pages follow on from the shown days with seven work days", async ({ page }) => {
  const calendar = await freeTimeWith(page, WEEK);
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
  const view = await showView(page, "Contacts");
  await view
    .getByRole("option", { name: /Grace Hopper/ })
    .first()
    .click();
  const card = page.locator('[data-part="contact-card"]');
  await expect(card.getByRole("heading", { name: "Grace Hopper" })).toBeVisible();
  const fresh = card.getByRole("button", { name: /^Open “Fresh compiler notes”/ });
  await expect(fresh).toHaveCount(0);
  // New mail from her arrives while the card stays open.
  await control(server, "imap-deliver", {
    raw: [
      "From: Grace Hopper <grace@navy.example>",
      `To: ${WORK}`,
      "Subject: Fresh compiler notes",
      `Date: ${new Date().toUTCString()}`,
      "Message-ID: <e2e-r13-recent@navy.example>",
      "",
      "The newest notes.",
      "",
    ].join("\r\n"),
  });
  await expect(fresh).toBeVisible({ timeout: 30_000 });
});

test("the command palette names the two Select all commands apart", async ({ page }) => {
  await openApp(page);
  // The list's command runs from the palette under its own name.
  await runFromPalette(page, "select all in list", "Select all in list");
  await expect(page.getByText(/^All \d+ selected$/).first()).toBeVisible();
  // Both commands are listed, each under a name of its own.
  await page.keyboard.press("Control+k");
  const palette = page.getByRole("dialog", { name: "Command palette" });
  await palette.getByRole("combobox").fill("select all");
  const rows = palette.getByRole("option").filter({ hasText: /^Select all/ });
  await expect(rows.filter({ hasText: /^Select all in list/ })).toHaveCount(1);
  await expect(rows.filter({ hasNotText: /^Select all in list/ })).toHaveCount(1);
});

test("the palette shows no Win+ key off macOS", async ({ page }) => {
  test.skip(process.platform === "darwin", "macOS keeps the Cmd key");
  await openApp(page);
  await page.keyboard.press("Control+k");
  const palette = page.getByRole("dialog", { name: "Command palette" });
  await palette.getByRole("combobox").fill("select all in list");
  const row = palette.getByRole("option").filter({ hasText: /^Select all in list/ });
  await expect(row.locator('[data-part="palette.shortcut"]')).toHaveText(["Ctrl+A"]);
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
  const { groups, newGroup, name } = await groupsWithNewName(page, "Choir");
  // A group with unsaved edits, then a typed new group.
  await newGroup.getByRole("button", { name: "Create group" }).click();
  const editor = groups.getByLabel("Group name").first();
  await expect(editor).toHaveValue("Choir");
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
