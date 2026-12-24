/**
 * The local test suite in the order that builds each thing once, before the
 * step that needs it: the UI first (the desktop crate embeds `ui/dist`, so
 * clippy, rustdoc and `cargo test --workspace` fail without it), the Rust
 * tests before Playwright (they build `target/debug/nail`). `npm run verify`
 * runs it with `npm run check`, `release:prepare` with the advisory checks.
 * Tests in scripts/test/suite.test.mjs.
 */
/**
 * @typedef {{ id: string, title: string, command: string, args: string[] }} SuiteStep
 */

/** @type {SuiteStep} */
const BUILD = { id: "build", title: "UI bundle", command: "npm", args: ["run", "build"] };

/** @type {SuiteStep[]} */
const TESTS = [
  { id: "test", title: "Socket binds, Vitest, packages", command: "npm", args: ["test"] },
  {
    id: "scripts",
    title: "Installer and release scripts",
    command: "node",
    args: ["--test", "scripts/test/*.test.mjs"],
  },
  {
    id: "cargo",
    title: "Rust unit and integration tests",
    command: "cargo",
    // Every failure in one run, not only those of the first test binary.
    args: ["test", "--workspace", "--no-fail-fast"],
  },
  // `npm run e2e` without its CLI build: the tests above built
  // target/debug/nail, which `cargo build -p nail-cli` would compile again
  // with other dependency features (ADR 0214).
  {
    id: "desktop",
    title: "Desktop app for the end-to-end tests",
    command: "npm",
    args: ["run", "build:desktop"],
  },
  { id: "e2e", title: "Playwright", command: "npm", args: ["run", "e2e:only"] },
];

/**
 * The suite with the caller's formatter and linter commands after the build.
 *
 * @template T
 * @param {T[]} checks
 */
export function suiteSteps(checks) {
  return [BUILD, ...checks, ...TESTS];
}

/** What `npm run verify` runs. */
export const VERIFY_STEPS = suiteSteps([
  { id: "check", title: "Every formatter and linter", command: "npm", args: ["run", "check"] },
]);
