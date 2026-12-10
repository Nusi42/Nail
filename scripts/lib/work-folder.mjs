/**
 * Master repository and work folders (ADR 0132, made configurable by
 * ADR 0199). Optional: a plain clone is a work folder and nothing is
 * refused. A maintainer may keep one checkout as the *master*, which holds
 * `main`, receives pushes and fast-forward merges, and where nothing is
 * built, tested, run or committed; all work then happens in clones named
 * `<prefix><N>` on branch `<branch prefix><N>` (default `nail-work-<N>`
 * on `work-<N>`).
 *
 * The settings come from the environment or from the checkout's gitignored
 * `.env.local` (`KEY=value` lines; the environment wins):
 * `NAIL_CHECKOUT_ROLE=master` marks the master, `NAIL_WORK_FOLDER_PREFIX`
 * and `NAIL_WORK_BRANCH_PREFIX` name the work folders.
 *
 * The development entry points (`npm run dev` / `check` / `test` / `e2e` /
 * `visual`, `npm run tauri`, the pre-commit hook, `npm ci`'s `prepare`) call
 * {@link assertWorkFolder}; in the master Cargo refuses through a rustc
 * wrapper (`node scripts/work-folders.mjs guard-master`). Pure helpers here;
 * the CLI is scripts/work-folders.mjs, the tests
 * scripts/test/work-folder.test.mjs.
 */
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseEnv } from "node:util";

import { probe } from "./probe.mjs";

/** The checkout's local settings file (gitignored, never committed). */
export const LOCAL_ENV = ".env.local";

/** The role that makes a checkout the master. */
export const MASTER_ROLE = "master";

/**
 * The checkout's settings: `.env.local` overlaid with `env`.
 *
 * @param {string} root the checkout's root
 * @param {NodeJS.ProcessEnv} [env]
 * @returns {Record<string, string | undefined>}
 */
export function localSettings(root, env = process.env) {
  const file = path.join(root, LOCAL_ENV);
  const local = fs.existsSync(file) ? parseEnv(fs.readFileSync(file, "utf8")) : {};
  return { ...local, ...env };
}

/**
 * A path setting from the first source that has it: the environment, the
 * checkout's `.env.local`, then (in a work folder) its master's
 * `.env.local`. A relative path is relative to the checkout whose file names
 * it (the current directory for the environment); a blank value counts as
 * unset. `undefined` when no source sets it.
 *
 * @param {string} name e.g. `NAIL_RELEASES_DIR`
 * @param {{ root: string, master?: string, env?: NodeJS.ProcessEnv }} where
 * @returns {string | undefined}
 */
export function pathSetting(name, where) {
  const found = rawSetting(name, where);
  return found === undefined ? undefined : path.resolve(found.base, found.value);
}

/**
 * A path-list setting ({@link pathSetting}'s sources and rules): the paths
 * separated by the OS path delimiter (`;` on Windows, `:` elsewhere), blank
 * entries skipped, a leading `~` standing for the home folder. `undefined`
 * when no source sets it.
 *
 * @param {string} name e.g. `NAIL_PRIVATE_PATTERNS`
 * @param {{ root: string, master?: string, env?: NodeJS.ProcessEnv, home?: string }} where
 * @returns {string[] | undefined}
 */
export function pathListSetting(name, where) {
  const found = rawSetting(name, where);
  if (found === undefined) return undefined;
  const home = where.home ?? os.homedir();
  return found.value
    .split(path.delimiter)
    .map((entry) => entry.trim())
    .filter(Boolean)
    .map((entry) => path.resolve(found.base, entry.replace(/^~(?=$|[\\/])/, home)));
}

/**
 * The first source's value of a setting and the folder a relative path in
 * it is relative to.
 *
 * @param {string} name
 * @param {{ root: string, master?: string, env?: NodeJS.ProcessEnv }} where
 * @returns {{ base: string, value: string } | undefined}
 */
function rawSetting(name, { root, master, env = process.env }) {
  /** @type {[string, Record<string, string | undefined>][]} */
  const sources = [
    [process.cwd(), env],
    [root, localSettings(root, {})],
  ];
  if (master !== undefined) sources.push([master, localSettings(master, {})]);
  for (const [base, settings] of sources) {
    const value = settings[name]?.trim();
    if (value) return { base, value };
  }
  return undefined;
}

/**
 * Whether the checkout at `root` is the master.
 *
 * @param {string} root
 * @param {NodeJS.ProcessEnv} [env]
 * @returns {boolean}
 */
export function isMaster(root, env = process.env) {
  return localSettings(root, env).NAIL_CHECKOUT_ROLE === MASTER_ROLE;
}

/**
 * `.env.local` text with the master role set (other lines kept).
 *
 * @param {string} text the current `.env.local`, empty when there is none
 * @returns {string}
 */
export function markedAsMaster(text) {
  const kept = text
    .split(/\r?\n/)
    .filter((line) => line.trim() !== "" && !/^\s*NAIL_CHECKOUT_ROLE\s*=/.test(line));
  return `${[...kept, `NAIL_CHECKOUT_ROLE=${MASTER_ROLE}`].join("\n")}\n`;
}

/**
 * How work folders and their branches are named.
 *
 * @param {Record<string, string | undefined>} [settings]
 * @returns {{ folder: string, branch: string }}
 */
export function namingOf(settings = {}) {
  return {
    folder: settings.NAIL_WORK_FOLDER_PREFIX ?? "nail-work-",
    branch: settings.NAIL_WORK_BRANCH_PREFIX ?? "work-",
  };
}

/**
 * Branch of work folder `n`: `work-<N>` by default.
 *
 * @param {number} n
 * @param {Record<string, string | undefined>} [settings]
 * @returns {string}
 */
export function branchOf(n, settings) {
  return `${namingOf(settings).branch}${String(n)}`;
}

/**
 * Folder name of work folder `n`: `nail-work-<N>` by default.
 *
 * @param {number} n
 * @param {Record<string, string | undefined>} [settings]
 * @returns {string}
 */
export function folderOf(n, settings) {
  return `${namingOf(settings).folder}${String(n)}`;
}

/**
 * Parses a work-folder number (1–99): throws on anything else.
 *
 * @param {string | undefined} text
 * @returns {number}
 */
export function parseFolderNumber(text) {
  const n = Number(text);
  if (text === undefined || !/^\d{1,2}$/.test(text) || n < 1) {
    throw new Error(`a work folder number is 1-99, not "${String(text)}"`);
  }
  return n;
}

/**
 * The message for a development command started in the master, or
 * `undefined` when the checkout is not the master.
 *
 * @param {string} root the checkout's root
 * @param {string} what the refused action, e.g. "npm run check"
 * @param {NodeJS.ProcessEnv} [env]
 * @returns {string | undefined}
 */
export function masterRefusal(root, what, env = process.env) {
  if (!isMaster(root, env)) return undefined;
  return (
    `${what}: refused in ${root}.\n` +
    `This checkout is the master repository (NAIL_CHECKOUT_ROLE=master, ${LOCAL_ENV}): it only\n` +
    "receives pushes and fast-forward merges. Nothing is built, tested, run or committed here.\n" +
    `Work in a work folder (${folderOf(1, localSettings(root, env))} and up); create one with\n` +
    "`node scripts/work-folders.mjs create <n>` from an existing work folder\n" +
    '(docs/dev-setup.md, "Work folders").'
  );
}

/** The repository's git hooks (pre-commit, pre-push; ADR 0123), relative to a checkout. */
export const HOOKS_DIR = ".githooks";

/** The `git` arguments that point a checkout at {@link HOOKS_DIR}. */
export const HOOKS_PATH_ARGS = ["config", "core.hooksPath", HOOKS_DIR];

/** The commit identity a work folder copies from the master (ADR 0198). */
export const IDENTITY_KEYS = ["user.name", "user.email"];

/**
 * The `git config` calls that give a new work folder the master's own
 * commit identity (the public one, ADR 0198), never the machine's global
 * name and address: one per key the master sets locally.
 *
 * @param {(key: string) => string | undefined} masterValue the master's local value of a key
 * @returns {string[][]}
 */
export function identityConfig(masterValue) {
  return IDENTITY_KEYS.flatMap((key) => {
    const value = masterValue(key);
    return value ? [["config", key, value]] : [];
  });
}

/** Root of the checkout this module belongs to. */
export const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");

/**
 * The `origin` of the checkout at `root` (a URL or a local path), or
 * `undefined` when it has none.
 *
 * @param {string} [root]
 * @returns {string | undefined}
 */
export function originOf(root = REPO_ROOT) {
  return probe("git", ["remote", "get-url", "origin"], root);
}

/**
 * Exits with an explanation when the checkout at `root` is the master.
 *
 * @param {string} what the refused action, e.g. "npm run check"
 * @param {string} [root]
 */
export function assertWorkFolder(what, root = REPO_ROOT) {
  const refusal = masterRefusal(root, what);
  if (refusal === undefined) return;
  console.error(refusal);
  process.exit(1);
}

/**
 * The rustc wrapper the master's `.cargo/config.local.toml` names: a batch
 * file that refuses every compilation. It answers only cargo's two
 * questions that compile nothing (`rustc -vV` and the target information
 * `rustc - --crate-name ___ --print=…`), so `cargo metadata` and the
 * master's pre-push licence check (`cargo deny check licenses`, ADR 0205)
 * work there.
 */
export const MASTER_RUSTC_WRAPPER = [
  "@echo off",
  'if "%~2"=="-vV" goto query',
  'if "%~2 %~3 %~4"=="- --crate-name ___" goto query',
  "echo error: this checkout is the Nail master repository: nothing is built here. 1>&2",
  "echo Work in a work folder (docs/dev-setup.md, Work folders). 1>&2",
  "exit /b 1",
  ":query",
  "%*",
  "",
].join("\r\n");

/**
 * The master's `.cargo/config.local.toml` (gitignored; the committed
 * `.cargo/config.toml` includes it).
 *
 * @param {string} wrapper path of the wrapper, relative to the checkout root
 * @returns {string}
 */
export function masterCargoConfig(wrapper) {
  return [
    "# Local only (gitignored), written by `node scripts/work-folders.mjs guard-master`.",
    "# This checkout is the master repository: nothing is built here, so every rustc call",
    "# is refused. Work in a work folder (docs/dev-setup.md, Work folders).",
    "[build]",
    `rustc-wrapper = ${JSON.stringify(wrapper.replaceAll("\\", "/"))}`,
    "",
  ].join("\n");
}

/**
 * Marks the checkout at `master` as the master (ADR 0199): the role in its
 * gitignored `.env.local`, a gitignored Cargo config whose rustc wrapper
 * refuses every build, and `core.hooksPath`, so that its hooks run (the
 * pre-push hook is what checks a publication, ADR 0205).
 *
 * @param {string} master the checkout's root
 * @returns {string} the `.env.local` written
 */
export function guardMaster(master) {
  const env = path.join(master, LOCAL_ENV);
  fs.writeFileSync(env, markedAsMaster(fs.existsSync(env) ? fs.readFileSync(env, "utf8") : ""));
  const cargoDir = path.join(master, ".cargo");
  fs.mkdirSync(cargoDir, { recursive: true });
  const wrapper = path.join(cargoDir, "master-guard.cmd");
  fs.writeFileSync(wrapper, MASTER_RUSTC_WRAPPER);
  fs.writeFileSync(
    path.join(cargoDir, "config.local.toml"),
    masterCargoConfig(path.relative(master, wrapper)),
  );
  execFileSync("git", HOOKS_PATH_ARGS, { cwd: master, stdio: "ignore" });
  return env;
}

/**
 * The local (gitignored) `.claude/settings.local.json` of a work folder:
 * Claude Code's memory lives in the checkout (`.claude/memory`).
 *
 * @param {string} folder the work folder's absolute path
 * @returns {string}
 */
export function claudeLocalSettings(folder) {
  const memory = path.join(folder, ".claude", "memory").replaceAll("\\", "/");
  return `${JSON.stringify({ autoMemoryDirectory: memory }, null, 2)}\n`;
}

/**
 * Runs git in `cwd` and returns its trimmed output.
 *
 * @param {string} cwd
 * @param {string[]} args
 * @returns {string}
 */
export function gitOut(cwd, args) {
  return execFileSync("git", args, { cwd, encoding: "utf8" }).trim();
}

/**
 * The branch checked out in `cwd`.
 *
 * @param {string} [cwd]
 * @returns {string}
 */
export function currentBranch(cwd = REPO_ROOT) {
  return gitOut(cwd, ["rev-parse", "--abbrev-ref", "HEAD"]);
}

/** Untracked files that {@link cleanWorkFolder} keeps: the folder's local settings. */
export const CLEAN_KEEP = [".claude/settings.local.json", LOCAL_ENV];

/**
 * The local commits that only this folder holds: their change is not in
 * `origin/main` (`git cherry`, so a commit rebased into `main` counts as
 * merged) and they were not pushed to `origin/<branch>` either.
 *
 * @param {string} folder
 * @param {string} branch
 * @returns {string[]} the commit ids
 */
function unsavedCommits(folder, branch) {
  const lines = (/** @type {string[]} */ args) =>
    gitOut(folder, args).split(/\r?\n/).filter(Boolean);
  const unmerged = lines(["cherry", "origin/main", "HEAD"])
    .filter((line) => line.startsWith("+ "))
    .map((line) => line.slice(2));
  if (gitOut(folder, ["branch", "-r", "--list", `origin/${branch}`]) === "") return unmerged;
  const local = new Set(lines(["rev-list", "HEAD", "--not", `origin/${branch}`]));
  return unmerged.filter((commit) => local.has(commit));
}

/**
 * Cleans an idle work folder: its branch moves to `origin/main` and every
 * untracked or ignored file goes (build output, `node_modules`, `ui/dist`),
 * except {@link CLEAN_KEEP}. Refuses, changing nothing, when the folder is
 * on another branch, has uncommitted changes (new untracked files
 * included), or holds commits that are neither in `main` nor pushed to
 * `origin/<branch>` (which the clean leaves alone). Whether an agent still
 * works there is the caller's check.
 *
 * @param {string} folder the work folder's root
 * @param {string} branch the branch it must be on
 */
export function cleanWorkFolder(folder, branch) {
  const current = currentBranch(folder);
  if (current !== branch) throw new Error(`${folder} is on ${current}, not ${branch}`);
  if (gitOut(folder, ["status", "--porcelain"]) !== "") {
    throw new Error(`${folder} has uncommitted changes`);
  }
  gitOut(folder, ["fetch", "-q", "origin"]);
  const unsaved = unsavedCommits(folder, branch);
  if (unsaved.length > 0) {
    throw new Error(`${folder}: commits neither in main nor pushed: ${unsaved.join(", ")}`);
  }
  gitOut(folder, ["reset", "-q", "--hard", "origin/main"]);
  gitOut(folder, ["clean", "-fdxq", ...CLEAN_KEEP.flatMap((keep) => ["-e", keep])]);
}
