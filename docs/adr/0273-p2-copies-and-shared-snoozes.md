# 0273 — Partial sends and snoozes across installations: how the core does it

Status: accepted (2026-12-03)

## Context

ADR 0272 fixes the contract for partial sends (copies recorded per outbox entry, retry only the missing
copies) and for snoozes across installations (the keyword `$NailSnoozeUntil-<secs>`, the ownership rule and the
sweep rule). This ADR records the choices the core made where the contract left room.

## Decision

### Partial sends

1. **One copy per transport call, for every engine.** `crypto::secure_outgoing` returns each message with its
   `SendCopyKind`; the sender sends each copy with one `OutgoingTransport` call. SMTP refuses a copy as a whole
   (one transaction), the Gmail, Graph and EWS engines send a copy with one API request. A message that is not
   encrypted is one copy (its Bcc recipients in the same envelope or request), so it has no partial state on any
   engine; the engines' send paths needed no change.
2. **Recorded at once.** The copies are written before the first one goes out and after each copy
   (`Store::record_send_copies`), and with the attempt's outcome in one transaction
   (`Store::finish_send_with_copies`). A copy that went out is known even when Nail stops mid-attempt (the
   entry is then `failed` at the next start, as before, and a retry skips the sent copy).
3. **A refused copy does not stop the others.** After a `rejected` copy the sender goes on with the next one;
   a temporary failure or any other error class (network, authentication) ends the attempt. The entry's error
   is the first failure; its English message names the recipients not reached.
4. **The first copy carries the side effects.** The Sent copy, the answered flag, the draft's server copy,
   collected addresses, on-send rules and `message.sent` run once, in the attempt that sends the first copy
   (the visible one; for an encrypted message with only Bcc recipients, the first Bcc copy). The draft is
   deleted and the plug-ins' before-send headers forgotten only when no copy is missing (or on `DismissSend`).
5. **A retry starts afresh.** `RetrySend` resets the attempt count (a user's retry gets the full five
   automatic attempts again) and makes refused copies `pending` (their error cleared). An automatic retry also
   shows refused copies as `pending` while it waits.
6. **Known limit.** A retry builds the message again, so a Bcc copy sent by a retry has a new `Message-ID`
   (the builder makes a fresh one per build). Threading at the Bcc recipient is unaffected for replies (the
   `In-Reply-To` / `References` are the same); keeping one id across retries needs the id stored with the
   draft or the entry (follow-up).

### Snoozes across installations

1. **Keyword writes.** A new snooze adds `$Snoozed` and the wake-time keyword before the move; a new time
   removes the old keyword and adds the new one; waking removes `$Snoozed` and every wake-time keyword on the
   message (also one another installation or an older snooze left). Snoozing removes wake-time keywords other
   than the new one.
2. **Following other installations.** Every poll of the wake task reads the hidden folders
   (`Store::hidden_folder_messages`): a message with a wake-time keyword (the earliest, `snooze_until_of`) and
   no local snooze is recorded with that time (`SnoozeScheduler::adopt`, no writes); a local snooze whose
   message carries another time follows it (`SnoozeScheduler::retime`). Messages with a queued write are left
   until it is done. An adopted snooze returns to the Inbox (only the snoozing installation knows the wake
   folder); whichever installation is first moves the message.
3. **Finding the other installation's folder.** An installation that has not marked a hidden folder takes the
   account's top-level folder with a Snoozed name (`Snoozed`, `Nail Snoozed`, …) that holds mail with a
   wake-time keyword as its own. A user's own `Snoozed` folder never holds such mail, so it stays visible.
4. **A snooze another installation woke is forgotten.** A local snooze whose message left the hidden folder
   with no queued write of ours (or that is found by `Message-ID` outside the hidden folder) is forgotten
   instead of followed, so a later wake never moves mail the user already got back.
5. **When the server keeps keywords.** The core does not read IMAP `PERMANENTFLAGS`. For an IMAP account the
   sweep runs only when a message in the hidden folder carries `$Snoozed` or a wake-time keyword (proof the
   server keeps keywords there); otherwise nothing is swept and such mail stays listed under Snoozed. Gmail,
   Exchange, POP3 and local accounts sweep as before (POP3 and local folders are not shared).

## Consequences

- No visible recipient gets a message twice, and the user sees who did not get it.
- Snoozed mail stays hidden on every installation until its time; an installation that is off does not keep
  it hidden longer.
- Two installations may both queue the wake of one message; the second one's writes find it gone.
- Follow-ups: keep the `Message-ID` across retries; read IMAP `PERMANENTFLAGS` for the hidden folder if the
  keyword proof turns out too weak.
