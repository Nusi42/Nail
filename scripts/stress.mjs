#!/usr/bin/env node
/**
 * Runs a test command again and again under load, to reproduce a flaky test
 * and to prove a fix (ADR 0255; docs/dev-setup.md "Flaky tests"):
 *
 *   node scripts/stress.mjs --rounds 10 --copies 4 --load-cpus 24 --load-disk -- <command…>
 *
 * The copies run in the current directory; a program given as a path (e.g.
 * a copy of a test binary) may be relative to it. Each round starts
 * `--copies` copies of the command at once and waits for
 * all of them; `--load-cpus` busy threads (and with `--load-disk` one thread
 * writing and syncing files) keep the machine busy meanwhile. A copy that
 * runs longer than `--timeout-s` is killed with its children and counts as
 * hung. Every copy's output goes to `<build dir>/stress/r<round>-c<copy>.log`;
 * the first failure stops the rounds unless `--keep-going`. The exit code is
 * 0 only when every run passed.
 */
import { spawn, spawnSync } from "node:child_process";
import { createWriteStream, mkdirSync, rmSync } from "node:fs";
import path from "node:path";
import { Worker } from "node:worker_threads";

import { buildBase } from "./lib/build.mjs";
import { repoRoot, runMain } from "./lib/program.mjs";
import { quote, SHELL } from "./lib/run.mjs";
import { commandPath, parseStressArgs, summarize, verdict } from "./lib/stress.mjs";

/** A busy loop for one CPU, until the worker is terminated. */
const CPU_LOAD = "for (;;) { Math.sqrt(Math.random()); }";

/** Writes and syncs a 4 MiB file over and over, until terminated. */
const DISK_LOAD = `
const { closeSync, fsyncSync, openSync, writeSync } = require("node:fs");
const { workerData } = require("node:worker_threads");
const chunk = Buffer.alloc(4 * 1024 * 1024, 7);
for (;;) {
  const fd = openSync(workerData, "w");
  writeSync(fd, chunk);
  fsyncSync(fd);
  closeSync(fd);
}`;

/**
 * Kills a copy and every process it started.
 *
 * @param {import("node:child_process").ChildProcess} child
 */
function killTree(child) {
  if (child.pid === undefined || child.exitCode !== null) return;
  if (process.platform === "win32") {
    spawnSync("taskkill", ["/PID", String(child.pid), "/T", "/F"], { stdio: "ignore" });
  } else {
    try {
      process.kill(-child.pid, "SIGKILL");
    } catch {
      child.kill("SIGKILL");
    }
  }
}

/**
 * Runs one copy; its output goes to `log`.
 *
 * @param {string[]} command
 * @param {string} log
 * @param {number} timeoutS
 * @returns {Promise<import("./lib/stress.mjs").CopyResult>}
 */
function runCopy(command, log, timeoutS) {
  const started = Date.now();
  const [given = "", ...args] = command;
  const program = commandPath(given);
  const child = SHELL
    ? spawn([program, ...args].map(quote).join(" "), { shell: true })
    : spawn(program, args, { detached: true });
  const out = createWriteStream(log);
  child.stdout.pipe(out, { end: false });
  child.stderr.pipe(out, { end: false });
  let hung = false;
  const timer = setTimeout(() => {
    hung = true;
    killTree(child);
  }, timeoutS * 1000);
  return new Promise((resolve) => {
    child.once("close", (code) => {
      clearTimeout(timer);
      out.end();
      resolve({ code, hung, ms: Date.now() - started });
    });
    child.once("error", (error) => {
      out.write(String(error));
    });
  });
}

/** @param {string[]} argv */
async function main(argv) {
  const options = parseStressArgs(argv);
  const dir = path.join(buildBase(process.env, repoRoot), "stress");
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  const load = Array.from({ length: options.loadCpus }, () => new Worker(CPU_LOAD, { eval: true }));
  if (options.loadDisk) {
    load.push(new Worker(DISK_LOAD, { eval: true, workerData: path.join(dir, "disk-load.bin") }));
  }
  /** @type {import("./lib/stress.mjs").CopyResult[][]} */
  const rounds = [];
  try {
    for (let round = 1; round <= options.rounds; round += 1) {
      const results = await Promise.all(
        Array.from({ length: options.copies }, (_, copy) =>
          runCopy(
            options.command,
            path.join(dir, `r${String(round)}-c${String(copy + 1)}.log`),
            options.timeoutS,
          ),
        ),
      );
      rounds.push(results);
      const verdicts = results.map(
        (r, i) => `c${String(i + 1)} ${verdict(r)} ${(r.ms / 1000).toFixed(1)} s`,
      );
      console.log(`round ${String(round)}: ${verdicts.join(", ")}`);
      if (!options.keepGoing && results.some((r) => verdict(r) !== "pass")) break;
    }
  } finally {
    await Promise.all(load.map((worker) => worker.terminate()));
    rmSync(path.join(dir, "disk-load.bin"), { force: true });
  }
  const summary = summarize(rounds);
  console.log(summary.line);
  console.log(`logs: ${dir}`);
  return summary.ok ? 0 : 1;
}

await runMain(import.meta.url, main);
