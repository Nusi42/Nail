/**
 * The third-party licence list "About Nail" shows (R11, ADR 0269): the
 * packages that ship in a build with their licences, from the same data
 * and selection as the release SBOMs (scripts/lib/sbom.mjs): `cargo
 * metadata` for the crates reachable from the shipped binaries through
 * normal dependencies, package-lock.json for the UI's production packages.
 * Workspace members and Nail's own (linked) npm packages are left out. No
 * network: the npm packages' addresses come from their installed
 * package.json files when present.
 *
 * The value is `nail_api::about::ThirdPartyLicences` on the wire: `{
 * packages: [{ name, version, licence, url, ecosystem }] }`, sorted by
 * ecosystem (`cargo` before `npm`), name, version. The Rust side reads the
 * golden file of scripts/test/licences.test.mjs to pin the shape.
 */

import contract from "../../ui/src/api/generated/constants.json" with { type: "json" };
import { shippedNpmPackages, shippedPackageIds } from "./sbom.mjs";

/**
 * One package of the list (`nail_api::about::ThirdPartyPackage`).
 *
 * @typedef {object} ThirdPartyPackage
 * @property {string} name
 * @property {string} version
 * @property {string | null} licence
 * @property {string | null} url
 * @property {string} ecosystem one of the generated `PACKAGE_ECOSYSTEM_VALUES`
 */

/** @typedef {{ packages: ThirdPartyPackage[] }} ThirdPartyLicences */

/**
 * The fields of an installed package.json used here.
 *
 * @typedef {object} PackageJson
 * @property {string | { type?: string }} [license]
 * @property {string | { url?: string }} [repository]
 * @property {string} [homepage]
 */

/** The ecosystems in their documented order (`PackageEcosystem`). */
const ECOSYSTEMS = contract.PACKAGE_ECOSYSTEM_VALUES;

/**
 * An `https://` address for a repository or homepage as packages write it
 * (`git+https://….git`, `git://…`, `git@github.com:o/r`, `github:o/r`,
 * `o/r`), or `null` for anything else.
 *
 * @param {string | null | undefined} value
 * @returns {string | null}
 */
export function webAddress(value) {
  let url = value?.trim() ?? "";
  if (!url) return null;
  const shorthand = /^(?:github:)?([\w.-]+\/[\w.-]+)$/.exec(url);
  if (shorthand) url = `https://github.com/${shorthand[1] ?? ""}`;
  url = url
    .replace(/^git\+/, "")
    .replace(/^git:\/\//, "https://")
    .replace(/^(?:ssh:\/\/)?git@([^:/]+)[:/]/, "https://$1/")
    .replace(/\.git$/, "")
    .replace(/\/+$/, "");
  return /^https:\/\/[^\s/]+\.[^\s/]+(?:\/\S*)?$/.test(url) ? url : null;
}

/**
 * `value` trimmed, or `null` when nothing is left.
 *
 * @param {string | null | undefined} value
 * @returns {string | null}
 */
function nonEmpty(value) {
  const text = value?.trim() ?? "";
  return text === "" ? null : text;
}

/**
 * Compares two strings by UTF-16 code units (Rust's `String` order for the
 * ASCII names and versions packages use).
 *
 * @param {string} a
 * @param {string} b
 */
function byCode(a, b) {
  return a < b ? -1 : a > b ? 1 : 0;
}

/**
 * Sorts into the documented order and keeps each name@version once (an npm
 * package installed at several locations; a licence or address one copy
 * names is kept).
 *
 * @param {ThirdPartyPackage[]} packages
 * @returns {ThirdPartyLicences}
 */
export function sortedLicences(packages) {
  const sorted = [...packages].sort(
    (a, b) =>
      ECOSYSTEMS.indexOf(a.ecosystem) - ECOSYSTEMS.indexOf(b.ecosystem) ||
      byCode(a.name, b.name) ||
      byCode(a.version, b.version),
  );
  /** @type {ThirdPartyPackage[]} */
  const out = [];
  for (const p of sorted) {
    const last = out.at(-1);
    if (last?.ecosystem === p.ecosystem && last.name === p.name && last.version === p.version) {
      last.licence ??= p.licence;
      last.url ??= p.url;
    } else {
      out.push({ ...p });
    }
  }
  return { packages: out };
}

/**
 * The crates that ship (reachable from `roots` through normal
 * dependencies), without the workspace's own.
 *
 * @param {import("./sbom.mjs").CargoMetadata} metadata
 * @param {string[]} roots
 * @returns {ThirdPartyPackage[]}
 */
export function cargoPackages(metadata, roots) {
  const ids = shippedPackageIds(metadata, roots);
  return metadata.packages
    .filter((p) => ids.has(p.id) && !metadata.workspace_members.includes(p.id))
    .map((p) => ({
      name: p.name,
      version: p.version,
      licence: nonEmpty(p.license),
      url: webAddress(p.repository) ?? webAddress(p.homepage),
      ecosystem: /** @type {const} */ ("cargo"),
    }));
}

/**
 * A package.json `license` as an SPDX expression (the old object form
 * `{ type }` too).
 *
 * @param {PackageJson["license"]} license
 * @returns {string | null}
 */
function packageLicence(license) {
  const value = typeof license === "string" ? license : license?.type;
  return nonEmpty(value);
}

/**
 * The npm packages `workspace` ships, without Nail's own (linked workspace
 * packages). `readPackage(location)` reads the installed package.json at a
 * package-lock location (`null` when it is not installed).
 *
 * @param {{ packages: Partial<Record<string, import("./sbom.mjs").LockEntry>> }} lock
 * @param {string} workspace
 * @param {(location: string) => PackageJson | null} readPackage
 * @returns {ThirdPartyPackage[]}
 */
export function npmPackages(lock, workspace, readPackage) {
  const { edges, entryAt, nameAt, versionAt } = shippedNpmPackages(lock.packages, workspace);
  return [...edges.keys()]
    .filter((location) => !entryAt(location).link)
    .map((location) => {
      const installed = readPackage(location);
      const repository = installed?.repository;
      return {
        name: nameAt(location),
        version: versionAt(location),
        licence: nonEmpty(entryAt(location).license) ?? packageLicence(installed?.license),
        url:
          webAddress(typeof repository === "string" ? repository : repository?.url) ??
          webAddress(installed?.homepage),
        ecosystem: /** @type {const} */ ("npm"),
      };
    });
}

/**
 * The whole list: the shipped crates and the UI's npm packages.
 *
 * @param {{ metadata: import("./sbom.mjs").CargoMetadata, roots: string[],
 *   lock: { packages: Partial<Record<string, import("./sbom.mjs").LockEntry>> },
 *   workspace: string, readPackage: (location: string) => PackageJson | null }} options
 * @returns {ThirdPartyLicences}
 */
export function thirdPartyLicences({ metadata, roots, lock, workspace, readPackage }) {
  return sortedLicences([
    ...cargoPackages(metadata, roots),
    ...npmPackages(lock, workspace, readPackage),
  ]);
}
