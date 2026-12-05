/**
 * The event editor (dialog `pim-event-editor`): title, calendar, all-day,
 * start / end with the locale-following date / time picker, the time zone
 * (or "floating"), a different zone for the end, a secondary zone shown
 * next to the times, location, conferencing links, description, the
 * recurrence editor, attendees (with suggestions from the address books),
 * alarms, status / busy / visibility.
 *
 * Editing one occurrence of a recurring event asks what to change: "this
 * occurrence", "this and following" (the core splits the series) or "all
 * occurrences" (moving the times moves the whole series by the same
 * amount). Deleting uses the same choice.
 *
 * R6 (ADR 0239): the shared footer, pinned at the bottom of the window —
 * `Delete…` at the start (it asks first, `./Confirm.tsx`), Save and Cancel
 * by role; ×, Esc and Cancel with unsaved changes ask with the shared
 * prompt (Save / Don't save / Cancel). Ctrl+Enter in the description saves.
 *
 * R7 (S3, ADR 0246): a compact layout — the title as a large field; one
 * row with the start day and time, the end time (its day only when it
 * differs), the length and the time zone; chips for Repeat, Reminder,
 * Calendar, Busy / Free and Call link; the repetition's details only while
 * it repeats; the place; the people (summary, attendees, free/busy); the
 * notes; and "More options" for the end's day and zone, a second zone,
 * status, visibility, the web page and detailed reminders. Days read as
 * text ("Fri, Nov 27, 2026"), not as numeric fields.
 */
import type { CalendarDate } from "@internationalized/date";
import { useEffect, useId, useMemo, useState } from "react";
import { MINUTES_PER_DAY } from "../../api/generated";
import type {
  Alarm,
  AlarmAction,
  Attendee,
  Calendar,
  CalendarEvent,
  ConferenceLink,
  ConflictChoice,
  EditScope,
  EventFields,
  EventStatus,
  LocalizedMessage,
  PimTime,
  Transparency,
  Visibility,
} from "../../api/generated";
import { useDateFormat } from "../../i18n/format";
import {
  ALARM_ACTIONS,
  ALARM_UNITS,
  EDIT_SCOPES,
  EVENT_STATUSES,
  TRANSPARENCIES,
  VISIBILITIES,
  type AlarmUnit,
  ALARM_WHEN,
} from "./constants";
import { useLocale, useT } from "../../i18n/I18nProvider";
import type { DialogProps } from "../../layout/dialogRegistry";
import { wallDelta } from "./changes";
import {
  NumberField,
  Problem,
  useChangeContext,
  EditorMain,
  CalendarOptions,
  useEditorSave,
  EditorLoadError,
  EditorFooter,
  colorOf,
  geomId,
  problemOf,
  Swatch,
  SyncState,
} from "./common";
import {
  PLACE_ICON,
  alarmsForChoice,
  lengthText,
  reminderChoiceOf,
  reminderChoices,
  reminderText,
  type ReminderChoice,
} from "./eventLook";
import { Icon } from "../../widgets/Icon";
import { DateTimeInput, type Clock } from "./DateTimeInput";
import { formatInstant } from "./fmt";
import { deleteEvent, pimWrite, saveEvent, useCalendars, useEvent } from "./queries";
import { RoomFinder } from "../exchange";
import { AttendeePicker, MeetingPanel } from "../scheduling";
import { useMyAddresses } from "../scheduling/queries";
import { RecurrenceDetails, RepeatSelect } from "./RecurrenceEditor";
import { choiceOf, recurrenceOf, type RecurrenceChoice } from "./recurrence";
import { emptyEventFields } from "./defaults";
import { defaultEventCalendar, writableEventCalendars } from "./newEvent";
import { usePim, type EventEditorTarget } from "./store";
import {
  localZone,
  makePimTime,
  pimTimeIn,
  sameTime,
  shiftPimTime,
  splitPimTime,
  timeZoneNames,
} from "./time";
import { EmptyDialog, LoadingDialog } from "../../widgets/DialogStates";
import { TextField, TextAreaField } from "../../widgets/forms";
import { RemoveButton } from "../../widgets/RemoveButton";
import { DialogForm } from "../../widgets/dialog";
import { askPim } from "./Confirm";
import { DELETE_EVENT_DIALOG } from "./names";

const UNIT_SECONDS: Record<AlarmUnit, number> = {
  minutes: 60,
  hours: 3600,
  days: 86_400,
  weeks: 604_800,
};
export {
  ALARM_UNITS,
  ATTENDEE_ROLES,
  EDIT_SCOPES,
  EVENT_STATUSES,
  TRANSPARENCIES,
  VISIBILITIES,
} from "./constants";

/** The editor's form. */
export interface EventForm {
  calendarId: string;
  title: string;
  allDay: boolean;
  startDay: CalendarDate;
  startTime: Clock;
  /** All-day: the last day (inclusive). */
  endDay: CalendarDate;
  endTime: Clock;
  /** `null` = floating. */
  tz: string | null;
  /** A different zone for the end, `null` = the start's. */
  endTz: string | null;
  location: string;
  description: string;
  url: string;
  status: EventStatus;
  transparency: Transparency;
  visibility: Visibility;
  conferences: ConferenceLink[];
  attendees: Attendee[];
  alarms: Alarm[];
  recurrence: RecurrenceChoice;
  scope: EditScope;
}

/** The form an editor opens with: a new event, a series or one occurrence. */
function initialForm(
  target: EventEditorTarget,
  event: CalendarEvent | null,
  writable: readonly Calendar[],
  occurrence: PimTime | null,
  viewerTz: string,
): EventForm {
  if (target.mode === "new") {
    const calendar = defaultEventCalendar(writable, target.calendarId);
    const base = target.fields ?? emptyEventFields(target.start, target.end);
    const fields: EventFields = {
      ...base,
      alarms: target.fields ? base.alarms : (calendar?.settings.default_alarms ?? []),
    };
    return formOf(
      fields,
      calendar?.id ?? "",
      target.recurrence ?? null,
      fields.start,
      viewerTz,
      "all",
    );
  }
  // The editor of an existing event opens once the event is loaded.
  if (event === null) throw new Error(`event ${target.eventId} is not loaded`);
  if (occurrence !== null) {
    const override = event.overrides.find((o) => sameTime(o.recurrence_id, occurrence));
    const fields = override?.fields ?? {
      ...event.fields,
      start: target.start ?? event.fields.start,
      end: target.end ?? event.fields.end,
    };
    return formOf(
      fields,
      event.calendar_id,
      event.recurrence,
      event.fields.start,
      viewerTz,
      "this",
    );
  }
  return formOf(
    event.fields,
    event.calendar_id,
    event.recurrence,
    event.fields.start,
    viewerTz,
    "all",
  );
}

/** The form for fields (and the series' recurrence). */
export function formOf(
  fields: EventFields,
  calendarId: string,
  recurrence: CalendarEvent["recurrence"],
  seriesStart: PimTime,
  fallbackTz: string,
  scope: EditScope,
): EventForm {
  const start = splitPimTime(fields.start);
  const end = splitPimTime(fields.end);
  const allDay = fields.start.type === "date";
  const endDay = allDay ? end.day.add({ days: -1 }) : end.day;
  return {
    calendarId,
    title: fields.title,
    allDay,
    startDay: start.day,
    startTime: start.time ?? { hour: 9, minute: 0 },
    endDay: endDay.compare(start.day) < 0 ? start.day : endDay,
    endTime: end.time ?? { hour: 10, minute: 0 },
    tz: allDay ? fallbackTz : start.tz,
    endTz: !allDay && end.tz !== start.tz ? end.tz : null,
    location: fields.location ?? "",
    description: fields.description ?? "",
    url: fields.url ?? "",
    status: fields.status,
    transparency: fields.transparency,
    visibility: fields.visibility,
    conferences: fields.conferences.map((c) => ({ ...c })),
    attendees: fields.attendees.map((a) => ({ ...a })),
    alarms: fields.alarms.map((a) => ({ ...a })),
    recurrence: choiceOf(recurrence, seriesStart),
    scope,
  };
}

/** The fields of a form (keeping what the form does not show from `base`). */
export function fieldsOf(form: EventForm, base: EventFields): EventFields {
  const start: PimTime = form.allDay
    ? makePimTime(form.startDay, null, null)
    : makePimTime(form.startDay, form.startTime, form.tz);
  const end: PimTime = form.allDay
    ? makePimTime(form.endDay.add({ days: 1 }), null, null)
    : makePimTime(form.endDay, form.endTime, form.tz === null ? null : (form.endTz ?? form.tz));
  const text = (value: string) => (value.trim() === "" ? null : value);
  return {
    ...base,
    title: form.title.trim(),
    start,
    end,
    location: text(form.location),
    description: text(form.description),
    url: text(form.url),
    status: form.status,
    transparency: form.transparency,
    visibility: form.visibility,
    conferences: form.conferences.filter((c) => c.uri.trim() !== ""),
    attendees: form.attendees,
    alarms: form.alarms,
  };
}

/** Problems the editor finds before asking the core (which checks everything again). */
export function formIssue(form: EventForm): LocalizedMessage | null {
  const fields = fieldsOf(
    form,
    emptyEventFields(
      makePimTime(form.startDay, null, null),
      makePimTime(form.startDay, null, null),
    ),
  );
  const startMs = pimTimeIn(fields.start, "UTC").toDate().getTime();
  const endMs = pimTimeIn(fields.end, "UTC").toDate().getTime();
  if (endMs < startMs) return { id: "pim-issue-end-before-start" };
  if (form.attendees.some((a) => !/^[^\s@]+@[^\s@]+$/.test(a.email)))
    return { id: "pim-issue-invalid-email" };
  if (form.recurrence.type === "simple" && form.recurrence.rule.end.type === "until") {
    if (form.recurrence.rule.end.until.compare(form.startDay) < 0)
      return { id: "pim-issue-invalid-recurrence" };
  }
  return null;
}

/** The relative offset of an alarm as amount + unit (before / after). */
export function alarmParts(offsetSecs: number): {
  amount: number;
  unit: AlarmUnit;
  before: boolean;
} {
  const before = offsetSecs <= 0;
  const secs = Math.abs(offsetSecs);
  const unit =
    [...ALARM_UNITS].reverse().find((u) => secs > 0 && secs % UNIT_SECONDS[u] === 0) ?? "minutes";
  return { amount: Math.round(secs / UNIT_SECONDS[unit]), unit, before };
}

export function alarmOffset(amount: number, unit: AlarmUnit, before: boolean): number {
  const secs = Math.max(0, Math.trunc(amount)) * UNIT_SECONDS[unit];
  return before ? -secs : secs;
}

function zoneText(tz: string): string {
  return tz.replaceAll("_", " ");
}

/** The editor dialog. */
export function EventEditorDialog({ close }: DialogProps) {
  const target = usePim((s) => s.eventEditor);
  if (target === null) {
    return (
      <EmptyDialog
        part="pim.editor"
        textPart="pim.editor.empty"
        hintId="pim-editor-nothing"
        close={close}
      />
    );
  }
  return <EventEditorLoader target={target} close={close} />;
}

function EventEditorLoader({ target, close }: { target: EventEditorTarget; close: () => void }) {
  const event = useEvent(target.mode === "edit" ? target.eventId : null);
  const calendars = useCalendars();
  if (calendars.isPending || (target.mode === "edit" && event.isPending)) {
    return <LoadingDialog part="pim.editor" textPart="pim.editor.loading" />;
  }
  if (event.isError || calendars.isError) {
    return <EditorLoadError error={event.error ?? calendars.error} close={close} />;
  }
  return (
    <EventEditor
      key={
        target.mode === "edit" ? `${target.eventId}-${JSON.stringify(target.recurrenceId)}` : "new"
      }
      target={target}
      event={target.mode === "edit" ? (event.data ?? null) : null}
      calendars={calendars.data}
      close={close}
    />
  );
}

interface EditorProps {
  target: EventEditorTarget;
  event: CalendarEvent | null;
  calendars: readonly Calendar[];
  close: () => void;
}

export function EventEditor({ target, event, calendars, close }: EditorProps) {
  const t = useT();
  const format = useDateFormat();
  const ctx = useChangeContext();
  const ids = {
    title: useId(),
    calendar: useId(),
    tz: useId(),
    endTz: useId(),
    secondary: useId(),
    location: useId(),
    url: useId(),
    description: useId(),
    status: useId(),
    transparency: useId(),
    visibility: useId(),
    problem: useId(),
    calls: useId(),
  };
  const writable = writableEventCalendars(calendars);
  const viewerTz = localZone();
  const myAddresses = useMyAddresses();
  const occurrence =
    target.mode === "edit" && target.recurrenceId !== null && event?.recurrence
      ? target.recurrenceId
      : null;
  const readOnly =
    event?.read_only === true ||
    (event !== null && calendars.find((c) => c.id === event.calendar_id)?.read_only === true);

  // The form is initialized once per editor (the component is keyed by its target).
  const [form, setForm] = useState<EventForm>(() =>
    initialForm(target, event, writable, occurrence, viewerTz),
  );
  const [secondary, setSecondary] = useState<string>("");
  // The call links show when the event has one, or after "Call link".
  const [callOpen, setCallOpen] = useState(() => form.conferences.length > 0);
  const zones = useMemo(() => timeZoneNames(), []);
  const update = (patch: Partial<EventForm>) => {
    setForm((f) => ({ ...f, ...patch }));
  };
  // The editor's target is done with once the editor goes (not when another one replaced it).
  useEffect(
    () => () => {
      if (ctx.pim.getState().eventEditor === target) ctx.pim.getState().editEvent(null);
    },
    [ctx.pim, target],
  );

  const base = event
    ? event.fields
    : target.mode === "new"
      ? (target.fields ?? emptyEventFields(target.start, target.end))
      : null;
  const preview = fieldsOf(
    form,
    base ??
      emptyEventFields(
        target.mode === "new" ? target.start : { type: "date", date: "1970-01-01" },
        target.mode === "new" ? target.end : { type: "date", date: "1970-01-02" },
      ),
  );
  const scopeEditable = occurrence !== null;
  const recurrenceLocked = scopeEditable && form.scope === "this";

  const title = form.title.trim() || t("common-no-title");
  /** Writes the event (a move, then the scope's change). */
  const write = async () => {
    const fields = preview;
    if (target.mode === "new") {
      await saveEvent(
        ctx,
        { mode: "create", calendarId: form.calendarId },
        fields,
        recurrenceOf(form.recurrence, fields.start, null),
      );
    } else if (event) {
      if (form.calendarId !== event.calendar_id) {
        await ctx.client.request(
          { type: "MoveEvent", event_id: event.id, calendar_id: form.calendarId },
          "EventSaved",
        );
      }
      if (occurrence === null) {
        await saveEvent(
          ctx,
          { mode: "update", eventId: event.id, scope: "all", recurrenceId: null },
          fields,
          recurrenceOf(form.recurrence, fields.start, event.recurrence),
        );
      } else if (form.scope === "this") {
        await saveEvent(
          ctx,
          { mode: "update", eventId: event.id, scope: "this", recurrenceId: occurrence },
          fields,
          event.recurrence,
        );
      } else if (form.scope === "this-and-following") {
        await saveEvent(
          ctx,
          {
            mode: "update",
            eventId: event.id,
            scope: "this-and-following",
            recurrenceId: occurrence,
          },
          fields,
          recurrenceOf(form.recurrence, fields.start, event.recurrence),
        );
      } else {
        // All occurrences: move the series by what this occurrence moved.
        const shownStart = target.start ?? event.fields.start;
        const shownEnd = target.end ?? event.fields.end;
        const sameKind = shownStart.type === fields.start.type;
        const startDelta = wallDelta(shownStart, fields.start);
        const endDelta = wallDelta(shownEnd, fields.end);
        const seriesFields: EventFields = sameKind
          ? {
              ...fields,
              start: shiftPimTime(
                withZone(event.fields.start, fields.start),
                startDelta.days,
                startDelta.minutes,
              ),
              end: shiftPimTime(
                withZone(event.fields.end, fields.end),
                endDelta.days,
                endDelta.minutes,
              ),
            }
          : fields;
        await saveEvent(
          ctx,
          { mode: "update", eventId: event.id, scope: "all", recurrenceId: occurrence },
          seriesFields,
          recurrenceOf(form.recurrence, seriesFields.start, event.recurrence),
        );
      }
    }
  };
  const { busy, problem, submit, finish } = useEditorSave({
    name: title,
    state: form,
    readOnly,
    canSave: form.calendarId !== "",
    check: () => formIssue(form),
    write,
    close,
  });

  // R8 (ADR 0251): changed here and on the server — the contact card's choice. The kept
  // version replaces what the form shows, so the editor closes once it is resolved.
  const [conflictProblem, setConflictProblem] = useState<LocalizedMessage | null>(null);
  const keepVersion = async (keep: ConflictChoice) => {
    if (!event) return;
    setConflictProblem(null);
    try {
      await pimWrite(
        ctx,
        { type: "ResolvePimConflict", item: { type: "event", event_id: event.id }, keep },
        "Done",
      );
      finish();
      close();
    } catch (error) {
      setConflictProblem(problemOf(error));
    }
  };

  /** Delete…: asks first (the occurrence's scope names the verb), then deletes and closes. */
  const askDelete = () => {
    if (!event) return;
    askPim(ctx.store, DELETE_EVENT_DIALOG, {
      question:
        occurrence !== null
          ? t("pim-scope-delete-intro", { title })
          : t("pim-delete-event-question", { title }),
      action: occurrence !== null ? t(`pim-delete-scope-${form.scope}`) : t("pim-delete-event"),
      run: async () => {
        await deleteEvent(ctx, event.id, occurrence === null ? "all" : form.scope, occurrence);
        finish();
        close();
      },
    });
  };

  const tzOptions = (
    <>
      {zones.map((zone) => (
        <option key={zone} value={zone}>
          {zoneText(zone)}
        </option>
      ))}
    </>
  );

  const secondaryLine = (time: PimTime) =>
    secondary && time.type !== "date"
      ? formatInstant(format, pimTimeIn(time, viewerTz).toDate().getTime(), secondary, {
          weekday: "short",
          hour: "numeric",
          minute: "2-digit",
          timeZoneName: "short",
        })
      : null;

  const endOnOtherDay = form.endDay.compare(form.startDay) !== 0;
  const lengthMinutes = Math.round(
    (pimTimeIn(preview.end, "UTC").toDate().getTime() -
      pimTimeIn(preview.start, "UTC").toDate().getTime()) /
      60_000,
  );
  const calendarColor = colorOf(calendars, form.calendarId, null);
  const endDateField = (
    <DateTimeInput
      label={t("pim-look-end-date")}
      field="end-date"
      display="text"
      day={form.endDay}
      time={null}
      tz={form.endTz ?? form.tz ?? viewerTz}
      onChange={(day) => {
        update({ endDay: day });
      }}
    />
  );

  return (
    <DialogForm part="pim.editor" dialog="event" busy={busy} onSubmit={() => void submit()}>
      <EditorMain readOnly={readOnly} busy={busy}>
        <div data-part="pim.compact.title" data-field="title">
          <label data-part="pim.look.hidden" htmlFor={ids.title}>
            {t("pim-event-title")}
          </label>
          <input
            id={ids.title}
            data-part="pim.compact.title.input"
            value={form.title}
            placeholder={t("pim-event-title-placeholder")}
            onChange={(e) => {
              update({ title: e.target.value });
            }}
            // eslint-disable-next-line jsx-a11y/no-autofocus -- the editor dialog opens on request; its title field takes the focus (dialog pattern).
            autoFocus
          />
        </div>

        {event && (
          <SyncState
            sync={event.sync}
            part="pim.editor.sync"
            busy={busy}
            onKeep={(keep) => void keepVersion(keep)}
          />
        )}
        <Problem message={conflictProblem} part="pim.editor.sync.problem" />

        {scopeEditable && (
          <fieldset data-part="pim.editor.scope">
            <legend data-part="form.section.title">{t("pim-scope-legend")}</legend>
            {EDIT_SCOPES.map((scope) => (
              <label key={scope} data-part="form.check" data-scope={scope}>
                <input
                  type="radio"
                  name={`${ids.title}-scope`}
                  value={scope}
                  checked={form.scope === scope}
                  onChange={() => {
                    update({ scope });
                  }}
                />
                <span>{t(`pim-scope-${scope}`)}</span>
              </label>
            ))}
          </fieldset>
        )}

        <div data-part="pim.compact.when" role="group" aria-label={t("common-when")}>
          <DateTimeInput
            label={t("common-start")}
            field="start"
            display="text"
            labelHidden
            day={form.startDay}
            time={form.allDay ? null : form.startTime}
            tz={form.tz ?? viewerTz}
            invalid={problem?.id === "pim-issue-end-before-start"}
            onChange={(day, time) => {
              update(movedStart(form, day, time));
            }}
          />
          <span data-part="pim.compact.arrow" aria-hidden="true">
            {t("pim-look-arrow")}
          </span>
          <DateTimeInput
            label={t("common-end")}
            field="end"
            display="text"
            labelHidden
            showDay={form.allDay || endOnOtherDay}
            day={form.endDay}
            time={form.allDay ? null : form.endTime}
            tz={form.endTz ?? form.tz ?? viewerTz}
            invalid={problem?.id === "pim-issue-end-before-start"}
            describedBy={problem ? ids.problem : undefined}
            onChange={(day, time) => {
              update({ endDay: day, endTime: time ?? form.endTime });
            }}
          />
          {lengthMinutes > 0 && (
            <span data-part="pim.compact.length">
              {t("pim-look-length", {
                length: lengthText(t, format.locale, lengthMinutes),
              })}
            </span>
          )}
          {!form.allDay && (
            <div data-part="pim.compact.chip" data-field="time-zone">
              <label data-part="pim.look.hidden" htmlFor={ids.tz}>
                {t("pim-event-time-zone")}
              </label>
              <select
                id={ids.tz}
                data-part="pim.compact.select"
                value={form.tz ?? ""}
                onChange={(e) => {
                  update({
                    tz: e.target.value === "" ? null : e.target.value,
                    endTz: e.target.value === "" ? null : form.endTz,
                  });
                }}
              >
                <option value="">{t("pim-time-zone-floating")}</option>
                {tzOptions}
              </select>
            </div>
          )}
          <label data-part="form.check" data-field="all-day">
            <input
              type="checkbox"
              checked={form.allDay}
              onChange={(e) => {
                update({ allDay: e.target.checked });
              }}
            />
            <span>{t("common-all-day")}</span>
          </label>
        </div>
        {secondaryLine(preview.start) && (
          <p data-part="pim.editor.secondary" data-field="start">
            {t("pim-secondary-time", {
              zone: zoneText(secondary),
              time: secondaryLine(preview.start) ?? "",
            })}
          </p>
        )}
        {secondaryLine(preview.end) && (
          <p data-part="pim.editor.secondary" data-field="end">
            {t("pim-secondary-time", {
              zone: zoneText(secondary),
              time: secondaryLine(preview.end) ?? "",
            })}
          </p>
        )}

        <div data-part="pim.compact.chips" role="group" aria-label={t("pim-look-options")}>
          <RepeatSelect
            part="pim.compact.chip"
            selectPart="pim.compact.select"
            labelHidden
            value={form.recurrence}
            onChange={(recurrence) => {
              update({ recurrence });
            }}
            start={preview.start}
            disabled={recurrenceLocked}
          />
          <ReminderChip
            value={form.alarms}
            onChange={(alarms) => {
              update({ alarms });
            }}
          />
          <div data-part="pim.compact.chip" data-field="calendar">
            <Swatch
              geom={geomId("editor", form.calendarId, calendarColor)}
              color={calendarColor}
              part="pim.compact.dot"
            />
            <label data-part="pim.look.hidden" htmlFor={ids.calendar}>
              {t("common-calendar")}
            </label>
            <select
              id={ids.calendar}
              data-part="pim.compact.select"
              value={form.calendarId}
              onChange={(e) => {
                update({ calendarId: e.target.value });
              }}
            >
              <CalendarOptions
                calendars={readOnly ? calendars.filter((c) => c.id === form.calendarId) : writable}
              />
            </select>
          </div>
          <div data-part="pim.compact.chip" data-field="transparency">
            <label data-part="pim.look.hidden" htmlFor={ids.transparency}>
              {t("pim-event-transparency")}
            </label>
            {/* Two short words: as wide as its text, never stretched (R14, ADR 0278). */}
            <select
              id={ids.transparency}
              data-part="pim.compact.select"
              data-width="content"
              value={form.transparency}
              onChange={(e) => {
                update({ transparency: e.target.value as Transparency });
              }}
            >
              {TRANSPARENCIES.map((s) => (
                <option key={s} value={s}>
                  {t(`pim-transparency-${s}`)}
                </option>
              ))}
            </select>
          </div>
          <button
            type="button"
            data-part="pim.compact.chip"
            data-field="call-link"
            aria-expanded={callOpen}
            aria-controls={callOpen ? ids.calls : undefined}
            onClick={() => {
              if (!callOpen && form.conferences.length === 0) {
                update({ conferences: [{ uri: "", label: null, features: ["video"] }] });
              }
              setCallOpen((open) => !open);
            }}
          >
            <Icon name="video" part="pim.compact.chip.icon" />
            <span data-part="pim.compact.chip.text">{t("pim-look-call-link")}</span>
          </button>
        </div>

        {form.recurrence.type !== "none" && (
          <RecurrenceDetails
            value={form.recurrence}
            onChange={(recurrence) => {
              update({ recurrence });
            }}
            start={preview.start}
            disabled={recurrenceLocked}
            tz={form.tz ?? viewerTz}
          />
        )}
        {recurrenceLocked && <p data-part="pim.editor.hint">{t("pim-recurrence-locked")}</p>}

        {callOpen && (
          <div id={ids.calls} data-part="pim.compact.calls">
            <ConferenceEditor
              value={form.conferences}
              onChange={(conferences) => {
                update({ conferences });
              }}
            />
          </div>
        )}

        <div data-part="pim.compact.place" data-field="location">
          <label data-part="pim.look.hidden" htmlFor={ids.location}>
            {t("pim-event-location")}
          </label>
          <Icon name={PLACE_ICON} part="pim.compact.place.icon" />
          <input
            id={ids.location}
            name="location"
            data-part="pim.compact.place.input"
            value={form.location}
            placeholder={t("pim-look-place-placeholder")}
            onChange={(e) => {
              update({ location: e.target.value });
            }}
          />
        </div>

        <AttendeePicker
          value={form.attendees}
          onChange={(attendees) => {
            update({ attendees });
          }}
          start={preview.start}
          end={preview.end}
          onTimeChange={(start, end) => {
            const s = splitPimTime(start);
            const e = splitPimTime(end);
            update({
              startDay: s.day,
              startTime: s.time ?? form.startTime,
              endDay: e.day,
              endTime: e.time ?? form.endTime,
            });
          }}
          organizer={event?.fields.organizer?.email ?? myAddresses[0] ?? null}
          eventId={event?.id ?? null}
          tz={viewerTz}
        />
        <RoomFinder
          calendarId={form.calendarId}
          start={preview.start}
          end={preview.end}
          attendees={form.attendees}
          onAttendeesChange={(attendees) => {
            update({ attendees });
          }}
          location={form.location}
          onLocationChange={(location) => {
            update({ location });
          }}
          tz={viewerTz}
        />
        {target.mode === "edit" && event !== null && event.fields.attendees.length > 0 && (
          <MeetingPanel event={event} recurrenceId={occurrence} />
        )}

        <TextAreaField
          id={ids.description}
          name="description"
          labelId="pim-look-notes"
          value={form.description}
          onChange={(v) => {
            update({ description: v });
          }}
        />

        <details data-part="pim.compact.more">
          <summary data-part="pim.compact.more.summary">{t("pim-more-options")}</summary>
          <div data-part="pim.compact.more.body">
            {!form.allDay && !endOnOtherDay && endDateField}
            {!form.allDay && form.tz !== null && (
              <label data-part="form.check" data-field="end-zone">
                <input
                  type="checkbox"
                  checked={form.endTz !== null}
                  onChange={(e) => {
                    update({ endTz: e.target.checked ? form.tz : null });
                  }}
                />
                <span>{t("pim-event-end-zone-toggle")}</span>
              </label>
            )}
            {!form.allDay && form.endTz !== null && (
              <div data-part="form.field" data-field="end-time-zone">
                <label data-part="form.label" htmlFor={ids.endTz}>
                  {t("pim-event-end-time-zone")}
                </label>
                <select
                  id={ids.endTz}
                  data-part="form.select"
                  value={form.endTz}
                  onChange={(e) => {
                    update({ endTz: e.target.value });
                  }}
                >
                  {tzOptions}
                </select>
              </div>
            )}
            {!form.allDay && (
              <div data-part="form.field" data-field="secondary-zone">
                <label data-part="form.label" htmlFor={ids.secondary}>
                  {t("pim-event-secondary-zone")}
                </label>
                <select
                  id={ids.secondary}
                  data-part="form.select"
                  value={secondary}
                  onChange={(e) => {
                    setSecondary(e.target.value);
                  }}
                >
                  <option value="">{t("pim-secondary-zone-none")}</option>
                  {tzOptions}
                </select>
              </div>
            )}
            <div data-part="form.field" data-field="status">
              <label data-part="form.label" htmlFor={ids.status}>
                {t("common-status")}
              </label>
              <select
                id={ids.status}
                data-part="form.select"
                value={form.status}
                onChange={(e) => {
                  update({ status: e.target.value as EventStatus });
                }}
              >
                {EVENT_STATUSES.map((s) => (
                  <option key={s} value={s}>
                    {t(`pim-status-${s}`)}
                  </option>
                ))}
              </select>
            </div>
            <div data-part="form.field" data-field="visibility">
              <label data-part="form.label" htmlFor={ids.visibility}>
                {t("pim-event-visibility")}
              </label>
              <select
                id={ids.visibility}
                data-part="form.select"
                value={form.visibility}
                onChange={(e) => {
                  update({ visibility: e.target.value as Visibility });
                }}
              >
                {VISIBILITIES.map((s) => (
                  <option key={s} value={s}>
                    {t(`pim-visibility-${s}`)}
                  </option>
                ))}
              </select>
            </div>
            <TextField
              id={ids.url}
              name="url"
              labelId="pim-event-url"
              type="url"
              value={form.url}
              onChange={(v) => {
                update({ url: v });
              }}
            />
            <AlarmEditor
              value={form.alarms}
              onChange={(alarms) => {
                update({ alarms });
              }}
              tz={viewerTz}
            />
          </div>
        </details>
      </EditorMain>

      <Problem message={problem} id={ids.problem} />
      <EditorFooter
        onDelete={event ? askDelete : null}
        readOnly={readOnly}
        saveDisabled={form.calendarId === ""}
        busy={busy}
        close={close}
      />
    </DialogForm>
  );
}

/**
 * The form after moving the start: the length is kept (the end moves along,
 * across midnight when it has to).
 */
export function movedStart(
  form: EventForm,
  day: CalendarDate,
  time: Clock | null,
): Partial<EventForm> {
  const deltaDays = day.compare(form.startDay);
  const minutes = time
    ? time.hour * 60 + time.minute - (form.startTime.hour * 60 + form.startTime.minute)
    : 0;
  const endTotal = form.endTime.hour * 60 + form.endTime.minute + minutes;
  const endDay = form.endDay.add({ days: deltaDays + Math.floor(endTotal / MINUTES_PER_DAY) });
  const rest = ((endTotal % MINUTES_PER_DAY) + MINUTES_PER_DAY) % MINUTES_PER_DAY;
  return {
    startDay: day,
    startTime: time ?? form.startTime,
    endDay,
    endTime: { hour: Math.floor(rest / 60), minute: rest % 60 },
  };
}

/**
 * The reminder chip (R7 S3): no reminder, at the start, or a common time
 * before it; other alarms show as "Custom reminders" and are edited in
 * "More options" (`AlarmEditor`).
 */
export function ReminderChip({
  value,
  onChange,
}: {
  value: Alarm[];
  onChange: (value: Alarm[]) => void;
}) {
  const t = useT();
  const locale = useLocale();
  const id = useId();
  const current = reminderChoiceOf(value);
  return (
    <div data-part="pim.compact.chip" data-field="reminder">
      <Icon name="bell" part="pim.compact.chip.icon" />
      <label data-part="pim.look.hidden" htmlFor={id}>
        {t("pim-look-reminder")}
      </label>
      <select
        id={id}
        data-part="pim.compact.select"
        value={current}
        onChange={(e) => {
          onChange(alarmsForChoice(e.target.value as ReminderChoice, value));
        }}
      >
        {reminderChoices(current).map((choice) => (
          <option key={choice} value={choice}>
            {reminderText(t, locale, choice)}
          </option>
        ))}
      </select>
    </div>
  );
}

/** The series' time in the zone the user picked (the same wall-clock time). */
function withZone(series: PimTime, edited: PimTime): PimTime {
  if (series.type === "zoned" && edited.type === "zoned" && series.tz !== edited.tz) {
    return { type: "zoned", local: series.local, tz: edited.tz };
  }
  return series;
}

// ---------------------------------------------------------------------------
// Conferencing links

function ConferenceEditor({
  value,
  onChange,
}: {
  value: ConferenceLink[];
  onChange: (value: ConferenceLink[]) => void;
}) {
  const t = useT();
  const id = useId();
  const set = (index: number, patch: Partial<ConferenceLink>) => {
    onChange(value.map((c, i) => (i === index ? { ...c, ...patch } : c)));
  };
  return (
    <fieldset data-part="pim.editor.conferences">
      <legend data-part="form.section.title">{t("pim-conference-legend")}</legend>
      {value.map((conference, index) => (
        <div key={index} data-part="pim.editor.row" data-row="conference">
          <div data-part="form.field" data-field="conference-uri">
            <label data-part="form.label" htmlFor={`${id}-uri-${String(index)}`}>
              {t("common-link")}
            </label>
            <input
              id={`${id}-uri-${String(index)}`}
              data-part="form.input"
              type="url"
              value={conference.uri}
              onChange={(e) => {
                set(index, { uri: e.target.value });
              }}
            />
          </div>
          <div data-part="form.field" data-field="conference-label">
            <label data-part="form.label" htmlFor={`${id}-label-${String(index)}`}>
              {t("pim-conference-label")}
            </label>
            <input
              id={`${id}-label-${String(index)}`}
              data-part="form.input"
              value={conference.label ?? ""}
              onChange={(e) => {
                set(index, { label: e.target.value === "" ? null : e.target.value });
              }}
            />
          </div>
          {/^https:\/\//i.test(conference.uri) && (
            <a
              data-part="pim.editor.link"
              href={conference.uri}
              target="_blank"
              rel="noreferrer noopener"
            >
              {t("pim-conference-join")}
            </a>
          )}
          <RemoveButton
            label={t("pim-conference-remove", { uri: conference.uri })}
            onRemove={() => {
              onChange(value.filter((_, i) => i !== index));
            }}
          />
        </div>
      ))}
      <button
        type="button"
        data-part="form.button"
        data-action="add-conference"
        onClick={() => {
          onChange([...value, { uri: "", label: null, features: ["video"] }]);
        }}
      >
        {t("pim-conference-add")}
      </button>
    </fieldset>
  );
}

// ---------------------------------------------------------------------------
// Alarms

export function AlarmEditor({
  value,
  onChange,
  tz,
  related = "start",
}: {
  value: Alarm[];
  onChange: (value: Alarm[]) => void;
  tz: string;
  related?: "start" | "end";
}) {
  const t = useT();
  const format = useDateFormat();
  const id = useId();
  const set = (index: number, alarm: Alarm) => {
    onChange(value.map((a, i) => (i === index ? alarm : a)));
  };
  return (
    <fieldset data-part="pim.editor.alarms">
      <legend data-part="form.section.title">{t("pim-alarms-legend")}</legend>
      {value.length === 0 && <p data-part="pim.editor.hint">{t("pim-alarms-none")}</p>}
      {value.map((alarm, index) => {
        if (alarm.trigger.type === "absolute") {
          return (
            <div key={index} data-part="pim.editor.row" data-row="alarm">
              <span data-part="pim.editor.alarm.absolute">
                {t("pim-alarm-at", {
                  time: formatInstant(format, alarm.trigger.at, tz, {
                    dateStyle: "medium",
                    timeStyle: "short",
                  }),
                })}
              </span>
              <RemoveButton
                label={t("pim-alarm-remove", { index: index + 1 })}
                onRemove={() => {
                  onChange(value.filter((_, i) => i !== index));
                }}
              />
            </div>
          );
        }
        const trigger = alarm.trigger;
        const parts = alarmParts(trigger.offset_secs);
        const setParts = (patch: Partial<typeof parts>) => {
          const next = { ...parts, ...patch };
          set(index, {
            ...alarm,
            trigger: { ...trigger, offset_secs: alarmOffset(next.amount, next.unit, next.before) },
          });
        };
        return (
          <div key={index} data-part="pim.editor.row" data-row="alarm">
            <div data-part="form.field" data-field="alarm-amount">
              <label data-part="form.label" htmlFor={`${id}-amount-${String(index)}`}>
                {t("pim-alarm-amount", { index: index + 1 })}
              </label>
              <NumberField
                id={`${id}-amount-${String(index)}`}
                value={parts.amount}
                min={0}
                max={9999}
                onChange={(amount) => {
                  setParts({ amount });
                }}
              />
            </div>
            <div data-part="form.field" data-field="alarm-unit">
              <label data-part="form.label" htmlFor={`${id}-unit-${String(index)}`}>
                {t("pim-alarm-unit")}
              </label>
              <select
                id={`${id}-unit-${String(index)}`}
                data-part="form.select"
                value={parts.unit}
                onChange={(e) => {
                  setParts({ unit: e.target.value as AlarmUnit });
                }}
              >
                {ALARM_UNITS.map((unit) => (
                  <option key={unit} value={unit}>
                    {t(`pim-alarm-unit-${unit}`, { count: parts.amount })}
                  </option>
                ))}
              </select>
            </div>
            <div data-part="form.field" data-field="alarm-when">
              <label data-part="form.label" htmlFor={`${id}-when-${String(index)}`}>
                {t("common-when")}
              </label>
              <select
                id={`${id}-when-${String(index)}`}
                data-part="form.select"
                value={`${parts.before ? "before" : "after"}-${trigger.related}`}
                onChange={(e) => {
                  const [when, rel] = e.target.value.split("-") as [
                    "before" | "after",
                    "start" | "end",
                  ];
                  set(index, {
                    ...alarm,
                    trigger: {
                      type: "relative",
                      related: rel,
                      offset_secs: alarmOffset(parts.amount, parts.unit, when === "before"),
                    },
                  });
                }}
              >
                {ALARM_WHEN.map((v) => (
                  <option key={v} value={v}>
                    {t(`pim-alarm-${v}`)}
                  </option>
                ))}
              </select>
            </div>
            <div data-part="form.field" data-field="alarm-action">
              <label data-part="form.label" htmlFor={`${id}-action-${String(index)}`}>
                {t("pim-alarm-action")}
              </label>
              <select
                id={`${id}-action-${String(index)}`}
                data-part="form.select"
                value={alarm.action}
                onChange={(e) => {
                  set(index, { ...alarm, action: e.target.value as AlarmAction });
                }}
              >
                {ALARM_ACTIONS.map((action) => (
                  <option key={action} value={action}>
                    {t(`pim-alarm-action-${action}`)}
                  </option>
                ))}
              </select>
            </div>
            <RemoveButton
              label={t("pim-alarm-remove", { index: index + 1 })}
              onRemove={() => {
                onChange(value.filter((_, i) => i !== index));
              }}
            />
          </div>
        );
      })}
      <button
        type="button"
        data-part="form.button"
        data-action="add-alarm"
        onClick={() => {
          onChange([
            ...value,
            {
              uid: null,
              action: "display",
              trigger: { type: "relative", offset_secs: -15 * 60, related },
              description: null,
              repeat: null,
              acknowledged: null,
            },
          ]);
        }}
      >
        {t("pim-alarm-add")}
      </button>
    </fieldset>
  );
}
