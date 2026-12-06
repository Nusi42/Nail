#!/usr/bin/env node
/**
 * Builds and publishes a release (ADR 0203; steps in docs/release.md):
 *
 *   npm run release:prepare -- --version 0.8.0 [--skip-checks] [--dry-run]
 *                                              [--dev-updater-key]
 *   npm run release:publish [-- --version 0.8.0] [--yes] [--remote github]
 *
 * prepare, on a clean checkout of the lead branch: sets the version in
 * every copy (scripts/lib/version.mjs), moves the changelog's
 * `[Unreleased]` entries under it, runs the local verification with the
 * advisory checks (unless --skip-checks; ADR 0209: no open Dependabot
 * alert, `cargo deny` advisories, `npm audit --omit=dev`), builds the x64 NSIS installer and the portable
 * zip with update signatures, writes the update manifest `latest.json` (every
 * signature checked against packaging/updater/release.pub) and the GitHub
 * release's text, scans every file it publishes for the build machine's
 * folders, user name and private patterns (ADR 0284), then commits
 * `chore(release): release X.Y.Z` and writes
 * `<build dir>/release/X.Y.Z/release.json`; with `NAIL_RELEASES_DIR` set
 * (environment, `.env.local` or the master's `.env.local`) it copies that
 * folder to `<NAIL_RELEASES_DIR>/X.Y.Z/`. The update key comes from
 * TAURI_SIGNING_PRIVATE_KEY_PATH (or _KEY) and _PASSWORD, set for this
 * command only; only the installer build sees it. --dry-run builds with
 * the given key (or --dev-updater-key) and commits nothing: the version
 * files are restored afterwards.
 *
 * publish, once the installer has been tried: tags the release commit
 * `vX.Y.Z`, pushes the branch and the tag to origin; with a master checkout
 * there it fast-forwards the master and the master pushes `main` and the
 * tag to the public remote (ADR 0205), else this checkout pushes the branch
 * as `main` and the tag, and creates the GitHub release with every built
 * file and `latest.json`, marked Latest (a pre-release never is), which
 * makes it the one the app's update address
 * `<repository>/releases/latest/download/latest.json` names (ADR 0210).
 * Every step checks first, so a re-run after a failure goes on where it
 * stopped. Last, it removes the copies of all but the newest
 * `KEEP_RELEASES` (5) versions from `NAIL_RELEASES_DIR`; GitHub keeps every
 * release. Needs the GitHub CLI (`gh auth login` once).
 */
import { cpSync, existsSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";

import { forEachArg } from "./lib/args.mjs";
import { buildBase, withoutUpdaterSecrets } from "./lib/build.mjs";
import { ensureCargoJobs } from "./lib/cargo.mjs";
import { readJson } from "./lib/json.mjs";
import { assertReleaseClean } from "./lib/release-scan.mjs";
import { confirm, repoRoot, runMain } from "./lib/program.mjs";
import {
  ADVISORY_CHECKS,
  CHANGELOG,
  RECORD_FILE,
  RELEASE_NOTES,
  RELEASE_PUBKEY,
  dependabotAlertsArgs,
  downloadBase,
  githubNotes,
  githubReleaseCommands,
  githubSlug,
  isPrerelease,
  openAlerts,
  releasePage,
  releaseSection,
  releaseTag,
  releasedChangelog,
  releasesCopyDir,
  staleReleaseFolders,
  updateBase,
  updateNotes,
} from "./lib/release.mjs";
import { output, run } from "./lib/run.mjs";
import { compareVersions, parseVersion } from "./lib/update-manifest.mjs";
import { devKeyPaths } from "./lib/updater-key.mjs";
import { CARGO_TOML, setVersion, workspaceRepository } from "./lib/version.mjs";
import { masterOf, publishPushes } from "./lib/push-plan.mjs";
import { assertWorkFolder, currentBranch, originOf } from "./lib/work-folder.mjs";
import { writeUpdateManifest } from "./update-manifest.mjs";

/** The architecture and installers of a release (ADR 0203). */
const ARCH = "x64";
const BUNDLES = "nsis";

/**
 * The local verification before a release (docs/dev-setup.md
 * "Verification (no hosted CI)"), without the steps for builds a release
 * does not ship (ARM64, MSI) and the installer smoke tests and the perf
 * run, which stay by hand. The check runs with the advisories (ADR 0209).
 *
 * @type {{ command: string, args: string[], env?: Record<string, string> }[]}
 */
const CHECKS = [
  { command: "npm", args: ["ci"] },
  ...ADVISORY_CHECKS,
  { command: "npm", args: ["test"] },
  { command: "node", args: ["--test", "scripts/test/*.test.mjs"] },
  { command: "npm", args: ["run", "build"] },
  { command: "cargo", args: ["test", "--workspace"] },
  // `npm run e2e` without its CLI build: the tests above built
  // target/debug/nail, which `cargo build -p nail-cli` would compile again
  // with other dependency features (ADR 0214).
  { command: "npm", args: ["run", "build:desktop"] },
  { command: "npm", args: ["run", "e2e:only"] },
  { command: "npm", args: ["run", "visual"] },
  { command: "npm", args: ["run", "e2e:only", "--", "desktop"], env: { NAIL_E2E_DESKTOP: "1" } },
  { command: "cargo", args: ["test", "-p", "nail-mapi", "--target", "i686-pc-windows-msvc"] },
];

/** @param {string} rel */
const read = (rel) => readFileSync(path.join(repoRoot, rel), "utf8");

/** @param {string[]} args */
const git = (args) => output("git", args, { shell: false });

/** The public repository (`[workspace.package] repository`). */
function repository() {
  return workspaceRepository(read(CARGO_TOML));
}

/**
 * The release folder of a version (gitignored build output).
 *
 * @param {string} version
 */
function releaseDir(version) {
  return path.join(buildBase(process.env, repoRoot), "release", version);
}

/**
 * Today as `YYYY-MM-DD` (UTC).
 */
function today() {
  return new Date().toISOString().slice(0, 10);
}

/**
 * The options of `prepare`.
 *
 * @param {string[]} argv
 */
function prepareArgs(argv) {
  const o = { version: "", skipChecks: false, dryRun: false, devUpdaterKey: false };
  forEachArg(argv, (arg, { value }) => {
    if (arg === "--version") o.version = value();
    else if (arg === "--skip-checks") o.skipChecks = true;
    else if (arg === "--dry-run") o.dryRun = true;
    else if (arg === "--dev-updater-key") o.devUpdaterKey = true;
    else throw new Error(`unknown option ${arg}`);
  });
  if (!o.version) throw new Error("--version is required");
  parseVersion(o.version);
  if (o.devUpdaterKey && !o.dryRun) {
    throw new Error("--dev-updater-key is for a --dry-run only: a release is signed with its key");
  }
  return o;
}

/**
 * The update key for the installer build: the environment of that one
 * command and the public half the signatures are checked against.
 *
 * @param {boolean} dev
 */
function updateKey(dev) {
  if (dev) {
    // Only the committed public half is read; the build finds the private one.
    const { publicKey } = devKeyPaths({ keysDir: "", repoRoot });
    return {
      buildArgs: ["--dev-updater-key"],
      env: process.env,
      publicKey: readFileSync(publicKey, "utf8"),
    };
  }
  if (!process.env.TAURI_SIGNING_PRIVATE_KEY && !process.env.TAURI_SIGNING_PRIVATE_KEY_PATH) {
    throw new Error(
      "no update key: set TAURI_SIGNING_PRIVATE_KEY_PATH (and TAURI_SIGNING_PRIVATE_KEY_PASSWORD) for this command",
    );
  }
  const pubkeyFile = path.join(repoRoot, RELEASE_PUBKEY);
  return {
    buildArgs: [],
    env: { ...process.env, NAIL_UPDATER_PUBKEY_FILE: pubkeyFile, NAIL_UPDATER_PUBKEY: "" },
    publicKey: readFileSync(pubkeyFile, "utf8"),
  };
}

/** @param {string[]} argv */
function prepare(argv) {
  assertWorkFolder("npm run release:prepare");
  const o = prepareArgs(argv);
  // Every cargo below (checks, tests, installer) inherits it (ADR 0214).
  ensureCargoJobs();
  const { version } = o;
  const tag = releaseTag(version);
  const repo = repository();
  if (git(["status", "--porcelain"])) throw new Error("the checkout has uncommitted files");
  if (git(["tag", "--list", tag])) throw new Error(`${tag} exists already`);
  const section = releaseSection(read(RELEASE_NOTES), version);
  if (!section)
    throw new Error(`${RELEASE_NOTES} has no section for ${version} (## … (\`${version}\`))`);
  const key = updateKey(o.devUpdaterKey);

  // The version and the changelog; Cargo.lock follows the workspace.
  const changed = setVersion(repoRoot, version);
  run("cargo", ["update", "--workspace"], { shell: false });
  const page = releasePage(repo, version);
  const changelog = read(CHANGELOG);
  writeFileSync(
    path.join(repoRoot, CHANGELOG),
    releasedChangelog(changelog, { version, date: today(), page }),
  );
  const restore = () => {
    run("git", ["checkout", "--", "."], { shell: false });
  };

  try {
    if (!o.skipChecks) {
      const alerts = openAlerts(
        output("gh", dependabotAlertsArgs(githubSlug(repo)), { shell: false }),
      );
      if (alerts.length > 0) {
        throw new Error(
          "open Dependabot alerts (fix them, or dismiss an accepted risk on GitHub " +
            `with its reason, ADR 0209):\n${alerts.join("\n")}`,
        );
      }
      for (const check of CHECKS) {
        const env = check.env && { ...withoutUpdaterSecrets(process.env), ...check.env };
        run(check.command, check.args, env ? { env } : {});
      }
    }
    const dir = releaseDir(version);
    rmSync(dir, { recursive: true, force: true });
    const artifacts = path.join(dir, ARCH);
    run(
      "node",
      [
        "scripts/build-installer.mjs",
        "--arch",
        ARCH,
        "--bundles",
        BUNDLES,
        "--out",
        artifacts,
        "--update-base",
        updateBase(repo),
        ...key.buildArgs,
      ],
      // The one command that gets the update key; it passes it on only to
      // the bundler.
      { env: key.env, shell: false },
    );
    const updates = path.join(dir, "updates");
    const manifest = writeUpdateManifest({
      version,
      artifacts: [artifacts],
      downloadBase: downloadBase(repo, version),
      out: updates,
      notes: updateNotes(section, page),
      pubDate: new Date().toISOString(),
      publicKey: key.publicKey,
    });
    const notes = path.join(dir, "notes.md");
    writeFileSync(notes, githubNotes(section, repo, version));
    // Everything that is published, before anything is copied or committed
    // (ADR 0284; build-installer.mjs scanned the payload before bundling).
    assertReleaseClean([artifacts, updates, notes], {
      repoRoot,
      what: `release ${version}`,
    });

    /** @type {import("./lib/release.mjs").ReleaseRecord} */
    const record = {
      version,
      tag,
      prerelease: isPrerelease(version),
      commit: null,
      artifacts,
      notes,
      manifest,
    };
    if (o.dryRun) {
      restore();
      console.log(`\nDry run: built into ${dir}; nothing committed, the version files restored.`);
      return;
    }
    run("git", ["add", "--", CHANGELOG, "Cargo.lock", ...changed], { shell: false });
    run("git", ["commit", "-m", `chore(release): release ${version}`], { shell: false });
    record.commit = git(["rev-parse", "HEAD"]);
    writeFileSync(path.join(dir, RECORD_FILE), `${JSON.stringify(record, null, 2)}\n`);
    console.log(`\nRelease ${version} committed (${record.commit.slice(0, 8)}); files in ${dir}.`);
    const copies = releasesCopyDir({ root: repoRoot, master: masterOf(repoRoot) });
    if (copies !== undefined) {
      const copy = path.join(copies, version);
      rmSync(copy, { recursive: true, force: true });
      cpSync(dir, copy, { recursive: true });
      console.log(`Copied to ${copy}.`);
    }
    console.log("Try the installer, then publish it with: npm run release:publish");
  } catch (error) {
    if (!git(["log", "-1", "--format=%s"]).endsWith(`release ${version}`)) restore();
    throw error;
  }
}

/**
 * The options of `publish`.
 *
 * @param {string[]} argv
 */
function publishArgs(argv) {
  const o = { version: "", yes: false, remote: "github" };
  forEachArg(argv, (arg, { value }) => {
    if (arg === "--version") o.version = value();
    else if (arg === "--yes") o.yes = true;
    else if (arg === "--remote") o.remote = value();
    else throw new Error(`unknown option ${arg}`);
  });
  return o;
}

/**
 * The record of `version`, or of the newest prepared release.
 *
 * @param {string} version
 */
function releaseRecord(version) {
  let chosen = version;
  if (!chosen) {
    const root = path.join(buildBase(process.env, repoRoot), "release");
    const prepared = existsSync(root)
      ? readdirSync(root).filter((v) => existsSync(path.join(root, v, RECORD_FILE)))
      : [];
    chosen = prepared.sort(compareVersions).at(-1) ?? "";
    if (!chosen) throw new Error("no prepared release; run npm run release:prepare first");
  }
  const file = path.join(releaseDir(chosen), RECORD_FILE);
  if (!existsSync(file)) throw new Error(`no prepared release ${chosen} (${file})`);
  const record = /** @type {import("./lib/release.mjs").ReleaseRecord} */ (readJson(file));
  if (!record.commit) throw new Error(`release ${chosen} was a dry run`);
  return /** @type {import("./lib/release.mjs").ReleaseRecord & { commit: string }} */ (record);
}

/**
 * Whether a command succeeds (its output discarded).
 *
 * @param {string} command
 * @param {string[]} args
 */
function succeeds(command, args) {
  try {
    output(command, args, { shell: false });
    return true;
  } catch {
    return false;
  }
}

/** @param {string[]} argv */
async function publish(argv) {
  assertWorkFolder("npm run release:publish");
  const o = publishArgs(argv);
  const record = releaseRecord(o.version);
  const { version, tag, commit } = record;
  const repo = repository();
  const slug = githubSlug(repo);
  const branch = currentBranch(repoRoot);
  if (!succeeds("git", ["merge-base", "--is-ancestor", commit, "HEAD"])) {
    throw new Error(`the release commit ${commit.slice(0, 8)} is not on ${branch}`);
  }
  if (!succeeds("gh", ["auth", "status"]))
    throw new Error("the GitHub CLI is not signed in (gh auth login)");

  console.log(
    `Publish Nail ${version}: tag ${tag} at ${commit.slice(0, 8)}, push ${branch}, GitHub release on ${slug}.`,
  );
  if (!o.yes && !(await confirm("Go on? [y/N] "))) {
    console.error("Not published (answer y, or pass --yes where nothing can be typed).");
    return 1;
  }

  // 1. The tag (an existing one must name the release commit).
  const tagged = succeeds("git", ["rev-parse", "--verify", "--quiet", `refs/tags/${tag}`])
    ? git(["rev-parse", `${tag}^{commit}`])
    : null;
  if (tagged && tagged !== commit) throw new Error(`${tag} exists and names ${tagged.slice(0, 8)}`);
  if (!tagged)
    run("git", ["tag", "--annotate", tag, "--message", `Nail ${version}`, commit], {
      shell: false,
    });

  // 2. The pushes: origin, then the public remote (from the master, if
  // there is one, ADR 0205).
  const pushes = publishPushes({
    branch,
    tag,
    remote: o.remote,
    origin: originOf(repoRoot),
    master: o.remote === "origin" ? undefined : masterOf(repoRoot),
  });
  for (const args of pushes) run("git", args, { shell: false });

  // 3. The GitHub release with every built file and the update manifest,
  // marked Latest unless it is a pre-release (ADR 0210).
  if (!existsSync(record.manifest)) throw new Error(`no update manifest ${record.manifest}`);
  const commands = githubReleaseCommands({
    slug,
    version,
    files: readdirSync(record.artifacts).map((f) => path.join(record.artifacts, f)),
    manifest: record.manifest,
    notes: record.notes,
    exists: succeeds("gh", ["release", "view", tag, "--repo", slug]),
  });
  for (const args of commands) run("gh", args, { shell: false });
  console.log(`\nPublished: ${releasePage(repo, version)}`);

  // 4. The releases folder keeps the newest versions only (GitHub keeps all).
  const copies = releasesCopyDir({ root: repoRoot, master: masterOf(repoRoot) });
  if (copies !== undefined && existsSync(copies)) {
    for (const name of staleReleaseFolders(readdirSync(copies))) {
      rmSync(path.join(copies, name), { recursive: true, force: true });
      console.log(`Removed the old local copy ${path.join(copies, name)}.`);
    }
  }
  return 0;
}

/** @param {string[]} argv */
async function main(argv) {
  const [command, ...rest] = argv;
  if (command === "prepare") {
    prepare(rest);
    return 0;
  }
  if (command === "publish") return publish(rest);
  throw new Error("usage: node scripts/release.mjs prepare|publish [options]");
}

await runMain(import.meta.url, main);
