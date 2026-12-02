/**
 * The pure parts of `scripts/stress.mjs` (ADRs 0255, R11 stable tests): its
 * options, the rounds' verdicts and the summary line. A flaky test is
 * reproduced by running copies of it in parallel, round after round, while
 * the machine is kept busy; a copy that runs longer than the time limit
 * counts as hung (a deadlock shows as a hang, never as a failure).
 * Tests in scripts/test/stress.test.mjs.
 */
import path from "node:path";

import { forEachArg } from "./args.mjs";

/**
 * @typedef {object} StressOptions
 * @property {number} rounds how many rounds run one after another
 * @property {number} copies how many copies of the command run at once per round
 * @property {number} loadCpus busy threads kept running beside the copies
 * @property {boolean} loadDisk whether a thread also writes and syncs files
 * @property {number} timeoutS seconds after which a copy counts as hung
 * @property {boolean} keepGoing whether the rounds go on after a failure
 * @property {string[]} command the command and its arguments (after `--`)
 */

/** @type {Omit<StressOptions, "command">} */
export const STRESS_DEFAULTS = {
  rounds: 10,
  copies: 4,
  loadCpus: 0,
  loadDisk: false,
  timeoutS: 600,
  keepGoing: false,
};

/**
 * A positive whole number, or an error naming the option.
 *
 * @param {string} option
 * @param {string} text
 * @param {number} min
 */
function count(option, text, min) {
  const n = Number(text);
  if (!Number.isInteger(n) || n < min) {
    throw new Error(`${option} needs a whole number >= ${String(min)}, got "${text}"`);
  }
  return n;
}

/**
 * Reads the options of `stress.mjs`.
 *
 * @param {readonly string[]} argv
 * @returns {StressOptions}
 */
export function parseStressArgs(argv) {
  /** @type {StressOptions} */
  const options = { ...STRESS_DEFAULTS, command: [] };
  forEachArg(argv, (arg, { value, rest }) => {
    switch (arg) {
      case "--rounds":
        options.rounds = count(arg, value(), 1);
        break;
      case "--copies":
        options.copies = count(arg, value(), 1);
        break;
      case "--load-cpus":
        options.loadCpus = count(arg, value(), 0);
        break;
      case "--load-disk":
        options.loadDisk = true;
        break;
      case "--timeout-s":
        options.timeoutS = count(arg, value(), 1);
        break;
      case "--keep-going":
        options.keepGoing = true;
        break;
      case "--":
        options.command = rest();
        break;
      default:
        throw new Error(`unknown option ${arg}`);
    }
  });
  if (options.command.length === 0) throw new Error("no command given (after --)");
  return options;
}

/**
 * How one copy ended.
 *
 * @typedef {object} CopyResult
 * @property {number | null} code its exit code (`null` when it was killed)
 * @property {boolean} hung whether it ran into the time limit
 * @property {number} ms how long it ran
 */

/**
 * One copy's verdict: `pass`, `fail` or `hung`.
 *
 * @param {CopyResult} result
 * @returns {"pass" | "fail" | "hung"}
 */
export function verdict(result) {
  if (result.hung) return "hung";
  return result.code === 0 ? "pass" : "fail";
}

/**
 * The summary of every copy of every round: counts and the slowest run.
 *
 * @param {readonly CopyResult[][]} rounds
 */
export function summarize(rounds) {
  const all = rounds.flat();
  const tally = { pass: 0, fail: 0, hung: 0 };
  for (const result of all) tally[verdict(result)] += 1;
  const slowest = all.reduce((max, r) => Math.max(max, r.ms), 0);
  const ok = all.length > 0 && tally.fail === 0 && tally.hung === 0;
  return {
    ok,
    ...tally,
    line: `${String(rounds.length)} round(s), ${String(all.length)} run(s): ${String(tally.pass)} passed, ${String(tally.fail)} failed, ${String(tally.hung)} hung; slowest ${(slowest / 1000).toFixed(1)} s`,
  };
}

/**
 * The program to start: a bare command name (`npx`, `cargo`) as given, a
 * path (it names a directory) made absolute against `cwd`, so the shell
 * finds it whatever its separators.
 *
 * @param {string} program
 * @param {string} [cwd]
 */
export function commandPath(program, cwd = process.cwd()) {
  return /[\\/]/.test(program) ? path.resolve(cwd, program) : program;
}
