---
name: r11-status
description: "Wave R11 (polish: notices per view, system keywords not tags, About folders and licences, Undo in the confirmation center, Save all, stable tests; release 0.8.16): what was integrated (ADRs 0269-0271) and the pitfalls met"
metadata:
  type: project
---

**Integrated (ADR 0269 contract, 0270 core, 0271 stable tests), release notes "Nail 0.8.16":**

- System keywords (`nail_api::keywords`, generated `SYSTEM_KEYWORDS`) are filtered where tags are *read*:
  `nail-core` `user_tags.rs` `strip_response` runs on every answer of `Service::handle` / `handle_remote` and MCP's
  local search; other readers (suggestions, rule values, plug-in views, MCP summaries) filter themselves. The store,
  sync, undo, export and the junk classifier keep the raw set. A new caller of `search_with` that hands summaries to
  a client must call `strip_response`. Rule *conditions* still see raw keywords (open decision).
- Notices: one rule, `ui/src/state/notice.ts` `useNoticeOwnership` — a notice belongs to `currentView`; a view
  switch dismisses it from its store. New notice hosts must use it.
- The confirmation center's Undo uses the audit entry's `confirmation_id` (store schema v29, `nail-mcp`
  `writes::audit_confirmation`); the mock's `simulateAgentWrite` / `agentArchives` take the confirmation id.
- Release builds embed the third-party licence list (`scripts/third-party-licences.mjs` →
  `NAIL_THIRD_PARTY_LICENCES` → `nail-build-info` `third_party_licences!()`); a build without it answers `null`
  and About links the release page (also for development builds, so e2e expects the link).
- Review fixes: `nail_api::keywords::retain_user_tags` (in-place tag filter, used by core and MCP);
  `nail_api::domain::attachment_file_name` (one name for an unnamed attachment, saved or opened); the palette
  merges rows that run the same command (`buildPalette` keys aliases by target + args); `undoChange` ends an undo
  notice offering the same change; SBOM / licence roots include `nail-mapi`.
- `nail-store` `queue.rs` `ClaimGuard` is created before the claim and shares a slot with it, so a replay pass
  dropped mid-claim leaves nothing `in_flight`.

**Pitfalls:**

- e2e budgets live in `e2e/support/budget.ts`: the webkit project already gets 3x (`WEBKIT_SLOWDOWN`), so never
  add per-test WebKit slow-downs; server starts, desktop setup, axe scans and sweep steps go through
  `withOwnBudget`, not a bigger `test.setTimeout`. Hover inside a mail frame only after `expectFrameMeasured`
  (`e2e/support/mailFrame.ts`).
- Reproduce flakes with `node scripts/stress.mjs` and copies of the test binaries, never a second
  `CARGO_TARGET_DIR` (disk space).
- A store row seen by a test does not mean the event after it was emitted (the MCP broker inserts, then emits):
  wait for the event.
- `notification_texts_are_rendered` (app/src-tauri) still hangs about once in 500 runs under extreme parallel load
  while removing its temporary data directory (backlog).
- Theme block changes need the fixture regeneration (see r10-status pitfalls).
- `defaults/layout.kdl` changes need `NAIL_UPDATE_SNAPSHOTS=1 cargo test -p nail-config --test integration defaults`
  (writes `crates/nail-api/fixtures/default-layout.json`), not the nail-api fixtures test.
- README stills taken right after a rail click must park the pointer first (`parkPointer` in
  `e2e/visual/support.ts`): the rail tooltip otherwise covers the view.
