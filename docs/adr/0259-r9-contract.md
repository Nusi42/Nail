# 0259 — R9 contract: undo for agents and calendars, About facts

Status: accepted (2026-12-01)

## Context

`docs/design.md` promises that every write of an AI agent can be undone. It cannot (ADR 0257): mail changes named by
message id run as per-message requests without undo, a conversation batch can be undone only by the agent's own
actor, and no tool or screen offers the user an undo. Calendar, contact and task writes have no undo at all, neither
for agents nor for the user's own edits. The About window shows only installation facts, says nothing in web mode,
and names no build. The UX review of the rail (2026-12-01) found invisible hover and pressed states, an account
button unlike the other rail items and a fixed divider drawn as a splitter.

Wave R9 runs as this contract, four parallel packages (P1 core mail undo, P2 core PIM undo, P3 UI undo, P4 UI About
and rail) and an integration. This ADR fixes the shapes they build against and the slots each owns.

## Decision

### Undo handles and their state (`nail_api::undo`)

1. **One handle per write.** `UndoHandle` is `{kind: "mail", batch_id}` (a mail action batch, ADR 0164) or
   `{kind: "pim", change_id}` (`PimChangeId`, `change-<n>`). A write records at most one: the first batch or change
   its Client API requests answered with (`nail-mcp` `writes/plan.rs` `Executed::note_undo`). A write that needs
   several requests (an event and its invitations) records the change of its save; a package that makes one write
   touch several items records them as one change.
2. **The audit entry carries it.** `McpAuditRecord.undo: Option<AuditUndo>` (`nail_store::AuditUndo`: the handle, or
   `NotUndoable(reason)`) is stored as JSON in `mcp_audit.undo` (schema v27). `McpAuditEntry.undo:
   Option<ChangeUndo>` shows its state at the time of the request: `undoable {handle, until}`, `done {handle}`,
   `expired {handle}` (the window passed or the record was purged), `not-undoable {reason}`
   (`NotUndoableReason`: `delete-permanently`, `mail-sent`, `draft`, `invite-response`, `unsupported`; Fluent
   `undo-not-undoable-*`). The store derives the state from `mail_batches` / `pim_changes`
   (`crates/nail-store/src/undo.rs`). A finished write without a handle records
   `NotUndoableReason::of_kind(plan.kind)`; reads, refused and declined calls record nothing.
   `McpWriteResult::Done.undo` carries the handle from the run to the audit and is never serialized: agents and
   plug-ins get the same result shape as before, and there is no undo tool for agents.
3. **Plug-in writes in the activity view.** Plug-in writes are audited as `plugin:<id> <operation>`
   (`ActionActor::audit_name`, one definition; `PLUGIN_AUDIT_NAME_PREFIX` for the UI mock).
   `ListMcpAudit.plugin_id` lists one plug-in's writes (`Store::mcp_audit_page` with `McpAuditQuery`), so the
   plug-in activity view shows them with their undo without a log of its own.
4. **The user's undo of mail (decided: open `UndoMailAction`, no new request).** The local user (the UI's own
   requests, actor `user`) may undo a mail batch of any actor with `UndoMailAction`; an agent, a plug-in and a
   remote session still undo only their own (another actor's batch answers like an expired one). P1 implements the
   actor check and turns every agent and plug-in mail write (`update_messages`, `delete_messages` to Trash, by
   message id or by conversation) into one batch with `MAIL_UNDO_SECS`.
5. **The notice in the mail window.** `Event::AgentChangedMail { change: AgentMailChange }` (actor, actor name,
   `MailActionKind`, messages, conversations, batch id, undo until, and the notice text `summary`, built with
   `agent_mail_summary`: `undo-agent-mail-<kind>` with `actor` and `count`). It is sent for agent and plug-in
   batches only (the UI has the answer of the user's own actions) and never to remote sessions, which cannot run
   that undo.

### PIM undo

1. **Every save names its change.** `EventSaved`, `ContactSaved`, `TaskSaved` and `PimDeleted` get `undo:
   Option<PimUndo>` (`change_id`, `until`), absent when the change cannot be undone and until P2 records changes.
   The window is `PIM_UNDO_SECS`, defined as `MAIL_UNDO_SECS` (one hour; a test pins it).
2. **`UndoPimChange { change_id, send_update: Option<bool> }`** answers `PimChangeUndone { result }`:
   `PimUndoResult::Undone { op_ids, mail_sent }`, or `Ask { question }` when mail went out with the change and
   `send_update` was `null` (`PimUndoQuestion`: `send-update`, `send-cancellation` for a created event; Fluent
   `pim-undo-question-*`). Nothing changes before the user answers; mail already sent is never taken back
   silently. Refusals: `not_found` with `pim-undo-issue-expired`, `conflict` with `-undone-already`,
   `-changed-since` (the item changed again; the undo never overwrites a newer version) or `-not-undoable`. Until
   P2 implements it the core answers every change id like an expired one (no save records a change yet).
3. **Recorded changes (schema v28, `crates/nail-store/src/pim/changes.rs`).** Table `pim_changes`: actor (as
   `mail_batches.actor`), item kind and id, collection, kind of change, the sealed previous version (`before`,
   `NULL` for a create), `after_digest` (what the change wrote, for the changed-since check), `mail_sent`, state,
   time. P2 owns the module and may change the table before the release (no released database has it); a further
   migration is v29.

### About facts (`nail_api::about`)

1. **`GetAbout` → `About { facts: AboutFacts }`**, answered in the desktop app and in web mode (`InstallationInfo`
   and `GetInstallation` stay as they are, desktop-only). `AboutFacts`: `build: BuildInfo` (version, `commit`,
   `date`, `channel`), `host` (`desktop` / `server`), `os`, `data_dir`, `installation` (the desktop shell's facts,
   `null` outside the desktop app: the UI marks those rows as desktop-only), `components` (name, version),
   `licence` (`NAIL_LICENCE`, the workspace's `license`) and `source_url` (`NAIL_SOURCE_URL`, the workspace's
   `repository`). Remote UI sessions get the facts without folders and desktop facts. `BuildChannel` describes the
   build (`stable`, `prerelease` for a version with a pre-release part, `development` for a debug build); there is
   still one update address (ADR 0210). P4 fills `os` and `components` and extends the facts as the About window
   needs (third-party licences).
2. **The build's commit and date (`crates/nail-build-info`, no dependencies).** The binaries' build scripts
    (`nail-cli`, the desktop app) call `nail_build_info::emit()`, which asks the local `git` (`rev-parse HEAD`, the
    commit's date `log -1 --format=%cI`; never the network) and passes `NAIL_BUILD_COMMIT` / `NAIL_BUILD_DATE` to
    the compiler; set in the environment they override git (builds from a source archive). The date is the
    commit's, so a rebuild of the same commit gives the same facts. The binaries pass
    `nail_build_info::build_info!()` as `ServiceOptions::build`; libraries and tests use `BuildInfo::unknown()`
    (version only). Only the binary crates rebuild after a commit.

### Slots of the packages

1. **Store, MCP and core:** v27 is `crate::mcp::V27` (P1 may change its SQL), v28 `crate::pim::changes::V28`
    (P2). `Request::UndoPimChange` is answered in `nail-core` `service.rs` (P2 moves it into `pim/`);
    `Request::GetAbout` in `desktop.rs` `about_facts` (P4).
2. **UI:** feature slot `ui/src/features/undo/` (registered in `registry.ts`; P3), texts `locales/{en,de}/undo.ftl`
    (UI) and `core-undo.ftl` (the ids the contract names), marked group comments for R9 at the end of `mcp.ftl`,
    `agents.ftl`, `plugins.ftl`, `pim.ftl` (P3), `shell.ftl`, `system.ftl` (P4), `core-mcp.ftl` (P1) and
    `core-pim.ftl` (P2); two marked blocks at the end of `defaults/theme.kdl` (undo parts for P3; About, rail and
    cursor parts for P4). Mock answers: `GetAbout` (`features/system/mock.ts` `aboutFactsOf`, desktop and web
    mode), `UndoPimChange` (`features/pim/mock.ts`, like the core), `ListMcpAudit.plugin_id`
    (`features/mcp/mock.ts`).
3. **Release slots:** "Nail 0.8.14" in `userDocs/en/release-notes.md` and the contract's entries under
    `CHANGELOG.md` `[Unreleased]`.

## Consequences

- An audit entry from before R9 shows no undo; entries of R9 show the truth from the first write on, also before P1
  and P2 land (`not-undoable` with `unsupported` for writes that do not record a handle yet).
- Agents see no change in their results; the user undoes their writes in Nail. The tool descriptions and
  `userDocs/en/mcp.md` say so once P1 and P2 land.
- A remote session cannot undo another actor's batch or change; the notice is not sent to it.
- Builds outside a git checkout without the overrides show no commit and date; About says "unknown".
