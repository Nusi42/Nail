// The order of the local suite (scripts/lib/suite.mjs): each step after what it needs.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";

import { parseJson } from "../lib/json.mjs";
import { repoRoot } from "../lib/program.mjs";
import { VERIFY_STEPS, suiteSteps } from "../lib/suite.mjs";

const { scripts } = /** @type {{ scripts: Record<string, string> }} */ (
  parseJson(readFileSync(path.join(repoRoot, "package.json"), "utf8"))
);

test("the UI is built before everything that embeds it", () => {
  assert.deepEqual(
    VERIFY_STEPS.map((s) => s.id),
    ["build", "check", "test", "scripts", "cargo", "desktop", "e2e"],
  );
});

test("a caller's checks take the place of npm run check", () => {
  const steps = suiteSteps([{ command: "own", args: [] }]);
  assert.equal(steps[1]?.command, "own");
  assert.equal(steps.length, VERIFY_STEPS.length);
});

test("every npm step is a script of the root package", () => {
  for (const { command, args } of VERIFY_STEPS) {
    if (command !== "npm") continue;
    const name = args[0] === "run" ? args[1] : args[0];
    assert.ok(name !== undefined && name in scripts, `npm script ${String(name)}`);
  }
});

test("e2e:only hands its flags on to Playwright", () => {
  // Without the trailing `--` the inner npm takes flags such as
  // --repeat-each for itself and drops them.
  assert.match(scripts["e2e:only"] ?? "", / --$/);
});
