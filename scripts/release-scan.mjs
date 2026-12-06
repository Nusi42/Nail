#!/usr/bin/env node
// The privacy scan of release files (ADR 0290, scripts/lib/release-scan.mjs):
// searches the given files and folders (zip files entry by entry) for this
// machine's folders, the OS user name and the private patterns, and fails
// on a finding. Findings name file, offset and kind, never the value.
//
//   npm run release:scan -- <file or folder>...
import { repoRoot, runMain } from "./lib/program.mjs";
import { localNeedles, reportLines, scanPaths } from "./lib/release-scan.mjs";

/** @param {string[]} argv */
function main(argv) {
  if (argv.length === 0) throw new Error("usage: npm run release:scan -- <file or folder>...");
  const { needles, allowed } = localNeedles(repoRoot);
  const { findings, files } = scanPaths(argv, needles, allowed);
  for (const line of reportLines(findings)) console.log(line);
  console.log(
    `release scan: ${String(findings.length)} finding(s) in ${String(files)} files (${String(needles.length)} values)`,
  );
  return findings.length > 0 ? 1 : 0;
}

await runMain(import.meta.url, main);
