/**
 * The `calendar-list` widget (M5b, WP164): calendars and task lists grouped
 * by source (`calendarGroups.ts`). Each row is a colour square — the switch
 * that shows or hides the calendar in the views — the name, and a "…" button
 * opening the row's menu (settings, show / hide, colour, remove or
 * unsubscribe; since R10 the layout's `context:calendar-list.calendar`, also
 * on a right-click, the menu key and Shift+F10, ADR 0264); each group header
 * has a "+" menu (new calendar, new task list, new subscription, the
 * sources dialog, import). Creating, editing and removing happen in the
 * dialogs of `CalendarDialogs.tsx`, not in inline forms.
 *
 * Options: `actions` (`menu`, the default, or `buttons`: settings and
 * remove as icon buttons next to each row) and `show-sources` (a header per
 * source; `false` = one list).
 *
 * R7 (ADR 0246): the colour squares are filled with the calendar's colour
 * and keep it as an outline when the calendar is hidden (M1); the widget
 * ends with the "Due this week" panel (S12, `DueTasks.tsx`).
 */
import { useId, useState } from "react";
import type { Calendar, LocalizedMessage } from "../../api/generated";
import { useT } from "../../i18n/I18nProvider";
import { optionBool, optionString, type WidgetProps } from "../../layout/widgetRegistry";
import { useAccounts } from "../../state/queries";
import { useGeometry } from "../../theme/ThemeProvider";
import { Icon } from "../../widgets/Icon";
import {
  calendarGroups,
  offersAdd,
  isTaskList,
  removalOf,
  type CalendarGroup,
  type Removal,
} from "./calendarGroups";
import { isCssColor, swatchDeclarations } from "./colors";
import { Problem, colorOf, geomId, problemOf, useChangeContext } from "./common";
import { askRemoveCalendar, editCalendarSettings, saveCalendar } from "./itemCommands";
import { subjectRef } from "./menuSubjects";
import { IMPORT_DIALOG, NEW_CALENDAR_DIALOG, SOURCES_DIALOG } from "./names";
import { PimMenu, useMenuOpenOn, usePimContextMenu, type PimMenuEntry } from "./PimMenu";
import { useCalendars, usePimSources } from "./queries";
import { sourceName } from "./Sources";
import { DueTasks } from "./DueTasks";
import { useCalendarZones } from "./viewHooks";

export function CalendarList({ node }: WidgetProps) {
  return (
    <>
      <CalendarListView
        asButtons={optionString(node, "actions", "menu") === "buttons"}
        bySource={optionBool(node, "show-sources", true)}
      />
      {/* R7 (S12): the tasks due this week under the calendars. */}
      <DueTasks tz={useCalendarZones().zone} lists={null} />
    </>
  );
}

/** The list itself (the widget, and the settings page's calendar section). */
export function CalendarListView({
  asButtons,
  bySource,
  landmark = true,
}: {
  asButtons: boolean;
  bySource: boolean;
  /** A `section` landmark (the widget) or a plain group (inside the settings page). */
  landmark?: boolean;
}) {
  const t = useT();
  const ctx = useChangeContext();
  const calendars = useCalendars();
  const sources = usePimSources();
  const accounts = useAccounts();
  const [problem, setProblem] = useState<LocalizedMessage | null>(null);
  const sourceList = sources.data ?? [];
  const groups = calendarGroups(calendars.data ?? [], sourceList, bySource);
  const baseId = useId().replace(/[^a-zA-Z0-9_-]/g, "_");

  const save = async (calendar: Calendar, settings: Calendar["settings"]) => {
    setProblem(null);
    try {
      await saveCalendar(ctx, calendar, settings);
    } catch (error) {
      setProblem(problemOf(error));
    }
  };
  const open = (name: string) => {
    ctx.store.getState().openWindow(name);
  };
  const pim = () => ctx.pim.getState();

  const groupLabel = (group: CalendarGroup) =>
    group.kind === "subscriptions"
      ? t("pim-calendar-group-subscriptions")
      : group.kind === "all"
        ? t("pim-calendars-label")
        : sourceName(
            t,
            group.source ?? undefined,
            group.sourceId ?? "",
            accounts.data?.find((a) => a.id === group.accountId),
          );

  const newIn = (group: CalendarGroup, component: "event" | "task") => {
    pim().setNewCalendar({ sourceId: group.createIn ?? "local", component });
    open(NEW_CALENDAR_DIALOG);
  };

  const addEntries = (group: CalendarGroup): PimMenuEntry[] => [
    ...(group.createIn !== null
      ? ([
          {
            type: "item",
            id: "new-calendar",
            label: t("pim-calendar-new-calendar"),
            icon: "calendar-plus",
            onSelect: () => {
              newIn(group, "event");
            },
          },
          {
            type: "item",
            id: "new-task-list",
            label: t("pim-calendar-new-task-list"),
            icon: "list-plus",
            onSelect: () => {
              newIn(group, "task");
            },
          },
          { type: "separator", id: "sep-new" },
        ] satisfies PimMenuEntry[])
      : []),
    {
      type: "item",
      id: "new-subscription",
      label: t("pim-calendar-new-subscription"),
      icon: "link",
      onSelect: () => {
        open(SOURCES_DIALOG);
      },
    },
    {
      type: "item",
      id: "sources",
      label: t("pim-sources-open"),
      icon: "server",
      onSelect: () => {
        open(SOURCES_DIALOG);
      },
    },
    {
      type: "item",
      id: "import",
      label: t("common-import-open"),
      icon: "import",
      onSelect: () => {
        open(IMPORT_DIALOG);
      },
    },
  ];

  const contextMenu = usePimContextMenu();

  const Root = landmark ? "section" : "div";
  return (
    <Root
      data-part="calendar-list"
      data-actions={asButtons ? "buttons" : "menu"}
      role={landmark ? undefined : "group"}
      aria-label={t("pim-calendars-label")}
      onContextMenu={contextMenu.onContextMenu}
      onKeyDown={contextMenu.onKeyDown}
    >
      {groups.map((group) => {
        const label = groupLabel(group);
        const headingId = `${baseId}-${group.key}`;
        return (
          <div
            key={group.key}
            role="group"
            data-part="calendar-list.source"
            data-kind={group.kind}
            data-source={group.sourceId ?? undefined}
            aria-labelledby={headingId}
          >
            <div data-part="calendar-list.source.header">
              <h3 data-part="calendar-list.source.name" id={headingId}>
                {label}
              </h3>
              {offersAdd(group) && (
                <PimMenu
                  label={t("pim-calendar-add-to", { group: label })}
                  icon="plus"
                  field="calendar-add"
                  part="calendar-list.add"
                  entries={addEntries(group)}
                />
              )}
            </div>
            {group.calendars.length > 0 && (
              <ul data-part="calendar-list.items">
                {group.calendars.map((calendar) => (
                  <CalendarRow
                    key={calendar.id}
                    calendar={calendar}
                    color={colorOf(calendars.data, calendar.id, null)}
                    asButtons={asButtons}
                    removal={removalOf(calendar, sourceList)}
                    onToggle={(visible) => void save(calendar, { ...calendar.settings, visible })}
                    onMenu={contextMenu.openBelow}
                  />
                ))}
              </ul>
            )}
          </div>
        );
      })}
      <Problem message={problem} />
    </Root>
  );
}

interface RowProps {
  calendar: Calendar;
  /** The colour it is shown in (`colorOf`: kept apart from the other visible calendars'). */
  color: string | null;
  asButtons: boolean;
  /** How it can be removed (`null`: not at all). */
  removal: Removal;
  onToggle: (visible: boolean) => void;
  /** Opens the row's menu under the "…" button (`keyboard`: activated with a key). */
  onMenu: (button: HTMLElement, keyboard: boolean) => void;
}

function CalendarRow({ calendar, color, asButtons, removal, onToggle, onMenu }: RowProps) {
  const t = useT();
  const ctx = useChangeContext();
  const [row, setRow] = useState<HTMLLIElement | null>(null);
  const menuOpen = useMenuOpenOn(row);
  const geom = geomId("toggle", calendar.id);
  useGeometry(geom, swatchDeclarations(color));
  const name = calendar.settings.name;
  const states = [
    calendar.settings.visible ? null : "hidden",
    calendar.read_only ? "read-only" : null,
  ].filter(Boolean);
  const register = subjectRef({ kind: "calendar", calendar, removal });
  return (
    <li
      data-part="calendar-list.item"
      data-calendar={calendar.id}
      data-state={states.join(" ") || undefined}
      ref={(element) => {
        register(element);
        setRow(element);
      }}
    >
      <label data-part="calendar-list.label">
        <input
          type="checkbox"
          data-part="calendar-list.toggle"
          data-geom={geom}
          data-colored={isCssColor(color) ? "" : undefined}
          checked={calendar.settings.visible}
          onChange={(e) => {
            onToggle(e.target.checked);
          }}
        />
        <span data-part="calendar-list.name">{name}</span>
        {isTaskList(calendar) && <span data-part="calendar-list.kind">{t("common-tasks")}</span>}
      </label>
      {asButtons ? (
        <span data-part="calendar-list.buttons">
          <button
            type="button"
            data-part="form.button"
            data-variant="icon"
            aria-label={t("pim-calendar-settings-of", { name })}
            title={t("pim-calendar-settings-of", { name })}
            onClick={() => {
              editCalendarSettings(ctx, calendar);
            }}
          >
            <Icon name="settings" part="form.button.icon" />
          </button>
          {removal !== null && (
            <button
              type="button"
              data-part="form.button"
              data-variant="icon"
              aria-label={t("common-remove-named", { name })}
              title={t("common-remove-named", { name })}
              onClick={() => {
                askRemoveCalendar(ctx, calendar);
              }}
            >
              <Icon name="trash" part="form.button.icon" />
            </button>
          )}
        </span>
      ) : (
        // The row's right-click menu (`context:calendar-list.calendar`), under the button.
        <button
          type="button"
          data-part="calendar-list.menu"
          data-field="calendar-actions"
          aria-label={t("pim-calendar-actions-of", { name })}
          title={t("pim-calendar-actions-of", { name })}
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          onClick={(event) => {
            onMenu(event.currentTarget, event.detail === 0);
          }}
          onKeyDown={(event) => {
            if (event.key !== "ArrowDown") return;
            event.preventDefault();
            onMenu(event.currentTarget, true);
          }}
        >
          <Icon name="ellipsis" part="calendar-list.menu.icon" />
        </button>
      )}
    </li>
  );
}
