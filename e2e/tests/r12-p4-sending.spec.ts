import { expect, test } from "@playwright/test";
import { control, nailPerTest } from "../support/nail";
import { newMessage, smtpMessages } from "../support/compose";
import { DEMO_MULTI_CONVERSATIONS, openMail } from "../support/views";

/**
 * Wave R12 (ADRs 0272, 0273, 0275): a partly sent message, web mode against
 * `--seed demo-multi`. An encrypted message goes out as one copy for its
 * To / Cc recipients and one per Bcc recipient. The mock SMTP server
 * refuses the Bcc recipient (`smtp-reject`), so only the visible copy goes
 * out; the status bar names who did not get it, and "Send the rest" sends
 * only the missing copy once the server accepts it again.
 */

const server = nailPerTest({ seed: "demo-multi" });

const VISIBLE = "ada@home.example";
const BLIND = "ada@work.example";

test("a refused Bcc copy is named and sent alone by Send the rest", async ({ page }) => {
  await openMail(page, server.url, { rows: DEMO_MULTI_CONVERSATIONS });
  await control(server, "smtp-reject", { address: BLIND });
  const composer = await newMessage(page, {
    to: VISIBLE,
    subject: "Launch window",
    text: "The rocket leaves at dawn.",
  });
  await composer.getByRole("button", { name: "Add Bcc" }).click();
  await composer.getByRole("textbox", { name: "Bcc", exact: true }).fill(BLIND);
  await composer.getByRole("checkbox", { name: "Encrypt" }).check();
  const recipients = composer.locator('[data-part="security-compose.recipient"]');
  await expect(recipients).toHaveCount(2);
  for (const recipient of await recipients.all()) {
    await expect(recipient).toHaveAttribute("data-state", "usable");
  }
  await composer.getByRole("button", { name: "Send", exact: true }).click();
  await expect(composer).toBeHidden();

  const status = page.locator('[data-part="status-bar.item"][data-item="send-status"]');
  await expect(status).toHaveAttribute("data-state", "partly-sent", { timeout: 30_000 });
  await expect(status).toContainText(`Sent, but not to ${BLIND}`);
  const received = async () => (await smtpMessages(server)).map((m) => m.to.join(","));
  expect(await received()).toEqual([VISIBLE]);

  await control(server, "smtp-accept", { address: BLIND });
  await status.getByRole("button", { name: "Send the rest" }).click();
  // Only the missing copy goes out: nobody gets the message twice.
  await expect.poll(received, { timeout: 30_000 }).toEqual([VISIBLE, BLIND]);
  // The status bar now reports the message as sent.
  await expect(status).toHaveAttribute("data-state", "sent");
});
