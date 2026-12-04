/**
 * The calendar preferences and the R7 reading aids every calendar view
 * shares (contract, ADR 0246): working hours and days, the first day of
 * the week, ISO week numbers, the view zones, tasks due in a range, quick
 * create from text, and the drag payload of a task dropped on the time
 * grid. The core owns the preferences (`GetCalendarPreferences`); the
 * views only read them through these hooks, and the settings save them
 * with `saveCalendarPreferences`.
 *
 * Packages use these pieces and do not change them; a needed change goes
 * to the integrator.
 */
import { useQuery, type QueryClient } from "@tanstack/react-query";
import type {
  CalendarId,
  CalendarPreferences,
  FreeTimeHours,
  ParsedEventText,
  Task,
  Weekday,
  WorkHours,
} from "../../api/generated";
import { DEFAULT_CALENDAR_PREFERENCES, MINUTES_PER_DAY } from "../../api/generated";
import { DAY_MS } from "../../state/clock";
import type { NailClient } from "../../api/client";
import { useClient } from "../../state/queries";
import { MINUTES_PER_HOUR } from "./eventLook";
import { pimWrite, type PimWriteContext } from "./queries";
import {
  DEFAULT_VIEW_OPTIONS,
  isKnownZone,
  isWorkingDay,
  localZone,
  wallClockAt,
  type CalendarDate,
  type ViewOptions,
} from "./time";

/** Query keys of the R7 reads (under `pimKeys.all`, so PIM events refetch them). */
export const prefsKeys = {
  preferences: ["pim", "calendar-preferences"] as const,
  tasksDue: (from: string, to: string, lists: readonly string[] | null, tz: string) =>
    ["pim", "tasks-due", from, to, lists, tz] as const,
};

/** The calendar preferences; the defaults while they load or when the core cannot answer. */
export function useCalendarPreferences(): CalendarPreferences {
  const client = useClient();
  const query = useQuery({
    queryKey: prefsKeys.preferences,
    queryFn: async () =>
      (await client.request({ type: "GetCalendarPreferences" }, "CalendarPreferences")).preferences,
  });
  return query.data ?? DEFAULT_CALENDAR_PREFERENCES;
}

/** The calendar preferences a query client holds (outside React: actions); the defaults until loaded. */
export function cachedCalendarPreferences(queryClient: QueryClient): CalendarPreferences {
  return (
    queryClient.getQueryData<CalendarPreferences>(prefsKeys.preferences) ??
    DEFAULT_CALENDAR_PREFERENCES
  );
}

/**
 * The view options of the calendar views for `days` days: the one place
 * they take the preferences' first day of the week and work days, for the
 * main view, the mini month's band and the paging actions alike.
 */
export function calendarViewOptions(prefs: CalendarPreferences, days: number): ViewOptions {
  return {
    ...DEFAULT_VIEW_OPTIONS,
    days,
    weekStart: weekStartOf(prefs),
    workDays: prefs.work_days,
  };
}

/** Saves the calendar preferences (the core checks them and announces the change). */
export async function saveCalendarPreferences(
  ctx: PimWriteContext,
  preferences: CalendarPreferences,
): Promise<CalendarPreferences> {
  return (
    await pimWrite(ctx, { type: "SetCalendarPreferences", preferences }, "CalendarPreferences")
  ).preferences;
}

// ---------------------------------------------------------------------------
// Working time, week start, week numbers

/** Whether working hours are usable: the core's `WorkHours::is_valid` (pinned by `calendar.json`). */
export function workHoursValid(hours: WorkHours): boolean {
  return hours.start_minute < hours.end_minute && hours.end_minute <= MINUTES_PER_DAY;
}

/**
 * The whole hours the working hours cover (`end` exclusive; 9:30–17:15 is
 * 9–18): the default window of the grid's opening scroll, the scheduling
 * grid and Find a time.
 */
export function workHourRange(prefs: CalendarPreferences): { start: number; end: number } {
  const { start_minute, end_minute } = prefs.work_hours;
  return { start: Math.floor(start_minute / 60), end: Math.ceil(end_minute / 60) };
}

/** Whether `day` is a working day. */
export function isWorkDay(prefs: CalendarPreferences, day: CalendarDate): boolean {
  return isWorkingDay(day, prefs.work_days);
}

/**
 * The working hours of `day` in `tz` as instants (epoch ms, `[start, end)`),
 * minute-exact on the wall clock ({@link wallClockAt}) like the core's
 * `within_hours`: the one window Find a time and scheduling suggest slots
 * in; `null` on a day off or with unusable hours.
 */
export function workWindow(
  prefs: CalendarPreferences,
  day: CalendarDate,
  tz: string,
): { start: number; end: number } | null {
  if (!isWorkDay(prefs, day) || !workHoursValid(prefs.work_hours)) return null;
  const { start_minute, end_minute } = prefs.work_hours;
  return {
    start: wallClockAt(day, start_minute, tz).toDate().getTime(),
    end: wallClockAt(day, end_minute, tz).toDate().getTime(),
  };
}

/** Whether the minute of the day `minute` on `day` is working time (a work day, inside the hours). */
export function isWorkingTime(
  prefs: CalendarPreferences,
  day: CalendarDate,
  minute: number,
): boolean {
  const { start_minute, end_minute } = prefs.work_hours;
  return isWorkDay(prefs, day) && minute >= start_minute && minute < end_minute;
}

/**
 * The stretches of `day` outside working time, as `[start, end)` minutes
 * (shading of the time grid): the whole day for a day off, else before and
 * after the working hours.
 */
export function offHours(
  prefs: CalendarPreferences,
  day: CalendarDate,
): readonly (readonly [number, number])[] {
  if (!isWorkDay(prefs, day)) return [[0, MINUTES_PER_DAY]];
  const { start_minute, end_minute } = prefs.work_hours;
  const out: [number, number][] = [];
  if (start_minute > 0) out.push([0, start_minute]);
  if (end_minute < MINUTES_PER_DAY) out.push([end_minute, MINUTES_PER_DAY]);
  return out;
}

/**
 * The ISO 8601 week number of `day` (weeks start on Monday; week 1 holds
 * the year's first Thursday). Week numbers follow ISO whatever the
 * displayed week start is, as calendars in Europe print them.
 */
export function isoWeekNumber(day: CalendarDate): number {
  const date = day.toDate("UTC");
  const weekday = (date.getUTCDay() + 6) % 7;
  // The Thursday of this week decides the year.
  const thursday = new Date(date.getTime() + (3 - weekday) * DAY_MS);
  const firstThursday = new Date(Date.UTC(thursday.getUTCFullYear(), 0, 4));
  const firstWeekday = (firstThursday.getUTCDay() + 6) % 7;
  const weekOne = firstThursday.getTime() - firstWeekday * DAY_MS;
  return 1 + Math.round((thursday.getTime() - 3 * DAY_MS - weekOne) / (7 * DAY_MS));
}

/** The first weekday of the week: the preference, else `null` (the UI locale's). */
export function weekStartOf(prefs: CalendarPreferences): Weekday | null {
  return prefs.week_start;
}

// ---------------------------------------------------------------------------
// View zones

/** The zones a calendar view shows. */
export interface ViewZones {
  /** Events are placed in this zone. */
  zone: string;
  /** A second zone for the time grid's gutter, if any. */
  second: string | null;
}

/**
 * The view zones: a widget's layout option (`time-zone`, `secondary-zone`)
 * wins, then the preferences, then the system's zone. Unknown zones are
 * ignored.
 */
export function viewZonesOf(
  prefs: CalendarPreferences,
  layout: { zone?: string | null; second?: string | null } = {},
): ViewZones {
  const known = (z: string | null | undefined) => (z && isKnownZone(z) ? z : null);
  const zone = known(layout.zone) ?? known(prefs.time_zone) ?? localZone();
  const second = known(layout.second) ?? known(prefs.second_time_zone);
  return { zone, second: second === zone ? null : second };
}

// ---------------------------------------------------------------------------
// Tasks due in a range

/** Tasks due in `range` (open ones), by due; `[]` while loading. */
export function useTasksDue(
  range: { from: string; to: string } | null,
  lists: readonly CalendarId[] | null,
  tz: string,
): Task[] {
  const client = useClient();
  const query = useQuery({
    queryKey: prefsKeys.tasksDue(range?.from ?? "", range?.to ?? "", lists, tz),
    queryFn: async () =>
      (
        await client.request(
          {
            type: "ListTasksDue",
            from: range?.from ?? "",
            to: range?.to ?? "",
            tz,
            calendar_ids: lists ? [...lists] : null,
            include_completed: false,
          },
          "Tasks",
        )
      ).tasks,
    enabled: range !== null,
  });
  return query.data ?? [];
}

/**
 * The drag data type of a task dragged onto the time grid to block time
 * (S12): the sidebar's "Due this week" panel and the task list set it, the
 * time grid accepts it.
 */
export const TASK_DRAG_TYPE = "application/x-nail-task";

/** The payload of [`TASK_DRAG_TYPE`]: the task's id and title (the new event's title). */
export interface TaskDragPayload {
  taskId: string;
  title: string;
}

/** Puts a task on a drag. */
export function setTaskDrag(data: DataTransfer, payload: TaskDragPayload): void {
  data.setData(TASK_DRAG_TYPE, JSON.stringify(payload));
  data.effectAllowed = "copy";
}

/** The task of a drag, `null` when it carries none (or something malformed). */
export function taskOfDrag(data: DataTransfer): TaskDragPayload | null {
  const text = data.getData(TASK_DRAG_TYPE);
  if (!text) return null;
  try {
    const value: unknown = JSON.parse(text);
    if (typeof value !== "object" || value === null) return null;
    const { taskId, title } = value as Record<string, unknown>;
    return typeof taskId === "string" && typeof title === "string" ? { taskId, title } : null;
  } catch {
    return null;
  }
}

// ---------------------------------------------------------------------------
// Quick create from text

/**
 * Reads `text` as an event in `tz` (the core's `ParseEventText`); nothing
 * is saved. `locale` is the UI language (`null` = the core's default).
 */
export async function parseEventText(
  client: NailClient,
  text: string,
  tz: string,
  locale: string | null,
): Promise<ParsedEventText> {
  return (
    await client.request({ type: "ParseEventText", text, tz, now: null, locale }, "EventTextParsed")
  ).parsed;
}

/**
 * The hours free time is searched in (R8, ADR 0251; `FindFreeTime.hours`):
 * the working hours of the preferences — the one rule the views shade —
 * unless the layout gives the free-time view hours of its own
 * (`work-start` / `work-end`, whole hours, `end` exclusive), which then
 * count on the preferences' working days.
 */
export function freeTimeHours(
  prefs: CalendarPreferences,
  layout: { start: number; end: number } | null,
): FreeTimeHours {
  if (layout === null) return { kind: "working-hours" };
  const start = Math.min(23, Math.max(0, layout.start));
  const end = Math.min(24, Math.max(start + 1, layout.end));
  return {
    kind: "custom",
    work_hours: { start_minute: start * MINUTES_PER_HOUR, end_minute: end * MINUTES_PER_HOUR },
    work_days: [...prefs.work_days],
  };
}
