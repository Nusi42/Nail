/**
 * The build machine's folders a release must not carry (ADR 0290): the
 * home folder, the checkout, the build folder, cargo's and rustup's homes
 * and the toolchain's sysroot. The release build remaps them in rustc
 * (`--remap-path-prefix`) and trims them in MSVC's C compiler
 * (`/d1trimfile`; {@link releaseCargoEnv}); the release
 * scan (scripts/lib/release-scan.mjs) looks for them in every shipped file.
 * The values are computed at run time ({@link localBuildPaths}) and never
 * written to the repository or to a log. Tests: scripts/test/release-scan.test.mjs.
 */
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";

/** @typedef {Partial<Record<string, string>>} Env */

/**
 * One folder of the build machine: what it is (for reports, never the
 * value), its path and the neutral prefix the compiler writes instead.
 *
 * @typedef {{ kind: string, path: string, remapTo: string }} BuildPath
 */

/** The separator of `CARGO_ENCODED_RUSTFLAGS`. */
const ENCODED_SEPARATOR = "\x1f";

/**
 * The build machine's folders, most general first (rustc applies the last
 * matching `--remap-path-prefix`, so a more specific folder inside the home
 * folder wins). Empty and duplicate values are left out.
 *
 * @param {{ env: Env, home: string, repoRoot: string, buildDirs?: string[],
 *   sysroot?: string | null }} where
 * @returns {BuildPath[]}
 */
export function buildPaths({ env, home, repoRoot, buildDirs = [], sysroot = null }) {
  /** @type {(BuildPath | null)[]} */
  const all = [
    home ? { kind: "home folder", path: home, remapTo: "~" } : null,
    {
      kind: "cargo home",
      path: setting(env.CARGO_HOME) ?? path.join(home, ".cargo"),
      remapTo: "cargo",
    },
    {
      kind: "rustup home",
      path: setting(env.RUSTUP_HOME) ?? path.join(home, ".rustup"),
      remapTo: "rustup",
    },
    sysroot ? { kind: "toolchain sysroot", path: sysroot, remapTo: "rust" } : null,
    ...buildDirs.map((dir) => ({ kind: "build folder", path: dir, remapTo: "build" })),
    { kind: "checkout folder", path: repoRoot, remapTo: "nail" },
  ];
  /** @type {BuildPath[]} */
  const out = [];
  for (const entry of all) {
    if (!entry?.path) continue;
    const clean = entry.path.replace(/[\\/]+$/, "");
    if (clean === "" || out.some((e) => e.path === clean)) continue;
    out.push({ ...entry, path: clean });
  }
  // Stable by length: a folder inside another comes after it.
  return out.sort((a, b) => a.path.length - b.path.length);
}

/**
 * A variable's value, `undefined` when it is unset or empty.
 *
 * @param {string | undefined} value
 */
function setting(value) {
  return value === "" ? undefined : value;
}

/**
 * The `--remap-path-prefix` flags of `paths`, in order.
 *
 * @param {BuildPath[]} paths
 * @returns {string[]}
 */
export function remapFlags(paths) {
  return paths.map((p) => `--remap-path-prefix=${p.path}=${p.remapTo}`);
}

/**
 * The MSVC C/C++ compiler options that cut the build machine's folders off
 * `__FILE__` (C code of `-sys` crates, e.g. an `assert` in an OUT_DIR file):
 * `/d1trimfile:<folder>\` per folder, most specific first (cl trims the
 * first prefix that matches, unlike rustc), quoted when it holds a space.
 * They go into cl's `_CL_` variable, which cl appends to every command
 * line, so a build script that sets its own `CFLAGS` keeps them.
 *
 * @param {BuildPath[]} paths
 * @returns {string}
 */
export function msvcTrimOptions(paths) {
  return [...paths]
    .reverse()
    .map((p) => {
      const option = `/d1trimfile:${p.path}\\`;
      // cl reads `\\"` as a backslash and the closing quote.
      return /\s/.test(p.path) ? `"${option}\\"` : option;
    })
    .join(" ");
}

/**
 * The compiler flags of `env` plus `extra`, as cargo's
 * `CARGO_ENCODED_RUSTFLAGS` (one flag per field, so a folder with a space
 * stays one flag): the existing `CARGO_ENCODED_RUSTFLAGS`, else `RUSTFLAGS`
 * split at white space, then `extra`. Answers the environment with the
 * variable set and `RUSTFLAGS` removed (cargo would ignore it anyway).
 *
 * @param {Env} env
 * @param {string[]} extra
 * @returns {Env}
 */
export function withRustflags(env, extra) {
  const encoded = env.CARGO_ENCODED_RUSTFLAGS;
  const base = encoded
    ? encoded.split(ENCODED_SEPARATOR)
    : (env.RUSTFLAGS ?? "").split(/\s+/).filter(Boolean);
  const rest = Object.fromEntries(Object.entries(env).filter(([name]) => name !== "RUSTFLAGS"));
  return { ...rest, CARGO_ENCODED_RUSTFLAGS: [...base, ...extra].join(ENCODED_SEPARATOR) };
}

/**
 * The cargo configuration files that may set `rustflags` for a build in
 * `cwd`: `.cargo/config(.toml)` in it and every parent folder, and in cargo
 * home. Flags in the environment replace those settings, so a release
 * build refuses them instead of dropping them silently ({@link
 * assertNoConfigRustflags}).
 *
 * @param {string} cwd
 * @param {string} cargoHome
 * @returns {string[]}
 */
export function cargoConfigFiles(cwd, cargoHome) {
  /** @type {string[]} */
  const dirs = [];
  for (let dir = path.resolve(cwd); ; dir = path.dirname(dir)) {
    dirs.push(path.join(dir, ".cargo"));
    if (path.dirname(dir) === dir) break;
  }
  dirs.push(cargoHome);
  return dirs.flatMap((dir) =>
    ["config.toml", "config", "config.local.toml"].map((f) => path.join(dir, f)),
  );
}

/**
 * Throws when a cargo configuration file sets `rustflags`: the release
 * build passes its flags through the environment, which replaces them.
 *
 * @param {string[]} files
 * @param {(file: string) => string | null} read the file's text, `null` when missing
 */
export function assertNoConfigRustflags(files, read) {
  const found = files.filter((file) => /^\s*rustflags\s*=/m.test(read(file) ?? ""));
  if (found.length > 0) {
    throw new Error(
      `cargo configuration sets rustflags, which the release build's flags would replace: ${found.join(", ")}` +
        " (move them to RUSTFLAGS for the build)",
    );
  }
}

/**
 * The toolchain's sysroot (`rustc --print sysroot`), `null` without rustc.
 *
 * @param {string} cwd
 * @returns {string | null}
 */
export function rustSysroot(cwd) {
  try {
    return execFileSync("rustc", ["--print", "sysroot"], { cwd, encoding: "utf8" }).trim() || null;
  } catch {
    return null;
  }
}

/**
 * This machine's {@link buildPaths}.
 *
 * @param {{ repoRoot: string, buildDirs?: string[], env?: Env }} where
 * @returns {BuildPath[]}
 */
export function localBuildPaths({ repoRoot, buildDirs = [], env = process.env }) {
  return buildPaths({
    env,
    home: os.homedir(),
    repoRoot,
    buildDirs,
    sysroot: rustSysroot(repoRoot),
  });
}

/**
 * The environment of a release cargo build: `env` with the remap flags of
 * this machine's folders and `extra` added to its compiler flags and the
 * folders trimmed from C `__FILE__` ({@link msvcTrimOptions}), after
 * checking that no cargo configuration sets flags of its own.
 *
 * @param {Env} env
 * @param {{ repoRoot: string, buildDirs?: string[], extra?: string[] }} options
 * @returns {Env}
 */
export function releaseCargoEnv(env, { repoRoot, buildDirs = [], extra = [] }) {
  const paths = localBuildPaths({ repoRoot, buildDirs, env });
  const cargoHome = paths.find((p) => p.kind === "cargo home")?.path ?? "";
  assertNoConfigRustflags(cargoConfigFiles(repoRoot, cargoHome), (file) =>
    existsSync(file) ? readFileSync(file, "utf8") : null,
  );
  const trim = [env._CL_, msvcTrimOptions(paths)].filter(Boolean).join(" ");
  return { ...withRustflags(env, [...extra, ...remapFlags(paths)]), _CL_: trim };
}
