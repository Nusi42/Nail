import { expect, test, type Page } from "@playwright/test";
import { request } from "../support/invitations";
import { control, nailPerTest } from "../support/nail";
import {
  DEMO_MULTI_CONVERSATIONS,
  messageList,
  messageRow,
  openMail,
  readerAction,
  refreshList,
  syncAccount,
} from "../support/views";

/**
 * Wave R12 P4 (ADR 0272) in the message list, web mode against `--seed
 * demo-multi`:
 *
 * - The rows' tag line shows the summary's facts — the attachment count,
 *   an invitation, the warning — without opening the message.
 * - The Gmail label window over a whole list ("select all") shows the
 *   labels some of its mail carries as mixed (counted in the core) and
 *   applies a checked label to all of it after the usual question.
 */

const server = nailPerTest({ seed: "demo-multi" });

/** The tag line of the row of `subject`. */
const tagLine = (page: Page, subject: string) =>
  messageRow(page, subject).first().locator('[data-part="message-list.row.tag-line"]');

/** A mail to the Work account with two attachments. */
function withAttachments(subject: string): string {
  const part = (name: string) => [
    "--b1",
    `Content-Type: text/plain; name="${name}"`,
    `Content-Disposition: attachment; filename="${name}"`,
    "",
    `The file ${name}.`,
  ];
  return [
    "From: Ann Example <ann@example.com>",
    "To: ada@work.example",
    `Subject: ${subject}`,
    "Message-ID: <r12-tag-line@example.com>",
    "Date: Mon, 26 Oct 2026 08:00:00 +0000",
    "MIME-Version: 1.0",
    'Content-Type: multipart/mixed; boundary="b1"',
    "",
    "--b1",
    "Content-Type: text/plain; charset=utf-8",
    "",
    "Both files are attached.",
    ...part("notes.txt"),
    ...part("figures.txt"),
    "--b1--",
    "",
  ].join("\r\n");
}

test("the tag line shows attachments and an invitation from the summary", async ({ page }) => {
  const FILES = "Two files for the tag line";
  const MEETING = "Planning for the tag line";
  await openMail(page, server.url);
  await control(server, "imap-deliver", { raw: withAttachments(FILES) });
  await control(server, "imap-deliver", { raw: request("r12-tag-line", MEETING, 3) });
  await refreshList(page);
  await expect(messageRow(page, FILES)).toHaveCount(1, { timeout: 20_000 });
  await expect(messageRow(page, MEETING)).toHaveCount(1, { timeout: 20_000 });
  // Nothing was opened: the facts come with the list.
  await expect(tagLine(page, FILES)).toContainText("2 attachments");
  await expect(
    tagLine(page, MEETING).locator('[data-part="tag"][data-kind="invitation"]'),
  ).toHaveText("Invitation");
  // The invitation's calendar part is the invitation, not an attachment.
  await expect(tagLine(page, MEETING)).not.toContainText("attachment");
});

test("the label window shows mixed labels for a whole list and applies to all of it", async ({
  page,
}) => {
  await openMail(page, server.url, { rows: DEMO_MULTI_CONVERSATIONS });
  // The Gmail inbox: four conversations, one of them labelled Receipts.
  await syncAccount(page, "Gmail", 4);
  await messageRow(page, "Lunch on Friday?").first().click();
  await messageList(page).focus();
  await page.keyboard.press("ControlOrMeta+a");
  await expect(page.locator('[data-part="message-list.selection-summary"]')).toHaveText(
    "All 4 selected",
  );
  await readerAction(page, "Labels…");
  const apply = page.getByRole("dialog", { name: "Apply labels" });
  const receipts = apply.getByRole("checkbox", { name: "Receipts" });
  await expect(receipts).toHaveAttribute("data-mixed", "true");
  await expect(apply.getByRole("checkbox", { name: "Work/Projects" })).not.toBeChecked();

  await receipts.check();
  await apply.getByRole("button", { name: "Save", exact: true }).click();
  const question = page.locator('[data-part="dialog.confirm"][data-confirm="bulk"]');
  await expect(question).toContainText("4");
  await question.getByRole("button", { name: "Change tags of all" }).click();
  await expect(apply).toBeHidden();
  await expect
    .poll(
      async () =>
        (await control<{ labels: string[] }>(server, "gmail-message", { subject: "Autumn sale" }))
          .labels,
      { timeout: 20_000 },
    )
    .toContain("Label_2");
});
