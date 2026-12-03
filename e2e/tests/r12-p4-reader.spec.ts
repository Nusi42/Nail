import { expect, test, type Locator, type Page } from "@playwright/test";
import { HIGH_CONTRAST_THEME } from "../../ui/src/api/generated/constants";
import { control, nailPerTest } from "../support/nail";
import { installPlugin, packFiles } from "../support/plugins";
import { rpcOk } from "../support/remote";
import { messageRow, openMail, refreshList, showView } from "../support/views";

/**
 * Wave R12 P4 (ADR 0272) in the reader, web mode against `--seed
 * demo-multi`:
 *
 * - A plug-in's link action reaches a link inside the sandboxed mail frame:
 *   right-click the link, the link's menu lists the action under the
 *   plug-in's name, and picking it runs the action with that link.
 * - Plain text in High contrast at 1280 px: a mail of 72-character lines
 *   shows each line on one line (no second wrap).
 */

const server = nailPerTest({ seed: "demo-multi" });

/** Delivers `raw` to the Work inbox and opens it in the reader. */
async function openDelivered(page: Page, raw: string, subject: string): Promise<Locator> {
  await control(server, "imap-deliver", { raw });
  await refreshList(page);
  const row = messageRow(page, subject).first();
  await expect(row).toBeVisible({ timeout: 20_000 });
  await row.click();
  return row;
}

/** A mail of `lines` (CRLF), from Ann to the Work account. */
function mail(subject: string, headers: string[], body: string[]): string {
  return [
    "From: Ann Example <ann@example.com>",
    "To: ada@work.example",
    `Subject: ${subject}`,
    `Message-ID: <${subject.replaceAll(" ", "-")}@example.com>`,
    "Date: Mon, 26 Oct 2026 08:00:00 +0000",
    "MIME-Version: 1.0",
    ...headers,
    "",
    ...body,
    "",
  ].join("\r\n");
}

test("a plug-in's link action runs on a link of the mail frame", async ({ page }) => {
  const PAGE = "https://docs.example.net/guide";
  const SUBJECT = "Link actions in the frame";
  const file = packFiles({
    manifest: {
      id: "link-check",
      name: "Link check",
      version: "1.0.0",
      apiVersion: "1",
      main: "index.js",
      permissions: ["notifications"],
      contributes: {
        linkActions: [
          { id: "check", title: "Check this link", hosts: ["*.example.net"] },
          { id: "elsewhere", title: "Only for other hosts", hosts: ["jira.example.org"] },
        ],
      },
    },
    main: `export default {
      activate(ctx) {
        ctx.links.registerAction("check", (c) => {
          nail.ui.notify({ title: "Checked " + c.link.url });
        });
      },
    };`,
  });
  await openMail(page, server.url);
  await installPlugin(page, file, /^Link check 1\.0\.0$/);
  await showView(page, "Mail");

  await openDelivered(
    page,
    mail(
      SUBJECT,
      ["Content-Type: text/html; charset=utf-8"],
      [`<p>Read <a href="${PAGE}">the guide</a> first.</p>`],
    ),
    SUBJECT,
  );
  const frame = page.locator('iframe[data-part="message-view.body"]').first().contentFrame();
  await expect(frame.getByText("the guide")).toBeVisible();
  await frame.getByText("the guide").click({ button: "right" });
  const menu = page.getByRole("menu", { name: "Link actions" });
  // Attributed to the plug-in; the action for other hosts is not offered.
  await expect(menu.getByText("Link check")).toBeVisible();
  await expect(menu.getByRole("menuitem", { name: "Only for other hosts" })).toHaveCount(0);
  const action = menu.getByRole("menuitem", { name: "Check this link" });
  await action.focus();
  await page.keyboard.press("Enter");
  await expect(menu).toBeHidden();
  await expect(
    page.locator('[data-part="plugin.notification"]').filter({ hasText: `Checked ${PAGE}` }),
  ).toBeVisible({ timeout: 20_000 });
});

test("High contrast at 1280 px wraps a 72-column plain-text paragraph only once", async ({
  page,
}) => {
  const SUBJECT = "Seventy-two columns";
  // One paragraph, hard-wrapped at 72 characters by the sender's client.
  const lines = [
    "Thanks for the notes from Tuesday. I went through the figures again and",
    "the totals for the third quarter now match the ledger, so we can send",
    "the report on Friday as planned. The slides follow tomorrow morning,",
    "after the review with the whole team, and the summary for the board goes",
    "out once everyone has signed off on the numbers.",
  ];
  await rpcOk(server, { type: "SetTheme", theme_id: HIGH_CONTRAST_THEME }, "Themes");
  await openMail(page, server.url, { size: { width: 1280, height: 800 } });
  await expect(page.locator("html")).toHaveAttribute("data-nail-mode", "high-contrast");
  await openDelivered(
    page,
    mail(SUBJECT, ["Content-Type: text/plain; charset=utf-8"], lines),
    SUBJECT,
  );
  const text = page.locator('[data-part="message-view.text"]').first();
  await expect(text).toContainText("signed off on the numbers.");
  // Every line box but the paragraph's last is filled: no short remainder
  // of a hard line that wrapped once more ("and" / "goes" alone on a line).
  const fill = await text.evaluate((element) => {
    const range = document.createRange();
    range.selectNodeContents(element);
    const widths = new Map<number, number>();
    for (const rect of range.getClientRects()) {
      if (rect.width === 0 || rect.width >= element.clientWidth) continue;
      const top = Math.round(rect.top);
      widths.set(top, (widths.get(top) ?? 0) + rect.width);
    }
    const rows = [...widths.entries()].sort((a, b) => a[0] - b[0]).map(([, w]) => w);
    return rows.slice(0, -1).map((w) => w / element.clientWidth);
  });
  expect(fill.length).toBeGreaterThan(0);
  for (const share of fill) expect(share).toBeGreaterThan(0.75);
});
