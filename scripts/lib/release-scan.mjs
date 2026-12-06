/**
 * The privacy scan of release files (ADR 0284): every shipped file is read
 * as bytes and searched for the build machine's folders
 * (scripts/lib/build-paths.mjs), the OS user name (inside a path, and on its
 * own where it is not part of a longer word) and the private patterns
 * (scripts/lib/private-patterns.mjs), each as UTF-8 / single-byte text and
 * as UTF-16LE at both byte alignments. Zip files are searched entry by
 * entry. A finding names the file, the offset, the encoding and the kind of
 * value — never the value. `release:prepare` and build-installer.mjs fail on
 * a finding; `npm run release:scan -- <file or folder>` checks by hand.
 * Tests: scripts/test/release-scan.test.mjs (synthetic values only).
 */
import { readFileSync, readdirSync, statSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { inflateRawSync } from "node:zlib";

import { buildBase } from "./build.mjs";
import { localBuildPaths } from "./build-paths.mjs";
import { loadMatchers, patternsPath } from "./private-patterns.mjs";
import { masterOf } from "./push-plan.mjs";
import { githubSlug } from "./release.mjs";
import { workspaceRepository, CARGO_TOML } from "./version.mjs";

/** A user name shorter than this is not searched on its own (too many chance matches in binaries). */
export const MIN_BARE_NAME = 4;

/** Findings listed per file and kind; the rest are counted. */
export const LISTED_PER_KIND = 5;

/**
 * A value to look for: what it is (for reports) and its regular expressions
 * for the single-byte view (UTF-8 bytes as Latin-1 text) and the UTF-16 view.
 *
 * @typedef {{ kind: string, bytes: RegExp, text: RegExp }} Needle
 */

/**
 * A finding: where (file, `!entry` for a zip entry), the byte offset, the
 * encoding it was found in and the kind of value.
 *
 * @typedef {{ file: string, offset: number, encoding: string, kind: string }} Finding
 */

/** @param {string} text */
function escapeRegExp(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/**
 * `text` as its UTF-8 bytes read as Latin-1: how it appears in the
 * single-byte view of a file.
 *
 * @param {string} text
 */
function utf8AsLatin1(text) {
  return Buffer.from(text, "utf8").toString("latin1");
}

/**
 * A needle from a regular expression source built per view.
 *
 * @param {string} kind
 * @param {(encode: (text: string) => string) => string} source
 * @returns {Needle}
 */
function needle(kind, source) {
  return {
    kind,
    bytes: new RegExp(
      source((t) => escapeRegExp(utf8AsLatin1(t))),
      "gi",
    ),
    text: new RegExp(source(escapeRegExp), "gi"),
  };
}

/** Any run of path separators, also a doubled `\\` of escaped text. */
const SEP = "[\\\\/]+";
/** Not followed by a letter or digit (the value is not part of a longer name). */
const END = "(?![A-Za-z0-9])";

/**
 * A needle for a folder: its parts with any separators between them
 * (`\`, `/`, `\\`), case-insensitive.
 *
 * @param {string} kind
 * @param {string} folder
 * @returns {Needle | null}
 */
export function folderNeedle(kind, folder) {
  const parts = folder.split(/[\\/]+/).filter(Boolean);
  if (parts.length === 0) return null;
  const lead = /^[\\/]/.test(folder) ? SEP : "";
  return needle(kind, (encode) => `${lead}${parts.map(encode).join(SEP)}${END}`);
}

/**
 * The needles of a scan: the build machine's folders, the user names (in a
 * home path of Windows, Linux or macOS, and on their own when at least
 * MIN_BARE_NAME long) and the private patterns.
 *
 * @param {{ paths: import("./build-paths.mjs").BuildPath[], users: string[],
 *   matchers?: import("./private-patterns.mjs").Matcher[] }} values
 * @returns {Needle[]}
 */
export function needlesFor({ paths, users, matchers = [] }) {
  /** @type {Needle[]} */
  const needles = [];
  for (const p of paths) {
    const n = folderNeedle(p.kind, p.path);
    if (n) needles.push(n);
  }
  for (const user of new Set(users.filter(Boolean))) {
    needles.push(
      needle(
        "user name in a home path",
        (encode) => `[\\\\/](?:Users|home)${SEP}${encode(user)}${END}`,
      ),
    );
    if (user.length >= MIN_BARE_NAME) {
      needles.push(needle("user name", (encode) => `(?<![A-Za-z0-9])${encode(user)}${END}`));
    }
  }
  for (const m of matchers) {
    const kind =
      m.kind === "base64"
        ? `base64 form of private pattern ${String(m.line)}`
        : `private pattern ${String(m.line)}`;
    needles.push({ kind, bytes: new RegExp(m.regex.source, m.regex.flags), text: m.regex });
  }
  return needles;
}

/**
 * `buf` as UTF-16LE text. A buffer at an odd memory offset is copied first:
 * decoding it in place is not reliable in every Node version.
 *
 * @param {Buffer} buf
 */
function utf16(buf) {
  return (buf.byteOffset % 2 === 0 ? buf : Buffer.from(buf)).toString("utf16le");
}

/**
 * The views of a buffer a scan searches: the bytes as Latin-1 text (UTF-8
 * and single-byte strings) and as UTF-16LE from offset 0 and 1.
 *
 * @param {Buffer} buf
 * @returns {{ encoding: string, text: string, offset: (index: number) => number,
 *   wide: boolean }[]}
 */
function views(buf) {
  return [
    { encoding: "utf-8", text: buf.toString("latin1"), offset: (i) => i, wide: false },
    { encoding: "utf-16le", text: utf16(buf), offset: (i) => 2 * i, wide: true },
    { encoding: "utf-16le", text: utf16(buf.subarray(1)), offset: (i) => 1 + 2 * i, wide: true },
  ];
}

/**
 * Every needle's matches in `buf`, except those inside an allowed text
 * (the repository's GitHub account, which may contain the user name).
 *
 * @param {Buffer} buf
 * @param {Needle[]} needles
 * @param {string[]} [allowed]
 * @returns {{ offset: number, encoding: string, kind: string }[]}
 */
export function scanBuffer(buf, needles, allowed = []) {
  /** @type {{ offset: number, encoding: string, kind: string }[]} */
  const found = [];
  for (const view of views(buf)) {
    /** @type {[number, number][]} */
    const allowedRanges = [];
    for (const text of allowed.filter(Boolean)) {
      const source = escapeRegExp(view.wide ? text : utf8AsLatin1(text));
      for (const m of view.text.matchAll(new RegExp(source, "gi"))) {
        allowedRanges.push([m.index, m.index + m[0].length]);
      }
    }
    for (const n of needles) {
      const regex = view.wide ? n.text : n.bytes;
      regex.lastIndex = 0;
      for (const m of view.text.matchAll(regex)) {
        if (m[0] === "") continue;
        const end = m.index + m[0].length;
        if (allowedRanges.some(([a, b]) => a <= m.index && end <= b)) continue;
        found.push({ offset: view.offset(m.index), encoding: view.encoding, kind: n.kind });
      }
    }
  }
  return found.sort((a, b) => a.offset - b.offset);
}

/**
 * The files of a zip archive (stored or deflated; zip64 sizes and offsets
 * read from their extra field), from its central directory. `null` when
 * `buf` is not a zip archive this reader understands.
 *
 * @param {Buffer} buf
 * @returns {{ name: string, data: Buffer }[] | null}
 */
export function zipEntries(buf) {
  const minEnd = 22;
  let end = -1;
  for (let i = buf.length - minEnd; i >= Math.max(0, buf.length - minEnd - 0xffff); i--) {
    if (buf.readUInt32LE(i) === 0x06054b50) {
      end = i;
      break;
    }
  }
  if (end < 0) return null;
  const count = buf.readUInt16LE(end + 10);
  let at = buf.readUInt32LE(end + 16);
  /** @type {{ name: string, data: Buffer }[]} */
  const entries = [];
  for (let n = 0; n < count; n++) {
    if (at + 46 > buf.length || buf.readUInt32LE(at) !== 0x02014b50) return null;
    const method = buf.readUInt16LE(at + 10);
    let size = buf.readUInt32LE(at + 20);
    let plainSize = buf.readUInt32LE(at + 24);
    const nameLength = buf.readUInt16LE(at + 28);
    const extraLength = buf.readUInt16LE(at + 30);
    const commentLength = buf.readUInt16LE(at + 32);
    let local = buf.readUInt32LE(at + 42);
    const name = buf.subarray(at + 46, at + 46 + nameLength).toString("utf8");
    const extra = buf.subarray(at + 46 + nameLength, at + 46 + nameLength + extraLength);
    // Zip64: the 8-byte values of the fields set to 0xffffffff, in order.
    for (let e = 0; e + 4 <= extra.length;) {
      const id = extra.readUInt16LE(e);
      const length = extra.readUInt16LE(e + 2);
      if (id === 1) {
        let v = e + 4;
        const next = () => {
          const value = Number(extra.readBigUInt64LE(v));
          v += 8;
          return value;
        };
        if (plainSize === 0xffffffff) plainSize = next();
        if (size === 0xffffffff) size = next();
        if (local === 0xffffffff) local = next();
      }
      e += 4 + length;
    }
    at += 46 + nameLength + extraLength + commentLength;
    if (name.endsWith("/")) continue;
    if (local + 30 > buf.length || buf.readUInt32LE(local) !== 0x04034b50) return null;
    const start = local + 30 + buf.readUInt16LE(local + 26) + buf.readUInt16LE(local + 28);
    const raw = buf.subarray(start, start + size);
    if (method === 0) entries.push({ name, data: raw });
    else if (method === 8) entries.push({ name, data: inflateRawSync(raw) });
    else return null;
    if (plainSize !== (entries.at(-1)?.data.length ?? -1)) return null;
  }
  return entries;
}

/**
 * Scans files and folders (recursively; zip files entry by entry).
 *
 * @param {string[]} targets
 * @param {Needle[]} needles
 * @param {string[]} [allowed]
 * @returns {{ findings: Finding[], files: number }}
 */
export function scanPaths(targets, needles, allowed = []) {
  /** @type {Finding[]} */
  const findings = [];
  let files = 0;
  /**
   * @param {string} where
   * @param {Buffer} buf
   */
  const scan = (where, buf) => {
    const entries = /\.zip$/i.test(where) ? zipEntries(buf) : null;
    if (entries) {
      for (const entry of entries) scan(`${where}!${entry.name}`, entry.data);
      return;
    }
    files++;
    for (const f of scanBuffer(buf, needles, allowed)) findings.push({ file: where, ...f });
  };
  /** @param {string} target */
  const walk = (target) => {
    if (statSync(target).isDirectory()) {
      for (const name of readdirSync(target).sort()) walk(path.join(target, name));
    } else {
      scan(target, readFileSync(target));
    }
  };
  for (const target of targets) walk(target);
  return { findings, files };
}

/**
 * Report lines: up to LISTED_PER_KIND findings per file and kind (file,
 * offset, encoding, kind — never the value), then the count per kind.
 *
 * @param {Finding[]} findings
 * @returns {string[]}
 */
export function reportLines(findings) {
  /** @type {Map<string, number>} */
  const listed = new Map();
  /** @type {Map<string, number>} */
  const perKind = new Map();
  /** @type {string[]} */
  const lines = [];
  for (const f of findings) {
    perKind.set(f.kind, (perKind.get(f.kind) ?? 0) + 1);
    const key = `${f.file}\0${f.kind}`;
    const n = (listed.get(key) ?? 0) + 1;
    listed.set(key, n);
    if (n <= LISTED_PER_KIND) {
      lines.push(`${f.file}: offset 0x${f.offset.toString(16)} (${f.encoding}): ${f.kind}`);
    } else if (n === LISTED_PER_KIND + 1) {
      lines.push(`${f.file}: more of ${f.kind}`);
    }
  }
  for (const [kind, n] of [...perKind].sort(([a], [b]) => a.localeCompare(b))) {
    lines.push(`  ${String(n)} x ${kind}`);
  }
  return lines;
}

/**
 * This machine's needles and allowed texts: the folders of
 * {@link localBuildPaths}, the OS user name, the private patterns of
 * NAIL_PRIVATE_PATTERNS (when configured) and the repository's GitHub
 * account as allowed.
 *
 * @param {string} repoRoot
 * @param {NodeJS.ProcessEnv} [env]
 * @returns {{ needles: Needle[], allowed: string[] }}
 */
export function localNeedles(repoRoot, env = process.env) {
  const paths = localBuildPaths({ repoRoot, buildDirs: [buildBase(env, repoRoot)], env });
  const users = [os.userInfo().username, env.USERNAME ?? "", env.USER ?? ""];
  const patterns = patternsPath({ root: repoRoot, master: masterOf(repoRoot), env });
  const matchers = patterns === undefined ? [] : (loadMatchers(patterns) ?? []);
  const repository = workspaceRepository(readFileSync(path.join(repoRoot, CARGO_TOML), "utf8"));
  const account = githubSlug(repository).split("/")[0] ?? "";
  return { needles: needlesFor({ paths, users, matchers }), allowed: [account] };
}

/**
 * Scans release files with this machine's values and throws when anything
 * is found (the report goes to the console first).
 *
 * @param {string[]} targets files and folders that ship
 * @param {{ repoRoot: string, what: string }} options
 */
export function assertReleaseClean(targets, { repoRoot, what }) {
  const { needles, allowed } = localNeedles(repoRoot);
  const { findings, files } = scanPaths(targets, needles, allowed);
  if (findings.length > 0) {
    for (const line of reportLines(findings)) console.error(line);
    throw new Error(
      `release scan: ${String(findings.length)} trace(s) of the build machine in ${what} ` +
        `(${String(files)} files); see docs/release.md "Privacy scan"`,
    );
  }
  console.log(
    `release scan: ${what} clean (${String(files)} files, ${String(needles.length)} values)`,
  );
}
