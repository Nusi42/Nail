# 0269 — R11 contract: system keywords, About's facts, known folders, Save all, licences

Status: accepted (2026-12-02)

## Context

After 0.8.15 a few rough edges remained (`docs/plan.md` section 10, wave R11): IMAP system keywords such as
`$Junk` and `$NotJunk` appeared as tag chips; About's "Send to → Mail recipient" row read the installer's flag
(`InstallationInfo.mapi_installed`) instead of the registration Settings → Default apps checks, and showed even
in web mode, where Simple MAPI does not exist; About had no Open buttons for its folders and no licence list of
its own; "Save all attachments" asked for one file after the other. This ADR fixes the shapes the R11 packages
(P1 core, P2 UI, P3 stable tests) build against.

## Decision

### System keywords are not tags (`nail_api::keywords`)

1. **One list.** `SYSTEM_KEYWORDS` holds the IMAP system and client keywords: the junk verdicts (`$Junk` /
   `$NotJunk` = `triage::JUNK_KEYWORD` / `NOT_JUNK_KEYWORD`, `$Phishing`), the legacy verdicts of older clients
   (`Junk`, `NonJunk`, `NotJunk`), the message state of the IANA "IMAP and JMAP Keywords" registry (`$Forwarded`,
   `$MDNSent`, `$SubmitPending`, `$Submitted`) and the registrations since (`$Important`, `$AutoSent`,
   `$CanUnsubscribe`, `$Unsubscribed`, `$Muted`, `$Followed`, `$Notify`, `$Imported`, `$IsTrusted`, `$Memo`,
   `$HasMemo`, `$HasAttachment`, `$HasNoAttachment`, `$Snoozed`) and Apple Mail's flag colour bits
   (`$MailFlagBit0`–`2`). `is_system_keyword` compares ASCII case-insensitively (IMAP keywords do);
   `user_tags` filters a keyword set down to the tags. The list is generated for the UI (`SYSTEM_KEYWORDS` in
   `constants.ts`); the rule is ported as `ui/src/api/keywords.ts` (`isSystemKeyword`, `userTags`) and pinned by
   the ts-vectors file `keywords.json`.
2. **Filtered where tags are read, no migration.** The store keeps keywords as they arrive (sync compares the
   server's set with it). Every read that shows or offers tags filters with `user_tags`: `MessageSummary.tags`
   and the conversation and reader answers, the tag lists and `SuggestValues` / search suggestions, rule values,
   MCP and plug-in tag reads, the mock core's answers. Readers that need the raw set (the junk classifier's
   verdicts, the junk run, sync, the mail actions that set them) keep reading it unfiltered. Stores written
   before R11 therefore need nothing.
3. **Tag writes never touch them.** A tag change sent by a client, an agent, a plug-in or a rule
   (`FlagChange.add_tags` / `remove_tags` of `UpdateFlags`, the MCP tag tools, the rules' tag action) drops the
   system keywords it names; the core's own actions (Mark as junk / Not junk, the junk run, forward, read
   receipts) set them on their internal paths. Since reads never show them, replacing a message's tags keeps its
   system keywords.

### About's "Send to → Mail recipient"

1. **`InstallationInfo.mapi: Option<MapiClientStatus>`** replaces `mapi_installed: bool`. It is the same check as
   `DefaultAppsStatus.mapi` (`app/src-tauri` `default_apps::mapi_status`: `Software\Clients\Mail\Nail` with a DLL
   path, the default mail client per user before per machine). The desktop host fills it on every
   `installation()` read (the user may change the default mail program while Nail runs) and only where the
   platform has `PlatformFeature::SimpleMapi`; elsewhere, in web mode and in remote sessions it is `null`. The
   installer's `Mapi` registry value stays (the installers write it) but is no longer read.
2. **UI rule.** About shows the row only with the `simple-mapi` platform feature and `installation.mapi` present;
   its text is Settings → Default apps' text for the same status (`model.ts` `defaultAppStatusMessageId`:
   "Nail is the default" / "Another app is the default" / "Windows does not tell" / "Nail is not registered for
   this"). Web mode no longer shows it marked desktop-only. Settings → Default apps hides its MAPI row and shows
   "component not installed" from `DefaultAppsStatus.mapi.registered` instead of the installer flag.

### `OpenKnownFolder` (desktop only)

`Request::OpenKnownFolder { folder: KnownFolder }` with `KnownFolder` = `install` | `data` | `logs` (labeled
enum, `known-folder-*`). The core resolves the folder (the install folder of `InstallationInfo`, the data folder,
the folder of Nail's log files) and asks the host to show it (`DesktopHost::open_folder(path)`, default
`unsupported`); no request ever names a path to open. Answer `Done`; `unsupported` without the desktop shell
(`desktop-unavailable`), `not_found` with `known-folder-missing` when the folder is unknown or gone,
`unavailable` with `known-folder-open-failed` when the system cannot open it. Remote sessions: desktop only
(`forbidden`). It belongs to `desktop_requests!`.

### `SaveAttachments` (desktop only)

`Request::SaveAttachments { message_id, indexes?, folder }` saves the chosen attachments (left out = all, in the
message's order) into one folder the UI picked with `PickPath` `open-folder`. Files are named after the
attachment (`nail_api::domain::attachment_file_name`: `attachment` without a name, the name an opened attachment
gets too); a name already in the folder, or used earlier in the same call, gets
`nail_api::domain::numbered_file_name` (`report (2).pdf`; both ported for the mock, pinned by `attachments.json`), so nothing is ever overwritten. Answer `AttachmentsSaved { files: [SavedAttachment { index,
path }] }`; `not_found` for an unknown message or index, `invalid_request` `attachment-path-not-absolute` for a
relative folder, `not_found` `attachment-folder-missing` when the folder does not exist; files written before a
failure stay. The single `SaveAttachment` stays for Save as….

### Third-party licences

1. **Shape** (`nail_api::about`): `ThirdPartyLicences { packages: [ThirdPartyPackage { name, version, licence
   (SPDX expression or null), url (repository / homepage or null), ecosystem: cargo | npm }] }`, sorted by
   ecosystem, name, version (`ThirdPartyLicences::sort`); `PackageEcosystem` is a labeled enum
   (`about-ecosystem-*`). The JSON file the build embeds holds exactly this value.
2. **Request** `GetThirdPartyLicences` → `ThirdPartyLicences { licences: ThirdPartyLicences | null }`, answered in
   every mode (remote sessions too: no user data). The core answers `ServiceOptions::third_party_licences`
   (default `None`); `null` makes About link the release page as before.
3. **Produced at build time, no network.** A script under `scripts/` (P1) builds the list from the same data
   and selection as the release SBOM (`scripts/lib/sbom.mjs`: `cargo metadata` for the crates reachable from the
   shipped binaries through normal dependencies, `package-lock.json` for the UI's production packages; workspace
   members and Nail's own packages left out) and writes it under the build directory. The release tooling runs
   it and points `NAIL_THIRD_PARTY_LICENCES` at the file for the cargo build; `nail-build-info` embeds the file
   when the variable is set (rebuilt when it changes) and the binaries (`app/src-tauri`, `nail-cli serve` /
   `mcp`) pass it as `ServiceOptions::third_party_licences`. Development builds without the variable answer
   `null`.

### Mocks, texts and slots

- UI mocks: `features/system/mock.ts` (`installationOf` derives `mapi` from the mock's default-app status,
  `GetThirdPartyLicences` with `MOCK_THIRD_PARTY_PACKAGES`, `OpenKnownFolder` recording `open-folder:<folder>`),
  `api/mockAttachments.ts` (`SaveAttachments`).
- Texts: `core-desktop.ftl` (`about-ecosystem-*`, `known-folder-*`), `core.ftl` (`attachment-folder-missing`),
  `system.ftl` (`system-about-open-folder`, `system-about-licences-*`); `system-about-mapi-yes` / `-no` are gone.
- Until P1 lands, the core answers `OpenKnownFolder` and `SaveAttachments` with `unsupported`.
- **P1 (core):** the keyword filter in the store / core reads, MCP and plug-in reads, search suggestions and
  rule values, and the tag-write rule; `OpenKnownFolder` (`nail-core` `desktop.rs`, the Tauri host's
  `open_folder`) and `SaveAttachments` (`nail-core` `attachments.rs`); the licence script, its embedding and
  tests.
- **P2 (UI):** the notice ownership rule, About's Open buttons and licence list (`features/system`), Undo in the
  confirmation center, Save all into one folder (`features/mail-actions` `inMessage.ts`), the mock's tag filter,
  locales, theme parts, e2e `r11-p2-*.spec.ts`.
- **P3 (stable tests):** e2e specs and `e2e/support`, the flaky Rust tests' files, `scripts/` test tooling.
- **Release slots:** "Nail 0.8.16" in `userDocs/en/release-notes.md` and `CHANGELOG.md` `[Unreleased]`. No new
  crate, feature folder or locale file is needed.

## Consequences

- No system keyword reaches a tag chip, picker, suggestion or agent as a tag, without touching stored data; a
  keyword added to the list later is hidden everywhere at once.
- About and Settings → Default apps cannot disagree about Simple MAPI: one check, read live.
- About opens only Nail's own folders; a client cannot make the desktop open an arbitrary path.
- Licence data needs no network and follows the shipped dependencies exactly; development builds fall back to
  the release page.
