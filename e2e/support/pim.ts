/**
 * Contacts and calendar preferences in end-to-end tests (R14, DRY): open a
 * contact's card from the Contacts view, and set the calendar's work days
 * (and hours) through the core, as Settings → Calendar & contacts saves
 * them.
 */
import { expect, type Locator, type Page } from "@playwright/test";
import type { CalendarPreferences, Weekday, WorkHours } from "../../ui/src/api/generated";
import { WEEKDAY_VALUES } from "../../ui/src/api/generated/constants";
import type { NailServer } from "./nail";
import { rpcOk } from "./remote";
import { showView } from "./views";

/**
 * Shows the Contacts view and opens the card of the contact whose row names
 * `name` (the first, when several do); the view, the row and the card,
 * once the card shows the contact.
 */
export async function openContactCard(
  page: Page,
  name: string,
): Promise<{ contacts: Locator; row: Locator; card: Locator }> {
  const contacts = await showView(page, "Contacts");
  const row = contacts.getByRole("option", { name: new RegExp(name) }).first();
  await row.click();
  const card = page.locator('[data-part="contact-card"]');
  await expect(card.getByRole("heading", { name })).toBeVisible();
  return { contacts, row, card };
}

/** The button of a message in an open contact card's recent mail, by its subject. */
export const recentMailButton = (card: Locator, subject: string) =>
  card.getByRole("button", { name: new RegExp(`^Open “${subject}”`) });

/** Every day of the week, Monday first (the core's list). */
export const ALL_WEEKDAYS: readonly Weekday[] = WEEKDAY_VALUES;

/**
 * Sets the calendar's work days (and, when given, its work hours) in the
 * core's calendar preferences, keeping the other preferences; views opened
 * afterwards follow them.
 */
export async function setWorkDays(
  server: NailServer,
  workDays: readonly Weekday[],
  workHours?: WorkHours,
): Promise<void> {
  const answer = await rpcOk(server, { type: "GetCalendarPreferences" }, "CalendarPreferences");
  const preferences = answer.preferences as CalendarPreferences;
  await rpcOk(
    server,
    {
      type: "SetCalendarPreferences",
      preferences: {
        ...preferences,
        work_days: [...workDays],
        ...(workHours === undefined ? {} : { work_hours: workHours }),
      },
    },
    "CalendarPreferences",
  );
}
