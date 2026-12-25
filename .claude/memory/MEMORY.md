# Memory index

- [No private data in git](no-private-data-in-git.md) — maintainer rule: nothing of the maintainer's accounts / profile in code, tests, docs, memory or commits; generic bug reports to agents; guard patterns outside the repo
- [Public repository, no personal setup](public-repo-no-personal-setup.md) — tracked files describe only what anyone who clones Nail needs; personal development setup stays in untracked local files (ADR 0234)
- [Commit messages](commit-messages.md) — Conventional Commits in plain English; never Claude-Session lines or claude.ai links; no internal jargon (ADR 0200)
- [SSOT / ODR / DRY](ssot-odr-dry.md) — mandatory maintainer rule for all code; in CLAUDE.md + wave workflow; reviews flag violations as must-fix
- [Work folders](work-folders.md) — optional master checkout (git only, NAIL_CHECKOUT_ROLE=master) + numbered work folders and branches (ADRs 0132, 0199); local paths only in an untracked CLAUDE.local.md
- [Rebase, never merge](rebase-not-merge.md) — branches are rebased onto the lead's branch; pre-push refuses merge commits (ADR 0208)
- [Backlog: real-account tests](backlog-real-account-tests.md) — Google/Exchange real-service tests parked in docs/backlog.md
- [Zero-warnings policy](zero-warnings-policy.md) — linters/formatters for all files, 0 warnings/0 errors, never disable good lints; expect-with-reason only
- [Maintainer UI decisions](owner-ui-decisions.md) — no fit-to-width for wide HTML mail; accent override ignored in High contrast (ADR 0161); first-sync invitations not applied
- [Wave pitfalls](wave-pitfalls.md) — still-true pitfalls of R1-R15 and V1: fixture regeneration, stale Vitest cache, e2e budgets and load flakes, races behind flakes, test helpers, large-action timings
