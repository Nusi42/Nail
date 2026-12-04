import { expect, test, type Page } from "@playwright/test";
import { control, nailPerTest, serverMessages } from "../support/nail";
import { saveSettings } from "../support/settings";
import {
  accountSectionNamed,
  messageRow,
  messageRows,
  openMail,
  openSettingsTab,
  sectionInbox,
  selectInTrash,
  showView,
} from "../support/views";

/**
 * R10 (ADR 0264): the folder pane menu's new actions in web mode against
 * `--seed demo-multi` — Mark all as read (one change, no question, Undo
 * restores), Empty Trash (asks, says it is permanent, the server's Trash
 * is empty afterwards), the junk filter on demand on a folder (moves
 * the junk it finds, Undo brings it back) and the favorites toggle.
 */

const server = nailPerTest({ seed: "demo-multi" });

const toast = (page: Page) => page.locator('[data-part="mail-actions.toast"]');
const work = (page: Page) => accountSectionNamed(page, "Work");
const workFolder = (page: Page, role: string) =>
  work(page).locator(`[data-part="folder-tree.item"][data-role="${role}"]`).first();
const unreadCount = (page: Page) =>
  sectionInbox(work(page)).locator('[data-part="folder-tree.item.unread-count"]');

/** Runs `item` of the right-click menu of a folder row. */
async function folderMenu(page: Page, role: string, item: string | RegExp): Promise<void> {
  await workFolder(page, role).click({ button: "right" });
  await page.getByRole("menu").getByRole("menuitem", { name: item }).click();
}

/** The subjects in a mailbox of the work account's server. */
const subjectsIn = async (mailbox: string) =>
  (await serverMessages(server, mailbox)).map((m) => m.subject);

/** Settings → Junk mail: the filter is ready after one verdict of each kind. */
async function trainAfterOne(page: Page): Promise<void> {
  const form = (await openSettingsTab(page, "Junk mail")).locator('[data-part="junk-settings"]');
  await form.getByRole("spinbutton", { name: "Training needed" }).fill("1");
  await saveSettings(page);
  await expect(form.getByText("Saved.", { exact: true })).toBeVisible();
  await showView(page, "Mail");
}

const OLD_SPAM = "Another lottery winner";

function deliver(subject: string, body: string, id: string) {
  return control(server, "imap-deliver", {
    raw: `From: Someone <someone@example.net>\r\nTo: ada@work.example\r\nSubject: ${subject}\r\nMessage-ID: <${id}@example.net>\r\n\r\n${body}\r\n`,
  });
}

test("Mark all as read marks a folder at once, and Undo restores it", async ({ page }) => {
  await openMail(page, server.url);
  await expect(unreadCount(page)).toBeVisible();
  const before = Number(await unreadCount(page).textContent());
  expect(before).toBeGreaterThan(0);

  await folderMenu(page, "inbox", "Mark all as read");
  // No question: one change, reported with Undo.
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(toast(page)).toContainText(/marked as read/);
  await expect(unreadCount(page)).toHaveCount(0);
  await expect
    .poll(
      async () =>
        (await serverMessages(server, "INBOX")).filter((m) => !m.flags.includes("\\Seen")).length,
    )
    .toBe(0);

  await toast(page).getByRole("button", { name: "Undo" }).click();
  await expect(unreadCount(page)).toHaveText(String(before), { timeout: 20_000 });
  await expect
    .poll(
      async () =>
        (await serverMessages(server, "INBOX")).filter((m) => !m.flags.includes("\\Seen")).length,
      { timeout: 20_000 },
    )
    .toBeGreaterThan(0);
});

test("Empty Trash asks, says it is permanent, and empties the server's Trash", async ({ page }) => {
  await openMail(page, server.url);
  await selectInTrash(page, "Welcome to Nail");
  await expect.poll(async () => (await serverMessages(server, "Trash")).length).toBeGreaterThan(0);

  // Only Trash and Junk offer it.
  await sectionInbox(work(page)).click({ button: "right" });
  await expect(page.getByRole("menuitem", { name: "Empty folder…" })).toHaveCount(0);
  await page.keyboard.press("Escape");

  await folderMenu(page, "trash", "Empty folder…");
  const question = page.locator('[data-part="dialog.confirm"][data-confirm="empty-folder"]');
  await expect(question).toBeVisible();
  await expect(question).toContainText("Empty “Trash”?");
  await expect(question).toContainText("deleted permanently");
  await expect(question).toContainText("This cannot be undone.");
  // Cancel has the focus; Enter never empties.
  await expect(question.getByRole("button", { name: "Cancel" })).toBeFocused();
  await question.getByRole("button", { name: "Empty folder" }).click();
  await expect(question).toHaveCount(0);
  await expect(messageRows(page)).toHaveCount(0, { timeout: 20_000 });
  await expect
    .poll(async () => (await serverMessages(server, "Trash")).length, { timeout: 20_000 })
    .toBe(0);
});

test("Run junk filter on a folder moves the junk it finds; Undo brings it back", async ({
  page,
}) => {
  const spam =
    "Congratulations winner! Claim your lottery prize money now, cheap pills, exclusive casino bonus, click here to claim the prize today";
  // Arrives before the filter is trained: it stays in the inbox.
  await deliver(OLD_SPAM, spam, "spam-old");
  await deliver("You are a lottery winner", spam, "spam-train");
  await openMail(page, server.url);
  await expect(messageRows(page).filter({ hasText: "lottery winner" })).toHaveCount(2, {
    timeout: 20_000,
  });

  // Hidden while no classifier is trained.
  await workFolder(page, "inbox").click({ button: "right" });
  await expect(page.getByRole("menuitem", { name: "Run junk filter on this folder" })).toHaveCount(
    0,
  );
  await page.keyboard.press("Escape");

  // Trained after one message of each kind: the welcome mail as wanted
  // mail (to Junk and back with the reader's actions), one spam as junk.
  await trainAfterOne(page);
  const normal = messageRow(page, "Welcome to Nail");
  const verdicts = [
    ["inbox", "Welcome to Nail", "Mark as junk"],
    ["junk", "Welcome to Nail", "Not junk"],
    ["inbox", "You are a lottery winner", "Mark as junk"],
  ] as const;
  for (const [folder, subject, verdict] of verdicts) {
    await workFolder(page, folder).click();
    const row = messageRow(page, subject);
    await row.click({ button: "right" });
    await page.getByRole("menu").getByRole("menuitem", { name: verdict }).click();
    await expect(row).toHaveCount(0);
  }
  await workFolder(page, "inbox").click();

  // The run: the old spam goes to Junk; the user's verdicts are left alone.
  await folderMenu(page, "inbox", "Run junk filter on this folder");
  // The run goes through the queue; under a full suite's load it can take
  // longer than the default 5 s, while the last verdict's toast still shows.
  await expect(toast(page)).toContainText(/Found 1 junk message in \d+ checked messages/, {
    timeout: 20_000,
  });
  await expect(messageRow(page, OLD_SPAM)).toHaveCount(0);
  await expect(normal).toHaveCount(1);
  await expect.poll(() => subjectsIn("Junk"), { timeout: 20_000 }).toContain(OLD_SPAM);

  await toast(page).getByRole("button", { name: "Undo" }).click();
  await expect(messageRow(page, OLD_SPAM)).toHaveCount(1, { timeout: 20_000 });
  await expect.poll(() => subjectsIn("INBOX"), { timeout: 20_000 }).toContain(OLD_SPAM);
});

test("the folder menu shows a special folder's favorite and takes it out, naming it", async ({
  page,
}) => {
  await openMail(page, server.url);
  const sentFavorite = page.locator('[data-part="folder-tree.favorite"][data-favorite="sent"]');
  await expect(sentFavorite).toHaveCount(0);
  await folderMenu(page, "sent", "Show “Sent” in Favorites");
  // Written into layout.kdl (`favorites=` of the folder tree) and shown at once.
  await expect(sentFavorite).toBeVisible();
  await folderMenu(page, "sent", "Remove “Sent” from Favorites");
  await expect(sentFavorite).toHaveCount(0);
});
