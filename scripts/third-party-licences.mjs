#!/usr/bin/env node
/**
 * Writes the third-party licence list "About Nail" shows (R11, ADR 0269):
 * the crates and the UI's npm packages that ship, with their licences, from
 * the same data and selection as the release SBOMs (scripts/sbom.mjs). The
 * release build points `NAIL_THIRD_PARTY_LICENCES` at the file, and
 * `nail-build-info` embeds it into the binaries; builds without it answer
 * `null` and About links the release page.
 *
 * Usage: node scripts/third-party-licences.mjs [--out FILE] [--target TRIPLE]
 * Default out: <build dir>/third-party-licences.json (see
 * scripts/lib/build.mjs buildBase); default target: x86_64-pc-windows-msvc.
 * Needs cargo and an installed node_modules, no network.
 */
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { forEachArg } from "./lib/args.mjs";
import { assertOutsideRepo, buildBase } from "./lib/build.mjs";
import { readJson } from "./lib/json.mjs";
import { thirdPartyLicences } from "./lib/licences.mjs";
import { repoRoot, runMain } from "./lib/program.mjs";
import { DEFAULT_TARGET, ROOTS, UI_WORKSPACE, cargoMetadata, packageLock } from "./sbom.mjs";

/** The file name under the build directory. */
export const LICENCES_FILE = "third-party-licences.json";

/** The variable nail-build-info embeds the list from (`LICENCES_ENV` there). */
export const LICENCES_ENV = "NAIL_THIRD_PARTY_LICENCES";

/**
 * The installed package.json at a package-lock location, or `null`.
 *
 * @param {string} location
 * @returns {import("./lib/licences.mjs").PackageJson | null}
 */
function installedPackage(location) {
  const file = path.join(repoRoot, location, "package.json");
  return existsSync(file)
    ? /** @type {import("./lib/licences.mjs").PackageJson} */ (readJson(file))
    : null;
}

/**
 * Writes the list to `outFile` (outside the repository) and answers the
 * file and how many packages it names.
 *
 * @param {{ outFile: string, target?: string }} options
 */
export function writeThirdPartyLicences({ outFile, target = DEFAULT_TARGET }) {
  assertOutsideRepo(outFile, repoRoot);
  const licences = thirdPartyLicences({
    metadata: cargoMetadata(target),
    roots: ROOTS,
    lock: packageLock(),
    workspace: UI_WORKSPACE,
    readPackage: installedPackage,
  });
  mkdirSync(path.dirname(outFile), { recursive: true });
  writeFileSync(outFile, JSON.stringify(licences, null, 2) + "\n");
  return { file: outFile, packages: licences.packages.length };
}

await runMain(import.meta.url, (argv) => {
  /** @type {{ outFile?: string, target?: string }} */
  const options = {};
  forEachArg(argv, (arg, { value }) => {
    if (arg === "--out") options.outFile = path.resolve(value());
    else if (arg === "--target") options.target = value();
    else throw new Error(`unknown argument ${arg}`);
  });
  const outFile = options.outFile ?? path.join(buildBase(process.env, repoRoot), LICENCES_FILE);
  const result = writeThirdPartyLicences({ outFile, target: options.target });
  console.log(`Third-party licences: ${result.file} (${String(result.packages)} packages)`);
});
