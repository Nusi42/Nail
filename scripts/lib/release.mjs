/**
 * Releases (ADR 0203): the facts and texts `scripts/release.mjs` derives
 * from the repository. Pure helpers; tests in scripts/test/release.test.mjs.
 *
 * - The user-facing notes are the version's section of
 *   `userDocs/en/release-notes.md` (`## … (\`X.Y.Z\`)`): the GitHub release
 *   shows it with links into the tagged sources, the update dialog its
 *   introduction as plain text with a link to the release.
 * - `CHANGELOG.md` (Keep a Changelog) gets its `[Unreleased]` entries
 *   under the version and date.
 * - The update manifest `latest.json` is an asset of the version's own
 *   release, and a release (not a pre-release) is marked Latest, so the
 *   app's one update address is GitHub's latest release:
 *   `<repository>/releases/latest/download/latest.json` (ADR 0210; no
 *   channels). A pre-release is never marked Latest, so it is never offered.
 */

import { parseJson } from "./json.mjs";
import { MANIFEST_FILE, compareVersions, parseVersion } from "./update-manifest.mjs";
import { pathSetting } from "./work-folder.mjs";
import { releasePage, releaseTag } from "./release-links.mjs";

export { releasePage, releaseTag };

/** The user-facing release notes. */
export const RELEASE_NOTES = "userDocs/en/release-notes.md";

/** The developer-facing changelog. */
export const CHANGELOG = "CHANGELOG.md";

/** The public half of the release update key. */
export const RELEASE_PUBKEY = "packaging/updater/release.pub";

/** The release record `release:prepare` writes and `release:publish` reads. */
export const RECORD_FILE = "release.json";

/**
 * What `release:prepare` hands to `release:publish`.
 *
 * @typedef {object} ReleaseRecord
 * @property {string} version
 * @property {string} tag
 * @property {boolean} prerelease a `-beta…` version: never marked Latest
 * @property {string | null} commit the release commit (null for a dry run)
 * @property {string} artifacts the folder with the files of the GitHub release
 * @property {string} notes the GitHub release's text (Markdown file)
 * @property {string} manifest the release's `latest.json` (an asset of it too)
 */

/**
 * The setting naming the folder where `release:prepare` keeps a copy of
 * each committed release (`<folder>/X.Y.Z/`, the files of the build's
 * release folder).
 */
export const RELEASES_DIR_SETTING = "NAIL_RELEASES_DIR";

/**
 * Where `release:prepare` copies a release, `undefined` for nowhere: the
 * {@link pathSetting} `NAIL_RELEASES_DIR` (environment, the checkout's
 * `.env.local`, its master's `.env.local`).
 *
 * @param {{ root: string, master?: string, env?: NodeJS.ProcessEnv }} where
 * @returns {string | undefined}
 */
export function releasesCopyDir(where) {
  return pathSetting(RELEASES_DIR_SETTING, where);
}

/**
 * How many released versions the releases folder keeps: `release:publish`
 * removes the copies of older ones there (GitHub keeps every release).
 */
export const KEEP_RELEASES = 5;

/** A releases-folder entry: a version, optionally followed by `_` and more (`0.8.17_<date>_<commit>`). */
const RELEASE_FOLDER = /^(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)(?:_.*)?$/;

/**
 * The entries of a releases folder to remove: everything of a version
 * older than the newest `keep` versions found there. Entries that do not
 * start with a version are never removed.
 *
 * @param {readonly string[]} names
 * @param {number} [keep]
 * @returns {string[]}
 */
export function staleReleaseFolders(names, keep = KEEP_RELEASES) {
  /** @type {Map<string, string[]>} */
  const byVersion = new Map();
  for (const name of names) {
    const version = RELEASE_FOLDER.exec(name)?.[1];
    if (version === undefined) continue;
    try {
      parseVersion(version);
    } catch {
      continue;
    }
    byVersion.set(version, [...(byVersion.get(version) ?? []), name]);
  }
  const newestFirst = [...byVersion.keys()].sort((a, b) => compareVersions(b, a));
  return newestFirst
    .slice(keep)
    .flatMap((v) => byVersion.get(v) ?? [])
    .sort();
}

/**
 * Whether a version is a pre-release (`0.9.0-beta.1`): its GitHub release
 * is never marked Latest, so installed copies are never offered it.
 *
 * @param {string} version
 */
export function isPrerelease(version) {
  return parseVersion(version).pre.length > 0;
}

/**
 * `owner/name` of a GitHub repository URL (for `gh --repo`).
 *
 * @param {string} repository `https://github.com/<owner>/<name>`
 */
export function githubSlug(repository) {
  const match = /^https:\/\/github\.com\/([^/]+\/[^/]+?)(?:\.git)?\/?$/.exec(repository);
  if (!match?.[1]) throw new Error(`not a GitHub repository URL: ${repository}`);
  return match[1];
}

/**
 * The update base built into the app (`build-installer.mjs --update-base`):
 * the downloads of GitHub's latest release.
 *
 * @param {string} repository
 */
export function updateBase(repository) {
  return `${repository}/releases/latest/download`;
}

/**
 * The one update address the app asks: `latest.json` of the latest release.
 *
 * @param {string} repository
 */
export function updateManifestUrl(repository) {
  return `${updateBase(repository)}/${MANIFEST_FILE}`;
}

/**
 * The downloads of a version's release (where its manifest points).
 *
 * @param {string} repository
 * @param {string} version
 */
export function downloadBase(repository, version) {
  return `${repository}/releases/download/${releaseTag(version)}`;
}

/**
 * The `gh` calls that publish a version's GitHub release: every built file
 * and the update manifest as assets. A new release is created as Latest (a
 * pre-release: as a pre-release, never Latest); an existing one (a re-run
 * after a failure) gets its files replaced and, unless it is a
 * pre-release, is marked Latest again.
 *
 * @param {{ slug: string, version: string, files: string[], manifest: string,
 *   notes: string, exists: boolean }} release
 * @returns {string[][]}
 */
export function githubReleaseCommands({ slug, version, files, manifest, notes, exists }) {
  const tag = releaseTag(version);
  const assets = [...files, manifest];
  const pre = isPrerelease(version);
  if (exists) {
    const upload = ["release", "upload", tag, ...assets, "--repo", slug, "--clobber"];
    return pre ? [upload] : [upload, ["release", "edit", tag, "--repo", slug, "--latest"]];
  }
  return [
    [
      "release",
      "create",
      tag,
      ...assets,
      "--repo",
      slug,
      "--verify-tag",
      "--title",
      `Nail ${version}`,
      "--notes-file",
      notes,
      ...(pre ? ["--prerelease", "--latest=false"] : ["--latest"]),
    ],
  ];
}

/** @param {string} text */
function escapeRegExp(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/**
 * The version's section of the release notes (without its heading), or
 * `null` when there is none.
 *
 * @param {string} markdown `userDocs/en/release-notes.md`
 * @param {string} version
 */
export function releaseSection(markdown, version) {
  const heading = new RegExp(`^## .*\\(\`${escapeRegExp(version)}\`\\)[ \\t]*$`, "m");
  const match = heading.exec(markdown);
  if (!match) return null;
  const rest = markdown.slice(match.index + match[0].length);
  const next = rest.search(/^## /m);
  return (next < 0 ? rest : rest.slice(0, next)).trim();
}

/**
 * `markdown` with relative links (`[a](other.md)`) pointing below `base`.
 *
 * @param {string} markdown
 * @param {string} base
 */
export function absoluteLinks(markdown, base) {
  return markdown.replace(/\]\((?![a-z][a-z0-9+.-]*:|#|\/)([^)\s]+)\)/gi, `](${base}/$1)`);
}

/**
 * `markdown` with every link reduced to its text.
 *
 * @param {string} markdown
 */
export function plainLinks(markdown) {
  return markdown.replace(/\[([^\]]+)\]\([^)]*\)/g, "$1");
}

/**
 * `markdown` with the lines of each paragraph and list item joined: a
 * GitHub release shows every line break. Code blocks stay as they are.
 *
 * @param {string} markdown
 */
export function unwrapped(markdown) {
  /** @type {string[]} */
  const lines = [];
  let fenced = false;
  for (const line of markdown.split("\n")) {
    const text = line.trim();
    if (text.startsWith("```")) fenced = !fenced;
    const previous = lines.at(-1);
    const starts = /^(?:#|[-*+] |\d+\. |```|>|\|)/.test(text);
    if (!fenced && text && !starts && previous?.trim() && !/^(?:#|```)/.test(previous.trim())) {
      lines[lines.length - 1] = `${previous} ${text}`;
    } else {
      lines.push(line);
    }
  }
  return lines.join("\n");
}

/**
 * The GitHub release's text: the section, its lines unwrapped and its
 * links into the tagged sources.
 *
 * @param {string} section
 * @param {string} repository
 * @param {string} version
 */
export function githubNotes(section, repository, version) {
  const base = `${repository}/blob/${releaseTag(version)}/${RELEASE_NOTES.replace(/\/[^/]+$/, "")}`;
  return `${absoluteLinks(unwrapped(section), base)}\n`;
}

/**
 * The update dialog's text: the section's introduction (before its first
 * subheading) as plain text, and where the rest is.
 *
 * @param {string} section
 * @param {string} page the release page
 */
export function updateNotes(section, page) {
  const intro = section.split(/^### /m)[0]?.trim() ?? "";
  const text = plainLinks(intro).replace(/\s*\n\s*/g, " ");
  return `${text}\n\nAll changes: ${page}`.trim();
}

/**
 * `CHANGELOG.md` with its `[Unreleased]` entries under `version` and
 * `date`, and a link to the release; unchanged when the version is there.
 *
 * @param {string} changelog
 * @param {{ version: string, date: string, page: string }} release
 */
export function releasedChangelog(changelog, { version, date, page }) {
  if (changelog.includes(`## [${version}]`)) return changelog;
  const unreleased = "## [Unreleased]\n";
  if (!changelog.includes(unreleased)) throw new Error(`${CHANGELOG} has no ## [Unreleased]`);
  const moved = changelog.replace(unreleased, `${unreleased}\n## [${version}] — ${date}\n`);
  const link = `[${version}]: ${page}\n`;
  const firstLink = moved.search(/^\[[^\]]+\]: /m);
  return firstLink < 0
    ? `${moved.trimEnd()}\n\n${link}`
    : moved.slice(0, firstLink) + link + moved.slice(firstLink);
}

/**
 * The advisory checks of `release:prepare` (ADR 0209), with network: the
 * RustSec database through `cargo deny` (`npm run check -- --advisories`)
 * and the npm registry's advisories for what the UI ships (`npm audit
 * --omit=dev`). GitHub's own database (Dependabot) has advisories the other
 * two lack; {@link openAlerts} reads those.
 *
 * @type {{ command: string, args: string[] }[]}
 */
export const ADVISORY_CHECKS = [
  { command: "npm", args: ["run", "check", "--", "--advisories"] },
  { command: "npm", args: ["audit", "--omit=dev"] },
];

/**
 * A Dependabot alert, as far as the release check reads it.
 *
 * @typedef {object} DependabotAlert
 * @property {number} number
 * @property {{ package: { ecosystem: string, name: string }, manifest_path: string, scope: string | null }} dependency
 * @property {{ ghsa_id: string, severity: string, summary: string }} security_advisory
 */

/**
 * `gh` arguments that print the repository's open Dependabot alerts, one
 * JSON object per line (every page).
 *
 * @param {string} slug `owner/name`
 */
export function dependabotAlertsArgs(slug) {
  return [
    "api",
    "--paginate",
    "--jq",
    ".[]",
    `repos/${slug}/dependabot/alerts?state=open&per_page=100`,
  ];
}

/**
 * The open alerts from the output of {@link dependabotAlertsArgs}, one line
 * each (empty when there are none). An accepted risk is dismissed on
 * GitHub with its reason, so it no longer blocks a release.
 *
 * @param {string} text
 * @returns {string[]}
 */
export function openAlerts(text) {
  return text
    .split("\n")
    .filter((line) => line.trim() !== "")
    .map((line) => {
      const alert = /** @type {DependabotAlert} */ (parseJson(line));
      const { dependency: dep, security_advisory: advisory } = alert;
      return (
        `#${String(alert.number)} ${advisory.severity} ${dep.package.ecosystem} ${dep.package.name} ` +
        `(${dep.manifest_path}, ${dep.scope ?? "unknown"}): ${advisory.ghsa_id} ${advisory.summary}`
      );
    });
}
