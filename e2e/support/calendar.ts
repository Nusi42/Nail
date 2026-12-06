/**
 * The calendar in end-to-end tests (wave Q2, DRY): the view, its event
 * chips and iCalendar times for events the mock servers serve.
 */
import { expect, type Locator, type Page } from "@playwright/test";
import { showView, toolbarAction, viewRegion } from "./views";

/** Shows the calendar view (in its agenda with `agenda`); answers the view. */
export async function openCalendar(
  page: Page,
  options: { agenda?: boolean } = {},
): Promise<Locator> {
  await showView(page, "Calendar");
  const calendar = viewRegion(page, "Calendar");
  await expect(calendar).toBeVisible();
  if (options.agenda === true) {
    await calendar.getByRole("button", { name: "Agenda", exact: true }).click();
  }
  return calendar;
}

/** Syncs every source (and Exchange account) from the calendar's toolbar. */
export async function syncCalendars(page: Page): Promise<void> {
  await toolbarAction(
    page,
    page.getByRole("toolbar", { name: "Calendar actions" }),
    "Sync calendars and contacts",
  );
}

/** An event chip in the calendar views, by the start of its label. */
export const eventChip = (scope: Locator, title: string) =>
  scope.getByRole("button", { name: new RegExp(`^${title},`) }).first();

/**
 * Today + `days` at `hour`:`minute`, as an iCalendar UTC time. With `day`
 * "utc" (the default) the day and time are UTC; with "local" they are the
 * test machine's local day and wall-clock time, which a page in the
 * machine's time zone shows on that day in any zone (shortly after local
 * midnight the UTC date can still be yesterday's, and west of UTC an early
 * UTC hour falls on the previous local day).
 */
export function icalTime(
  days: number,
  hour: number,
  minute = 0,
  day: "utc" | "local" = "utc",
): string {
  const now = new Date();
  const d =
    day === "local"
      ? new Date(now.getFullYear(), now.getMonth(), now.getDate() + days, hour, minute)
      : new Date(
          Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() + days, hour, minute),
        );
  return d
    .toISOString()
    .replace(/[-:]/g, "")
    .replace(/\.\d{3}/, "");
}

/**
 * A one-event iCalendar object as another client writes it (`start` /
 * `end` from {@link icalTime}; `extra` lines go inside the VEVENT).
 */
export function icsEvent(
  uid: string,
  title: string,
  start: string,
  end: string,
  extra: readonly string[] = [],
): string {
  return [
    "BEGIN:VCALENDAR",
    "VERSION:2.0",
    "PRODID:-//Another client//EN",
    "BEGIN:VEVENT",
    `UID:${uid}`,
    "DTSTAMP:20260101T000000Z",
    `DTSTART:${start}`,
    `DTEND:${end}`,
    `SUMMARY:${title}`,
    ...extra,
    "END:VEVENT",
    "END:VCALENDAR",
    "",
  ].join("\r\n");
}
