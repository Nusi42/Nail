# Nail — Plan

What to build: [`design.md`](design.md). Open work: [`backlog.md`](backlog.md) ("Before v1.0" first). Release gates
that need people, accounts or keys: [`release-checklist.md`](release-checklist.md). What each finished milestone and
wave built: [`architecture.md`](architecture.md) "Notes by milestone"; why: the ADRs in [`adr/`](adr/). The project's
rules: `CLAUDE.md` "Non-negotiable rules".

This file holds the state, the wave being worked on and how waves run. A finished wave's section shrinks to one
line under "Done"; its details stay in its ADRs, the architecture notes and `docs/backlog.md`. The full plan with
every finished milestone's and wave's packages, scope decisions and status lines (M0 to R15) is in git:
`git show 6dea6bc1:docs/plan.md`. Older references such as "plan.md M2c follow-ups" (ADRs, `docs/backlog.md`
"Source") point there.

## State

Version 0.8.17. Every milestone and wave below is done and verified. Next: `docs/backlog.md` as waves, the items of
"Before v1.0" first (V2), then release hardening (V3) and the rest of the backlog (V4 to V8); then the human gates
of `docs/release-checklist.md` and the 1.0 release.

## Current wave

Before a wave starts, detail it here: scope decisions, packages (contract, parallel packages, integration), the gates. The `nail-wave` workflow's `planRef` names this section; the stages add status lines under it.

No wave is detailed yet; V2 (the rest of "Before v1.0" that needs only code) is next.

## Done

- **M0 — Foundations:** scaffold and contract, theme and layout config, store, MIME / IMAP / test kit, UI renderer,
  core, server, CLI and desktop shell, e2e.
- **M1 — Daily-driver mail:** M1a mail engine (accounts, IMAP, outgoing, POP3, discovery, threading, search); M1b
  composer, rules, read-only MCP, customization.
- **M2 — Security, remote UI, server-side rules, plug-in preview:** M2a end-to-end encryption and data protection;
  M2b remote UI hardening, installer; M2c Sieve, junk, snooze, notifications, polish; M2d plug-in preview.
- **M3 — PIM, Gmail API and Exchange:** M3a calendar, contacts and tasks (local, ICS, CalDAV / CardDAV); M3b
  invitations, scheduling, Gmail API engine; M3c Microsoft Exchange (Graph and EWS).
- **M4 — Agents, extensibility, Windows integration and release:** M4a agents and full extensibility; M4b Windows
  integration and distribution; M4c data portability, release hardening.
- **M5 — UX overhaul:** M5a visual foundation; M5b shell and views; M5c window manager; M5d in-app editors.
- **Q1 — Quality baseline:** zero warnings, every formatter and linter (ADR 0123).
- **P1–P3 — Polish:** responsive layout, HTML mail, stability; conversations; conversation actions and speed.
- **Q2 — One source of truth:** the SSOT / ODR / DRY sweep and the duplicate check.
- **R1–R15:** rules on demand and live search (R1); rules window redesign, shared pickers (R2, R3); bulk actions
  (R4); select all and large actions (R5); one dialog pattern (R6); calendar (R7); backlog features and stable tests
  (R8); undo for agents and calendars, About, rail (R9); right-click menus, junk on demand, folder actions, menu
  editor (R10); polish (R11); mail and sending gaps (R12); small visible fixes (R13); follow-ups (R14, R15).
- **V1 — Mail safety:** server rules while uploads fail, moves between accounts without silent copies, every failed
  write counted with Retry and Dismiss, decrypted attachments over MCP (ADRs 0285 to 0287).

## How waves run

The `nail-wave` workflow (`.claude/workflows/README.md`) runs a wave with Opus 5.5 agents at medium effort:

1. **Contract** (1 agent, sequential, lead folder): shared types, generated API, stubs and slots for the packages, the
   contract ADR.
2. **Packages** (up to 4 agents in parallel, fewer with the `parallel` argument; own work folders, disjoint
   directories, own target dirs, cleaned after the push).
3. **Integrate** (1 agent): rebase the package branches onto the lead's branch, renumber ADRs, full suite, docs,
   memory, commit.
4. **Review** (2 agents in parallel, fresh context): correctness and security; conformance with this section, the
   rules and test coverage.
5. **Fix** (1 agent): fixes the confirmed findings, full suite, commit.
6. **Verify** (1 agent): clean full run of every suite and the wave's gates.

After the verify the lead moves open follow-ups to `docs/backlog.md`, shrinks the wave's section to a line under
"Done" and fast-forwards `main`.
