# Nail — Implementation Plan

Source of truth for *what* to build: [`design.md`](design.md). This file says *how* and *in which order*.

## 1. Ground rules (apply to every work package)

- **Tests from day 1.** Every work package lands with unit tests. Every user-visible behaviour lands with at least one Playwright scenario. A work package is not done while `cargo test --workspace`, `npm test` or `npm run e2e` is red.
- **Docs split.** Internal material goes to `docs/` (this plan, the design, ADRs in `docs/adr/`, dev notes). User-facing manuals and references go to `userDocs/<lang>/` (`userDocs/en/` written, `userDocs/de/` empty for now).
- **Languages.** No literal user-visible strings in React or Rust. Strings live in Fluent catalogs `locales/en/*.ftl` (complete) and `locales/de/*.ftl` (same files, empty). Missing keys fall back to English per key.
- **Everything themeable.** React components never use inline styles or hard-coded class names. They emit `data-part` attributes; all styling comes from the compiled theme. Enforced by an ESLint rule and a unit test.
- **The core owns data.** The UI talks only to `NailClient`; business logic lives in Rust.
- **Windows first.** Develop and test on Windows 11 (x64). macOS/Linux/mobile later.
- **Decisions are recorded.** Any library choice or deviation from `design.md` gets a short ADR in `docs/adr/NNNN-title.md`.

## 2. Environment facts

| Tool | Version | Note |
| --- | --- | --- |
| Rust | 1.97.1, `x86_64-pc-windows-msvc` | Builds and links fine |
| Node / npm | 26.7.0 / 11.19.0 | **pnpm is not installed** → npm workspaces instead of pnpm (ADR 0001) |
| git | 2.55 | Repo initialized on `main` |
| docker | not installed | Integration tests use in-process mock servers (`nail-testkit`); real Dovecot/Stalwart/Radicale containers run in CI later |
| gh | not installed | No GitHub remote yet |

The master repository is never built in; all work happens in clones `<work root>/nail-work-<N>` (branch `work-<N>`), each with its own `target/` and `.nail-build/` (ADR 0132; earlier, a local `.cargo/config.toml` moved `target/` to `%LOCALAPPDATA%\nail-build\target`).

## 3. Repository layout

```text
Cargo.toml                 # workspace; default-members exclude the Tauri app
package.json               # npm workspaces: ui, e2e
crates/
  nail-api/                # shared request/response/event + domain types (serde + ts-rs → ui/src/api/generated)
  nail-config/             # KDL theme/layout parsing, validation, defaults, JSON Schema, watcher
  nail-store/              # SQLite metadata, content-addressed blob store, operation queue
  nail-mime/               # MIME parsing → summaries/bodies, HTML sanitizing
  nail-proto-imap/         # IMAP client (read-only in M0)
  nail-testkit/            # mock IMAP server, .eml corpus, fixtures, demo seed
  nail-core/               # service: routes Requests, owns store/config/sync, emits Events
  nail-server/             # axum: serves UI bundle, WebSocket API, blob endpoint
  nail-cli/                # `nail` binary: serve, (later) mcp, plugin
app/src-tauri/             # Tauri 2 desktop shell (one `nail_call` command + event bridge)
ui/                        # React + TS + Vite renderer
e2e/                       # Playwright tests (web mode + later packaged app)
defaults/theme.kdl, defaults/layout.kdl
locales/en/*.ftl, locales/de/*.ftl
docs/ (internal)  userDocs/en, userDocs/de (user-facing)
.github/workflows/ci.yml
```

## 4. Key technical decisions for M0

| Topic | Decision | Why |
| --- | --- | --- |
| RPC shape | One transport-agnostic JSON protocol: `Request` enum → `Response`, plus `Event` stream. Tauri exposes it as a single `nail_call` command + `nail://event`; the server exposes it over one WebSocket | The UI is identical in the desktop app and the browser; one code path to test |
| TS types | `ts-rs` generates TypeScript from `nail-api` into `ui/src/api/generated/` (checked in; a test fails when stale) | Transport-agnostic, unlike tauri-specta |
| Config format | KDL v2 (`kdl` crate), typed models via serde-like mapping, JSON Schema via `schemars` | Decided in design review |
| Store | `rusqlite` (bundled SQLite, WAL), hand-rolled numbered migrations, blobs = sha256-addressed zstd files | Simple, no ORM |
| IMAP | Agent picks `async-imap` or `imap-next` and records an ADR; must support TLS (rustls) and plaintext (tests) | |
| Server | `axum` + `tokio-tungstenite`, bound to 127.0.0.1 only in M0 (auth arrives with remote-UI work in M2) | |
| UI stack | React 19, Vite, TanStack Query + Zustand, TanStack Virtual, Fluent (`@fluent/bundle`), Vitest + Testing Library, ESLint | Per design |
| E2E | Playwright against `nail serve --seed demo` (web mode) | Same UI as desktop; runs headless in CI |

## 5. Milestone M0 — Foundations (detailed)

Gate: the default UI is driven entirely by `defaults/theme.kdl` + `defaults/layout.kdl`; unit and Playwright tests run in CI.

### WP0 — Scaffold and contract

- Cargo workspace with all crates above (compiling stubs), npm workspaces (`ui`, `e2e`), `rustfmt.toml`, clippy config, ESLint/Prettier, `.github/workflows/ci.yml` skeleton.
- `nail-api`: domain types (`AccountId`, `Account`, `Folder` with role, `MessageId`, `MessageSummary`, `MessageBody` {text, sanitized_html, attachments}, `Flags`), `ResolvedTheme`, `ResolvedLayout` (opaque JSON trees in M0), `Request`/`Response`/`Event` enums, error type; ts-rs export + staleness test.
- ADR 0001 (npm workspaces), ADR 0002 (RPC protocol).
- **Done when:** `cargo test --workspace`, `npm test` pass on the empty skeleton.

### WP1 — nail-config (theme + layout)

- Parse `theme.kdl` (tokens, modes light/dark, parts with states and data conditions, icons, message section) and `layout.kdl` (windows, containers split/stack/tabs, widgets with options, row templates, actions, keys, toolbars, menus, breakpoints).
- Sparse files with `extends="default"`: merge onto shipped defaults; token references `$color.accent` resolved.
- Validation errors with file, line, column and a readable message; invalid file → keep last valid config.
- JSON Schema export (`nail config schema`) and resolved JSON for the UI.
- File watcher (`notify`) → `Event::ConfigChanged`.
- Ship `defaults/theme.kdl` and `defaults/layout.kdl` describing the three-pane mail UI.
- **Tests:** parsing every section, merge semantics, error positions, round-trip of defaults, schema snapshot.

### WP2 — nail-store

- SQLite schema v1: accounts, folders (role, uidvalidity, uidnext), messages (envelope, flags, thread key, blob hash), op_queue; migrations table.
- Blob store: put/get by sha256, zstd, dedup.
- Operation queue: enqueue → apply locally → pending → replayed via a `Replayer` trait → done/failed; survives restart.
- **Tests:** migrations from empty, CRUD, blob dedup, queue ordering and restart recovery (tempdir).

### WP3 — nail-mime, nail-proto-imap, nail-testkit

- `nail-mime`: parse raw RFC 5322 into `MessageSummary` + `MessageBody`; HTML sanitized with `ammonia` (no scripts, remote images stripped/flagged).
- `nail-proto-imap`: connect (implicit TLS / STARTTLS / plaintext-for-tests), LOGIN + AUTHENTICATE PLAIN, CAPABILITY, LIST with SPECIAL-USE roles, EXAMINE, UID FETCH of flags/envelope/BODY.PEEK[], incremental fetch via UIDVALIDITY/UIDNEXT. Read-only.
- `nail-testkit`: in-process mock IMAP server over a folder of `.eml` files; a corpus of normal, HTML, multipart, malformed and hostile messages; `seed_demo(store)` for the UI.
- **Tests:** MIME corpus snapshots, sanitizer blocks script/tracking pixels, IMAP client against the mock server (list, fetch, incremental, bad credentials).

### WP4 — UI renderer

- `NailClient` interface with `TauriTransport`, `WebSocketTransport`, `MockTransport`.
- Layout engine: resolved layout JSON → React tree via a widget registry; containers `split` (resizable), `stack`, `tabs`; breakpoints by window width.
- Theme compiler: tokens → CSS custom properties; parts → one generated stylesheet keyed on `[data-part]` + state attributes; light/dark mode switch.
- M0 widgets: `account-switcher`, `folder-tree`, `message-list` (virtualized, row templates), `message-view` (headers + sandboxed `iframe srcdoc` with CSP), `toolbar`, `status-bar`, `text`, `spacer`.
- Actions registry + keybindings from the layout (`mail.next`, `mail.previous`, `view.toggle`).
- i18n: Fluent loader, `en` complete, `de` empty, per-key fallback; locale from OS/browser with override.
- ESLint rules: no `style` prop, no literal `className`, no JSX string literals (`react/jsx-no-literals`).
- **Tests (Vitest):** layout engine, theme compiler, template language, each widget with MockTransport, i18n fallback, lint rule self-test.

### WP5 — Core wiring, server, CLI, desktop shell

- `nail-core`: `Service` owning store + config + sync; handles every `Request`; broadcasts `Event`s; sync engine pulls IMAP → store (read-only).
- `nail-server`: axum on 127.0.0.1; serves `ui/dist`, `/api/ws` (RPC + events), `/api/blob/:hash`.
- `nail-cli`: `nail serve [--port] [--data-dir] [--seed demo] [--config-dir]`.
- `app/src-tauri`: Tauri 2 app hosting `Service`; `nail_call` command and event forwarding; loads the same UI.
- **Tests:** Service request handling with testkit, server WebSocket round-trip, CLI arg parsing.

### WP6 — E2E and CI

- Playwright (`e2e/`): `webServer` runs `nail serve --seed demo` on a free port with a temp data dir.
- Scenarios: default three-pane layout renders; folders and messages from seed appear; selecting a message shows its body inside a sandboxed iframe; keyboard navigation; editing the theme file hot-reloads a CSS variable; editing the layout file moves a pane; German locale falls back to English strings; axe accessibility scan passes.
- CI (`windows-latest`): fmt, clippy `-D warnings`, `cargo test`, `npm ci`, lint, Vitest, UI build, Playwright.

### WP7 — Docs

- `docs/adr/*`, `docs/dev-setup.md` (build, test, run).
- `userDocs/en/`: getting started, theme reference and layout reference (M0 subset), `userDocs/de/` placeholder.

## 6. Milestone M1 — Daily-driver mail (detailed)

Status of M0: done (gate passed). M0 follow-ups are folded into the work packages below (marked *carry-over*).

**Automated gate:** all suites green; the Playwright scenarios listed in WP14 and WP25 pass against mock IMAP / POP3 / SMTP servers.
**Human gate (after M1b):** the owner uses Nail as the only mail client for two weeks.

**Status:** M1a and M1b done; the automated gate passed on an independent verify run — `cargo test --workspace` 965 tests, Vitest 416 (stable under CPU load after a timing fix), Playwright 39 scenarios incl. every WP14 and WP25 scenario and the desktop WebView2 smoke test, clippy / fmt / ESLint / tsc / Prettier clean. Review findings fixed (ADR 0028). WP24's toolbar / key binding / column editing UI is deferred (see "M1b follow-ups" below). Next: the human gate (two weeks as the only mail client), which needs the owner tasks below.

### Scope decisions for M1

- Gmail works in M1 through IMAP + SMTP with OAuth2 (XOAUTH2). The Gmail API engine (decided in the design review) moves to M3, next to the other proprietary-API engine (Exchange); both need OAuth app registration and mock REST servers.
- The plug-in preview moves to M2, as the design's plug-in section says.
- OAuth needs registered client ids for Google and Microsoft. Nail reads them from configuration; registering the apps is an owner task (see "Owner tasks"). Tests use a mock OAuth server.

M1 runs as two waves (two workflows), each with its own review, fix and verify stages.

### Wave M1a — Mail engine

#### WP10 — Contract and accounts config (first, sequential)

- `nail-api`: account configuration types (incoming IMAP/POP3, outgoing SMTP, auth method password / OAuth2 / client certificate, TLS mode, sync policy per folder), `Identity`, `VirtualAccount` (members, folder mapping, default identity, per-domain identity rules), `ThreadSummary`, `SearchQuery` / `SearchHit`, `Draft` (plain-text body in M1a; HTML/Markdown fields reserved for M1b), op results.
- New requests: `DiscoverAccount{email}`, `TestAccount{config}`, `AddAccount`, `UpdateAccount`, `RemoveAccount`, `ListIdentities`, virtual-account CRUD, `UpdateFlags`, `MoveMessages`, `DeleteMessages`, `ListThreads`, `GetThread`, `Search`, `SaveDraft`, `SendDraft{delay}`, `CancelSend`, `ListOutbox`. New events: `OpStatus`, `SendStatus`, `NewMail`, `AccountStatus` (online / offline / auth error).
- `accounts.kdl` in the config dir (accounts, identities, virtual accounts; secrets never in the file, only keychain references), parsed in `nail-config` with the same error/position machinery, plus JSON Schema.
- ADRs: accounts file format, protocol additions.

#### WP11 — IMAP engine, full (parallel)

- IDLE with reconnect and 29-minute re-issue; NOOP polling fallback; IDLE on Inbox by default, other folders configurable.
- CONDSTORE/QRESYNC: flag changes and expunges (`VANISHED`) since `HIGHESTMODSEQ`; fallback full `UID FETCH 1:* FLAGS` diff when unsupported (*carry-over: sync picks up flag changes and deletions*).
- Writes: `UID STORE` flags, `MOVE` (fallback `COPY` + `\Deleted` + `UID EXPUNGE`), `APPEND` (drafts, sent copies) with `UIDPLUS` results, folder `CREATE` / `RENAME` / `DELETE`.
- SASL `XOAUTH2` and `OAUTHBEARER`; `COMPRESS=DEFLATE` when offered; `ID`.
- Extend the testkit mock server: IDLE push, MODSEQ / CONDSTORE / QRESYNC, STORE, MOVE, COPY, APPEND, EXPUNGE, UIDPLUS, XOAUTH2, fault injection (drop connection mid-IDLE, slow server).

#### WP12 — Outgoing, POP3, auth, discovery (parallel)

- `nail-proto-smtp`: submission via `lettre` (implicit TLS 465, STARTTLS 587, PLAIN / LOGIN / XOAUTH2), size check, optional DSN; testkit mock SMTP server that records messages.
- `nail-proto-pop3`: in-house client (STLS, USER/PASS, APOP, SASL PLAIN, CAPA, UIDL, TOP, RETR, DELE, QUIT); leave-on-server policies (delete after N days, delete when deleted locally); testkit mock POP3 server.
- `nail-auth`: OAuth2 authorization code + PKCE with a loopback redirect, token refresh, provider registry (Google, Microsoft; client ids from configuration); secret storage in the OS keychain (`keyring`) behind a trait, with an in-memory backend for tests.
- `nail-discovery`: Mozilla ISPDB, `autoconfig.<domain>` and `/.well-known/autoconfig`, RFC 6186 SRV records, Microsoft Autodiscover lookup, common-host guessing; ranked results returned for confirmation. Tests against mock HTTP and DNS layers.

#### WP13 — Store v2, threading, search (parallel)

- Store migration v2: identities, virtual accounts, message tags (IMAP keywords), thread ids, `message_id` / `references` columns, per-folder `highestmodseq`, outbox table.
- Operation queue fixes (*carry-over*): per-account ordering and passes; sync-side merge that keeps local flags while a pending op for that message exists.
- Threading: JWZ over Message-ID / In-Reply-To / References with subject fallback; incremental updates; cross-account threads for virtual accounts.
- `nail-search`: Tantivy index (headers, decoded text, attachment names), incremental add/remove, and the design's query language (`from: to: subject: has:attachment is:unread is:flagged tag: account: folder: before: after: size>`, quotes, AND / OR / NOT, parentheses) with a hand-written parser and precise error positions.

#### WP14 — Integration: accounts, sync, send, virtual accounts, UI

Split in execution: the UI part (WP14-UI) runs in parallel with WP11–WP13 against the WP10 contract and `MockTransport`; the core part and the Playwright scenarios (WP14-core) run afterwards, sequentially.

- `nail-core`: account manager (load/save `accounts.kdl`, keychain), per-account sync engines (IMAP IDLE loop + polling, POP3 schedule), op replayers (IMAP flags/move/delete/append; POP3 delete policies), outbox with undo-send delay and send-later, Sent copy via APPEND (skipped for servers that save it automatically, e.g. Gmail), virtual-account routing (folder mapping by role, Message-ID dedupe, reply identity selection), search and thread requests, `AccountStatus` events.
- UI: account setup wizard (email → discover → confirm → test → save; password or OAuth), account and identity settings, virtual-account editor, unified inbox (built-in "All accounts" virtual account), thread view, flag / move / delete / archive actions with keybindings, search bar with query-language hints, a minimal plain-text composer (upgraded in M1b), outbox view, account status indicators.
- Every new string in `locales/en`; every widget themeable; default layout updated.
- **Playwright:** add an account via discovery against mock servers; unified inbox shows two accounts; flag / move / delete reach the mock IMAP server; a flag change on the server appears in the UI (IDLE); search with the query language; thread view; send a plain-text mail to the mock SMTP server, once cancelled by undo-send and once for real; a POP3 account receives mail; the offline queue replays after reconnect; a virtual account merges folders and dedupes a mailing-list message.
- `userDocs/en`: accounts, virtual accounts, search syntax.

### Wave M1b — Authoring, rules, agents, customization

#### WP20 — Contract for M1b (first, sequential)

Draft rich bodies (HTML, Markdown source, attachments, inline images, reply/forward context), rules model and requests (list / save / test / run / undo run), MCP client grants and audit entries, config write-back requests (layout patches), merge-dialog requests (preview / apply), UI-context plumbing, saved searches.

#### WP21 — Composer (parallel)

- `nail-compose`: MIME building (`mail-builder`): `multipart/alternative` (text + HTML), `multipart/related` for `cid:` images, attachments, optional `text/markdown` part; Markdown rendering with `comrak` (CommonMark + GFM + footnotes + highlighted code); per-identity mail stylesheet inlined with `css-inline`; outgoing HTML sanitized; HTML → text; reply/forward quoting (HTML blockquote, Markdown `>`), top/bottom posting and localized quote header per identity; signatures (HTML and Markdown variants); templates with variables.
- UI: TipTap HTML editor (tables, images, links, source view), CodeMirror 6 Markdown editor with side-by-side preview rendered by the core, plain-text mode; mode switching with a lossy-conversion warning; drafts autosave (local + server Drafts); attachment reminder; identity picker; address autocomplete from collected addresses.

#### WP22 — Rules engine (parallel)

- `rules.kdl` (parsed in `nail-config`) and `nail-rules`: triggers (arrival, on send, schedule, manual), nested all / any / not conditions (headers, regex, query language, attachments, size, date, flags/tags, account, auth results, list-id), actions (move, copy, delete, archive, tag, flag, mark read, forward / redirect, reply with template, notify / suppress, stop); dry-run "test rule"; every run goes through the op queue and can be undone as one unit.
- UI: rule list and visual editor, text view of the same rule, "create rule from message", test-results preview.

#### WP23 — MCP server, read-only (parallel)

- `nail-mcp` with `rmcp`: Streamable HTTP on 127.0.0.1 with per-client bearer tokens; `nail mcp --client <name>` stdio bridge to the running app over a named pipe; the design's resources (accounts, folders, messages incl. raw and attachments, threads, rules, `ui/context`) and read tools (`search_messages`, `get_message`, `get_thread`, `list_folders`, `get_ui_context`); resource subscriptions for new mail and UI context.
- Grants: new clients have **no access until granted** (decided); per-account scope; separate grants for raw source, attachments, encrypted content and UI context; audit log; message content marked as untrusted data.
- UI: MCP client settings (create token, grant scopes, revoke, audit log view); an on-screen indicator while an agent reads the UI context.
- Tests with an MCP client (`rmcp` client) against the server.

#### WP24 — Customization tooling (parallel)

- Inspector: element-picker overlay showing part path, states, matching theme rules and the layout node, with "open file at line".
- Write-back: split sizes, column order, toolbar order and keybinding edits made in the UI are written into `layout.kdl`, with comments and formatting preserved.
- Merge dialog for applying a shared theme or layout (per-section keep mine / take theirs, live preview, conflict flags, backup + revert).
- All config errors shown at once (*carry-over*): an error list per file instead of a single slot; `nail-config` reports every error in a file.
- Saved searches as smart folders placeable in the layout.

#### WP25 — Integration for M1b (sequential)

Wire everything, update the default layout, write docs (`userDocs/en`: composer, Markdown mail, rules, MCP setup, inspector and customization), and add the Playwright scenarios below.

- **Playwright:** compose and send HTML and Markdown mails (assert the MIME parts received by the mock SMTP server); reply quoting in both modes; draft autosave and restore; a rule moves arriving mail and its run can be undone; test-rule preview; an MCP client lists messages only after a grant; the inspector shows a part path; dragging a divider writes `layout.kdl`; the merge dialog applies a theme; the config error list shows two broken files; **desktop app smoke test over WebView2 CDP** (*carry-over*).
- *Done (ADR 0027):* all of the above in `e2e/tests/{composer,rules,mcp,customization,desktop,a11y}.spec.ts`. Additions: `ListDrafts` (drafts are continued from the outbox window, which is how "restore" works after a reload), per-identity `posting` / `mail-style` in `accounts.kdl`, "Retry" for failed writes, axe scans of the demo-multi windows. The desktop smoke test runs locally and is gated behind `NAIL_E2E_DESKTOP=1` in CI.

#### M1b follow-ups (deviations and deferrals)

Recorded by the M1b review (ADR 0028); each becomes an M2 work item unless noted.

- **WP24 editing UI for toolbar order, key bindings and column order** — deferred to M2. The `layout.kdl` write-back for all three exists and is tested (ADR 0026, `ui/src/features/customization/writeBack.ts`); only split sizes are edited from the UI (dragging a divider). Needs a toolbar reorder, a key-binding editor and column reordering in the Customize tab.
- **`nail mcp` bridge over loopback HTTP instead of a named pipe** — kept (ADR 0025: the pipe would need its own auth; the loopback server already checks tokens, Host and Origin).
- **Headless start of `nail mcp`** when the app is not running — deferred to M2 (needs a single-instance lock on the data directory; ADR 0025).
- **`notify` / `suppress` rule actions have no effect** — until new-mail notifications exist (M2 polish).
- **"Create rule from message"** is built in the UI from the summary, without `List-Id` — M2: expose the core's `rule_from_message`.
- **`nail-mime` lists a received `text/markdown` alternative as an attachment** — M2 fix.
- Smaller items from ADR 0027 (right-click menus, alt text of inline images in reopened HTML drafts, lazy-loaded editors, a fixed MCP port setting) — M2 polish.

### Owner tasks (outside the code)

- Register OAuth apps for Google (Gmail IMAP/SMTP scope) and Microsoft (Outlook.com / Microsoft 365 IMAP/SMTP scopes) and provide the client ids.
- Provide real test accounts for the manual two-week gate.

## 7. Milestone M2 — Security, remote UI, server-side rules, polish, plug-in preview (detailed)

**Automated gate:** all suites green, including the Playwright scenarios listed per wave and the new CI jobs (installer build, desktop smoke test, real-server interop).
*Status: M2 automated gate PASSED on the independent M2d verify* — `cargo test --workspace` 1905 tests, Vitest ui 877 + SDK 50 + template 21 (stable over 5 runs, including under CPU load), Playwright 72 scenarios (incl. the desktop smoke test and every wave's scenarios), clippy / fmt / ESLint / tsc / Prettier clean on Windows. Its two findings are fixed post-M2 (`nail plugin dev` reloads a plug-in's catalogs on every hot reload, also when only a locale file changed; host log lines name dev plug-ins by their resolved name). Still unproven until the first CI run on GitHub: the installer smoke job, the desktop smoke job (`NAIL_E2E_DESKTOP=1`), `cargo deny` with advisories and the interop job against real Dovecot / Stalwart servers (offline runs against the mocks pass). Open human gates: the security review sign-off (incl. the plug-in sandbox), the external pentest before internet mode, the owner's decision on the encryption-at-rest default, and OAuth client ids + real test accounts for the M1 two-week gate.
**Human gates:** (1) a security review of crypto, the HTML sandbox and the remote UI (the design's M2 gate; the agents' security reviews prepare it, a human signs it off); (2) an external penetration test before the remote UI's internet mode can be unlocked — that stays locked in M2.

### Scope decisions for M2

- **Licences.** Nail is closed source for now, so M2 adds no GPL/LGPL/AGPL dependency, and `cargo-deny` enforces a licence allowlist in CI. Consequence: OpenPGP uses **rPGP** (`pgp` crate, MIT/Apache) instead of Sequoia (LGPL), unless the owner decides otherwise. MPL-2.0 is acceptable (file-level copyleft, unmodified use).
- **No OpenSSL build dependency** unless an ADR shows there is no pure-Rust or Windows-native alternative (S/MIME: RustCrypto `cms` + Windows certificate store; encryption at rest: evaluated in WP33).
- **Encryption at rest** is implemented as a setting. Its default (on or off) is still an open owner decision; until then it ships **off**, with the recommendation to turn it on recorded in the UI and docs.
- **Internet mode for the remote UI** is built (ACME, hardening) but locked behind a setting that the UI refuses to enable until the pentest gate is recorded.
- The plug-in preview is the design's preview scope: commands, UI contributions, dialogs, read access, notifications, storage. Write access, hooks and the full extension-point list stay in M4.

M2 runs as four waves (four workflows), each shaped like the M1 waves: contract → four parallel packages in disjoint directories → integrate → two reviews (one always security) → fix → independent verify.

### Wave M2a — End-to-end encryption and data protection

**Status:** WP30–WP35 done (ADRs 0029–0034); automated suites green (cargo, Vitest, Playwright incl. `e2e/tests/security.spec.ts`). Review findings fixed (ADR 0035): Autocrypt keys bound to their header's address with per-address trust, signers bound to the displayed `From`, the MCP `encrypted` gate follows the reader, drafts of mail that goes out encrypted (defaults, Autocrypt) stay off the server and earlier plain copies are removed, `authserv-id` trusted only when configured (new `SuggestAuthservId` + account settings "Sender checks"). Next: independent verify; the M2 human security review gate stays open.

#### WP30 — Contract (sequential)

*Done (ADR 0029):* protocol module `nail_api::security` (+ optional fields on `MessageBody`, `Identity`, `Draft`, `SendDraft`; error codes `locked`, `no_key`, `crypto`), identity `crypto` node in `accounts.kdl`, store v5 with tested accessors (keyring, trust, Autocrypt peers, vault state, message security, settings), stub crates with library smoke tests, slots for WP31–WP34 (incl. `nail-mime` modules and `corpus/crypto/{pgp,smime}`). The core serves the security settings and vault status; other security requests answer `unsupported`, and sign / encrypt on send is refused until WP35.
Per-message `SecurityStatus` (signed / encrypted / verified, signer identity, key or certificate id, trust level, chain summary, header-protection state); `AuthResults` (DKIM / SPF / DMARC / ARC from `Authentication-Results`); key and certificate management requests (list, import, export public, generate OpenPGP key, delete, set trust, look up by address via WKD / keys.openpgp.org, import PKCS#12, list Windows-store certificates); per-identity crypto settings (default sign / encrypt, preferred technology, Autocrypt prefer-encrypt); compose-time recipient key status; `SendDraft` sign/encrypt options; encryption-at-rest settings and status; stub crates `nail-pgp`, `nail-smime`, `nail-vault` (at-rest encryption).

#### WP31 — OpenPGP and Autocrypt (parallel)

rPGP-based `nail-pgp`: keyring (public keys + secret keys encrypted with a passphrase or a random key kept in the OS keychain), generate (Ed25519/X25519 default, RSA import), import / export, PGP/MIME sign, encrypt, sign+encrypt, decrypt, verify (RFC 3156); inline PGP read-only; header protection for encrypted mail (encrypted subject shown as "..." on the wire); Autocrypt Level 1 (parse headers, peer state, prefer-encrypt, setup message); key discovery via WKD and keys.openpgp.org behind injectable HTTP; trust model (unknown / verified / autocrypt-gossip). Tests with interoperability vectors (messages produced by GnuPG and Thunderbird checked into the corpus).
*Done (ADR 0030):* rPGP 0.20; GnuPG 2.4 vectors in Thunderbird's MIME layout (`corpus/crypto/pgp/generate.sh`); GnuPG verifies and decrypts Nail's output. Not done: OpenPGP v6 keys / SEIPD v2 output, designated revokers, removing the RFC 9788 legacy-display part.

#### WP32 — S/MIME (parallel)

`nail-smime`: CMS SignedData / EnvelopedData via RustCrypto (`cms`, `x509-cert`, `rsa`, `p256` …); S/MIME 4.0 (RFC 8551) sign (detached `multipart/signed` and opaque), encrypt (AES-GCM / AES-CBC for compatibility), decrypt, verify; certificate import from PKCS#12 and from the Windows certificate store (`windows` crate: CryptoAPI / CNG), chain building and validation against the Windows trust store, expiry and key-usage checks, revocation marked as "not checked" in M2; smartcards (PKCS#11) deferred to M4. Test vectors from OpenSSL-generated fixtures (generated once, checked in).
*Done (ADR 0031):* RustCrypto `cms` / `x509-cert` 0.2, own chain validation, `p12-keystore`, CNG keys that stay in Windows; OpenSSL 3.5 vectors both ways. Not done: RSA-OAEP output, name / policy constraints (such chains are `invalid`), AIA fetching, S/MIME header protection.

#### WP33 — Data protection (parallel)

`nail-vault` + store/search integration hooks: encryption at rest for the database, blob store and search index (evaluate SQLCipher-compatible options without an OpenSSL build dependency, application-level encryption of blobs with XChaCha20-Poly1305, an encrypted Tantivy `Directory`), key held in the OS keychain, migration between plain and encrypted data with crash safety; decrypted-content indexing policy (off by default, opt-in per account, index then counts as sensitive); `Authentication-Results` parsing in `nail-mime` (DKIM / SPF / DMARC / ARC, trusted-authserv-id per account); link safety analysis (display vs target mismatch, punycode look-alikes, dangerous attachment types) exposed as message warnings.
*Done (ADR 0032):* SQLCipher rejected (OpenSSL on Windows); sealed columns (`messages.preview`, `drafts.payload`), sealed blobs and an encrypting tantivy `Directory` with XChaCha20-Poly1305, a crash-safe three-phase migration. Subjects, addresses, dates and flags stay plain in SQLite (documented). Follow-up: full-file encryption via SQLite3MultipleCiphers (needs a `libsqlite3-sys` patch), a recovery key for the data key.

#### WP34 — Security UI (parallel)

Key and certificate manager (OpenPGP keys, S/MIME certificates, trust editing, import/export, key lookup), per-identity crypto settings, composer sign/encrypt toggles with live recipient key status, message header security badge with a details popover (signer, key id, trust, chain), auth-results badge, link and attachment warnings in the reader, encryption-at-rest settings with progress, Autocrypt setup message flow.
*Done (ADR 0033):* seven widgets and a dialog in `ui/src/features/security/`, a full UI mock.

#### WP35 — Integration (sequential)

Core wiring: decrypt/verify on read (never persist decrypted bodies unless the indexing opt-in is on), sign/encrypt on send, Autocrypt headers on outgoing mail and peer-state updates on incoming mail, key lookup when composing, auth results and link warnings in `MessageBody`, at-rest encryption switch with migration, MCP: encrypted content only with the separate grant. **Playwright:** send a signed + encrypted OpenPGP mail between two demo accounts and read it with a valid-signature badge; tampered signature shows as invalid; S/MIME sign and encrypt round trip with a test certificate; Autocrypt enables encryption after one exchange; header protection hides the subject on the wire (assert on the mock SMTP); DKIM/DMARC badge from a seeded `Authentication-Results`; a look-alike link shows a warning; encryption at rest on/off with data intact; MCP cannot read encrypted content without the grant.
*Done (ADR 0034):* all of the above in `e2e/tests/security.spec.ts` (demo-multi accounts seeded with an OpenPGP key and a test-CA S/MIME certificate each), plus core integration tests (`nail-core/tests/security.rs`). Contract additions: `AccountConfig.authserv_ids` (`authserv-id` in `accounts.kdl`), `AutomaticMail::AutocryptSetup`. Replies to encrypted mail start encrypted; rules never forward or answer encrypted mail; encrypted drafts stay off the server's Drafts folder; Bcc recipients get their own encrypted copy.

#### M2a follow-ups (deviations and deferrals)

- **cargo-deny exception** for RUSTSEC-2023-0071 (`rsa` 0.9, Marvin timing side channel; no fixed release in rPGP's RustCrypto generation; decryption is blinded) — record it when WP44 adds `cargo-deny`.
- **S/MIME inside `multipart/mixed`** (a list footer after a signed entity) is not unwrapped; S/MIME header protection is neither produced nor read.
- **Attachments of encrypted mail over MCP** are served from the raw (encrypted) message even with the `encrypted` grant.
- **Header-protected subjects** stay `...` in the message list (decrypted text is never stored); showing them needs an opt-in cache like decrypted indexing.
- **Autocrypt learns only from mail that arrives after a folder's first sync** (the rule inbox); an initial import of old mail does not build peer state.
- **Partial sends**: when a Bcc copy fails after the visible copy went out, a retry sends the visible copy again.
- Encryption-at-rest default (on / off) is still the owner's decision; it ships off.
- **`authserv-id` suggestions** (ADR 0035) can still name the receiving server's own domain when the provider adds no `Authentication-Results` and does not strip forged ones; the user confirms by saving, and the docs say to check the message source first.

### Wave M2b — Remote UI hardening, installer and CI

**Status:** WP40–WP45 done (ADRs 0036–0041); automated suites green (cargo, Vitest, Playwright incl. `remote.spec.ts`, `remote-content.spec.ts` and the desktop smoke test with a `mailto:` start). Review findings fixed (ADR 0042): every remote request is checked against the grant (exhaustive, incl. drafts, the composer's original message, identities, outbox, operations, rules, remote-content allows, the UI context) with the `encrypted` gate on drafts and searches over decrypted text; remote sockets get only the events their grant covers (admin events only for admins); outside internet mode only local peers may connect and allowed networks must be local; the portable zip ships the UI files and the installed CLI finds them; the global pairing count has a one-hour window and a successful pairing clears it. Next: independent verify; the first CI run of the `installer`, `deny` and `interop` jobs; the M2 human security review gate stays open, internet mode stays locked.

#### WP40 — Contract (sequential)

Remote-UI settings (enabled, bind address, port, TLS mode self-signed/ACME, internet mode locked flag), users and credentials (password hash, TOTP secret, passkeys), sessions and devices, pairing codes, scopes per session, remote-content policy (per message / sender / domain allow-lists), audit entries for logins.
*Done (ADR 0036):* `nail_api::remote` (settings with shared validation and the internet-mode lock, `RemoteGrant` = MCP grant + `admin`, users / passkeys / devices / sessions / pairing codes / audit / alerts, the `POST /api/auth` login protocol) and `nail_api::remote_content` (allow-lists, `nail-proxy:` URLs, optional `MessageBody.remote_content`); error codes `forbidden`, `reauth_required`, `rate_limited`; store v6 with hashed or keychain-referenced secrets only and tested invariants; the core serves the store-backed requests, the rest answers `unsupported` until WP45. Stub crates `nail-remote-auth`, `nail-proxy` and TLS libraries in `nail-server` with smoke tests. Deviation: passkeys use `webauthn_rp` (pure Rust) because `webauthn-rs` requires OpenSSL.

#### WP41 — Authentication and sessions (parallel)

Passkeys via `webauthn-rs` (MPL-2.0, unmodified), password (Argon2id) + TOTP (`totp-rs`), one-time pairing codes approved on the desktop, device-bound short-lived sessions in `HttpOnly; Secure; SameSite=Strict` cookies with rotation, re-authentication for sensitive actions, per-IP and per-account rate limits with exponential backoff and lockout notification, session list and revoke, new-device alert, audit log. Tests incl. brute-force and replay attempts.
*Done (ADR 0037):* `nail-remote-auth` on `webauthn_rp` (ADR 0036 deviation), CSRF tokens bound to the device (`x-nail-csrf` response header after pairing), a 7-day throttle window (see follow-ups), the exhaustive `required_access`, axum login route and session middleware.

#### WP42 — Transport and browser hardening (parallel)

TLS 1.3 (1.2 only with forward-secret AEAD) with `rustls`; self-signed certificate generation (`rcgen`) with fingerprint shown for pinning at pairing; ACME (`instant-acme`) wired but only usable in the locked internet mode; HSTS, strict CSP without inline script, Trusted Types, COOP/COEP, `frame-ancestors 'none'`; Origin/Host checks; a separate sandbox origin for mail HTML; the remote-content proxy for desktop and web: signed URLs derived from messages, blocks private / link-local / loopback ranges, size and type limits, never an open proxy; loading remote content per message / sender / domain. Tests incl. SSRF attempts and DNS rebinding.
*Done (ADR 0038):* `Server::bind_with` (TLS, host names, allowed networks, header profiles, sandbox origin, proxy route, ACME challenges), `nail-proxy` (check-then-pin fetcher with the OS resolver instead of hickory). The `nail-mime` rewriting hook moved to WP45.

#### WP43 — Remote-UI and privacy UI (parallel)

Login (passkey first, password + TOTP fallback), pairing flow on both sides (desktop shows code and fingerprint, browser enters code), sessions and devices management, remote-UI settings on the desktop (enable, bind address, TLS mode, internet mode shown as locked with the reason), "load remote content" bar in the reader with per-sender/domain choices, security audit view.
*Done (ADR 0039):* six widgets, the pairing dialog, login / re-authentication pages over `POST /api/auth`, alert toasts, full UI mocks (`@simplewebauthn/browser`, `uqr`; both MIT).

#### WP44 — Installer and CI (parallel)

Tauri NSIS installer per the design (per-user by default, WebView2 bootstrapper, `mailto:` / `webcal:` protocol handlers and `.eml` / `.ics` / `.vcf` associations via RegisteredApplications + Capabilities, optional start with Windows, optional `nail` CLI on `PATH`, uninstall keeps data unless the user opts in), portable zip; `cargo-deny` with the licence allowlist and advisories; SBOM (CycloneDX) per build; CI jobs: installer build artifact, desktop smoke test on `windows-latest`, and a Linux interop job running the engine tests against real Dovecot and Stalwart containers (IMAP, POP3, SMTP, ManageSieve).
*Done (ADR 0040):* NSIS template copy (installs to `%LOCALAPPDATA%\Programs\Nail`), per-user registration hooks, portable zip, `deny.toml` (RUSTSEC-2023-0071 exception), CycloneDX SBOMs, CI jobs `desktop`, `installer`, `deny`, `interop` (`scripts/interop/`, own workspace; ManageSieve deferred to M2c). The advisories check and the interop job have not run yet (no network / Docker locally).

#### WP45 — Integration (sequential)

Wire the remote UI with auth into `nail serve` and the desktop app; migrate existing loopback-only behaviour; **Playwright:** pairing a second browser context with a code; passkey login via Playwright's virtual authenticator; password + TOTP login; brute force triggers backoff; session revoke logs the browser out; remote images blocked, loaded through the proxy after "allow sender", a proxy request to 127.0.0.1 or a private IP is refused; CSP blocks an injected inline script; internet mode cannot be enabled; installer build smoke (install to a temp dir, start, uninstall) in CI.
*Done (ADR 0041):* `nail_server::RemoteUiHost` runs the remote UI from the core's settings (off by default; TLS + login; the desktop's own UI stays loopback without login), per-request authorization and grant narrowing in the core (`Service::handle_remote`), remote content rewritten through the `nail-mime` hook and served by the proxy (web route, sandbox origin, desktop `nail-proxy` protocol), mail HTML of the remote UI on the sandbox origin (`MessageBody.render_url`), Trusted Types for `srcdoc`, launch requests in the contract (`mailto:` → composer, `.eml` → "Opened files"; single instance), the M2a restart test with encryption at rest, `nail` portable mode. All listed Playwright scenarios pass (`remote.spec.ts`, `remote-content.spec.ts`, `desktop.spec.ts`); the installer smoke runs in CI.

#### M2b follow-ups (deviations and deferrals)

- **Throttle window**: 7 days because the store resets a count after the window from the *first* failure; a v7 change (window from the last failure) would allow hours.
- **Passkeys** are discoverable-only (no `allowCredentials` for non-resident security keys); `credProtect` is requested, not enforced by the browser (ADR 0041).
- **Login page** is unstyled (runs before the theme); serve the default theme without a session.
- **Render tokens** are bearer capabilities for one message for an hour. *Done in M2c (ADR 0048): bound to the remote session.* Events on remote sockets are filtered per grant since the review fixes (ADR 0042).
- **Remote grants narrowed to some accounts** see no address suggestions (collected addresses are not per account), no rules (rules span every account, like MCP) and a search `total` that counts only the hits found for the page (ADR 0042).
- **Remote content**: the `TargetCheck` re-reads the allow-lists but not whether the message still references the URL. *Done in M2c (ADR 0048): a "load once" scope and a proxy rate limit (per session, or per client address on the sandbox origin).*
- **CSRF key** is per process: browsers fetch a new token after a restart (handled by the UI).
- **Audit growth**: remote audit entries are purged after 90 days with the other history. *Done in M2c (ADR 0048): a retention setting (`audit_retention_days`) and a daily purge.*
- **Installer / CI**: first runs of `deny` (advisories) and `interop` (pin Stalwart / Dovecot images afterwards); offline WebView2 variant, German installer strings, tray and hidden autostart, per-machine MSI (M4), signing.
- **Launch requests**: `webcal:`, `.ics` and `.vcf` answer "not supported yet" until M3; `in-reply-to` of `mailto:` is ignored; a "Choose Nail in Default apps" button (`ms-settings:defaultapps?registeredAppUser=Nail`) is not built.
- **ACME** is wired but untested end to end (needs the network and port 80; internet mode stays locked).

### Wave M2c — Server-side rules and polish

**Status:** WP50–WP55 done (ADRs 0043–0048); review fixes done (ADR 0049: Sieve location and server rules in store v8, renamed / moved / switched-off / deleted scripts removed where they were uploaded, atomic snooze wake + sweep of stranded mail, marked Snoozed folder, one wake notification per account and folder, search paging with capped `from_server` hits and grant-filtered server search, localized audit / import texts, `nail mcp` lock-first, bounded junk training, ManageSieve interop tests, wider a11y scans). Automated suites green (`cargo test --workspace` 1729 tests, Vitest 768, Playwright 65 scenarios incl. `m2c.spec.ts`, the extended `a11y.spec.ts` (all 21 settings tabs, move window, message menu, high-contrast mode; it found and fixed a contrast bug of the selected key's trust badge), the login page scan in `remote.spec.ts` and the desktop smoke test; clippy / fmt / ESLint / tsc / Prettier clean; `cargo deny` not run offline). The M2b follow-ups on render tokens, "load once", the proxy rate limit and audit retention are closed. Next: an independent verify; the interop job against real ManageSieve servers (CI).

#### WP50 — Contract (sequential)

Sieve upload status per rule (server / client / not expressible), vacation settings, junk training requests and classifier status, snooze (until time, wake folder), notification settings (per account / folder / rule, quiet hours), sync policy per folder (full / headers-only / recent N days) and on-demand body fetch, UI context-menu model, toolbar / key / column edit requests, fixed MCP port setting, localized core messages (error codes + Fluent ids + args instead of English text), `RuleFromMessage` request.
*Done (ADR 0043):* `nail_api::localized` (`LocalizedMessage` = Fluent id + args; an optional `localized` sibling on every English diagnostic of the contract, boxed in `ApiError` / `Response::Error`), `sieve` (ManageSieve settings as the `sieve` node of an IMAP account in `accounts.kdl`, rule placement, account state, vacation with validation), `triage` (junk settings / status / verdicts, snooze, notification settings with overrides and quiet hours, `NotificationRequested`), `sync` (folder sync policy view, `MessageSummary.headers_only`, `FetchMessageBodies`, `SearchResults.server`), `menus` (context menus resolved from `layout.kdl`, UI port `features/menus/resolve.ts`), `reset-toolbar` / `reset-key-binding` layout patches, `McpSettings`, `RuleFromMessage`; store v7 (body state, snoozes, junk classifier with hashed tokens, notification overrides, Sieve state); the core serves the store-backed requests (`SyncSieve`, `PreviewSieveScript`, `MarkJunk`, `(Un)SnoozeMessages` answer `unsupported` until WP55); stub crates `nail-sieve` / `nail-triage`, `fluent-bundle` (nail-config `l10n` slot) and `tauri-plugin-notification` built on Windows MSVC; slots for WP51–WP54 incl. per-producer catalogs `core.ftl` / `core-sieve.ftl` / `core-triage.ftl`. Deviation: sync policies stay in `accounts.kdl`; the store keeps the per-message body state.

#### WP51 — Sieve and vacation (parallel)

Compile Sieve-expressible rules to Sieve (RFC 5228 + fileinto, imap4flags, vacation, regex, variables where supported) with a round-trip test harness; ManageSieve client (RFC 5804: STARTTLS, AUTHENTICATE PLAIN / XOAUTH2, PUTSCRIPT, SETACTIVE, CHECKSCRIPT, capability-aware); mock ManageSieve server in `nail-testkit-net`; vacation replies via Sieve `vacation`.
*Done (ADR 0044):* `nail-sieve` compiler with per-rule placement and localized reasons (`core-sieve.ftl`), POSIX ERE translation, parser + decompiler round-trip harness, ManageSieve client (STARTTLS without plaintext fallback, PLAIN / XOAUTH2 / OAUTHBEARER, every RFC 5804 command), one managed script per account that never overwrites the user's scripts (previous script recorded and included), vacation with dates via `date` or applied by Nail; `MockSieveServer` + `validate_script`.

#### WP52 — Spam, snooze, notifications (parallel)

Local Bayesian classifier per account (tokenizer over headers + text, trained by "junk / not junk", honours server Junk flags, never auto-deletes); snooze via IMAP keyword + a hidden "Snoozed" folder with local wake timers (works offline, survives restart); new-mail notifications (Tauri notification plugin on desktop, Web Notifications in the remote UI) with per-account / folder / rule settings and quiet hours, which also makes the rules `notify` / `suppress` actions real.
*Done (ADR 0045):* `nail-triage` (pure logic): tokenizer, Robinson / Fisher classifier with an unsure band and undo, arrival and mark plans that never delete, timer wheel, snooze scheduler (restart catch-up, rebinding by Message-ID), DST-safe local times, notification policy with quiet hours and burst batching; every write returned as a `TriageOp`.

#### WP53 — Engine polish (parallel)

Sync policy `bodies` (headers-only / recent N days) with on-demand body fetch; IMAP `SEARCH` fallback merged into search results for messages without local bodies; a separate replay connection per IMAP account; `text/markdown` alternatives treated as body alternatives in `nail-mime`; Rust-built user-facing strings (config errors, MCP hints, CLI output where user-facing) turned into codes + Fluent ids; fixed MCP port setting; headless `nail mcp` start with a single-instance lock on the data directory; `RuleFromMessage` using the full headers (List-Id).
*Done (ADR 0046):* `nail_config::l10n` (fluent-bundle over every catalog) and localized `ConfigError` / rule issues / MCP / CLI texts; `BodyFetch`, `fetch_body`, `SearchKey` + `search_messages` in `nail-proto-imap`; store body-state accessors and `DataDirLock`; `nail_search::imap` (query → IMAP key); Markdown alternatives; `configured_port`; headless `nail mcp` (`--config-dir`, `--no-start`, `--mcp-port`); `rule_from_message` in `suggest.rs`.

#### WP54 — UI polish and accessibility (parallel)

Right-click context menus rendered from `layout.kdl`; toolbar-order, key-binding and column-order editors in the Customize tab (using the existing write-back); lazy-loaded TipTap / CodeMirror; inline images in reopened HTML drafts; UI for vacation, junk, snooze, notifications, sync policy; accessibility pass (axe on every window and dialog, full keyboard navigation, focus management, screen-reader labels, a high-contrast theme shipped as an example theme, reduced motion).
*Done (ADR 0047):* `features/menus` (right-click, Shift+F10 / menu key through `menu.context`), Customize editors (`toolbar-editor`, `key-binding-editor`, `column-editor`), triage / Sieve / sync features and widgets, lazy editor chunks (main chunk ~474 kB), inline images via `GetDraftAttachment`, themed login page, axe in Vitest, `defaults/themes/high-contrast.kdl`, reduced motion.

#### WP55 — Integration (sequential)

Wire all of the above; **Playwright:** a rule shows as "server" and its Sieve script lands on the mock ManageSieve server; vacation reply script uploaded; marking junk trains the classifier and the next similar message lands in Junk; snooze hides a message and it returns at the wake time (clock controlled); a new-mail notification fires and quiet hours suppress it; headers-only folder fetches the body on open; server-side search finds a message without a local body; right-click menu on a message works; rebinding a key writes `layout.kdl` and works; axe clean on every window.
*Done (ADR 0048):* Sieve upload task (digest of inputs, server rules skipped on arrival, removal when switched off, recompile for vacation dates), junk on arrival and `MarkJunk` (`Store::untrain_junk`), snooze scheduler + wake task + hidden Snoozed folder (created by the first move), notification policy + batching (`NotificationRequested`; OS notifications in the desktop shell, Web Notifications in the browser), headers-only sync + on-demand bodies + trimmed aged bodies, server search fallback, a separate replay connection, localized core messages end to end, desktop MCP port from the settings + data-dir lock, `GetDraftAttachment`, M2b follow-ups (session-bound render tokens, "load once", proxy rate limit, audit retention); an adjustable clock and demo-multi controls (`clock-*`, `sieve-scripts`) for the Playwright scenarios (`m2c.spec.ts`, extended `a11y.spec.ts`, `remote-content.spec.ts`). Status: integrated, all suites green; review fixes in ADR 0049; verify pending.

#### M2c follow-ups (deviations and deferrals)

- **Sieve**: the ManageSieve interop tests exist (ADR 0049; offline against the mock) but have not run against Dovecot Pigeonhole and Stalwart yet (the mock does not execute scripts; `:regex` and capability re-issue after login may differ; the Pigeonhole config is unverified); the status digest is in memory (an account shows `pending` after a restart until the start-up upload; the server rules themselves are in the store); a rule edited while uploads fail runs in its old form on the server; `include :personal` names are written without the `${` escape; a dedicated reason for non-ASCII case-insensitive regexes; per-rule placement badges in the rule manager.
- **Junk**: unsure verdicts are stored as `junk: false` with a score; `ham_cutoff` is not a user setting; no NFKC normalization of tokens; training rows of v7 keyed by the bare `Message-ID` are not re-keyed.
- **Snooze**: snoozes are per installation; two Nail installations on one account whose hidden folders share a name return each other's snoozed mail to the Inbox (sweep).
- **Notifications**: quiet hours use the OS time zone (the remote UI may want a per-user zone); the WebView2 behaviour of `contextmenu` after Shift+F10 and OS notification look on the installed app belong to the desktop smoke test.
- **Sync**: the server search does not filter inexact hits (`has:attachment`, `filename:`) locally; replay and sync stay sequenced in one loop (the replay connection only keeps the main connection's mailbox).
- **Localized messages**: library texts (KDL parser, OS errors, regex errors, search parser) stay English `detail` arguments; MCP audit entries map English details back (a store column would be cleaner); headless `nail mcp` does not read the Windows UI language; German catalogs are empty.
- **Remote**: the proxy limit is per session on the app origin but per client address on the sandbox origin; "load once" lapses after 15 minutes.
- **UI**: `folder-tree.account` has no page element; the application menu (`menu "app"`) is unused in the web UI; forwards of HTML mail with inline images do not load previews yet.

### Wave M2d — Plug-in preview

**Status:** WP60–WP65 done (ADRs 0050–0055). The plug-in preview runs end to end: packages previewed and installed with the approved hash (kept packed in `<data-dir>/plugins`, verified at every start), one sandboxed QuickJS runtime per plug-in inside the core behind the permission gate, commands in toolbars / menus / keys, dialogs, notifications (OS ones on the desktop, respecting quiet hours), panels, storage, HTTP through the core, placements written to `layout.kdl` through the merge flow, the plug-in manager, `nail plugin dev` with hot reload; M2c carry-overs (turn-bounded UI tests, dates in the UI locale, localized crypto / message-file texts, the a11y sweep, snooze restarts). Suites green (`cargo test --workspace` 1893, Vitest 877 + SDK 49 + template/example 21, Playwright 72 scenarios incl. `plugins.spec.ts`, `a11y-windows.spec.ts` and the desktop smoke test). Reviews done; review fixes (ADR 0056): plug-in search is header-only without `mail.read.body` and never finds encrypted mail while the index holds decrypted text; a disabled / uninstalled plug-in is interrupted at once and runs nothing still queued; every log line a plug-in causes is capped per call and per minute, the core's log queue is bounded; `nail-pgp` problems have their own texts (`pgp-problem-*`); OS notifications name the plug-in first; `nail plugin dev` connect errors localized. Independent verify passed (the M2 automated gate, section 7); its two findings are fixed post-M2.

#### WP60 — Contract (sequential)

Plug-in manifest (id, name, version, apiVersion, main, permissions, contributes: commands, placements, keys, settings schema, locales), permission names for the preview (`mail.read`, `mail.read.body`, `calendar.read` placeholder, `ui.dialogs`, `notifications`, `storage`, `network:<domains>`), declarative UI component set (text, markdown, input, textarea, select, checkbox, date, contact picker, folder picker, message list, table, button, progress, image) as typed trees, plug-in admin requests (install from file/URL, enable, disable, uninstall, list, grants, logs).

*Status:* done — ADR 0050. `nail_api::plugins` (manifest + validation, permissions and grants, component trees with `validate_tree`, dialogs, notifications, command contexts, the plug-in mail view), admin and runtime requests / events (also dev loading, settings, placements, panels), store v9 (plug-ins, grants, settings, KV storage with quotas, logs; sealed at rest), `plugin-panel` layout widget, stub crate `nail-plugins` (rquickjs, zip), slots for WP61–WP63, `packages/*` npm workspaces with generated plug-in types. The core serves the store-backed administration; host requests answer `unsupported` until WP64.

#### WP61 — Plug-in host (parallel)

`nail-plugins`: one QuickJS runtime per plug-in via `rquickjs` (memory limit, interrupt-based CPU budget, no filesystem / process / sockets), permission gate in front of the Client API, API bindings for the preview (`nail.mail` read, `nail.ui.showDialog` / `notify` / `registerCommand`, `nail.storage`, `nail.http.fetch` restricted to declared domains through the core, `nail.settings`, `nail.log`), `.nailplugin` archive format (manifest.json + bundled JS + assets + locales), install / uninstall / enable, `nail plugin dev <folder>` with hot reload and a log console. Tests for isolation, limits and denied permissions.

*Done (ADR 0051):* `PluginHost` (thread + runtime per plug-in, CPU budget per turn, 64 MiB heap, crash isolation), the gate (`mail.read` per account and re-filtered, `mail.read.body` never for encrypted mail, `network:` rules), `prelude.js`, packages kept packed and hash-checked, dev reload, plug-in catalogs.

#### WP62 — Plug-in UI (parallel)

React renderer for the declarative component set (all parts themeable, e.g. `plugin.<id>.*`), plug-in dialogs (modal and non-modal, returning values), toolbar / menu / key placements, plug-in panels as layout widgets (`plugin-panel "<id>.<name>"`), install dialog showing permissions, plug-in manager (enable/disable, grants, logs), placements proposed on install through the merge dialog.

*Done (ADR 0052):* tree renderer (no plug-in HTML; Markdown parsed into elements), modal / non-modal dialogs per `client_id`, plug-in commands as layout actions (`usePluginLayout`), `plugin-panel`, toasts, install dialog with Allow / Deny and account limits, placements step, plug-in manager, mock host.

#### WP63 — SDK and example (parallel)

`@nail/plugin-api` TypeScript package (types generated from the Rust contract, a tiny JSX runtime producing the component trees), a starter template package (`npm create nail-plugin` equivalent inside the repo: `packages/create-nail-plugin`), the design's "Follow up" example plug-in (adapted to read-only: a button + dialog that stores a reminder in plug-in storage and shows a notification), `userDocs/en/plugins/` (getting started, API reference generated from the types, manifest reference, permissions).

*Done (ADR 0053):* `@nail/plugin-api` (generated types, `nail` wrapper, `definePlugin`, JSX runtime, `createTestHost`, `checkManifest` / `packPlugin` / `nail-plugin`), `create-nail-plugin`, the "Follow up" example, `userDocs/en/plugins/` (reference sections generated).

#### WP65 — M2c carry-overs (parallel)

Deterministic full-app UI tests (turn-bounded waits), dates in the UI locale everywhere (`i18n/format.ts`), localized OpenPGP and message-file texts (`core-crypto.ftl`), an axe sweep of every window / tab / dialog in three modes, snooze across restarts.

*Done (ADR 0054).*

#### WP64 — Integration (sequential)

Wire host + UI + SDK; **Playwright:** install the example plug-in (permissions dialog), its toolbar button appears in the reader, clicking opens its dialog, submitting stores data and shows a notification, the placement is written to `layout.kdl`; a plug-in without `mail.read.body` gets a permission error; a runaway plug-in (infinite loop) is stopped and flagged while the UI stays responsive; `nail plugin dev` hot reload works.

*Done (ADR 0055):* `nail-core` `plugin_host.rs` (one host, `PluginServices` over store / search, never decrypted bodies, ordered log writer, crash errors recorded, quiet hours for `system` notifications, dev manifests followed), `plugin_http.rs` (SSRF-safe fetch, also for URL installs), every plug-in request (commands / UI actions answer `Done` at once); `nail-config` placement writer + installed plug-ins in merge conflicts, `plugin-manager` widget, pre-M2d `plugin.<id>.<name>` refused; defaults (Plug-ins settings tab, actions, plug-in theme parts); `nail plugin dev` over `nail serve`'s WebSocket (`ui-endpoint.json`); OS notifications for `system` plug-in notifications; host fix: rejections awaited in the same turn are not logged as unhandled. Playwright `e2e/tests/plugins.spec.ts` (all scenarios above; the example is built by the global setup outside the repo) and the install dialog in `a11y-windows.spec.ts`.

#### M2d follow-ups (deviations and deferrals)

- **`nail plugin dev`** reaches only `nail serve` (its `ui-endpoint.json` / `--url`); the desktop app loads development folders from the plug-in manager (no local endpoint for the CLI yet).
- **Host limits**: the CPU budget is per turn; an async chain that yields between turns can use many budgets; no cumulative quota or wall-clock limit for promises left pending (only `activate` has 30 s). A stopped runtime is interrupted at once (ADR 0056); API calls it started before the stop still finish in the core (their results are dropped).
- **Search** (ADR 0056): with decrypted indexing on, plug-in searches leave out every encrypted message, even hits on its headers; header-only search cannot tell `from:` display names from addresses any better than the UI search.
- **API gaps**: `nail.http.fetch` bodies are UTF-8 text (no binary / streaming); no runtime API for a plug-in's own catalogs (`nail.l10n`), so the example's run-time texts are English literals; `Cc` only in `nail.mail.get` (lists and searches carry none); `nail.mail.search` is local-index only.
- **Panel actions**: values sent by panel buttons are not filtered against the last rendered panel tree (dialog values are).
- **Routing**: plug-in dialog / notification events are broadcast to every connected UI (full-grant remote sessions included) and filtered by `client_id` in the UI, not in the transport.
- **Packages** stay packed and are read into memory (≤ 20 MiB per plug-in) instead of being unpacked (ADR 0051 deviation from the stub's sketch).
- **SDK**: `@nail/plugin-api` is private (scaffolds outside the repo use a `file:` path); `src/api.ts` mirrors `prelude.js` by hand; `checkManifest` / `checkTree` cover the main rules only (the host stays authoritative).
- **UI**: Markdown in plug-in trees is a CommonMark subset (no tables or nested lists); the merge dialog cannot start from a given text, so the placements step reuses its requests; how `window.open` of Markdown links behaves in the Tauri webview is unverified; native date inputs follow the browser / OS language.
- **Tests**: the full-app suites other than `App.flows.test.tsx` still use 1 s `findBy*` waits; `cargo deny` advisories need the network (not run).

### Carried items not in M2

PKCS#11 smartcards (M4), revocation checking for S/MIME (later), DNSSEC-validated SRV and a public-suffix list for discovery (later), atomic cross-account moves (later; current behaviour can duplicate, never loses).

## 8. Milestone M3 — PIM, Gmail API and Exchange (detailed)

**Automated gate:** all suites green, including the Playwright scenarios listed per wave, and the interop CI job extended with a real CalDAV/CardDAV server (Radicale, plus Stalwart's DAV if available) next to Dovecot and Stalwart mail.
**Human gate (design: "interop suite passes on Dovecot, Stalwart, Radicale, Exchange Online and on-prem"):** the Exchange Online, Exchange Server on-premises and Google parts need real tenants and accounts, so they are owner tasks; the automated suite covers them with recorded fixtures and mock servers.

### Scope decisions for M3

- Same licence rule as M2 (no GPL/LGPL/AGPL; check every new crate, e.g. iCalendar/vCard parsers).
- **No non-loopback sockets** (ADR from the firewall fix): every new protocol engine and mock server binds loopback only; DNS goes through the OS resolver.
- **Push for Graph and Gmail on a desktop client:** both providers deliver push through webhooks / Pub/Sub, which a desktop app cannot receive without a server. M3 uses delta queries / history polling with adaptive intervals (and EWS streaming notifications, which do work from a client). A push relay stays a later option.
- **Exchange on-premises authentication** uses Windows SSPI (NTLM / Kerberos / Negotiate) through the `windows` crate, so no NTLM implementation of our own; Basic over TLS and OAuth2 for hybrid remain options.
- **Google calendar and contacts** stay on CalDAV/CardDAV (decided in the design review); only mail moves to the Gmail API.
- MCP gets read-only calendar, contact and task resources and tools in M3; writes stay in M4.

M3 runs as three waves on the existing wave workflow (`.claude/workflows/nail-wave.js`).

### Wave M3a — Calendar, contacts and tasks (local, ICS, CalDAV/CardDAV)

#### WP70 — Contract (sequential)

Calendar, event (incl. recurrence rules, exceptions, overrides, attendees, alarms, time zones, conferencing links, attachments), contact (vCard 3/4 fields, groups, photos, multiple addresses), task (VTODO: due, priority, status, subtasks, recurrence) models; calendar/contact/task sources (local, ICS subscription, CalDAV, CardDAV); requests: list/create/update/delete for each, expand event instances in a range, search contacts, merge contacts, import `.ics` / `.vcf`, create event / task from email, reminders (snooze, dismiss); events for changes and reminders. Store migration for calendars, events, instances cache, contacts, groups, tasks, sources and sync state. Feature slots for UI.

*Status:* done — ADR 0058. `nail_api::pim` (calendars, events as series with overrides and edit scopes, recurrence, attendees, alarms, time zones, conferencing links, attachments; contacts with vCard 3/4 fields, groups, photos, merge links; tasks; reminders; import; read-only MCP payloads), 52 requests and 9 events, sources in `accounts.kdl` (`calendar-subscription`, `caldav`, `carddav`; read / write / schema in nail-config), store v10, stub crates `nail-ical` (calcard) and `nail-dav`, slots for WP71–WP74. The core answers every PIM request `unsupported` until WP75.

#### WP71 — iCalendar, vCard and recurrence (parallel)

`nail-ical`: parse and serialize iCalendar (RFC 5545) and vCard 3.0/4.0 losslessly (unknown properties kept), recurrence expansion (RRULE, RDATE, EXDATE, RECURRENCE-ID overrides; a maintained crate with an acceptable licence, or our own), time zones (VTIMEZONE + IANA via `chrono-tz`, DST edge cases), floating and all-day events, VALARM computation; ICS feed parsing for subscriptions. Property tests and a corpus of real-world calendar files (Google, Outlook, Apple, Thunderbird exports).

*Status:* done — ADR 0059. `nail-ical` with its own lossless content-line layer and patching writers (calcard only for the Windows zone table and `VTIMEZONE` generation), its own recurrence engine (every `BY*` part, `BYSETPOS`, `BYWEEKNO` / `WKST`; RFC 5545 examples as tests, property-compared with calcard's iterator), instances with overrides and `THISANDFUTURE`, edit scopes, zones (IANA / Windows / CDO / custom `VTIMEZONE` matching), alarms, feeds, import previews; a synthesized corpus of Google / Outlook / Apple / Thunderbird exports.

#### WP72 — CalDAV / CardDAV client (parallel)

`nail-dav`: discovery (well-known URLs, RFC 6764 SRV/TXT through the OS resolver, principal and home sets), PROPFIND, REPORT (calendar-query, calendar-multiget, addressbook-query/multiget), `sync-collection` (RFC 6578) with ctag/etag fallback, conditional PUT/DELETE with ETags, conflict handling (server wins, keep the local copy as a conflict), auth (Basic over TLS, OAuth2 bearer for Google); a mock CalDAV/CardDAV server in `nail-testkit-net`; Radicale added to the interop CI job.

*Status:* done — ADR 0060. `nail-dav` as specified (`DavClient` with Basic over TLS / bearer / OAuth2 with one refresh, https-or-loopback URLs, own redirects; discovery; PROPFIND / REPORT; `sync_collection` with token reset and ctag / ETag fallback; conditional writes, server wins; MKCALENDAR / MKCOL / PROPPATCH); `MockDavServer` in `nail-testkit-net`; Radicale in `scripts/interop` and the CI job (verified locally against Radicale 3.8.1). Discovery uses SRV + `/.well-known/` only (no TXT), per ADR 0058.

#### WP73 — PIM store, sync engine pieces and reminders (parallel)

Store APIs for all PIM tables, instance cache for fast range queries, PIM search (Tantivy fields for events, contacts, tasks), the reminder scheduler (alarms across time zones and restarts, using the triage scheduler's clock injection), collected-addresses book, duplicate detection and merge with links to sources, address autocomplete ranking from contacts + collected + recent.

*Status:* done — ADR 0061. `nail-store` `src/pim/` (sources, collections, items with the PIM queue in one transaction, sync merge with conflict copies, instance cache in 90-day chunks, contacts / duplicates / merge / Collected book / `suggest_recipients`, reminders), `nail-search` `PimIndex`, `nail-triage` `reminders.rs` (planning across zones and DST, scheduler with restart catch-up, snooze / dismiss). No migration needed.

#### WP74 — PIM UI (parallel)

Calendar views (day, multi-day, week, work week, month, year, agenda, free-time timeline) as layout widgets, mini-month and today's agenda widgets, event editor (recurrence editor incl. "this / this and following / all", attendees, alarms, time zones, secondary zone), contacts list / card / editor / groups / merge dialog, task list widget and editor, drag to reschedule, keyboard navigation; all themeable, all strings in Fluent catalogs, axe clean.

*Status:* done — ADR 0062. `ui/src/features/pim/`: the eight calendar views, mini-month, agenda, `calendar-list`, event editor (React Aria date / time fields in the UI language, recurrence, scopes, attendees, reminders, zones), contacts list / card / editor / groups / merge, task tree and editor, reminder toasts, import and sources dialogs; mock of all 52 requests; `PIM_BASE_CSS`. Not built: drag across empty hours to create, recent mail on the contact card.

#### WP75 — Integration (sequential)

Core wiring (sources, CalDAV/CardDAV sync engines with polling, local calendars, ICS subscriptions, reminders through the notification path, import from launch arguments `.ics` / `.vcf` / `webcal:`, "create event / task from email", address autocomplete in the composer from contacts), MCP read resources/tools for calendars, events, contacts, tasks (with grants), plug-in `calendar.read` permission made real, default layout with a calendar window. **Playwright:** create a recurring event and edit "this and following"; event synced to the mock CalDAV server and a server-side change appears; ICS subscription shows events read-only; reminder fires at the controlled clock time; contact created, synced to mock CardDAV, used in composer autocomplete; duplicate contacts merged; task with subtasks; open a `.ics` file from the launch argument; MCP client lists events after a grant.

*Status:* done — ADR 0063. `nail-core/src/pim/` serves all 52 requests (edit scopes through `nail-ical::edit`, raw text patched on every write, validation incl. zones); source engines per enabled subscription / DAV source (polling, wake on writes and "Sync", backoff while offline, `auth-error`), ICS with conditional GET, CalDAV / CardDAV discovery + sync + PIM queue replay (412 → server wins, conflict copy); reminders on the triage clock through `ReminderDue` and the notification path (quiet hours: no sound); in-memory PIM index; imports (desktop file or upload, update by `UID`); event / task from email; composer autocomplete from contacts + Collected + recent (sent mail fills the Collected book). MCP resources / tools for calendars, events, contacts, tasks with grants; plug-in `calendar.read` (`nail.calendar.events`); `nail serve --launch` (parser moved to `nail_core::launch_args`) and the UI's import / subscribe dialogs for launch requests; default layout with `calendar` / `contacts` / `tasks` windows, toolbar and keys; demo-multi with a mock CalDAV / CardDAV server, ICS feeds and controls. Playwright: `e2e/tests/pim.spec.ts` (all nine scenarios) and the a11y sweep over the PIM windows and dialogs. Contract additions: `EventOverride.this_and_future`, `PluginCalendarEvent`. The automated gate's interop part (Radicale in CI) is configured; the job itself is unproven until the first CI run.

*Review fixes (ADR 0064):* `nail-ical` keeps at most 32 nesting levels (deep `BEGIN`s crashed the process on drop); recurrence iteration jumps ahead to the range (exact `COUNT`s where every period yields one occurrence), `MINUTELY` / `SECONDLY` rules yield at most 2,000 occurrences, a scan budget per request and per reminder pass, the instance cache expands outside the store lock; iCalendar / vCard parsing is linear (hash-map dedupe, `VTIMEZONE` index) and feeds parse in `spawn_blocking`; `DavClient` sends the login only to the requested origin (`RedirectNeedsLogin` otherwise); subscriptions are fetched SSRF-safe (`pim/feed_http.rs`: https only, public addresses only, pinned, redirects followed and checked, size capped while streaming; loopback `http:` only with `ServiceOptions::loopback_feeds`); reminders: none for sub-hourly series, 3 late + 20 ahead per item, more than 3 at once = one summary notification; changed subscriptions (`alarms`, name, colour, URL) take effect on the next fetch; the feed's refresh interval is used; Collected contacts from sent mail are indexed and announced. New core tests cover the 412 conflict path with `ResolvePimConflict` both ways.

**M3a follow-ups / deferrals** (ADR 0063, 0064): a subscription does not store the URL a feed redirected to (it keeps the configured one); the feed's refresh interval is remembered per run only (after a restart until the next full fetch); per-source narrowing of PIM answers for remote sessions (they still need a grant for every account); RFC 9074 snooze alarms written to the server (snooze is local; dismiss writes `ACKNOWLEDGED`); replanning reminders on an OS time-zone change (hourly today); a conflict choice in the event editor (the contact card has one); `RDATE;VALUE=PERIOD` ends; DNS TXT discovery paths (needs a TXT lookup in `nail-discovery`); creating events by dragging over empty hours; recent mail on the contact card; context menus for calendar / contact / task items; German translations of `pim.ftl`; Google CalDAV / CardDAV need the calendar and contacts scopes on the Google OAuth client (owner task); a sealed on-disk PIM index if the in-memory one becomes too slow to build.

### Wave M3b — Invitations, scheduling and the Gmail API engine

#### WP80 — Contract (sequential)

iTIP methods and attendee states, invitation card data on messages, scheduling requests (respond, counter, send update, cancel, forward invite), free/busy queries, Gmail account kind and Gmail-specific fields (label ids, thread ids, categories), provider-neutral sync engine trait additions needed by API engines.

*Status:* done — ADR 0065. `nail_api::scheduling` (iTIP methods, the invitation card on `MessageBody.invitation` with role / state / my status / sequence / conflicts / actions / issues, answers with comments, counter-proposals, refresh, forward, organizer send / cancel / decline counter, apply, scheduling settings, free/busy with sources and merged busy periods) and `nail_api::gmail` (the `gmail` account kind in `accounts.kdl`, labels ↔ folders / tags, thread ids, categories, label management); `nail_api::engine` gains `MailApiEngine`, `AdaptivePoll`, `FreeBusyProvider` and `EngineError::retry_after_secs`. 16 requests, 3 events. Store v11 (remote ids, scheduling state, received / sent iTIP messages, Gmail sync state / labels / per-message labels / label queue) with store APIs. Stub crates `nail-itip` and `nail-proto-gmail` (with the loopback mock server under the `testing` feature); slots for WP81–WP84. The core answers every M3b request `unsupported` until WP85; a Gmail account's engine reports `unsupported`.

#### WP81 — iTIP / iMIP (parallel)

`nail-itip`: iTIP (RFC 5546) processing — REQUEST, REPLY, CANCEL, COUNTER, DECLINECOUNTER, REFRESH, ADD; iMIP (RFC 6047) MIME building and parsing; organizer/attendee logic, sequence and DTSTAMP handling, conflict detection against the user's calendars; CalDAV auto-scheduling (RFC 6638) detection so the client does not send duplicate mail when the server schedules.

*Status:* done — ADR 0066. Pure logic over the contract types: `object` (the `METHOD` property wins, each component read on its own with its zones, `SEQUENCE` / `DTSTAMP` / `COMMENT` / `SENT-BY` / `SCHEDULE-AGENT`, message-level issues incl. the attendee-count rules), `card` (role from the identities with the receiving account first, spoofing checks against `From` and `Sender` with `SENT-BY`, state new / current / update / outdated / cancelled / unknown-event / invalid, actions), `apply` (series / occurrence `REQUEST` with `RDATE`s, `ADD`, `CANCEL` incl. `THISANDFUTURE`, per-occurrence `REPLY`, delegation, the user's answer, accepting a `COUNTER`; the user's alarms and colour survive), `build` (every method, no alarms or RFC 6638 parameters, `VTIMEZONE`s kept or generated), `imip` (`find_itip`, `OutgoingImip` = `multipart/alternative` with the calendar part + `invite.ics`), `texts` (new `itip.ftl`), `conflicts`, `server` (RFC 6638 delivery plan, `mark_client_scheduled`); synthesized Google / Outlook / Apple / Thunderbird interop fixtures.

#### WP82 — Gmail API engine (parallel)

`nail-proto-gmail`: OAuth (restricted scopes), `users.messages` list/get (raw MIME) / modify / trash / send, `users.history.list` incremental sync with history-id reset handling, labels ↔ Nail tags and folders, threads, batch requests, quotas with backoff, attachments; adaptive polling (no Pub/Sub, see scope decisions); a mock Gmail REST server in `nail-testkit-net` with recorded-response fixtures.

*Status:* done — ADR 0067. `GmailClient` (reqwest + nail-auth rustls/ring, https or loopback http, OAuth bearer with one refresh on 401, backoff on 429 / rate-limit 403 / 5xx with `Retry-After`, long waits surfaced as `retry_after_secs`, non-idempotent calls never repeated after a 5xx), messages / drafts / history / labels / threads / HTTP batch, media upload above 4 MB; `GmailEngine: MailApiEngine + OutgoingTransport` (full sync with the profile history id, incremental history with `CursorExpired` on 404 and slices, mapping to folders / flags / tags / categories, idempotent writes, `Gone`, sending with the thread id and a `Bcc` header for envelope-only recipients), `PollTimer`; `MockGmailServer` under the `testing` feature (in-memory mailbox, history expiry, injected errors, quota, request log, demo mailbox + recorded answers in `fixtures/`). The mock lives in the engine crate (ADR 0065), not in `nail-testkit-net`.

#### WP83 — Free/busy and scheduling transport (parallel)

CalDAV scheduling (outbox POST for free/busy, schedule-inbox processing), VFREEBUSY building/parsing, free/busy aggregation across the user's own calendars, room/resource placeholders for Exchange (filled in M3c).

*Status:* done — ADR 0068. `nail-dav`: `discover_scheduling` (inbox / outbox, addresses, user type incl. rooms, `calendar-auto-schedule` from OPTIONS, default calendar), free/busy through the outbox (25 recipients per POST, 3.7 / 5.3 left out, 3.8 forbidden), `CalDavFreeBusy` (`FreeBusyProvider`), schedule inbox (`list_inbox` oldest first, `delete_inbox_item`, `process_inbox`), `SCHEDULE-AGENT` / `SCHEDULE-STATUS` helpers, VFREEBUSY build / parse (capped), `own_busy_periods` over expanded instances, a byte-preserving content-line layer. `MockDavServer`: several principals (rooms too), inbox / outbox, free/busy POST answers, switchable auto-scheduling (REQUEST / REPLY / CANCEL delivery, `SCHEDULE-STATUS`, `Schedule-Reply: F`). The store slot `pim/freebusy.rs` stayed a stub (the aggregation needs nothing from the store).

#### WP84 — Invitations and Gmail UI (parallel)

Invitation card in the reader (Accept / Tentative / Decline / Propose new time, conflicts preview, RSVP comment), attendee picker with free/busy timeline, update/cancel flows for organizers, Gmail label management and label-based views, Gmail categories as filterable property.

*Status:* done — ADR 0069. `ui/src/features/scheduling/`: `InvitationCard` (kind, state, spoofing alerts first, time in the viewer's zone, attendees, conflicts, answers with comment / "send my answer" / confirmation, series or one occurrence, propose a new time, forward, apply / refresh / counter actions — only what the core lists), `FreeBusyTimeline` (rows per person, sources, errors, the planned meeting, suggested free slots), `AttendeePicker`, find-a-time dialog, `MeetingPanel` (organizer send / update / cancel, attendee answers), scheduling settings; `ui/src/features/gmail/`: label tree with counts / visibility / pending marks, label views (search on the tag), label editor with Gmail's palette, delete and apply-labels dialogs (`UpdateFlags` tags), category tabs (`category:`), `MessageLabels`; in-memory mocks and demo seeds; axe scans.

#### WP85 — Integration (sequential)

Wire iTIP (incoming invites update calendars, replies update attendee status, outgoing invites via iMIP or server scheduling), Gmail accounts end to end (setup via OAuth with the Gmail API, sync, send, labels, search), free/busy in the event editor. **Playwright:** receive an invitation and accept it (reply on the mock SMTP, event in the calendar); organizer sends an update and the attendee's event changes; cancel removes the event; counter-proposal flow; free/busy shows busy blocks of another demo account on the mock CalDAV server; a Gmail account (mock Gmail server) syncs, applies a label, archives, sends, and picks up a server-side change via history polling.

*Status:* done — ADR 0070 (package ADRs renumbered: 0066 `nail-itip`, 0067 `nail-proto-gmail`, 0068 CalDAV scheduling, 0069 UI). `nail-core/src/scheduling.rs` serves all 12 scheduling requests: cards on `GetMessage` / `GetInvitation` (identities with the receiving account first, the copy by `UID`, stored versions, conflicts from the instance cache, transport), arrival processing in the rule-inbox pipeline per `SchedulingSettings` (never junk, never spoofed), answers / proposals / refresh / forward, applying `REQUEST` / `ADD` / `CANCEL` / `REPLY` / `REFRESH`, organizer `SendInvitations` / `CancelMeeting` / `RespondToCounter`, free/busy (own calendars + CalDAV outbox + unknown); iMIP through the outbox as a prepared message (`AutomaticMail::Itip`, undo send) or — when the CalDAV server schedules (discovery stores `calendar-auto-schedule`) — only the event write, never both; the schedule inbox is read with each CalDAV pass. `nail-core/src/gmail.rs`: the Gmail engine loop (labels, full listing with resume and merge, history deltas, `PollTimer`), op replay as `RemoteWrite`s, the label queue, sending through the API (no Sent copy), `TestAccount`; discovery proposes the Gmail API for `gmail.com` / `googlemail.com` / Google MX (`DiscoverySource::Provider`); summaries carry `gmail` and `category:` is a search / rule field. demo-multi: Gmail account (switched off at first) on the mock Gmail + mock OAuth servers, a second DAV principal `bob`, an organized meeting; controls `gmail-*`, `dav-user-put`. Mounted UI (reader card, Gmail chips, attendee picker + meeting panel in the event editor), theme parts, layout (label list, category tabs, actions, keys). Playwright: `scheduling.spec.ts` (4), `gmail.spec.ts` (1), a11y sweep over the six new dialogs.

*Review fixes (ADR 0071):* iTIP messages that name another organizer than the stored copy (`organizer-changed`), whose sender matches only the message's own `SENT-BY` (`sent-on-behalf`) or that answer from someone not invited (`uninvited-attendee`) are flagged and never applied on arrival (`ItipIssue::blocks_automatic`); `PUBLISH` and observer messages are never applied on their own, organizer messages only for attendees, answers only for organizers; updates keep the stored organizer; the stored version is keyed on the copy's organizer. Remote sessions need `send` for every scheduling request that mails. Gmail runs arrival rules / iTIP only for Inbox (and Other) mail, like IMAP; a resumed full listing merges via an ids-only listing. While a CalDAV source's scheduling is unknown, meetings are written with `SCHEDULE-AGENT=CLIENT` (never both); transient `OPTIONS` failures leave it unknown; scheduling is asked again daily. Settings show Gmail accounts as "Gmail API" with their polling intervals. New core tests for ProposeNewTime / RefreshInvitation / ForwardInvitation / DECLINECOUNTER / junk, the review probes, and a Playwright scenario checking the mock CalDAV server.

**M3b follow-ups / deferrals** (ADR 0066–0071): iMIP texts show dates numerically (no ICU-style formatter); only `VEVENT` scheduling (`VTODO` invitations show `no-event`); `ADD` is applied but not built; delegation basics only (one delegate); `COUNTER` / `REFRESH` / `DECLINECOUNTER` always go by iMIP; the iTIP locale is the core's, not per identity; undo-send for iMIP answers is not wired into the UI toast (the result carries the outbox id); a calendar part of an iMIP mail also shows as "Unnamed attachment" in the reader; schedule-inbox items are acknowledged, not applied (servers that only fill the inbox would need it); room / resource directories (M3c); Gmail: raw messages of a listing fetched one by one (no headers-only policy), Gmail thread ids not used as Nail thread ids, `drafts.update` / `drafts.send` unused, no per-user request limiting across engines, the mock's search terms are limited, moves of Gmail messages to other accounts refused (`unsupported`); the account setup's server editor has no "Gmail API" protocol choice (discovery proposes it; account settings keep a Gmail account Gmail); delegates sending with `SENT-BY` are warned about and not applied automatically (no delegate list yet); no e2e for the RFC 6638 auto-schedule path (core tests cover it); free-slot suggestions are computed in the UI; occurrence answers from the card need the event in a calendar.

### Wave M3c — Microsoft Exchange (Graph and EWS)

#### WP90 — Contract (sequential)

Exchange account kind (Online via Graph, on-premises via EWS, IMAP fallback), shared mailboxes and delegate access, categories ↔ tags mapping, Focused Inbox property, server-side inbox rules and automatic replies (out of office) for Exchange, meeting rooms and room lists, Microsoft To Do task lists.

*Status:* done — ADR 0072. `nail_api::exchange` (the `exchange` account kind with engine Graph / EWS, `auth "windows"` (SSPI Negotiate / Kerberos / NTLM), shared / delegate mailboxes as folder trees and collections, categories ↔ tags with Outlook's colours, Focused Inbox on `MessageSummary.exchange` and `focus:` queries, inbox rules with placement, automatic replies, rooms / room lists with availability, To Do lists as task lists of the account's `exchange:<account>` PIM source, Exchange sync status), the engine seams `nail_api::exchange::engine` (`ExchangeEngine` = mail per folder + settings + directory + PIM + free/busy + sending; `NegotiateAuth`) and provider-neutral PIM item shapes (`nail_api::exchange::pim`); 18 requests, 1 event. Store v12 (`pim_sources` rebuilt for the `exchange` kind; cursors per folder / mailbox / collection, remote ids + change keys, mailboxes, categories, automatic replies (sealed), rules, rooms, the Exchange operation queue) with APIs. Stub crates `nail-proto-graph` / `nail-proto-ews` (loopback mock servers under `testing`) and `nail-exchange` (SSPI smoke test, mock Autodiscover); slots for WP91–WP94. The core answers every Exchange request `unsupported` until WP95; an Exchange account's engine reports `unsupported`.

#### WP91 — Microsoft Graph engine (parallel)

`nail-proto-graph`: OAuth (Microsoft identity platform), mail (delta queries per folder, MIME via `$value`, send via MIME, move/flag/categories, attachments), calendar (events + delta, instances, iTIP via Graph's meeting APIs), contacts, To Do tasks, mailbox settings (automatic replies), inbox rules, Focused Inbox, shared mailboxes; throttling (429 + Retry-After), batching; a mock Graph server with recorded fixtures.

*Status:* done — ADR 0073. `GraphClient` (OAuth through the core's token provider with one forced refresh on `401`, `429` / `503` / `504` with `Retry-After`, waits over 30 s surfaced as `rate_limited`, sends / creates / moves / meeting answers never repeated after a `5xx`, paging and delta links refused when they leave the API's origin), `$batch` (20 per call, throttled parts retried), mail (folder hierarchy delta, per-folder message deltas with the `deltaLink` as cursor, MIME, flags / categories, move / copy / trash / delete, attachments, Focused Inbox with sender overrides, folders, sending as base64 MIME with a `Bcc` header for envelope-only recipients, shared mailboxes through `/users/{upn}`), settings (master categories, automatic replies, inbox rules), directory (room lists / rooms, mailbox access, `getSchedule`, `findMeetingTimes`), calendars (one year back / two ahead, series with exceptions, meeting answers, proposals, cancellations, change keys), contacts, To Do (checklists, linked resources), `PollTimer` / `FolderPoll`; `MockGraphServer` with a demo tenant and recorded errors. Graph creates every MIME upload as a draft; category renames replace the category (new id); To Do task ids are `<list>/<task>`; messages above 4 MB are refused (no upload sessions yet).

#### WP92 — EWS engine (parallel)

`nail-proto-ews`: SOAP client (`quick-xml`), Autodiscover (POX + v2 JSON), SSPI Negotiate/NTLM/Kerberos via the `windows` crate, Basic over TLS, OAuth2 for hybrid; `SyncFolderHierarchy` / `SyncFolderItems`, `GetItem` with `MimeContent`, `CreateItem` / `UpdateItem` / `MoveItem` / `DeleteItem`, streaming notifications for push, calendar (CalendarView, meeting responses), contacts, tasks, OOF settings, inbox rules, room lists / rooms, delegates and shared mailboxes; a mock EWS server with recorded fixtures.

*Status:* done — ADR 0074. SOAP over quick-xml (`RequestServerVersion` Exchange2016, one fallback to Exchange2013_SP1), `EwsClient` lanes (one kept-alive HTTP/1.1 connection each; streaming on its own lane) with Basic (keychain re-read after `401`), OAuth2 (one refresh) and the injected `NegotiateAuth` bound to the connection, throttling (`ErrorServerBusy` back-off, `Retry-After`), `SyncFolderHierarchy` / `SyncFolderItems` (sync state as cursor), `MimeContent`, create / update (change keys, `NeverOverwrite` + retry) / move / copy / delete, appends, streaming notifications with reconnect and subscription renewal, calendar (CalendarView, series, meeting answers incl. "don't send"), contacts, tasks, OOF, inbox rules (unsupported ones written back with only `IsEnabled` changed; Outlook client-only rules block changes with `conflict`), the `CategoryList` configuration, rooms, `GetUserAvailability`, `ResolveNames`, `GetDelegate`; `MockEwsServer` (organization, scripted Negotiate, faults, streams, recorded Exchange 2019-style answers). Autodiscover and SSPI are WP93's (ADR 0072); EWS writes need Windows zone ids; on-premises Exchange has no Focused Inbox.

#### WP93 — Exchange common layer (parallel)

Mapping between Exchange concepts and Nail's (categories, Focused Inbox, rules ↔ Nail rules where expressible, OOF ↔ vacation settings, To Do ↔ tasks, rooms in the free/busy picker), account setup via Autodiscover with engine choice (Graph for Exchange Online, EWS for on-premises), migration notes from the design (EWS retirement in Exchange Online).

*Status:* done — ADR 0075. `nail-exchange`: an HTTP layer that checks every redirect before following it, the `401` Negotiate / NTLM / Basic handshake, `SspiNegotiate` (`AcquireCredentialsHandleW` / `InitializeSecurityContextW`, signed-in user or explicit credentials, tested against a real in-process SSPI server on Windows; a live test against Exchange is ignored by design), Autodiscover (v2 JSON, POX, HTTP redirect method, SRV through the OS resolver; credentials only to hosts at or below the address's domain or confirmed ones — `ConfirmRedirect` / `NeedsLogin` otherwise; Graph for Exchange Online, EWS for on-premises, IMAP + SMTP as fallback; automapped mailboxes), the mapping layer (categories ↔ tags with colours, Focused Inbox, Nail rules ↔ inbox rules with placement reasons and digests, automatic replies ↔ vacation, events / recurrences ↔ `RRULE`, To Do ↔ tasks with subtasks, contacts / distribution lists, rooms) and `MockAutodiscoverServer`. The EWS retirement date in Exchange Online (2026-10-01) is from memory: owner task.

#### WP94 — Exchange UI (parallel)

Shared mailboxes and delegate folders in the folder tree, room finder in the event editor, out-of-office editor for Exchange accounts, Exchange rule placement badges, Focused Inbox toggle/view, To Do lists in the task widget.

*Status:* done — ADR 0076. `ui/src/features/exchange/`: account setup parts (kind of account, server review with the redirect confirmation and engine switch, Windows / Basic / OAuth sign-in, options, status), shared / delegate mailboxes (list, add / edit / remove-or-hide, folder-tree badge), categories with Outlook's 25 colours (list, editor, chips), Focused Inbox tabs and the move dialog with "always for this sender", the automatic replies editor and banner, rule placement badges and the `exchange-rules` widget, the room finder for the event editor, To Do lists in the task widget; mock of the 18 requests, `seedExchangeDemo`, `EXCHANGE_BASE_CSS`, axe scans.

#### WP95 — Integration (sequential)

Wire both engines into the core's account manager, sync engines, op replayers, PIM sync and rules; MCP coverage for Exchange data. **Playwright (against the mock Graph and mock EWS servers):** add an Exchange Online account and an on-premises account via Autodiscover; mail sync, flag, move, categories as tags, send; calendar event created and a meeting invitation answered; a shared mailbox appears; out-of-office set and read back; a Nail rule placed as an Exchange inbox rule; room booked through the room finder; To Do task synced. Update the interop job documentation for the owner-run Exchange/Google checks.

*Status:* done — ADR 0077 (package ADRs renumbered: 0073 Graph, 0074 EWS, 0075 common layer, 0076 UI). `nail-core/src/exchange/`: one engine task per Exchange account (Graph `GraphEngine` / EWS `EwsEngine` with Basic, OAuth2 or SSPI Windows sign-in), mail per mailbox (hierarchy and per-folder cursors, expired cursors merged, ids derived from the first server id, other mailboxes under `@<address>`), Graph polling with `PollTimer` / `FolderPoll` and EWS streaming with fallback, replay of the mail queue (flags, categories as tags, moves with the new id, trash / delete, appends) and of the Exchange queue (categories incl. Graph's rename-by-replacement — `update_category` answers the new id —, automatic replies, server rules, Focused Inbox), sending through the engine (the server files the Sent copy), settings sync, Nail rules placed as inbox rules (digests, folder ids translated, arrival rules skip placed ones), the generic vacation reply mapped to automatic replies, the `exchange:<account>` PIM source (calendars, contacts, To Do with checklists as subtasks, PIM queue replay, meetings answered through the meeting API and sent by the server — never iMIP), free/busy and the room finder through the engines; `focus:` in search, the rules' message view and the store filter; `DiscoverAccount` with Exchange Autodiscover (confirm-redirect / needs-login prompts, automapped mailboxes stored on add), `StartOAuth` with the engine's scopes, `TestAccount` through the engine; MCP: messages carry the Exchange data, Exchange calendars name their account for grants. UI: setup / settings mounts, the apply-categories dialog, layout placements, icon sizes; demo-multi with a mock Graph account `exchange` and a mock EWS account `corp` (both switched off at first) and mock Autodiscover (controls `graph-*`, `ews-*`). Tests: core `tests/exchange.rs` (9), `tests/m3c.rs`; Playwright `exchange.spec.ts` (6 scenarios: Exchange Online and on-premises added through Autodiscover; mail sync, flag, move, categories as tags, send; a shared mailbox and automatic replies set and read back; a Nail rule placed as an inbox rule; a room booked, a meeting answered and a To Do task synced). The interop job documentation names the owner-run Exchange / Google checks (docs/dev-setup.md).

*Review fixes:* done — ADR 0078. Full listings of mail folders and PIM collections are kept across passes (store v13: `full_sync_page` markers, `exchange_listed`) and merged only after their last page: an interrupted first listing stays a first listing (no arrival rules, no NewMail for old mail), an interrupted listing after an expired cursor still removes what the server deleted, a page-limit break never merges, a second expired cursor is an error. Removals wait until every folder of the mailbox was synced (`exchange_removed`): a message another client or a server rule moved is moved locally (Graph asks for immutable ids, `Prefer: IdType="ImmutableId"`; EWS matches the `Message-ID` and checks the old id is gone) and keeps its local state. A failing streaming subscription falls back to polling with back-off and `Retry-After` (a subscription lost again within 2 minutes is an error, not a wake-all). An attendee's edit of a meeting is an update of the own copy (organizer parts left out); only a changed answer — or one queued by `RespondToInvitation` with its comment and send choice (`exchange_meeting_answers`) — goes through the meeting API. EWS writes keep the zone as a Windows id (`nail_exchange::mapping::windows_zones`, CLDR table + offset match; series without one are refused). Autodiscover reads bodies in chunks up to its limit and offers a Windows sign-in only to hosts whose prompt the user answered. Tests: core `tests/exchange.rs` now 16 (incl. EWS writes, sending, OOF, rules, rooms, free/busy, PIM and meeting answers), Playwright `exchange.spec.ts` 7 (an EWS scenario: move, categories, send, automatic replies, meeting answer).

**M3c follow-ups / deferrals** (ADRs 0073–0078): sending as a shared mailbox; moving / copying messages between mailboxes or accounts; folder sync policies (recent days, headers only) for Exchange folders; creating / renaming Exchange calendars from Nail; Graph upload sessions (over 4 MB); TLS channel binding (Extended Protection, `SECBUFFER_CHANNEL_BINDINGS`) for the SSPI sign-in (ADR 0078); EWS series in zones without a Windows id; To Do linked resources written back, subtasks below one level, nested contact folders; the Focused Inbox switch is per session; Autodiscover with a password or another Windows account; SCP lookup; delegate rights (GetDelegate) in the UI; EWS monthly / yearly expansion in the mock; MeetingSend::None on Graph creates; a periodic re-read of series outside the calendar window; German texts of the new catalogs.

**M3 automated gate:** all suites green on Windows — `cargo test --workspace` (incl. the Exchange core tests; the SSPI live test is ignored by design: it needs a real Exchange server), clippy `-D warnings`, `cargo fmt --check`, Vitest, ESLint / tsc / Prettier, and the full Playwright run including the scenarios of all three waves (`pim.spec.ts`, `scheduling.spec.ts`, `gmail.spec.ts`, `exchange.spec.ts`). The interop CI job (Dovecot, Stalwart, Radicale) is configured; it is unproven until its first CI run. **Human gate:** open — an Exchange Online test tenant, an Exchange Server 2019 / SE (Kerberos / NTLM), and a Google test account with the restricted Gmail scope (owner tasks below).

### Owner tasks for M3

- An Exchange Online test tenant (Microsoft 365 developer program or similar) and access to an Exchange Server on-premises (2019 / Subscription Edition) for the human interop gate.
- A Google test account for Gmail API and Google CalDAV/CardDAV, and the Google OAuth client with the restricted Gmail scope.

## 9. Milestone M4 — Agents, extensibility, Windows integration and release (detailed)

**Goal:** a v1.0 release candidate for Windows.
**Automated gate:** all suites green including every wave's Playwright scenarios; the installers (NSIS and MSI) build, install, update and uninstall in CI; performance budgets hold on the 100k-message benchmark.
*M4 automated gate — verify: FAILED, fixed post-M4c, now MET (ADR 0101).* The independent M4c verify found the sync budgets exceeded in two strict runs (initial sync 348.8 s / 354.6 s of 300 s, incremental 3,343 / 3,339 ms of 3,000 ms — no real headroom), the plug-in reload tests flaky under full-workspace load, `--seed demo-multi` dropping the file keychain, and the Save dialog's "Replace?" refused by the core. Fixed post-M4c: the IMAP sync overlaps fetch, blob writes + MIME parsing (worker threads) and the store; lean sync lookups and flag resync; cached hot statements; coalesced `MailChanged`; two races in the plug-in host fixed and reload notices for event-driven tests; demo-multi keeps the file keychain; save requests carry `overwrite` (atomic replace only when the user confirmed). Benchmark after the fix (release builds, two strict runs, budgets and CI tolerance unchanged): initial sync **108.4 s / 93.1 s** (300), incremental **757 / 734 ms** (3,000), search p95 126.3 / 131.3 ms, list page p95 5.6 / 5.3 ms, cold start 85 / 87 ms, peak memory 105 / 106 MiB, first render 439 / 450 ms, scroll frame p95 16.7 ms, 0 long frames; the same session's runs of the old binaries: 352.6 / 357.9 s and 3,088 / 3,256 ms. Suites green again (`cargo test --workspace` twice, once under `npm test` load; Vitest; lint; Playwright incl. desktop).
*M4 automated gate (WP125): PASSED locally* (superseded by the verify above) — all suites green on the integration run (cargo test --workspace, clippy -D warnings, fmt, Vitest, lint, Playwright incl. every M4a–M4c scenario and the desktop smoke tests), the performance budgets hold on the 100k-message benchmark (initial sync 286.4 s / 300, incremental sync 2,732 ms / 3,000, search p95 107.7 ms, list page p95 3.7 ms, cold start 69 ms, peak memory 125 MiB, first render 413 ms, scroll frame p95 18.1 ms, 0 long frames). The installer build and smoke scripts are unchanged since M4b (their script tests pass with the new version, MSI version `1.0.0.1`); they, the elevated MSI smoke test and every CI job (incl. the new `perf` job) have **not run on GitHub yet** — the first green CI run is a human gate in `docs/release-checklist.md`, together with the security review, the signed build, real accounts / hardware and the release update key.
**Human gates for v1.0** (not blocking the automated gate): security review sign-off of the whole product, the EV code-signing certificate and a signed build, the Google and Outlook.com real-account tests (`docs/backlog.md` "Before v1.0"), and the external pentest only if internet mode is to be unlocked.

### Scope decisions for M4

- Same rules as before: licence allowlist, no non-loopback sockets (ADR 0057), tests from day 1, docs split.
- **Writes by agents and plug-ins always go through the operation queue and the audit log**, and every destructive or outgoing action (delete, send, forward, calendar invitations, rule changes) needs a confirmation the user sees in Nail, unless the user relaxed it per client / plug-in for non-destructive actions (drafts, flags, tags). Permanent delete is never auto-confirmed.
- **Code signing:** the pipeline gets signing steps that run only when a certificate is configured (the EV certificate comes later, decided); unsigned builds stay possible for development.
- **Updates:** the Tauri updater with signed update manifests (its own key, separate from Authenticode), stable and beta channels, disabled by policy for MSI installs.
- **Curated plug-in / theme gallery** stays after v1.0 (decided: "curated when we're done").

M4 runs as three waves on the wave workflow.

### Wave M4a — Agents and full extensibility

#### WP100 — Contract (sequential)

MCP write tools and prompts (the design's tool table: `update_messages`, `delete_messages`, `create_draft`, `update_draft`, `send_message`, `create_event`, `update_event`, `respond_to_invite`, `upsert_contact`, `upsert_task`, `create_rule`, `test_rule`; prompts `summarize_thread`, `triage_folder`, `draft_reply`, `prepare_meeting`), confirmation requests/events (pending action with a human-readable summary, approve / deny, per-client "always allow" for non-destructive kinds), per-client rate limits; plug-in permissions for writes and hooks (`mail.organize`, `mail.send`, `calendar.write`, `contacts.write`, `tasks.write`, `hooks.arrival`, `hooks.beforeSend`, `hooks.open`, `composer`, `attachments`, `background`, `mcp.expose`), hook result types (veto with reason, banner, added headers/content), composer extension points (insert / transform text, custom Markdown block renderers), attachment preview and link/attachment action contributions, background job schedules and event subscriptions, `nail.l10n` runtime catalogs, binary bodies for `nail.http.fetch`.

*Status:* done — ADR 0079. `nail_api::agents` (action kinds; policies ask / allow per MCP client or plug-in — destructive kinds always ask, outgoing and rule changes ask by default, drafts / flags / tags / PIM writes run without asking by default; confirmations with attribution, summary, targets, before / after, approve / deny / always allow; elicitation approves only non-destructive kinds), `nail_api::mcp::{tools, prompts}` (tool table incl. `edit_open_draft`, write-tool argument types with JSON Schemas behind the `json-schema` feature, idempotency keys, results; the four prompts) and `McpRateLimits`; plug-in permissions `mail.organize` … `mcp.expose`, `plugins::{hooks, extensions, jobs}` (hook definitions and results, vetoes, banners / badges, composer actions and edits, Markdown blocks, attachment previews (trees or images, never HTML), attachment / link actions, MCP tools, cron schedules, events, limits, activity); 11 requests, 5 events. Store v14 (confirmations and payloads sealed, policies, rate limits, idempotency, job state, hook stats, CPU per minute) with APIs. The core serves confirmations, policies, rate limits and plug-in activity from the store; host-backed requests answer empty / `unsupported` until WP105. Slots: `ui/src/features/agents/` (new), `widgets/agents.rs`, `locales/*/{agents,core-agents,core-mcp}.ftl`; new dependency schemars (rmcp's, MIT), rquickjs `array-buffer`.

#### WP101 — MCP writes, confirmations, prompts (parallel)

*Status:* done — ADR 0080. The 12 write tools plus `edit_open_draft` and `test_rule` translate the agent's arguments into the Client API requests the UI sends (so every write runs through the operation queue); grant checks per tool and item (`Access::require_place`; permanent delete = organize + permanent-delete; mail to attendees = calendar + send; readable originals for replies / forwards), idempotency keys (serialised per key, replays audited, `conflict` for another tool), per-client rate limits (`limits.rs`), destructive kinds always ask, the rest per action policy; confirmations through `ConfirmationBroker` (store-backed `StoreBroker`; a background task runs an approval even after the client left), elicitation in-band for sessions and as MRTR `input_required` rounds for stateless 2026-07-28 clients (approves only non-destructive kinds), one audit entry per write with content-free before / after lines (`mcp-tool-audit-*`), the four prompts (`prompts.rs`, templates in `core-mcp.ftl`, data in the untrusted envelope), the stdio bridge carrying elicitations, headless `nail mcp` printing waiting confirmations to stderr. Tests: nail-mcp unit 43, `writes.rs` 16, `prompts.rs` 4, `bridge.rs` 3, `core_data.rs` 2; nail-cli.
`nail-mcp`: the write tools on top of the core's data trait with the permission gate, confirmation flow (tool call waits for the user's decision with a timeout; MCP elicitation where the client supports it, Nail's own dialog always), idempotency keys, per-client rate limits, audit entries for every write with before/after summaries, the four prompts with localized templates, `nail mcp` stdio bridge carrying confirmations. Tests with an rmcp client incl. denial, timeout and rate limiting.

#### WP102 — Plug-in host: writes, hooks, extensions (parallel)

*Status:* done — ADR 0081. One write path (`PluginServices::write`, the MCP tools' argument types, action kind and permissions per write, account scope), hooks (`hooks.rs`: arrival / beforeSend / open with budgets, filters, vetoes naming the plug-in, sanitized added HTML, banner buttons checked against what was shown), extensions (`extensions.rs`: composer actions with a 5-minute edit window, previews as trees or PNG / JPEG / GIF / WebP, attachment and link actions, Markdown blocks, MCP tools `<plugin>__<tool>`), jobs (`jobs.rs`: cron on the core's clock, missed runs once, events coalesced 2 s, no overlap, 60 s wall clock, CPU quota 120 s / h), `nail.l10n`, binary fetch bodies, panel actions checked against the rendered tree; a throw never stops the plug-in. Tests: 131 (lib 53; api, dev, sandbox, stop_and_logs, writes, hooks, extensions, jobs).
`nail-plugins`: write APIs behind the new permissions (all through the core trait → op queue), hooks with per-hook time budgets (arrival: conditions/actions like rules; beforeSend: inspect, add headers/content, veto with reason the user can override; open: banner/badge), composer extensions, attachment preview renderers (sandboxed output as declarative trees or images, never HTML), link/attachment actions, background jobs (cron-like schedules, event subscriptions) with a cumulative CPU quota and wall-clock limits for pending promises, `nail.l10n` from the plug-in's own catalogs, binary `fetch` bodies, panel action values filtered against the last rendered tree, plug-in commands exposed as MCP tools under `mcp.expose`. Tests for every hook and limit.

#### WP103 — SDK, examples and docs (parallel)

*Status:* done — ADR 0082. `@nail/plugin-api` mirrors the WP102 prelude (writes resolving with `PluginWriteResult`, registries on `ctx` and `nail`, `nail.l10n`, binary fetch), `definePlugin` with declared handlers, hook / preview helpers and checks, byte helpers for the sandbox, a test host with permissions, account limits, policies and a scripted user, hooks, previews, jobs, MCP tools; manifest check for every M4a rule, cron parser; scaffolder `--template command|hook|composer|attachment`; examples `follow-up` 2.0 (creates a task; reminder as a background job), `attachment-check` (before-send veto), `csv-preview` (no PDF preview: QuickJS would need a large library); `userDocs/en/plugins/` for every extension point, `userDocs/en/mcp.md` for writes, confirmations, prompts and limits. Tests: plugin-api 107, create-nail-plugin 55.
`@nail/plugin-api` updated (types generated, JSX runtime for new components, hook helpers), the scaffolder's templates for hook / composer / attachment plug-ins, examples: the design's full "Follow up" (creates a task — write access), a before-send checker (e.g. "forgot the attachment" with veto), a PDF/CSV attachment preview plug-in; `userDocs/en/plugins/` for all extension points and permissions; `userDocs/en/mcp.md` for write tools, confirmations and prompts.

#### WP104 — UI for confirmations and extensions (parallel)

*Status:* done — ADR 0083. `ui/src/features/agents/` (confirmation center widget and dialog with attribution, risk, before / after, approve / deny / always allow, history; indicator; notices with Review; `PolicyEditor`), `ui/src/features/plugins/` extensions (banners / badges, attachment preview pane (trees, safe images only), attachment / link action menus, composer extension bar, composer edits and notices, Markdown block preview, `sendDraftChecked` + veto dialog, plug-in manager Activity and Confirmations sections, write permissions highlighted; `extensionsMock` behaving like the host), MCP settings (write scopes, rate-limit editor, client policy, pending note). Tests: 108 Vitest files, 1318 tests incl. axe.
Confirmation center (pending actions from MCP clients and plug-ins with clear attribution, diff/summary, approve / deny / always-allow for non-destructive kinds, history), before-send veto dialog with "Send anyway", plug-in banners and badges in the reader, composer extension buttons/menus, attachment preview panes for plug-in renderers, link/attachment action menus, MCP client settings for write scopes, rate limits and confirmation policy, plug-in manager additions (hooks, background jobs status, CPU usage). All themeable, all strings in Fluent catalogs, axe-clean.

#### WP105 — Integration (sequential)

*Status:* done — ADR 0084 (package ADRs renumbered: 0080 MCP writes, 0081 plug-in host, 0082 SDK, 0083 UI). One write path for agents and plug-ins (`nail_mcp::ActorWrites`: the MCP plans, policies, confirmations and Client API requests, plus plug-in PIM deletes), one confirmation broker in the core (woken by `DecideConfirmation`; revoke / uninstall cancel an actor's confirmations and policies), `CoreServices` implements every new `PluginServices` method, arrival hooks after the user's rules (then `message.received`), before-send hooks in `SendDraft` (`SendVetoed`, veto map 10 min, "Send anyway" via `OverrideSendVeto`, added content into the draft, `X-` headers on the built message), open hooks for annotations, previews / actions / manual job runs through the host, `message.sent` / `selection.changed` / `event.reminder`, due jobs on clock moves (`Service::clock_moved`, called by the `clock-set` / `clock-advance` controls), plug-in Markdown blocks rendered at send time, plug-in tools offered to MCP clients by scope (answers untrusted). UI: composer and reader mounts, `sendDraftChecked` in both composers, mock vetoes, `AGENTS_BASE_CSS`, layout (indicator, Settings tab, `g a`) and theme rules, typed widget options. Tests: core `tests/m4a_wired.rs` (hooks, vetoes, headers / content, annotations, plug-in writes with a confirmation, a job on the controlled clock, plug-in MCP tools, revoke), nail-mcp `tests/integration/actor.rs`; Playwright `agents.spec.ts` (3 scenarios: draft without confirmation, send approved + always allow, denied delete, permanent delete always asks, `summarize_thread`, rate limit), `extensions.spec.ts` (6: before-send veto + Send anyway, arrival hook tags mail + banner button, CSV preview, job on schedule + Run now, runaway hook while mail arrives, composer action), `plugins.spec.ts` (the full Follow-up example creates a task), `a11y-windows.spec.ts` (confirmation center).

*Review fixes:* done — ADR 0085. A send runs only for the draft the confirmation showed (`Action::SendDraft` keeps it; a changed draft fails the confirmation, nothing is sent); an idempotency key names one request (another tool, kind or payload under it is refused; a keyed write with a confirmation behind it always goes through the check; an orphaned pending one is cancelled → `expired`); pending confirmations are cancelled at start and when a grant changes or a plug-in is disabled. Plug-in MCP tools run within the overlap of the plug-in's and the client's grant (`ClientLimit` narrows the gate for the turn: scopes, accounts, excluded folders; plug-in writes for a client intersect the grants, ask when either policy asks and count against the client's limits). A move into Trash / Junk is `Trash` (always asks); arrival hook actions never delete. Before-send hooks get no text / HTML of messages that will be end-to-end encrypted. Every plug-in write is in the MCP audit log (`plugin:<id> <operation>`), which the plug-in cannot push out. User docs: link actions are not offered in the reader yet; examples are built from a copy outside the repository.

*Verify and post-M4a fixes:* the independent verify failed on one bug — `%id%` texts of the M4a contributions were not localized (the CSV preview showed `%preview-title%` in the reader; job titles in the plug-in manager and plug-in MCP tool descriptions were raw). Fixed post-M4a — ADR 0086: `localize_manifest` resolves composer actions, Markdown blocks (incl. templates), attachment previews, attachment / link actions, jobs and MCP tool descriptions; the host lists tool descriptions and `GetPluginActivity` job titles in the core's language. With it the ADR 0085 follow-up is done: a confirmed send pins the draft's content-hash revision (`nail_store::draft_revision`, `SendDraft.expected_revision`) and every draft write on the send path (hook content, crypto choice, the outbox entry) checks it in its store transaction, so an approved send can never queue another draft (`draft-changed`, nothing sent). Tests: per-kind l10n units, examples' texts, host MCP descriptions, store revision checks, core `m4a_wired.rs` (localized job / tool texts; stale revision refused with and without hooks; plug-in send approved after an edit fails), Playwright `extensions.spec.ts` (localized preview title "Table", `%id%` job title in the plug-in manager). **Gate (M4a part): met** — all suites green after these fixes (cargo fmt / clippy / test, npm build / lint / test, the full Playwright run).

**M4a follow-ups / deferrals** (ADRs 0080–0086): `LinkActionMenu` in the reader (links live in the sandboxed frame; the docs say so); an "all entries" MCP activity view for plug-in writes without a client; a per-message matcher for hook filters (now a folder search); reminders on tasks written by plug-ins / agents (`UpsertTaskArgs` has none); generated SDK types for `PluginCollection` / `PluginContact` / the write inputs; a sealed audit detail if the activity log should name subjects; vetoes, before-send headers and MRTR request states are in memory (lost on restart); a PDF attachment preview example; per-thread CPU time instead of turn duration for the CPU quota (needs an FFI ADR); full JSON Schema validation of plug-in MCP tool arguments; German texts of the new catalogs.
Wire everything into the core (MCP write tools via the op queue with confirmations, plug-in writes and hooks in the arrival / send / open paths with budgets and veto handling, background jobs, MCP exposure of plug-in commands). **Playwright:** an MCP client creates a draft (no confirmation needed), sends it after the user approves, a denied delete changes nothing, permanent delete always asks; MCP prompt `summarize_thread` returns the thread content; rate limit trips; the full Follow-up example creates a task; the before-send example vetoes a mail without attachment and "Send anyway" works; an arrival hook tags mail; the attachment preview plug-in renders a CSV; a background job runs on schedule (controlled clock); a runaway hook is stopped and the mail still arrives.

### Wave M4b — Windows integration and distribution

#### WP110 — Contract (sequential)

*Status:* done — ADR 0087. `nail_api::desktop` (installation facts from the installers' registry values: kind nsis / msi / portable / development, scope, architecture, `updates_disabled` reason, forced channel, MAPI component; `UpdateSettings` stable / beta + auto check / download; `UpdateState` idle → checking → up-to-date / available (version, release notes) → downloading (progress) → ready-to-install ("restart to install") → installing / failed / disabled, `UpdateStatus::compose` with the policy winning; `DesktopSettings` close to tray, start hidden, start with Windows (Run key wins), `nail plugin dev` endpoint; `DefaultAppsStatus` for mailto / webcal / webcals / .eml / .ics / .vcf + the Simple MAPI client, Settings URI per scope; `FirstRunState`; `UiEndpointFile` with a bearer token and the endpoint's allow-list; the `DesktopHost` trait passed as `ServiceOptions::desktop`), `nail_api::mapi` (messages with To / Cc / Bcc, subject, body, files, UI flag, calling program; MAPI.h result codes; named pipe per user SID with length-prefixed JSON frames; registry and DLL paths); 12 desktop-only requests, 3 events, `LaunchRequest::ComposeDraft`. The core serves them (`nail-core/src/desktop.rs`; `unsupported` without a host) and `Service::submit_mapi` (files read before answering, draft saved, composer opened, never sent). `nail plugin dev` sends the token. Slots: `crates/nail-mapi` (stub cdylib + harness), `app/src-tauri/windows/` (NSIS sources moved from `installer/`, `wix/`), `packaging/`, `ui/src/features/system/` (mock simulates the host), `nail-config/src/widgets/system.rs`, `locales/*/{core-desktop,system}.ftl`; new deps tauri-plugin-updater (rustls only), tauri `tray-icon` / `image-png`, windows-sys, windows-registry.
Update settings and status (channel, check now, download / install progress, policy-disabled state), tray settings (close to tray, start hidden), default-apps status, Simple MAPI request types (send mail with recipients, subject, body, attachments, UI or no-UI), installer/policy facts exposed to the UI (MSI-managed, per-user vs per-machine), local endpoint for `nail plugin dev` on the desktop.

#### WP111 — Simple MAPI provider (parallel)

*Status:* done — ADR 0088. `NailMapi.dll` exports the 13 Simple MAPI functions (signatures checked at compile time against windows-sys' `LPMAPI*`; `MAPISendMail` ANSI, `MAPISendMailW`, `MAPISendDocuments`; logon / logoff succeed; `MAPIResolveName` only for addresses; the rest `MAPI_E_NOT_SUPPORTED`), every export inside `catch_unwind`, every caller pointer checked with `VirtualQuery`, counts checked before arrays are read; attachments copied to `%TEMP%\nail-mapi\…` (callers may delete theirs at once; > 25 MiB refused before copying); the per-user pipe with `SECURITY_IDENTIFICATION` and the same-user check of the server, deadlines, `AllowSetForegroundWindow`; starts Nail.exe once (path from the DLL's location, `InstallDir` fallback, no handle inheritance); registration values for both registry views (nothing written by the crate); x64 / x86 tested (x86 under WOW64), ARM64 built in CI; `nail-mapi-harness` (send / documents / exports / registry / fake Nail.exe). Tests: 39 unit + 9 DLL integration tests per architecture.
`crates/nail-mapi` (cdylib): exports `MAPISendMail`, `MAPISendMailW`, `MAPILogon`/`MAPILogoff` stubs and the rest of Simple MAPI as safe no-ops or errors; forwards to the running app over a local channel (named pipe with an ACL for the current user, or the loopback endpoint with a per-install token) and starts the app if needed; x64, x86 (32-bit Office) and ARM64 builds; registration under `HKLM\Software\Clients\Mail\Nail` with the DLL paths; tests with a test harness calling the DLL exports.

#### WP112 — Installers, signing, updates pipeline (parallel)

*Status:* done — ADR 0089. Per-machine MSI from Tauri's WiX template plus one fragment (`app/src-tauri/windows/wix/nail.wxs`, pinned upgrade code) with `AUTOSTART`, `ADDTOPATH`, `DISABLEUPDATES` (default 1), `MAPI` (both registry views; command line wins, upgrades keep earlier choices), installation facts under `HKLM\Software\Nail\Install`; NSIS writes the HKCU facts and has a MAPI option (one elevated `reg import`); `build-installer.mjs` `--arch`, `--bundles`, `--offline-webview`, `--update-base`, static-CRT CLI and DLLs; signing only with `NAIL_SIGN_THUMBPRINT`; update manifests per channel with every signature checked first (own minisign check), the updater overlay with `requireSignedVersion`; winget generator, loopback update server, MSI smoke; CI `installer` (NSIS + MSI + offline, update and MSI smoke) and `installer-arm64`, `release.yml`. Tests: 58 script tests, 16 installer tests; locally the full NSIS install → update → uninstall smoke passed (70 checks); MSI install, ARM64 / offline bundles and real signing are CI / owner steps.
Per-machine MSI (WiX via the Tauri bundler or WiX directly) with properties (`AUTOSTART`, `ADDTOPATH`, `DISABLEUPDATES`, `MAPI`) for silent installs, the NSIS installer kept as the per-user default, offline WebView2 variant, ARM64 builds, signing steps that run when a certificate is configured (EV later), Tauri updater artifacts and signed update manifests per channel, a winget manifest generator, CI jobs: build all installers, install → launch → update → uninstall smoke on `windows-latest`, artifact upload.

#### WP113 — Desktop shell (parallel)

*Status:* done — ADR 0090. `ShellHost` implements `DesktopHost` (`ServiceOptions::desktop`): tray (Open Nail, New message, Check mail, Quit Nail; left click opens), close to tray, start hidden with `--autostart`, the Run key (wins on reads), second-start arguments parsed like the first, installation facts matched by the exe's folder (HKCU then HKLM) and policies (HKLM before HKCU), the updater state machine over tauri-plugin-updater (check 20 s after start and daily, background download, install on restart and on quit), default apps (RegisteredApplications / Capabilities, UserChoice(Latest), Simple MAPI client), "Choose Nail in Default apps" via `ms-settings:` only, the Simple MAPI pipe (first instance, remote clients rejected, current-user DACL), the `nail plugin dev` endpoint (127.0.0.1, bearer token, no Origin, LoadDevPlugin only). Seeded runs never touch the real registry or pipe. Tests: 69 lib tests.
`app/src-tauri`: tray icon with menu (open, new message, check mail, quit), close-to-tray and start-hidden autostart, single-instance handling forwarding launch arguments (already partly there — complete it), the updater client (check on start and daily, download in background, install on restart, respect the MSI policy), "Choose Nail in Default apps" (`ms-settings:defaultapps?registeredAppUser=Nail`), a local loopback endpoint for `nail plugin dev` on the desktop, OS notification look and Shift+F10 context-menu checks in the desktop smoke test.

#### WP114 — UI (parallel)

*Status:* done — ADR 0091. `ui/src/features/system/`: widgets `update-settings` (status panel idle → … → ready "Restart to install" / failed / policy-disabled, release notes as plain text, channel locked by policy, auto check / download), `desktop-settings` (tray, startup, dev endpoint with its URL), `default-apps` (per target, "Send to", Choose in Default apps, Check again, refresh on focus); dialogs `about-nail`, `first-run` (default apps, start with Windows, import placeholder until M4c's `import.open`); `FirstRunGate`; actions `system.*`; `openProgramDraft` / `ProgramDraftNotice`; the mock simulates the host (updater, default apps, `simulateMapiSendMail`). Tests: 1374 Vitest tests at hand-over (feature 15 + 21 UI + 4 axe).
Update settings and "about" (version, channel, check now, release notes), tray and startup settings, default-apps status and button, MAPI "Send to" composer entry (attachments prefilled), first-run screen (default apps, start with Windows, import offer — the import UI itself is M4c).

#### WP115 — Integration (sequential)

*Status:* done — ADR 0092 (package ADRs renumbered: 0088 MAPI DLL, 0089 installers / updates, 0090 shell, 0091 UI). Wiring: `ComposeDraft` launches through `openProgramDraft`, the composer's program note, Settings tabs Updates / Tray and startup / Default apps, `system.*` actions (About on F1), theme rules and `SYSTEM_BASE_CSS`, typed options of the three widgets, one attachment limit (`nail_api::compose::MAX_ATTACHMENT_BYTES`) for the core and the DLL, the MSI's machine-wide Run key counted for "Start with Windows" (never duplicated). Fixed: the shell's pipe server disconnected before the DLL read its answer (lost answers → `MAPI_E_FAILURE` after the draft was saved); a stale `CheckForUpdates` answer overwrote the newer ready state in the UI; the MSI smoke ran the app as portable and never saw the MSI facts. New CI job `mapi` (x86 tests under WOW64, x64 / x86 / ARM64 builds, export checks). Tests: `app/src-tauri/tests/integration/mapi_wired.rs` (the DLL's client → the shell's pipe → the core), pipe regression tests, Run key tests, UI regressions (stale answer, composer note, launch), Playwright `desktop-m4b.spec.ts` (6: first run / About / settings; the MAPI harness sends a file → composer with it attached and the program's note; tray New message + start hidden + Quit via the seeded-only test control; the updater finds 0.1.1 on a loopback server, downloads and checks it, "Restart to install" runs the (fake) installer and Nail quits; MSI facts with `DisableUpdates=1` (staged below `NAIL_REGISTRY_ROOT`) hide the updater; `nail plugin dev` through the desktop endpoint), `desktop.spec.ts` (Shift+F10 menu; first run skipped), `a11y-windows.spec.ts` (About Nail). The real silent MSI install with `DISABLEUPDATES=1` is CI only (`msi-smoke.ps1`, elevated: checks the facts and that the installed app reports msi-managed updates).
Wire everything; **Playwright / desktop:** MAPI test harness sends a file and the composer opens with it attached; tray menu "new message"; start hidden; the updater finds a newer version on a loopback update server, installs on restart (desktop smoke); MSI silent install with `DISABLEUPDATES=1` hides the updater; `nail plugin dev` works against the desktop app.

*Review fixes:* done — ADR 0093. The per-user installer's MAPI option registers a protected copy (`%ProgramFiles%\Nail MAPI`, one elevated `cmd.exe` with the whole work on its command line; no `.reg` in `%TEMP%`, no HKLM value naming the profile); `NAIL_MAPI_PIPE` / `NAIL_MAPI_APP` (DLL) and `NAIL_REGISTRY_ROOT` / `NAIL_UPDATE_*` / `NAIL_MAPI_PIPE` (app) only in builds with the test-only `test-overrides` feature (the e2e desktop build); HKLM install facts before HKCU; the DLL never starts Nail from an elevated caller and the pipe carries an integrity label; the staging root is refused when it is a reparse point or foreign-owned, pinned while used, and swept only for the DLL's own folders; the release update key is step-scoped and reaches only `tauri bundle`; the CI `desktop` job runs `desktop-m4b.spec.ts`; "Start with Windows" managed by the MSI's Run key is locked with a note; release / signing / key procedures in `docs/release.md`. Tests: script tests (key scoping, CI spec coverage, no test features in installer builds), installer tests (protected copy, command length, removal), DLL staging / elevation tests, shell tests (overrides, HKLM precedence, pipe label, managed autostart), UI tests.

**M4b follow-ups / deferrals** (ADRs 0088–0093): the CI workflows (`mapi`, `installer` incl. the elevated MSI smoke and offline WebView2, `installer-arm64`, `release.yml`) have not run on GitHub yet; confirm which values the Windows MAPI stub reads (DLLPathEx vs DLLPath, HKCU vs HKLM default client) with a real `mapi32.dll` call; an ARM64X `NailMapi.dll` so emulated x64 programs on ARM64 can load it; a low-integrity pipe label if sandboxed (AppContainer) callers matter; the release update key and update host (owner), EV certificate later; `packaging/release-notes/<version>.md` before the first release; policies are read once at start; a squatted pipe name is only logged (no retry / notice); the OS notification look is not checked automatically (WebView2 CDP does not see toasts); the tray menu is driven through the shell's handler, not the OS menu; German texts for `core-desktop.ftl`, `system.ftl` and the installers; the first-run import step waits for M4c's `import.open`; an in-app update scenario against a signed real installer is covered by the CI smoke, not Playwright; the NSIS MAPI option's elevated step (copy to `Nail MAPI` + `reg add`) runs only with a UAC prompt (not in the unattended smoke), and updates do not refresh that copy (a pipe-protocol change needs a re-install with the option); elevated MAPI callers fail instead of asking the shell to start Nail de-elevated.

### Wave M4c — Data portability, release hardening and leftovers

#### WP120 — Contract (sequential)

*Status:* done — ADR 0094. `nail_api::{portability, backup, recovery, smartcard, palette, print, diagnostics}` (31 requests, 6 events), `PickPath` + `DesktopHost::{pick_path, print_to_pdf, print_view_ready}`, `Identity.send_as` (`accounts.kdl` `send-as=` / `sender=`; `Sender:` in nail-compose), `OutgoingTransport::send_with_progress` + `Event::SendProgress`, store v15 (smartcard keys, `messages.remote_thread_id` threading), `VaultStatus.needs_recovery` / `recovery`, `CryptoKey.smartcard`; the core serves recent actions, print jobs, smartcard settings and the file dialog (rest `unsupported` / `m4c-not-ready`); stub crates `nail-portability` (WP121), `nail-pkcs11` (WP122, cryptoki 0.12.1), `nail-bench` + `e2e/perf/budgets.json` (WP123); UI slots `features/{portability,palette,print}` + `security/vaultMock.ts`, `Feature.actionInfo` + `actions/palette.ts`; future widgets; catalogs `core-portability` / `core-vault` / `portability` / `palette` / `print`.
Import/export requests with progress and reports (mbox, EML, Maildir, Thunderbird profile, ICS, vCard), backup / restore (what is included, encryption, verification), vault recovery key, command palette model, print requests, diagnostics bundle, performance-benchmark harness interfaces.

#### WP121 — Import, export, backup (parallel)

*Status:* done — ADR 0096. `nail-portability`: streamed mbox (mboxrd / mboxo / mboxcl / mboxcl2, 50k-message test), EML folders, Maildir (Dovecot / Courier keywords, `:` / `;` / `!` flag separators), Thunderbird profiles (profiles.ini, prefs.js account proposals without passwords, Local Folders / POP3 mail, abook / history SQLite and Mork address books, msgFilterRules.dat rule proposals with dropped parts), ICS / vCard; exporters writing under temporary names; `.nailbackup` (Argon2id 64 MiB × 3, XChaCha20-Poly1305 STREAM byte-identical to the `aead` crate, random-access zip, manifest first, every entry produced twice and checked, verified after writing); restore plan = dry run; diagnostics redaction + bundle writer; the synthetic Thunderbird profile fixture.
Importers: mbox (mboxrd/mboxo, large files streamed), EML folders, Maildir (incl. Courier/Dovecot flags), Thunderbird profile (accounts → `accounts.kdl` proposals, local folders, address books via Mork/SQLite where feasible, filters → rules where expressible), ICS/vCard; exporters: mbox, EML, Maildir, ICS, vCard; backup archive (settings, theme, layout, rules, accounts without secrets, local folders, keys optionally, PIM local data) encrypted with a passphrase, with verification and restore (dry run first).

#### WP122 — Data protection completion and smartcards (parallel)

*Status:* done — ADR 0095. SQLite3 Multiple Ciphers builds on MSVC: adopted through a `[patch]` stand-in for `libsqlite3-sys` (`crates/nail-store/libsqlite3-sys-sqlite3mc` over `sqlite3mc-src`; no OpenSSL, no bindgen); `Store::open_with_key` / `rewrite_file` (crash safe); `vault.json` with the wrapped key; recovery key create / verify / rotate / restore / remove; `open_data_dir` → Ready / Locked; `nail-pkcs11` (cryptoki, PIN flow with retry / last try / lock / cancel, login cache, `BlockingPinSource`, soft token for tests); S/MIME and OpenPGP signing / decryption on the card. Not yet: keys with `CKA_ALWAYS_AUTHENTICATE`, EdDSA / Curve25519 card keys; real hardware untested (owner gate).
Full-file database encryption via SQLite3MultipleCiphers (MIT) as a `[patch]` of `libsqlite3-sys` if it builds on Windows MSVC (ADR), otherwise a documented fallback; vault recovery key (export, verify, restore); PKCS#11 smartcard support for OpenPGP signing/decryption and S/MIME (via the `cryptoki` crate) with PIN prompts in the UI.

#### WP123 — Performance and leftovers (parallel)

*Status:* done — ADR 0097. `nail-bench` (deterministic 100k corpus in 40 folders, the mock IMAP server in a child process, initial / incremental sync, search, list pages, cold start, peak memory, `check` with the CI tolerance), `e2e/perf/` (first render and scrolling with rAF + Chrome trace, `run-perf.mjs`); found the quadratic subject-fallback threading query (fixed in WP125). Leftovers in the engines: Graph upload sessions over 4 MB with progress, send as / on behalf (`SendingMailbox::of`, EWS `t:From`), headers-only fetches, moves between mailboxes, `nail_exchange::policy` / `transfer`, thread ids pinned by tests.
A 100k-message benchmark (generated corpus) with budgets in CI: initial sync from the mock IMAP server, list scrolling (virtualization frame budget via Playwright traces), search latency, cold start, memory; fixes for what fails. Leftovers from M3: Graph upload sessions over 4 MB, send-as / on behalf of for shared mailboxes, Gmail thread ids as Nail thread ids, sync policies for Exchange folders, moves between mailboxes/accounts for API engines.

#### WP124 — UI (parallel)

*Status:* done — ADR 0098. Command palette (every action id, fuzzy search, shortcuts, recent first, unavailable last, combobox / listbox keyboard use), printing (print dialog, the print view `#/print/<job>` with the `print` mode, `@page` rules, Save as PDF), import / export / backup / restore wizards with progress and per-item reports, Thunderbird proposals, diagnostics with the exact preview, recovery-key create / check / restore (`RecoveryGate`), smartcards widget and PIN dialog; mocks for all of it; axe in Vitest.
Command palette (every action id, fuzzy search, recent actions, keyboard-first), print and save as PDF (print theme variant, WebView2 print to PDF), import / export / backup wizards with progress and reports, recovery-key flow, smartcard PIN dialogs, diagnostics bundle (user-initiated, shows exactly what is included, no mail content by default).

#### WP125 — Integration and release candidate (sequential)

*Status:* done — ADR 0099 (package ADRs renumbered: 0095 data protection + smartcards, 0096 portability, 0097 performance + leftovers, 0098 UI). The core serves every M4c request: portability jobs on the blocking pool with progress / report events, Local Folders, imports into an account's existing folders through its queue (`folder-merged`), PIM through the PIM import path, exports, backups (settings, config files, keyring with keychain secrets, plug-in packages), restores (config files through `ConfigManager::replace_file`, plug-ins reinstalled disabled), diagnostics (log ring buffer, the bundle = the preview); the data directory through `nail_vault::open_data_dir` with a locked mode (in-memory stand-in, restart after `RestoreVaultKey`) and the recovery-key requests; smartcards as the keyrings' key resolver with PIN prompts over events; the shell's file dialogs (common item dialog) and PDF files (hidden print window + WebView2 `PrintToPdf`); server thread ids, Exchange sync policies with bodies on demand, moves between mailboxes / Exchange / Gmail accounts (and IMAP / POP3 → API accounts), send progress; the threading index fix; theme `print` mode and parts, layout keys / actions / Settings tabs. Playwright: `m4c.spec.ts` (mbox + Maildir with flags, Thunderbird profile, export → re-import byte-identical, backup → wiped Nail → restore, palette), `vault-recovery.spec.ts`, `desktop-m4c.spec.ts` (PDF), M4c dialogs in `a11y-windows.spec.ts`; the 100k benchmark (`run-perf.mjs`, CI job `perf`). Release preparation: version `1.0.0-rc.1`, `CHANGELOG.md`, `userDocs/en/release-notes.md`, the userDocs pass, `docs/release-checklist.md`.
*Review fixes (ADR 0100):* a new recovery key replaces the old one only after the recovery kit was written (`Vault::create_recovery_key_with`; a kit that cannot be written leaves the old key working). Backups leave out the machine-bound security settings (`security.smartcards`, `remote-ui`, `mcp`); restores check known settings like their setters (invalid ones are reported, not written) and accept a key's keychain secret only for its own wrapping entry. Defense in depth: stored smartcard settings with relative module paths load no module, the remote UI re-checks `RemoteUiSettings::issues()` before it listens. The Mork reader keeps an undo log per transaction group (linear instead of quadratic). The UI shows `SendProgress` in the outbox and the status bar. Low: Maildir `cur` / `new` junctions are not followed; restore entries read into memory are capped (`max_in_memory_bytes`); every recovery-key step is scanned with axe in `vault-recovery.spec.ts` (the smartcard PIN dialog: Vitest axe only, `nail serve` has no token).
*Post-M4c (ADR 0101):* the verify findings are fixed — sync pipeline (initial 93–108 s, incremental 734–757 ms on the 100k benchmark), deterministic plug-in reload tests (host races fixed, `PluginHost::subscribe_reloads`), demo-multi keeps `<data-dir>/demo-keychain.json`, confirmed overwrite on save (`overwrite` on CreateBackup / CreateRecoveryKey / SavePrintPdf / CreateDiagnosticsBundle, `nail_portability::files`).
Follow-ups / deferrals: creating folders on servers during imports (no folder-create operation yet); ~~the Save dialog asks before replacing a file although the core refuses existing files~~ (done post-M4c, ADR 0101); a Playwright scan of the smartcard PIN dialog (needs a soft token in `nail serve`); re-opening a locked data directory without a restart; real PKCS#11 hardware, `CKA_ALWAYS_AUTHENTICATE` and EdDSA card keys; printing HTML mail (needs a measurable same-origin render); Thunderbird calendars (`local.sqlite`); ~~headroom of the sync budgets on slower CI runners (overlap fetch and ingest)~~ (done post-M4c, ADR 0101: ≥ 64 % headroom locally); German texts of the new catalogs.
Wire everything; **Playwright:** import an mbox and a Maildir with flags; import a Thunderbird profile fixture (accounts proposed, local folders and address book imported); export a folder to mbox and re-import it identically; backup → wipe → restore round trip; command palette runs an action; print to PDF produces a file; recovery key restores a vault after the keychain entry is deleted; performance budgets pass. Release preparation: version 1.0.0-rc.1, `CHANGELOG.md`, release notes in `userDocs/en`, a complete pass over `userDocs/en` (every feature documented), `docs/release-checklist.md` with the human gates.

## 10. Milestone M5 — UX overhaul (detailed)

The owner approved the UX proposal, every decision included: a published page, not linked here (memory: `ux-overhaul-proposal`). M5 implements it in full. It also fixes the development-port conflicts with other projects' dev servers on the same machine.

**Automated gate:** all suites green, including the new Playwright scenarios per wave. Visual-regression baselines are regenerated and reviewed for all five themes (Frost, Sage, Graphite, Nocturne, High contrast) in both densities. axe is clean in every theme. No console warnings in tests, as the test setup enforces.
**Human gate:** the owner looks at the real app (desktop and `nail serve`) and confirms the new look.

### Scope decisions for M5

- Every structure and style stays expressible in `layout.kdl` / `theme.kdl`. The in-app editors write those files through the existing write-back with comments preserved, and offer undo. Nothing visual is hard-coded in components; they keep emitting `data-part`s.
- **Font:** Segoe UI Variable, with the system stack as fallback. **Icons:** one set, Lucide (`lucide-react`, ISC licence).
- **Themes:**
  - Frost (light, default), Sage (light), Graphite (dark, default for "dark"), Nocturne (dark) and High contrast. Each ships as its own file in `defaults/themes/`.
  - "Follow Windows" switches between a chosen light and a chosen dark theme.
  - Density (Comfortable / Compact) is a theme setting that applies to every theme.
- **Development ports:** no fixed development ports. The Vite dev server for `tauri dev` picks a free port (preferred default not 5173; `NAIL_DEV_PORT` overrides it) and passes the matching `devUrl` to Tauri. `nail serve` without `--port` falls back to a free port when 4780 is taken; with an explicit `--port` it still fails. This rule goes into `CLAUDE.md`.

### Wave M5a — Visual foundation (and the port fix)

- **WP150 (contract, sequential):**
  - First, the port fix as a separate commit.
  - Then theme metadata and selection: the theme list, active theme, the light/dark pair for "Follow Windows", density, and the user font-size / radius / accent overrides kept in the user's `theme.kdl` (`extends`).
  - The token schema for spacing, type scale, radius and elevation.
  - Icon names in the layout and toolbar models.
  - Feature slots for the parallel packages.
- **WP151 (parallel):** the five theme files plus the default token scales in `defaults/theme.kdl`. Comfortable / Compact density tokens. A contrast check of every theme (WCAG AA for text and UI parts, AAA for High contrast) as an automated test.
- **WP152 (parallel):** theme loading and selection in nail-config and the core: the themes directory, user themes next to the built-ins, Follow Windows (OS light/dark changes push a theme switch), and density. Hot reload is kept.
- **WP153 (parallel):** UI primitives restyled on the new tokens: buttons, icon buttons, inputs, selects, chips, tags, menus, tabs, cards and switches, with Lucide icons everywhere. Fixes:
  - alignment on one 4 px grid;
  - attachment cards with type, size and actions;
  - the reader body in the UI face, at most about 68 characters per line, in a centred column aligned with the header;
  - new list rows with avatar, unread dot and a tag line (hidden in Compact).
- **WP154 (parallel):** visual-regression harness for 5 themes × 2 densities (Playwright screenshots of the main window, composer, settings, calendar, menus and dialogs), with baselines and a review page.
- **WP155 (integration):** wiring, the defaults, every scenario (theme switching, Follow Windows, density, contrast test, regression baselines) and docs.

*Status:* M5a done — contract ADR 0102; packages ADRs 0103 (themes, base token scales, WCAG contrast test), 0104 (theme loading / selection, user themes in `themes/`, Follow Windows on the Windows registry), 0105 (UI skin on the tokens, Lucide, list rows / attachment cards / reader column, Settings → Appearance), 0106 (visual-regression harness and review page); integration ADR 0107. The core serves `ListThemes` / `SetTheme` / `SetThemePreferences` / `ReportSystemAppearance` (applied only without an OS source) and `ThemeChanged`; Follow Windows runs from `Service::open` (seeded runs see a light OS; demo-multi control `system-appearance`); first run = Follow Windows with Frost / Graphite; density via the `compact` token variant. `defaults/theme.kdl` lost the part rules the UI skin replaces and its `icons` (Lucide everywhere); new avatar / file-type colour tokens. Attachments can be saved (`SaveAttachment` on the desktop after the Save dialog, `GetMessageAttachment` as a browser download). Playwright `m5a.spec.ts` (themes, accent, density, Follow Windows, user themes, attachment download); visual baselines for 5 themes × 2 densities × 9 screens reviewed and committed (`e2e/visual/baselines/win32`; CI job `visual`, non-blocking until a hosted run matches the reference fonts). Docs: `userDocs/en/appearance.md`, theme reference, accessibility, mail. Review fixes (ADR 0108): stacks give grid tracks only to children that render (HTML bodies fill the reader, the status bar is back), visible off switches, High contrast avatars / file badges / unread bar / hover / check boxes, reader banners aligned with the column, the attachment save status next to the size, a Lucide icon on every default action (tested), user-theme previews from their base; visual screens `html`, `attachment`, `attachment-saved`.
Follow-ups / deferrals: `MessageSummary` `attachment_count` / `invitation` / `warning` for the tag line (store migration; M5b); a menu header entry (`MenuItem::Header`; the skin styles `context-menu.header`); make the CI `visual` job blocking after a green hosted run; whether High contrast should ignore the accent override; a `theme.kdl` that no longer resolves on a newly active theme only logs a warning (no `ConfigErrors`); old user files with `mode=` mix palettes (offer migration via the merge dialog, M5b / M5d); composer / rules / merge-dialog text areas still use the monospace face; the owner's look at the real app (human gate). High contrast main toolbar wraps at 1280px and a wrapped reader bar can start with a separator (M5b toolbar overflow); a user theme's preview shows its base palette, not its own overrides (preview tokens in `ThemeInfo`).

### Wave M5b — Shell and views

- **WP160 (contract):** a view/navigation model (Mail, Calendar, Contacts, Tasks, Settings as views behind a rail), the layout model for views and the rail, toolbar overflow (`more` menus with ranked items, disabled actions hidden), folder-pane sections (Favorites, per account, smart folders only when present), and a settings-page model (grouped sections, search index of setting labels).
- **WP161 (parallel):** the navigation rail and view switching (keyboard shortcuts, badges for confirmations and unread), and Calendar, Contacts and Tasks as full views using the existing PIM widgets.
- **WP162 (parallel):** the mail view: grouped folder pane with collapsible account sections and colours; the list header (search with the Ctrl+K hint, title with counts, filter chips All / Unread / Flagged / Attachments); the ranked reader action bar with "More" (shortcuts shown) and the matching right-click menu.
- **WP163 (parallel):** Settings as a full page with grouped navigation (General, Look & feel, Security, Extensions), settings search, and the existing settings tabs moved into sections without losing any setting.
- **WP164 (parallel):** the calendar view redesign: toolbar with the date range on one line, a segmented view switch, a calendar list with colour squares and per-calendar "…" menus instead of buttons, "New calendar" in a menu instead of an inline form, and readable event cards.
- **WP165 (integration):** the default `layout.kdl` with rail and views (mirrored into the nail-api fixtures), migration of existing user layouts (keep working; offer the new default through the merge dialog), every scenario and docs.

*Status:* M5b done — contract ADR 0109; packages ADRs 0110 (rail, view host, badges, PIM views), 0111 (ranked action bar with More, grouped folder pane, list header, reader fixes), 0112 (settings page with search and deep links), 0113 (calendar toolbar, segmented switch, calendar list menus, event cards, `pim-settings`); integration ADR 0114. The default `layout.kdl` is the rail beside the view host (main window) with the M5a panes in `window "mail"` (grouped folder-tree, list-header), no main toolbar (palette, folder pane, rail), the settings window = `settings-page` (+ section Calendar & contacts), the proposal's reader bar and matching context menus, `pim.*.open` / `settings.open` showing their views. Pre-rail user layouts keep working (views open as windows) and get the new default offered once through the merge dialog (`LayoutMigration.tsx`, UI-state `customize.layout-offer`). Contract follow-ups: `ThemeInfo.preview` (user-theme gallery colours), `folder-tree compose=`, `pim-settings` kind, browser languages negotiated only against non-empty catalogs (dates no longer German with an empty `locales/de`), split `auto` = content width, account state on the folder pane's sections. `defaults/theme.kdl` lost the M3a PIM rules the PIM skin replaces; the composer body uses the reader face; Sign / Encrypt / Technology on one line. Playwright `m5b.spec.ts` (+ the fallback in `m5b-contract.spec.ts`), axe over all five themes in `a11y.spec.ts`, every spec moved to the views / settings page (`e2e/support/views.ts`, window 1280 × 1000); visual baselines regenerated for 5 themes × 2 densities × 10 screens (new: `more`).
Review fixes (ADR 0115): the PIM skin took over the M3a rules the theme lost (week day heads stacked, current-time line, month grid with cell lines / states / chips cut at the cell and filling the view, year month names, subtask indent, done / current tasks, contact card avatar; a test keeps `defaults/theme.kdl` from styling skin parts again), free time per working day within the working hours from the shown day (weekends skipped), the view menu replaces the segmented switch when the calendar toolbar is too narrow, right-click menus hide actions that do not apply (Autocrypt import only for setup messages, Not junk only in Junk or for flagged mail), More lists overflowed bar actions first, menus as wide as their labels, the palette on the rail, the local rules in Settings → Mail & junk, the Outbox favorite while it holds mail, localized special folders first in the folder pane, the account state as a tag beside its heading, Contacts / Tasks view headers (`header=#true`), one primary button in the calendar view, Tab into the search hints; visual screens for month / year / agenda / free time / Contacts / Tasks and main / calendar at 1024 px.
Post-verify fixes (independent verify of the review fixes): the `write_back` goldens / `defaults/layout.kdl` had been written with CRLF (include_str! embedded the CR; `.gitattributes` now names `*.kdl` / `*.ftl` `eol=lf` explicitly), the reader bar's More looks shortcuts up in the bar's own key context first (`toolbarKeyContext`; the view host's `global` region hid Print's Ctrl+P), e2e locators for the rules widget (`rules`) and the month grid (`calendar.month`, not the mini-month), settings-search results keep a highlighted label as one flex item, month chips show the title first and only the start time (hidden in narrow cells), the week view starts on a whole hour; visual baselines regenerated for 5 themes × 2 densities × 18 screens.
Follow-ups / deferrals: restoring the remembered view only with a view host (the fallback opens nothing at start); the rail's account avatar is not interactive; the unread badge relies on the "All accounts" virtual account; hidden views stay mounted; the UI state (last view, settings section) is shared between the desktop and remote sessions; `MessageSummary` attachment / invitation / warning fields for the tag line (store migration); favorites that open windows (Snoozed, Outbox) are not marked selected, Flagged / Unread search every folder incl. Trash; the More menu opens at the button's left edge; a content-sized HTML frame needs the core to report the rendered height; widgets on the settings page repeat the section title in their own heading; the remote-access section shows "Pair a device" twice (settings and devices cards); the Ctrl+K search hint stays `/` (Ctrl+K is the palette; the rail has a palette button); the High contrast plain-text reader double-wraps 72-character lines at 1280 px (reflow in M5d); `FindFreeTime` ignores working hours (the UI cuts per day); `PimMenu` duplicates part of the context menu's keyboard model; the owner's look at the real app (human gate).

### Wave M5c — Window manager

- **WP170 (contract):** dialog/window model (id, modal or not, min size, default size, remembered geometry, maximized and snapped state), a window-state store (per dialog, kept in a UI-state file in the config dir — not `layout.kdl`, which describes structure), and pop-out requests for the desktop.
- **WP171 (parallel):** the window manager in the UI:
  - move by the title bar, resize from 8 handles, maximize and restore (double-click), snap to the left or right half;
  - keyboard move / resize (arrow keys and Shift+arrow keys on a focused title bar, Alt+F7 / Alt+F8 equivalents);
  - focus order and z-order, minimum sizes, staying on screen when the window shrinks, and restoring geometry.
- **WP172 (parallel):** non-modal by default. The composer, Settings, Rules, the plug-in manager and the other tool windows are non-modal; only confirmations stay modal. Several composers can be open at once.
- **WP173 (parallel):** pop-out into OS windows in the desktop app (Tauri multi-window sharing the same core connection), with geometry remembered per pop-out. The browser UI keeps windows in the page.
- **WP174 (integration):** every dialog migrated to the window manager, with scenarios for move, resize, snap, maximize, keyboard control, remembered geometry across a reload, multiple composers and a desktop pop-out.

*Status:* M5c done — contract ADR 0116; packages ADRs 0117 (window manager: move, 8 handles, maximize, snap halves, keyboard move / resize, Ctrl+F6, z-order without DOM moves, remembered geometry per kind in `window-state.json`), 0118 (non-modal windows, one composer window per draft titled by its subject, close / discard confirmations, composer reflow), 0119 (desktop pop-out windows: Tauri multi-webview, multi-monitor safe placement, reports to the core), 0120 (two Exchange sync races and three Gmail / Exchange tests waiting on the wrong signal, fixed); integration ADR 0121. Every dialog of the app is a window (also plug-in dialogs, the send veto, remote re-authentication and the new "Delete permanently?" confirmation); confirmations block only their own flow (the window they belong to, or the main window). Playwright `m5c.spec.ts` (move, resize from every edge and corner, snap, maximize, keyboard, remembered geometry across a reload, two composers side by side, modal confirmations, Escape) and `desktop-m5c.spec.ts` (pop out a composer, send it there, its window closes; return to the main window); visual baselines regenerated (composer, dialog, new confirmation screen; determinism fix for read state). API messages are now stored with their remote id and Exchange / Gmail data in one transaction.

*Review fixes (ADR 0122):* pop-out pages get their own window layer, so a popped-out composer's Discard / close / send-veto questions show. Closing a pop-out's OS window (× or Alt+F4) asks its page, so unsaved changes are not lost. Popping out is now opt-in (`pop-out=#true` for composer, settings, rules, outbox and snoozed in the default layout), so stateful editors no longer open empty in an OS window. A window's question opens centred over that window and stacks just above it. A new window takes a free cascade slot. The attachment reminder, errors and the send time now stick with Send in the composer footer, and rows never shrink (the high-contrast baselines were regenerated). `PopOutWindow` carries the spec's `size` / `min_size`. Keyboard grow no longer shrinks a window that stands off the page edge. An autosave test hook (`__nailAutosaveMs`) removes the autosave race in the closing tests. The desktop scenario covers Discard and the OS close button in a pop-out.

*M5c follow-ups / deferrals:* a `beforeClose` hook in the window layer instead of the composer's session-sync close guard; a time-out for a pop-out page that never answers the OS close request; resize handles outside the frame (they sit over the body's scrollbar); pop-out preparers for the stateful editors so they can opt in; default key bindings for `popout.open` / `popout.return`; snapping to the top edge / quarters; a backwards window cycle (Shift+F6-style, needs "lower window"); per-session geometry for remote browsers; a background composer's sign / encrypt report refreshed without focusing it; the visual `calendar-year` baselines depend on the weekday they were generated (demo events relative to today); a deterministic mock hook for the Exchange move race (ADR 0120); throughput budgets of the 520-message listing tests at very high parallel load.

### Wave M5d — In-app editors

- **WP180 (contract):** layout-edit operations (move, swap or dock a pane, add or remove a widget, hide or show it, apply a preset, toolbar item moves between the bar and "More") as typed write-back patches; theme-edit operations (set a token, set a part override, duplicate as a new theme, rename, delete user themes); undo history.
- **WP181 (parallel):** customize-layout mode:
  - pane headers with drag handles, dock and swap targets, and a hide/show eye;
  - the widget palette ("Add to layout") and presets (Three panes, Reader below, Wide reader, Focus);
  - Undo, Reset to default and Done;
  - full keyboard alternative.
- **WP182 (parallel):** toolbar customizer (right-click a toolbar → Customize; drag buttons between the bar, "More" and a palette of available actions, plug-in actions included).
- **WP183 (parallel):** Appearance settings (theme gallery with live previews, "New theme", Follow Windows pair, accent, density, text size, corner radius) and the full theme editor (token groups for colour, type, spacing, radius and motion; per-part overrides; live preview; duplicate / rename / delete; the inspector's "Edit style" jumps to the part).
- **WP184 (parallel):** write-back engine extensions in nail-config for all new patch kinds, with comment preservation, golden files and conflict handling when the file changed on disk.
- **WP185 (integration):** wiring, every scenario (swap panes and confirm `layout.kdl`, add a widget, apply a preset, customize a toolbar, change accent and radius and confirm `theme.kdl`, duplicate a theme, undo), docs (`userDocs/en`: appearance, themes, customizing the layout, windows), the M5 gate status in this plan and the memory.

*Status:* contract done (ADR 0131). Layout edits are new `LayoutPatch` kinds through `UpdateLayout` (move / swap / dock a pane via `LayoutPlacement`, add / remove a widget, `set-hidden` = `hidden=#true` on any node, `apply-preset` with the new `presets` section — Three panes, Reader below, Wide reader, Focus for the mail view —, `reset-window`, toolbar items between the bar and "More" via `ToolbarSlot`); theme edits `EditTheme` (tokens, part overrides on the user's `theme.kdl` or a user theme), `DuplicateTheme`, `RenameTheme`, `DeleteTheme`, `GetThemeDetails`. One undo history per scope (`layout`, `appearance`) in nail-config records every write of those files (also `SetTheme` / `SetThemePreferences`, merges, reverts): `GetEditHistory` / `UndoEdit` / `RedoEdit`, `EditHistoryChanged`. A file changed on disk is a `conflict` (`base_revision` on edits; undo / redo check the files, `force` backs up first). The core serves the history and the revision checks; the new patches and theme operations answer `edit-issue-not-ready` until WP184. Slots: WP181 `ui/src/features/layout-editor/` + the layout renderer's `LayoutChrome`, WP182 `ui/src/features/toolbar-editor/` + `widgets/Toolbar.tsx`, WP183 `ui/src/features/appearance/`, WP184 `crates/nail-config/`.

*Status:* M5d done — contract ADR 0131; packages ADRs 0133 (customize-layout mode: pane headers with handle / eye / remove, drop targets Left / Right / Above / Below / Swap here / Add here, keyboard pick-up, presets and "Add to layout" palette, Undo / Redo / Reset to default / Done, the Window layout card), 0134 (toolbar customizer: right-click a toolbar → a non-modal window per toolbar with the bar, its More menu and the available actions incl. plug-in commands, drag and drop and a full keyboard model, the Toolbars card), 0135 (Settings → Appearance with sliders, colour picker and undo; the theme editor with token groups, values per mode, parts, live preview, New theme / Duplicate / Rename / Delete, the inspector's Edit style), 0136 (write-back of every patch and theme operation in nail-config, comment preserving, golden files); integration ADR 0137. The core serves every edit (no `edit-issue-not-ready`); the View menu is the navigation rail's right-click menu (new context part `nav-rail`); the editors are in the command palette, Settings → Layout & toolbars / Appearance and every toolbar's right-click menu; the three skins are in the theme compiler; core and UI derive theme ids alike (NFKD, `unicode-normalization`). Playwright `m5d.spec.ts` (swap panes and confirm `layout.kdl`, add a widget, presets, Reset to default, customize a toolbar by keyboard and drag, accent and radius in `theme.kdl`, duplicate a theme and edit a token, undo, a file changed on disk → "Undo anyway"); the a11y window sweep covers the editors in three modes; visual screens `layout-editor`, `toolbar-customizer`, `appearance`, `theme-editor` reviewed for 5 themes × 2 densities (22 screens). Docs: `userDocs/en/customizing-the-layout.md`, `themes.md`, appearance, windows, customization, layout reference.
*M5 automated gate:* all suites green (cargo workspace, Vitest, `npm run check` with 0 warnings, `npm run e2e` incl. the M5a–M5d scenarios), visual baselines for all five themes in both densities regenerated per wave (22 screens; M5d's 40 new images were spot-checked by the integrator and the review, not each one — the owner's look is part of the human gate), axe clean in every theme (Vitest axe in all five themes, the window sweep in default / high-contrast / dark, `a11y.spec.ts` in all five), no console warnings in tests (enforced by the test setup). **M5's automated gate is met; the human gate (the owner looks at the real app, desktop and `nail serve`) is open.**
*M5d review fixes (ADR 0138):* a swapped or docked pane keeps its own size and limits between containers of the same kind (the default mail view no longer squeezes the reader into the folder pane's slot), presets keep each pane's min / max sizes and `collapsible`; Undo / Redo write a waiting slider / picker / theme-editor change first instead of being overtaken by it; the layout editor's Undo ignores a second click while a step runs; the theme editor warns about unreadable text (WCAG pairs), Ctrl+Z / Ctrl+Y work in the Appearance page, the theme editor and customize mode, and "Reset appearance" (`theme.reset`: palette and the rail's View menu) goes back to the built-in themes; tokens replaced by an Appearance override are marked in the theme editor with "Clear override", and its preview shows the override; customize mode ends when the view changes and "Customize layout" customizes the shown view. `m5d.spec.ts` covers every dock side, Remove from layout, Redo, rename / delete of a theme, part overrides via the inspector's Edit style and the fixes above, and checks the written files throughout.
*M5d follow-ups / deferrals:* a visible "View" affordance on the rail (the View menu is the rail's right-click menu; the rail's palette button lists the editors — a rail button changes every visual baseline);  remembered collapse of panes in customize mode; focus on a widget just added (the core derives its id; a UI-chosen id or one in the response); hidden nodes nested inside a pane are not shown in customize mode; the main window's rail / view host is not customizable from the editor; docking above / below a node inside a stack wraps it in a new split (ADR 0131's wording) instead of inserting into the stack; user theme files are not backed up before edits (undo restores them while the core runs); the theme editor's preview shows tokens, not part rules; the toolbar customizer's available actions show 30 rows (search for more; grouped or virtualized list?); `edit-issue-*` texts could show the extra Fluent args (`detail`, `window`, `toolbar`, `kind`); German texts of the new catalogs; the owner's look at the editors in the real app (human gate).

### Quality baseline (Q1) — between M5c and M5d

Requirement: linters and formatters for every kind of file, with 0 warnings and 0 errors, without switching off lints that are usually good (memory `zero-warnings-policy`). Q1 runs as one wave (contract, 4 parallel packages, integrate, reviews, fix, verify) before M5d starts.

**Automated gate:** `npm run check` passes (every step, 0 warnings) and the CI job `quality` is green; every other suite stays green (`cargo test --workspace`, `npm test`, `npm run e2e:only`, the script tests).

#### Scope decisions for Q1

- **The rule:** 0 warnings, 0 errors. Never relax a lint level or `-D warnings`, never switch an ESLint rule off, never commit with `--no-verify`. An unavoidable exception is `#[expect(lint, reason = "…")]` (Rust; `#[allow]` is denied) or `// eslint-disable-next-line rule -- reason`, at the narrowest scope. Fix findings instead of suppressing them.
- **Rust:** clippy `pedantic` as a group plus `unwrap_used` / `expect_used` (tests exempt), `allow_attributes` and `allow_attributes_without_reason` (deny); rustc `unreachable_pub`, `missing_debug_implementations`, `let_underscore_drop`, `trivial_casts`, `trivial_numeric_casts`, `unused_lifetimes`, `unused_import_braces`; rustdoc lints with `-D warnings`. Only `must_use_candidate`, `missing_errors_doc` and `too_many_lines` are off (ADR 0123 gives the reasons).
- **TypeScript / JavaScript:** one shared ESLint flat config (`eslint.config.base.js`), typescript-eslint `strictTypeChecked` + `stylisticTypeChecked` with type information for every file, React Hooks and jsx-a11y for the UI, the Nail UI rules, described `eslint-disable` comments only. Every TS / JS file is linted and type-checked (ui, e2e, packages, examples, scripts, the plug-in prelude).
- **Other files:** taplo (TOML; formatted once in its own commit), markdownlint-cli2 (all Markdown; line length off for prose), typos (spelling), actionlint (workflows), `.editorconfig` with a check script, cargo machete, cargo deny. Tools come from crates.io, npm and PyPI only.
- **One entry point:** `npm run check`; CI job `quality` runs it and blocks. A pre-commit hook (`.githooks/`, set by `npm install`) checks the staged files in a few seconds.
- **Packages:** contract (tooling, findings report, ADR 0123), then q-rust-a (nail-core, nail-mcp, nail-plugins, nail-server, nail-cli, nail-mapi, nail-bench, nail-remote-auth, nail-proxy, app/src-tauri), q-rust-b (nail-api, nail-store, nail-config, nail-search, nail-vault, nail-rules, nail-sieve, nail-triage, nail-compose), q-rust-c (every other crate), q-ts-ui (ui, locales) and q-ts-rest (e2e, packages, examples, scripts incl. the interop crate, docs, userDocs, .github, root configs) fix the findings of their directories in parallel. Behaviour does not change; every fix keeps the tests green, and code that a fix restructures gets tests.

*Status:* contract done (ADR 0123). Findings at the contract: clippy 3096, rustdoc 23, ESLint 5918, tsc (Node scripts, prelude) 654, markdownlint 128, typos 79, cargo machete 12; rustfmt, taplo, Prettier, EditorConfig, actionlint and cargo deny clean. Report per crate / lint / area: `%LOCALAPPDATA%/nail-build/q1/findings.md`.

*Status:* packages and integration done (ADRs 0124 q-rust-a, 0125 q-rust-b, 0126 q-rust-c, 0127 q-ts-rest, 0128 q-ts-ui, 0129 integration). `npm run check` passes all 15 steps with 0 warnings; no `#[allow` under `crates/` / `app/`, every `eslint-disable` has a reason; `npm run build` and the cargo builds print no warnings (mock core out of the app bundle, initial code in parallel chunks). Integration resolved the packages' requests (`POST /api/auth` → 204 without login, one `#![cfg(test)]` convention for integration tests, typos / markdownlint entries, `create-nail-plugin` tests on OneDrive). Follow-ups / deferred: real per-feature lazy loading of the UI (the initial code is split, not deferred); shellcheck for actionlint's `run:` blocks (GPL-3.0; as a development tool it links nothing into Nail, but adding it is the maintainer's decision); the release `tauri build` output is checked in CI only.

*Review fixes (ADR 0130):* the non-Windows `cfg` branches were not linted anywhere (the interop crate's Linux clippy covers only that crate). The new blocking CI job `quality-linux` runs clippy `-D warnings` on every crate that has such a branch, and a script test keeps that list complete. Its first CI run is its verification, because it cannot run on the Windows development machine. `vite build` now fails on any Vite / Rolldown warning (`ui/build/strictBuild.ts`), and cargo builds rely on clippy `-D warnings` for rustc warnings. 22 false `unnecessary_wraps` expectations in the EWS mock and the widget tables' unused imports / dead helper were replaced by code. Clap help texts no longer show rustdoc backticks. Unknown WebSocket frame kinds are ignored with a warning. `prelude.js` is formatted by Prettier. The MCP grant test asserts the checkbox role again.

*Leftovers (first commit of M5d's contract):* the visual screen `main-1024` is deterministic. The message list's virtualizer rounded every row height (TanStack Virtual `measureElement`), while the rows are fractional (111.22 px), so "keep the selected row visible" stopped about 1.5 px short of where Playwright's own scroll put the row, and which of the two won depended on timing (the selected row at y = 760 or 762). The list now measures rows exactly (`exactRowSize` in `ui/src/widgets/MessageList.tsx`); the selected row is fully visible. Baselines regenerated where the list's scroll position changed (`main-1024` and `html`, Comfortable) and the stale High contrast Comfortable baselines (`main`, `menu`, `more`, `html`, `dialog`, captured before the read-state fix of M5c and failing since); `npm run visual` then passed 5 runs in a row without changing any tolerance. The vendored `libsqlite3-sys` stand-in's `#![expect(non_snake_case, non_camel_case_types)]` has a reason, and the CI comment about licences / advisories sits on the `deny` job again. **Q1's gate is met.**

### Wave P1 (polish) — responsive layout, HTML mail, stability

Review findings from the maintainer's first pass over the real app (M5's human gate): controls misalign and do not resize when the app window is resized; HTML mail did not render; mail threads are too cramped (a separate UX proposal, pending the maintainer's approval — **not** part of P1). P1 also takes the open points of the lead's status notes: the M5 cosmetic list and the tests that are flaky under machine load. One wave: contract (the HTML root cause, the responsive standard, the shared helper, slots), four parallel packages WP190–WP193, integration WP194, two reviews, fixes, verify. Arguments: `.claude/workflows/args/p1.json`; contract ADR 0139.

**Automated gate:** every suite green (`npm run check`, `cargo test --workspace`, `npm test`, `npm run e2e` incl. `p1-mail.spec.ts`, `p1-windows.spec.ts` and `p1-views.spec.ts`, `npm run visual` with baselines regenerated only for intended changes); every view, window and dialog passes the responsive standard below with `e2e/support/responsive.ts`; HTML mail renders faithfully (style sheets, inline images, remote images after allowing them) in `nail serve` (local and remote UI) and in the desktop app; the four previously flaky Vitest files and the two visual screens pass 5 runs in a row under parallel load.
**Human gate:** the owner resizes the real app (desktop and `nail serve`) from wide to narrow and opens HTML mail.

#### Scope decisions for P1

- No new features and no protocol changes. Styling stays theme-only (`data-part`, skins on tokens, no inline styles, no class names). Threading is not redesigned in P1.
- Packages fix what the responsive check and their own screenshot review find. The helper finds mechanical faults (overflow, clipping, overlap); the screenshots show the rest (cramped spacing, controls that do not use the space, misaligned columns). Both count.
- Visual baselines are regenerated by the integrator only (packages may run `npm run visual` but do not commit baselines).
- `defaults/theme.kdl` is edited only when a skin cannot do it, and then only in rules of the package's own parts; the integrator regenerates `crates/nail-api/fixtures/default-theme.json`.

#### Root cause: "HTML emails do not render" (contract finding, for WP190)

Reproduced with `nail serve --seed demo` and `--seed demo-multi` (free port, Chromium) and with the desktop app (`.nail-build/desktop-target`, `--seed demo`, WebView2 over CDP). The reader frame itself works everywhere (`srcdoc` through the `nail-reader` Trusted Types policy, `sandbox=""`, sized by `message-view.body`), and the demo corpus renders because it styles only with inline `style=""` attributes. Real-world HTML mail does not:

1. **Style sheets, classes and body attributes are removed (the main cause).** `crates/nail-mime/src/sanitize.rs:75-76` (`CLEAN_CONTENT_TAGS`) drops `<style>` and `<head>` *with their content*. `sanitize.rs:85` (`GENERIC_ATTRIBUTES`) does not keep `class` or `id`. `<body>` and its `bgcolor` / `background` / `style` vanish too, because ammonia keeps only the body's children. Almost every newsletter and every Outlook or Gmail HTML mail styles itself with a `<style>` block and classes, so it arrives as unstyled text. A test newsletter (`<style>` with `.hero` / `.btn` / `.card`, `body bgcolor`) delivered with `imap-deliver` showed as three plain lines ("Big October Sale / Everything 30% off this week. / Shop now"): the review finding "HTML did not render".
   **Fix:** keep `<style>` blocks (from `<head>` and `<body>`), filtered by a CSS sanitizer with the rules of inline styles (`filter_style` / `rewrite_css_urls`: no `url()` except `cid:` / `data:` images and the proxy rewrite, no `expression`, `behavior`, `-moz-binding`, no `@import`, no `@font-face` with remote sources, no `position: fixed`), placed in the frame document's `<head>` (the message is its own document, so its rules cannot reach the app); keep `class` and `id`; carry the body's `bgcolor` / `background` / `style` / `text` / `link` onto a wrapper element; count remote references in style blocks as remote content (the bar's number). `sanitize.rs` tests for every rule.
2. **Inline (`cid:`) images never show.** `sanitize.rs:237` keeps `cid:` references, but nothing maps them to their MIME part. The reader frame also inherits the page's CSP (an `about:srcdoc` document gets its embedder's policy in addition to its own `<meta>` policy), which allows no `cid:`: `crates/nail-server/src/headers.rs:75` (`img-src 'self' data: blob:`), `app/src-tauri/tauri.conf.json:25` (`img-src 'self' data: blob: nail-proxy: …`), and the remote UI's sandbox document `crates/nail-server/src/sandbox.rs:105`. Console: `Loading the image 'cid:bench-photo-1@chem.example' violates the following Content Security Policy directive`. `READER_CSP` in `ui/src/theme/reader.ts:22` lists `cid:` but cannot widen the inherited policy.
   **Fix:** resolve `cid:` in nail-mime when the body is built (`crates/nail-mime/src/lib.rs:347-349` in `parse_message_with`): inline image parts of the allowed types become `data:image/…;base64`, with a size cap per image and per message (larger ones stay attachments and show a placeholder). Every transport then renders them without a CSP change, and `cid:` leaves `READER_CSP`.
3. **The reader's own CSS breaks mail layouts.** `ui/src/theme/reader.ts:66` puts `max-width: 68ch` (`defaults/theme.kdl:1783`) on every top-level element, which squeezes the usual 600 px table layouts. The dark-mode `smart` rule (`reader.ts:81`, `theme.kdl:1785`) makes every background transparent and every colour the theme's text colour, which flattens designed mail.
   **Fix:** apply the reading width only to mail without its own layout (no tables, no style blocks, no fixed widths), and let `smart` keep a designed mail's colours on a light "paper" in dark themes when the mail sets its own background. The theme keeps `invert` / `none` / `smart` as options.
4. **Smaller findings.**
   - Remote images in `--seed demo` show as broken-image icons after "Load once" (`net::ERR_BLOCKED_BY_RESPONSE.NotSameOrigin`: that seed's proxy resolves no names, and its error answer carries CORP `same-origin`). Expected for that seed, but the reader should show blocked or failed images as a neat placeholder with the alt text instead of the browser's broken icon.
   - The message-list preview of HTML-only mail runs blocks together ("Big October SaleEverything 30% off"): `body_text` in `crates/nail-mime/src/lib.rs:345` (mail-parser's HTML-to-text) needs block separators.
   - The reader frame has its own scrollbar inside the scrolling `message-view` (`ui/src/theme/skin.ts:396`, `min-height: max(…, 50vh)`): two nested scroll areas for long mail. WP190 decides how the frame gets its content height without `allow-scripts` / `allow-same-origin` (e.g. the core reports an estimate, or the frame fills the reader and the headers scroll away).
   - In the desktop app Tauri's init script is blocked in the sandboxed frame ("Blocked script execution in 'about:blank'"): the intended effect of `sandbox=""`, harmless console noise.

WP190's Playwright scenarios assert the rendered result *inside the frame* (computed colours and backgrounds of a styled newsletter, an inline image's `naturalWidth > 0`, a remote image after "Load once" in demo-multi, the blocked state) in `nail serve` (local, and the remote UI with `render_url` on the sandbox origin) and in the desktop smoke test.

#### The responsive acceptance standard (every package)

- **Viewport sizes:** widths 1600, 1280, 1024 and 800 px, each at heights 1000 and 700 px (`STANDARD_SIZES`, 8 sizes). Every view (Mail, Calendar, Contacts, Tasks, Settings and each settings section) and every window and dialog is checked at all of them.
- **Windows of the window manager:** also at their min-size (`resizeWindow(page, frame, { width: 1, height: 1 })`) and resized larger (at least 1.5 × their default size, clamped by the viewport), and maximized where the window allows it.
- **Must hold everywhere:**
  - no clipped text (an ellipsis or a line clamp on purpose is fine; a cut-off label or button text is not);
  - no overlapping controls or text within a window;
  - no horizontal page scroll, and the page itself never scrolls vertically: panes, lists and window bodies scroll;
  - nothing sticks out of the viewport sideways;
  - toolbars overflow into "More" instead of wrapping or clipping (M5b's overflow model);
  - form rows wrap below a breakpoint with their labels aligned (equal left edges of a label column: the helper's `aligned` option), and inputs grow with the window;
  - dialogs and windows scroll their body, never the page; the header and the button row stay visible;
  - controls use the space they get (lists, editors and text areas grow with the window; no fixed-width islands in a wide window).
- **How it is checked:** `e2e/support/responsive.ts`. `expectResponsive(page, name, { prepare, scope, ignore, skip, aligned })` sweeps the sizes, runs `prepare` after each resize, asserts that no `page-overflow`, `page-scroll`, `clipped`, `overflowing` (text sticking out of a box that does not clip it; added at the P1 verify, ADR 0147), `offscreen`, `overlap` or `misaligned` issue exists among visible `[data-part]` elements (controls and text leaves for overlaps, a text leaf with its sideways spill; each window and menu is its own layer; 1 px screen-reader text is skipped), and saves `<build dir>/screens/p1/<name>-<w>x<h>.png`. `layoutIssues` checks the current state; `resizeWindow` drags a window's south-east handle. Every `ignore` or `skip` entry in a spec says why. The self-test is `e2e/tests/responsive-helper.spec.ts`. Packages then look at their screenshots and fix what the checks cannot see (spacing, alignment, use of space).
- **Contract baseline:** on the main views (default seed) the checks found only the calendar at 800 px (the Saturday column and its all-day cell outside the viewport, the month header clipped by 8 px). The screenshots show more, e.g. Settings → Accounts: the "Add account" button sits in a grey side panel beside its text instead of under it.

#### Packages

- **WP190 contract:** this section, ADR 0139, the root cause above, `e2e/support/responsive.ts` with its self-test, and the slot `ui/src/theme/skinResponsive.ts` (`RESPONSIVE_SKIN_CSS`, emitted after every feature skin and before the theme's part rules).
- **WP190 (parallel, mail):** the HTML render fix per the root cause (nail-mime sanitizer and `cid:` resolution, `ui/src/theme/reader.ts`, `trustedHtml.ts`, the `nail-server` sandbox route only if needed) with unit tests and `e2e/tests/p1-mail.spec.ts`; then the responsive pass of the mail view: folder pane, list, list-header chips, reader, toolbars, attachments (`ui/src/widgets/`, the mail sections of `ui/src/theme/skin.ts`). No threading redesign.
- **WP191 (parallel, windows and dialogs):** the window manager (`ui/src/layout/`, `features/windows`) and every window and dialog outside mail and PIM: composer, settings page and its cards, security, portability, system, agents, plugins, remote, palette, print, exchange, gmail, scheduling, mcp, rules, customization, sieve, triage, sync, popout. Shared form, button and card rules go into `ui/src/theme/skinResponsive.ts`, feature-specific ones into the feature's skin or parts file. `e2e/tests/p1-windows.spec.ts` sweeps every window with self-checked coverage (the list of the a11y window sweep). Report: window → findings → fixed.
- **WP192 (parallel, views and editors):** the calendar, contacts and tasks views, the nav rail and view host, the layout editor, toolbar customizer, appearance page and theme editor (skins `features/{pim,shell,layout-editor,toolbar-editor,appearance}/skin.ts`; the Appearance rules in `theme/skin.ts` are overridden in `features/appearance/skin.ts`, not edited), with `e2e/tests/p1-views.spec.ts`. Also the M5 cosmetic list: a duplicated theme keeps the source's header comment (`crates/nail-config/src/theme_edit.rs`: rewrite it), the toolbar customizer clips the italic "Separator" label, the theme editor shows its title twice, and "This theme" tags wrap unevenly; plus a one-paragraph recommendation on the accent override in High contrast (left as is).
- **WP193 (parallel, stability):** test files and the harness only: the Vitest files that hit 20 s timeouts under load (layout-editor, pim, rules, security m4c) and the visual screens High contrast · Comfortable `html` / `main-1024` (scroll position), made robust without raising timeouts. The contract's own suite runs on the loaded machine added more files that fail only under load: 20 s timeouts in `palette/palette.test.tsx`, `pim/calendarList.test.tsx`, `pim/a11y.test.tsx` (60 s), `plugins/extensionsA11y.test.tsx`, `security/KeyManager.test.tsx`; "not wrapped in act(...)" from `customization/editors.test.tsx` (MessageList), `palette/palette.test.tsx` (WindowLayer) and `rules/RuleManager.test.tsx`; and `ui/build/strictBuild.test.ts` "fails on Vite's chunk-size warning" (the build resolved: the native reporter's warning apparently reaches the logger after `closeBundle` when the machine is busy — find out and make the check reliable, in the test or in `strictBuild.ts`). Each passes alone. The contract fixed one deterministic case: `toolbar-editor/a11y.test.tsx` read the lazily loaded customizer before it rendered (now waits for it). Proof: 5 runs in a row under parallel load, with timings before and after.
- **WP194 (integration):** merge, ADR numbering, the full suite incl. the three p1 specs and `npm run visual`, final screenshots at 1600×1000 and 1024×700 (mail with an HTML message, calendar, settings, composer, theme editor) in `<build dir>/screens/p1/final/`, memory `p1-status`.

*Status:* contract done (ADR 0139). The root cause of the HTML rendering is written down above: style sheets, classes and body attributes removed by the sanitizer; `cid:` images never resolved and blocked by the inherited CSP; the reader's reading width and `smart` dark mode. The responsive standard is defined, with `e2e/support/responsive.ts` and its self-test (11 cases), and the slot `ui/src/theme/skinResponsive.ts`. No new crates, feature folders or catalogs are needed: every package works in existing folders.

*Status:* packages WP190–WP193 and the integration WP194 done (ADRs 0140 HTML mail, 0141 windows / dialogs / settings, 0142 views + editors, 0143 test stability, 0144 integration). HTML mail keeps its style sheets, classes, body colours and inline images (`cid:` → `data:`); every view, window and dialog passes the responsive standard in `p1-mail.spec.ts`, `p1-windows.spec.ts` and `p1-views.spec.ts`; the flaky Vitest files were fixed at their causes (jsdom style matching, axe, late answers, user-event delays, the strict build check, the visual list scroll). The integration made fixed split-pane sizes shrinkable, let the desktop-only settings cards say so in the browser, gave the diagnostics dialog one button row and kept loaded images at their height attribute. Visual baselines regenerated for the intended changes. Deferred: inline images also listed as attachments (protocol change), moving two `p1-windows` checks into the shared helper, the accent note in High contrast (owner), a larger composer min height, a free/busy column token, a sweep in compact / High contrast. Next: reviews, fixes, verify; the threading UX proposal.

*Status (review fixes):* ADR 0145. Designed mail in dark themes is drawn on the theme's print colours with a light colour scheme (the nested `:has()` rule was invalid CSS, links showed at 2.1:1); high contrast forces its colours on every mail again; inline images reach only the reader (`MessageBody.reader_html`; `sanitized_html` keeps `cid:` for quotes, MCP and plug-ins); CSS declarations with braces or unbalanced quotes are dropped (the `<body style>` rule could start rules of its own); the key list lost its bullets; the theme editor keeps its preview in sight at every width; the Appearance labels stay on one line; the HTML composer fills the window; `p1-views` waits explicitly for the first load.

*Status (verify):* P1 done — ADR 0147. The verify gate found the Settings → Appearance labels cut to "Light t" / "Dark th" at 1024–1150 px (the nowrap label in a shrinking grid column ran under its select): the pair's fields now give the label its own width beside the select and stack when they do not fit. The responsive helper gained the `overflowing` check (text sticking out of a box that does not clip it) and counts a text leaf's sideways spill in overlaps, with self-tests; rerunning `p1-mail`, `p1-windows` and `p1-views` found nothing else. The composer's "Technology" label is regular like "Sign" / "Encrypt", and its To / Cc / Bcc inputs span their row (found in the maintainer's review screenshots). `work-6` merged (test windows in the background, ADR 0146). Next: P2 (conversations).

### Wave P2 (conversations) — threads that breathe

Review finding: mail threads are too cramped. The maintainer approved the proposal "Conversations that breathe" (a published page, not linked here), in this order: the quick win first, then Design A, then Design B (wanted, as an option). Memory: `.claude/memory/p2-threading-decision.md`.

- **Quick win (Design C):** tidy the reader's thread strip — row padding from `$space.row`, 28 px avatars, body-size text, no own scroll (the latest three shown, the rest folded into "N earlier messages"), no grey band; `defaults/theme.kdl` loses its `thread-view.*` max-height / band rules (skin rules on tokens instead). The list shows threads collapsed (`threads="collapsed"` in the default layout) with the message count in the row.
- **Design A (the new default):** one list row per conversation — row 1 participants (at most three names, "me" for the user, unread senders bold) + count pill (hidden for 1) + date, row 2 subject, row 3 "Sender: preview" of the newest message (Compact: two lines, no preview). The reader becomes a card feed: subject header with participants, then the messages as cards **oldest → newest**; the newest unread (else the newest) open, read older ones collapsed to one line with avatar, more than four collapsed in the middle folded into "N older messages"; no indentation (reply structure through quoted-text folding); each open card reuses `message-view` (its own security badges, remote-content banner, actions). Accessibility: `role="feed"` with `article` items (`aria-setsize` / `aria-posinset`), collapsed headers are buttons with `aria-expanded`; keys j / k (next / previous card), Enter / o (toggle), ; / Shift+; (expand / collapse all), n / p (across folds), r / a / f on the focused card — in `defaults/layout.kdl`'s existing key contexts.
- **Design B (opt-in):** `message-list threads="expandable"` — a conversation row expands (chevron, → / ←) into child rows one level deep (sender, preview, date; selected / unread states); the reader stays single-message for a selected child. The virtual list handles variable row counts.
- **Defaults for the open questions (decided):** oldest first; conversations in every folder except Drafts and Outbox; the user's own replies from Sent appear in the conversation, marked `from-me`.
- **Parts:** `message-list.row.participants` (template field `{participants}`, filter `| names 3`), `message-list.row.count`, `message-list.row.expander`, `message-list.child` (+ `.from`, `.preview`, `.date`, `.rail`), `thread-view.card` (replaces `thread-view.item`, alias kept one release; states `expanded`, `unread`, `selected`, `from-me`), `thread-view.card.header` / `.avatar` / `.recipients` / `.actions`, `thread-view.fold`, `thread-view.participants`. Default look in the skins on tokens (`space "row"`, `space "pane"`, `size "avatar"` and their `compact=` variants); new colour pairs into `tests/integration/theme_contrast.rs`.

**Suggested packages** (contract first, as usual; numbering decided by the contract):

1. **Contract / store / core:** `ThreadSummary` participants (with "me" resolved from the identities), message count, newest sender + preview, unread senders; conversations across folders — the user's replies from Sent in the conversation, marked `from_me` (which other folders join is the contract's call); a request for a conversation's messages in order; the list's conversation mode per folder; layout options `threads="collapsed" | "expandable"`; template field / filter; stub parts and catalogs.
2. **Quick win (Design C):** the tidied strip and the collapsed list with count — first, so an improvement can be reviewed early in the wave.
3. **List:** conversation rows (Design A) and the opt-in expandable children (Design B), keyboard, selection model, virtual list with variable rows, Compact.
4. **Reader:** the card feed (Design A): cards reusing `message-view`, folds, per-card security / remote content / actions, keyboard, `role="feed"`, the reader stack's `layout.kdl` migration for user layouts.

Gates as in P1: every suite green, the responsive standard on the new list and reader at every size (also Compact and High contrast), visual baselines regenerated only for the intended changes, a P2 e2e spec (conversation rows, the card feed with folds, own replies from Sent, expandable children), the owner's human gate on the real app.

*Status (contract + quick win):* WP200 done (ADR 0148). The contract settles what a conversation is (the thread's messages in the listed folder plus the user's own from the accounts' Sent folders, `from_me`; drafts never join; without a folder every folder but Drafts, Trash and Junk), `ThreadSummary.participants` with `me` / `unread`, `latest_from`, `latest_message`, `GetConversation` → `Conversation`, `threads="off" | "collapsed" | "expandable"`, the template field `{participants}` with `names(n)` and `if-many`, the part names and the catalogs `conversations.ftl` / `conversation-list.ftl` / `conversation-reader.ftl`. The core answers with a stub (GetThread's messages, no Sent join, no "me") until WP201; the UI mock implements all of it (`addMockConversation`). The quick win shipped: the default list shows conversations with a count pill, the reader's strip shows the newest three messages with "N earlier messages", 28 px avatars, body-size text, no band and no own scroll (skin rules on tokens; `defaults/theme.kdl` lost its `thread-view.*` rules); screenshots in `<build dir>/screens/p2/quickwin/`. Packages: WP201 core (store / core: Sent join, participants, "me", the conversation request, remote narrowing of thread rows), WP202 list (Design A rows, Design B children, list keys, Compact), WP203 reader (card feed, folds, keys, `role="feed"`, the reader stack's migration), WP204 e2e (`p2.spec.ts`, conversation screens, richer demo threads, user docs); WP205 integration. Slots in ADR 0148.

*Status (integration):* WP201–WP204 merged and integrated (WP205, ADR 0153; packages ADRs 0149 core + store v16, 0150 list, 0151 reader, 0152 demo conversations + e2e). The real core serves conversations (Sent join, "me", `single-<id>` drafts, remote narrowing); the default layout lists Design A rows and reads conversations as a card feed; Design B is `threads="expandable"`; strip-era user layouts keep the strip and get a one-time offer. Integration fixes: a row acts on the newest message the user did not write (never the Sent reply), a card shows a subject that differs from the heading, j / k continue from the conversation's row, Design B rows have the list's context menu, reminder toasts moved to the bottom right. `nail serve`'s seeds include the demo conversations (unified inbox 17 rows). Every suite green (cargo, Vitest, `npm run check`, e2e 223, visual: 109 baselines of 12 mail screens updated + 20 new for `conversation` / `conversation-expanded`); review screenshots in `<build dir>/screens/p2/final/`. Next: reviews, fixes, verify, the owner's human gate. Deferred: conversation-wide actions, a `ListThreads` metric in nail-bench, fewer names in very narrow lists, card frames of short HTML mail.

*Status (review fixes):* both reviews' findings fixed (ADR 0154): the open card is as tall as its message (the quote link sits under the text), the fold is a line of its own between cards and keeps the focus in the feed, `Enter` / `o` in the list go to the conversation's open card, the list writes first names and leaves out names before cutting them (the newest and "me" stay), Design B child rows are about 40 px / 32 px with body text, the account chip shows only when the list mixes accounts, send-as identities are not "me", `threads="expanded"` keeps its pre-P2 meaning (one row per message), a narrowed remote `GetConversation` drops hidden copies before collapsing them, and nail-bench measures `thread-page-p95-ms` (33 ms p95 on the standard corpus, budget 50 ms); a focused button keeps its own Enter / Space (bindings never take them). Every suite green (cargo 3,763, Vitest 2,441 twice, e2e 226, `npm run check`); 50 visual baselines updated for the intended changes (first names, cards no longer stretched). Next: verify, the owner's human gate. Deferred: a per-folder thread-activity summary for the conversation list, conversation-wide actions, card frames of short HTML mail.

*Status (verify + merge):* P2 done — the verify passed. The owner's side package (`work-6`: controls fill their column with the responsive helper's `undersized-control` check, ADR 0160; the accent ignored in High contrast, ADR 0161; inline `cid:` images not shown as attachment cards, ADR 0162) is merged, and the merge leftovers are fixed (ADR 0163): a downloaded update stays ready across later checks and the updater's announcements are serialized (the flaky `desktop-m4b` updater test ended on a stale "downloading 100 %"), the UI lets an `UpdateStatusChanged` win over a running status fetch, Design B rows keep their preview line (the spec's layout had dropped it), the event editor's date buttons have a gap and "Change which occurrences?" is framed like "When" / "Repeat", `exchange.spec.ts` pins the core's clock before the mock tenants' reminders, and designed HTML mail on the dark themes' light paper keeps its text off the paper's edge. Next: the owner's human gate on the real app (list rows, card feed, `threads="expandable"`, the P1 resize checks), then the release checklist.

**Owner decisions:** the accent override is ignored in High contrast, with a note under Settings → Appearance (ADR 0161); wide HTML mail keeps its horizontal scrollbar — no fit-to-width scaling.

### Wave P3 (conversation actions, conversation speed, card height)

Owner decision: actions on a conversation row behave like Gmail — today they act on the newest message only (ADRs 0150, 0153). The wave also takes the two P2 follow-ups: `ListThreads` costs 33 ms p95 per page on the standard corpus (every page groups the whole folder; ADR 0154 deferred a per-folder thread-activity table), and HTML cards in the conversation feed keep a 40vh minimum because the sandboxed frame cannot report its height. Contract ADR 0164; memory `.claude/memory/p3-contract.md`.

#### Scope decisions for P3

- **Gmail-like semantics** (`nail_api::mail_actions::MailAction::reach`): Archive / Move / Snooze / Junk act on the conversation's messages in the listed folder (unified inbox: per account, every member folder); Delete moves every message the row counts to Trash, the user's replies in Sent included (never drafts) — since the review fixes (ADR 0170) the whole thread in the account like Gmail (archived copies too, never Junk), and never deletes for good; Mark read / unread and tags (Gmail labels, Exchange categories) act on every message of the conversation; Flag flags the newest message the user did not write (Gmail's star), Unflag clears every flag; Delete permanently only from Trash / Junk, with a confirmation that shows the message count. A conversation with new mail comes back to the Inbox (unchanged).
- **Scope in the UI:** the reader's toolbar, the row, its menu and the list / reader keys act on the open conversation; a card's own actions act on that message.
- **One batch, one undo:** every action goes through the operation queue as one batch with its inverses (schema v17 `mail_batches`); undo restores each message to where it was; the toast's Undo and `z`.
- **Agents and plug-ins** get the same conversation targets (`conversations` in `update_messages` / `delete_messages` and `nail.mail.update` / `delete`); the confirmation shows the message count; destructive kinds always ask.
- **Remote sessions** act on the conversation as their grant shows it: messages outside the grant are never touched, and the request is not refused for them (refusing would reveal hidden messages; ADR 0164).
- **Speed:** `thread_activity` (schema v17, maintained from v18) makes a page of conversations an index range; budget `thread-page-p95-ms` ≤ 10 ms.
- **Card height:** local frames get `sandbox="allow-same-origin"` without scripts and the reader measures them; remote frames get one hash-pinned script on the sandbox origin (opaque origin) that posts the height. No mail script runs anywhere (security argument in ADR 0164). Wide mail keeps its horizontal scrollbar.
- No new crates. New catalogs `core-mail-actions.ftl` (contract ids) and `mail-actions.ftl` (UI); new UI slot `features/mail-actions/`.

#### Packages of P3

- **Contract (done):** ADR 0164, `nail_api::mail_actions` (`MessageTarget`, `ConversationRef`, `MailAction`, `ConversationReach`, `MailActionKind`, `MailActionIssue`, `MailActionResult`, `MailTargetResolution`, `MailBatchId`), `ApplyMailAction` / `ResolveMailTargets` / `UndoMailAction`, MCP `conversations` arguments, frame-height constants, schema v17 (`thread_activity` with backfill, `mail_batches`, `mail_batch_ops`), the core stub (forwarding, no undo), the full mock (`ui/src/api/mockMailActions.ts`), `ui/src/theme/frameHeight.ts`, catalogs and slots.
- **WP-actions-core (parallel):** the real `ApplyMailAction` (every stored copy, one batch, undo, actors), engine batching (IMAP UID sets, Gmail batchModify / threads, Graph `$batch`, EWS multi-item), MCP / plug-in conversation targets with counts in confirmations, remote undo of own batches; `crates/nail-core/tests/mail_actions.rs`.
- **WP-perf (parallel):** schema v18 keeps `thread_activity` current (triggers recommended, property test against the backfill), `ListThreads` on the table, nail-bench, `thread-page-p95-ms` ≤ 10.
- **WP-actions-ui (parallel):** conversation targets from the toolbar, row, menus and keys; card actions on their message; the undo toast and `mail.undo`; the Delete permanently confirmation with the count; `e2e/tests/p3-actions.spec.ts`; user docs.
- **WP-card-height (parallel):** measured local frames, the sandbox route's hashed height script with the `parent` check, no 40vh / 50vh minimums, `e2e/tests/p3-card-height.spec.ts` (local, remote UI, desktop).
- **Integration:** merge, renumber ADRs / migrations, the full suite incl. the p3 specs and `npm run visual` (baselines only for intended changes), review screenshots mixing Frost (light) with Graphite / Nocturne (dark), memory `p3-status`.

Gates as in P2: every suite green, the responsive standard on changed screens, the perf budget met on the standard corpus, the owner's human gate on the real app (conversation actions with undo in the unified inbox, long HTML mail in the card feed).

*Status (contract):* done (ADR 0164). The protocol, schema v17 (thread-activity table with backfill and `EXPLAIN`-checked page query; mail batches), the core stub (conversation targets resolved per reach, forwarded per message, no undo; remote sessions within the grant), MCP `conversations` (refused until WP-actions-core), the mock core with undo, `frameHeight.ts`, catalogs, the `mail-actions` slot. Next: the four packages in parallel.

*Status (integration):* done (ADR 0169; packages ADRs 0165 actions core, 0166 thread-activity speed, 0167 actions UI, 0168 card height). Every conversation action is one `ApplyMailAction` batch over every stored copy with one undo per actor (toast, `z`), batched on the wire (IMAP UID sets per folder, Gmail `batchModify`, Graph `$batch`, EWS multi-item); MCP and plug-ins take `conversations` (SDK `PluginMailTargets`); the Gmail labels and Exchange categories windows act on the conversation too; schema v18 keeps `thread_activity` current by triggers (no v19), `thread-page-p95-ms` budget 10; HTML mail frames are as tall as their mail (local measured, remote hash-pinned script). A card's menu shows no keys for conversation-wide actions. `thread-page-p95-ms` 8.2 ms on the standard corpus. Deferred: Gmail `threads.modify` / batched `messages.trash`, narrowed remote Sent grants page at P2 speed, the composer preview frame keeps a fixed height; unified lists order a conversation answered from another account by the receiving account's activity. Next: reviews, verify, the owner's human gate.

*Status (review fixes):* done (ADR 0170). Delete (`trash`) never deletes for good (messages already in Trash stay; remote sessions need `permanent-delete` for the older `DeleteMessages` on Trash mail, MCP refuses it without `permanent`); Delete reaches Gmail's whole thread in the account (new reach `thread`: archived copies too, never Drafts / Junk); moving a conversation from Trash to the Inbox puts the user's replies back into Sent; Gmail Trash → Sent is an untrash (undo of Delete); waiting operations follow EWS's new item ids; "Delete permanently?" deletes exactly the counted messages; undo history kept per actor; MCP confirmations count only conversations within the grant; label / category windows show mixed states over the conversation or picked rows; tag toasts say added / removed / changed with label / category / tag. Next: verify, the owner's human gate.

### Wave Q2 (SSOT / ODR / DRY)

Owner rule, mandatory for existing and new code and for every source review: single source of truth, one definition rule, don't repeat yourself (CLAUDE.md non-negotiable rules; memory `ssot-odr-dry`). Like Q1 (ADR 0123) this is a quality wave: behaviour does not change and every suite stays green. Contract ADR 0171.

**Automated gate:** `node scripts/check-duplicates.mjs --strict` reports 0 findings, the baselines in `scripts/duplicates/` are deleted (the check is blocking at 0 in `npm run check`, the hooks and CI), and every other suite stays green (`npm run check`, `cargo test --workspace`, `npm test`, the script tests, `npm run e2e:only`).

#### Scope decisions for Q2

- **The rule:** every fact (type, constant, id, limit, size, string, rule, mapping, schema) has one source and one definition; other places derive it (generated code, imports, shared tokens, shared helpers). Rust ↔ TypeScript facts are generated (`npm run gen:api`, constants through `crates/nail-api/src/ts_constants.rs`) or pinned by an equality test, never mirrored by hand. No copy-pasted logic: the second copy becomes a shared function, component or test helper.
- **The check:** jscpd 5 (MIT; ≥ 50 tokens and ≥ 5 lines, its defaults, calibrated on the repository) over Rust, TypeScript, JavaScript and the CSS-in-TS, plus the SSOT checks jscpd cannot see: mirror comments, the curated mirror inventory (`scripts/duplicates/mirrors.json`), Rust ↔ TypeScript constants and string lists, constants defined twice, one English text under several Fluent ids, colours and lengths in CSS-in-TS, repeated magic numbers. Ignored: generated code, vendored bindings, fixtures, golden files, snapshots, corpora, visual baselines (ADR 0171 gives each reason).
- **Ratchet:** during the wave the findings recorded at the contract are reported and new ones fail (`npm run check`, pre-commit and post-edit hooks); packages never edit the baselines; the integrator deletes them at 0. A finding that is no violation goes into `scripts/duplicates/allow.json` with its reason (reviewed like any change).
- **Slots:** `crates/nail-util` (shared helpers without dependencies; the civil-date / Unix-time / RFC 3339 helpers are implemented by the contract, because eleven files of both Rust packages copied them), `crates/nail-net` (empty: the shared transport and HTTP plumbing of the protocol clients and mock servers), `locales/*/common.ftl` (generic labels, `common-*`), `crates/nail-api/src/ts_constants.rs` + the generated `constants.ts`.

#### Packages of Q2

- **Contract (done):** ADR 0171, the check (`scripts/check-duplicates.mjs`, `scripts/lib/duplicates/`, a step of `npm run check` and of the hooks), baselines, the ownership rules (`scripts/lib/duplicates/owners.mjs`), the slots above, the generated constants with their first two users.
- **WP-rust-core (parallel):** crates nail-api, nail-core, nail-store, nail-config, nail-mcp, nail-server, nail-cli, nail-search, nail-rules, nail-triage, nail-sieve, nail-compose, nail-mime, nail-vault, nail-remote-auth, nail-proxy, nail-plugins, nail-portability, nail-bench, nail-util and the core Fluent catalogs: 584 findings.
- **WP-rust-engines (parallel):** nail-proto-*, nail-exchange, nail-dav, nail-ical, nail-itip, nail-auth, nail-discovery, nail-pgp, nail-smime, nail-pkcs11, nail-mapi, nail-testkit, nail-testkit-net, nail-net, app/src-tauri, and the clones shared by core and engine crates: 404 findings.
- **WP-ui (parallel):** `ui/` (not generated code), `defaults/`, the UI's Fluent catalogs (with `common.ftl`): 783 findings (444 of them Fluent texts).
- **WP-mirrors-tooling (parallel):** every Rust ↔ TypeScript mirror (its TypeScript side, the generator / ts-rs export / shared JSON in nail-api), `packages/`, `examples/`, `e2e/`, `scripts/`, root configs, the flaky desktop `beforeAll` timeout of `p3-card-height.spec.ts`: 305 findings.
- **Integration:** merge, renumber ADRs, `--strict` at 0, delete the baselines, the full suite, memory `q2-status`.

A package's work list: `node scripts/check-duplicates.mjs --owner WP-… --list`; its gate: `--strict --owner WP-…` at 0.

*Status (contract):* done (ADR 0171). Baseline: 1818 files, 659,632 lines, 13,576 duplicated lines (2.1 %); 2,076 findings — 1,235 clones, 10 CSS-in-TS clones, 30 mirror comments, 5 inventory mirrors, 22 Rust ↔ TypeScript string lists, 122 Rust ↔ TypeScript constants, 84 constants defined twice, 457 repeated Fluent texts, 10 colour literals and 32 lengths in CSS-in-TS, 69 repeated magic numbers. Per package: WP-rust-core 584, WP-rust-engines 404, WP-ui 783, WP-mirrors-tooling 305 (ADR 0171 has the tables and the largest clusters). Next: the four packages in parallel.

*Status (integration):* done (ADR 0176; packages ADRs 0172 rust-core 584 → 0, 0173 rust-engines 404 → 0, 0174 UI 783 → 0, 0175 mirrors / tooling 305 → 0). `--strict` reports 0 findings; the baselines are deleted and the check blocks (`npm run check` `--strict`, hooks `--files`); 98 reasoned exceptions in `allow.json`. New shared homes: `nail-util` modules, `nail-net`, `nail_api::{testing, hosts, ts_constants, ts_vectors}`, the `testing` features, `locales/en/common.ftl`, `ui/src/api/contract.ts`, `ui/src/theme/declarations.ts`, `ui/src/test/*`, `e2e/support/*`, `scripts/lib/{args,program,cargo}.mjs`, `nail-plugin build`. Follow-ups: composer / merge-dialog debounces onto `state/debounce`, nail-dav's content-line layer vs nail-ical's, fixture instants out of `nail-util`, itip / crypto texts into `common.ftl` once their harnesses load it, a decision whether `defaults/layout.kdl` alone gives the composer's `instances`. `npm run visual`: 240 screens unchanged, the 10 `calendar-year` screens differ as on the pre-Q2 `main` (demo DAV events relative to the real date, status-bar count) — pin the demo's today for seeded runs and refresh those baselines. Next: reviews, verify.

*Status (review fixes):* done (ADR 0177). The check now sees what the reviews found: `generated-list` (a hand copy of a generated contract list), `ts-list` (one TS list defined twice), multi-line `const-value`, the UI's mock core as contract code; still 0 findings. About 60 contract enums the UI listed by hand are generated `<ENUM>_VALUES` (plus the mock core's limits, Gmail's system labels and category labels, `ALL_ACCOUNTS`, `MIN_PASSWORD_CHARS`, the search limits now in `nail_api::search`); Gmail label checks, the auth badge summary, `isExchangeOnlineHost` and the WCAG colour math are pinned by vectors. One home each: provider domains (`nail_api::hosts`; Thunderbird import no longer takes `notgmail.com` for Google), Unix time / RFC 3339 (`nail_util::time`), WCAG colours (`nail_util::color`, `theme/contrast.ts`), snapshots (`nail_util::snapshot`), the skins' token map `theme/tokens.ts` and `VISUALLY_HIDDEN` (dead colour fallbacks dropped: the theme is the only source), `escapeHtml`, Vitest `must` / `mailEnv`, e2e `windowById` / `closeWindow` / `screenshotFile`. SMTP honours `TlsTrust::WebPkiRoots`. Next: verify.

*Status (merge + verify):* the fixes from the maintainer's review (`work-6`, ADRs 0180–0184) and the connection log / resilient IMAP sync (`work-7`, ADRs 0190, 0191) are merged onto Q2 and made to follow its rules (ADR 0185): the taps sit on `nail-net` (one logged HTTP path in `ApiClient` / `send_logged`), generated enum lists, `common.ftl`, shared skins and test helpers; `check-duplicates --strict` = 0. Leftovers fixed: `NAIL_DEMO_NOW` pins demo-multi's calendar dates and demo clock (visual suite at `MAIN_TIME`; the 10 `calendar-year` baselines refreshed once, two runs identical); every desktop e2e launch has its own WebView2 folder; installer smoke beside an installation (`installer-payload-smoke.ps1`, ADR 0186). Verify on the merged tree: `npm run check`, `cargo test --workspace`, `npm test`, `npm run e2e` (incl. desktop) and `npm run visual` green. Next: the owner's human gate on the installer of this tree.

### Wave R1 (rules on demand, live search)

Maintainer feedback of 2026-11-20: rules can only be run by hand on their default messages (Run now in the rules editor); the maintainer wants to run a rule, or the selected rules, on a message selection or a folder — from the message list, the folder tree and the rules window itself, so a rule just written can be applied at once — and agents cannot run rules. The search field's parse error pushes the content down; search should run while typing; switching the rules editor from Editor to Text and back shows a red error. Contract ADR 0219.

#### Scope decisions for R1

- **Several rules, one request:** `RunRules { rule_ids, message_ids, folder_id }` → `RulesRan { runs }`. The rules run in file order (duplicates once), each as its own manual `RuleRun` that undoes on its own; `stop` ends only its own rule; every id is checked before anything runs. Target as for `RunRule`: the named messages, else the folder, else each rule's own messages.
- **Agents:** MCP write tool `run_rules` (rules by id or exact name; `rules` + `organize` scopes, all accounts). The rules' strongest action decides the confirmation policy (`permanent-delete` > `send` > `trash` > `organize`) and every kind of action they take needs its own scopes.
- **Rules window (WR1):** a run-target control next to Run now — the rule's own messages, the selected messages, the selected folder — and running the rules selected in the list; the undo of a run of several rules undoes each run. Functional and minimal in layout: the design review of the rules window runs separately and its redesign (including the misplaced dry-run list) is a later wave.
- **Menus (WR1):** a "Run rule" entry in the message-list row menu and the folder-tree folder menu that lists the saved rules (and "all manual rules"), running on the selection / the folder.
- **Live search (WR2):** the search field searches after `LIVE_SEARCH_PAUSE_MS` (400 ms, `ui/src/state/debounce.ts` `useDebouncedAction`), Enter at once; an invalid query does not search. The parse error becomes a compact indicator in the field whose explanation is an overlay (hover / focus) that never moves the content below it.
- No new crates. New slot `ui/src/features/search/` with `locales/*/search.ftl`; WR1 keeps `ui/src/features/rules/` and `rules.ftl`.

#### Packages of R1

- **Contract (done):** ADR 0219, `RunRules` / `RulesRan` (core: `run_rules_now`, `RunRule` through it; remote grant checks; remote-auth scope), MCP `run_rules` (`RunRulesArgs`, `MAX_RUN_RULES`, `rule_action_kind`, `run_rules_kind`, `confirmation-summary-run-rules`), TS regenerated, mock core `RunRules`, `features/rules/api.ts` `runRules` / `runRule` with `RuleRunTarget`, `LIVE_SEARCH_PAUSE_MS` + `useDebouncedAction`, the `search` slot, user docs of the MCP tool.
- **WR1 — rules on demand (parallel):** `ui/src/features/rules/` (the run-target control and running the selected rules in `RuleEditor` / `RuleManager`; the Editor / Text switch bug: reproduce in a test first, then fix), the "Run rule" submenu in `context:message-list.row` and `context:folder-tree.folder` (`defaults/layout.kdl` menus plus the rules feature's actions; a submenu that lists the rules may need a dynamic menu source in `features/menus/` — keep it inside the rules slot where possible), `locales/en/rules.ftl`, `userDocs/en/rules.md`, `e2e/tests/r1-rules-on-demand.spec.ts`.
- **WR2 — live search (parallel):** `ui/src/widgets/SearchBar.tsx` and its skin, the search parts of `ui/src/state/uiStore.ts` / `queries.ts`, `ui/src/features/search/`, `locales/en/search.ftl` (moving the field's texts there is allowed), `userDocs/en/search.md`, `e2e/tests/r1-live-search.spec.ts` (typing searches after the pause, Enter at once, an invalid query keeps the list and shows the indicator without moving it).
- **Integration:** rebase, renumber ADRs, the full suite incl. the r1 specs and `npm run visual` (baselines only for intended changes).

Gates as in P3: every suite green, the responsive standard on changed screens, the maintainer's human gate on the real app (a fresh rule applied to a selection from the rules window and from the list menu, live search while typing, an invalid query).

*Status (contract):* done (ADR 0219). `RunRules` in the core (file order, one undoable run per rule, ids checked first), remote and MCP (`run_rules`, policy by the strongest action), TS and mock, `runRules` / `RuleRunTarget` in the rules slot, the live-search pause and `useDebouncedAction`, the `search` slot and catalogs. Next: WR1 and WR2 in parallel.

*Status (integration):* done (ADRs 0220, 0221). WR1: the run panel under the rule list (the edited rule or the rules checked in the list, on their own mail / the open folder / the selected messages; outcome line; Undo of every run of a click), "Run rule" in the row and folder menus (the open menu replaced in place by the saved rules; toast with Undo), the Editor / Text switch of a new rule fixed (core `render_rule` writes no `id=""`; unedited text is not re-read). WR2: live search (commit on the settled pause or Enter, `CheckQuery` first, stale checks dropped, previous results kept while loading). Both show mistakes with one shared compact indicator, `widgets/ProblemIndicator.tsx` (toggle mode in the rules window, follow mode in the search field). Deferred: the rules window redesign including the misplaced Test rule (dry run) results, and visible labels for the two checkboxes per rule row; a hover submenu for "Run rule" (needs a dynamic menu source in `features/menus`); rule names starting with `@` read as Fluent ids in that menu; the query hints still push the content down; changing folder keeps the typed search text without re-running it. Next: the maintainer's human gate.

*Status (review fixes):* done. Agents: `run_rules` refuses rules that send without named `message_ids` (each send counts against `sends_per_hour`) and, for a grant with excluded folders, a run without a target. Rules window: the run panel moved under the editor's Save / Test buttons and saves unsaved or new rules first ("Save and run"); "the open folder" is unavailable while the list shows a search or smart folder; the rule list became a grid with "Run" / "Rule" / "On" column names; Escape on a problem's details no longer closes the window; the "saved" notice no longer moves the editor. One shared toast widget (`widgets/Toast.tsx`, one toast at a time) and one target-expansion helper (`expandTargets`). Search: the mistake is announced in a live region, the long query wraps, the explanation can be hovered, and only the last focused search field commits. Still deferred: the rules window redesign (including the Test rule results), the hover submenu, `@` rule names, the hints pushing content down.

### Wave R2 (rules dialog redesign, shared pickers)

Maintainer feedback of 2026-11-20 after wave R1: the design review of the rules window (must / should / could) is
wanted in full; when the rules window is opened from a mail, condition fields should offer that mail's values; every
field that names a folder, account, tag, address / contact, mailing list or header name gets a browse / search /
select picker (folders as a searchable tree, free text stays allowed), everywhere such fields exist; plus the R1
leftovers. Contract ADR 0222.

#### Scope decisions for R2

- **Rules window (design review, all items):** a fixed footer with the shared problem badge (hover / focus lists
  the problems; `aria-invalid` on the field, `aria-describedby` on Save), "Saved" that fades, Delete… (confirmed) on
  the left, "Run on" (selected messages, current folder — the default when opened from a mail —, where the rule
  applies) with Run, Test and Save on the right; "Save and run" for unsaved rules; a confirmation with the preview
  count for destructive actions; unsaved-changes prompt on close / Escape / switching rules. A lower panel with the
  tabs Preview / Recent runs (N) next to the form (Test switches to Preview; rows with actions and their values,
  why it matched, click opens the message, "Apply to these N"); Recent runs with time and target, a hover text why
  an older run cannot be undone. The rule name as a heading field with On / Off, Editor / Text as a segmented
  radiogroup; a compact WHEN / WHERE / IF / THEN form; "+ Add condition" as a menu button; a window that follows the
  screen (stacked below about 760 px); empty state with "Create rule from message" and starter rules; list filter;
  drag handle and Alt+Up / Down; syntax highlighting and line numbers in the Text view; one look in Settings and in
  the window; the Exchange badges as a compact ⓘ count with the reasons in hover / focus text.
- **Core (contract):** `RuleFromText { draft }` keeps an unfinished rule (empty name / values are problems, not
  parse errors); `RuleRun.target` (`scope` | `messages` | `folder`, schema v21); `DeleteRule` deletes the rule's
  runs; `GetMessageFacts` (a message's values for conditions); `SuggestValues` (tags, mailing lists, header names
  for pickers).
- **Pickers:** one generic `Picker` (`ui/src/widgets/pickers/`) with a source per kind, not one component per kind.
- **Values from the mail:** the rules store's `origin` names the message the window was opened from; the editor
  places `ValuesFromMessage` beside condition values.
- **R1 leftovers:** "Run rule" as a hover submenu through a dynamic menu source (`features/menus/sources.ts`), rule
  names starting with `@` shown as written, the search hints as an overlay (closed by a click outside and Escape),
  a folder change re-runs the typed search, the mock's `RunRules` answers finished runs like the core.
- No new crates. New slots: `ui/src/widgets/pickers/` (texts `pickers.ftl`), `ui/src/features/rules/fromMessage/`
  (texts `rules-from-message.ftl`), `ui/src/features/menus/sources.ts`, `ui/src/api/mockValues.ts`,
  `crates/nail-core/src/values.rs`.

#### Packages of R2

- **Contract (done):** ADR 0222, the core changes above with tests (nail-config draft read, store v21 and
  `delete_rule_runs` / `suggest_tags` / `recent_blob_hashes`, core `values.rs`, remote scopes), TS regenerated, the
  mock core, the picker / values-from-mail / menu-source interfaces as stubs, the theme regions `rules.header*`,
  `rules.segmented*`, `rules.form*`, `rules.lower*`, `rules.footer*`, `rules.empty`, `picker`, `picker.input`.
- **WR3 — rules dialog redesign (parallel):** `ui/src/features/rules/` except `fromMessage/` and the mock's
  `RunRules`, the badges in `ui/src/features/exchange/Rules.tsx`, the rules window in `defaults/layout.kdl`, theme
  parts `rules.*`, `locales/en/rules.ftl`, `userDocs/en/rules.md`, e2e rules scenarios. Places the shared `Picker`
  and `ValuesFromMessage` in the condition and action rows.
- **WR4 — shared pickers (parallel):** `ui/src/widgets/pickers/` (list, folder tree, keyboard model, sources),
  `ui/src/api/mockValues.ts`, the pickers in the virtual folder editor, the search field's helpers and Settings,
  `locales/en/pickers.ftl`, theme parts `picker.*`, e2e picker scenarios.
- **WR5 — values from the selected mail (parallel):** `ui/src/features/rules/fromMessage/` (`valuesForCondition`,
  `ValuesFromMessage`, the mock's facts), `crates/nail-core/src/values.rs` if the facts need more, the context-menu
  entry points that open the rules window from a mail (setting `origin`), `locales/en/rules-from-message.ftl`, its e2e
  scenario.
- **WR6 — R1 leftovers (parallel):** `ui/src/features/menus/` (hover submenu of a source, `literalMenuLabel`),
  "Run rule" on a source (`features/rules/runMenu.ts` and its registration), the search hints overlay and the
  folder-change re-run (`widgets/SearchBar.tsx`, `features/search/`, the search state), `RunRules` in
  `features/rules/mock.ts`.
- **Integration:** rebase, renumber ADRs, regenerate the layout / theme snapshots once, the full suite incl. the r2
  specs and `npm run visual` (baselines only for intended changes).

Gates as in R1: every suite green, the responsive standard on the rules window (1024×700 and 1600×1000, stacked
below about 760 px), the maintainer's human gate on the real app (a new rule from a mail with values from it, the
pickers in the rules editor and the virtual folder editor, Run rule as a submenu, the search hints overlay).

*Status (contract):* done (ADR 0222). Core: draft reads, run targets (schema v21), runs deleted with their rule,
`GetMessageFacts`, `SuggestValues`; TS regenerated; mock core; stubs for `Picker`, `ValuesFromMessage` /
`valuesForCondition`, menu sources; theme regions. Next: WR3–WR6 in parallel.

*Status (integration):* done (ADRs 0223–0226). Rules window (0223): header with name, On and the shared
`Segmented`; WHEN / WHERE / IF / THEN form with "+ Add" menu buttons; Preview / Recent runs; a footer always in view
with the one problem badge, Run on, Run / Test / Save and the status; questions inside the window (delete,
destructive runs with the count, unsaved changes on switch / close / Escape); highlighted Text view with line
numbers; list filter, drag handle and Alt+Up / Down; empty state with templates; Exchange ⓘ badges; 1100×760,
stacked below 760 px. Pickers (0224): one `Picker` (folder tree, accounts, tags, addresses, mailing lists, header
names) in the rules editor, the virtual account editor, sync policies, notification overrides, reply-to and the
vacation sender, and the search field's values after `from:` / `folder:` / …. Values from the mail (0225) beside
every condition and the move / copy / tag / untag actions, "Add to rule…" in the message menus. Menus and search
(0226): "Run rule" and "Add to rule…" as hover submenus from menu sources, `@` names shown as written, the hints
as a floating combobox popup, a folder change searches the typed text there, the mock's finished runs. Shared in the
integration: `PickerField` (one labelled picker), `PimMenu` `showLabel`, `cachedFolder`, `foldersQueryOptions`,
`searchValueText`, `e2e/support/rules.ts`. Deferred: `MessageFacts` headers (values of other headers), browsing
addresses with an empty prefix, the reader card menu (`context:thread-view.message`)
without the rules entries (its actions name the card, the rules entries the selection), a Playwright drag
scenario for the rule list, "Run selected rules" in the list menu, marking the searched folder in the folder tree,
converting the remaining account / folder dropdowns in Settings to pickers. Next: the maintainer's human gate.

*Status (review fixes):* done. A popped-out rules window gets the mail and rule from the main page's menus (a
refreshing pop-out preparer; `PopOutWindow` on an open pop-out replaces its context); `TestRule.message_ids`, so
the preview and the count before a destructive run test exactly what the run acts on; the mail's folder picked in
its own account; `MessageFacts.tags`; one mock source for header names and `List-Id`; Exchange's tag views quote
through `searchValueText`; questions give the focus back and keep Tab inside; the highlighted picker option and
search hint visible in forced colours; the picker popup fixed at its field (never clipped by a scrolling form; its
room from the theme's `max-height`); the search values as options of the search combobox's listbox; the rules
footer sticky in Settings; a row hides its labels only under a row of the same kind; one `folderIcon`; finished
runs only deleted with their rule. Deferred (low): draft `RuleFromText` reporting an empty tag / recipient /
folder twice; "Values from this mail" placed directly after the value field.

### Wave R3 (rules window decisions, pickers everywhere, Paper theme)

Maintainer decisions of 2026-11-21 after trying the 0.8.7 build fully (including the R2 "Scope decisions"):
one combined Exchange badge per rule row; the "Values from this mail" button right after the condition's text
field; multi-select in the rule list with Run running the selected rules; every remaining plain folder / account /
address field switched to the shared picker; the address picker lists the most-used addresses while empty; a new
built-in light theme, Paper. 0.8.7 is not published: the next release,
0.8.8, contains R1–R3. Contract ADR 0227.

#### Scope decisions for R3

- **Exchange badge:** one ⓘ per rule row with the total count; hover / focus lists every account's reason.
- **Values from this mail:** in the condition row after the text field, before the case checkbox.
- **Multi-select:** the rule list is a multi-select listbox (`aria-multiselectable`; Click, Ctrl+click,
  Shift+click, Shift+Up / Down, Ctrl+A while the list has focus); the editor shows the focused rule. Run sends one
  `RunRules` with the selected ids on the Run on target (file order, one run and undo per rule), labelled with the
  count; a destructive run asks with the total preview count. Test previews each selected rule on its own (one
  `TestRule` each), grouped by rule in file order, without simulating them one after another (said in the
  Preview); Save, Delete and Text act on the shown rule.
- **Pickers everywhere:** junk settings, search index, Sieve, the vacation account, MCP grants, import / export
  folders and "Also my addresses" (a multi-address mode: chips plus the input) use `Picker` / `PickerField`; free
  text stays where it was allowed.
- **Most-used addresses (core, contract):** `SuggestAddresses` with an empty prefix answers the most-used
  correspondents (`Store::most_used_recipients`: collected addresses by use and recency, the user's own addresses
  left out, contact names for contacts); the mock does the same. The address picker asks on open.
- **Paper theme:** `defaults/themes/paper.kdl` (light), registered in `nail-config` `themes.rs`; Nail's
  existing token names only (no new tokens for one theme); contrast tests and visual baselines.
- **Release:** the release notes' 0.8.7 section is now "Nail 0.8.8"; `CHANGELOG.md` keeps the entries under
  `[Unreleased]`; the integrator adds the R3 items to both.
- No new crates and no new slots: each package works in folders it already owns.

#### Packages of R3

- **Contract (done):** ADR 0227; `Store::most_used_recipients` (with `usage_score` / `CANDIDATE_ROWS` shared with
  `suggest_recipients`), the empty-prefix branch of `SuggestAddresses` in `nail-core` `composer.rs`, the API doc,
  TS regenerated, the mock's `suggest`; tests in `nail-store`, `nail-core` `m1b` and the composer mock; the release
  notes and changelog prepared for 0.8.8.
- **WR7 — rules list and condition row (parallel):** `ui/src/features/rules/` (multi-select, Run / Test with
  several rules, the values button's place), the combined badge in `ui/src/features/exchange/Rules.tsx`,
  `locales/en/rules.ftl` (and `exchange.ftl` for the badge text), `userDocs/en/rules.md`, e2e rules scenarios.
- **WR8 — pickers everywhere (parallel):** `ui/src/widgets/pickers/` (the address source asking on open with an
  empty text, multi-address mode) and the fields in junk settings, search index, Sieve, vacation, MCP grants,
  import / export and "Also my addresses", `locales/en/pickers.ftl` plus the texts of those features, the
  userDocs pages of those settings, e2e picker scenarios.
- **WR9 — Paper theme (parallel):** `defaults/themes/paper.kdl`, its registration (`themes.rs`, `gen:api`, the UI's
  built-in theme tests), contrast and visual tests and baselines, `userDocs/en/theme-reference.md`,
  `userDocs/en/themes.md` / `appearance.md`.
- **Integration:** rebase, renumber ADRs, regenerate the layout / theme snapshots once, the R3 items in the release
  notes (0.8.8) and `CHANGELOG.md` (`[Unreleased]`), the full suite incl. `npm run visual`.

Gates: every suite green; the rule list's keyboard model and `aria-multiselectable` in the accessibility scenario;
Paper passes the built-in themes' contrast tests; the maintainer's human gate on the real app (multi-select and
Run, the combined badge, the values button's place, the new pickers with the most-used addresses, Paper), then
0.8.8.

*Status (contract):* done (ADR 0227). Core: `SuggestAddresses` with an empty prefix lists the most-used
correspondents (`Store::most_used_recipients`); API doc and TS regenerated; mock. Release notes renamed to 0.8.8,
changelog entries back under `[Unreleased]`. Next: WR7–WR9 in parallel.

*Status (integration):* done (ADRs 0228 pickers, 0229 rule list). WR7: the rule list is a multi-select listbox
(`widgets/listSelection.ts`, shared with the contact list); Run runs the selected rules in file order with one Undo,
Test previews each rule grouped by rule; Run on stays in the rules store; one Exchange badge per rule (summed
reasons, each account's line on hover / focus and as the row's description); "Values from this mail" right after
the value. Row controls are pointer-only (an option may hold no focusable control): Alt+Up / Down reorders, the
editor's On switch switches. WR8: the shared picker's multi-value mode (chips), `strict` and `accounts`; junk,
server rules, vacation, Also my addresses, search index, MCP grants, export / import target, key lookup and
automatic replies use it; an empty address picker lists the most-used addresses. WR9: a new built-in light theme,
Paper. Deferred: plug-in folder-picker nodes, Gmail's parent label, the Exchange shared-mailbox
address and room lists, the composer's From and the scheduling attendee field stay as they are; a hidden folder of
an MCP account that is no longer granted shows its id as the chip; the README media still show five themes and
the old rule list (`npm run readme:media` with review). Next: the maintainer's human gate on the 0.8.8 installer,
then release.

*Status (review fixes):* done. The vacation reply's "Reply from" and "Also my addresses" offer only the account's
own addresses (`ownAddresses`, never the most-used correspondents); `NullablePickerField` / `AccountChoiceField`
replace the hosts' own empty-text-to-null mapping; multi-value pickers describe what they hold and announce
additions and removals, and mark chosen options with a check and a background; Ctrl+Up / Down move the rule list's
focus without selecting (Space then toggles); Escape first hides a focused row's badge popover; High contrast keeps
a selected rule row readable (inherited colours, a `selection-fg` bar for the focused rule); the visual matrix and
the theme e2e take the built-in themes from the generated `BUILTIN_THEMES`.

### Wave R4 (bulk actions: status, lists, move picker, drafts safety)

Maintainer report of 2026-11-21 on the installed 0.8.8 (one plain IMAP account): after moving and deleting
several hundred messages in a few bulk actions, the status bar kept saying "Saving 14 changes" until a restart
although every operation was done on the server, and moved messages showed as stale rows in another folder (Drafts,
apparently selected) and still in the Inbox until a restart. Causes: the status bar counts a UI-only list of op ids
cleared only by per-operation `OpStatus` events; a bulk action sends several events per operation into the
256-event channel, the lagging client loses the `done` events, and the resync after a lag says nothing about the
queue or the open lists. The Move window moves on Enter to the first folder that merely contains the typed text,
and every message in a Drafts folder opens in the composer. The maintainer asked for all fixes. Release 0.8.9.
Contract ADR 0230.

#### Scope decisions for R4

- **Real queue summary (contract):** `GetOpsSummary` → `OpsSummary` (pending, in flight, failed per account and in
  total, the newest failure); `RetryFailedOps` / `DismissFailedOps` for every failed write of an account or of all.
- **Coalesced events (contract + WS1):** `OpsChanged { summary }` once per queued batch, per replayed group (at most
  every 250 ms) and at each pass's end; message writes stop sending `OpStatus` (WS1), folder changes keep it.
- **Resync (contract):** a lagging client gets `OpsChanged` and then `Resync`; the UI re-reads the summary, refetches
  open lists, conversations and the reader and prunes the selection (WS2).
- **Failure details and logs (WS1):** the summary's newest failure names the real error class, also after a restart;
  deferred replays are logged at INFO (today debug, invisible in a diagnostics bundle); the summary counts the
  other write queues the old count included, or the ADR says why not.
- **No duplicates after a UIDVALIDITY reset (WS1):** a folder resynced after a UIDVALIDITY change while moves out of
  it are still pending must not show a moved message twice (in the old and the new folder) or bring it back.
- **Move window (WS3):** Enter moves only to the highlighted row or an exact name match; moving into Drafts, Trash
  or Junk asks first.
- **Drafts safety (WS3):** only `\Draft` messages continue in the composer; others in a Drafts folder open in the
  reader.
- `EVENT_CAPACITY` stays 256. No new crates. New slot: `locales/*/status.ftl` (WS2's new status bar texts;
  the older `status-*` texts stay in `app.ftl`).
- **Release:** "Nail 0.8.9" in the release notes and `CHANGELOG.md` `[Unreleased]` are prepared by the contract;
  packages add their user-visible items, the integrator merges them.

#### Packages of R4

- **Contract (done):** ADR 0230; `nail-api` `OpsSummary` / `OpsAccountSummary` / `OpFailure`, `GetOpsSummary`,
  `RetryFailedOps`, `DismissFailedOps`, `OpsChanged`, `Resync` (TS regenerated); store `op_queue_counts` (renamed
  `write_queue_counts` by WS1),
  `newest_failed_op`, `retry_failed_ops`, `dismiss_failed_ops`, `Replayer::group_recorded`; core
  `nail-core/src/ops_summary.rs` (summary, throttled and serialized `OpsChanged`, bulk retry / dismiss), events at
  enqueue, retry, per group and pass end, `resync_events` ending with `OpsChanged` + `Resync`; remote narrowing and
  scopes; the mock's queue `ui/src/api/mockOps.ts`; tests in `nail-api`, `nail-store`, `nail-core` `service.rs`, the
  mock; the `status` locale slot; release notes 0.8.9 and the changelog prepared.
- **WS1 — core (parallel):** `crates/nail-core`, `crates/nail-store`, `crates/nail-api` (bodies only, not the
  contract's types), `app/src-tauri`: remove per-operation `OpStatus` for message writes (enqueue, replay, retry);
  the failure's error class with the failed operation; other write queues in the summary; deferred replays at INFO;
  no duplicate rows after a UIDVALIDITY reset with pending moves (a test with the IMAP mock); tests that a lagging
  forwarder (`forward_events`) and the web socket send `OpsChanged` and `Resync`, and that a remote session's
  `OpsChanged` is narrowed; a bulk-action test that counts the events (a few, never one per operation).
- **WS2 — status and lists (parallel):** `ui/src/widgets/StatusBar.tsx`, `ui/src/state/`, `ui/src/App.tsx`,
  `ui/src/widgets/MessageList.tsx`, `ui/src/actions/mailTargets.ts`, `locales/en/status.ftl` (and the status
  bar's `app.ftl` texts), e2e specs `e2e/tests/r4-status-*.spec.ts`: the count from the summary (start, reconnect,
  `OpsChanged`, `Resync`), no op-id list; failures with count, Retry (`RetryFailedOps`) and Dismiss
  (`DismissFailedOps`); lists refetched on a failure and on `Resync`; the selection pruned to rows that still exist;
  `opQueued` keeps its signature for callers outside the package.
- **WS3 — move picker and drafts safety (parallel):** `ui/src/widgets/FolderPicker.tsx`,
  `ui/src/widgets/FolderTree.tsx`, `ui/src/features/mail-actions/`, `ui/src/features/conversation-reader/`, their ftl
  files, the userDocs pages on moving mail and drafts, e2e specs `e2e/tests/r4-move-*.spec.ts`: Enter only on the
  highlighted row or an exact match, arrow keys move the highlight, a confirmation before Drafts / Trash / Junk;
  `isDraftMessage` by the `\Draft` flag only (non-drafts in Drafts open in the reader).
- **Integration:** rebase, renumber ADRs, shared ftl files, the R4 items in the 0.8.9 release notes and
  `CHANGELOG.md`, the full suite incl. `npm run visual`, memory `r4-status`.

Gates: every suite green; a bulk action of 500 messages on the IMAP mock ends with an empty status bar and no
stale rows (core test and e2e); a forced lag (`Resync`) refetches the open list and prunes the selection (Vitest);
Enter in the Move window never moves to a partial match; the maintainer's human gate on the 0.8.9 installer (bulk
move / delete of several hundred messages on a real IMAP account), then release.

*Status (contract):* done (ADR 0230). Queue summary request and event, bulk retry / dismiss, `Resync` after a lag,
serialized and throttled `OpsChanged` in the core (per-operation `OpStatus` still sent until WS1 removes it), mock
queue in `mockOps.ts`, `status.ftl` slot, 0.8.9 notes prepared. Next: WS1–WS3 in parallel.

*Status (integrated):* WS1 (ADR 0231: no `OpStatus` for message writes, failure classes in schema v22, other write
queues counted, INFO per deferred pass, no duplicates after a UIDVALIDITY reset), WS2 and WS3 (ADR 0232: summary
tracker with re-check, `Resync` refetch and selection pruning, combobox Move window with confirmation, drafts by
`\Draft` only, Move out of Drafts) integrated; the core no longer links a non-draft as a draft's server copy. 0.8.9
notes and changelog complete. Verified: `cargo test --workspace`, `npm test`, `npm run check`, `npm run e2e` (one
webkit p3-card-height timeout under load, passed alone), the desktop specs, `npm run visual` (new baselines for the
Move window and the toolbar customizer). Next: review, then the maintainer's human gate on the 0.8.9 installer.
Follow-ups:
failures of folder / Gmail label / Exchange writes are not in `OpsSummary.failed` (bulk Retry / Dismiss act on
message writes only); a mass permanent failure still logs one WARN per operation; Retry / Dismiss errors show
in place of the failure reason.

*Status (review fixes):* done (ADR 0233). Drafts linked by 0.8.8 to received mail are unlinked (schema v23) and a
draft's server copy is removed only when it is Nail's own or flagged `\Draft`; server copies held back by a waiting
or failed move-out are listed (`sync_refetch`) and fetched later; Dismiss puts failed moves / deletes back; Move out
of Drafts moves only the selected message; one confirmation body (`MailConfirm`, focus back to Cancel after a
failure) and the other single definitions the reviews asked for; e2e `r4-status-failures.spec.ts` (Retry, Dismiss).
Next: the maintainer's human gate on the 0.8.9 installer.

### Wave R5 (select all and large mail actions)

Maintainer report on 0.8.9 (generic): acting on many selected conversations often fails with "Too many
conversations at once; select fewer" although they hold far fewer than 10 000 messages, and `Ctrl+A` does not work
in the message list. Causes: `MAX_MAIL_ACTION_TARGETS` (500 rows per request) and the confirmations
(`ResolveMailTargets`), which sent every selected row in one request; the UI split `ApplyMailAction` into requests
of 500 rows and lost the single undo; the list pages its rows, so the UI cannot name rows not loaded yet. The
maintainer agreed the decisions below. Release 0.8.10. Contract ADR 0235.

#### Scope decisions for R5

- **Select all (WT2):** `Ctrl+A` in the message list selects the whole list (the current folder, unified view,
  search or filter chips), rows not loaded yet included; `Ctrl` / `Shift` + click deselects single rows; the list
  shows "All N selected" with the true count; `Esc` clears; another folder, search or filter clears it.
- **List target (contract):** `MessageTarget::List(ListTarget { list: MailList, except, as_of })` — the same query
  the list pages with (`conversations` / `messages` of a folder, or a `search` with `conversations`), resolved in
  the core, minus the rows in `except`; the UI never sends thousands of ids.
- **No limit on conversations or messages (contract + WT1):** `MAX_MAIL_ACTION_TARGETS` only caps rows named one by
  one (4 096 = `MAX_REQUEST_BYTES` / `MAIL_TARGET_BYTES`, the web socket's frame size); actions above
  `MAIL_ACTION_PART_MESSAGES` (10 000) messages run in parts inside the core as **one** batch with one undo;
  `too-many-messages` is gone, `nested-list` is new.
- **One confirmation with the true count (contract + WT2):** `ResolveMailTargets` answers a list with `messages`,
  `conversations` and an `as_of` mark instead of the ids; the apply passes the mark back, so mail that arrived
  after the confirmation is never touched unasked.
- Hits found only by the server search are not part of a selected search list. No new crates. New slot:
  `locales/*/list-selection.ftl`.
- **Release:** "Nail 0.8.10" in the release notes and `CHANGELOG.md` `[Unreleased]` are prepared by the contract;
  packages add their user-visible items, the integrator merges them.

#### Packages of R5

- **Contract (done):** ADR 0235; `nail-api` `ListTarget`, `MailList` (`folder_id`), `MessageTarget::List`,
  `explicit_target_count`, `has_list`, `has_nested_list`, `MAX_REQUEST_BYTES` (the web socket derives its frame
  limit), `MAIL_TARGET_BYTES`, `MAX_MAIL_ACTION_TARGETS` = 4 096, `MAIL_ACTION_PART_MESSAGES`,
  `MailTargetResolution::{messages, as_of}`, `MailActionIssue::NestedList` (TS regenerated, Fluent texts); core
  `nail-core/src/mail_lists.rs` (the rows of a list page by page) and list targets in `resolve_targets` (one
  transaction, `as_of` still `null`), the remote check; mock list targets with `as_of` marks
  (`ui/src/api/mockMailActions.ts`); ts-vectors `explicitTargetCount`, `listFolderOf`; tests in `nail-api`,
  `nail-core` `tests/mail_actions.rs`, the mock; the `list-selection` locale slot; release notes 0.8.10 and the
  changelog prepared.
- **WT1 — core (parallel):** `crates/nail-core`, `crates/nail-store`, `crates/nail-api` (bodies only, not the
  contract's types), `crates/nail-mcp` (if mail actions are exposed there): actions above
  `MAIL_ACTION_PART_MESSAGES` in parts with one batch and one undo (store: a batch that grows by parts, or
  equivalent; undo of every part; a failure in a later part leaves the batch consistent and undoable); the
  `as_of` mark (made by `ResolveMailTargets` for list targets, honoured by `ApplyMailAction`); listing a large
  list without one store hop per row where it matters (a 25 000-message folder resolves within a few seconds in
  release); `OpsChanged` stays one event per part, never per message; tests: 25 000 messages archived and undone as
  one batch, `as_of` excludes a message ingested after the confirmation, remote sessions stay within the grant.
- **WT2 — UI (parallel):** `ui/src/widgets/MessageList.tsx`, `ui/src/actions/`, `ui/src/state/`,
  `ui/src/features/mail-actions/`, the list's ftl files (`locales/en/list-selection.ftl`, the list's `app.ftl`
  texts), userDocs/en mail pages, e2e specs `e2e/tests/r5-select-*.spec.ts`: `Ctrl+A` / `Cmd+A` selects the list
  (the list's state: "all except these"), deselect with `Ctrl` / `Shift` + click, `Esc`, "All N selected"; every
  action on the selection sends one list target (no `applyInChunks`); the confirmations use
  `messages` / `conversations` and pass `as_of` back; rows removed by the action leave the list, the list refetches.
- **Integration:** rebase, renumber ADRs, shared ftl files, the R5 items in the 0.8.10 release notes and
  `CHANGELOG.md`, the full suite incl. `npm run visual`, memory `r5-status`.

Gates: every suite green; `Ctrl+A` in a folder of 1 200 conversations with 50 loaded, Archive as one action of
1 200 conversations, and one Undo bringing every message back (e2e on the mock); Delete permanently of a
selected Trash shows the true count; a core test archives 25 000 messages in parts and undoes them as one batch;
the maintainer's human gate on the 0.8.10 installer (select all in a large real IMAP folder, archive, undo), then
release.

*Status (review fixed, ADR 0238):* a filter chip's conversation rows keep their folder in the core too
(`MailList::Search::listed_folder_id`, one row rule `MailList::row_target` / `rowTargets.ts` pinned by ts-vectors);
the `as_of` mark is when a message entered its folder (schema v24 `listed_seq`, monotonic), so mail moved in after
the count stays out; a list is read in one store read, vanished messages and exceptions are skipped, a failed later
part is reported (`MailActionResult::left_out`, toast); the live region sits beside the list box and is announced
("Selection cleared" too); Shift + arrows keep select all, `ctrl+space` (`list.toggle-row`) leaves a row out; "1
selected"; the list actions' icons only in the layout.

*Status (integrated):* WT1 done (ADR 0236: list targets resolved in bulk, the `as_of` mark `mark-<n>`, actions above
10 000 messages in parts with one batch and one undo, cached statements; 25 000 messages apply in about 5 s and undo
in about 5 s in release, the IMAP mock has every move after about 30 s); WT2 done (ADR 0237: `Ctrl+A` / `Cmd+A`,
`Esc`, Ctrl / Shift + click under select all, "All N selected", one question per whole-list action with the true
count, `applyInChunks` removed). Integration: default keys, actions and row menu item in `defaults/layout.kdl`, part
`message-list.selection-summary` (sticky) in `defaults/theme.kdl`; the Move window's Drafts / Trash / Junk question
and "Delete permanently?" count `MailTargetResolution::messages`, so whole lists get those notes too (one question,
not two). Follow-ups / deferred: tag states for a whole list in the label window; "run rules on selected" with a list
target (`RunRules` has no list form); a smaller store transaction inside a part if the UI must stay snappier (each
10 000-message part holds the store for about 1.6 s); profile the replay of 25 000 IMAP moves (about 1.2 ms per
message); a 1 200-row e2e variant of the gate; a note in ADR
0164 that ADRs 0235 / 0236 replace its limits; the maintainer's UX review of how dialogs confirm and close.

*Status (contract):* done (ADR 0235). List targets resolved in the core and the mock, the true count in
`ResolveMailTargets`, no limit on conversations or messages (parts and `as_of` follow in WT1), `list-selection.ftl`
slot, 0.8.10 notes prepared. Next: WT1 and WT2 in parallel.

### Wave R6 (one dialog pattern everywhere)

A design review of every dialog (about 90 places that confirm, save or close something) found six different
behaviours: the button order flips, Save does not always close, focus can land on Delete, unsaved changes are lost
silently outside the rules window and the composer, bare "OK" / "Apply", destructive actions without a question or
Undo, three models in Settings, and about 45 `*.actions` / `*.buttons` theme parts. The maintainer approved one
pattern with the decisions below. Release 0.8.10. Contract ADR 0239.

#### Scope decisions for R6

- **Footer order per system, by role:** Windows and Linux primary, secondary, Cancel (left to right,
  right-aligned); macOS Cancel, secondary, primary; web mode follows the viewer's system; an editor's `Delete…` sits
  alone at the start. Code names roles, never places (`DialogFooter`).
- **× = Esc = Cancel** everywhere, never commits; with unsaved changes the one shared prompt asks: "Save changes to
  “X”?" Save / Don't save / Cancel; when saving is impossible: Discard changes / Keep editing.
- **Verbs, not OK / Yes / No / Apply;** a finished task shows one Done.
- **The primary saves and closes** (an inline error keeps it open). Tool windows (rules, theme editor, toolbar
  customizer, logs) stay open and have no footer Close.
- **Destructive:** a red verb button ("Delete folder"), never the default, focus on Cancel, Enter never runs it;
  prefer Undo where the action is undoable; destructive actions that ask nothing today get a `ConfirmDialog` or
  Undo.
- **Enter** runs the primary only when it is not destructive; Ctrl+Enter in multi-line fields.
- **Wizards:** Cancel on every step, Done on the result step.
- **Settings: nothing applies until Save** (maintainer's decision, deviating from the review's "apply at once"):
  every settings section gets the pinned "Unsaved changes" bar (Save / Discard); leaving a section, closing Settings
  or its window asks with the shared prompt. Theme editor and toolbar customizer (outside Settings, apply at once
  with Undo) stay as they are.
- Pickers (Move to folder, palette) and information windows (About Nail, Configuration errors, confirmation
  center) keep × only. The OS window's own close is not guarded in this wave. No new crates, no new UI feature
  folders; new locale slot `locales/*/dialog.ftl` (contract).
- **Release:** the R6 items go into "Nail 0.8.10" of the release notes and `CHANGELOG.md` `[Unreleased]` (slots
  prepared by the contract); packages add their user-visible items, the integrator merges them.

#### Packages of R6

Every package migrates only its own feature dialogs to the shared pieces and must not change them
(`ui/src/widgets/dialog/`, `ui/src/layout/closeGuard.ts`, the window layer, the footer helpers of
`e2e/support/windowTour.ts`); a needed change goes into the report for the integrator. Each package also owns: the
`locales/en` files of its features (new texts; `common.ftl` / `dialog.ftl` only through the integrator), the
removal of its own features' `*.actions` / `*.buttons` parts from `defaults/theme.kdl` (and the
`DIALOG_BUTTON_ROWS` entries of its dialogs in `ui/src/theme/skinResponsive.ts`), the userDocs/en pages of its
features, and the e2e specs of its features (labels that change: "Delete" → "Delete folder", "OK" → "Unlock", …)
plus `e2e/tests/r6-<package>-*.spec.ts` using `expectDialogFooter`.

- **Contract (done):** ADR 0239; `ui/src/widgets/dialog/` — `DialogFooter` (roles, per-system order
  `footerOrder` / `viewerOs` / `DialogOsContext`, parts `dialog.footer` / `.start` / `.end`, `data-role`),
  `ConfirmDialog` (`risk` normal | destructive), `DialogForm` (Ctrl+Enter), `UnsavedPrompt`, `SettingsSaveBar` +
  `useSettingsDraft`; the close guard `ui/src/layout/closeGuard.ts` (`useCloseGuard`, `askToLeave`,
  `closeWindowNow`, prompt window `unsaved-changes:<key>`, owner rule in `modalOwner`); the settings page shows the
  bar and asks before another section and on close; `dialog.ftl`, `DIALOG_SKIN_CSS`, the `dialog.*` rule set in
  `defaults/theme.kdl`; Vitest + axe for each piece; e2e helpers `emulateViewerOs` / `expectDialogFooter`; reference
  migrations "Delete permanently?" (`ConfirmDialog`) and New / Rename theme (`DialogFooter`, New theme guarded),
  e2e `r6-dialog-pattern.spec.ts`.
- **WD1 — mail and composer (parallel):** `ui/src/features/{composer,folders,gmail,exchange,print,message-source}`,
  `features/triage` (Snooze only), `features/plugins` (SendVeto only),
  `ui/src/widgets/{FolderPicker,DeletePermanently,Outbox,DialogStates,CloseButton}.tsx`: composer close → the shared
  prompt (`useCloseGuard` with "Save draft"; `composer-close` goes), "Discard draft", the gone state's Done,
  Ctrl+Enter sends and Enter in Subject does not; the move confirmation as `ConfirmDialog` (Esc back to the
  picker); Outbox Discard asks or offers Undo; folder / label / category / mailbox editors and deletes
  (`ConfirmDialog`, focus on Cancel; "Apply" → "Save"), Automatic replies with one footer, Focused / Other; Snooze;
  Print (Print, Save as PDF…, Cancel); Message source (no primary Close); Send veto (Send anyway red, Cancel
  focused); `EmptyDialog` / `CloseButton` → Done or ×.
- **WD2 — rules, appearance, customization, PIM, scheduling (parallel):**
  `ui/src/features/{rules,appearance,customization,toolbar-editor,pim,scheduling}`: the rules window's guard moves
  to the shared close guard and prompt (`features/rules/closeGuard.ts` and the inline discard question go; rule
  delete / run as `ConfirmDialog`; the footer's start / end slots, Save stays open); Delete theme ("Delete theme");
  the merge wizard (Next / Back / Apply theme / Cancel; Revert, Done); Appearance's accent without "Apply" (a
  settings section: the save bar) and the column / toolbar editors' settings (`customization/Editors.tsx`); event /
  task / contact editors with the pinned footer, `Delete…` at the start (asks) and the guard; edit scope verbs;
  contact groups (tool window, Delete… asks); merge contacts and import wizards; Calendars and address books
  (Remove asks or Undo, no Close); calendar dialogs; Cancel meeting (red "Cancel meeting", "Keep meeting" focused,
  no Enter submit); invitation settings; Find a time (one footer).
- **WD3 — settings (parallel):** the settings shell (`ui/src/features/settings`, except the contract's bar and
  guard wiring) and every settings section: `features/sync`, `features/triage` (Junk, Notifications),
  `features/sieve`, `features/mcp`, `features/remote` (RemoteSettings), `features/security` (IdentityCrypto,
  Smartcards, KeyDetail, SecuritySettings), `features/system` (DesktopSettings and the other settings widgets),
  `ui/src/widgets/{AccountSettings,AccountSetup,VirtualAccountEditor}.tsx`: each widget registers
  `useSettingsDraft` and applies nothing before Save (switches and selects included); `SaveRow` and the per-widget
  Save / Undo rows go; Remove account… / Delete virtual account / the inline "Are you sure" rows → `ConfirmDialog`;
  Add account wizard: Cancel on every step, the guard after the first field, Done at the end.
- **WD4 — data, security, plug-ins, system (parallel):** `ui/src/features/portability`, `features/security`
  (RecoveryKey, PinPrompt, Autocrypt), `features/remote` (PairDevice, Login), `features/plugins` (InstallDialog,
  PluginManager, PluginDialogs), `features/{connlog,agents,palette}`, `features/system` (AboutNail, FirstRun):
  import / export / backup / restore and diagnostics wizards (Cancel on every step, Done; Restore now red, never
  default); recovery key; PIN prompt "Unlock"; Autocrypt import; Pair a device (Create code, Revoke code, Done);
  re-authenticate; the plug-in install wizard, manager (Remove… asks) and plug-in dialogs through `DialogFooter`
  (roles from the plug-in, Nail orders them and adds Cancel); connection log Clear asks or Undo, Error details /
  application log without Close; First run: one Get started, × skips.
- **Integration:** rebase, renumber ADRs, the theme.kdl part removals, shared ftl files, `DIALOG_BUTTON_ROWS`, the
  R6 items in the 0.8.10 release notes and `CHANGELOG.md`, a footer-order pass of the window sweeps
  (`a11y-windows.spec.ts` / `p1-windows.spec.ts` with `expectDialogFooter`), the full suite incl. `npm run visual`
  (baselines change), memory `r6-status`.

Gates: every suite green; every dialog of the window sweeps shows its footer in the Windows order on Windows and the
mirrored order with `emulateViewerOs(page, "macos")`; no "OK", "Yes", "No" or "Apply" button label left in
`locales/en`; every destructive confirmation focuses Cancel and Enter does not run it; ×, Esc and Cancel of every
editor with changes ask with the shared prompt; every settings section applies nothing before Save and asks when
left; the maintainer's human gate on the 0.8.10 installer, then release.

*Status (integrated):* WD1–WD4 done and integrated: WD1 mail and composer (ADR 0240), WD2 rules, appearance,
customization, PIM and scheduling (ADR 0241), WD3 settings drafts, questions and the Add account wizard (ADR 0242),
WD4 data, security, plug-in and system dialogs (ADR 0243). Integration: the theme parts no component emits any more
removed (`wizard.buttons` with `WizardButtons`, the rules footer slots and inline question, `merge-dialog.actions`,
`column-editor.actions`, `pim.scope.actions`, the scheduling rows; `DIALOG_BUTTON_ROWS` keeps `dialog.footer` and
`confirmation.buttons`), `FooterButton` `ariaDisabled` / `describedBy` (Save rule and Run
focusable but marked), the agents feature's confirmation policy as a settings draft, `common-next` /
`common-remove-question`, "Revoke code" in the pending codes, `SaveRow` removed, the plug-in dialog docs of
`PluginDialogSpec` regenerated; the a11y window sweep checks every window's ×, Esc, footer order on Windows, Linux
and macOS and the focused button (`expectDialogPattern`, `TOUR_FOOTERS`), and visits the shared unsaved-changes
prompt. Follow-ups / deferred: the layout card's presets (Settings → Layout & toolbars) still apply at once with
Undo, as a tool action like the theme editor; `DialogFooter` takes one secondary (a plug-in dialog's further
buttons sit between the groups); e2e for Automatic replies, the mailbox editor, the classify dialog, the Exchange
category / mailbox deletes and the Outbox discard question (unit tests only); several unsaved composers open one
prompt each when the view changes; Appearance has no live preview before Save; the maintainer's human gate on the
0.8.10 installer.

*Status (review fixes):* done (ADR 0244): deleting contacts asks (`pim-delete-contacts`, the contact editor's
`Delete…`); `MailConfirm` removed (bulk, open link / attachment are `ConfirmDialog`s; the sweep fails on a
confirmation outside `ConfirmDialog` or a modal window without the footer); the key-binding editor, the plug-in
manager (its window has the save bar) and the Exchange inbox-rule switches are settings drafts, the inbox-rule
delete asks; the calendar dialogs and the contact group editor are guarded; the invitation answer and Propose /
Forward use the shared footer; pop-out and return ask while a window has unsaved changes; one question window
(`askQuestion`), one pending slot, one `sameJson`; the save bar announces its state and keeps the focus; Cancel
during the prompt's Save keeps the window. Follow-ups: settings drafts are per UI store (the plug-in manager window
and Settings share them); no navigation marker for a section with unsaved changes; the "New group" name is not
guarded. E2e `r6-review-dialogs.spec.ts`.

*Status (WD3):* done (ADR 0242): every settings section of the package saves with the bar
(`useSettingsForm`), the sections' questions are `ConfirmDialog` windows (`askSettingsQuestion`), the Add account
wizard and the folder sync dialog follow the pattern; e2e `r6-wd3-settings.spec.ts`. The agents feature's
confirmation policy moved to `useSettingsForm` at integration.

*Status (contract):* done (ADR 0239). Shared pieces in `ui/src/widgets/dialog/` and `ui/src/layout/closeGuard.ts`,
the settings page's save bar and guard, `dialog.ftl`, the `dialog.*` theme rules, e2e helpers, reference
migrations (Delete permanently, New / Rename theme). Next: WD1–WD4 in parallel.

*Status (follow-up, quick retries):* done (ADR 0245): a replay pass that defers writes retries the account's queue
soon on its own (2 s doubling up to a minute, five times, or the server's `Retry-After`), then waits for the polls
as before; no setting.

### Wave R7 (calendar that reads well)

A design review of the calendar, tasks and invitations found 24 problems (M1–M7 must, S1–S12 should, C1–C5
could): every calendar the same blue, overlapping and short events unreadable, a click opening the full
editor, no drag to create, today looking disabled, narrow windows clipping the week, unanswered invitations
looking committed, no quick create from text, a long editor form, cards hiding what the core knows, a plain
mini-month, no working hours or week numbers, a bar-stack agenda, repeated multi-day events in the month view,
no calendar search, a flat invitation card, a contradicting scheduling grid, tasks never meeting the calendar,
an unlabelled free-time view, a bold-only year view, a terse reminder toast, one-line empty states and hidden
time zones. The maintainer approved all of them. Release 0.8.11. Contract ADR 0246.

#### Scope decisions for R7

- **Colours:** the palette is core data (`CalendarColor`, `CALENDAR_PALETTE`); new, discovered and existing
  calendars without a colour get the first unused palette colour, else the least used
  (`next_calendar_color`); server colours (CalDAV `calendar-color`, Graph `hexColor`) are kept. Event cards
  get a 20 % tint plus the solid edge.
- **Grid:** cascaded overlaps (each later event indented, drawn on top, at least 60 % of the column;
  non-overlapping events expand); events under 45 minutes on one line with a minimum height; icons for
  repeats, people, reminders and read-only, free time hatched; today as a filled date circle without a column
  shade; the now line with a dot, a faint line across the week and the time in the gutter, under the event
  text; drag to create in 15-minute steps with an inline title (Enter saves, More options opens the editor),
  click-and-release snaps to the 15-minute slot, Shift + arrows on the slot grid.
- **Quick look:** a click (or Enter / Space on a card) opens a popover beside the event (time, calendar,
  place, people with answers, call link, Edit / Delete / Join, RSVP); Enter there or a double-click opens the
  editor; Esc or a click outside close it.
- **Invitations:** `EventInstance.my_status` (the user's `PARTSTAT`, `null` as organizer or non-attendee);
  unanswered = dashed outline without fill and a "?"; declined struck through, or hidden with
  `show_declined` off; the invitation card with one segmented answer (Accept first), a mini day strip, the
  attendee line and a More menu; the reader no longer lists the `text/calendar` part as an attachment when the
  card shows it (UI only).
- **Quick create from text:** the core's `ParseEventText` (crate `nail-event-text`), English only, keywords
  in a per-language table in the crate (unknown languages read as English); the toolbar field previews chips,
  Enter adds, Tab opens the editor prefilled. Command palette and MCP stay as they are (backlog).
- **Preferences (core, app settings):** working hours 8:00–18:00, work days Monday–Friday, week start from the
  locale, ISO week numbers off, view zone = the system's, no second zone, declined events shown; edited in
  Settings → Calendar & contacts, the zones also from the toolbar; a widget's layout options still win.
- **Views:** mini-month band, dots, week numbers; agenda time column, now marker, Tomorrow, "until …" on the
  second day; month spanning bars, dot lines, today pill; free-time axis, labels, reason and totals; year heat
  shading; empty states with Back to today / New event and the nearest event outside the range; calendar search
  (`/`, upcoming / past); narrow windows: sidebar drawer below 900 px, three days then one day when a column
  gets narrower than about 90 px, a floating New event.
- **Tasks:** `ListTasksDue`; due tasks with a checkbox in the all-day row, a "Due this week" sidebar panel,
  dragging a task onto the grid creates an event with its title at that slot (the task stays).
- **Editor, scheduling, reminders:** the compact editor (large title, one date / time row with the length,
  option chips, people and notes, More for the time zone of the end, visibility, status and web page; dates
  as text); the scheduling grid with a lane per attendee, a draggable slot and suggestion chips, no
  contradicting texts; the reminder toast with relative time, colour edge, Dismiss primary, split snooze.
- No new UI feature folders; one new crate (`nail-event-text`); new locale slots `calendar-grid.ftl`,
  `calendar-look.ftl`, `calendar-views.ftl`; per-package style slots instead of new `theme.kdl` parts.
- **Release:** the R7 items go into "Nail 0.8.11" of the release notes and `CHANGELOG.md` `[Unreleased]`
  (slots prepared by the contract); packages add their user-visible items, the integrator merges them.

#### Packages of R7

Packages use the contract's shared pieces and do not change them (`ui/src/widgets/Popover.tsx`,
`ui/src/features/pim/prefs.ts`, `PimState.quickLook`, `colorOf`, the mock's `mockCalendarView.ts`, the
`nail-api` R7 types and requests, the palette source of `colors.ts`); a needed change goes into the report for
the integrator. Each UI package owns its locale slot (`pim.ftl` / `common.ftl` only through the integrator),
its style slot, the userDocs/en pages of its features and the e2e specs of its features plus
`e2e/tests/r7-<package>-*.spec.ts`. Tests that expect the editor after one click on an event move to Enter in
the quick look or a double-click (P1 changes the click and fixes them).

- **Contract (done):** ADR 0246; `nail_api::pim::calendar_view` (palette and default-colour rule, preferences,
  parsed text), `EventInstance.my_status` (stub `None`), the requests `GetCalendarPreferences` /
  `SetCalendarPreferences` (implemented, app settings, backup check), `ParseEventText` (stub reader),
  `ListTasksDue` (implemented); the stub crate `nail-event-text`; generated TS and constants; the UI mock
  (`mockCalendarView.ts`, `my_status` from `userAddresses`); `Popover` + `placePopover` (PimMenu uses it);
  `prefs.ts`; the quick look slot (`EventPopoverHost` in `effects`); style and locale slots; release slots.
- **P1 — time grid (parallel):** `ui/src/features/pim/{TimeGrid,EventItem}.tsx`, `time.ts` (`placeDay`, the
  view range's week start from `weekStartOf`), `newEvent.ts`, `dayDrag.ts`, `initialScroll.ts` and their tests,
  `gridStyle.ts`, `calendar-grid.ftl`: M2 cascade and expand, M3 short cards, M4 opening the quick look
  (`setQuickLook` with `anchorOf(card)`), M5 drag to create with the inline title (`Popover`), 15-minute click
  snapping, Shift + arrows, M6 today circle and now line, S1 provisional / declined looks, S4 icons and hatched
  free time, S6 off-hours and weekend shading (`offHours`), the week number corner (`isoWeekNumber`),
  scrolling to the working day, C5 the second gutter from `viewZonesOf`, S12 due tasks in the all-day row
  (`useTasksDue`, checkbox = `CompleteTask`) and dropping a task (`taskOfDrag`) to create an event; e2e
  `r7-p1-grid.spec.ts`.
- **P2 — quick look and editor (parallel):** `EventPopover.tsx`, `EventEditor.tsx`, `RecurrenceEditor.tsx`,
  `Reminders.tsx`, `DateTimeInput.tsx`, `ui/src/features/scheduling/` (MeetingPanel, FreeBusyTimeline,
  InvitationCard, Answer), the mail reader's handling of the `text/calendar` part, `lookStyle.ts`,
  `calendar-look.ftl`: M4 the quick look's content (Enter opens the editor, Delete, Join, RSVP for
  `needs-action`), S3 the compact editor, S10 the invitation card, S11 the scheduling grid, C3 the reminder
  toast; e2e `r7-p2-look.spec.ts`.
- **P3 — views and shell (parallel):** `Calendar.tsx` (toolbar search with `/`, quick-add field with chips
  through `parseEventText`, zone chips saving the preferences, responsive day count), `CalendarViews.tsx`
  (agenda, free time, year), `MonthGrid.tsx`, `SmallWidgets.tsx` (mini-month), `CalendarList.tsx`,
  `CalendarDialogs.tsx` (no client-side default colour: the core assigns it), `colors.ts` (20 % tint),
  `TaskList.tsx` (empty states, the "Due this week" panel with `setTaskDrag`), `PimSettings.tsx` (the
  preferences with the settings save bar), `defaults/layout.kdl` breakpoints (drawer, floating New event),
  `viewsStyle.ts`, `calendar-views.ftl`: M7, S5, S7, S8, S9, C1, C2, C4, C5 (toolbar), the S6 settings, M1's
  fill; e2e `r7-p3-views.spec.ts`.
- **P4 — core (parallel):** the crates: `nail-event-text` (the English reader: today / tomorrow / weekdays /
  dates, times and ranges with am / pm, "for 2 hours", "every Monday 9am", "all day", "at …"; spans and title;
  property tests), `my_status` in the instance cache and the expansion (the user's addresses; a store
  migration if the cache needs a column), the default colour on `CreateCalendar` and on discovery / sync
  (CalDAV `calendar-color`, Graph `hexColor`, existing calendars without a colour), refinements of the
  contract's `ListTasksDue` and preferences if needed, and their Rust tests
  (`crates/nail-core/tests/calendar_view.rs` and the crates' own).
- **Integration:** rebase, renumber package ADRs, fold the style and locale slots where useful, the shared ftl
  files, the 0.8.11 release notes and `CHANGELOG.md`, regenerate fixtures (the default theme if a `theme.kdl`
  rule went, the generated API), the full suite incl. `npm run visual` (baselines change), memory `r7-status`.

Gates: every suite green; a week with three overlapping meetings shows every title; 15-minute events show their
title; one click opens the quick look and Enter the editor; drawing on the grid creates an event with the
dragged times; at 420 px the calendar shows one or three days with a drawer and a floating New event; an
unanswered invitation looks provisional and can be answered from the quick look; "Lunch with Bob tomorrow 12:30
at Corner café" creates that event; a new calendar gets a colour no other calendar has; working hours shade the
grid and the week number shows when switched on; due tasks appear in the all-day row; the maintainer's human
gate on the 0.8.11 installer, then release.

*Status (contract):* done (ADR 0246). Core: the R7 types, requests and constants, preferences and tasks due
implemented, the reader and `my_status` stubbed, the `nail-event-text` stub crate; UI: the generated contract,
the mock's answers, `Popover`, `prefs.ts`, the quick look slot, style and locale slots, release slots. Next:
P1–P4 in parallel.

*Status (P4 core):* done (ADR 0250). The English reader in `nail-event-text`, `my_status` when instances are
read, default colours in `Store::save_calendar` plus the schema v25 backfill, Graph `hexColor`, MCP
`find_free_time` `working_hours` and `list_tasks` `due_after` / `tz`.

*Status (integration):* done. Package ADRs renumbered: 0247 time grid, 0248 quick look and editor, 0249 views and
shell, 0250 core. One rule each for a new event's calendar (`newEvent.ts` `defaultEventCalendar`, also the editor
and quick add) and for hiding declined occurrences (`time.ts` `visibleInstances`, every view); the week start
preference reaches the week, month, year, mini-month and "Due this week" ranges and the day grids' Home / End; the
grid opens at the working day without a `scroll-to` option; quick add's Tab passes a parsed repetition to the
editor (`EventEditorTarget` `new.recurrence`); `repeat` and `video` icons bundled; the shared popover sets the UI
font; dead theme / skin rules of the replaced parts removed (default-theme and default-layout fixtures
regenerated). Follow-ups in `docs/backlog.md` (quick create from the palette / MCP and other languages, answering
one occurrence from the quick look, drawing on touch screens). Flaky under full-suite load, passing alone:
`nail-core` `replay::tests::a_deferred_pass_logs_once_at_info_without_the_text` (no WARN captured in the last pass)
and `mail_actions` `the_lab_move_conversation_on_the_imap_server` (timed out once). Next: the reviews, then the
human gate on the 0.8.11 installer.

*Status (review fixes):* done. Cascade from the exposed height (`sideBySideMinutes`: a later event cascades only
when one title line of the earlier card stays visible, else side by side; titles wrap to two lines; on short cards
the time gives way); the popover re-places itself when its content grows; month dots keep the calendar colour;
quick add reads "tomorrow" against the core's clock and its chips show resolved values (day, times, repetition,
place, calendar); search gives a series' next occurrence; one people summary; scheduling and Find a time follow the
working hours; Accept is the filled primary answer; due tasks share `DueTaskItem` with a Plan button (keyboard,
touch) at `PimState.planSlot`; Delete in the quick look keeps the focus; free time merges overlapping busy blocks;
one length wording, one week-number text; `ListEventOverlaps` (the quick look uses the invitation card's conflict
rule, which now skips declined occurrences); shared `ONE_LINE` / `FOCUS_RING` / `ICON_BUTTON`; the working-hours rule
pinned by `ts-vectors/calendar.json`; `nail-event-text` start on the first named weekday, lengths across summer time,
a time beside a day count stays in the title; a cancelled keyboard range clears. e2e `r7-p3-tasks.spec.ts`. Next:
the human gate on the 0.8.11 installer.

### Wave R8 (backlog features and stable tests)

A wave of feature fixes and improvements from `docs/backlog.md`, the two calendar defects left from R7 (the demo
"Personal" calendar's colour close to the palette blue; the title of a short meeting cut in the week view although
the card has room) and every known flaky test fixed at its cause. Release 0.8.12. Contract ADR 0251.

#### Scope decisions for R8

- **Free time:** `FindFreeTime` takes `hours` (`FreeTimeHours`: `any`, `working-hours` = the calendar preferences
  of ADR 0250, `custom`); the core cuts the stretches per day in the request's zone; the UI shows them as they come
  and the MCP tool no longer cuts on its own.
- **Rules on a whole list:** `RunRules` takes the R5 list target (`list`, ADR 0235), run in parts with one run per
  rule, undone as a whole; a list run excludes `message_ids` / `folder_id`.
- **Programs:** `upsert_task` and the plug-in task writes take `reminders` (`TaskReminderArg`); MCP
  `create_event_from_text` reads a sentence with `ParseEventText` and creates the event like `create_event`; the
  command palette gets "New event from text".
- **Calendar defects:** distinct seed colours plus one display rule that keeps visible calendars' colours apart
  (perceptual distance, `colors.ts`); a short event's title fits whenever the card's width allows (Playwright at
  1440×900 and 1280×800).
- **Stable tests:** causes fixed, no longer time-outs, retries or skips; races in product code fixed there with a
  regression test; each fixed test ten runs in a row under parallel load.
- **Shared texts:** `status-retry-failed` / `status-dismiss-failed` (`app.ftl`). New locale slot `pim-actions.ftl`;
  no new crate or feature folder.
- **Release:** "Nail 0.8.12" in the release notes and `CHANGELOG.md` `[Unreleased]` (slots prepared by the
  contract); packages add their items, the integrator merges them.
- **Left out of R8 (decided at the review, ADR 0251 item 11):** rows the packages claimed but could not finish
  without new mock hooks or a design choice stay in `docs/backlog.md` and are not part of R8's gates: the contact
  groups' "New group" guard ("Settings drafts": one close guard per window, two independent drafts need a design),
  the rail's unread badge without "All accounts" and a "View" affordance ("Rail": changes every visual baseline;
  the avatar now names the shown account), "Auto-schedule e2e" and "Exchange move race" (need mock hooks), and the
  flaky rows that were not reproduced or are load-bound ("connection-log step", "Exchange categories test",
  "WebKit specs under load", "full e2e beside cargo", "notification texts", "Check for new mail (WebKit)"). The
  gate "every suite green" is judged at the default workers without other load.

#### Packages of R8

Packages use the contract's pieces and do not change them (`FreeTimeHours`, the `RunRules` list field,
`TaskReminderArg`, `CreateEventFromTextArgs`, the mock's `freeTimeWindows` / `listTargetMessageIds`, the shared
texts); a needed change goes into the report for the integrator. Each package removes the backlog rows it finishes
(rows marked "(check)" are confirmed first; when already done, only the row goes).

- **Contract (done):** ADR 0251; `FreeTimeHours` and `FindFreeTime.hours` (implemented: `nail-core`
  `pim/free_time.rs`, the MCP tool builds `hours`); `RunRules.list` (shape; the core refuses it until P3); the
  `UpsertTaskArgs.reminders` / `TaskReminderArg` and `CreateEventFromTextArgs` shapes; generated TS; the UI mock's
  free time by `hours` (`mockCalendarView.ts` `freeTimeWindows`) and list runs (`mockMailActions.ts`
  `listTargetMessageIds`); shared texts; the `pim-actions.ftl` slot; release slots.
- **P1 — calendar and PIM UI (parallel):** `ui/src/features/pim`, `ui/src/features/scheduling`, the contact card,
  the calendar parts of `defaults/theme.kdl`, the seed colour values (and their tests) in
  `crates/nail-testkit-net/src/dav.rs` and any demo seed that sets calendar colours, `pim-actions.ftl`, e2e
  `r8-p1-*.spec.ts`. The two calendar defects; rows "Answering one occurrence from the quick look", "Drawing events
  on touch screens", "Icons for place and call", "Right-click menus for PIM items" (check), "Conflict choice for
  events", "Recent mail on the contact card", "Undo for invitation answers" (check), "Quick create elsewhere" (the
  palette command `calendar.new-event-from-text`), "Free time" (the UI uses `hours`, `freeStretchesOfDay` goes).
- **P2 — mail, composer, rules, settings and windows UI (parallel):** the other UI features (mail, composer,
  rules, settings, shell, window layer, palette), their theme parts, catalogs and e2e `r8-p2-*.spec.ts`. Rows
  "Favorites as views", "Searched folder in the tree", "Several unsaved composers", "Background composer report",
  "Composer preview height", "Monospace text areas" (check), "Run selected rules from the menu" (check), "Run rules
  on a whole list" (UI: `RunRules` with `list` after select all), "Retry / Dismiss errors" (the shared texts),
  "Layout presets", "Dialog footer", "Settings drafts", "Pop-out key bindings", "Menus and settings page" (check),
  "Search hint key" (check), "Toolbar customizer", "Rail".
- **P3 — core (parallel):** the crates (except the slots of P1 and P4), `nail-api`, MCP tool docs, their Rust
  tests. Behind the contract: free time tests (time zones, summer time), the `RunRules` list form (parts, one undo,
  `as_of`), task reminders on the MCP and plug-in paths, the `create_event_from_text` tool; rows "Feed
  subscriptions", "Reminders after a time-zone change", "`RDATE;VALUE=PERIOD`", "Mass failure logging", "Sieve
  status after a restart", "Sieve details", "Inexact server search hits", "Unified list order", "Junk classifier",
  "Rule text issues".
- **P4 — tests and stability (parallel):** e2e specs and `e2e/support`, the flaky Rust tests' files
  (`crates/nail-core/src/replay.rs` tests module, `crates/nail-core/tests/exchange.rs`, the `mail_actions` tests,
  `nail-bench`, the `nail-smime` tests) and the races they expose (coordinated with P3 in the report), `scripts/`
  test tooling. Every "Flaky: …" row, "Listing throughput budgets" (check), the R7 load flakes
  (`replay::tests::a_deferred_pass_logs_once_at_info_without_the_text`, `mail_actions`
  `the_lab_move_conversation_on_the_imap_server`), e2e `r4-status-bulk` "a lagging event stream still ends idle
  with correct lists" (the list never showed the row within 60 s once under full-suite load), and the rows "Rule list drag", "Auto-schedule e2e", "Dialogs
  without e2e", "Exchange move race" (check).
- **Integration:** rebase, renumber package ADRs, resolve overlaps (`theme.kdl`, shared ftl, release notes, e2e
  support, backlog edits), regenerate the API and snapshots once, the 0.8.12 release notes and `CHANGELOG.md`,
  docs, memory `r8-status`, the full suite incl. `npm run e2e` at the default workers and `npm run visual`.

Gates: every suite green, the flaky fixes holding at the default workers; Find a time, scheduling and the MCP tool
offer only slots inside the working hours from Settings; "Run rules on selected" after select all runs on every
row of the list and is undone in one step; an agent creates a task with a reminder and an event from "Lunch with
Bob tomorrow 12:30"; the palette's "New event from text" creates that event; in the demo seeds every visible
calendar has a colour distinct from the others; every demo event title in the week view at 1440×900 and 1280×800
is fully visible when the card has room; each backlog row the packages claim is done and removed.

*Status (contract):* done (ADR 0251). Core: `FindFreeTime.hours` implemented (the MCP tool uses it), the `RunRules`
list field (refused by the core until P3), the task-reminder and text-event shapes; UI: the generated contract, the
mock's answers, shared texts, the `pim-actions.ftl` slot, release slots. Past agenda entries use the muted text
colour instead of 55 % opacity (they failed the contrast scan whenever the clock put a demo event in the past).
Next: P1–P4 in parallel.

*Status (P1):* done (ADR 0252). Distinct seed colours (`SEED_PERSONAL_COLOR`, the demo holidays ochre) and one
display rule (`colors.ts` `displayColors`, OKLab distance); week cards put their icons on the time line so titles
fit (Playwright at 1440×900 and 1280×800); "New event from text" in the palette; right-click menus for events,
contacts and tasks; the quick look answers one occurrence; Undo for invitation answers; recent mail on the contact
card; the event editor's conflict choice; touch drawing; place and call icons; the free-time view asks the core
with `hours`.

*Status (P2):* done (ADR 0253). Favorites as views, the searched folder in the tree, one prompt for several unsaved
windows, each composer's own sign / encrypt report, the preview's height, rules on a whole list after select all,
Retry / Dismiss errors, layout presets saved with the bar, several secondary buttons in `DialogFooter`, the grouped
toolbar customizer, the rail's account menu, `useMenuButton`; checks confirmed (monospace areas, search hint key,
menus and settings page, run selected rules). Left: the contact groups' "New group" guard, the rail's unread badge
and "View" affordance.

*Status (P3):* done (ADR 0254). `RunRules.list` (parts of 500, one undo per rule), task reminders on MCP and
plug-in writes, `create_event_from_text`, free-time time-zone tests, moved feeds and their intervals, reminders on
a time-zone change (Windows registry watcher), `RDATE;VALUE=PERIOD` ends, one warning per mass failure, the Sieve
status kept, checked inexact server hits, unified list order, the junk classifier (NFKC, unsure verdicts,
`ham_cutoff`, schema v26), rule text issues reported once.

*Status (P4):* done (ADR 0255). Causes fixed, each product fix with a regression test: WebSocket answers that
overtook their request's events (`nail-server` `ws.rs` sends answers after them), layout edits sent with the
revision the last write replaced (`useLayoutEdit`), a UI state answer that brought an older settings section back
(`useSetUiState`), a forced Sieve upload lost when an earlier upload ended (`SieveCtl::force`), a removed shared
mailbox's folders written back by a running pass (`apply_hierarchy`); in the tests: the `replay` log capture, the
benchmark's reopen and wall-time budgets, the plug-in dev reload test's non-atomic saves, the bulk IMAP fixture's
short deadline, the CBC padding test, the listing tests (`eventually_progressing`). New e2e: rule list drag and the
dialogs without e2e. Left: the WebKit specs under load (their work nears the 30 s budget), the Exchange categories
test and the a11y connection-log step (not reproduced), the Exchange move race hook and the auto-schedule e2e (need
mock hooks), the reader card's empty classify window (feature stores per UI store, found by the new e2e).

*Status (integration):* done. The four packages rebased (ADRs renumbered 0252–0255); the reader card's classify
window fixed with `UiStoreMap` (state per UI store shared by a card's scoped view); the pop-out key bindings
(`Ctrl+Shift+O` / `Ctrl+Shift+M`), the bundled `map-pin` (the place icon now sits inside the field, ADR 0160), the
plug-in SDK's task reminders (`PluginTaskReminder`, `MAX_TASK_REMINDERS`), the junk "not junk" limit in Settings;
the whole-list rule e2e counts every message of the listed conversations; two races in the R8 right-click e2e
fixed (Escape before the editor or menu held the focus); `UiStateChanged` events of older writes no longer bring
older settings sections back while a newer write is on its way (`applyUiStateEvent`; seen in the settings sweeps
under load). Visual baselines: the More menu, the toolbar customizer,
the high-contrast calendar; README media re-recorded. Follow-ups in `docs/backlog.md` ("R8 follow-ups"): colours
picked in Nail, free-time days, recent-mail refresh, the mock's RDATE periods, unsure junk verdicts in the reader,
the full e2e beside cargo and the WebKit specs (still losing a few tests to the 30 s budget in some full runs; they
pass alone), the notification-texts hang, the WebKit "Check for new mail" step, and three date-dependent specs
(`r7-p1-grid` cascade, `p1-views` calendar, `p1-windows` pim) that fail on some dates also without R8.

*Status (review fixes):* done. The PIM right-click menus are the app's one menu popup (`ContextMenu` local
items, `useMenuButton`) rendered inside the themed app root, so they use the theme's font; the rail's avatar names
the shown account and its menu marks it as a `menuitemradio`; a window whose content loads later focuses its
first field (the first Ctrl+K); the invitation answer's toast focuses Undo; unsure junk verdicts show in the
reader with their score; scheduling suggestions use the minute-exact working hours and days on the wall clock
(`workWindow`); `find_free_time` with `working_hours` defaults to the preferences' zone; a simple rule keeps the
series' `periods`. SSOT: the plug-in test host's reminder rule pinned by `task-reminders` vectors (Rust
`task_reminder_alarms`), the seed colours by `calendar-colors` vectors, `linearRgb`, one unsaved prompt,
`UiStoreMap.obtain`. E2e: pop-out keys, the "not junk" limit, the menu font, typing after the first Ctrl+K; no fixed
sleeps; the date-dependent specs at a fixed time or zone. Found on the way: `popout.return` (Ctrl+Shift+M) now asks
and saves like the page's button (`returnFromPopOut`; it lost the latest typing), the `m2c_wired` Sieve test waits
for the recorded upload before deleting the account. Visual baselines: the Move dialog, error details, the
toolbar customizer and the high-contrast contacts / tasks. Rows moved out of R8 by decision (scope decisions
above); new row "Event editor date line".

*Status (flaky bulk-move e2e):* fixed at the cause. `r4-status-bulk` "a lagging event stream" stopped at the
first 100 rows about once in ten runs: the message list asked for the next page only when "loading the next page"
changed, and a refetch (new mail during the delivery) that cancelled the request before React rendered it left
that flag unchanged, so the list never asked again. `ui/src/widgets/nextPage.ts` `useNextPageNearEnd` waits while
any fetch of the list runs and asks again after every finished fetch (it also no longer cancels a refetch, whose
new rows were lost); `nextPage.test.tsx` reproduces both races with a real query client.
Found by it: a removal from a search list kept the hit in the total, so the list asked the core for a
"next page" of rows it already had while the write was still queued (`patchSummaries` now lowers a search page's
total like the other lists'); the `r8-p2-mail` favourites test deletes in demo-multi's Work account, as the demo
account has no Trash (Delete fails there; the old paging race had hidden the failed delete).

### Wave R9 (undo for agents and calendars, About window, rail)

Every change an AI agent (MCP client) or a plug-in makes can be undone by the user, as `docs/design.md` promises
("every write is undoable"); calendar, contact and task changes get an undo for the user's own edits too. Plus a
redesigned About window and two rail defects. Backlog row "Undo of agent writes" (ADR 0257). Release 0.8.14.
Contract ADR 0259.

#### Scope decisions for R9

- **Mail changes of agents and plug-ins:** every mail write of an MCP client or plug-in (`update_messages`,
  `delete_messages` to Trash, by message id or by conversation) runs as one mail action batch (ADR 0235 machinery;
  single messages are `MessageTarget::message`), with the same one-hour undo window as the user's own actions
  (`MAIL_UNDO_SECS`). The local user may undo an agent's or plug-in's batch (the actor check lets the user undo
  any batch; an agent still undoes only its own). Permanent delete stays not undoable (it always asks first).
  Messages changed since are skipped, as for rule-run undo.
- **Calendar, contact and task changes (the user's and agents'):** each create, update or delete of an event,
  contact or task records its inverse (the item's previous stored version, or "delete what was created") as one
  PIM change with an id, kept for the same hour; undo writes the previous version back through the operation queue
  (CalDAV / CardDAV / Exchange like any edit) or deletes the created item. An item changed again since is not
  overwritten (the undo is refused with a reason). Mail already sent with the change (invitations, replies,
  cancellations) cannot be taken back: undoing a change whose invitations went out asks the user whether to send
  the attendees an update (or a cancellation for a created event); never silently.
- **Where the user undoes:** the MCP activity log (Settings → MCP clients) gets an **Undo** button per undoable
  entry (disabled with the reason once expired or done); the plug-in activity view the same for plug-in writes; the
  mail window shows a notice when an agent or plug-in changes mail ("Claude archived 20 messages", **Undo**),
  grouped per batch, like the user's own; the user's own PIM edits and deletes show an Undo notice like mail. The
  settings text `mcp-grant-write-intro` and the plug-in guides say what is true afterwards.
- **MCP / plug-in contract:** write results keep their shape; the audit entry records the batch or PIM change id.
  Tool descriptions and `userDocs/en/mcp.md` describe the undo (by the user, one hour). No undo tool for agents.
- **About window (UX review 2026-12-01, decided by the maintainer):** a compact dialog (about 480×520): the app
  mark, "Nail", "Version X (channel)"; a `dl` of facts (version, build commit and date, channel, installed by / for,
  architecture, OS, WebView2, install and data folder with Open, MAPI); an update line (Check now, What's new);
  links (source, release notes, licence AGPL-3.0-or-later, third-party licences generated at build time); footer by
  the ADR 0239 roles: **Copy details** (plain text, "Copied" feedback) and Close. Web mode shows the facts the server
  knows and marks desktop-only rows. `InstallationInfo` gains build, commit, date and channel plus a web variant.
  Reachable from the account menu, a permanent **About** page under Settings → General (the same component), the
  rail's right-click menu, the palette and F1 (until a Help exists).
- **Account menu = "you and Nail":** the account radios (built at run time), then a `menu "rail:account"` in
  `layout.kdl`: Accounts…, Add account | What's new, Check for updates (desktop `PlatformFeature`), About Nail;
  `accountMenu.ts` stops hard-coding Accounts / Add account. The button's accessible name says it holds more than
  accounts.
- **Rail (UX review):** visible states: tokens `rail-hover` (`color-mix(in srgb, $color.fg 7%, $color.rail)`) and
  `rail-pressed` (4 %), High contrast a 1 px `fg` border on hover; `:active` rules; the selected view keeps
  `accent-soft` and gets a 3×16 px accent pill on the left edge; a `theme_contrast.rs` guard (rail-hover vs rail
  ≥ 1.15 : 1 in every built-in theme). The account button gets the same box, radius, states and cursor as the
  other items, the avatar inside; the virtual "All accounts" avatar a visible disk (and a ring in High contrast);
  real accounts their account colour, not the accent. Roving tabindex (only the selected button is a Tab stop) and
  the app's own tooltip on hover and focus (shortcut via `aria-describedby`, no `title`); checked under
  `forced-colors`. The fixed divider of a split with `resizable=#false` is not drawn at all (`LayoutRenderer`;
  `layout-reference.md` says so).
- **Cursor (decided):** the hand (`pointer`) on everything clickable, from one theme token (e.g.
  `--nail-cursor-action`) replacing the literal `cursor "pointer"` lines; disabled controls keep the arrow; a theme
  may set the arrow.
- **Release:** "Nail 0.8.14" in the release notes and `CHANGELOG.md` `[Unreleased]` (slots prepared by the
  contract).

#### Packages of R9

- **Contract:** ADR 0259; API shapes: the undo id on audit entries (`McpAuditRecord` / the plug-in activity),
  `UndoAgentChange` or the opened `UndoMailAction` for the user, `PimChangeId` in `EventSaved` / `ContactSaved` /
  `TaskSaved` / deletes, `UndoPimChange` (with the "send an update" choice), the agent-change event the mail window
  listens to, the About facts request extended (build commit and date, component versions, licence data);
  generated TS; the UI mock answers; Fluent slots; release slots.
- **P1 — core: mail undo for agents and plug-ins (parallel):** `crates/nail-mcp` (mail writes, audit), the mail
  batch parts of `nail-core` (`mail_actions.rs`, the MCP / plug-in write path in `mcp.rs`, `plugin_host.rs`
  writes) and `nail-store` (`mail_batches.rs`, audit), `crates/nail-plugins` writes; real-core MCP tests
  (`crates/nail-core/tests/mcp_mail.rs`).
- **P2 — core: PIM undo (parallel):** the PIM parts of `nail-core` (`pim/`, `scheduling.rs` follow-ups,
  `exchange/pim.rs`), `nail-store` PIM changes (schema), `crates/nail-mcp/src/writes/pim.rs`; tests incl.
  `crates/nail-core/tests/mcp_pim.rs`.
- **P3 — UI: undo everywhere (parallel):** `ui/src/features/mcp`, `ui/src/features/agents`, the plug-in activity
  view, the mail window's agent notice, the PIM Undo notices (`ui/src/features/pim` toasts), their catalogs and
  theme parts, e2e `r9-p3-*.spec.ts`.
- **P4 — UI: About window, account menu and rail (parallel):** `ui/src/features/system` (About, the Settings
  page), `ui/src/features/shell` (rail, `skin.ts`, `accountMenu.ts`), `ui/src/layout` (fixed divider), the
  `InstallationInfo` facts in Rust (build commit and date, channel, web variant), the rail / about / cursor parts
  of `defaults/theme.kdl` and `defaults/themes/*.kdl`, the rail and account menus and settings page entry in
  `defaults/layout.kdl`, `locales/en/{shell,system}.ftl`, `theme_contrast.rs`, visual baselines, e2e
  `r9-p4-*.spec.ts`. The review's report and screenshots: `.nail-build/ux-rail/` in the lead's folder.
- **Integration:** rebase, renumber package ADRs, resolve overlaps, regenerate the API and snapshots once, release
  notes and `CHANGELOG.md`, docs, memory `r9-status`, the full suite incl. `npm run e2e` and `npm run visual`.

Gates: an agent archives, flags and moves mail and the user undoes each from the activity log and from the mail
window's notice; a plug-in's mail change is undone the same way; an agent's event, contact and task create /
update / delete are undone from the activity log, and the user's own from the notice; undoing a change whose
invitations went out asks about an update; nothing claims an undo that does not exist; the About window shows the
version, build, components and licences and copies them, also in web mode, and opens from the account menu and
Settings → General → About; the rail's buttons show hover, pressed and selected states in every built-in theme
(the contrast guard passes) with the hand cursor; the account button matches them and is visible in High
contrast; only the selected rail button is a Tab stop; the fixed divider is gone; every suite green.

*Status (contract):* done (ADR 0259).

*Status (P1):* done (ADR 0260). An agent's or plug-in's mail write is one batch per call (`MailStep`s,
`Service::apply_mail_steps`), the user undoes any actor's batch; real-core tests in `mcp_mail.rs` and `m4a_wired.rs`.

*Status (P2):* done (ADR 0261). Calendar, contact and task writes record one change per request (schema v28),
`UndoPimChange` with the question when mail went out; `pim_undo.rs`, `mcp_pim.rs`.

*Status (P3):* done (ADR 0262). Undo in the MCP activity log and the plug-in activity view, the mail window's agent
notice, PIM Undo notices and the question window; e2e `r9-p3-*.spec.ts`.

*Status (P4):* done (ADR 0263). About Nail (dialog and Settings → General), the account menu
`context:nav-rail.account`, rail states / pill / one Tab stop / tooltip, the `cursor` token category, no fixed
divider; e2e `r9-p4-rail-about.spec.ts`, 36 new visual baselines.

*Status (integration):* done. The four packages rebased (ADRs renumbered 0260–0263); agent, plug-in and remote PIM
writes run through `pim::handle_as` with their actor (`pim::acts_as_actor`); `pim_change_parts.before` sealed at
rest; only agents and plug-ins join a quick second write into one PIM change (the user's create then delete within
2 s made Undo drop the event); PIM tool descriptions say what the user can undo; toolbars count their items' margins (the reader toolbar
overflowed once the divider was gone); rail and cursor tokens in `ui/src/theme/tokens.ts`; the shared e2e helper
`connectAgent`; fixtures, ts-vectors and the theme schema regenerated; 322 visual baselines updated (panes shifted by
the removed divider, rail states, About in Settings); release notes 0.8.14 and `CHANGELOG.md`.
*Status (review fixes):* done. A PIM undo checks each write in its own transaction (`UndoWrite`), so a sync or
another writer in between is never overwritten; an undo that stops after some writes stays undone. One window rule
for mail and PIM (`nail_store::undo_open` / `undo_until`); expired PIM changes are purged at start and daily and
with their collection. `z` undoes what the visible notice offers (an agent's or PIM change) and an agent's notice
clears the user's hidden last batch; mail and undo notices share one notice store (`ui/src/state/notice.ts`), one
`UndoToast` and one undo path (`undoChange`). An agent write that changed nothing is logged as "Nothing to change"
without an Undo. The undo window in MCP texts and Fluent comes from `MAIL_UNDO_SECS`; `SHORT_COMMIT_LEN` is
generated; release tag and page come from `scripts/lib/release-links.mjs`; development builds show no third-party
link; the activity log's Undo keeps the focus; the "All accounts" disk has a muted ring.
Follow-ups: `UndoMailAction` does not count messages skipped because they changed since (the log says only
"Undone."); a multi-change agent call whose later step fails reports only `left_out`; About has no Open button for
folders (no request opens a folder) and links third-party licences to the release page instead of listing them
(hidden for development builds);
Check for updates is hidden by `AboutFacts.host` rather than a `PlatformFeature`; the account menu has no Help yet
(F1 opens About); contact groups, merges, imports and invitation answers record no undo; a quiet undo cannot stop
a CalDAV server that schedules on its own from mailing a cancellation; the confirmation center shows no Undo for
approved writes (the activity log has it); the Linux and macOS readers in `desktop/about.rs` are checked only by
unit tests on Windows.
*Status (follow-up fixes):* done. One activity-log row undoes exactly one call: the MCP write path passes the change
a call's earlier requests recorded to its later ones (`joins`), and the 2 s time merge is gone (an agent's
`update_event` right after its `create_event` no longer joins the create, so undoing it keeps the event); the PIM
digest leaves out the iTIP `sequence` an undo's restore raises (undoing the update and then the create works).
The activity log's Undo cell shows "Undone." once instead of the state and the result; the Call cell has room
between the kind and the name (`mcp-audit.kind`). `send.spec.ts` waits for the Sent copy (local, then on the
server) with the send budget `SEND_TIMEOUT` instead of the 5 s default; the filing runs in the background after
"Message sent." (not reproduced in 40 runs under load; the failures came from full parallel runs).

### Wave R10 (right-click menus, junk filter on demand, folder actions)

The right-click menus brought to the level of established mail clients (a menu review against Outlook, Thunderbird,
Apple Mail and Gmail, 2026-12-02): the junk filter run on demand, Mark all as read and Empty Trash / Junk on folders,
menus for attachments, links, addresses and the composer, the calendar / contacts / tasks menus moved into
`layout.kdl`, plug-in menu entries at run time instead of frozen copies of the menu, and a menu editor. Release
0.8.15. Contract ADR 0264 (next free number).

#### Scope decisions for R10

- **Junk filter on demand:** `Request::RunJunkFilter { targets }` (list targets with `as_of` like `RunRules.list`,
  in parts, one undoable mail batch); uses the classifier without training, skips messages with a user verdict,
  moves or marks per `JunkSettings`, answers the counts; the actions `junk.run` (selection) and `junk.run-folder`
  are hidden until the classifier has its minimum training.
- **Folder actions:** `folder.mark-all-read` = `ApplyMailAction` with the folder's list target (one batch, Undo
  notice, no question; virtual folders too); `folder.empty` only on Trash / Junk roles: count via
  `ResolveMailTargets`, `ConfirmDialog` saying it is permanent, then `DeletePermanently` on the list (subfolders of
  Trash stay; backlog row); `folder.toggle-favorite` (edits the folder tree's `favorites`); `folder.properties`
  (counts, path, role, sync policy).
- **Mail menus (review's KDL):** the row and reader menus regrouped (reply | state | where | Find, Turn into, More
  submenus | plug-ins | select all); new `mail.open-window` (the reader pop-out generalised), `search.from-sender`,
  `search.same-subject`; the thread card menu gains Not junk, Turn into and Print; new menus
  `message-view.attachment` (`attachment.open`, `attachment.save`, `attachment.save-all`), new parts
  `message-view.link` (`link.open`, `link.copy`) and `message-view.address` (`address.compose`, `address.copy`,
  `address.add-contact`, `search.from-sender`) reported by the mail frame's script over its channel (ADR 0212),
  `composer` (send, save, attach | format submenu, preview, pop out | discard); the folder menu's `exchange.add-mailbox`
  goes (account menu has it), sync entries move to its end.
- **PIM menus in `layout.kdl`:** new parts `calendar.event`, `contacts.row`, `tasks.row` and the existing
  `calendar-list.calendar` get default menus; the TSX local items go; event: open, edit | accept, tentative, decline |
  duplicate, print | delete; contact: open, edit, new message, merge | export vCard | delete; task: edit, complete, due
  today | delete; calendar list: today's items as actions.
- **Plug-in entries:** a `slot "plugins"` node in every default context menu; commands whose manifest names that
  menu appear there at run time (by plug-in name, then manifest order; 1–2 entries inline, more in a submenu named
  after the plug-in; over 4 in total all in one "Plug-ins" submenu; at most 8 per plug-in and menu); install no
  longer writes menu placements into `layout.kdl` (existing user placements still work); a `hide
  "plugin.<id>.<cmd>"` node hides one.
- **Customize menus:** action `menu.customize` (argument: the menu), "Customize menus…" in the rail's View menu and
  the palette, Shift+right-click appends "Customize this menu…"; the editor shows the items (plug-in entries too)
  with checkboxes and drag order and writes a sparse override (only what differs from the default), so later
  default changes still arrive.
- **Release:** "Nail 0.8.15" in the release notes and `CHANGELOG.md` (slots prepared by the contract). The
  maintainer asked to implement, test, build and release without another question.

#### Packages of R10

- **Contract:** ADR 0264; `RunJunkFilter` request and answer; the new context parts in `CONTEXT_MENU_PARTS`; the
  layout schema's `slot` and `hide` menu nodes and the sparse menu override (nail-config, parsing + validation +
  `layout-reference.md`); `menu.customize` and the action ids above registered as stubs; the `slot "plugins"` node
  added to every default context menu; the mail frame's right-click report (link / address) shape; generated TS; UI
  mock answers; Fluent slots; release slots.
- **P1 — core (parallel):** `RunJunkFilter` in `nail-core` (junk / triage, list targets, batches, tests against
  demo-multi), plug-in placements at run time (`nail-plugins` manifest handling, install no longer writing menu
  placements, migration note), sparse menu overrides in `nail-config` (merge with defaults, `hide`), their tests.
- **P2 — UI mail menus (parallel):** the mail actions (`folder.*`, `junk.run*`, `mail.open-window`, `search.*`,
  `attachment.*`, `link.*`, `address.*`), the mail and composer menus in `layout.kdl`, the mail frame script's
  right-click report, Vitest and e2e `r10-p2-*.spec.ts`.
- **P3 — UI PIM menus (parallel):** `ui/src/features/pim` menus to `layout.kdl` parts, `event.*` / `contact.*` /
  `task.*` actions, the PIM menus in `layout.kdl`, Vitest and e2e `r10-p3-*.spec.ts`.
- **P4 — UI menu infrastructure (parallel):** `ui/src/features/menus` (the plug-in slot, `hide`, the menu editor,
  Shift+right-click, `menu.customize`), the View menu entry, plug-in manager wording, Vitest and e2e
  `r10-p4-*.spec.ts`, visual baselines of the editor.
- **Integration:** rebase, renumber ADRs, overlaps (`layout.kdl` menus, the action registry, shared ftl), API and
  snapshots once, release notes, docs, memory `r10-status`, the full suite incl. `npm run e2e` and `npm run
  visual`.

Gates: from a folder's right-click Mark all as read (undo restores), Empty Trash (asks, permanent), Run junk filter
(moves found junk, undo restores); right-click on an attachment, a link and an address in a mail offers their
actions; the calendar, contacts and tasks menus come from `layout.kdl`; a plug-in's command appears in a menu's
plug-in group without a layout write and can be hidden; the menu editor hides and reorders an item and the default
menu's later changes still arrive; every suite green.

*Status (contract):* done (ADR 0264). `RunJunkFilter` / `JunkRunResult` (the core answers `unsupported` until P1),
the five new context parts, `slot "plugins"` in every default context menu, `hide`, sparse menu changes
(`menu … extends="default" { hide; move }`, merged by `nail-config`; the editor's `CustomizeMenu` / `ResetMenu`
write-back refused until P1), the mail frame's `link` report shape (the script changes in P2), the new actions
registered disabled, the UI mock answers and the 0.8.15 release slots.

*Status (P1):* done (ADR 0265). `RunJunkFilter` in `nail-core` `junk_run.rs` (resolved like `ApplyMailAction`, in
parts, one `junk` batch, no training, user verdicts and `$Junk` / `$NotJunk` skipped; `is_ready` is the one readiness
rule of `classify`, `GetJunkStatus` and the run); install no longer writes menu placements; `CustomizeMenu` /
`ResetMenu` write sparse overrides with the fewest moves; unknown `hide` / `move` actions are layout errors.

*Status (P2):* done (ADR 0266). Folder menu (Mark all as read, Empty Trash / Junk, Run junk filter, favorites,
Properties), the regrouped mail menus, Open in new window (window `message`), Find from sender / same subject, the
attachment, link and address menus (the mail frame script reports the link), the composer menu.

*Status (P3):* done (ADR 0267). The calendar, contacts, tasks and calendar-list menus come from `layout.kdl`
(`menuSubjects.ts`), with Duplicate, Accept / Maybe / Decline (the whole series), New message, Due today and the
colour submenu.

*Status (P4):* done (ADR 0268). Plug-in commands fill `slot "plugins"` at run time (`pluginSlot.ts`),
Shift+right-click "Customize this menu…", the menu editor (`menu.customize`, window `menu-editor`, visual screen and
baselines).

*Status (integration):* done. The four packages rebased (ADRs renumbered 0265–0268); `LayoutPatch::SetWidgetOption`
makes `folder.toggle-favorite` work (every folder tree's `favorites=`); `ExportSource::Contacts` makes Export vCard…
work (the export wizard on the chosen contacts, one `.vcf`); PIM menus open through `features/menus`
`openTargetMenu` (Shift+right-click works there too); one layout writer `writeLayoutEdit` for the layout editor, the
toolbar customizer and the menu editor; the plug-in placement preview no longer proposes menu items; fixtures,
ts-vectors and the plug-in API reference regenerated; the `message` window's smallest size is 480×360 (its text
overflowed at 420 px); e2e specs that open moved menu entries go through the submenus (`chooseMenuItem`), the window
sweeps visit the `message` window; 24 visual baselines updated (the regrouped row menu and the menu editor that
lists it, every theme and density); release notes 0.8.15 and `CHANGELOG.md`. Follow-ups: the
`message` window shows only the message view (security badges, remote-content bar and junk verdict read the main
selection); Save all attachments asks once per file (a `SaveAttachments` request could take one folder); event
answers from the menu answer the whole series; `scheduling.*` still answer the selected message.

*Status (review fixes):* done. Undoing a junk filter run no longer untrains anything (the run has its own batch
kind `junk-run`, "Checked for junk"); plug-in entries in menus always show under their plug-in's name; the menu
editor's Move up / Move down pass separators, headings and submenu bounds (`CustomizeMenu.fixed_before`), so the
first item of a group moves into the group before; "Add to or remove from Favorites" names the favorite and its
direction ("Show “All inboxes” in Favorites", via the new state-aware `ActionHandler.label`) and puts a favorite
back at its default place; the junk run's skipped roles come from `JUNK_RUN_SKIPPED_ROLES`, the unread term from
`LIST_FILTER_TERMS`, the folder-tree kind and the account button part from one constant each; "Run junk filter on
this folder" acts on the shown list like the other folder actions; the composer's Open in new window entry,
Open in new window hidden inside a message window, Empty folder's toast counts messages, folder headings use the
role's name ("Inbox", not the server's "INBOX"). Follow-ups: the composer's Formatting submenu shows no current
mode (layout entries have no checked state yet); "Merge contacts" with one contact opens the duplicate search.

### Wave R11 (polish: stale notices, junk keywords, About, follow-ups, stable tests, README media)

Small fixes the maintainer saw after 0.8.15, the open R9 / R10 follow-ups, the flaky tests of `docs/backlog.md`
"Tests and flaky tests", and the README's pictures re-recorded at the end. Release 0.8.16 (the maintainer asked for
it). Contract ADR 0269 (next free number).

#### Scope decisions for R11

- **Stale notices:** a notice (toast) belongs to the view or window that raised it; switching views hides it (or
  ends it), and coming back does not bring an expired one back. One rule for every notice host.
- **System keywords are not tags:** IMAP system / client keywords (`$Junk`, `$NotJunk`, `Junk`, `NonJunk`,
  `$Phishing`, `$Forwarded`, `$MDNSent`, `$SubmitPending`, `$Submitted` and the like — one list, one source of
  truth in the core) are never shown or offered as tags (rows, reader, tag pickers, search suggestions, rules
  values, MCP / plug-in tag reads); they keep working internally. Existing stores need no migration if the
  filtering happens where tags are read; decide in the ADR.
- **About: "Send to → Mail recipient":** the row uses the same real registration check as Settings → Default apps
  (`default_apps.rs` `mapi_status`: registered DLL, default mail client) — one source; the installer flag goes or
  is only an input to it. The row appears only where the `simple-mapi` platform feature exists and the facts are
  known (never in web mode or on Linux / macOS).
- **About follow-ups (R9):** Open buttons for the install and data folders (a core request that opens only those
  known folders, desktop only); third-party licences listed in the app (generated at build time from the release's
  SBOM / dependency data, no network), with the release page as fallback for development builds.
- **Undo in the confirmation center (R9):** approved writes show Undo there like in the activity log (one shared
  component).
- **Save all attachments (R10):** one folder pick, all files saved there (core request `SaveAttachments`; name
  clashes get a suffix).
- **Stable tests:** every "Flaky: …" row of `docs/backlog.md` fixed at its cause (no blind timeouts, retries or
  skips; product races fixed with a regression test), plus the ones seen in R9 / R10 runs (`send.spec.ts`,
  `vault-recovery.spec.ts:42`, `desktop-health.spec.ts:42`, the WebKit `mail-links` / `p3-card-height` /
  `remote-content` load failures); each fixed test ten runs in a row under parallel load. Rows that cannot be
  reproduced stay with a note.
- **README media:** `npm run readme:media` re-records the README's GIFs and stills in `docs/media` after the UI
  changes of R9–R11 (rail, account menu, About, menus, undo notices); reviewed before commit.
- **Release:** "Nail 0.8.16" in the release notes and `CHANGELOG.md`.

#### Packages of R11

- **Contract:** ADR 0269; the system-keyword list in the core (and how tag reads filter it); the
  `MapiClientStatus` reuse in `InstallationInfo` / About facts; the `OpenKnownFolder` (or similar) and
  `SaveAttachments` requests; the third-party licence data shape; generated TS; mock answers; release slots.
- **P1 — core (parallel):** the keyword filter everywhere tags are read (store / core / MCP / plug-ins / search
  suggestions / rules values), the MAPI status unification (`app/src-tauri` `install.rs` / `default_apps.rs`),
  `OpenKnownFolder`, `SaveAttachments`, the licence data generated at build time (`scripts/` release tooling or a
  build script), Rust tests.
- **P2 — UI (parallel):** the notice ownership rule, the About rows (MAPI row rule, Open buttons, the licences
  list), Undo in the confirmation center, Save all into one folder, Vitest and e2e `r11-p2-*.spec.ts`.
- **P3 — stable tests (parallel):** the flaky rows and the R9 / R10 flakes: e2e specs and `e2e/support`, the
  flaky Rust tests' files and the races they expose (product fixes coordinated with P1 / P2 in the report),
  `scripts/` test tooling.
- **Integration:** rebase, renumber ADRs, overlaps, API and snapshots once, release notes, docs, memory
  `r11-status`, the full suite incl. `npm run e2e` and `npm run visual`, then `npm run readme:media` and a review of
  the new media before committing them.

Gates: a notice does not follow the user into another view; no `$Junk` / `$NotJunk` (or other system keyword)
chip or tag anywhere; About's "Send to" row matches Settings → Default apps on Windows and is absent in web mode;
About opens the install and data folders and lists the third-party licences; Undo works from the confirmation
center; Save all saves every attachment into one chosen folder; the flaky rows are fixed or noted; the README media
show the current UI; every suite green.

*Status (contract):* done (ADR 0269). `nail_api::keywords` (one list, filtered where tags are read; generated
`SYSTEM_KEYWORDS`, vectors `keywords.json`); `InstallationInfo.mapi` is the Default apps check, read live by the
desktop host, and About's row follows it (only with `simple-mapi`); `OpenKnownFolder`, `SaveAttachments` (the core
answers `unsupported` until P1) and `GetThirdPartyLicences` (answers `null` until the build embeds the list);
mocks, texts and the 0.8.16 release slots.

*Status (P1):* done (ADR 0270). The core filters system keywords from every tag it answers (`user_tags.rs`
`strip_response` on `Service::handle` / `handle_remote` / MCP search; suggestions, rule values, plug-in and MCP
reads) and tag writes leave them alone; `OpenKnownFolder` (install, data, logs), `SaveAttachments` (numbered names,
nothing overwritten), the third-party licence list generated at build time (`scripts/third-party-licences.mjs`,
`NAIL_THIRD_PARTY_LICENCES`, `nail-build-info`); MAPI facts pinned by Tauri host tests.

*Status (P2):* done. Notices belong to their view (`state/notice.ts` `useNoticeOwnership`); About's Open buttons
(desktop) and the searchable third-party licences window (release page as fallback, development builds too); Undo
in the confirmation center (`ChangeUndoControl`); Save all into one folder; the mock filters system keywords.

*Status (P3):* done (ADR 0271). Fixed: WebKit budgets (`WEBKIT_SLOWDOWN`), own budgets for setup and sweep steps
(`withOwnBudget`), the desktop-health reconnect, desktop-m5c pop-out and resize waits, frame-measured before hover.
Load tool: `scripts/stress.mjs`. The notification-texts hang, the Exchange categories test, the lost start-up
asset, the failed-operations count and the connection-log step stay in `docs/backlog.md` with what was tried.

*Status (integration):* done. ADRs renumbered 0270 (P1) and 0271 (P3). The confirmation center finds an approved
write's log entry exactly: MCP audit entries carry `confirmation_id` (store schema v29), replacing the UI's
name-and-time lookup. Two flakes P1 saw were fixed at their causes: a replay pass cancelled mid-claim left the op
`in_flight` (product race in `nail-store` `queue.rs`, regression test) and an MCP test read events before the
broker emitted them. The rules mock skips Tag / Untag on system keywords like the core. Follow-ups: rule conditions
still test the raw keyword set (a hand-written `tag "$Junk"` matches; pickers never offer it — decide whether
conditions ignore them too); a future caller of `search_with` that returns summaries must call
`user_tags::strip_response`; a desktop test hook for `PickPath` and the folder opener so desktop e2e can cover
Save all and About's Open buttons; a visual screen of the licences window once a release build carries the list;
notices raised in a window end with the view switch, not when the window closes (revisit on request). The README
media in `docs/media` are re-recorded with the current UI (the safety scene opens Show source from the card menu's
More submenu since R10).

*Status (review fixes):* done. The snooze keyword in the system-keyword list comes from `triage::SNOOZE_KEYWORD`;
`nail_api::keywords::retain_user_tags` is the one in-place filter (core and MCP). An unnamed attachment is saved and
opened under one name, `nail_api::domain::attachment_file_name` (`attachment`, then `attachment (2)`; ported for the
mock, pinned by `attachments.json`). The palette lists entries that run the same command once with every key
(`view.calendar` and `pim.calendar.open`; `calendar.calendars` is now a layout alias of `pim.sources`); the two
different "Select all" commands remain (backlog). About opens at 500 × 600 so High contrast shows the links in web
mode (e2e). An Undo in the activity log or the confirmation center ends the undo notice offering the same change.
The SBOM and the licence list also walk `nail-mapi` (NailMapi.dll). The README calendar still is taken with the
pointer parked (no rail tooltip); calendar and palette media re-recorded.

### Wave R12 (mail and sending gaps before v1.0)

The mail and sending items of `docs/backlog.md` (the former sections "Mail and conversations" and "Composer and
sending", now partly under "Before v1.0"). Contract ADR 0272 (next free number).

#### Scope decisions for R12

- **Partial sends:** a message whose visible copy went out but a Bcc copy failed never sends the visible copy again;
  the send records which copies (visible, each Bcc) went out, a retry sends only the missing ones, and the user sees
  which recipients did not get it.
- **Snooze across installations:** two installations on one account never wake each other's snoozed mail; each
  snooze is tied to the installation that set it (or the snooze state moves to the server in a form both read;
  decide in the ADR), and mail snoozed elsewhere stays hidden until its own time.
- **Printing HTML mail:** Print and Save as PDF render HTML mail as the reader shows it (remote content as allowed for
  that message, inline images, no scripts), on the desktop and in web mode (the browser's print).
- **Tag line facts:** `MessageSummary` carries the attachment count, an invitation marker and the warning state for the
  row's tag line (store migration); the list shows them without loading the message.
- **Tag states for a whole list:** the label / category window shows checked, mixed and unchecked tag states when the
  whole list is selected (list targets with the `as_of` mark, counted in the core).
- **Link actions in the reader:** plug-in link actions (`LinkActionMenu`) reach links inside the sandboxed mail frame
  through the frame's menu report (ADR 0212 channel, the R10 link menu); check what R10 already covers.
- **Checks:** plain text in High contrast at 1280 px (no double wrap of 72-character lines) and forwards of HTML mail
  with inline images (previews load); fix what is still broken, drop what is not.

#### Packages of R12

- **Contract:** ADR 0272; the send-copy state and the partial-send answer; the snooze ownership rule; the new
  `MessageSummary` fields and the migration number; the list tag-state request and answer; the print render request;
  generated TS; mock answers; release slots "Nail 0.8.17".
- **P1 — core list and tags (parallel):** the summary fields with the store migration and their sources in every
  engine, the list tag-state counts, Rust tests.
- **P2 — core sending and snooze (parallel):** partial sends (queue, SMTP and API engines), snooze per installation,
  Rust tests incl. real-core round trips against the mock servers.
- **P3 — printing and forwarding (parallel):** HTML print / PDF in the desktop shell and web mode, forwarded HTML with
  inline images, Rust / Vitest / e2e tests.
- **P4 — UI (parallel):** the tag line in rows, tag states for the whole list, the partial-send notice, link actions
  in the reader, plain text in High contrast; Vitest, e2e `r12-p4-*.spec.ts`, visual baselines for intended changes.
- **Integration:** rebase, renumber ADRs, overlaps, API and snapshots once, release notes, backlog rows removed,
  memory `r12-status`, the full suite incl. `npm run e2e` and `npm run visual`.

Gates: a failed Bcc copy never resends the visible copy; snoozed mail of another installation stays snoozed; HTML
mail prints and saves as PDF as shown; rows show attachment / invitation / warning facts from the summary; the tag
window shows states for a whole list; plug-in link actions work in the reader; every suite green.

*Status (contract):* done (ADR 0272). `SendCopy` per copy on `OutboxEntry` / `SendStatus` (store v31), the retry
rule (only copies not `sent`), `RetrySend` / `DismissSend`; the snooze wake time as the system keyword
`$NailSnoozeUntil-<seconds>` (any installation wakes it, the sweep spares it); `SummaryFacts` (`attachment_count`,
`invitation`, `warning`) on message and conversation summaries (store v30); `GetTagStates` (`TagStateCounts`,
vectors `tag-states.json`); `GetPrintMessage` (a self-contained print body rendered in a shadow root). The core
answers the four new requests `unsupported` until the packages land; R10 offers placed plug-in commands in the link
menu but not `linkActions` (P4). Mocks, texts, the `sending` UI slot and the 0.8.17 release slots.

*Status (P1):* done (ADR 0272 §3). Every engine stores the facts through `ingest::summary_facts` (the invitation
from `nail_itip::find_itip`, as on the invitation card); headers-only rows and encrypted mail store header facts
only; rows from before v30 are filled once at start-up from their stored bodies (`ingest::backfill_facts`).
`GetTagStates` resolves targets like a tag change (shared helpers in `mail_actions.rs`) and counts in one store
query.

*Status (P2):* done (ADR 0273). Copies are recorded before and after each one goes out; a retry sends only the
missing copies, a refused copy no longer stops the others, and the once-only steps (Sent copy, answered flag,
draft deletion, on-send rules, `message.sent`) run with the first copy out. Snoozes set the wake-time keyword;
every installation follows the others' snoozes and new times, and the sweep spares mail with the keyword. Two
real cores against one mock IMAP server never wake each other's mail (`tests/snooze_restart.rs`).

*Status (P3):* done (ADR 0274). `GetPrintMessage` renders the reader's HTML self-contained; the print view shows it
in a shadow root and reports ready after every image decoded; desktop PDF and web print alike. Forwards were
broken (inline images lost their `Content-ID`) and are fixed.

*Status (P4):* done (ADR 0275). Tag line wording, `GetTagStates` in the label / category windows, the partial-send
notice in the outbox and the status bar, plug-in link actions in the reader's link and address menus, and plain
text in High contrast (it still wrapped twice at 1280 px; now reflowed where a hard line does not fit).

*Status (integration):* done. ADRs renumbered 0273 (P2), 0274 (P3), 0275 (P4); ADR 0272 records P1's backfill and
the one facts function. A known attachment count of 0 hides the attachment tag, an unknown one keeps the marker.
A new forward with inline images is saved once so the composer previews them. The mock echoes a given `as_of`
like the core; the TS reading of send copies is pinned by vectors `send-copies.json`; demo controls `smtp-reject` /
`smtp-accept` and e2e `r12-p4-sending` cover a partly sent message end to end. `copy_attachments` lost its
always-true parameter. Follow-ups (in `docs/backlog.md`): headers-only rows from the server's structure (IMAP
`BODYSTRUCTURE`, Graph / EWS fields), list-aware wording and an error line in the Gmail / Exchange label windows,
`format=flowed`, one Message-ID across send retries, `PERMANENTFLAGS` for the IMAP keyword check, two
installations waking at once, empty wake-time labels and categories.

*Status (review fixes):* done. Side effects of a sent message (Sent copy, answered flag, on-send rules) are owed
once any copy went out and claimed once (store v33), so a crash during the Bcc copies or a refused visible copy no
longer loses them (`RetrySend` and `DismissSend` run them). Every Snoozed folder of Nail that holds wake-time mail
is hidden and followed (store v32 `snoozed-other` marks), so two installations that picked different folders
still follow each other; snoozes from before R12 get their wake-time keyword at the first poll after a start. The
facts backfill runs to its end once (encrypted rows are not parsed at every start). The print body drops images
left without a source; the tag windows name a selection; quoted plain text reflows within its quote level; a
plain-text forward no longer marks its copied images "in text" and names them with an extension. The copy-recipient
rule is pinned by vectors.

### Wave R13 (small visible fixes before v1.0)

The "Small visible fixes" of `docs/backlog.md` "Before v1.0" (all but the MAPI registry values, which need a real
`mapi32.dll`), plus two R12 follow-ups. Contract ADR 0277 (next free number).

#### Scope decisions for R13

- **System keywords in rule conditions:** conditions ignore system keywords (`$Junk`, `$NotJunk`, the snooze
  wake-time keyword, …) like the pickers and the tag line do (ADR 0270); a hand-written `tag "$Junk"` condition no
  longer matches, and the rule check reports it.
- **Login throttle window:** counts from the last failure, so a short window (hours) is possible; the default stays
  as it is unless the ADR finds a reason to change it.
- **Composer instances:** `defaults/layout.kdl` alone gives the composer's `instances`; no second default in code.
- **Free-time days:** the free-time view lists the days the core cuts (the preferences' work days), not the locale's
  weekend.
- **Recent mail on the contact card:** refreshes when new mail arrives.
- **Palette:** the two "Select all" commands get names that tell them apart.
- **Ungranted account in a picker:** a folder of an account that is no longer granted shows a readable name, never
  its id.
- **Settings drafts:** the contact groups window guards the unsaved "New group" name on close.
- **Event editor date line:** no gap beside the time-zone select for short dates; the responsive check covers a
  short and a long date.
- **Label window units:** the window names what it changes in the list's own units (conversations or messages);
  check what R12's review fixes already cover.
- **`format=flowed` in the reader:** plain text sent as `format=flowed` (with `DelSp`) is joined at soft breaks
  before the reader's reflow; fixed text keeps its lines.

#### Packages of R13

- **Contract:** ADR 0277; the rule-condition keyword rule and the rule check's warning; the throttle record (last
  failure) and any migration number; how the plain body carries its flowed state to the UI (API field, generated TS,
  mock); release slots "Nail 0.8.17" stay.
- **P1 — core (parallel):** rule conditions, the throttle window, the composer instances default, `format=flowed`
  decoding, any core part of the free-time days and recent mail events; Rust tests.
- **P2 — UI (parallel):** free-time days, recent mail refresh, palette names, picker chips, the contact groups close
  guard, the event editor date line, label window units, the reader's flowed text; Vitest, e2e `r13-p2-*.spec.ts`.
- **Integration:** rebase, renumber ADRs, API and snapshots once, release notes, backlog rows removed, memory
  `r13-status`, the full suite incl. `npm run e2e` and `npm run visual`.

Gates: `tag "$Junk"` conditions no longer match and are reported; the throttle counts from the last failure; one
composer `instances` default; flowed mail reads as paragraphs; each UI fix has an e2e or Vitest check; every suite
green.

*Status (contract):* done (ADR 0277). Conditions ignore system keywords through `keywords::is_system_keyword`;
the rule check's issue `rule-issue-system-keyword` (no API change). The throttle counts address and account keys
from `last_failure_at` (global pairing key from the first failure), no migration, default window 7 days with
`window_secs > max(max_delay_secs, max_lockout_secs)`. The composer registration no longer repeats `instances`
(done). Flowed text is decoded in `nail-mime` (new `flowed` module shared with the `nail-compose` encoder), no API
field. Free-time days, recent mail and picker names need no core change. Theme block `R13 P2`; release notes and
changelog items written.

*Status (P1):* done (ADR 0277). A system-keyword `tag` condition (also the legacy `Junk`) is refused when the rule is
compiled (`rule-issue-system-keyword`); `nail_store::ThrottleWindowFrom` picked by `ThrottlePolicy::window_of`;
`nail_mime::flowed` decodes flowed parts in `body_text` and gives the encoder its rules (the round-trip test found
and fixed a lost leading space when a long line was wrapped). The composer default and the free-time / recent-mail
items needed no core change.

*Status (P2):* done (ADR 0277). Free time lists the preferences' work days (one `weekdayOf`); recent mail refreshes
on `MailChanged` / `NewMail`; the list command is "Select all in list"; picker chips name folders of every account;
the groups window guards a typed new group name; the time-zone chip of the compact editor fills its line
(`lookStyle.ts`, not `theme.kdl`: the PIM skin owns the part); label windows name the selection in list units;
Vitest pins that decoded flowed text passes the reflow unchanged. e2e `r13-p2-fixes`, `r13-p2-event-dates`.

*Status (integration):* done. Both branches rebased cleanly; no package ADRs (the integration notes are in ADR
0277); the empty theme block was removed; backlog rows of "Small visible fixes" and the flowed / label-wording
follow-ups removed. Follow-ups (in `docs/backlog.md`): the Busy / Free select at narrow widths, previews of flowed
mail ingested before R13, an error line for a failed `GetTagStates`, shared PIM e2e helpers, the flaky MCP mail
search total and own-draft-copy tests.

*Status (review fixes):* done (ADR 0277 integration notes). `query "tag:$Junk"` is refused like `tag "$Junk"`;
the flowed encoder never writes a lone `--` as a soft line; free-time paging follows the shown range with any
work days, and the calendar views share `calendarViewOptions`; one `isWorkingDay`; the groups close question
names a typed new group; the palette shows Meta chords only on macOS.

### Wave R14 (small follow-ups of R8–R13)

Small rows of `docs/backlog.md`: the R12 / R13 mail follow-ups, five small UI rows and two flaky tests. Contract ADR
0278 (next free number).

#### Scope decisions for R14

- **Label windows: failed tag states:** a failed `GetTagStates` shows an error line in the Gmail / Exchange label
  windows (like the other tag windows), never all boxes unchecked without a word.
- **Message-ID across send retries:** the Message-ID is stored with the outbox entry when the message is first built;
  a retry reuses it, so every copy of one message carries one Message-ID.
- **Snooze keyword support on IMAP:** the sweep reads `PERMANENTFLAGS` (`\*` or the keywords themselves) to decide
  whether the server keeps keywords; the guess from other messages goes.
- **Two installations waking at once:** a wake write for a message the other installation already moved counts as
  done, not failed (test with two cores against one mock server).
- **Wake-time labels and categories:** Gmail labels and Exchange categories of past wake times that no message
  carries any more are removed by the sweep.
- **Previews of older flowed mail:** previews and search entries of `format=flowed` mail stored before R13 are
  rebuilt once (a backfill like R12's facts backfill, run to its end once).
- **Busy / Free select:** no `undersized-control` in the compact event editor at any width.
- **Palette key names on macOS:** the meta chord reads "Cmd" on macOS (`$os` selection, the viewer's system in web
  mode; decide in the ADR).
- **Gmail API in the server editor:** the account setup's server editor offers "Gmail API" as a protocol.
- **Focused Inbox:** the switch is kept per account across sessions (a UI state or preference, decide).
- **Colours picked in Nail:** a colour typed into "Other colour" is recorded as picked and kept as it is.
- **Flaky tests:** `m1b` `nails_own_draft_copy_continues_its_draft` (the Drafts sync importing Nail's own copy before
  the upload records it) and `mcp_mail` `read_tools_answer_like_the_core_and_hide_what_the_grant_leaves_out` (search
  `total` under load): find the cause and fix the code or the test.
- **Shared e2e helpers:** open a contact card and set the calendar's work days from `e2e/support`; the specs that
  have their own steps use them.

#### Packages of R14

- **Contract:** ADR 0278; the outbox Message-ID field and any store migration number; the label window error state;
  the Focused Inbox and picked-colour storage; the macOS key name rule; generated TS and mock answers; release slots
  "Nail 0.8.17" stay.
- **P1 — core mail (parallel):** Message-ID across retries, `PERMANENTFLAGS`, two installations waking, wake-time
  label clean-up, the flowed preview backfill, the two flaky core tests; Rust tests incl. mock-server round trips.
- **P2 — UI (parallel):** label window error line, Busy / Free select, macOS key names, Gmail API choice, Focused
  Inbox, picked colours (UI and any core settings part), shared e2e helpers; Vitest, e2e `r14-p2-*.spec.ts`.
- **Integration:** rebase, renumber ADRs, API and snapshots once, release notes, backlog rows removed, memory
  `r14-status`, the full suite incl. `npm run e2e` and `npm run visual`.

Gates: a retried Bcc copy carries the first Message-ID; keyword support comes from `PERMANENTFLAGS`; two
installations waking one message leave no failed operation; empty wake-time labels go; old flowed previews read as
paragraphs; the UI rows each have a Vitest or e2e check; every suite green.

*Status (contract):* done (ADR 0278). Store v34 `outbox.message_id` (`Store::claim_outbox_message_id`: the first
build's id for every copy and retry) and v35 `folders.keeps_keywords` (IMAP `PERMANENTFLAGS` with `\*`; the sweep
relies on it only); wake writes for mail another installation moved count as done; wake-time labels / categories
older than `WAKE_LABEL_GRACE_SECS` (24 h) that no message carries are deleted by the sweep; flowed preview
backfill marker `mail.flowed-previews-backfilled` (`nail-store` `flowed_backfill.rs`). UI: `tag-states-failed`
with every box mixed; UI-state key `exchange.focused-inbox-off` (`UI_STATE_FOCUSED_INBOX_OFF`);
`CalendarSettings.color_picked` (no migration); `context-menu-key-meta` selects on the viewer's `$os` (Cmd on
macOS). Theme block `R14 P2`; release notes and changelog items written.

*Status (P1 core mail):* done (ADR 0279). `outbox::entry_message_id` claims the entry's Message-ID; the builders
take the claimed id. `FolderStatus::keeps_keywords` is learned by one SELECT of each hidden Snoozed folder (an
EXAMINE without `\*` = unknown); the poll also sweeps when a hidden folder becomes sweepable. The wake-label
clean-up (`gmail::delete_empty_wake_labels`, `exchange::delete_empty_wake_categories`) waits for a complete listing
(Gmail `history_id`, Exchange `last_sync_at`). No replay change was needed for two installations waking one
message: every engine already treats a write for a message that is gone as done (now pinned by tests). The m1b
draft flakes had two code causes: APPEND dropped `\Draft`, and the server copy's link was written after the copy
(`composer::record_draft_copy` writes it first). The `mcp_mail` flake was the index still growing; the test now
waits for a stable total. `ingest::backfill_flowed_previews` runs from `run_maintenance`.

*Status (P2 UI):* done (ADR 0280). Label windows show `tag-states-failed` with every box mixed; Busy / Free carries
`data-width="content"`; `useKeyLabel()` formats bindings for the viewer's system; the account setup offers the
Gmail API only when discovery proposed it (the UI writes no Gmail host of its own); Focused Inbox in
`features/exchange/focusedInbox.ts` through the shared `writeUiState`; `colorPicked` / `formColor` for picked
colours; e2e helpers `support/pim.ts`, `support/palette.ts`, `sweepEditorLayout`.

*Status (integration):* done. The core stores calendar settings by the one picked-colour rule
(`CalendarSettings::stored` / `is_color_picked`); the `calendar-colors` test vectors pin the UI's `colorPicked`
to it; the empty `R14 P2` theme block was removed. Follow-ups in `docs/backlog.md`: the Gmail API choice for
every new IMAP / POP3 account (generate `GMAIL_API_HOST`), Exchange snooze into a hidden folder that is never
created, IMAP servers without `PERMANENTFLAGS`, keywords on APPEND; flaky rows for load flakes seen in R14.

*Status (review fixes):* done. The flowed preview backfill records its last finished batch
(`mail.flowed-previews-resume`), commits each batch's search entries and runs after a search index rebuild.
`EditDraftMessage` waits while a draft's server copy is replaced (`draft_copies`), so neither copy becomes a
second draft. Server flags in core tests come from `Multi::server_flags_of` / `json_flags` only; the e2e palette
opens through `openPalette`. Theme: the Focused Inbox switch is filled while on, and the automatic-replies banner
uses `selection-fg` (pinned for every part on the selection colour). The Exchange calendar group's empty name is
left for a later wave: the core lists no PIM source for Exchange accounts (backlog row).

### Wave R15 (R14 follow-ups that touch data)

The rows R14 added to `docs/backlog.md`. Contract ADR 0281 (next free number).

#### Scope decisions for R15

- **Snoozes across restarts:** find out whether a snooze set just before Nail stops can be lost (the message row
  missing after the restart in `snooze_restart`); if it can, fix the core so a snooze survives any stop, with a test
  that stops at each step. The test's wait for the queue stays only if the cause is in the test.
- **Exchange snooze folder:** snoozing Exchange mail creates the hidden Snoozed folder on the server when it is
  missing (as `ensure_snoozed_folder` does on IMAP), for Graph and EWS; mock tests.
- **IMAP servers without `PERMANENTFLAGS`:** no `PERMANENTFLAGS` on SELECT means all flags persist (RFC 3501);
  `keeps_keywords` is then known, the repeated SELECT goes and the sweep runs.
- **Keywords on APPEND:** APPEND carries the message's keywords where the target keeps them; mail copied or moved
  between accounts keeps its tags (IMAP keywords, Gmail labels, Exchange categories as each target stores tags);
  system keywords stay out.
- **Exchange calendar group name:** `ListPimSources` lists the Exchange account's source, so the calendar list names
  the group and its "Add to …" button.
- **Gmail API for every new account:** `GMAIL_API_HOST` is generated into `constants.ts`; the server editor offers the
  Gmail API for every new IMAP / POP3 account.
- **Flaky e2e under sweep load:** find why `r13-p2-fixes` (groups close question, recent mail) and the `a11y-windows`
  high-contrast theme editor step fail next to the long sweeps; fix the cause, not the timeout.

#### Packages of R15

- **Contract:** ADR 0281; the snooze-restart finding (cause, what can be lost); the Exchange Snoozed folder rule; the
  `PERMANENTFLAGS` default; how tags travel with copied mail per target engine; the Exchange PIM source; the
  generated Gmail host constant.
- **P1 — core (parallel):** the snooze-restart fix, the Exchange Snoozed folder, the `PERMANENTFLAGS` default, keywords
  on APPEND and tags across accounts, the Exchange PIM source; Rust tests incl. mock-server round trips.
- **P2 — UI and e2e (parallel):** the Gmail API choice for every new account, the calendar group name from the
  source, the e2e flakes under sweep load; Vitest, e2e.
- **Integration:** rebase, renumber ADRs, API and snapshots once, release notes, backlog rows removed, memory
  `r15-status`, the full suite incl. `npm run e2e` and `npm run visual`.

Gates: no snooze lost across a stop; Exchange snoozes work against the mock servers; servers without
`PERMANENTFLAGS` get the sweep; tags survive a cross-account copy and move; the Exchange calendar group has its name;
the e2e flakes have a found cause; every suite green.

*Status (contract):* done (ADR 0281). The snooze-restart flake reproduced without the R14 queue wait (28 of 128
parallel runs): the snooze poll forgot a snooze whose record was stored before its hiding writes were queued; the
wake folder is lost, and on a server that drops keywords the mail stays hidden. P1 makes snoozing one store
transaction. `carried_tags` / `TagTarget` and `is_imap_keyword` in `nail_api::keywords`;
`ExchangeMailEngine::hidden_folder` slot; `GMAIL_API_HOST` generated into `constants.ts`. Release notes and
changelog items written.

*Status (P1 core):* done (ADR 0282). Snooze records are stored in the transaction that queues their hiding writes
(`triage::snooze_in_tx` via `Store::snooze_hidden` and `MailBatchPlan::snoozes`); the R14 queue wait in
`snooze_restart` is gone, and `a_snooze_survives_a_stop_at_each_step` stops Nail at each step. Exchange snoozes find
or create the hidden Snoozed folder (Graph `isHidden`, EWS `PR_ATTR_HIDDEN`); wake times go to Exchange as
categories. A SELECT without `PERMANENTFLAGS` keeps keywords. Tags travel with moved and copied mail (IMAP keywords,
Gmail labels, Exchange categories). `ListPimSources` lists `exchange:<account>`.

*Status (P2 UI and e2e):* done (ADR 0283). The server editor offers the Gmail API for every new account; calendar
groups fall back to the account's name. The three load flakes had causes: the groups test read the New group field
before the core answered (now held back on every run with `slowAnswers`); the contact card missed mail announced
during its first `Search` (TanStack Query keeps a first fetch on invalidate; `invalidateWhileLoading` fixes it) and
mail delivered during start-up waited for the first sync pass (`waitUntilWorkWatches`); the sweep's first load
waited 5 s and `DuplicateTheme` took up to 4 s under load (sweep-step deadline).

*Status (integration):* done. Follow-ups in `docs/backlog.md`: tags on moves inside one Exchange account and on rule
copies into Gmail / Exchange; the extra Exchange folder listing while no Snoozed folder record exists; inbox before
the first full pass; a shared `invalidateWhileLoading` for every event-driven invalidation (and the groups field
nit); the settings save under load and specs still opening with a 5 s wait; one timeout of the updated meeting
request in `tests/scheduling.rs` (not reproduced in 16 loaded runs).

*Status (review fixes):* done. Carried tags never fail a copy or move: an IMAP `APPEND` the server refuses with
the keywords is sent again without them, and Gmail labels or Exchange categories that are refused are logged
while the copy stands (mock tests that refuse each). `carried_tags` uses each target's own name rule
(`gmail::is_label_name`, `exchange::is_category_name`). The Gmail API incoming server has one definition
(`gmail::incoming_server`, generated as `GMAIL_INCOMING_SERVER`). `DuplicateTheme` was slow because every theme
write re-checked all built-in themes; the catalog checks them once (145 ms to 38 ms in debug); the sweep's
theme step keeps its sweep-step deadline (recorded decision, ADR 0283 §7). The calendar list scrolls instead of drawing over "Due this week", an
Exchange group shows no "Add to …" menu, the setup's proposals stay unmarked beside an edited protocol, and e2e
`icalTime(…, "local")` uses the local wall-clock time.

## 11. Later milestones (outline; each gets a detailed section before it starts)

- **M2:** detailed in section 7.
- **M3:** detailed in section 8.
- **M4:** detailed in section 9. After v1.0: curated plug-in / theme gallery, macOS and Linux, mobile apps, German translations (see `docs/backlog.md` for parked items).

## 12. How milestones are executed (orchestration)

Agents: Opus 5.5 at medium effort, coordinated by a workflow. M0 ran as the sequence below; each M1 wave uses the same shape (contract, then parallel packages in disjoint directories, then integrate, two reviews, fix and an independent verify).

1. **Scaffold** (1 agent, sequential): WP0 incl. contract; commits.
2. **Build** (4 agents in parallel, disjoint directories, separate cargo target dirs, no git writes): WP1 · WP2 · WP3 · WP4.
3. **Integrate** (1 agent): WP5 + WP6 + WP7; runs the full test suites; commits.
4. **Review** (2 agents in parallel): correctness/security review and design-conformance/test-coverage review against this plan.
5. **Fix** (1 agent): fixes confirmed findings, re-runs everything, commits.
6. **Verify** (1 agent): clean full run of all suites and the M0 gate checklist; reports status.
