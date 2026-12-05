import { expect, type Page } from "@playwright/test";
import { withOwnBudget } from "./budget";
import { WORK } from "./invitations";
import { control, type NailServer } from "./nail";
import { FIRST_LOAD_TIMEOUT, messageRow } from "./views";

/** The subject of the message {@link waitUntilWorkWatches} delivers. */
export const WATCH_CHECK_SUBJECT = "Work watches its inbox";

/** The subject of {@link deliverFromGrace}'s message. */
export const FROM_GRACE_SUBJECT = "Fresh compiler notes";

/** Delivers a new plain-text message to the demo's Work inbox, dated now. */
async function deliverToWork(
  server: NailServer,
  mail: { from: string; subject: string; messageId: string; body: string },
): Promise<void> {
  await control(server, "imap-deliver", {
    raw: [
      `From: ${mail.from}`,
      `To: ${WORK}`,
      `Subject: ${mail.subject}`,
      `Date: ${new Date().toUTCString()}`,
      `Message-ID: <${mail.messageId}>`,
      "",
      mail.body,
      "",
    ].join("\r\n"),
  });
}

/** Delivers a new message from the demo's Grace Hopper to Work's inbox. */
export async function deliverFromGrace(server: NailServer): Promise<void> {
  await deliverToWork(server, {
    from: "Grace Hopper <grace@navy.example>",
    subject: FROM_GRACE_SUBJECT,
    messageId: "e2e-r13-recent@navy.example",
    body: "The newest notes.",
  });
}

/**
 * Waits until the demo's Work account takes new mail as it arrives (R15):
 * a fresh server's engine is "online" as soon as it logged in, but it first
 * syncs every folder and only then follows the inbox, so mail delivered
 * before waits for the whole first pass (12 s beside the long sweeps). This
 * delivers one message and waits for its row in the shown list; the first
 * pass is start-up work and has its own budget (`withOwnBudget`).
 */
export async function waitUntilWorkWatches(page: Page, server: NailServer): Promise<void> {
  await withOwnBudget(
    { what: "Work's first sync pass", deadlineMs: FIRST_LOAD_TIMEOUT },
    async () => {
      await deliverToWork(server, {
        from: "Sync Check <check@example.net>",
        subject: WATCH_CHECK_SUBJECT,
        messageId: "e2e-watch-check@example.net",
        body: "Delivered to see the inbox followed.",
      });
      await expect(messageRow(page, WATCH_CHECK_SUBJECT)).toHaveCount(1, {
        timeout: FIRST_LOAD_TIMEOUT,
      });
    },
  );
}
