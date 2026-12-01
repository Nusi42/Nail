---
name: r9-status
description: "Wave R9 (undo for agents and calendars, About window, rail; release 0.8.14): what was integrated (ADRs 0259-0263), where the undo paths run and the pitfalls met"
metadata:
  type: project
---

**Integrated (ADR 0259 contract, 0260 agent mail undo, 0261 PIM undo, 0262 undo UI, 0263 About and rail),
release notes "Nail 0.8.14":**

- Agent and plug-in mail writes are `nail_mcp::MailStep`s (`crates/nail-mcp/src/mail_steps.rs`) joined into one
  batch by `Service::apply_mail_steps` (`nail-core` `mail_actions.rs`), named after the call's main action; the
  audit entry carries the batch, `Event::AgentChangedMail` announces it. Permanent delete stays `DeleteMessages`
  without undo. The local user's `UndoMailAction` undoes any actor's batch (`only_of: None`); agents and remote
  sessions only their own.
- Calendar, contact and task writes record one change per request (`nail-core` `pim/undo.rs`, store schema v28
  `pim_changes` / `pim_change_parts` (`before` sealed at rest) / `pim_quiet_ops`). Who recorded it matters:
  `McpCore::handle_write` and `remote_access.rs` `dispatch_remote` send every request for which
  `pim::acts_as_actor` holds through `pim::handle_as` with the agent's, plug-in's or session's actor; a new path
  that runs PIM writes for someone other than the local user must do the same.
- Tool descriptions of PIM writes append `pim_undo_note!()` (`crates/nail-mcp/src/tools.rs`); the server
  instructions name what can and cannot be undone. No undo tool for agents.
- A PIM undo's store writes (`restore_pim_item`, `undo_delete_pim_item`, `undo_move_pim_item`) take an `UndoWrite`
  with the digest they expect and fail with `Error::PimItemChanged` (answered as changed since) when another write
  landed in between. Undo windows: `nail_store::undo_open` / `undo_until` / `undo_closed_since` only.
- MCP texts name the undo window as `{undo_window}` (`tools.rs` `with_undo_window`); Fluent texts reference
  `{ undo-window }` with `UNDO_WINDOW_ARGS` (`ui/src/features/undo/window.ts`).
- UI: every undo goes through `ui/src/features/undo/run.ts` `undoChange` (the mail toast's `undoLast` too; `z`
  undoes the visible undo notice's offer first, `offeredUndo`); both toasts use `createNoticeStore`
  (`ui/src/state/notice.ts`) and `UndoToast` (`widgets/Toast.tsx`); the activity log's Undo column
  (`mcp/AuditUndo.tsx`, reused by the plug-in view's Changes), the agent mail notice (`undo/Notice.tsx`, the shared
  `Toast`), the question `undo-pim-question` (`undo/Question.tsx`), PIM notices from `pimWrite`
  (`pim/undoNotice.ts`). Mocks: `pim/mockChanges.ts`, `mcp/mock.ts` `simulateAgentWrite`.
- About: `nail-core` `desktop/about.rs` (OS, components), `features/system/AboutNail.tsx` (dialog and the
  `about-nail` widget). Account menu = `context:nav-rail.account` (the layout grammar accepts only `app` and
  `context:<part>` menus). Rail tokens `rail-hover` / `rail-pressed` (9 % / 5 %; 7 % missed the 1.15 guard in
  light themes) and the token category `cursor` (`$cursor.action`); TS uses `T.railHover`, `T.railPressed`,
  `T.cursorAction` from `ui/src/theme/tokens.ts`, never `cursor: pointer` literally.
- e2e: `e2e/support/mcp.ts` `connectAgent` / `toolResult` set up an MCP agent (agents.spec, r9-p3-agent-undo).

**Pitfalls:**

- `defaults/layout.kdl` / `theme.kdl` changes need the fixtures regenerated once after the rebase:
  `NAIL_UPDATE_SNAPSHOTS=1 cargo test -p nail-config --test integration` (default-layout / default-theme JSON,
  theme schema), then `NAIL_UPDATE_SNAPSHOTS=1 cargo test -p nail-api` (ts-vectors `menus.json`). Packages that
  may not touch the fixtures leave Vitest tests reading the stale default layout green (menus.test.tsx).
- One activity-log row = one call = one PIM change: `nail_mcp` `Shared::execute` passes the change the call's
  earlier requests recorded (`McpData::write` / `CoreAccess::handle_write` `joins`) down to `pim::handle_as` and
  `NewPimChange.joins`. Separate calls never join, whatever the timing. The first version joined by time (2 s,
  same item): an agent's `update_event` right after its `create_event` became part of the create, so undoing the
  update row deleted the event; the user's create and delete within 2 s had the same bug.
- `sequence` is not part of the PIM version digest: an undo's restore raises it, and counting it refused the undo
  of an earlier change of the same item (undo the update, then the create) as changed since.
- `mcp-audit.undo` shows the result alone once undone here (not the state "Undone" plus "Undone.").
- A Sent copy is filed after "Message sent." (local row, then the queued `APPEND`): e2e waits for it with
  `SEND_TIMEOUT` (`e2e/support/compose.ts`), never the 5 s default (send.spec failed in full parallel runs).
- Package e2e specs written against the mock only fail at integration: run every new spec against the real core.
- `widgets/Toolbar.tsx` measures each item with its margins (`itemRoom`); without them a separator's margins made
  the reader toolbar overflow by a few pixels once the shell divider was gone.
- A split with `resizable=#false` draws no divider: panes beside it are a few pixels wider, which moves visual
  baselines and toolbar fits.
