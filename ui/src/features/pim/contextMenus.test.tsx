/**
 * Right-click menus of PIM items (R8, ADR 0251; from `layout.kdl` since
 * R10, ADR 0264) against the mock core: events in the calendar views,
 * contacts in the contact list, tasks in the task list and calendars in
 * the calendar list. A right-click opens the item's layout menu at the
 * pointer (the app's own handler stays away), Shift+F10 and the menu key
 * open it from the keyboard on its first item, Escape gives the focus back
 * to the item; the entries run the item's actions, and entries that do not
 * apply to the item are left out.
 */
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { userAddresses } from "../../api/mockAccounts";
import { createEnv, settleQueries, widget, type Env } from "../../test/harness";
import { must } from "../../test/must";
import { EXPORT_DIALOG, portabilityStoreFor } from "../portability";
import { PRINT_DIALOG } from "../print";
import { undoNoticeStoreFor } from "../undo/store";
import { renderWithMenus } from "./menuTesting";
import {
  CALENDAR_SETTINGS_DIALOG,
  CONTACT_DIALOG,
  DELETE_CONTACTS_DIALOG,
  EVENT_DIALOG,
  MERGE_DIALOG,
  REMOVE_CALENDAR_DIALOG,
  TASK_DIALOG,
} from "./names";
import { pimStoreFor } from "./store";
import { dateString, localZone, todayIn } from "./time";

const pimOf = (env: Env) => env.transport.data.features.pim;
const windows = (env: Env) => env.store.getState().windows;

/** Right-clicks `element` and answers the menu that opened. */
async function rightClick(
  element: HTMLElement,
  name?: string,
  shiftKey = false,
): Promise<HTMLElement> {
  const event = fireEvent.contextMenu(element, { clientX: 40, clientY: 60, button: 2, shiftKey });
  // Handled: the app's one contextmenu handler leaves it alone (ADR 0184).
  expect(event).toBe(false);
  return screen.findByRole("menu", name === undefined ? {} : { name });
}

/** The open menu's item names. */
function menuItems(menu: HTMLElement): string[] {
  return within(menu)
    .getAllByRole("menuitem")
    .map((item) => item.textContent);
}

/** Puts the focus on `element` (its focus handler updates the store). */
const focus = (element: HTMLElement) => {
  act(() => {
    element.focus();
  });
};

/** A fresh env with the `kind` widget and its menus; answers the env and the item named `name`. */
async function listWith(kind: string, role: "option" | "treeitem", name: RegExp) {
  const env = createEnv();
  renderWithMenus(widget(kind), env);
  return { env, item: await screen.findByRole(role, { name }) };
}

/** The day view with the demo's lunch. */
async function dayWithLunch(env: Env): Promise<HTMLElement> {
  renderWithMenus(widget("calendar", { options: { view: "day" } }), env);
  const lunch = await screen.findByRole("button", { name: /Lunch with Grace/ });
  await settleQueries(env);
  return lunch;
}

describe("right-click menus of events", () => {
  it("come from the layout: Open, Edit, Duplicate, Print, Delete; Edit opens the editor", async () => {
    const user = userEvent.setup({ delay: null });
    const env = createEnv();
    const lunch = await dayWithLunch(env);
    const menu = await rightClick(lunch, "Event actions");
    // Not an invitation: no answers.
    expect(menuItems(menu)).toEqual(["Open", "Edit…", "Duplicate", "Print the event…", "Delete"]);
    // The event is the selected one, as after a click.
    expect(pimStoreFor(env.store).getState().selected?.eventId).toBe("ev-lunch");
    await user.click(within(menu).getByRole("menuitem", { name: "Edit…" }));
    expect(windows(env)).toContain(EVENT_DIALOG);
    expect(pimStoreFor(env.store).getState().eventEditor).toMatchObject({
      mode: "edit",
      eventId: "ev-lunch",
    });
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("Shift+right-click appends Customize this menu…, as everywhere", async () => {
    const env = createEnv();
    const lunch = await dayWithLunch(env);
    const menu = await rightClick(lunch, "Event actions", true);
    expect(menuItems(menu).at(-1)).toBe("Customize this menu…");
  });

  it("Shift+F10 opens the menu on its first item, Escape returns to the card, Delete deletes", async () => {
    const user = userEvent.setup({ delay: null });
    const env = createEnv();
    const lunch = await dayWithLunch(env);
    focus(lunch);
    await user.keyboard("{Shift>}{F10}{/Shift}");
    const menu = await screen.findByRole("menu", { name: "Event actions" });
    expect(within(menu).getByRole("menuitem", { name: "Open" })).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).toBeNull();
    expect(lunch).toHaveFocus();
    await user.click(within(await rightClick(lunch)).getByRole("menuitem", { name: "Delete" }));
    await waitFor(() => {
      expect(pimOf(env).events.some((e) => e.id === "ev-lunch")).toBe(false);
    });
    // R9: the deletion can be undone.
    expect(undoNoticeStoreFor(env.store).getState().notice).toMatchObject({ source: "pim" });
  });

  it("the menu key opens it under the card, on its first item", async () => {
    const env = createEnv();
    const lunch = await dayWithLunch(env);
    focus(lunch);
    // A keyboard `contextmenu` has no pointer position.
    fireEvent.contextMenu(lunch, { clientX: 0, clientY: 0, button: 0 });
    const menu = await screen.findByRole("menu", { name: "Event actions" });
    expect(within(menu).getByRole("menuitem", { name: "Open" })).toHaveFocus();
  });

  it("the agenda's entries have the same menu; Open shows the quick look", async () => {
    const user = userEvent.setup({ delay: null });
    const env = createEnv();
    renderWithMenus(widget("calendar", { options: { view: "agenda" } }), env);
    const lunch = must((await screen.findAllByRole("button", { name: /^Lunch with Grace/ }))[0]);
    await settleQueries(env);
    const menu = await rightClick(lunch, "Event actions");
    await user.click(within(menu).getByRole("menuitem", { name: "Open" }));
    expect(pimStoreFor(env.store).getState().quickLook?.instance.event_id).toBe("ev-lunch");
  });

  it("a read-only event's menu has no Delete", async () => {
    const env = createEnv();
    must(pimOf(env).events.find((e) => e.id === "ev-lunch")).read_only = true;
    const lunch = await dayWithLunch(env);
    expect(menuItems(await rightClick(lunch))).not.toContain("Delete");
  });

  it("Duplicate opens the editor on a copy without the people", async () => {
    const user = userEvent.setup({ delay: null });
    const env = createEnv();
    const lunch = await dayWithLunch(env);
    await user.click(within(await rightClick(lunch)).getByRole("menuitem", { name: "Duplicate" }));
    await waitFor(() => {
      expect(windows(env)).toContain(EVENT_DIALOG);
    });
    const editor = must(pimStoreFor(env.store).getState().eventEditor);
    expect(editor).toMatchObject({ mode: "new", calendarId: "cal-personal" });
    expect(editor).toMatchObject({
      fields: { title: "Lunch with Grace", location: "Canteen", organizer: null, attendees: [] },
    });
    const original = must(pimOf(env).events.find((e) => e.id === "ev-lunch"));
    expect(editor).toMatchObject({ start: original.fields.start, end: original.fields.end });
  });

  it("Print opens the print dialog for the event", async () => {
    const user = userEvent.setup({ delay: null });
    const env = createEnv();
    const lunch = await dayWithLunch(env);
    await user.click(
      within(await rightClick(lunch)).getByRole("menuitem", { name: "Print the event…" }),
    );
    expect(windows(env)).toContain(PRINT_DIALOG);
  });

  it("an invitation offers the answers it does not have yet; Accept answers it", async () => {
    const user = userEvent.setup({ delay: null });
    const env = createEnv();
    const lunch = must(pimOf(env).events.find((e) => e.id === "ev-lunch"));
    lunch.fields.organizer = { email: "grace@example.org", name: "Grace" };
    lunch.fields.attendees = [
      {
        email: must(userAddresses(env.transport.data)[0]),
        name: null,
        role: "required",
        status: "needs-action",
        kind: "individual",
        rsvp: true,
        delegated_to: [],
        delegated_from: [],
      },
    ];
    const card = await dayWithLunch(env);
    const menu = await rightClick(card);
    expect(menuItems(menu)).toEqual([
      "Open",
      "Edit…",
      "Accept",
      "Maybe",
      "Decline",
      "Duplicate",
      "Print the event…",
      "Delete",
    ]);
    await user.click(within(menu).getByRole("menuitem", { name: "Accept" }));
    await waitFor(() => {
      expect(lunch.fields.attendees[0]?.status).toBe("accepted");
    });
    await settleQueries(env);
    expect(menuItems(await rightClick(card))).not.toContain("Accept");
  });
});

describe("right-click menus of contacts", () => {
  it("Open shows the card, Edit opens the editor, New message writes to the contact, Delete asks", async () => {
    const user = userEvent.setup({ delay: null });
    const { env, item: ada } = await listWith("contact-list", "option", /Ada Lovelace/);
    const id = must(ada.dataset.contact);
    const menu = await rightClick(ada, "Contact actions");
    expect(menuItems(menu)).toEqual([
      "Open",
      "Edit…",
      "New message",
      "Merge contacts",
      "Export vCard…",
      "Delete…",
    ]);
    // The contact is the selection now.
    expect(pimStoreFor(env.store).getState().selectedContacts).toEqual([id]);
    await user.click(within(menu).getByRole("menuitem", { name: "Open" }));
    expect(pimStoreFor(env.store).getState().contactId).toBe(id);
    await user.click(within(await rightClick(ada)).getByRole("menuitem", { name: "Edit…" }));
    expect(windows(env)).toContain(CONTACT_DIALOG);
    await user.click(within(await rightClick(ada)).getByRole("menuitem", { name: "New message" }));
    await waitFor(() => {
      const composers = Object.values(env.store.getState().composers);
      expect(composers.some((c) => c.to.includes("ada@"))).toBe(true);
    });
    await user.click(within(await rightClick(ada)).getByRole("menuitem", { name: "Delete…" }));
    // The shared delete question opens; nothing is deleted yet.
    expect(windows(env)).toContain(DELETE_CONTACTS_DIALOG);
    expect(pimOf(env).contacts.some((c) => c.id === id)).toBe(true);
  });

  it("Shift+F10 on the focused contact; Merge acts on the selection", async () => {
    const user = userEvent.setup({ delay: null });
    const { env, item: ada } = await listWith("contact-list", "option", /Ada Lovelace/);
    const grace = await screen.findByRole("option", { name: /Grace Hopper/ });
    await user.click(ada);
    await user.keyboard("{Control>}");
    await user.click(grace);
    await user.keyboard("{/Control}");
    const selected = pimStoreFor(env.store).getState().selectedContacts;
    expect(selected).toHaveLength(2);
    focus(grace);
    await user.keyboard("{Shift>}{F10}{/Shift}");
    const menu = await screen.findByRole("menu", { name: "Contact actions" });
    expect(within(menu).getByRole("menuitem", { name: "Open" })).toHaveFocus();
    await user.click(within(menu).getByRole("menuitem", { name: "Merge contacts" }));
    expect(windows(env)).toContain(MERGE_DIALOG);
    expect(pimStoreFor(env.store).getState().mergeIds).toEqual(selected);
    // Export vCard… opens the export wizard on the selection.
    await user.click(
      within(await rightClick(grace)).getByRole("menuitem", { name: "Export vCard…" }),
    );
    expect(windows(env)).toContain(EXPORT_DIALOG);
    expect(portabilityStoreFor(env.store).getState().exportContacts).toEqual(selected);
  });
});

describe("right-click menus of tasks", () => {
  it("Edit, Mark as complete, Due today and Delete; Shift+F10 on the focused task", async () => {
    const user = userEvent.setup({ delay: null });
    const { env, item: groceries } = await listWith("task-list", "treeitem", /Buy groceries/);
    focus(groceries);
    await user.keyboard("{Shift>}{F10}{/Shift}");
    const menu = await screen.findByRole("menu", { name: "Task actions" });
    expect(menuItems(menu)).toEqual(["Edit…", "Mark as complete", "Due today", "Delete"]);
    await user.click(within(menu).getByRole("menuitem", { name: "Edit…" }));
    expect(windows(env)).toContain(TASK_DIALOG);
    const task = () => must(pimOf(env).tasks.find((t) => t.id === "tk-groceries"));
    await user.click(
      within(await rightClick(groceries)).getByRole("menuitem", { name: "Due today" }),
    );
    await waitFor(() => {
      expect(task().fields.due).toEqual({
        type: "date",
        date: dateString(todayIn(localZone())),
      });
    });
    await user.click(
      within(await rightClick(groceries)).getByRole("menuitem", { name: "Mark as complete" }),
    );
    await waitFor(() => {
      expect(task().fields.status).toBe("completed");
    });
  });

  it("Delete deletes the task and offers Undo", async () => {
    const user = userEvent.setup({ delay: null });
    const { env, item: groceries } = await listWith("task-list", "treeitem", /Buy groceries/);
    await user.click(within(await rightClick(groceries)).getByRole("menuitem", { name: "Delete" }));
    await waitFor(() => {
      expect(pimOf(env).tasks.some((t) => t.id === "tk-groceries")).toBe(false);
    });
    expect(undoNoticeStoreFor(env.store).getState().notice).toMatchObject({
      action: "task-deleted",
    });
  });
});

describe("right-click menus of the calendar list", () => {
  it("the … button and a right-click open the calendar's menu; it recolours and shows", async () => {
    const user = userEvent.setup({ delay: null });
    const env = createEnv();
    for (const c of pimOf(env).calendars) if (c.id === "cal-personal") c.settings.visible = false;
    renderWithMenus(widget("calendar-list"), env);
    const button = await screen.findByRole("button", { name: "Actions for Personal" });
    await settleQueries(env);
    button.focus();
    await user.keyboard("{ArrowDown}");
    const menu = await screen.findByRole("menu", { name: "Calendar actions" });
    expect(button).toHaveAttribute("aria-expanded", "true");
    expect(menuItems(menu)).toEqual(["Settings…", "Show in the calendar", "Colour", "Remove…"]);
    expect(within(menu).getByRole("menuitem", { name: "Settings…" })).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).toBeNull();
    expect(button).toHaveFocus();
    expect(button).toHaveAttribute("aria-expanded", "false");

    const row = must(button.closest<HTMLElement>('[data-part="calendar-list.item"]'));
    await user.hover(within(await rightClick(row)).getByRole("menuitem", { name: "Colour" }));
    const colours = await screen.findByRole("menu", { name: "Colour" });
    await user.click(within(colours).getByRole("menuitem", { name: "Purple" }));
    await waitFor(() => {
      expect(pimOf(env).calendars.find((c) => c.id === "cal-personal")?.settings).toMatchObject({
        color: "#9333ea",
        // A colour picked from the menu counts as picked (R14).
        color_picked: true,
      });
    });
    await settleQueries(env);
    await user.hover(within(await rightClick(row)).getByRole("menuitem", { name: "Colour" }));
    expect(
      within(await screen.findByRole("menu", { name: "Colour" })).getByRole("menuitem", {
        name: "Purple (current)",
      }),
    ).toBeInTheDocument();
    fireEvent.pointerDown(document.body);
    await user.click(
      within(await rightClick(row)).getByRole("menuitem", { name: "Show in the calendar" }),
    );
    await waitFor(() => {
      expect(pimOf(env).calendars.find((c) => c.id === "cal-personal")?.settings.visible).toBe(
        true,
      );
    });
  });

  it("offers settings, unsubscribing for a subscription, and asks before removing", async () => {
    const user = userEvent.setup({ delay: null });
    const env = createEnv();
    renderWithMenus(widget("calendar-list"), env);
    await user.click(await screen.findByRole("button", { name: "Actions for Public holidays" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Unsubscribe…" })).toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Remove…" })).toBeNull();
    await user.click(within(menu).getByRole("menuitem", { name: "Settings…" }));
    expect(windows(env)).toContain(CALENDAR_SETTINGS_DIALOG);
    await user.click(screen.getByRole("button", { name: "Actions for Personal" }));
    await user.click(await screen.findByRole("menuitem", { name: "Remove…" }));
    expect(windows(env)).toContain(REMOVE_CALENDAR_DIALOG);
    expect(pimStoreFor(env.store).getState().removeCalendarId).toBe("cal-personal");
  });
});
