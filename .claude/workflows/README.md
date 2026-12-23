# Workflows

`nail-wave.js` runs one implementation wave: contract → parallel packages in
disjoint directories → integration → two reviews → fix → independent verify.
Every milestone since M2 has used it.

Agents work in the work folders, never in the master checkout
(ADRs 0132, 0199, docs/dev-setup.md "Work folders"):
the lead stages (contract, integration, reviews, fix, verify) in
`nail-work-1` on `work-1`, parallel package *i* in `nail-work-<N>` on
`work-<N>`. After each green lead stage (contract, integration, fix) the
stage pushes `work-1` and fast-forwards the master's `main`
(`git -C <master> merge --ff-only work-1`). Each package resets its folder
to `origin/main` (= the contract), commits and pushes its branch; the
integrator rebases the branches onto `work-1` (never a merge commit, ADR 0208)
and then cleans the package folders (`node scripts/work-folders.mjs clean <n>`).

## Starting a wave

1. Make sure the work folders exist (`node scripts/work-folders.mjs create <n>`
   from `nail-work-1`) and are clean.
2. Detail the wave in `docs/plan.md` "Current wave" first (work packages, scenarios, gate).
3. Write its arguments as `args/<wave>.json` (see `args/m5d.json` for the
   shape) and set `since` to the commit the wave starts from.
4. Ask Claude to run the `nail-wave` workflow with those arguments
   (`Workflow({ scriptPath: "<master>/.claude/workflows/nail-wave.js", args: … })`).
   The folders and the commit trailer are your local setup, not part
   of the repository: pass them as the arguments `master` / `masterSh`,
   `workRoot` / `workRootSh` (prose and Git Bash forms; write the home
   folder as `%USERPROFILE%` / `~`, never a user name, ADR 0192) and
   `trailer`; keep them in an untracked `CLAUDE.local.md`.

Every agent prompt starts with a shared preamble (`COMMON` in
`nail-wave.js`): the project's mandatory rules, among them the public
repository rule (ADR 0234: nothing of a developer's personal setup in
tracked files or commit messages). Reviewers report violations of it, like
SSOT / ODR / DRY violations, as must-fix.

## Arguments

| Key | Meaning |
| --- | --- |
| `wave`, `key` | Display name and short key |
| `since` | Commit the verify stage lists changes from |
| `planRef` | Where in `docs/plan.md` the wave is described ("Current wave") |
| `contract` | Task for the sequential contract stage |
| `slots` | Ownership map the contract prepares for the parallel packages |
| `build[]` | Parallel packages: `key`, `dirs` (owned paths), `npm` (may add npm packages), `prompt`, optional `folder` (work folder number; default lead + 1 + index) |
| `lead` | Work folder number of the lead stages (default 1) |
| `master`, `masterSh` | The master checkout (prose / Git Bash form); required |
| `workRoot`, `workRootSh` | The folder holding the work folders (prose / Git Bash form); required |
| `folderPrefix`, `branchPrefix` | Work folder and branch names (default `nail-work-`, `work-`) |
| `trailer` | The `Co-Authored-By` line (never a session line, ADR 0200); required |
| `integrate` | Task for the integration stage |
| `parallel` | How many packages build at the same time (default 4); the rest follow in batches |
| `buildRules` | Optional extra rules for heavy commands on your machine (e.g. a build queue), added to every prompt; local setup, never committed |
| `reviews[]` | Review lenses (`key`, `lens`); one should always be quality or security |
| `verify` | Extra checks for the independent verify stage |
| `acceptContract` | `true` to continue past a contract stage whose only red results are expected (pre-existing lint findings, a known flake) |

## Resuming

A run can be resumed only from the same Claude session (`resumeFromRunId`).
From a new session, rerun the wave with the same arguments: finished stages
have already committed their work, so tell the contract stage (or skip it with
`acceptContract`) what is done, and check `git log` and the wave's memory file
first.
