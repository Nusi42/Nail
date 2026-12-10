# 0284 — No build-machine paths in release files

Status: accepted (2026-12-06)

## Context

The published Windows binaries (`Nail.exe`, `bin\nail.exe`) carried thousands of absolute paths of the machine
that built them: the source paths of dependency crates under cargo's registry and of the standard library under
rustup's toolchain (panic locations and `file!()` of generic code compiled into Nail), and the checkout path from
`env!("CARGO_MANIFEST_DIR")` in code that ships (the UI fallback of `nail serve` and of the remote UI, the corpus
folder the demo seeds read their S/MIME files from). Each path names the user's home folder and so the user name.
A release must not tell who built it or where. The PDB reference is already a bare file name.

## Decision

1. **Remap in the compiler.** `build-installer.mjs` (and so `release:prepare`) compiles with
   `--remap-path-prefix` for the home folder (`~`), cargo home (`cargo`), rustup home (`rustup`), the toolchain
   sysroot (`rustc --print sysroot`, `rust`), the build folders (`build`) and the checkout (`nail`), most general
   first, so the most specific one wins (`scripts/lib/build-paths.mjs`). The values are computed at build time from
   the environment and passed only through `CARGO_ENCODED_RUSTFLAGS` (one flag per field, so folders with spaces
   work; added to an existing `RUSTFLAGS` / `CARGO_ENCODED_RUSTFLAGS`), never on a logged command line and never
   written to a file. Environment flags replace cargo configuration `rustflags`, so a build where a reachable
   `.cargo/config*` sets them stops with an error instead of dropping them.
   C code of `-sys` crates is compiled by MSVC's `cl`, which rustc's remapping does not reach: a first build with
   the remapping still carried five UTF-16 `__FILE__` paths of QuickJS sources in the build folder (`assert`). The
   same folders go to cl as `/d1trimfile:<folder>\`, most specific first (cl trims the first matching prefix,
   rustc applies the last matching remap), through its `_CL_` variable, which cl appends to every command line,
   so a build script that sets `CFLAGS` itself (`rquickjs-sys` does) keeps them. cc does not watch `_CL_`; a
   change of the folders changes the rustflags too, which reruns every build script.
2. **No compile-time paths in shipped code.** Remapping does not change `env!("CARGO_MANIFEST_DIR")`. The
   repository's `ui/dist` fallback is `nail_build_info::dev_ui_dist()`, `None` without `debug_assertions`;
   release builds find the UI beside the executable or in the install root as before. The S/MIME files of the demo
   seeds (`root-ca.crt`, `ada-work.p12`, `ada-home.p12`) are embedded (`nail_testkit::demo_crypto_fixture`), so
   `nail serve --seed demo-multi` of an installed Nail gets its certificates too (before, it read them from the
   build machine's source tree and found nothing). Other `CARGO_MANIFEST_DIR` uses are in tests, build scripts,
   `include_*!` (which store no path) or tools that do not ship (`nail-bench`, `ts_vectors`).
3. **A privacy scan that stops the release.** `scripts/lib/release-scan.mjs` reads each file as bytes, searches
   the single-byte / UTF-8 view and the UTF-16LE view at both byte alignments, opens zip files entry by entry, and
   looks for the folders of 1., the OS user name inside a home path (`\Users\<name>`, `/home/<name>`) and on its own
   where it is not part of a longer word (names shorter than four characters only inside a path; text inside the
   repository's GitHub account is allowed), and the patterns of the `NAIL_PRIVATE_PATTERNS` files through
   `private-patterns.mjs`' loader. Folder needles accept `\`, `/` and escaped `\\` separators, case-insensitively.
   A finding names file, offset, encoding and kind, never the value. `build-installer.mjs` scans the payload
   before `tauri bundle` and the artifacts at the end; `release:prepare` scans the release folder before it
   commits or copies; `npm run release:scan -- <path>` checks by hand.

## Consequences

- The published 0.8.16 files had 5,085 (Nail.exe) and 5,159 (nail.exe) home-folder paths; a build with this
  change has none (docs/release.md "Privacy scan").
- Panic messages of release builds name `cargo\registry\src\…` and `rust\…` paths instead of absolute ones.
- A release build compiles with other flags than `cargo build --release`, so it has its own fingerprints (it
  already had, through its own target folder).
- `nail serve --seed demo-multi` in a release build has the demo accounts' S/MIME certificates.
