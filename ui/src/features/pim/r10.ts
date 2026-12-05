/**
 * The actions of the calendar, contacts and tasks right-click menus (R10,
 * ADR 0264): `context:calendar.event`, `context:contacts.row`,
 * `context:tasks.row` and `context:calendar-list.calendar` in
 * `defaults/layout.kdl` (labels `@pim-menus.action.…`,
 * `locales/en/pim-menus.ftl`). Each acts on the item its menu was opened on
 * (`./menuSubjects.ts`) and is left out of menus where it does not apply
 * (read-only items, a task already done, answers to an event the user
 * organizes, …); outside a menu it does nothing and the palette does not
 * list it. Writes go through `pimWrite`, so deletions and changes offer
 * Undo in the undo notice (R9).
 *
 * - `event.accept` / `event.tentative` / `event.decline` answer the
 *   event's invitation (`RespondToInvitation` with the event as target);
 *   the scheduling actions of the same name answer the selected message.
 * - `event.duplicate` opens the editor on a copy (no organizer, no
 *   attendees, a single event at the occurrence's time).
 * - `calendars.*`: the calendar list's former "…" menu items; the colours
 *   are a dynamic submenu (`calendars.color`, `menuSources`) of
 *   `calendars.set-color "<palette id>"` entries.
 * - `contact.export` opens the export wizard on the contacts the menu acts
 *   on (`ExportSource::Contacts`, one vCard file; the wizard asks where).
 */
import type { ActionInfo } from "../../actions/palette";
import type { ActionContext, ActionHandler } from "../../actions/registry";
import type { Calendar, InvitationResponse, ResolvedMenuEntry } from "../../api/generated";
import { nonEmpty } from "../../text/empty";
import { anchorOf } from "../../widgets/Popover";
import { startMailtoCompose } from "../composer";
import { literalMenuLabel, type MenuSource } from "../menus";
import { EXPORT_DIALOG, portabilityStoreFor } from "../portability";
import { responseOfStatus } from "../scheduling/model";
import { scheduleWrite } from "../scheduling/queries";
import { requestDelete, type ChangeContext } from "./changes";
import { CALENDAR_COLORS, paletteColorOf } from "./colors";
import { problemOf } from "./common";
import { askDeleteContacts } from "./contactDelete";
import {
  askRemoveCalendar,
  completeTask,
  deleteTask,
  dueToday,
  editCalendarSettings,
  editContact,
  editTask,
  openDuplicate,
  openInstance,
  saveCalendar,
  showContact,
} from "./itemCommands";
import { menuElement, menuSubject } from "./menuSubjects";
import { getEvent, pimKeys } from "./queries";
import { pimStoreFor } from "./store";
import { isDone } from "./TaskList";
import { localZone } from "./time";

/** The action ids of the item menus (`defaults/layout.kdl` `actions`). */
export const R10_PIM_ACTIONS = [
  "event.open",
  "event.edit",
  "event.duplicate",
  "event.delete",
  "contact.open",
  "contact.edit",
  "contact.compose",
  "contact.export",
  "contact.delete",
  "task.edit",
  "task.complete",
  "task.due-today",
  "task.delete",
] as const;

/** The action whose entries are the colour choices (a submenu, `menuSources`). */
const COLOR_MENU = "calendars.color";
/** One colour choice: `calendars.set-color "<palette id>"`. */
const SET_COLOR = "calendars.set-color";

/**
 * The answers to an invitation from its event's menu (the scheduling
 * actions answer the selected message's invitation).
 */
export const EVENT_ANSWER_ACTIONS = ["event.accept", "event.tentative", "event.decline"] as const;

/** The calendar list's menu actions (`context:calendar-list.calendar`). */
export const CALENDAR_MENU_ACTIONS = [
  "calendars.settings",
  "calendars.show",
  "calendars.hide",
  COLOR_MENU,
  SET_COLOR,
  "calendars.remove",
  "calendars.unsubscribe",
] as const;

function changeContext(ctx: ActionContext): ChangeContext {
  return {
    client: ctx.client,
    queryClient: ctx.queryClient,
    store: ctx.store,
    pim: pimStoreFor(ctx.store),
  };
}

/** Runs a write; a refusal becomes a problem toast (the menu is gone by then). */
async function reported(ctx: ActionContext, write: () => Promise<unknown>): Promise<void> {
  try {
    await write();
  } catch (error) {
    pimStoreFor(ctx.store)
      .getState()
      .pushToast({
        kind: "problem",
        id: `menu-${String(Date.now())}`,
        message: problemOf(error),
      });
  }
}

const eventOf = (ctx: ActionContext) => menuSubject(ctx.store, "event")?.instance ?? null;
const contactOf = (ctx: ActionContext) => menuSubject(ctx.store, "contact")?.contact ?? null;
const taskOf = (ctx: ActionContext) => menuSubject(ctx.store, "task")?.task ?? null;
const calendarOf = (ctx: ActionContext) => menuSubject(ctx.store, "calendar");

/** Enabled on a menu whose subject exists and passes `test`. */
function on<T>(
  subject: (ctx: ActionContext) => T | null,
  test: (item: T) => boolean = () => true,
): (ctx: ActionContext) => boolean {
  return (ctx) => {
    const item = subject(ctx);
    return item !== null && test(item);
  };
}

/** The contacts a contact's menu acts on: the selection when it holds the contact, else the contact. */
function contactTargets(ctx: ActionContext, id: string): string[] {
  const selected = pimStoreFor(ctx.store).getState().selectedContacts;
  return selected.includes(id) ? selected : [id];
}

const eventActions: Record<string, ActionHandler> = {
  /** The quick look (R7), as a click on the card opens it. */
  "event.open": {
    run: (ctx) => {
      const instance = eventOf(ctx);
      const element = menuElement(ctx.store);
      if (instance === null || element === null) return;
      const pim = pimStoreFor(ctx.store).getState();
      pim.select({ eventId: instance.event_id, recurrenceId: instance.recurrence_id });
      pim.setQuickLook({ instance, anchor: anchorOf(element) });
    },
    enabled: on(eventOf),
  },
  "event.edit": {
    run: (ctx) => {
      const instance = eventOf(ctx);
      if (instance !== null) openInstance(changeContext(ctx), instance);
    },
    enabled: on(eventOf),
  },
  /** The editor on a copy of the occurrence (saved only when the user saves it). */
  "event.duplicate": {
    run: async (ctx) => {
      const instance = eventOf(ctx);
      if (instance === null) return;
      const change = changeContext(ctx);
      await reported(ctx, async () => {
        const event = await getEvent(change, instance.event_id);
        const calendars = ctx.queryClient.getQueryData<Calendar[]>(pimKeys.calendars) ?? [];
        const calendar = calendars.find((c) => c.id === instance.calendar_id) ?? null;
        openDuplicate(change, event, instance, calendar, localZone());
      });
    },
    enabled: on(eventOf),
  },
  /** Deletes the occurrence (asking the scope of a recurring one); the undo notice offers it back. */
  "event.delete": {
    run: async (ctx) => {
      const instance = eventOf(ctx);
      if (instance !== null) await reported(ctx, () => requestDelete(changeContext(ctx), instance));
    },
    enabled: on(eventOf, (instance) => !instance.read_only),
  },
};

/**
 * Answers the menu's invitation for the whole series (the quick look's
 * default) and sends the reply. Offered when the user is an attendee (not
 * the organizer) of a writable event and answered otherwise.
 */
function answerEvent(response: InvitationResponse): ActionHandler {
  return {
    run: async (ctx) => {
      const instance = eventOf(ctx);
      if (instance === null) return;
      await reported(ctx, () =>
        scheduleWrite(ctx, {
          type: "RespondToInvitation",
          target: { type: "event", event_id: instance.event_id, recurrence_id: null },
          response,
          comment: null,
          send: true,
          calendar_id: null,
        }),
      );
    },
    enabled: on(
      eventOf,
      (instance) =>
        instance.my_status !== null &&
        !instance.read_only &&
        responseOfStatus(instance.my_status) !== response,
    ),
  };
}

const answerActions: Record<(typeof EVENT_ANSWER_ACTIONS)[number], ActionHandler> = {
  "event.accept": answerEvent("accept"),
  "event.tentative": answerEvent("tentative"),
  "event.decline": answerEvent("decline"),
};

const contactActions: Record<string, ActionHandler> = {
  "contact.open": {
    run: (ctx) => {
      const contact = contactOf(ctx);
      if (contact !== null) showContact(changeContext(ctx), contact.id);
    },
    enabled: on(contactOf),
  },
  "contact.edit": {
    run: (ctx) => {
      const contact = contactOf(ctx);
      if (contact !== null) editContact(changeContext(ctx), contact.id);
    },
    enabled: on(contactOf),
  },
  /** A new message to the contact's address. */
  "contact.compose": {
    run: async (ctx) => {
      const email = nonEmpty(contactOf(ctx)?.email);
      if (email === undefined) return;
      await startMailtoCompose(ctx, {
        to: [email],
        cc: [],
        bcc: [],
        subject: null,
        body: null,
        in_reply_to: null,
      });
    },
    enabled: on(contactOf, (contact) => nonEmpty(contact.email) !== undefined),
  },
  /** The export wizard on the contacts the menu acts on (one vCard file). */
  "contact.export": {
    run: (ctx) => {
      const contact = contactOf(ctx);
      if (contact === null) return;
      portabilityStoreFor(ctx.store).getState().setExportContacts(contactTargets(ctx, contact.id));
      ctx.store.getState().openWindow(EXPORT_DIALOG);
    },
    enabled: on(contactOf),
  },
  /** Asks first (R6), then deletes the selection holding the contact (the undo notice offers it back). */
  "contact.delete": {
    run: (ctx) => {
      const contact = contactOf(ctx);
      if (contact === null) return;
      const change = changeContext(ctx);
      askDeleteContacts(change, ctx.t, {
        ids: contactTargets(ctx, contact.id),
        name:
          nonEmpty(contact.display_name) ?? nonEmpty(contact.email) ?? ctx.t("pim-contact-unnamed"),
        onDeleted: () => {
          change.pim.getState().setSelectedContacts([]);
          change.pim.getState().showContact(null);
        },
      });
    },
    enabled: on(contactOf, (contact) => !contact.read_only),
  },
};

const taskActions: Record<string, ActionHandler> = {
  "task.edit": {
    run: (ctx) => {
      const task = taskOf(ctx);
      if (task !== null) editTask(changeContext(ctx), task);
    },
    enabled: on(taskOf),
  },
  "task.complete": {
    run: async (ctx) => {
      const task = taskOf(ctx);
      if (task !== null) await reported(ctx, () => completeTask(changeContext(ctx), task, true));
    },
    enabled: on(taskOf, (task) => !task.read_only && !isDone(task)),
  },
  "task.due-today": {
    run: async (ctx) => {
      const task = taskOf(ctx);
      if (task !== null) await reported(ctx, () => dueToday(changeContext(ctx), task, localZone()));
    },
    enabled: on(taskOf, (task) => !task.read_only && !isDone(task)),
  },
  "task.delete": {
    run: async (ctx) => {
      const task = taskOf(ctx);
      if (task !== null) await reported(ctx, () => deleteTask(changeContext(ctx), task));
    },
    enabled: on(taskOf, (task) => !task.read_only),
  },
};

/** Shows or hides the menu's calendar in the views. */
function showCalendar(visible: boolean): ActionHandler {
  return {
    run: async (ctx) => {
      const calendar = calendarOf(ctx)?.calendar;
      if (calendar === undefined) return;
      await reported(ctx, () =>
        saveCalendar(changeContext(ctx), calendar, { ...calendar.settings, visible }),
      );
    },
    enabled: on(calendarOf, ({ calendar }) => calendar.settings.visible !== visible),
  };
}

/** Removes or unsubscribes from the menu's calendar, after asking. */
function removeCalendar(removal: "delete" | "unsubscribe"): ActionHandler {
  return {
    run: (ctx) => {
      const calendar = calendarOf(ctx)?.calendar;
      if (calendar !== undefined) askRemoveCalendar(changeContext(ctx), calendar);
    },
    enabled: on(calendarOf, (subject) => subject.removal === removal),
  };
}

/** Opens the menu's calendar's settings. */
const calendarSettings: ActionHandler = {
  run: (ctx) => {
    const calendar = calendarOf(ctx)?.calendar;
    if (calendar !== undefined) editCalendarSettings(changeContext(ctx), calendar);
  },
  enabled: on(calendarOf),
};

const calendarActions: Record<string, ActionHandler> = {
  "calendars.settings": calendarSettings,
  "calendars.show": showCalendar(true),
  "calendars.hide": showCalendar(false),
  // The colour submenu (`menuSources`); run as an item, it opens the settings.
  [COLOR_MENU]: calendarSettings,
  /** `calendars.set-color "<palette id>"`: recolours the menu's calendar (a picked colour). */
  [SET_COLOR]: {
    run: async (ctx, args) => {
      const calendar = calendarOf(ctx)?.calendar;
      const color = CALENDAR_COLORS.find((c) => c.id === args[0]);
      if (calendar === undefined || color === undefined) return;
      await reported(ctx, () =>
        saveCalendar(changeContext(ctx), calendar, {
          ...calendar.settings,
          color: color.value,
          // Picked in Nail (R14, ADR 0278).
          color_picked: true,
        }),
      );
    },
    enabled: (ctx, args) =>
      calendarOf(ctx) !== null && CALENDAR_COLORS.some((c) => c.id === args[0]),
  },
  "calendars.remove": removeCalendar("delete"),
  "calendars.unsubscribe": removeCalendar("unsubscribe"),
};

/** Handlers of {@link R10_PIM_ACTIONS}, {@link EVENT_ANSWER_ACTIONS} and {@link CALENDAR_MENU_ACTIONS}. */
export const r10PimActions: Record<string, ActionHandler> = {
  ...eventActions,
  ...answerActions,
  ...contactActions,
  ...taskActions,
  ...calendarActions,
};

/**
 * The colour choices of a calendar's menu: one entry per palette colour,
 * the current one with a check and named as the current one.
 */
const calendarColorSource: MenuSource = {
  load: (ctx) => {
    const calendar = calendarOf(ctx)?.calendar;
    if (calendar === undefined) return Promise.resolve([]);
    const current = paletteColorOf(calendar.settings.color)?.id ?? null;
    return Promise.resolve(
      CALENDAR_COLORS.map((color): ResolvedMenuEntry => {
        const name = ctx.t(`pim-color-${color.id}`);
        const chosen = color.id === current;
        return {
          type: "action",
          action: SET_COLOR,
          args: [color.id],
          label: literalMenuLabel(
            chosen ? ctx.t("pim-menus-color-current", { color: name }) : name,
          ),
          icon: chosen ? "check" : null,
          shortcut: null,
        };
      }),
    );
  },
};

/**
 * The menus' actions are not in the command palette: they act on the item
 * a menu was opened on and do nothing elsewhere (titles: their layout
 * labels, `pim-menus-action-<id with dashes>`).
 */
export const pimMenuActionInfo: Readonly<Record<string, ActionInfo>> = Object.fromEntries(
  [...R10_PIM_ACTIONS, ...EVENT_ANSWER_ACTIONS, ...CALENDAR_MENU_ACTIONS].map((id) => [
    id,
    { title: `pim-menus-action-${id.replace(".", "-")}`, hidden: true },
  ]),
);

/** Menu sources of the PIM menus (`Feature.menuSources`). */
export const pimMenuSources: Record<string, MenuSource> = { [COLOR_MENU]: calendarColorSource };
