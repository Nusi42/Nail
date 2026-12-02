import { expect, test, type Locator, type Page } from "@playwright/test";
import { control, nailPerTest } from "../support/nail";
import {
  composerWindow,
  discardComposer,
  messageRow,
  openMail,
  refreshList,
  windowById,
} from "../support/views";

/**
 * R10 (ADR 0264): right-click on what a message holds — an attachment's
 * card, a link and a `mailto:` address in the mail's frame, an address of
 * the reader's header — offers its actions, and "Open in new window"
 * shows a message in a window of its own. Web mode against `--seed
 * demo-multi`.
 */

const server = nailPerTest({ seed: "demo-multi" });

const SUBJECT = "Menus for what a message holds";
const PAGE = "https://example.net/menus";
const ADDRESS = "grace@example.org";

/** An HTML mail with a link, a `mailto:` link and a text attachment. */
const MAIL = [
  "From: Ann Example <ann@example.com>",
  "To: ada@work.example",
  `Subject: ${SUBJECT}`,
  "Message-ID: <r10-menus@example.com>",
  "Date: Mon, 26 Oct 2026 08:00:00 +0000",
  "MIME-Version: 1.0",
  'Content-Type: multipart/mixed; boundary="b1"',
  "",
  "--b1",
  "Content-Type: text/html; charset=utf-8",
  "",
  `<p>Read <a href="${PAGE}">the page</a> or <a href="mailto:${ADDRESS}">write to Grace</a>.</p>`,
  "--b1",
  'Content-Type: text/plain; name="notes.txt"',
  'Content-Disposition: attachment; filename="notes.txt"',
  "",
  "Some notes.",
  "--b1--",
  "",
].join("\r\n");

/** Delivers the mail and opens it in the reader; the mail frame's document. */
async function openTheMail(page: Page) {
  await control(server, "imap-deliver", { raw: MAIL });
  await openMail(page, server.url);
  await refreshList(page);
  const row = messageRow(page, SUBJECT).first();
  await expect(row).toBeVisible({ timeout: 20_000 });
  await row.click();
  const frame = page.locator('iframe[data-part="message-view.body"]').first();
  const mail = frame.contentFrame();
  await expect(mail.getByText("the page")).toBeVisible();
  return { row, mail };
}

const menuNamed = (page: Page, name: string) => page.getByRole("menu", { name });
const entries = (menu: Locator) => menu.getByRole("menuitem");

test("an attachment, a link and an address each have their menu", async ({ page, context }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await context.route("https://example.net/**", (route) =>
    route.fulfill({ status: 200, contentType: "text/plain", body: "landing page" }),
  );
  const { mail } = await openTheMail(page);

  // The attachment's card: open, save, save all.
  await page.locator('[data-part="attachment-card.name"]', { hasText: "notes.txt" }).click({
    button: "right",
  });
  let menu = menuNamed(page, "Attachment actions");
  await expect(entries(menu)).toHaveText(["Open", "Save as…", "Save all attachments…"]);
  const [download] = await Promise.all([
    page.waitForEvent("download"),
    menu.getByRole("menuitem", { name: "Save as…" }).click(),
  ]);
  expect(download.suggestedFilename()).toBe("notes.txt");

  // A link in the mail: open, copy.
  await mail.getByText("the page").click({ button: "right" });
  menu = menuNamed(page, "Link actions");
  await expect(entries(menu)).toHaveText(["Open link", "Copy link address"]);
  await menu.getByRole("menuitem", { name: "Copy link address" }).click();
  await expect(page.locator('[data-part="mail-actions.toast"]')).toContainText(
    "Link address copied.",
  );
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(PAGE);
  await mail.getByText("the page").click({ button: "right" });
  const [tab] = await Promise.all([
    context.waitForEvent("page"),
    menuNamed(page, "Link actions").getByRole("menuitem", { name: "Open link" }).click(),
  ]);
  await tab.waitForLoadState();
  expect(tab.url()).toBe(PAGE);
  await tab.close();

  // A mailto: link: the address's menu.
  await mail.getByText("write to Grace").click({ button: "right" });
  menu = menuNamed(page, "Address actions");
  await expect(entries(menu)).toHaveText([
    "New message to this address",
    "Copy address",
    "Add to contacts",
    "Find messages from sender",
  ]);
  await menu.getByRole("menuitem", { name: "New message to this address" }).click();
  const composer = composerWindow(page);
  await expect(composer).toContainText(ADDRESS);
  await discardComposer(page, composer);

  // The sender of the message's card: add it to the contacts.
  await page
    .locator('[data-part="thread-view.card"]')
    .locator('[data-part="thread-view.card.from"]', { hasText: "Ann Example" })
    .first()
    .click({ button: "right" });
  await menuNamed(page, "Address actions")
    .getByRole("menuitem", { name: "Add to contacts" })
    .click();
  const editor = windowById(page, "pim-contact-editor");
  await expect(editor).toBeVisible();
  await expect(editor.getByRole("textbox", { name: "Shown as" })).toHaveValue("Ann Example");
  await expect(editor.locator('input[type="email"]').first()).toHaveValue("ann@example.com");
});

test("Open in new window shows the message in a window of its own", async ({ page }) => {
  const { row } = await openTheMail(page);
  await row.click({ button: "right" });
  await page.getByRole("menu").getByRole("menuitem", { name: "Open in new window" }).click();
  const window = page.locator('[data-part="window"][data-window^="message:"]');
  await expect(window).toBeVisible();
  const reader = window.locator('[data-part="message-view"][data-state="window"]');
  await expect(reader).toContainText(SUBJECT);
  await expect(reader).toContainText("ann@example.com");
  await expect(reader.frameLocator("iframe").getByText("the page")).toBeVisible();

  // Its header's addresses have the address's menu.
  await reader
    .locator('[data-part="message-view.header.field"][data-field="from"]')
    .locator('[data-part="message-view.address"]')
    .click({ button: "right" });
  const menu = menuNamed(page, "Address actions");
  await menu.getByRole("menuitem", { name: "Find messages from sender" }).click();
  await expect(page.getByRole("combobox", { name: "Search mail" })).toHaveValue(
    "from:ann@example.com",
  );
});
