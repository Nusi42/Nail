import { expect, test, type Locator, type Page } from "@playwright/test";
import { nailPerTest } from "../support/nail";
import { eventChip } from "../support/calendar";
import { startNewEvent } from "../support/eventEditor";
import { openMail } from "../support/views";

/**
 * Wave R9 P3 (ADR 0259): the user's own calendar changes show an Undo
 * notice like a mail action ("Event deleted.", Undo) and Undo writes the
 * previous version back through the core.
 */
const server = nailPerTest({ seed: "demo" });

/** The undo notice of a calendar, contact or task change. */
const pimNotice = (page: Page) =>
  page.locator('[data-part="mail-actions.toast"][data-source="pim"]');

/** Creates the event `title` from the agenda; the calendar. */
async function createEvent(page: Page, title: string): Promise<Locator> {
  await openMail(page, server.url);
  const { calendar, editor } = await startNewEvent(page, title);
  await editor.getByRole("button", { name: "Save" }).click();
  await expect(editor).toBeHidden();
  await expect(pimNotice(page)).toHaveText(/Event created\./);
  await expect(eventChip(calendar, title)).toBeVisible();
  return calendar;
}

/** Undoes from the notice and waits for "Undone.". */
async function undoFromNotice(page: Page): Promise<void> {
  await pimNotice(page).getByRole("button", { name: "Undo" }).click();
  await expect(page.locator('[data-part="mail-actions.toast"]')).toHaveText(/Undone\./);
}

test("a deleted event comes back from the notice", async ({ page }) => {
  const calendar = await createEvent(page, "Dentist");
  await eventChip(calendar, "Dentist").dblclick();
  const editor = page.getByRole("dialog", { name: "Event", exact: true });
  await editor.getByRole("button", { name: "Delete…", exact: true }).click();
  const question = page.getByRole("dialog", { name: "Delete event" });
  await question.getByRole("button", { name: "Delete event" }).click();
  await expect(pimNotice(page)).toHaveText(/Event deleted\./);
  await expect(pimNotice(page)).toHaveAttribute("data-action", "event-deleted");
  await expect(eventChip(calendar, "Dentist")).toHaveCount(0);

  await undoFromNotice(page);
  await expect(eventChip(calendar, "Dentist")).toBeVisible();
});

test("a changed event gets its previous version back", async ({ page }) => {
  const calendar = await createEvent(page, "Yoga");
  await eventChip(calendar, "Yoga").dblclick();
  const editor = page.getByRole("dialog", { name: "Event", exact: true });
  await editor.getByLabel("Title", { exact: true }).fill("Pilates");
  await editor.getByRole("button", { name: "Save" }).click();
  await expect(editor).toBeHidden();
  await expect(pimNotice(page)).toHaveText(/Event changed\./);
  await expect(eventChip(calendar, "Pilates")).toBeVisible();

  await undoFromNotice(page);
  await expect(eventChip(calendar, "Yoga")).toBeVisible();
  await expect(eventChip(calendar, "Pilates")).toHaveCount(0);
});
