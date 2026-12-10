// The build machine's folders and the privacy scan of release files
// (ADR 0284). Synthetic example values only.
// Run: node --test scripts/test/
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { deflateRawSync } from "node:zlib";

import {
  assertNoConfigRustflags,
  buildPaths,
  cargoConfigFiles,
  msvcTrimOptions,
  remapFlags,
  withRustflags,
} from "../lib/build-paths.mjs";
import { matchersFrom } from "../lib/private-patterns.mjs";
import {
  LISTED_PER_KIND,
  MIN_BARE_NAME,
  folderNeedle,
  needlesFor,
  reportLines,
  scanBuffer,
  scanPaths,
  zipEntries,
} from "../lib/release-scan.mjs";

const HOME = "C:\\Users\\example";
const REPO = "C:\\Users\\example\\src\\nail";

/** @param {Partial<Record<string, string>>} env */
const examplePaths = (env = {}) =>
  buildPaths({
    env,
    home: HOME,
    repoRoot: REPO,
    buildDirs: [`${REPO}\\.nail-build`],
    sysroot: `${HOME}\\.rustup\\toolchains\\stable-x86_64-pc-windows-msvc`,
  });

/** @param {Buffer} buf @param {import("../lib/release-scan.mjs").Needle[]} needles */
const kinds = (buf, needles, allowed = /** @type {string[]} */ ([])) =>
  scanBuffer(buf, needles, allowed).map((f) => f.kind);

test("the build machine's folders come most general first, without duplicates", () => {
  const paths = examplePaths({ CARGO_HOME: "", RUSTUP_HOME: `${HOME}\\.rustup\\` });
  assert.deepEqual(
    paths.map((p) => [p.kind, p.path, p.remapTo]),
    [
      ["home folder", HOME, "~"],
      ["cargo home", `${HOME}\\.cargo`, "cargo"],
      ["rustup home", `${HOME}\\.rustup`, "rustup"],
      ["checkout folder", REPO, "nail"],
      ["build folder", `${REPO}\\.nail-build`, "build"],
      ["toolchain sysroot", `${HOME}\\.rustup\\toolchains\\stable-x86_64-pc-windows-msvc`, "rust"],
    ],
  );
  // rustc applies the last matching prefix: the most specific one.
  assert.deepEqual(remapFlags(paths.slice(0, 2)), [
    `--remap-path-prefix=${HOME}=~`,
    `--remap-path-prefix=${HOME}\\.cargo=cargo`,
  ]);
  const custom = examplePaths({ CARGO_HOME: "D:\\cargo" });
  assert.equal(custom.find((p) => p.kind === "cargo home")?.path, "D:\\cargo");
  const twice = buildPaths({ env: {}, home: HOME, repoRoot: REPO, buildDirs: [REPO] });
  assert.equal(twice.filter((p) => p.path === REPO).length, 1);
});

test("release flags are added to the existing ones, one flag per field", () => {
  const spaced = "--remap-path-prefix=C:\\Users\\Example User=~";
  const fromRustflags = withRustflags({ RUSTFLAGS: " -C  debuginfo=1 ", PATH: "p" }, [spaced]);
  assert.equal(fromRustflags.RUSTFLAGS, undefined);
  assert.equal(fromRustflags.PATH, "p");
  assert.deepEqual(fromRustflags.CARGO_ENCODED_RUSTFLAGS?.split("\x1f"), [
    "-C",
    "debuginfo=1",
    spaced,
  ]);
  const encoded = withRustflags({ CARGO_ENCODED_RUSTFLAGS: "-C\x1fa b", RUSTFLAGS: "ignored" }, [
    "-C",
    "target-feature=+crt-static",
  ]);
  assert.deepEqual(encoded.CARGO_ENCODED_RUSTFLAGS?.split("\x1f"), [
    "-C",
    "a b",
    "-C",
    "target-feature=+crt-static",
  ]);
  assert.equal(withRustflags({}, []).CARGO_ENCODED_RUSTFLAGS, "");
});

test("the C compiler trims the folders off __FILE__, most specific first, quoted with spaces", () => {
  assert.equal(
    msvcTrimOptions([
      { kind: "home folder", path: HOME, remapTo: "~" },
      { kind: "checkout folder", path: String.raw`C:\Users\example\My Code\nail`, remapTo: "nail" },
    ]),
    String.raw`"/d1trimfile:C:\Users\example\My Code\nail\\" /d1trimfile:C:\Users\example\ `.trim(),
  );
  assert.equal(msvcTrimOptions([]), "");
});

test("cargo configuration that sets rustflags is refused", () => {
  const files = cargoConfigFiles(
    path.join("/work", "nail"),
    path.join("/home", "example", ".cargo"),
  );
  assert.ok(files.includes(path.resolve("/work", "nail", ".cargo", "config.toml")));
  assert.ok(files.includes(path.resolve("/work", ".cargo", "config.toml")));
  assert.ok(files.includes(path.join("/home", "example", ".cargo", "config.toml")));
  /** @type {Record<string, string>} */
  const texts = { a: 'include = [{ path = "x" }]\n', b: '[build]\nrustflags = ["-C", "x"]\n' };
  assert.doesNotThrow(() => {
    assertNoConfigRustflags(["a", "missing"], (f) => texts[f] ?? null);
  });
  assert.throws(() => {
    assertNoConfigRustflags(["a", "b"], (f) => texts[f] ?? null);
  }, /sets rustflags.*: b/);
});

test("a folder is found with any separators, in UTF-8 and UTF-16LE, at any alignment", () => {
  const needle = folderNeedle("cargo home", `${HOME}\\.cargo`);
  assert.ok(needle);
  const forms = [
    `x C:\\Users\\example\\.cargo\\registry\\src y`,
    `x c:/users/EXAMPLE/.cargo/registry y`,
    `{"p":"C:\\\\Users\\\\example\\\\.cargo\\\\registry"}`,
  ];
  for (const form of forms) assert.deepEqual(kinds(Buffer.from(form), [needle]), ["cargo home"]);
  const wide = Buffer.concat([Buffer.from([0x41]), Buffer.from(forms[0] ?? "", "utf16le")]);
  assert.deepEqual(
    scanBuffer(wide, [needle]).map((f) => [f.offset, f.encoding]),
    [[1 + 2 * 2, "utf-16le"]],
  );
  // A longer folder name is another folder.
  assert.deepEqual(kinds(Buffer.from("C:\\Users\\example\\.cargo2\\x"), [needle]), []);
  assert.equal(folderNeedle("x", "/"), null);
  const posix = folderNeedle("home folder", "/home/example");
  assert.ok(posix);
  assert.deepEqual(kinds(Buffer.from("at /home/example/src"), [posix]), ["home folder"]);
});

test("the user name is found in home paths and on its own, never inside a longer word", () => {
  const needles = needlesFor({ paths: [], users: ["sampleuser", ""] });
  const text = (/** @type {string} */ t) => kinds(Buffer.from(t), needles).sort();
  assert.deepEqual(text("D:\\Users\\sampleuser\\x"), ["user name", "user name in a home path"]);
  assert.deepEqual(text("/home/SampleUser/x"), ["user name", "user name in a home path"]);
  assert.deepEqual(text("by sampleuser."), ["user name"]);
  assert.deepEqual(text("sampleusers sampleuser42 xsampleuser"), []);
  // The repository's account may contain the name.
  assert.deepEqual(
    kinds(Buffer.from("github.com/sampleuser/nail"), needles, ["github.com/sampleuser"]),
    [],
  );
  // A short name only inside a home path (on its own it matches by chance).
  const short = "abc".slice(0, MIN_BARE_NAME - 1);
  const shortNeedles = needlesFor({ paths: [], users: [short] });
  assert.deepEqual(kinds(Buffer.from(`/home/${short}/ ${short} `), shortNeedles), [
    "user name in a home path",
  ]);
});

test("a non-ASCII user name is found in UTF-8 and UTF-16LE", () => {
  const needles = needlesFor({ paths: [], users: ["exämple"] });
  assert.deepEqual(kinds(Buffer.from("C:\\Users\\exämple\\", "utf8"), needles).length, 2);
  assert.deepEqual(kinds(Buffer.from("C:\\Users\\exämple\\", "utf16le"), needles).length, 2);
});

test("private patterns are searched too, reported by file and line", () => {
  const matchers = matchersFrom(
    "# synthetic\nsecret-example\\.net\n",
    "common/private-patterns.txt",
  );
  const needles = needlesFor({ paths: [], users: [], matchers });
  const found = kinds(Buffer.from("mail@SECRET-example.net and c2VjcmV0LWV4YW1wbGUubmV0"), needles);
  assert.ok(found.includes("private pattern common/private-patterns.txt:2"), found.join());
  assert.ok(
    found.includes("the base64 form of private pattern common/private-patterns.txt:2"),
    found.join(),
  );
});

/**
 * A zip archive of `files` (`stored` names are stored, others deflated).
 *
 * @param {{ name: string, data: Buffer, stored?: boolean }[]} files
 */
function zip(files) {
  /** @type {Buffer[]} */
  const locals = [];
  /** @type {Buffer[]} */
  const central = [];
  let offset = 0;
  for (const file of files) {
    const name = Buffer.from(file.name);
    const body = file.stored ? file.data : deflateRawSync(file.data);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(file.stored ? 0 : 8, 8);
    local.writeUInt32LE(body.length, 18);
    local.writeUInt32LE(file.data.length, 22);
    local.writeUInt16LE(name.length, 26);
    locals.push(local, name, body);
    const entry = Buffer.alloc(46);
    entry.writeUInt32LE(0x02014b50, 0);
    entry.writeUInt16LE(file.stored ? 0 : 8, 10);
    entry.writeUInt32LE(body.length, 20);
    entry.writeUInt32LE(file.data.length, 24);
    entry.writeUInt16LE(name.length, 28);
    entry.writeUInt32LE(offset, 42);
    central.push(entry, name);
    offset += 30 + name.length + body.length;
  }
  const dir = Buffer.concat(central);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(dir.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, dir, end]);
}

test("zip archives are read entry by entry", () => {
  const archive = zip([
    { name: "Nail/a.txt", data: Buffer.from("odd"), stored: true },
    { name: "Nail/b.txt", data: Buffer.from("deflated text ".repeat(50)) },
  ]);
  const entries = zipEntries(archive);
  assert.deepEqual(
    entries?.map((e) => [e.name, e.data.toString()]),
    [
      ["Nail/a.txt", "odd"],
      ["Nail/b.txt", "deflated text ".repeat(50)],
    ],
  );
  assert.equal(zipEntries(Buffer.from("not a zip archive at all")), null);
});

test("a release folder is scanned file by file, zip entries included; reports name no value", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "nail-release-scan-"));
  try {
    const leak = Buffer.from("panic at C:\\Users\\example\\.cargo\\registry\\src\\x.rs", "utf16le");
    fs.writeFileSync(path.join(dir, "clean.json"), '{"name":"nail"}');
    fs.mkdirSync(path.join(dir, "x64"));
    fs.writeFileSync(
      path.join(dir, "x64", "Nail-portable.zip"),
      zip([
        { name: "Nail/Nail.exe", data: Buffer.concat([Buffer.from([0]), leak]), stored: true },
        { name: "Nail/ui/index.html", data: Buffer.from("<html></html>") },
      ]),
    );
    const needles = needlesFor({ paths: examplePaths(), users: ["example"] });
    const { findings, files } = scanPaths([dir], needles);
    assert.equal(files, 3);
    assert.ok(findings.every((f) => f.file.endsWith("Nail-portable.zip!Nail/Nail.exe")));
    assert.deepEqual([...new Set(findings.map((f) => f.kind))].sort(), [
      "cargo home",
      "home folder",
      "user name",
      "user name in a home path",
    ]);
    assert.ok(findings.every((f) => f.encoding === "utf-16le" && f.offset % 2 === 1));
    const report = reportLines(findings).join("\n");
    assert.doesNotMatch(report, /Users.example|\.cargo/i);
    assert.match(report, /^ {2}1 x cargo home$/m);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("reports list a few findings per file and kind and count the rest", () => {
  const many = Array.from({ length: LISTED_PER_KIND + 3 }, (_, i) => ({
    file: "Nail.exe",
    offset: i,
    encoding: "utf-8",
    kind: "home folder",
  }));
  const lines = reportLines(many);
  assert.equal(lines.filter((l) => l.includes("offset")).length, LISTED_PER_KIND);
  assert.ok(lines.includes("Nail.exe: more of home folder"));
  assert.equal(lines.at(-1), `  ${String(LISTED_PER_KIND + 3)} x home folder`);
});
