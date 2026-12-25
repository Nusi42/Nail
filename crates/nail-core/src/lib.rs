//! The Nail core service.
//!
//! [`Service`] owns the local store ([`nail_store`]), the search index
//! ([`nail_search`]), the configuration ([`nail_config::ConfigManager`] for
//! theme and layout, the account manager for `accounts.kdl`, all watched
//! for changes), and one engine per account (IMAP with IDLE, POP3 on a
//! schedule), the outbox sender and the OAuth2 token source. Every
//! transport — the desktop shell's `nail_call` command, the WebSocket of
//! `nail serve`, tests — hands it [`nail_api::Request`]s
//! ([`Service::handle`]) and forwards the [`nail_api::Event`]s it
//! broadcasts ([`Service::subscribe`]).
//!
//! With the default `demo` feature, [`demo`] loads the `nail-testkit`
//! corpus as a local account and starts in-process mock servers for
//! `nail serve --seed demo-imap` / `demo-multi`.
//!
//! See `docs/adr/0009-core-service.md` and `docs/adr/0020-m1a-core-integration.md`.

#![warn(missing_docs)]

mod accounts;
mod agents;
mod api_moves;
mod appearance;
mod attachments;
mod bodies;
mod clock;
mod composer;
mod connlog;
mod context;
mod conversations;
mod creds;
mod crypto;
mod customize;
mod dates;
#[cfg(feature = "demo")]
pub mod demo;
mod desktop;
mod draft_edit;
mod editing;
mod engine;
mod error;
mod exchange;
mod folders;
mod gmail;
mod gmail_labels;
mod ids;
mod imap_engine;
mod ingest;
mod junk;
mod junk_run;
mod launch;
pub mod launch_args;
mod links;
pub mod logs;
mod mail;
mod mail_actions;
mod mail_lists;
mod mcp;
mod message_source;
mod notify;
mod oauth;
mod ops_summary;
mod outbox;
mod palette;
pub mod paths;
mod pim;
mod pinned_http;
mod pipeline;
mod plugin_host;
mod plugin_http;
mod plugins;
mod pop3_engine;
mod portability;
mod print;
#[cfg(windows)]
mod registry_watch;
mod remote;
mod remote_access;
mod replay;
mod replay_retry;
mod rule_mail;
mod rules;
mod scheduling;
mod search;
mod security;
mod send_copies;
mod service;
mod setup;
mod sieve;
mod smartcard;
mod snooze;
mod strings;
mod sync;
mod sync_policy;
mod tag_states;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod triage;
mod ui_log;
mod ui_state;
mod user_tags;
mod values;
mod vault;
mod virtuals;
mod watch;
mod windows;

pub use clock::AdjustableClock;
pub use desktop::third_party_licences_from_json;
pub use error::{CoreError, Result};
pub use exchange::{ExchangeHooks, GraphEndpoint};
pub use mcp::{McpCore, McpRunning, mcp_endpoint_path};
pub use nail_store::DataDirLock;
pub use remote::RemoteUiCommand;
pub use service::{
    EVENT_CAPACITY, EngineTiming, HISTORY_PURGE_INTERVAL, HISTORY_RETENTION_DAYS, MAX_PAGE_SIZE,
    Service, ServiceOptions,
};
pub use sync::{FolderSyncFailure, ImapAccount, SyncReport};
