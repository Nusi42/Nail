import { expect, test, type Page } from "@playwright/test";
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
 */

const server = nailPerTest({ seed: "demo-multi" });

const openApp = (page: Page) => openMail(page, server.url, { rows: DEMO_MULTI_CONVERSATIONS });

const WEEKDAY_NAMES = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday"];

test("the free-time view lists the work days of the calendar settings", async ({ page }) => {
  await openApp(page);
  // Work days Saturday and Sunday only: the locale's weekend.
  const settings = await openSettings(page, "Calendar & contacts");
  const days = settings
    .getByRole("region", { name: "Calendar preferences" })
    .getByRole("group", { name: "Work days" });
  await days.getByRole("checkbox", { name: "Saturday" }).check();
  await days.getByRole("checkbox", { name: "Sunday" }).check();
  for (const name of WEEKDAY_NAMES) await days.getByRole("checkbox", { name }).uncheck();
  await saveSettings(page);

  const calendar = await openCalendar(page);
  await calendar.getByRole("button", { name: "Free time", exact: true }).click();
  const listed = calendar.locator('[data-part="calendar.free-time.day"]');
  await expect(listed.first()).toBeVisible({ timeout: 15_000 });
  const labels = await listed.evaluateAll((els) => els.map((el) => el.getAttribute("aria-label")));
  expect(labels.length).toBeGreaterThan(0);
  for (const label of labels) expect(label ?? "").toMatch(/^(Saturday|Sunday),/);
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

test("closing the contact groups window asks about a typed New group name", async ({ page }) => {
  await openApp(page);
  await runFromPalette(page, "contact groups", "Contact groups");
  const groups = windowById(page, "pim-contact-groups");
  const name = groups.locator('[data-part="pim.groups.new"]').getByLabel("Group name");
  await name.fill("Choir");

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
