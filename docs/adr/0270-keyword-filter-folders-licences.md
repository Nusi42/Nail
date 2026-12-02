# 0270 — System keyword filter, known folders, Save all and the licence list (core)

Status: accepted (2026-12-02)

## Context

ADR 0269 fixed the shapes: system keywords are never tags, `OpenKnownFolder`,
`SaveAttachments` and the build-time third-party licence list. This ADR records how the core
implements them and the choices the contract left open.

## Decision

### Where system keywords are filtered

- **One filter on the way out.** `nail-core` `user_tags::strip_response` drops system keywords
  from every message summary an answer carries (`Messages`, `Threads`, `Thread`,
  `Conversation`, `SearchResults`, `RuleTested`, `MessageImported`, `Snoozed`). It runs in
  `Service::handle`, `Service::handle_remote` and MCP's local search (`McpCore::search_local`),
  so the UI, remote sessions and agents cannot get around it, and a new request that answers
  summaries is filtered without its own code. The other tag reads filter where they read:
  tag suggestions (`Store::suggest_tags`: system keywords take no place in the limit), rule
  values (`GetMessageFacts`), plug-in message views (`plugin_message`) and MCP's summary
  read (`CoreData::message_summary`).
- **The raw set stays inside.** The store, sync, undo, export, the junk classifier and run,
  and rule *conditions* read the keywords unfiltered, so the junk verdicts keep working and
  no stored data changes.
- **Writes.** `UpdateFlags` and the `tags` mail action drop the system keywords they name; a
  change left empty is `invalid_request` ("changes nothing"), like any empty change. MCP's
  `update_messages` drops them before planning (its audit shows the real change). A rule's
  **Add tag** / **Remove tag** with a system keyword is skipped as `unchanged` (no new skip
  reason, no new text).

### Known folders and Save all

- `OpenKnownFolder` resolves the install folder from the host's `InstallationInfo`, the data
  folder from the service and the log folder as `<data>/logs`; only an existing absolute
  folder is handed to the host. The Tauri shell's `open_folder` accepts only an existing
  absolute folder (`win::open_folder`, sharing its checks with `open_file`); in test runs it
  records the folder with the opened files (`opened-files` test control).
- `SaveAttachments` reads every chosen attachment before writing, so an unknown index writes
  nothing; each file is created new (`create_new`), so a clash with an existing file or an
  earlier file of the same call gets the next `numbered_file_name`, also under a race. Names
  go through `safe_attachment_name`, so a name cannot leave the folder. The folder must exist
  and is never created.

### The licence list

- `scripts/lib/licences.mjs` builds the list from the SBOM's selection
  (`shippedPackageIds`, `shippedNpmPackages`, the latter extracted from `npmSbom`). Workspace
  members and linked npm workspace packages are left out; path crates that are not members
  (the patched `libsqlite3-sys`) are listed. npm addresses come from the installed
  `package.json` (no network); repositories are normalized to `https://` addresses, anything
  else is `null`. A package installed at several locations is listed once.
- `scripts/third-party-licences.mjs` writes it to `<build dir>/third-party-licences.json`;
  `build-installer.mjs` runs it before the binaries build and sets `NAIL_THIRD_PARTY_LICENCES`.
  `nail-build-info::emit` copies the named file into `OUT_DIR` (an empty file without the
  variable; a named file that is missing fails the build) and `third_party_licences!()`
  embeds the text. `nail_core::third_party_licences_from_json` reads it (empty or unreadable
  = `None`) for `nail-app` and `nail-cli serve` / `mcp`.
- The JSON shape is pinned by a golden file (`scripts/test/fixtures/third-party-licences.json`)
  that the Node test produces and a `nail-core` test reads as `ThirdPartyLicences`; the
  variable's name is pinned by `scripts/test/rust-ts-pins.test.mjs`.

### The confirmation behind an audit entry

- The confirmation center offers the activity log's Undo for an approved write. A lookup by
  the actor's audit name and the time of approval could pick the wrong entry (two approvals
  of the same tool by the same agent within a second), so the core records the link: an
  MCP audit entry has `confirmation_id` (schema v29, `mcp_audit.confirmation_id`), set by
  `nail-mcp` `writes::audit_confirmation` from the `Done` result of an approved write, for
  MCP clients and plug-ins alike. `NULL` for writes without a confirmation and for entries
  written before. The UI's `approvedWriteEntry` matches on it.

## Consequences

- No system keyword reaches a tag chip, suggestion, rule value, agent or plug-in, without a
  migration; rules may still *test* them in conditions.
- Release builds list their packages in About; development builds keep linking the release
  page.
