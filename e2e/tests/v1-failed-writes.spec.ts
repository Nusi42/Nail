import { expect, test, type Page } from "@playwright/test";
import { control, nailPerTest } from "../support/nail";
import {
  folderMenuItem,
  opsItem,
  showView,
  windowSelector,
  workFolderRow,
  refreshList,
} from "../support/views";
import { unsavedPrompt } from "../support/windowTour";

/**
 * Failed folder changes in the status bar (ADR 0285): the server refuses a
 * new folder because one of that name was made there meanwhile. The status
 * bar says so with Retry and Dismiss; Retry creates the folder once the name
 * is free, Dismiss gives it up and shows what the server has.
 */

const server = nailPerTest({ seed: "demo-multi" });

test.describe.configure({ timeout: 120_000 });

const nameWindow = (page: Page) => page.locator(windowSelector("folder-name"));

async function serverMailboxes(): Promise<string[]> {
  const list = await control<{ name: string }[]>(server, "imap-mailboxes", { account: "work" });
  return list.map((m) => m.name);
}

test.beforeEach(async ({ page }) => {
  await page.goto(server.url);
  await showView(page, "Mail");
});

/**
 * New subfolder `name` of the Work account's Archive, which the server
 * refuses: another client creates it there while the name is typed.
 */
async function refusedFolder(page: Page, name: string): Promise<void> {
  const archive = workFolderRow(page, "Archive");
  await expect(archive).toBeVisible({ timeout: 30_000 });
  await folderMenuItem(page, archive, "New subfolder…");
  await nameWindow(page).getByRole("textbox", { name: "Name" }).fill(name);
  await expect(opsItem(page)).toHaveCount(0);
  await control(server, "imap-create-mailbox", { account: "work", mailbox: `Archive/${name}` });
  await nameWindow(page).getByRole("button", { name: "Create" }).click();
  await expect(opsItem(page)).toHaveAttribute("data-state", "error", { timeout: 60_000 });
  await expect(opsItem(page)).toContainText(/A folder change could not be saved: \S/);
  await nameWindow(page).getByRole("button", { name: "Cancel" }).click();
  await unsavedPrompt(page).getByRole("button", { name: "Don't save" }).click();
  await expect(nameWindow(page)).toHaveCount(0);
}

test("Retry creates the refused folder once its name is free", async ({ page }) => {
  await refusedFolder(page, "Clients");
  // Still taken: the failure stays.
  await opsItem(page).getByRole("button", { name: "Retry" }).click();
  await expect(opsItem(page)).toHaveAttribute("data-state", "error", { timeout: 30_000 });

  // The other client's folder shows with the next synchronization; renaming
  // it frees the name. That change of another folder leaves the failure.
  await refreshList(page);
  const clients = workFolderRow(page, "Clients");
  await expect(clients).toBeVisible({ timeout: 60_000 });
  await folderMenuItem(page, clients, "Rename folder…");
  await nameWindow(page).getByRole("textbox", { name: "Name" }).fill("Former clients");
  await nameWindow(page).getByRole("button", { name: "Save" }).click();
  await expect.poll(serverMailboxes, { timeout: 30_000 }).toContain("Archive/Former clients");
  await expect(opsItem(page)).toHaveAttribute("data-state", "error");

  await opsItem(page).getByRole("button", { name: "Retry" }).click();
  await expect(opsItem(page)).toHaveCount(0, { timeout: 30_000 });
  expect(await serverMailboxes()).toContain("Archive/Clients");
  await expect(workFolderRow(page, "Clients")).toBeVisible();
});

test("Dismiss gives the refused folder up and shows the server's, also after a reload", async ({
  page,
}) => {
  await refusedFolder(page, "Suppliers");
  // The core keeps the failure, not the page.
  await page.reload();
  await expect(opsItem(page)).toHaveAttribute("data-state", "error", { timeout: 30_000 });
  await opsItem(page).getByRole("button", { name: "Dismiss" }).click();
  await expect(opsItem(page)).toHaveCount(0, { timeout: 30_000 });
  // Dismissing synchronizes the account: the folder tree equals the server's.
  await expect(workFolderRow(page, "Suppliers")).toBeVisible({ timeout: 60_000 });
  expect((await serverMailboxes()).filter((m) => m === "Archive/Suppliers")).toHaveLength(1);
});
