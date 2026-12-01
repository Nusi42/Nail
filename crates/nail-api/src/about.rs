//! What "About Nail" shows (R9, ADR 0259): [`crate::Request::GetAbout`],
//! answered in the desktop app and in web mode (`nail serve`, remote UI)
//! alike. The desktop shell's facts ([`crate::desktop::InstallationInfo`]:
//! installer, scope, install folder, WebView2, MAPI) come only from the
//! desktop app; in web mode [`AboutFacts::installation`] is `null` and the
//! UI marks those rows as desktop-only.
//!
//! The build facts ([`BuildInfo`]) come from the binary's build script
//! (`nail-build-info`: the git commit and its date, read locally without
//! network; `NAIL_BUILD_COMMIT` / `NAIL_BUILD_DATE` override them, e.g.
//! for builds from a source archive).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::desktop::InstallationInfo;

/// Nail's licence (SPDX expression; the workspace's `license`).
pub const NAIL_LICENCE: &str = env!("CARGO_PKG_LICENSE");
/// Where Nail's source code is published (the workspace's `repository`).
pub const NAIL_SOURCE_URL: &str = env!("CARGO_PKG_REPOSITORY");
/// How many of the commit's first characters About shows
/// ([`BuildInfo::short_commit`]).
pub const SHORT_COMMIT_LEN: usize = 12;

labeled_enum! {
    /// Which kind of build runs (`about-channel-*`). Nail has one update
    /// address (ADR 0210); the channel only describes the build.
    pub enum BuildChannel : "about-channel" {
        /// A release (a version without a pre-release part).
        Stable = "stable",
        /// A pre-release (`1.0.0-beta.2`).
        Prerelease = "prerelease",
        /// A development build (debug profile).
        Development = "development",
    }
}

impl BuildChannel {
    /// The channel of `version` built with or without debug assertions.
    pub fn of(version: &str, debug: bool) -> Self {
        if debug {
            Self::Development
        } else if version.contains('-') {
            Self::Prerelease
        } else {
            Self::Stable
        }
    }
}

/// The running build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BuildInfo {
    /// The app's version (semver).
    pub version: String,
    /// The git commit it was built from (full hash); `null` when unknown
    /// (built outside a git checkout without `NAIL_BUILD_COMMIT`).
    pub commit: Option<String>,
    /// The build's date (RFC 3339): the commit's date, so a rebuild of the
    /// same commit says the same; `null` when unknown.
    pub date: Option<String>,
    /// Which kind of build.
    pub channel: BuildChannel,
}

impl BuildInfo {
    /// A build of `version` (`debug`: built with debug assertions).
    pub fn new(version: &str, commit: Option<&str>, date: Option<&str>, debug: bool) -> Self {
        let known = |v: Option<&str>| {
            v.map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        Self {
            version: version.to_owned(),
            commit: known(commit),
            date: known(date),
            channel: BuildChannel::of(version, debug),
        }
    }

    /// What a library knows without the binary's build script: the
    /// version of this crate (the workspace's), no commit or date.
    pub fn unknown() -> Self {
        Self::new(
            env!("CARGO_PKG_VERSION"),
            None,
            None,
            cfg!(debug_assertions),
        )
    }

    /// The commit's first [`SHORT_COMMIT_LEN`] characters, for display.
    pub fn short_commit(&self) -> Option<&str> {
        self.commit
            .as_deref()
            .map(|c| c.get(..SHORT_COMMIT_LEN).unwrap_or(c))
    }
}

labeled_enum! {
    /// What serves the UI (`about-host-*`).
    pub enum AboutHost : "about-host" {
        /// The desktop app (Tauri shell).
        Desktop = "desktop",
        /// `nail serve` (web mode) or a remote UI session.
        Server = "server",
    }
}

/// A component and its version (e.g. the SQLite library).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AboutComponent {
    /// Its name as shown (a product name, not translated).
    pub name: String,
    /// Its version.
    pub version: String,
}

/// The answer of [`crate::Request::GetAbout`] ([`crate::Response::About`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AboutFacts {
    /// The running build.
    pub build: BuildInfo,
    /// What serves the UI.
    pub host: AboutHost,
    /// The operating system of the machine the core runs on (e.g.
    /// `Windows 11 (10.0.26100)`); `null` when unknown.
    pub os: Option<String>,
    /// The data folder; `null` when not shown (remote UI sessions).
    pub data_dir: Option<String>,
    /// The desktop shell's facts; `null` outside the desktop app (the UI
    /// marks these rows as desktop-only).
    pub installation: Option<InstallationInfo>,
    /// Component versions.
    pub components: Vec<AboutComponent>,
    /// Nail's licence ([`NAIL_LICENCE`]).
    pub licence: String,
    /// Where the source is published ([`NAIL_SOURCE_URL`]).
    pub source_url: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn labels_match_the_wire() {
        assert_wire_labels!(BuildChannel, AboutHost);
    }

    #[test]
    fn the_channel_follows_the_version_and_the_profile() {
        assert_eq!(BuildChannel::of("0.8.14", false), BuildChannel::Stable);
        assert_eq!(
            BuildChannel::of("1.0.0-beta.2", false),
            BuildChannel::Prerelease
        );
        assert_eq!(BuildChannel::of("0.8.14", true), BuildChannel::Development);
    }

    #[test]
    fn build_facts_drop_empty_values_and_shorten_the_commit() {
        let build = BuildInfo::new("0.8.14", Some(" 0123456789abcdef0123 "), Some(""), false);
        assert_eq!(build.commit.as_deref(), Some("0123456789abcdef0123"));
        assert_eq!(build.short_commit(), Some("0123456789ab"));
        assert_eq!(build.date, None);
        assert_eq!(
            serde_json::to_value(&build).unwrap(),
            json!({
                "version": "0.8.14",
                "commit": "0123456789abcdef0123",
                "date": null,
                "channel": "stable",
            })
        );
        assert_eq!(
            BuildInfo::new("1", Some("abc"), None, true).short_commit(),
            Some("abc")
        );
        assert_eq!(BuildInfo::unknown().commit, None);
    }

    #[test]
    fn the_licence_and_source_come_from_the_workspace() {
        assert_eq!(NAIL_LICENCE, "AGPL-3.0-or-later");
        assert!(NAIL_SOURCE_URL.starts_with("https://"));
    }
}
