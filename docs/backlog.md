# Backlog

Items that are agreed but not scheduled yet: deferred work, follow-ups and known gaps, collected from the follow-up
and deferral notes in `docs/plan.md`, the ADRs and the project memory. Move an item into `docs/plan.md` "Current
wave" when it gets scheduled, and remove it here when it is done.

Columns: **Source** names the section of the full plan (follow-up notes of a milestone or wave; `git
show 6dea6bc1:docs/plan.md`) and the ADR that recorded the item. **Size** is a rough estimate: S = hours to a
day, M = a few days, L = a week or more. Items marked "(check)" may have been done or changed since they
were recorded; confirm before scheduling them.

The release gates for 1.0 (security review, code signing, smartcard hardware, the update key, the external pentest,
the encryption-at-rest default) live in `docs/release-checklist.md` "Human gates" and are not repeated here.

## Before v1.0

Decided for v1.0 (2026-12-02); the rest of this file waits until after v1.0 unless it is moved here.

### Mail lost, duplicated or wrong without the user seeing it

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| MAPI registry values | Confirm which values the Windows MAPI stub reads (`DLLPathEx` vs `DLLPath`, HKCU vs HKLM default client) with a real `mapi32.dll` call. | plan.md M4b follow-ups (ADR 0088) | S |
| MAPI install option | The NSIS MAPI option's elevated step runs only with a UAC prompt; updates do not refresh that copy. | plan.md M4b follow-ups (ADR 0089) | M |
| Draft import edge cases | Drafts of non-IMAP accounts without a Message-ID; reply-all drafts from other clients; Markdown drafts import as HTML. | R4 follow-ups | M |

### S/MIME revocation

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| S/MIME revocation | No revocation checking for S/MIME certificates. | plan.md "Carried items not in M2" | M |

### Real services

The Google test account and the Outlook.com account in "Real-account and real-server testing" below run before v1.0.

## Mail and conversations

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| Tags on moves inside an Exchange account and on rule copies | Mail moved between two mailboxes of one Exchange account (`ExchangeMailEngine::move_to_mailbox`) carries no tags; only moves and copies into another account do. A rule's copy into a Gmail or Exchange folder is stored only locally: only IMAP targets queue an `AppendMessage`. | plan.md R15 follow-ups (ADR 0282) | S |
| Tag line facts of headers-only rows | Headers-only rows (and encrypted mail) show an unknown attachment count until the body arrives; IMAP `BODYSTRUCTURE` and the Graph / EWS attachment and meeting fields would fill it from the server's structure. | plan.md R12 follow-ups (ADR 0272) | M |

## Rules, search and junk

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| Other headers as rule values | `MessageFacts` offers no values of other headers. | plan.md R2 deferrals (ADR 0225) | M |
| Sieve upload in two steps | `nail_sieve::upload` split into prepare (list, get, compile, CHECKSCRIPT) and commit (PUTSCRIPT, SETACTIVE): the core compiles and checks the script a second time before it records the upload. | V1 (ADR 0285) | S |
| Old rules after a lost upload answer | After an upload whose answer was lost, `SieveHistory::stale` compares only with the last confirmed script; when the server took the new one, the notice is wrong until the next login. | V1 (ADR 0285) | S |
| Rules renamed by hand without an id | A rule renamed in `rules.kdl` without an `id` counts as deleted plus new while uploads fail, so Nail may run it beside the server's old form; `ran_at` could also compare the digest. | V1 (ADR 0285) | S |

## Calendar, contacts and tasks

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| Quick add in other languages | Reading a sentence into an event knows only English words: other languages need a keyword table in `nail-event-text` (`keywords.rs`, a match arm per language). | plan.md R8 follow-ups (ADR 0251) | M |
| Mock RDATE periods | The UI mock does not shift `Recurrence.periods` when it moves a series. | plan.md R8 follow-ups (ADR 0254) | S |
| Snooze alarms on the server | RFC 9074 snooze alarms are not written to the server (snooze is local; dismiss writes `ACKNOWLEDGED`). | plan.md M3a follow-ups | M |
| Task invitations | Only `VEVENT` scheduling; `VTODO` invitations show `no-event`. | plan.md M3b follow-ups (ADR 0066) | L |
| iTIP methods | `ADD` is applied but not built; `COUNTER` / `REFRESH` / `DECLINECOUNTER` always go by iMIP. | plan.md M3b follow-ups (ADR 0066) | M |
| Delegation | Delegation basics only (one delegate); delegates sending with `SENT-BY` are warned about, not applied (no delegate list). | plan.md M3b follow-ups (ADR 0068) | M |
| Schedule inbox | Schedule-inbox items are acknowledged, not applied (servers that only fill the inbox would need it). | plan.md M3b follow-ups (ADR 0068) | M |
| Occurrence answers | Answering an occurrence from the invitation card needs the event in a calendar. | plan.md M3b follow-ups | S |
| Exchange calendars | Exchange calendars cannot be created or renamed from Nail. | plan.md M3c follow-ups (ADR 0077) | M |
| EWS series time zones | EWS series in zones without a Windows id. | plan.md M3c follow-ups (ADR 0074) | M |
| Series outside the window | No periodic re-read of series outside the calendar window. | plan.md M3c follow-ups | S |
| Graph meeting creates | `MeetingSend::None` on Graph creates. | plan.md M3c follow-ups (ADR 0073) | S |
| To Do and Exchange contacts | To Do linked resources are not written back, subtasks only one level deep, no nested contact folders. | plan.md M3c follow-ups (ADR 0073) | M |

## Accounts and engines (IMAP, Gmail, Graph, EWS)

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| Exchange Snoozed folder lookup | Each Exchange sync pass lists the folders once more while an account has no Snoozed folder record yet (one request per pass). | plan.md R15 follow-ups (ADR 0282) | S |
| Gmail listing | Raw messages of a listing are fetched one by one (no headers-only policy for Gmail). (check) | plan.md M3b follow-ups (ADR 0067) | M |
| Gmail drafts | `drafts.update` / `drafts.send` are unused. | plan.md M3b follow-ups (ADR 0067) | M |
| Gmail batched writes | `threads.modify` and batched `messages.trash` are unused. | plan.md P3 deferrals | S |
| Request limits across engines | No per-user request limiting across engines. | plan.md M3b follow-ups | M |
| Exchange sign-in and discovery | Autodiscover with a password or another Windows account; SCP lookup. | plan.md M3c follow-ups (ADR 0075) | M |
| Exchange delegate rights | Delegate rights (`GetDelegate`) are not shown in the UI. | plan.md M3c follow-ups | M |
| Discovery hardening | DNSSEC-validated SRV, a public-suffix list, DNS TXT discovery paths (needs a TXT lookup in `nail-discovery`). | plan.md "Carried items not in M2", M3a follow-ups | M |

## Sync and operation queue

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| Inbox before the first full pass | An IMAP account shows online before its first full sync pass ends, and new inbox mail waits for the whole pass (about 12 s under load). Sync the inbox first, or show a syncing state. | plan.md R15 follow-ups (ADR 0283) | S |
| Replay and sync loop | Replay and sync stay sequenced in one loop (the replay connection only keeps the main connection's mailbox). | plan.md M2c follow-ups (ADR 0048) | M |
| Source left after a dismissed deletion | When the copy of a move out of a Gmail or Exchange account is filed, the deletion at the source fails and is dismissed, the source's message stays on its server but shows only after the next full listing (IMAP sources are fetched again). The same holds for a dismissed permanent delete on an API account. | V1 (ADR 0286) | S |
| Late or rewritten copies of a move | A server that carries out an `APPEND` only after the client gave up and searched, or that rewrites mail without a Message-ID while filing it, can still end with two copies. | V1 (ADR 0286) | M |
| Later writes of a message moved between API accounts | Operations queued on a message while it moves between Gmail and Exchange accounts still name its old remote id. | V1 (ADR 0286) | S |
| Flags of a recognised Exchange copy | An upload that was stored although setting its flags failed is recognised as the copy, without its flags. | V1 (ADR 0286) | S |
| Cost of moving mail without a Message-ID into Exchange | Each such move costs a delta request, or a full listing of the folder when it has no usable cursor. | V1 (ADR 0286) | S |

## Windows, dialogs, settings and layout

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| Events during a first fetch | TanStack Query does not cancel a query's first fetch on `invalidateQueries`, so an event that arrives during it is lost. Only the PIM handler uses `invalidateWhileLoading` (`features/pim/queries.ts`); move it to a shared place and use it for every event-driven invalidation (e.g. `refreshMail` in `App.tsx`). Also: `createNow` in the contact groups window clears the New group field when the answer arrives, dropping text typed meanwhile. | plan.md R15 follow-ups (ADR 0283) | S |
| Remaining fields on the shared picker | Plug-in folder-picker nodes, Gmail's parent label, Exchange shared-mailbox address and room lists, the composer's From and the scheduling attendee field. | plan.md R3 deferrals (ADR 0228) | M |
| Appearance preview | Appearance has no live preview before Save. | plan.md R6 follow-ups (ADR 0242) | M |
| Window close hook | A `beforeClose` hook in the window layer instead of the composer's session-sync close guard; a time-out for a pop-out page that never answers the OS close request. (check) | plan.md M5c follow-ups (ADR 0122) | M |
| Pop-out preparers | Pop-out preparers for the remaining stateful editors so they can opt in (the rules window has one). | plan.md M5c follow-ups (ADR 0119) | M |
| Window manager | Resize handles outside the frame (they sit over the body's scrollbar); snapping to the top edge / quarters; a backwards window cycle; per-session geometry for remote browsers. | plan.md M5c follow-ups (ADR 0117) | M |
| Shell and views | Restoring the remembered view needs a view host (the fallback opens nothing); hidden views stay mounted; the UI state (last view, settings section) is shared between desktop and remote sessions. | plan.md M5b follow-ups (ADR 0110) | M |
| Rail | The unread badge relies on the "All accounts" virtual account; no visible "View" affordance on the rail (a rail button changes every visual baseline). | plan.md M5b, M5d follow-ups; left out of R8 (ADR 0251 item 11) | S |
| Application menu | The application menu (`menu "app"`) is unused in the web UI. (check) | plan.md M2c follow-ups (ADR 0092) | S |
| Customize mode | Remembered collapse of panes; focus on a widget just added; hidden nodes nested in a pane are not shown; the main window's rail / view host is not customizable; docking above / below inside a stack wraps it in a new split. | plan.md M5d follow-ups (ADR 0133) | M |
| Theme editor | User theme files are not backed up before edits; the preview shows tokens, not part rules; a user theme's preview in the list shows its base palette, not its overrides. | plan.md M5a, M5d follow-ups (ADR 0135) | M |
| Theme files | A `theme.kdl` that no longer resolves on a newly active theme only logs a warning (no `ConfigErrors`); old user files with `mode=` mix palettes (offer a migration). (check) | plan.md M5a follow-ups (ADR 0104) | S |

## Plug-ins

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| Runtime limits | No cumulative quota and no wall-clock limit for promises left pending (only `activate` has 30 s). | plan.md M2d follow-ups (ADR 0056) | M |
| Plug-in search | With decrypted indexing on, plug-in searches leave out every encrypted message; `nail.mail.search` is local-index only. | plan.md M2d follow-ups (ADR 0056) | M |
| Cc in lists | `Cc` only in `nail.mail.get`; lists and searches carry none. | plan.md M2d follow-ups | S |
| Panel values | Values sent by panel buttons are not filtered against the last rendered panel tree (dialog values are). | plan.md M2d follow-ups | S |
| Event routing | Plug-in dialog / notification events are broadcast to every connected UI and filtered by `client_id` in the UI, not in the transport. | plan.md M2d follow-ups | M |
| SDK | `@nail/plugin-api` is not published; `src/api.ts` mirrors `prelude.js` by hand; `checkManifest` / `checkTree` cover the main rules only. | plan.md M2d follow-ups (ADR 0053) | M |
| Generated SDK types | Generated SDK types for `PluginCollection` / `PluginContact` / the write inputs. (check) | plan.md M4a follow-ups (ADR 0082) | M |
| Markdown in plug-in trees | A CommonMark subset (no tables or nested lists); how `window.open` of Markdown links behaves in the Tauri webview is unverified. | plan.md M2d follow-ups (ADR 0052) | S |
| Merge dialog | The merge dialog cannot start from a given text, so the placements step reuses its requests. | plan.md M2d follow-ups | S |
| Hook filters | A per-message matcher for hook filters (now a folder search). | plan.md M4a follow-ups (ADR 0081) | M |
| Hook state across restarts | Vetoes, before-send headers and MRTR request states are in memory (lost on restart). | plan.md M4a follow-ups (ADR 0081) | M |
| Tool argument validation | Full JSON Schema validation of plug-in MCP tool arguments. | plan.md M4a follow-ups | M |

## MCP and agents

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| Activity view | An "all entries" MCP activity view for plug-in writes without a client. | plan.md M4a follow-ups (ADR 0083) | S |

## Security, encryption and remote UI

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| S/MIME structure | S/MIME inside `multipart/mixed` (a list footer after a signed entity) is not unwrapped; S/MIME header protection is neither produced nor read. | plan.md M2a follow-ups (ADR 0031) | M |
| Header-protected subjects | They stay `...` in the message list; showing them needs an opt-in cache like decrypted indexing. | plan.md M2a follow-ups | M |
| Autocrypt from old mail | Autocrypt learns only from mail that arrives after a folder's first sync; an import of old mail builds no peer state. | plan.md M2a follow-ups (ADR 0030) | M |
| `authserv-id` suggestions | Can name the receiving server's own domain when the provider adds no `Authentication-Results` and does not strip forged ones. | plan.md M2a follow-ups (ADR 0035) | S |
| SSPI channel binding | TLS channel binding (Extended Protection) for the Windows integrated sign-in. | plan.md M3c follow-ups (ADR 0078) | M |
| Smartcard keys | Keys that need the PIN for every use (`CKA_ALWAYS_AUTHENTICATE`) and EdDSA card keys. | plan.md M4c follow-ups (ADR 0099) | M |
| Re-open locked data | Re-opening a locked data directory (and a hot re-open after a recovery-key restore) without a restart. | plan.md M4c follow-ups (ADR 0099) | M |
| Passkeys | Discoverable-only (no `allowCredentials` for non-resident security keys); `credProtect` is requested, not enforced. | plan.md M2b follow-ups (ADR 0041) | M |
| CSRF key | Per process: browsers fetch a new token after a restart. | plan.md M2b follow-ups | S |
| Remote proxy limits | The proxy limit is per session on the app origin but per client address on the sandbox origin; "load once" lapses after 15 minutes. | plan.md M2c follow-ups (ADR 0048) | S |
| Narrowed remote grants | Sessions narrowed to some accounts see no address suggestions, no rules, and a search total that counts only the page's hits; PIM answers are not narrowed per source. | plan.md M2b, M3a follow-ups (ADR 0042) | M |
| ACME | Wired but untested end to end (needs the network and port 80; internet mode stays locked). | plan.md M2b follow-ups (ADR 0038) | M |

## Desktop integration and installers

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| MAPI on ARM64 | An ARM64X `NailMapi.dll`, so emulated x64 programs on ARM64 can load it. | plan.md M4b follow-ups | M |
| MAPI callers | A low-integrity pipe label if sandboxed (AppContainer) callers matter; elevated callers fail instead of asking the shell to start Nail de-elevated; a squatted pipe name is only logged. | plan.md M4b follow-ups (ADR 0088) | M |
| Policies | Group policies are read once at start. | plan.md M4b follow-ups (ADR 0090) | S |

## Data portability

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| Folders on servers during imports | Imports cannot create folders on servers (the folder-create operation of ADR 0196 is not used by imports). | plan.md M4c follow-ups (ADR 0099) | M |
| Thunderbird calendars | Thunderbird calendars (`local.sqlite`) are not imported. | plan.md M4c follow-ups (ADR 0096) | M |

## Localization

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| Library texts | Texts from libraries (KDL parser, OS errors, regex errors, search parser) stay English `detail` arguments. | plan.md M2c follow-ups (ADR 0046) | M |
| MCP audit texts | MCP audit entries map English details back to texts; a store column would be cleaner. | plan.md M2c follow-ups (ADR 0049) | S |
| Headless `nail mcp` language | Headless `nail mcp` does not read the Windows UI language. | plan.md M2c follow-ups | S |
| Invitation dates and locale | iMIP texts show dates numerically (no ICU-style formatter); the iTIP locale is the core's, not per identity. | plan.md M3b follow-ups (ADR 0066) | M |
| Edit issue texts | `edit-issue-*` texts could show the extra Fluent arguments (`detail`, `window`, `toolbar`, `kind`). | plan.md M5d follow-ups (ADR 0136) | S |
| Date inputs | Native date inputs follow the browser / OS language. | plan.md M2d follow-ups | S |

## Code quality and docs

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| Shared debounce | Move the remaining composer / merge-dialog debounces onto `state/debounce`. (check) | plan.md Q2 follow-ups (ADR 0177) | S |
| Content lines | One content-line layer for `nail-dav` and `nail-ical`. (check) | plan.md Q2 follow-ups | S |
| Shared test data and texts | Fixture instants out of `nail-util`; the iTIP / crypto texts into `common.ftl` once their test harnesses load it. | plan.md Q2 follow-ups | S |

## Tests and flaky tests

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| Interop against real servers | The interop suite (Dovecot, Stalwart, Radicale) and the ManageSieve tests against Dovecot Pigeonhole and Stalwart have not run (they need Docker locally). | plan.md M2c follow-ups, M3 gate (ADR 0201) | M |
| Smartcard PIN dialog scan | A Playwright scan of the smartcard PIN dialog (needs a soft token in `nail serve`). | plan.md M4c follow-ups (ADR 0100) | S |
| Auto-schedule e2e | No e2e for the RFC 6638 auto-schedule path (core tests cover it): `nail serve --seed demo-multi` has no test control that switches the mock CalDAV server's auto-scheduling on. | plan.md M3b follow-ups | S |
| Mock coverage | The Gmail mock's search terms are limited; the EWS mock has no monthly / yearly expansion. | plan.md M3b, M3c follow-ups | S |
| Select-all gate | A 1 200-row e2e variant of the select-all gate. | plan.md R5 follow-ups | S |
| Desktop folder picks in e2e | The desktop host has no test hook for `PickPath` answers and the folder opener, so Save all into a folder and About's Open buttons are covered by Vitest and core tests only. | plan.md R11 follow-ups | S |
| Licences window visual | A visual screen of the third-party licences window once a test build carries the list. | plan.md R11 follow-ups | S |
| OS-level desktop checks | The OS notification look, the tray's OS menu and `contextmenu` after Shift+F10 in WebView2 are not checked automatically. | plan.md M2c, M4b follow-ups | M |
| Exchange move race | A deterministic mock hook for the Exchange move race: the mock Graph server needs a hook that runs between two requests (e.g. move a message after one folder's listing), which it does not have yet. | plan.md M5c follow-ups (ADR 0120) | S |
| Flaky: connection-log step | e2e `a11y-windows` connection-log step timed out under heavy load once (passes alone). Not reproduced in R11: the sweep passed 30 of 30 runs and three full suites beside 8 and 16 busy cores (`scripts/stress.mjs`); the sweep's own run-outs came from its axe scans, which now have their own budget (ADR 0271). | memory r6-status | S |
| Flaky: updated meeting request | `nail-core` `tests/scheduling.rs` `organizers_invite_record_replies_and_answer_counters` timed out once (30 s) waiting for the updated REQUEST in a full `cargo test --workspace` run beside the formatters. Alone it takes 16 s (each iMIP send waits the 5 s undo-send delay); 16 of 16 runs passed with 8 copies at once. | plan.md R15 follow-ups | S |
| Flaky: settings save under load | e2e `a11y-windows` Gmail step: after `syncAccount` the shared `saveSettings` waits 5 s for the save bar to close after `UpdateAccount`; beside 16 busy threads it failed about 5 times (it awaits store calls and `reconcile_pim_sources`). Several specs still open a fresh server with `page.goto` and a 5 s wait for rows instead of `openMail` (`accounts`, `composer`, `p2-quickwin`, `p3-actions`, `r1-live-search`, `search-threads`, `support/compose.ts`). | plan.md R15 follow-ups (ADR 0283) | S |
| Flaky: notification texts test | `app/src-tauri` `tests::notification_texts_are_rendered` hangs about once in 500 runs with 32 copies beside 24 busy cores (R11, `scripts/stress.mjs`). The test body finishes and the service is dropped; the hang is in removing the test's temporary data directory (`TempDir` drop): a directory enumeration after the last entry was deleted waits in the kernel (thread state Executive, no CPU) for over ten minutes. A plain program creating and removing similar trees 9 600 times under the same load never hung. Next: a kernel stack (WinDbg / Process Explorer) of a hung copy. | plan.md R8 follow-ups (ADR 0255), ADR 0271 | S |
| Flaky: Exchange categories test | `nail-core` `tests/exchange.rs` `categories_automatic_replies_and_rooms` failed once on a machine about 5x slower. Not reproduced in R11: 160 runs of the whole binary, 16 copies at once beside 16 busy cores (each run 70–90 s instead of 16 s). One copy lost another test to the OS (`WSAENOBUFS` binding a mock server), not this one. | memory r5-status, ADR 0271 | S |
| Flaky: lost start-up asset | Under full parallel e2e load a start-up module request of `nail serve` (`assets/app-*.js`) failed once with status -1, so the app never started and `openMail` timed out (`m5c`, `m5b`, `r7-p3-views` once each; they pass alone). Not reproduced in R11 (three full suites beside 8 and 16 busy cores). Sockets in TIME_WAIT stayed below 1 200 (no port exhaustion); a likely link is the OS running out of socket buffers (`ERR_NO_BUFFER_SPACE` / `WSAENOBUFS`, seen once in R11 in a Rust test under extreme load). The same symptom once in the R11 integration's full e2e run without extra load: `p1-windows` "scheduling" found no message rows after 30 s in `openMail`; it passed 5 of 5 alone (its trace was overwritten by the reruns). | plan.md R8 follow-ups, ADR 0271 | S |
| Flaky: failed-operations count | e2e `r4-status-failures` (line 86): the operations item stayed at 1 for 30 s once in a full run. Not reproduced in R11: 20 of 20 runs beside 8 and 20 busy cores, and three full suites. | plan.md R8 follow-ups, ADR 0271 | S |
| Flaky: quoted replies test | `nail-core` `tests/m1b.rs` `replies_and_forwards_are_quoted_in_every_mode` hung once without CPU use for over 15 minutes. Not reproduced in 25 runs alone and 6 runs of the binary. If it hangs again, take a stack dump before ending the process. | V1 | S |
| Flaky: unverified settings test | e2e `accounts.spec.ts` "settings that could not be verified come with a warning": the page took longer than 5 s to load once in a full run; passed alone. | V1 | S |
| Failing label and Exchange writes in e2e | The demo server has no control that makes the next Gmail label or Exchange write fail, so Playwright covers only failed folder changes; a failed move that "cannot tell" (`move-copy-unclear`) has no scenario either. | V1 (ADRs 0286, 0287) | S |
| Core tests of further write targets | A failed Exchange rule write is covered by store tests only; moves between accounts are not tested against an EWS target. | V1 (ADRs 0286, 0287) | S |

## Performance

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| Smaller parts of large actions | A smaller store transaction inside a part, if the UI must stay snappier (each 10 000-message part holds the store about 1.6 s). | plan.md R5 follow-ups (ADR 0236) | M |
| Replay of large IMAP moves | Profile the replay of 25 000 IMAP moves (about 1.2 ms per message). | plan.md R5 follow-ups | M |

## After v1.0

| Item | What is missing | Source | Size |
| --- | --- | --- | --- |
| Plug-in and theme gallery | A curated plug-in / theme gallery ("curated when we're done"). | plan.md section 9 scope decisions, section 11 | L |
| macOS and Linux releases | Builds and installers for macOS and Linux (the code already builds and tests there). | plan.md section 11 (ADR 0202) | L |
| Mobile apps | Mobile clients. | plan.md section 11 | L |
| German translations | The German catalogs in `locales/de/` (every `.ftl` file, including the PIM, desktop, system and newer catalogs) and the German installer strings. | plan.md section 11, M2b–M5d follow-ups | L |
| Push relay | A push relay for Graph and Gmail (desktop clients poll with delta queries / history). | plan.md M3 scope decisions | L |
| Internet mode | Unlocking internet mode for the remote UI (needs the external pentest, release checklist gate 7). | plan.md M2 / M4 human gates | L |

## Real-account and real-server testing

Decided: the Google and Outlook.com tests run before v1.0, the other real-service tests wait; until then the automated suites use mock servers and recorded fixtures.

| Item | What it covers | Notes |
| --- | --- | --- |
| Google test account (before v1.0) | Gmail API engine, Google CalDAV/CardDAV, OAuth sign-in | Whoever runs these tests creates the account (phone verification, Google's terms). Then: Google Cloud project, Gmail API enabled, OAuth consent screen in "Testing" mode with the account as test user (full Gmail scope without app review), desktop OAuth client id into `accounts.kdl` `oauth_providers`. In Testing mode refresh tokens expire after about 7 days (check), so a longer trial needs re-sign-in. Google CalDAV / CardDAV also need the calendar and contacts scopes on the client. |
| Outlook.com account (free, before v1.0) | Graph engine for personal accounts: mail, calendar, contacts, To Do | Free Entra app registration. Does not cover shared mailboxes, rooms, business inbox rules / out of office, or EWS. |
| Microsoft 365 Business tenant | All of Exchange Online: shared mailboxes, rooms, rules, out of office, invitations between users | Business Basic trial (about one month free, then a small per-user fee; check current prices) with the free `onmicrosoft.com` domain, 2–3 users. Alternative: Microsoft 365 Developer Program sandbox, if eligible (eligibility was restricted, e.g. to Visual Studio subscribers — check). |
| grommunio in the interop run | EWS engine against a real EWS implementation | Open-source groupware with EWS, runs as a container next to Dovecot, Stalwart and Radicale. Complements, does not replace, a Microsoft Exchange Server. |
