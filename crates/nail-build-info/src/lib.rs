//! The build facts "About Nail" shows (R9, ADR 0259): the git commit a
//! binary was built from and that commit's date.
//!
//! A binary's build script calls [`emit`]; it asks the local `git` (never
//! the network) and passes the answers to the compiler as
//! [`COMMIT_ENV`] / [`DATE_ENV`]. The binary then builds its
//! `nail_api::about::BuildInfo` with [`build_info!`]. Set either variable
//! in the environment to override it (a build from a source archive
//! without `.git`, or a release pipeline that knows better); without git
//! and without them the facts are unknown (`null`).
//!
//! The date is the commit's date, not the time of the build, so the same
//! commit always builds the same facts. Only the binaries (`nail-cli`, the
//! desktop app) embed them: a new commit rebuilds those crates only.
//!
//! The third-party licence list (R11, ADR 0269): the release tooling writes
//! it with `scripts/third-party-licences.mjs` and points [`LICENCES_ENV`]
//! at the file; [`emit`] copies it into the build script's output folder
//! and [`third_party_licences!`] embeds it as text (empty without the
//! variable: development builds carry no list).
//!
//! [`dev_ui_dist`]: the repository's UI build as the last place a
//! development binary looks for its UI files. Release builds carry no path
//! of the build machine (ADR 0290).

use std::path::{Path, PathBuf};
use std::process::Command;

/// The variable that carries the commit (full hash).
pub const COMMIT_ENV: &str = "NAIL_BUILD_COMMIT";
/// The variable that carries the commit's date (RFC 3339).
pub const DATE_ENV: &str = "NAIL_BUILD_DATE";
/// The variable that names the third-party licence list's JSON file
/// (`nail_api::about::ThirdPartyLicences`).
pub const LICENCES_ENV: &str = "NAIL_THIRD_PARTY_LICENCES";
/// The list's copy in the build script's output folder.
pub const LICENCES_FILE: &str = "nail-third-party-licences.json";

/// The third-party licence list the build embeds, as JSON text; empty when
/// the build has none (the calling crate's build script calls [`emit`]).
#[macro_export]
macro_rules! third_party_licences {
    () => {
        include_str!(concat!(env!("OUT_DIR"), "/nail-third-party-licences.json"))
    };
}

/// The build facts of the crate it is used in, as a
/// `nail_api::about::BuildInfo` (the calling crate depends on `nail-api`
/// and its build script calls [`emit`]).
#[macro_export]
macro_rules! build_info {
    () => {
        ::nail_api::about::BuildInfo::new(
            env!("CARGO_PKG_VERSION"),
            option_env!("NAIL_BUILD_COMMIT"),
            option_env!("NAIL_BUILD_DATE"),
            cfg!(debug_assertions),
        )
    };
}

/// The repository's `ui/dist` in a development build (the last place
/// `nail serve` and the remote UI look for the UI files); `None` in a
/// release build, which finds them beside its executable and must not
/// carry the build machine's folder paths (ADR 0290).
#[must_use]
pub fn dev_ui_dist() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    {
        Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/dist"))
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

/// For a build script: passes the commit and its date to the compiler and
/// tells cargo when to run the script again (a new commit, a checkout, a
/// changed override).
///
/// # Panics
///
/// When [`LICENCES_ENV`] names a file that cannot be read (a release build
/// must not lose its licence list silently) or the output folder cannot be
/// written.
pub fn emit() {
    let dir =
        std::env::var_os("CARGO_MANIFEST_DIR").map_or_else(|| PathBuf::from("."), PathBuf::from);
    let env = |name: &str| std::env::var(name).ok();
    for line in directives(&dir, env) {
        println!("{line}");
    }
    let out = std::env::var_os("OUT_DIR").map_or_else(|| PathBuf::from("."), PathBuf::from);
    match licence_directives(&out, env) {
        Ok(lines) => lines.iter().for_each(|line| println!("{line}")),
        Err(e) => panic!("the third-party licence list: {e}"),
    }
}

/// Copies the licence list [`LICENCES_ENV`] names to [`LICENCES_FILE`] in
/// `out` (an empty file without the variable) and answers the `cargo:`
/// lines that rebuild when the variable or the file changes.
fn licence_directives(
    out: &Path,
    env: impl Fn(&str) -> Option<String>,
) -> std::io::Result<Vec<String>> {
    let mut lines = vec![format!("cargo:rerun-if-env-changed={LICENCES_ENV}")];
    let source = env(LICENCES_ENV)
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty());
    let text = match source {
        Some(source) => {
            let text = std::fs::read_to_string(&source).map_err(|e| {
                std::io::Error::new(e.kind(), format!("{LICENCES_ENV}={source}: {e}"))
            })?;
            lines.push(format!("cargo:rerun-if-changed={source}"));
            text
        }
        None => String::new(),
    };
    let target = out.join(LICENCES_FILE);
    // Unchanged text keeps the file (and its time): no needless rebuild.
    if std::fs::read_to_string(&target).ok().as_deref() != Some(text.as_str()) {
        std::fs::write(&target, text)?;
    }
    Ok(lines)
}

/// The `cargo:` lines of [`emit`] for a crate in `dir`; `env` reads an
/// environment variable.
fn directives(dir: &Path, env: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let mut lines = vec![
        "cargo:rerun-if-changed=build.rs".to_owned(),
        format!("cargo:rerun-if-env-changed={COMMIT_ENV}"),
        format!("cargo:rerun-if-env-changed={DATE_ENV}"),
    ];
    let given = |name: &str| {
        env(name)
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    };
    let (commit, date) = (given(COMMIT_ENV), given(DATE_ENV));
    if commit.is_none() || date.is_none() {
        for watched in watched_git_files(dir) {
            lines.push(format!("cargo:rerun-if-changed={}", watched.display()));
        }
    }
    let commit = commit.or_else(|| git(dir, &["rev-parse", "HEAD"]));
    let date = date.or_else(|| git(dir, &["log", "-1", "--format=%cI", "HEAD"]));
    if let Some(commit) = commit.filter(|c| is_commit(c)) {
        lines.push(format!("cargo:rustc-env={COMMIT_ENV}={commit}"));
    }
    if let Some(date) = date.filter(|d| is_plain(d)) {
        lines.push(format!("cargo:rustc-env={DATE_ENV}={date}"));
    }
    lines
}

/// The output of `git <args>` in `dir`, trimmed; `None` without git, outside
/// a repository or on an empty answer.
fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// The files that change with a new commit or a checkout: `HEAD`, the
/// current branch's ref and `packed-refs` (only those that exist: cargo
/// runs a script whose watched file is missing every time).
fn watched_git_files(dir: &Path) -> Vec<PathBuf> {
    let Some(git_dir) = git(dir, &["rev-parse", "--absolute-git-dir"]).map(PathBuf::from) else {
        return Vec::new();
    };
    let mut files = vec![git_dir.join("HEAD"), git_dir.join("packed-refs")];
    if let Some(branch) = git(dir, &["symbolic-ref", "-q", "HEAD"]) {
        files.push(git_dir.join(branch));
    }
    files.retain(|f| f.is_file());
    files
}

/// A full or abbreviated hex commit hash.
fn is_commit(text: &str) -> bool {
    (7..=64).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A value safe on one `cargo:rustc-env` line.
fn is_plain(text: &str) -> bool {
    !text.is_empty() && text.len() <= 64 && !text.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn the_ui_build_of_the_repository_is_a_development_fallback_only() {
        let dist = dev_ui_dist();
        if cfg!(debug_assertions) {
            let dist = dist.unwrap();
            assert!(dist.ends_with("ui/dist"), "{}", dist.display());
            assert!(here().join("../../ui").is_dir());
        } else {
            assert_eq!(dist, None);
        }
    }

    #[test]
    fn overrides_win_and_skip_the_git_files() {
        let lines = directives(&here(), |name| match name {
            "NAIL_BUILD_COMMIT" => Some(" 0123456789abcdef ".into()),
            "NAIL_BUILD_DATE" => Some("2026-12-01T09:00:00+01:00".into()),
            _ => None,
        });
        assert_eq!(
            lines,
            [
                "cargo:rerun-if-changed=build.rs",
                "cargo:rerun-if-env-changed=NAIL_BUILD_COMMIT",
                "cargo:rerun-if-env-changed=NAIL_BUILD_DATE",
                "cargo:rustc-env=NAIL_BUILD_COMMIT=0123456789abcdef",
                "cargo:rustc-env=NAIL_BUILD_DATE=2026-12-01T09:00:00+01:00",
            ]
        );
    }

    #[test]
    fn values_that_do_not_fit_are_left_out() {
        let lines = directives(&here(), |name| match name {
            "NAIL_BUILD_COMMIT" => Some("not a commit".into()),
            "NAIL_BUILD_DATE" => Some("line\nbreak".into()),
            _ => None,
        });
        assert!(
            lines.iter().all(|l| !l.starts_with("cargo:rustc-env")),
            "{lines:?}"
        );
    }

    #[test]
    fn outside_a_repository_the_facts_are_unknown() {
        let dir = std::env::temp_dir().join("nail-build-info-no-git");
        std::fs::create_dir_all(&dir).unwrap();
        // A temp folder may sit inside a checkout on some machines; only a
        // folder git does not know must give nothing.
        if git(&dir, &["rev-parse", "HEAD"]).is_none() {
            let lines = directives(&dir, |_| None);
            assert_eq!(lines.len(), 3, "{lines:?}");
            assert_eq!(watched_git_files(&dir), Vec::<PathBuf>::new());
        }
    }

    #[test]
    fn the_macro_names_the_variables() {
        // `build_info!` spells the names out (`option_env!` takes
        // literals); this keeps them equal to the constants.
        let source = include_str!("lib.rs");
        let start = source.find("macro_rules! build_info").unwrap();
        let body = &source[start..start + 400];
        assert!(body.contains(&format!("option_env!(\"{COMMIT_ENV}\")")));
        assert!(body.contains(&format!("option_env!(\"{DATE_ENV}\")")));
    }

    #[test]
    fn the_licence_list_is_copied_or_left_empty() {
        let out = tempfile_dir("out");
        let lines = licence_directives(&out, |_| None).unwrap();
        assert_eq!(
            lines,
            ["cargo:rerun-if-env-changed=NAIL_THIRD_PARTY_LICENCES"]
        );
        assert_eq!(
            std::fs::read_to_string(out.join(LICENCES_FILE)).unwrap(),
            ""
        );
        let source = out.join("list.json");
        std::fs::write(&source, r#"{"packages":[]}"#).unwrap();
        let named = source.display().to_string();
        let lines = licence_directives(&out, |name| {
            (name == LICENCES_ENV).then(|| format!(" {named} "))
        })
        .unwrap();
        assert_eq!(
            lines,
            [
                "cargo:rerun-if-env-changed=NAIL_THIRD_PARTY_LICENCES".to_owned(),
                format!("cargo:rerun-if-changed={named}"),
            ]
        );
        assert_eq!(
            std::fs::read_to_string(out.join(LICENCES_FILE)).unwrap(),
            r#"{"packages":[]}"#
        );
        // A named file that is missing fails the build.
        let missing = out.join("missing.json").display().to_string();
        let err = licence_directives(&out, |_| Some(missing.clone())).unwrap_err();
        assert!(
            err.to_string().contains("NAIL_THIRD_PARTY_LICENCES"),
            "{err}"
        );
        drop(std::fs::remove_dir_all(&out));
    }

    #[test]
    fn the_licence_macro_names_the_file() {
        let source = include_str!("lib.rs");
        let start = source.find("macro_rules! third_party_licences").unwrap();
        let body = &source[start..start + 200];
        assert!(body.contains(&format!("\"/{LICENCES_FILE}\"")), "{body}");
    }

    /// A fresh folder under the system's temp folder for one test.
    fn tempfile_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("nail-build-info-{name}-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn commits_and_plain_values() {
        assert!(is_commit("0123abc"));
        assert!(!is_commit("0123ab"));
        assert!(!is_commit("xyz1234"));
        assert!(is_plain("2026-12-01T09:00:00Z"));
        assert!(!is_plain(""));
    }
}
