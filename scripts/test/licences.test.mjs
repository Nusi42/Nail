// Tests of scripts/lib/licences.mjs. Run: node --test scripts/test/
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import {
  cargoPackages,
  npmPackages,
  sortedLicences,
  thirdPartyLicences,
  webAddress,
} from "../lib/licences.mjs";
import { cargoDep, cargoPackage, smallWorkspace } from "./cargo-fixtures.mjs";

/**
 * The golden list: what the fixtures below give. The Rust side
 * (`nail-core` `third_party_licences_from_json`) reads the same file, so
 * the JSON shape stays `nail_api::about::ThirdPartyLicences`.
 */
const GOLDEN = path.join(
  path.dirname(fileURLToPath(import.meta.url)),
  "fixtures",
  "third-party-licences.json",
);

/** The shared small workspace plus a patched path crate (libsqlite3-sys). */
function metadata() {
  const workspace = smallWorkspace();
  workspace.packages.push(cargoPackage("libsqlite3-sys", "0.38.2", null, { license: "MIT" }));
  workspace.resolve.nodes.push({ id: "libsqlite3-sys 0.38.2", deps: [] });
  workspace.resolve.nodes
    .find((n) => n.id === "core 0.1.0")
    ?.deps.push(cargoDep("libsqlite3-sys 0.38.2", null));
  return workspace;
}

const LOCK = {
  packages: {
    "": { name: "root", workspaces: ["ui", "packages/kit"] },
    ui: {
      name: "@nail/ui",
      version: "0.1.0",
      dependencies: { react: "^19", "@scope/lib": "^1", "@nail/kit": "*" },
      devDependencies: { vitest: "^4" },
    },
    "node_modules/@nail/ui": { resolved: "ui", link: true },
    "node_modules/@nail/kit": { resolved: "packages/kit", link: true },
    "node_modules/react": { version: "19.0.0", license: "MIT" },
    "node_modules/@scope/lib": {
      version: "1.0.0",
      dependencies: { react: "^19", tslib: "^2" },
    },
    "node_modules/@scope/lib/node_modules/react": { version: "19.0.0", license: "MIT" },
    "node_modules/tslib": { version: "2.0.0", license: "0BSD" },
    "node_modules/vitest": { version: "4.0.0", dev: true },
  },
};

/** @type {Record<string, import("../lib/licences.mjs").PackageJson>} */
const INSTALLED = {
  "node_modules/react": {
    homepage: "https://react.dev/",
    repository: { url: "git+https://github.com/facebook/react.git" },
  },
  "node_modules/@scope/lib": { license: { type: "ISC" }, repository: "github:scope/lib" },
  "node_modules/tslib": { repository: "git@github.com:microsoft/tslib.git" },
};

/** @param {string} location */
const readPackage = (location) => INSTALLED[location] ?? null;

test("repository and homepage values become https addresses", () => {
  assert.equal(webAddress("https://github.com/a/b"), "https://github.com/a/b");
  assert.equal(webAddress("git+https://github.com/a/b.git"), "https://github.com/a/b");
  assert.equal(webAddress("git://github.com/a/b.git"), "https://github.com/a/b");
  assert.equal(webAddress("git@github.com:a/b.git"), "https://github.com/a/b");
  assert.equal(webAddress("ssh://git@gitlab.com/a/b"), "https://gitlab.com/a/b");
  assert.equal(webAddress("github:a/b"), "https://github.com/a/b");
  assert.equal(webAddress("a/b"), "https://github.com/a/b");
  assert.equal(webAddress("https://serde.rs/"), "https://serde.rs");
  assert.equal(webAddress("http://insecure.example.org"), null);
  assert.equal(webAddress("file:///c/x"), null);
  assert.equal(webAddress(""), null);
  assert.equal(webAddress(null), null);
  assert.equal(webAddress(undefined), null);
});

test("only shipped crates that are not workspace members are listed", () => {
  const names = cargoPackages(metadata(), ["app"]).map((p) => p.name);
  assert.deepEqual(names.sort(), ["libsqlite3-sys", "odd", "serde"]);
  assert.throws(() => cargoPackages(metadata(), ["nope"]), /not a workspace member/);
});

test("the UI's runtime packages without the linked workspace packages", () => {
  const listed = npmPackages(LOCK, "ui", readPackage);
  assert.deepEqual(listed.map((p) => `${p.name}@${p.version}`).sort(), [
    "@scope/lib@1.0.0",
    "react@19.0.0",
    "react@19.0.0",
    "tslib@2.0.0",
  ]);
  const lib = listed.find((p) => p.name === "@scope/lib");
  assert.equal(lib?.licence, "ISC", "from the installed package.json");
  assert.equal(lib.url, "https://github.com/scope/lib");
});

test("the list is sorted by ecosystem, name and version, once each", () => {
  const p = (/** @type {string} */ ecosystem, name = "", version = "1.0.0") => ({
    name,
    version,
    licence: null,
    url: null,
    ecosystem,
  });
  const sorted = sortedLicences([
    p("npm", "a"),
    p("cargo", "b", "1.0.10"),
    p("cargo", "b", "1.0.2"),
    p("cargo", "B"),
    { ...p("npm", "a"), licence: "MIT" },
  ]);
  assert.deepEqual(
    sorted.packages.map((x) => `${x.ecosystem}:${x.name}@${x.version}`),
    ["cargo:B@1.0.0", "cargo:b@1.0.10", "cargo:b@1.0.2", "npm:a@1.0.0"],
  );
  assert.equal(sorted.packages[3]?.licence, "MIT", "the copy that names a licence wins");
});

test("the whole list matches the golden file the Rust side reads", () => {
  const licences = thirdPartyLicences({
    metadata: metadata(),
    roots: ["app"],
    lock: LOCK,
    workspace: "ui",
    readPackage,
  });
  const golden = /** @type {unknown} */ (JSON.parse(readFileSync(GOLDEN, "utf8")));
  assert.deepEqual(licences, golden);
});
