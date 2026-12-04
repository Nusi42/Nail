import { expect, test, type Page } from "@playwright/test";
import { control, nailPerTest } from "../support/nail";
import { messageRow, openMail, refreshList } from "../support/views";

/**
 * Designed HTML mail in the reader, web mode against `--seed demo-multi`:
 *
 * - A receipt's layout table keeps its amounts on one line: a cell may not
 *   shrink below its words (the reader breaks only words too long for
 *   their line).
 * - The remote-content bar is as wide as the mail it belongs to.
 */

const server = nailPerTest({ seed: "demo-multi" });

const SUBJECT = "Your receipt for Tuesday";

/** A receipt like many shops send: fixed-width layout tables and a remote logo. */
function receipt(): string {
  const html =
    '<table width="100%" cellpadding="0" cellspacing="0"><tr><td align="center">' +
    '<table width="560" cellpadding="0" cellspacing="0" style="background:#ffffff">' +
    '<tr><td><img alt="" width="120" height="30" src="https://images.example.com/logo.png"></td></tr>' +
    '<tr><td style="padding:24px"><h1 style="font-size:40px">Thank you for your order, Ada.</h1></td></tr>' +
    '<tr><td><table width="100%" cellpadding="0" cellspacing="0"><tr>' +
    '<td style="font-size:28px;font-weight:bold">Total charged to your card today, delivery and service fees included</td>' +
    '<td align="right" style="font-size:28px;font-weight:bold"><b>36,53 €</b></td>' +
    "</tr></table></td></tr></table></td></tr></table>";
  return [
    "From: Shop Receipts <receipts@shop.example>",
    "To: ada@work.example",
    `Subject: ${SUBJECT}`,
    "Message-ID: <receipt-layout@shop.example>",
    "Date: Tue, 1 Dec 2026 11:21:00 +0000",
    "MIME-Version: 1.0",
    "Content-Type: text/html; charset=utf-8",
    "",
    html,
    "",
  ].join("\r\n");
}

async function openReceipt(page: Page): Promise<void> {
  await openMail(page, server.url);
  await control(server, "imap-deliver", { raw: receipt() });
  await refreshList(page);
  const row = messageRow(page, SUBJECT).first();
  await expect(row).toBeVisible({ timeout: 20_000 });
  await row.click();
}

test("a receipt's amounts stay on one line and the remote-content bar spans the mail", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await openReceipt(page);
  const frame = page.locator('iframe[data-part="message-view.body"]');
  const amount = page
    .frameLocator('iframe[data-part="message-view.body"]')
    .locator("b", { hasText: /^36,53/ });
  await expect(amount).toBeVisible({ timeout: 15_000 });
  // One line: the amount's text forms a single line box.
  const lines = await amount.evaluate((text) => text.getClientRects().length);
  expect(lines).toBe(1);

  const bar = page.getByRole("region", { name: "Remote content" });
  await expect(bar).toContainText("Nail blocked");
  const [barBox, frameBox] = await Promise.all([bar.boundingBox(), frame.boundingBox()]);
  expect(barBox && frameBox).toBeTruthy();
  // As wide as the mail (within a few pixels of borders), not a narrow centred box.
  expect(Math.abs((barBox?.width ?? 0) - (frameBox?.width ?? 0))).toBeLessThan(8);
  expect(Math.abs((barBox?.x ?? 0) - (frameBox?.x ?? 0))).toBeLessThan(8);
});
