// Shared fixtures of the tests that read `cargo metadata`
// (sbom.test.mjs, licences.test.mjs).

/** The crates.io source of `cargo metadata`. */
export const REGISTRY = "registry+https://github.com/rust-lang/crates.io-index";

/**
 * A package of `cargo metadata` (licence `MIT OR Apache-2.0` unless
 * `extra` says otherwise).
 *
 * @param {string} name
 * @param {string} version
 * @param {string | null} source
 * @param {Partial<import("../lib/sbom.mjs").CargoPackage>} [extra]
 * @returns {import("../lib/sbom.mjs").CargoPackage}
 */
export function cargoPackage(name, version, source, extra = {}) {
  return {
    id: `${name} ${version}`,
    name,
    version,
    source,
    license: "MIT OR Apache-2.0",
    ...extra,
  };
}

/**
 * An edge of the resolve graph (`kind` null = a normal dependency).
 *
 * @param {string} pkgId
 * @param {string | null} kind
 */
export function cargoDep(pkgId, kind) {
  return { pkg: pkgId, dep_kinds: [{ kind, target: null }] };
}

/**
 * A small workspace: app → core → serde, odd (a licence file only); app
 * -dev-> testkit; core -build-> cc.
 *
 * @returns {import("../lib/sbom.mjs").CargoMetadata}
 */
export function smallWorkspace() {
  const packages = [
    cargoPackage("app", "0.1.0", null, { license: "LicenseRef-Proprietary" }),
    cargoPackage("core", "0.1.0", null, { license: "LicenseRef-Proprietary" }),
    cargoPackage("testkit", "0.1.0", null),
    cargoPackage("serde", "1.0.0", REGISTRY, { repository: "https://github.com/serde-rs/serde" }),
    cargoPackage("cc", "1.2.0", REGISTRY),
    cargoPackage("odd", "0.1.0", REGISTRY, {
      license: null,
      license_file: "LICENSE.txt",
      homepage: "https://odd.example.org/",
    }),
  ];
  return {
    packages,
    workspace_members: ["app 0.1.0", "core 0.1.0", "testkit 0.1.0"],
    resolve: {
      nodes: [
        { id: "app 0.1.0", deps: [cargoDep("core 0.1.0", null), cargoDep("testkit 0.1.0", "dev")] },
        {
          id: "core 0.1.0",
          deps: [
            cargoDep("serde 1.0.0", null),
            cargoDep("cc 1.2.0", "build"),
            cargoDep("odd 0.1.0", null),
          ],
        },
        { id: "testkit 0.1.0", deps: [cargoDep("serde 1.0.0", null)] },
        { id: "serde 1.0.0", deps: [] },
        { id: "cc 1.2.0", deps: [] },
        { id: "odd 0.1.0", deps: [] },
      ],
    },
  };
}
