import { readFileSync } from "node:fs";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { eventChip, openCalendar } from "../support/calendar";
import { deliver, repliedWith, request } from "../support/invitations";
import { nailPerTest } from "../support/nail";
import { DEMO_MULTI_CONVERSATIONS, openMail, showView } from "../support/views";

/**
 * Wave R10 P3 (ADR 0264): the calendar, contacts and tasks right-click
 * menus come from `layout.kdl` (`context:calendar.event`,
 * `context:contacts.row`, `context:tasks.row`,
 * `context:calendar-list.calendar`), against `nail serve --seed
 * demo-multi`: each opens from a right-click and from the keyboard with
 * the item's entries, Duplicate copies an event, Accept answers an
 * invitation, Due today and Mark as complete change a task, a calendar's
 * menu recolours it.
 */

const server = nailPerTest({ seed: "demo-multi" });

/** The open menu named `name`. */
const menuNamed = (page: Page, name: string) => page.getByRole("menu", { name, exact: true });

const openApp = (page: Page) => openMail(page, server.url, { rows: DEMO_MULTI_CONVERSATIONS });

/** Right-clicks `item` and answers its menu `name`. */
async function rightClick(page: Page, item: Locator, name: string): Promise<Locator> {
  await item.click({ button: "right" });
  const menu = menuNamed(page, name);
  await expect(menu).toBeVisible();
  return menu;
}

/** Focuses `item`, opens its menu `name` with Shift+F10 and closes it with Escape. */
async function keyboardMenu(page: Page, item: Locator, name: string, first: string): Promise<void> {
  await item.focus();
  await page.keyboard.press("Shift+F10");
  const menu = menuNamed(page, name);
  await expect(menu.getByRole("menuitem", { name: first, exact: true })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(menu).toBeHidden();
  await expect(item).toBeFocused();
}

test("an event's menu opens from the pointer and the keyboard; Duplicate copies the event", async ({
  page,
}) => {
  await openApp(page);
  const calendar = await openCalendar(page, { agenda: true });
  const review = eventChip(calendar, "Quarterly review");
  const menu = await rightClick(page, review, "Event actions");
  await expect(menu.getByRole("menuitem")).toHaveText([
    "Open",
    "Edit…",
    "Duplicate",
    "Print the event…",
    "Delete",
  ]);
  await expect(menu.getByRole("menuitem", { name: "Open" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(menu).toBeHidden();
  await keyboardMenu(page, review, "Event actions", "Open");

  await (
    await rightClick(page, review, "Event actions")
  )
    .getByRole("menuitem", { name: "Duplicate" })
    .click();
  const editor = page.getByRole("dialog", { name: "Event", exact: true });
  await expect(editor.getByLabel("Title", { exact: true })).toHaveValue("Quarterly review");
  await editor.getByRole("button", { name: "Save" }).click();
  await expect(editor).toBeHidden();
  await expect(calendar.getByRole("button", { name: /^Quarterly review,/ })).toHaveCount(2);
});

test("an invitation is accepted from its event's menu", async ({ page }) => {
  await openApp(page);
  const uid = "e2e-r10-menu@example.org";
  await deliver(server, page, request(uid, "Menu review", 1), "Menu review");
  const calendar = await openCalendar(page, { agenda: true });
  const menu = await rightClick(page, eventChip(calendar, "Menu review"), "Event actions");
  await expect(menu.getByRole("menuitem")).toHaveText([
    "Open",
    "Edit…",
    "Accept",
    "Maybe",
    "Decline",
    "Duplicate",
    "Print the event…",
    "Delete",
  ]);
  await menu.getByRole("menuitem", { name: "Accept" }).click();
  await expect.poll(() => repliedWith(server, "ACCEPTED", uid), { timeout: 40_000 }).toBe(true);
});

test("a contact's menu opens from the pointer and the keyboard", async ({ page }) => {
  await openApp(page);
  const contacts = await showView(page, "Contacts");
  const grace = contacts.getByRole("option", { name: /Grace Hopper/ }).first();
  const menu = await rightClick(page, grace, "Contact actions");
  await expect(menu.getByRole("menuitem")).toHaveText([
    "Open",
    "Edit…",
    "New message",
    "Merge contacts",
    "Export vCard…",
    "Delete…",
  ]);
  await expect(menu.getByRole("menuitem", { name: "Open" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(menu).toBeHidden();
  await expect(grace).toBeFocused();
  await keyboardMenu(page, grace, "Contact actions", "Open");
  await (
    await rightClick(page, grace, "Contact actions")
  )
    .getByRole("menuitem", { name: "Edit…" })
    .click();
  await expect(page.getByRole("dialog", { name: "Contact", exact: true })).toBeVisible();
});

test("Export vCard… writes the contact into one vCard file", async ({ page }, testInfo) => {
  await openApp(page);
  const contacts = await showView(page, "Contacts");
  const grace = contacts.getByRole("option", { name: /Grace Hopper/ }).first();
  await (
    await rightClick(page, grace, "Contact actions")
  )
    .getByRole("menuitem", { name: "Export vCard…" })
    .click();
  const dialog = page.getByRole("dialog", { name: "Export" });
  await expect(dialog.getByRole("radio", { name: "The chosen contacts" })).toBeChecked();
  const file = testInfo.outputPath("grace.vcf");
  await dialog.getByLabel("Save as").fill(file);
  await dialog.getByRole("button", { name: "Export", exact: true }).click();
  await expect(dialog.getByText(/^Export: Done/)).toBeVisible({ timeout: 20_000 });
  const text = readFileSync(file, "utf8");
  expect(text.match(/BEGIN:VCARD/g)).toHaveLength(1);
  expect(text).toContain("Grace Hopper");
});

test("a task's menu makes it due today and completes it", async ({ page }) => {
  await openApp(page);
  const tasks = await showView(page, "Tasks");
  // The quick "add a task" field.
  await tasks.getByRole("textbox", { name: /^Add a task to / }).fill("Water the plants");
  await page.keyboard.press("Enter");
  const task = tasks.getByRole("treeitem", { name: /Water the plants/ });
  await keyboardMenu(page, task, "Task actions", "Edit…");
  const menu = await rightClick(page, task, "Task actions");
  await expect(menu.getByRole("menuitem")).toHaveText([
    "Edit…",
    "Mark as complete",
    "Due today",
    "Delete",
  ]);
  await expect(task.locator('[data-part="task-list.due"]')).toHaveCount(0);
  await menu.getByRole("menuitem", { name: "Due today" }).click();
  await expect(task.locator('[data-part="task-list.due"]')).toBeVisible();
  await (
    await rightClick(page, task, "Task actions")
  )
    .getByRole("menuitem", { name: "Mark as complete" })
    .click();
  await expect(task).toBeHidden();
});

test("a calendar's menu opens from its … button, a right-click and the keyboard", async ({
  page,
}) => {
  await openApp(page);
  const calendar = await openCalendar(page);
  const row = calendar.locator('[data-part="calendar-list.item"]').first();
  const button = row.getByRole("button", { name: /^Actions for / });
  await button.click();
  const menu = menuNamed(page, "Calendar actions");
  await expect(menu.getByRole("menuitem").nth(0)).toHaveText("Settings…");
  await expect(menu.getByRole("menuitem").nth(1)).toHaveText("Hide in the calendar");
  await expect(menu.getByRole("menuitem").nth(2)).toHaveText("Colour");
  await page.keyboard.press("Escape");
  await expect(menu).toBeHidden();
  await keyboardMenu(page, row.getByRole("checkbox"), "Calendar actions", "Settings…");

  await (
    await rightClick(page, row, "Calendar actions")
  )
    .getByRole("menuitem", { name: "Colour" })
    .hover();
  await menuNamed(page, "Colour").getByRole("menuitem", { name: "Purple" }).click();
  await expect(menu).toBeHidden();
  // The colour submenu shows the new colour as the current one.
  await button.click();
  await menu.getByRole("menuitem", { name: "Colour" }).hover();
  await expect(
    menuNamed(page, "Colour").getByRole("menuitem", { name: "Purple (current)" }),
  ).toBeVisible();
  await page.keyboard.press("Escape");
});
