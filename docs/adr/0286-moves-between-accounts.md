# 0286 — Moves between accounts: how a retry recognises its copy

Status: accepted (2026-12-24)

## Context

ADR 0285, section 2, fixes what a move records before it files a copy on another server and what a retry concludes.
This ADR records what the implementation (`nail-core` `replay/copies.rs`, `api_moves.rs`) decided beyond it.

## Decision

1. **Exchange's mark is the folder's delta cursor, not a time.** The engines do not tell the server's time, and an
   uploaded message is listed with a date of its own, so "created since" cannot be asked reliably. The mark is taken
   by following the delta from the cursor of the last sync to its end (short) and the candidates are what the delta
   lists after it. Graph does not tell new from changed items: an older identical message that changed since counts
   as a candidate too. It is a complete copy, so nothing is lost.
2. **Mail with a Message-ID needs no mark on Gmail and Exchange.** Their engines look for the id before every upload.
   Ids the Graph engine cannot search for (no angle brackets, a quote or a space inside) count as missing.
3. **What "the same" means.** The stored message has the same body and every header field of the original in order;
   line ends, folding and fields the server added are ignored. Exchange writes the MIME anew, so there the sender,
   the recipients, the date, the subject, the text and the attachments decide. The same sender, date and subject with
   other content is "cannot tell" on Exchange: the plan asks for a visible failure rather than a silent duplicate.
4. **More than 50 messages to compare** on an API server is "cannot tell"; a retry never downloads a mailbox.
   With an expired Gmail history the search is limited to the days around the date the upload gets.
5. **API sources work like IMAP sources.** After the copy is filed the operation is rewritten to the remaining
   deletion. `nail_exchange::transfer::transfer`, which did both in one step, was removed; `ApiMailbox` stays.
6. **A target folder that is gone fails the move.** Before, a move from IMAP into a vanished Exchange folder went on
   to delete the source.
7. **Gmail finds a Message-ID anywhere in the mailbox and then stores nothing.** When that message is in Trash or
   Spam, where Gmail deletes it after 30 days, it moves to the target folder before the source is deleted.
8. **One row per message.** A sync can store the copy as a new row before the move ends, because mail without a
   Message-ID cannot be matched, and on Gmail and Exchange because new messages are matched by remote id only. When
   the move learns the UID or remote id, the second row goes and the moved one stays; the remote id, unique per
   account, changes rows in one transaction (`Store::claim_remote_id`). Without UIDPLUS the UID is looked up by content right after the `APPEND`.
9. **The sync keeps the row of a waiting or failed move.** Such a row is where the user put the message, not where a
   server has it, and Retry and Dismiss need it: a renumbered IMAP folder (`Store::clear_folder`), an Exchange listing
   and a full Gmail listing (`Store::is_moved_in`) leave it alone. A failed flag change holds nothing.
10. **Dismissing follows the servers.** The row goes back to its source: by UID on IMAP, by remote id for mail of an
    API account, and as it is for mail of a local folder (POP3). When the source folder was renumbered meanwhile, its sync stores the message as a new row, so the
    moved row goes. When the row stands for a message of the target by now (the copy is filed and only the deletion at
    the source failed, or a sync of the target matched it), it stays and the source's message is fetched again, because
    both servers have it; so is the message of a refused permanent delete. IMAP messages are listed by UID
    (`sync_refetch`), Gmail and Exchange messages by remote id (`remote_refetch`, schema v37); the engines fetch those
    one by one. A message fetched again this way is no new mail: the arrival rules, which may have queued the failed
    move, do not run on it (`sync_refetch.dismissed`). Another message with the same Message-ID that the write held
    back is new mail, and they do.
11. **While a write out of a Gmail or Exchange folder waits or failed, a listing does not store its message again**
    (`Store::held_remote_ids`), as on IMAP. A message that moved into another account keeps its id, so one that stays
    at the source and is fetched again gets a variant of that id.
12. **The text of "cannot tell"** names the message and the target folder. A move and an upload (a sent message, a
    draft, an import, a rule's copy) have a text each, because only a move has an original to go back to.

## Consequences

- Each `APPEND` for the queue is preceded by a `SELECT` of the target, and each upload of mail without a Message-ID
  by one request for the mark.
- Operations queued before schema v36 have no mark; an operation whose first attempt could not even connect looks the
  same. For both a retry searches the target for the Message-ID, as before.
- A server that carries out an `APPEND` only after the client gave up and searched can still end with two copies.
- IMAP servers that rewrite messages while filing them are not recognised without a Message-ID; the retry then files a
  second copy.
