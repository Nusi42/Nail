/**
 * What became of an outbox entry's copies (R12, ADR 0272): the reading the
 * partial-send notice shows. `partlySent` / `missingRecipients` read
 * `OutboxEntry.copies` as `OutboxEntry::partly_sent` /
 * `missing_recipients` do in the core, and `sendCopyRecipients` spells a
 * copy's recipients as `send_copy_recipients` does (pinned by the
 * generated vectors `send-copies.json`, `copies.vectors.test.ts`).
 */
import type { NailClient } from "../../api/client";
import type { Address, OutboxEntry } from "../../api/generated";
import { displayName } from "../../state/addresses";

type WithCopies = Pick<OutboxEntry, "copies">;

/** A copy's recipients as recorded: trimmed, lower-cased, sorted, each once. */
export function sendCopyRecipients(recipients: readonly string[]): string[] {
  return [...new Set(recipients.map((r) => r.trim().toLowerCase()).filter((r) => r !== ""))].sort();
}

/** A copy went out and another did not (yet). */
export function partlySent(entry: WithCopies): boolean {
  const copies = entry.copies ?? [];
  return copies.some((c) => c.state === "sent") && copies.some((c) => c.state !== "sent");
}

/** The recipients whose copy has not gone out (yet), in copy order (lower-cased). */
export function missingRecipients(entry: WithCopies): string[] {
  return (entry.copies ?? []).filter((c) => c.state !== "sent").flatMap((c) => c.recipients);
}

/**
 * The missing recipients as the user wrote them: the entry's address with
 * its name where one matches (copies hold lower-cased addresses), else
 * the address as recorded.
 */
export function missingNames(entry: WithCopies & Pick<OutboxEntry, "recipients">): string[] {
  const byEmail = new Map<string, Address>();
  for (const a of entry.recipients) {
    for (const email of sendCopyRecipients([a.email])) byEmail.set(email, a);
  }
  return missingRecipients(entry).map((email) => {
    const address = byEmail.get(email);
    return address ? displayName(address) : email;
  });
}

/** Names as a sentence's list ("Ann, Bob and Cy") in `locale`. */
export function nameList(names: readonly string[], locale: string): string {
  return new Intl.ListFormat(locale, { type: "conjunction" }).format(names);
}

/** `RetrySend`: sends only the copies that did not go out; the queued entry. */
export async function retrySend(client: NailClient, outboxId: string): Promise<OutboxEntry> {
  const { entry } = await client.request({ type: "RetrySend", outbox_id: outboxId }, "SendQueued");
  return entry;
}

/** `DismissSend`: gives up the missing copies (the entry counts as sent). */
export async function dismissSend(client: NailClient, outboxId: string): Promise<void> {
  await client.request({ type: "DismissSend", outbox_id: outboxId }, "Done");
}
