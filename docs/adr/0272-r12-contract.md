# 0272 — R12 contract: partial sends, snooze across installations, tag line facts, list tag states, HTML print

Status: accepted (2026-12-03)

## Context

Wave R12 closes the mail and sending gaps before v1.0 (`docs/plan.md` section 10, "Wave R12"; `docs/backlog.md`
"Before v1.0" and "Mail and conversations"):

- a Bcc copy that failed after the visible copy went out made a retry send the visible copy again (ADR 0034:
  an encrypted message goes out as one copy for `To` / `Cc` and one per Bcc recipient);
- two installations on one account returned each other's snoozed mail to the Inbox: the wake time lived only in
  the snoozing installation's store, and the other one's sweep of the hidden `Snoozed` folder took the mail for
  a lost snooze (ADR 0049);
- the list rows' tag line could not show attachment counts, invitations or warnings without loading the message
  (ADRs 0105, 0107: proposed `MessageSummary` fields, deferred for a store migration);
- the label / category window counted tag states over the rows the UI holds, so a whole list (R5 list targets,
  ADRs 0235–0237) showed no states;
- Print / Save as PDF printed HTML mail as its text: the reader's sandboxed frame (ADR 0212) cannot be measured
  or split into pages (ADR 0099 follow-up);
- plug-in link actions (`contributes.linkActions`, ADR 0084) are offered nowhere in the reader.

This ADR fixes the shapes the four R12 packages (P1 core list and tags, P2 core sending and snooze, P3 printing
and forwarding, P4 UI) build against.

## Decision

### 1. Partial sends (`nail_api::compose`)

1. **Copies.** An outbox entry goes out as one or more `SendCopy { kind, recipients, state, error, message }`:
   `kind` = `visible` (the `To` / `Cc` copy and the Sent copy; for a message that is not encrypted the Bcc
   recipients are in its envelope too) or `bcc` (an encrypted message's own copy for one Bcc recipient);
   `recipients` = the envelope recipients normalized by `send_copy_recipients` (trimmed, lower-cased, sorted,
   each once); `state` = `pending` | `sent` | `failed`. A copy is accepted or refused as a whole (SMTP refuses
   the whole transaction when one `RCPT` fails; API sends are one call per copy).
2. **Recorded with the entry.** `OutboxEntry.copies` (left out while empty, before the first attempt) and
   `Event::SendStatus.copies` carry them; the store keeps them as JSON in `outbox.copies_json` (**schema v31**,
   `NULL` = not attempted). `OutboxEntry::partly_sent` (a copy `sent` and another not) and
   `missing_recipients` are the one reading of them.
3. **Retry rule.** Every retry (the automatic one after a temporary failure and `RetrySend`) builds the message
   again and sends only the copies whose recorded copy (`SendCopy::same_copy`: same kind and recipients) is not
   `sent`. A copy that went out is never sent again. The Sent copy, the answered flag of a replied original and
   the on-send rules run once, after the first attempt (or `DismissSend`) with any copy out (ADR 0273 §4,
   review fix); the draft is deleted when no copy is missing.
4. **States.** No new `OutboxState`: a partly sent message is `failed` (attempts exhausted or a permanent
   refusal) or `scheduled` (waiting for its automatic retry) with copies that tell. `CancelSend` of an entry
   with a copy out answers `conflict` (`outbox-partly-sent`): it can no longer become a draft.
5. **Requests.** `RetrySend { outbox_id }` → `SendQueued` (`conflict` `outbox-not-failed` unless failed);
   `DismissSend { outbox_id }` → `Done`, gives up the missing copies (the entry becomes `sent`, the draft is
   deleted; `conflict` `outbox-not-partly-sent` unless failed with a copy out). Remote sessions: scope `send`,
   the entry's account must be granted. The outbox's "Send now" of a failed entry uses `RetrySend` (it was
   `CancelSend` + `SendDraft`, which resent everything).

### 2. Snooze across installations (`nail_api::triage`)

The wake time travels with the message as a server-readable keyword instead of an installation id: an
installation id would leave mail hidden forever when its installation is gone, and the keyword lets any
installation wake the mail on time.

1. **Keyword.** `snooze_until_keyword(until)` = `$NailSnoozeUntil-<Unix seconds>` (prefix
   `SNOOZE_UNTIL_KEYWORD_PREFIX`; `parse_snooze_until_keyword`, `snooze_until_of` = the earliest valid one, so
   two installations re-snoozing at once never hide mail longer than either asked). It is set in the same flag
   change as `$Snoozed`, before the move into the hidden folder (Gmail: one label change; Exchange: a
   category), replaced on a new time and removed on waking or unsnoozing. It is a system keyword
   (`keywords::SYSTEM_KEYWORD_PREFIXES`, generated for the UI, vectors `keywords.json`): never a tag.
2. **Ownership rule.** Every installation treats a message in the hidden folder that carries the keyword as
   snoozed until that time, whether it set the snooze or not (it may record a local snooze for it when sync
   sees it), and wakes it then; the first installation to wake it moves it back, the others see it gone. The
   sweep returns a message to the Inbox at once only when it has neither the keyword nor a local snooze (a snooze
   lost to an older version), and only where the server stores keywords (Gmail, Exchange; on IMAP when some
   message in the hidden folder carries `$Snoozed` or a wake-time keyword, ADR 0273); elsewhere other installations' snoozes cannot be told from lost ones, so the
   sweep leaves such mail listed under Snoozed. Snoozes set by versions before R12 carry no keyword until the
   installation that set them runs R12: it adds the keyword at its first poll after a start (ADR 0273 §6,
   review fix), so another installation's sweep keeps them hidden.
3. **No migration.** The local `snoozed_messages` table is unchanged (folder marks gain a kind for other
   installations' Snoozed folders, schema v32, ADR 0273 §3).

### 3. Tag line facts (`nail_api::domain::SummaryFacts`)

1. **Fields.** `MessageSummary.facts` and `ThreadSummary.facts` (`SummaryFacts`, flattened: on the wire
   `attachment_count?`, `invitation?`, `warning?` beside the other fields, left out when unknown / none):
   - `attachment_count: Option<u32>` — the attachments the reader lists (without the images its body shows);
     `None` = not known yet;
   - `invitation: Option<ItipMethod>` — the iTIP method of the calendar part;
   - `warning: Option<SummaryWarning>` — `security::summary_warning` over the reader's warnings, the most
     serious of `link` < `sender` < `attachment` (labeled enum, `summary-warning-*` in `core.ftl`).
   A conversation folds its messages' facts newest first with `SummaryFacts::merge` (counts add up, the newest
   invitation, the most serious warning).
2. **Store.** Columns `messages.attachment_count`, `invitation`, `warning` (**schema v30**, `NULL` = unknown /
   none). The v30 migration stays SQL-only. Rows stored before v30 that have a stored body get their facts in the
   core's start-up maintenance (`ingest::backfill_facts`, run from `search::run_maintenance`, through
   `Store::messages_missing_facts(after_rowid, limit)` and `Store::set_summary_facts`): each row is filled once,
   and a sync that wrote facts first wins. The pass runs to its end once per store (`Store::facts_backfilled`,
   a store-internal setting): encrypted mail keeps an unknown count, so its rows would otherwise be parsed again
   at every start (review fix). Headers-only rows get their facts when the body arrives
   (`Store::attach_body` takes the facts). Encrypted mail (multipart/encrypted, S/MIME enveloped, inline PGP)
   stores the header facts only (unknown count, the sender check), because sync never decrypts.
3. **Engines.** With a stored body (IMAP and POP3 full sync, local mail, Gmail `raw`, Graph / EWS MIME) the
   facts come from `nail-mime`'s parse, the same the reader uses. Headers-only rows use the server's structure
   where there is one (IMAP `BODYSTRUCTURE`, Gmail `payload.parts`, Graph `hasAttachments` /
   `meetingMessageType`, EWS `HasAttachments` / meeting item classes) or what the headers tell (`Content-Type:
   text/calendar; method=…`, the sender check), and fill the rest when the body arrives.
   As built, one core function fills the facts for every engine: `ingest::summary_facts(raw, parsed,
   headers_only)`, called in the parallel prepare step and for bodies fetched on demand. For a full body the
   invitation is the method `nail_itip::find_itip` reads (`METHOD` before the `method` parameter, as on the
   invitation card). Headers-only rows use only what the headers tell; the server's structure (IMAP
   `BODYSTRUCTURE`, Graph / EWS attachment and meeting fields) is a follow-up, so such a row shows an unknown
   count, and the UI falls back to the plain attachment marker, until its body arrives.

### 4. Tag states for a whole list (`nail_api::mail_actions`)

`Request::GetTagStates { targets }` → `Response::TagStates { counts: TagStateCounts { messages, tags:
[TagState { tag, spellings, messages, mark }], as_of } }`. The core counts the user tags (system keywords left
out) of the messages a tag change on the same targets reaches (`MailAction::Tags`'s reach: a conversation counts
every message), a list target included; `TagStateCounts::count` is the one rule (tags grouped by `tag_key` =
`to_lowercase`, `TagMark::of`: `all` / `some` / `none`; ported as `ui/src/api/tagStates.ts` for the mock,
vectors `tag-states.json`). With a list among the targets `as_of` is the mark of the counted mail, and the
window applies its change with that `as_of`. Errors as for `ResolveMailTargets` (an empty tag change is no
error here); remote sessions count within the grant. The label window uses the answer for every target set,
so the UI no longer counts tags itself.

### 5. Printing HTML mail (`nail_api::print`)

`Request::GetPrintMessage { job_id, message_id }` → `Response::PrintMessage { message: PrintMessage {
message_id, html, left_out } }`: the HTML as the reader shows it, made self-contained by the core — sanitized as
for the reader, inline (`cid:`) images and the remote resources that may load embedded as `data:` URLs, no other
reference, no scripts, forms, handlers, `<base>`, `<meta http-equiv>` or `<link>`. Remote resources load only
where the reader would load them (message, sender or domain permission, or the user's choice for the message)
and the job asks for them (`PrintOptions::remote_images`); the core fetches them through the remote-content
proxy, at most `MAX_PRINT_EMBED_BYTES` (25 MiB) in all; what is not embedded is counted in `left_out` and
prints like blocked content. `html` is `null` for text-only mail. `not_found` with `print-job-expired` or
`print-message-not-in-job` (the message is neither the job's message nor one of its thread's); remote sessions
need the message readable.

The print view renders `html` in a shadow root of its own document: same origin, so it is measured and
paginates with the page, and the desktop's print dialog, `PrintToPdf` and the browser's print in web mode print
it alike. This is the one place mail HTML renders outside the sandboxed frame; it is safe because the document
the core hands over holds no active content and references nothing, and the app's CSP (script hashes only)
stays the second line. The view reports `PrintViewReady` once every image decoded.

### 6. Link actions in the reader (what R10 covers, what remains)

R10 (ADR 0264) gives links inside the frame a menu: the frame script reports `{href, index, text}` with
`FrameMenuReport.link`, and the reader opens `context:message-view.link` (or `…address` for `mailto:`) whose
`slot "plugins"` holds the commands plug-ins *place* in that menu (`contributes.placements`). The plug-ins'
`linkActions` (offered per link by host pattern, `linkActionsFor`, run with `RunPluginAction` and a `link`
target) reach no menu: `LinkActionMenu` is mounted nowhere. Remaining gap, P4: the link and address menus' plug-in
slot also lists the `linkActions` that match the link (`linkActionsFor(plugins, href)`), attributed per plug-in
like the slot's commands, run with `{kind: "link", url: href, text, message_id}`. No contract change is needed;
the `PluginLinkActionDef` doc comment is updated when it lands.

### 7. Checks

- Plain text in High contrast at 1280 px (no double wrap of 72-character lines) and forwards of HTML mail with
  inline images (previews load) are checked by P4 and P3; what is still broken is fixed, the rest dropped.

### Slots, mocks and texts

- **Until the packages land** the core answers `GetTagStates`, `RetrySend`, `DismissSend` and
  `GetPrintMessage` with `unsupported` (`nail-core` `tag_states.rs`, `send_copies.rs`, `print.rs`; an unknown
  outbox entry or print job is `not_found` first), stores no facts or copies and writes no snooze keyword.
- **UI mocks** answer all of them: `api/mockMailActions.ts` (`GetTagStates`), `api/mockOutbox.ts` (copies,
  `RetrySend`, `DismissSend`, `CancelSend` refusal; `behaviour.refusedBcc` makes Bcc copies fail),
  `features/print/mock.ts` (`GetPrintMessage`). Rows read the typed facts (`widgets/MessageList.tsx`).
- **Texts:** `core.ftl` (`summary-warning-*`, `outbox-not-failed`, `outbox-not-partly-sent`,
  `outbox-partly-sent`), `print.ftl` (`print-message-not-in-job`); new UI feature slot `features/sending`
  with `locales/{en,de}/sending.ftl` (the partial-send notice).
- **Release slots:** "Nail 0.8.17" in `userDocs/en/release-notes.md` and `CHANGELOG.md` `[Unreleased]`.
- **Packages:**
  - P1 (core list and tags): `nail-store` `summary_facts.rs` (v30 columns, reads / writes, optional backfill),
    the facts in `nail-mime` and every engine's summary path (IMAP, POP3, local, Gmail, Graph, EWS),
    `nail-core` `tag_states.rs`, Rust tests. No further migration.
  - P2 (core sending and snooze): `nail-store` `send_copies.rs` (v31) and the outbox rows, `nail-core`
    `outbox.rs` / `send_copies.rs` / `crypto.rs` copies, SMTP and API sends, `snooze.rs` and `nail-triage`
    snooze with the keyword rule, Rust tests with mock-server round trips. A further migration takes v32.
  - P3 (printing and forwarding): `nail-core` `print.rs` (`GetPrintMessage`), `features/print`
    (`PrintView.tsx`), `app/src-tauri` `printing.rs` if needed, the composer's forward path for inline images,
    tests.
  - P4 (UI): the tag line (`widgets/MessageList.tsx`), the label / category window
    (`features/mail-actions/tags.ts` on `GetTagStates`), `features/sending` and the outbox / status bar, the
    reader's link menu slot (`features/menus`, `features/plugins`), plain text in High contrast, `locales/en`,
    the R12 block of `defaults/theme.kdl`, e2e `r12-p4-*.spec.ts`.

## Consequences

- A failed Bcc copy can be retried or given up without the visible recipients getting the message twice; the
  user sees exactly who did not get it.
- Snoozed mail stays hidden on every installation until its time and wakes even when the snoozing installation
  is off; a server without keyword support keeps the old single-installation behaviour, minus the sweep.
- Rows show attachment, invitation and warning facts without loading messages; the store grows by three
  nullable columns.
- The label window shows checked / mixed / unchecked for any selection, a whole list included, from one rule in
  the core.
- HTML mail prints as shown, with no network access from the print view.
