import { expect, test } from "@playwright/test";
import { DEFAULT_PORTS, GMAIL_API_HOST } from "../../ui/src/api/generated/constants";
import { openCalendar } from "../support/calendar";
import { enableContoso } from "../support/exchange";
import { deliverFromGrace, FROM_GRACE_SUBJECT, waitUntilWorkWatches } from "../support/mailArrival";
import { nailPerTest } from "../support/nail";
import { openContactCard, recentMailButton } from "../support/pim";
import { slowAnswers } from "../support/slowCore";
import { DEMO_MULTI_CONVERSATIONS, openMail, runFromPalette } from "../support/views";

/**
 * Wave R15 (ADR 0281), the UI of the follow-ups that touch data, against
 * `nail serve --seed demo-multi`:
 *
 * - the account setup's server editor offers the Gmail API for every new
 *   account, also one whose discovery proposed only IMAP / POP3, and then
 *   marks none of those proposals as the choice;
 * - the calendar list names an Exchange account's group after the account,
 *   offers no "Add to …" menu there (nothing new can be made in it), and
 *   scrolls the calendars instead of drawing them over the tasks due this
 *   week;
 * - a contact card's recent mail shows mail that arrived while the card was
 *   still loading (the e2e flake under load, ADR 0281 §7).
 */

const server = nailPerTest({ seed: "demo-multi" });

test("the server editor offers the Gmail API for a new account discovery did not propose it for", async ({
  page,
}) => {
  await openMail(page, server.url, { rows: DEMO_MULTI_CONVERSATIONS });
  await runFromPalette(page, "add account", "Add account");
  const dialog = page.getByRole("dialog", { name: "Add account" });
  // The autoconfig mock proposes IMAP and POP3 for this address, no Gmail API.
  await dialog.getByRole("textbox", { name: "Email address" }).fill("bob@new.example");
  await dialog.getByRole("button", { name: "Continue" }).click();
  await expect(dialog.getByRole("radio", { name: /New Example Mail/ })).toHaveCount(2);
  await dialog.getByRole("button", { name: "Edit server settings" }).click();

  const incoming = dialog.getByRole("group", { name: "Incoming mail" });
  const protocol = incoming.getByRole("combobox", { name: "Protocol" });
  await expect(protocol.getByRole("option")).toHaveText(["IMAP", "POP3", "Gmail API"]);
  await protocol.selectOption({ label: "Gmail API" });
  await expect(protocol).toHaveValue("gmail");
  await expect(incoming.getByRole("textbox", { name: "Server" })).toHaveValue(GMAIL_API_HOST);
  await expect(incoming.getByRole("spinbutton", { name: "Port" })).toHaveValue(
    String(DEFAULT_PORTS.gmail.implicit),
  );
  // Gmail sends through the API (no outgoing server); Google signs in.
  await expect(dialog.getByRole("group", { name: "Outgoing mail" })).toHaveCount(0);
  await expect(dialog.getByRole("combobox", { name: "Sign-in method" })).toHaveValue(
    "oauth2:google",
  );
  // No IMAP / POP3 proposal stays marked as the choice beside the Gmail API.
  await expect(dialog.getByRole("radio", { checked: true })).toHaveCount(0);

  // Back to IMAP: the discovered IMAP server again.
  await protocol.selectOption({ label: "IMAP" });
  await expect(incoming.getByRole("textbox", { name: "Server" })).toHaveValue("127.0.0.1");
  await expect(dialog.getByRole("group", { name: "Outgoing mail" })).toBeVisible();
  await expect(dialog.getByRole("radio", { checked: true })).toHaveAccessibleName(/IMAP/);
});

test("the calendar list names the Exchange account's group and scrolls its calendars", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await openMail(page, server.url, { rows: DEMO_MULTI_CONVERSATIONS });
  await enableContoso(page);
  const calendar = await openCalendar(page);
  const group = calendar.locator('[data-part="calendar-list.source"][data-source^="exchange:"]');
  await expect(group).toHaveCount(1, { timeout: 30_000 });
  await expect(group.locator('[data-part="calendar-list.source.name"]')).toHaveText("Contoso");
  await expect(group.getByRole("button", { name: "Add to Contoso", exact: true })).toHaveCount(0);
  // The list scrolls in its own row: its last calendar, scrolled to, ends
  // above the tasks due this week instead of being drawn over them.
  const list = calendar.locator('[data-part="calendar-list"]');
  expect(await list.evaluate((el) => getComputedStyle(el).overflowY)).toBe("auto");
  const last = list.locator('[data-part="calendar-list.item"]').last();
  await last.scrollIntoViewIfNeeded();
  const lastBottom = await last.evaluate((el) => el.getBoundingClientRect().bottom);
  const dueTop = await calendar
    .locator('[data-part="due-tasks"]')
    .evaluate((el) => el.getBoundingClientRect().top);
  expect(lastBottom).toBeLessThanOrEqual(dueTop + 1);
});

test("recent mail that arrives while the contact card still loads shows up", async ({ page }) => {
  // The card's first Search is answered late, after the new mail's events:
  // its answer is outdated and the card must read again.
  await slowAnswers(page, "Search", 1500);
  await openMail(page, server.url, { rows: DEMO_MULTI_CONVERSATIONS });
  await waitUntilWorkWatches(page, server);
  const { card } = await openContactCard(page, "Grace Hopper");
  await deliverFromGrace(server);
  await expect(recentMailButton(card, FROM_GRACE_SUBJECT)).toBeVisible({ timeout: 15_000 });
});
