#!/usr/bin/env node
// `npm run verify`: the whole local suite in one command, in the right order
// (scripts/lib/suite.mjs). Runs every step even when one failed, so one run
// shows every problem, and prints a summary; exit code 1 when a step failed.
//
//   node scripts/verify.mjs [--only a,b] [--skip a,b] [--fail-fast] [--list]
//
// `--skip check` before a push from a work folder: its pre-push hook runs
// `npm run check` anyway.
import { parseCheckArgs, selectSteps, summarize } from "./lib/check-steps.mjs";
import { ensureCargoJobs } from "./lib/cargo.mjs";
import { runMain } from "./lib/program.mjs";
import { run } from "./lib/run.mjs";
import { VERIFY_STEPS } from "./lib/suite.mjs";
import { assertWorkFolder } from "./lib/work-folder.mjs";

/**
 * @param {string[]} argv
 * @returns {number} the exit code
 */
function main(argv) {
  const options = parseCheckArgs(argv);
  if (options.advisories) throw new Error("--advisories belongs to npm run check");
  const steps = selectSteps(VERIFY_STEPS, options);
  if (options.list) {
    for (const step of steps) console.log(`${step.id.padEnd(16)} ${step.title}`);
    return 0;
  }
  assertWorkFolder("npm run verify");
  ensureCargoJobs();
  /** @type {import("./lib/check-steps.mjs").StepResult[]} */
  const results = [];
  for (const { id, title, command, args } of steps) {
    console.log(`\n=== ${id}: ${title}`);
    const started = performance.now();
    /** @type {"ok" | "failed"} */
    let status = "ok";
    try {
      run(command, args);
    } catch {
      status = "failed";
    }
    results.push({ id, title, status, seconds: (performance.now() - started) / 1000 });
    if (status === "failed" && !options.keepGoing) break;
  }
  const { text, exitCode } = summarize(results, "verify");
  console.log(`\n${text}`);
  return exitCode;
}

await runMain(import.meta.url, main);
