/**
 * Drafts and the outbox of the mock core. `SendDraft` schedules the entry
 * (undo-send delay or send-later time) with real timers, so tests drive it
 * with fake timers; sending emits `SendStatus` events and files a copy in
 * the account's Sent folder.
 */
import { DEFAULT_UNDO_SEND_SECS } from "./generated";
import { htmlToText, saveRichDraft } from "../features/composer/mock";
import { checkSendCrypto } from "../features/security/mock";
import type { Draft, OutboxEntry, Response, SendCopy, SendCrypto } from "./generated";
import { mockBody } from "./mockData";
import { draftSaveRefusal, identityOf } from "./mockDrafts";
import { errorResponse, type MockCore } from "./mockMail";

const timers = new WeakMap<OutboxEntry, ReturnType<typeof setTimeout>>();

/** Longest delay `setTimeout` supports (larger ones fire at once). */
const MAX_TIMEOUT_MS = 2 ** 31 - 1;

/** Runs `fn` at `due` (ms since the epoch), even months ahead. */
function at(entry: OutboxEntry, due: number, fn: () => void): void {
  const wait = due - Date.now();
  timers.set(
    entry,
    wait > MAX_TIMEOUT_MS
      ? setTimeout(() => {
          at(entry, due, fn);
        }, MAX_TIMEOUT_MS)
      : setTimeout(fn, Math.max(0, wait)),
  );
}

export function saveDraft(core: MockCore, draft: Draft): Response {
  if (draft.html !== null || draft.markdown !== null || draft.attachments.length > 0) {
    return saveRichDraft(core, draft);
  }
  const refused = draftSaveRefusal(core, draft);
  if (refused) return refused;
  const id = draft.id ?? core.nextId("draft-");
  core.data.drafts.set(id, { ...draft, id });
  return { type: "DraftSaved", draft_id: id };
}

export function getDraft(core: MockCore, id: string): Response {
  const draft = core.data.drafts.get(id);
  return draft ? { type: "Draft", draft } : errorResponse("not_found", `draft ${id} not found`);
}

export function deleteDraft(core: MockCore, id: string): Response {
  if (!core.data.drafts.delete(id)) return errorResponse("not_found", `draft ${id} not found`);
  return { type: "Done" };
}

function setState(core: MockCore, entry: OutboxEntry, state: OutboxEntry["state"]): void {
  entry.state = state;
  core.emit({
    type: "SendStatus",
    outbox_id: entry.id,
    state,
    error: entry.error,
    message: entry.message,
    ...(entry.copies && entry.copies.length > 0 ? { copies: structuredClone(entry.copies) } : {}),
  });
}

/** Trimmed, lower-cased, sorted, each once (`send_copy_recipients`). */
function copyRecipients(emails: readonly string[]): string[] {
  return [...new Set(emails.map((e) => e.trim().toLowerCase()).filter((e) => e !== ""))].sort();
}

/**
 * The copies of a message (R12, ADR 0272): one visible copy, plus one per
 * Bcc recipient when a Bcc recipient's copy is set to be refused (the mock
 * stands in for an encrypted message there); kept from an earlier attempt.
 */
function copiesOf(core: MockCore, entry: OutboxEntry, draft: Draft): SendCopy[] {
  if (entry.copies && entry.copies.length > 0) return entry.copies;
  const refused = new Set(core.data.behaviour.refusedBcc);
  const bcc = copyRecipients(draft.bcc.map((a) => a.email));
  if (!bcc.some((b) => refused.has(b))) return [];
  const pending = (kind: SendCopy["kind"], recipients: string[]): SendCopy => ({
    kind,
    recipients,
    state: "pending",
    error: null,
    message: null,
  });
  return [
    pending("visible", copyRecipients([...draft.to, ...draft.cc].map((a) => a.email))),
    ...bcc.map((b) => pending("bcc", [b])),
  ];
}

/** Sends the copies not sent yet; `true` when every copy is out. */
function sendCopies(core: MockCore, copies: SendCopy[]): boolean {
  const refused = new Set(core.data.behaviour.refusedBcc);
  for (const copy of copies) {
    if (copy.state === "sent") continue;
    if (copy.kind === "bcc" && copy.recipients.some((r) => refused.has(r))) {
      copy.state = "failed";
      copy.error = "rejected";
      copy.message = "550 mock: recipient refused";
    } else {
      copy.state = "sent";
      copy.error = null;
      copy.message = null;
    }
  }
  return copies.every((c) => c.state === "sent");
}

function hasCopyOut(entry: OutboxEntry): boolean {
  return (entry.copies ?? []).some((c) => c.state === "sent");
}

/** Above this size the core uploads in pieces and reports `SendProgress`
 * (Graph upload sessions; `nail-graph`). */
export const LARGE_SEND_BYTES = 4 * 1024 * 1024;
/** Size of one uploaded piece (a multiple of 320 KiB, as Graph wants). */
export const UPLOAD_PIECE_BYTES = 10 * 320 * 1024;

function messageBytes(draft: Draft): number {
  const body = draft.markdown ?? draft.html ?? draft.text;
  return body.length + draft.attachments.reduce((sum, a) => sum + a.size, 0);
}

function deliver(core: MockCore, entry: OutboxEntry, draft: Draft): void {
  const d = core.data;
  setState(core, entry, "sending");
  core.later(() => {
    if (entry.state !== "sending") return;
    entry.attempts++;
    const total = messageBytes(draft);
    if (total > LARGE_SEND_BYTES) {
      for (let sent = UPLOAD_PIECE_BYTES; ; sent += UPLOAD_PIECE_BYTES) {
        const done = Math.min(sent, total);
        core.emit({
          type: "SendProgress",
          outbox_id: entry.id,
          sent_bytes: done,
          total_bytes: total,
        });
        if (done >= total) break;
      }
    }
    const error = d.behaviour.sendError;
    if (error) {
      entry.error = error;
      entry.message = "mock submission failed";
      setState(core, entry, "failed");
      return;
    }
    const copies = copiesOf(core, entry, draft);
    const firstOut = !hasCopyOut(entry);
    if (copies.length > 0) {
      entry.copies = copies;
      if (!sendCopies(core, copies)) {
        entry.error = "rejected";
        entry.message = "mock: a copy was refused";
        // The visible copy went out: the Sent copy is filed once.
        if (firstOut) fileSentCopy(core, entry, draft);
        setState(core, entry, "failed");
        return;
      }
    }
    entry.error = null;
    entry.message = null;
    if (firstOut) fileSentCopy(core, entry, draft);
    d.drafts.delete(entry.draft_id);
    setState(core, entry, "sent");
    d.outbox = d.outbox.filter((e) => e !== entry);
  });
}

/** Files the Sent copy and marks a replied original answered. */
function fileSentCopy(core: MockCore, entry: OutboxEntry, draft: Draft): void {
  const d = core.data;
  const sent = d.folders.find((f) => f.account_id === entry.account_id && f.role === "sent");
  const identity = identityOf(core, draft.identity_id);
  if (sent && identity) {
    const body = draft.markdown ?? (draft.html !== null ? htmlToText(draft.html) : draft.text);
    const summary = {
      id: `${sent.id}#${entry.id}`,
      folder_id: sent.id,
      account_id: entry.account_id,
      subject: draft.subject,
      from: { name: identity.name, email: identity.email },
      to: draft.to,
      date: new Date().toISOString(),
      flags: { seen: true, flagged: false, answered: false, draft: false },
      has_attachments: draft.attachments.length > 0,
      preview: body.replace(/\s+/g, " ").slice(0, 120),
      thread_id: null,
      tags: [],
      duplicates: [],
    };
    d.messages.unshift(summary);
    d.bodies.set(summary.id, mockBody(summary, { text: body }));
    core.emit({ type: "MailChanged", folder_ids: [sent.id] });
  }
  const replied =
    draft.context && draft.context.mode !== "forward" ? draft.context.message_id : null;
  if (replied) {
    const original = d.messages.find((m) => m.id === replied);
    if (original) original.flags = { ...original.flags, answered: true };
  }
}

export function sendDraft(
  core: MockCore,
  draftId: string,
  delaySecs: number | null,
  sendAt: string | null,
  crypto?: SendCrypto,
): Response {
  const d = core.data;
  const draft = d.drafts.get(draftId);
  if (!draft) return errorResponse("not_found", `draft ${draftId} not found`);
  if (draft.to.length + draft.cc.length + draft.bcc.length === 0) {
    return errorResponse("invalid_request", "the draft has no recipients");
  }
  const identity = identityOf(core, draft.identity_id);
  if (!identity) return errorResponse("invalid_request", "unknown identity");
  // Like the core (ADRs 0029, 0034): sign / encrypt from the request, the
  // draft or the identity; refused with `no_key` / `locked` when it cannot
  // work, never sent plain instead.
  const wanted: SendCrypto = crypto ??
    draft.crypto ?? {
      sign: identity.crypto?.sign ?? false,
      encrypt: identity.crypto?.encrypt ?? false,
      technology: null,
      protect_headers: null,
    };
  if (wanted.sign || wanted.encrypt) {
    const recipients = [...draft.to, ...draft.cc, ...draft.bcc].map((a) => a.email);
    const refused = checkSendCrypto(core, identity, recipients, wanted);
    if (refused) return refused;
  }
  const now = Date.now();
  let due: number;
  if (sendAt !== null) {
    due = Date.parse(sendAt);
    if (Number.isNaN(due)) return errorResponse("invalid_request", "invalid send_at");
  } else {
    const delay = delaySecs ?? d.accountsConfig.undo_send_secs ?? DEFAULT_UNDO_SEND_SECS;
    due = now + Math.max(0, delay) * 1000;
  }
  const entry: OutboxEntry = {
    id: core.nextId("out-"),
    draft_id: draftId,
    account_id: identity.account_id,
    identity_id: identity.id,
    subject: draft.subject,
    recipients: [...draft.to, ...draft.cc, ...draft.bcc],
    send_at: new Date(due).toISOString(),
    state: "scheduled",
    attempts: 0,
    error: null,
    message: null,
  };
  d.outbox.push(entry);
  d.outbox.sort((a, b) => Date.parse(a.send_at) - Date.parse(b.send_at));
  at(entry, due, () => {
    deliver(core, entry, draft);
  });
  return { type: "SendQueued", entry: { ...entry } };
}

export function cancelSend(core: MockCore, outboxId: string): Response {
  const d = core.data;
  const entry = d.outbox.find((e) => e.id === outboxId);
  if (!entry) return errorResponse("not_found", `outbox entry ${outboxId} not found`);
  if (entry.state !== "scheduled" && entry.state !== "failed") {
    return errorResponse("conflict", "sending already started");
  }
  if (hasCopyOut(entry)) {
    return {
      type: "Error",
      code: "conflict",
      message: "a copy went out already",
      localized: { id: "outbox-partly-sent" },
    };
  }
  clearTimeout(timers.get(entry));
  d.outbox = d.outbox.filter((e) => e !== entry);
  setState(core, entry, "cancelled");
  return { type: "SendCancelled", draft_id: entry.draft_id };
}

/** `ListDrafts`: saved drafts not waiting in the outbox, newest first. */
export function listDrafts(core: MockCore): Response {
  const queued = new Set(core.data.outbox.map((e) => e.draft_id));
  const drafts = [...core.data.drafts.values()]
    .filter((d) => d.id === null || !queued.has(d.id))
    .reverse()
    .map((d) => structuredClone(d));
  return { type: "Drafts", drafts };
}

export function listOutbox(core: MockCore): Response {
  return { type: "Outbox", entries: core.data.outbox.map((e) => ({ ...e })) };
}

/** `RetrySend` (R12): a failed entry goes out again now, only its missing copies. */
export function retrySend(core: MockCore, outboxId: string): Response {
  const d = core.data;
  const entry = d.outbox.find((e) => e.id === outboxId);
  if (!entry) return errorResponse("not_found", `outbox entry ${outboxId} not found`);
  const draft = d.drafts.get(entry.draft_id);
  if (entry.state !== "failed" || !draft) {
    return {
      type: "Error",
      code: "conflict",
      message: "the entry has not failed",
      localized: { id: "outbox-not-failed" },
    };
  }
  entry.send_at = new Date().toISOString();
  entry.state = "scheduled";
  at(entry, Date.now(), () => {
    deliver(core, entry, draft);
  });
  return { type: "SendQueued", entry: structuredClone(entry) };
}

/** `DismissSend` (R12): gives up the missing copies of a partly sent entry. */
export function dismissSend(core: MockCore, outboxId: string): Response {
  const d = core.data;
  const entry = d.outbox.find((e) => e.id === outboxId);
  if (!entry) return errorResponse("not_found", `outbox entry ${outboxId} not found`);
  if (entry.state !== "failed" || !hasCopyOut(entry)) {
    return {
      type: "Error",
      code: "conflict",
      message: "nothing of the entry was sent",
      localized: { id: "outbox-not-partly-sent" },
    };
  }
  d.drafts.delete(entry.draft_id);
  d.outbox = d.outbox.filter((e) => e !== entry);
  setState(core, entry, "sent");
  return { type: "Done" };
}
