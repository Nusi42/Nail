import assert from "node:assert/strict";
import { test } from "node:test";

import path from "node:path";

import {
  commandPath,
  parseStressArgs,
  STRESS_DEFAULTS,
  summarize,
  verdict,
} from "../lib/stress.mjs";

test("parseStressArgs reads the options and the command after --", () => {
  assert.deepEqual(parseStressArgs(["--", "cargo", "test", "--", "--exact"]), {
    ...STRESS_DEFAULTS,
    command: ["cargo", "test", "--", "--exact"],
  });
  const options = parseStressArgs([
    "--rounds",
    "3",
    "--copies",
    "8",
    "--load-cpus",
    "0",
    "--load-disk",
    "--timeout-s",
    "90",
    "--keep-going",
    "--",
    "x",
  ]);
  assert.deepEqual(options, {
    rounds: 3,
    copies: 8,
    loadCpus: 0,
    loadDisk: true,
    timeoutS: 90,
    keepGoing: true,
    command: ["x"],
  });
});

test("parseStressArgs refuses bad counts, unknown options and no command", () => {
  assert.throws(() => parseStressArgs(["--rounds", "0", "--", "x"]), /--rounds needs a whole/);
  assert.throws(() => parseStressArgs(["--copies", "1.5", "--", "x"]), /--copies needs a whole/);
  assert.throws(() => parseStressArgs(["--load-cpus", "-1", "--", "x"]), /--load-cpus/);
  assert.throws(() => parseStressArgs(["--fast", "--", "x"]), /unknown option --fast/);
  assert.throws(() => parseStressArgs(["--rounds", "2"]), /no command given/);
});

test("a hung copy is neither passed nor failed", () => {
  assert.equal(verdict({ code: 0, hung: false, ms: 1 }), "pass");
  assert.equal(verdict({ code: 101, hung: false, ms: 1 }), "fail");
  assert.equal(verdict({ code: null, hung: true, ms: 1 }), "hung");
  // Killed after the limit while it happened to exit 0: still hung.
  assert.equal(verdict({ code: 0, hung: true, ms: 1 }), "hung");
});

test("summarize counts every run and passes only when all passed", () => {
  const good = summarize([
    [
      { code: 0, hung: false, ms: 1500 },
      { code: 0, hung: false, ms: 2500 },
    ],
  ]);
  assert.equal(good.ok, true);
  assert.equal(good.line, "1 round(s), 2 run(s): 2 passed, 0 failed, 0 hung; slowest 2.5 s");
  const bad = summarize([
    [{ code: 0, hung: false, ms: 1 }],
    [{ code: null, hung: true, ms: 9000 }],
  ]);
  assert.equal(bad.ok, false);
  assert.equal(bad.hung, 1);
  assert.equal(summarize([]).ok, false);
});

test("commandPath makes paths absolute and leaves command names alone", () => {
  const cwd = path.resolve("work");
  assert.equal(commandPath("npx", cwd), "npx");
  assert.equal(
    commandPath(".nail-build/bins/t.exe", cwd),
    path.join(cwd, ".nail-build", "bins", "t.exe"),
  );
  assert.equal(commandPath("bins\\t.exe", cwd), path.resolve(cwd, "bins\\t.exe"));
});
