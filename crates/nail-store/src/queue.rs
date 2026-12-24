//! The operation queue: every user write goes through here.
//!
//! [`Store::enqueue`] applies an [`Operation`] to the local tables **and**
//! records it in `op_queue` in one transaction, so the UI sees the change at
//! once and the change cannot be lost or applied without being queued.
//! A sync engine later calls [`Store::replay_account`] (or
//! [`Store::replay_pending`] for every account) with a [`Replayer`] that
//! performs the operation on the server.
//!
//! # States
//!
//! ```text
//! enqueue ─▶ pending ─claim─▶ in_flight ─Done──────────▶ done
//!               ▲                 │   ─Fail / too many──▶ failed
//!               └──── Retry ──────┘
//!               └─ crash: reset on Store::open
//! ```
//!
//! * Operations of one account replay strictly in enqueue order. A
//!   [`ReplayOutcome::Retry`] ends **that account's** pass, so its later
//!   operations never overtake an earlier one that is still waiting (e.g.
//!   while offline). Other accounts are not affected: each account has its
//!   own pass and its own lock, and [`Store::replay_pending`] runs the
//!   accounts' passes concurrently, so one blocked (or hanging) account
//!   never stalls the others.
//! * An operation that was `in_flight` when the process died goes back to
//!   `pending` when the store is opened again and is replayed once more.
//!   A replayer may therefore see an operation twice and must be idempotent;
//!   operations are expressed as absolute changes ("set \Seen"), not toggles,
//!   to make that easy.
//! * A `failed` operation stays applied locally. The next sync overwrites
//!   the local state with the server's (server wins for flags, design.md
//!   "Sync engine").
//! * While an operation for a message is `pending` or `in_flight`, the sync
//!   merge ([`Store::merge_messages`], [`Store::update_flags`]) re-applies
//!   its flag changes on top of the server's state, and does not touch a
//!   message with a pending move or delete at all.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Arc, PoisonError};

use nail_api::{AccountId, ErrorCode, FolderId, FolderRole, LocalizedMessage, MessageId};
use rusqlite::{OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::copy_attempt::CopyAttempt;
use crate::error::{Error, Result};
use crate::mail::{folder_account_in_tx, message_in_tx, set_flags_in_tx, set_tags_in_tx};
use crate::store::Store;

/// Identifies a queued operation. Increases with enqueue order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct OpId(pub i64);

impl std::fmt::Display for OpId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// A change to some flags and tags: the contract type, stored compactly
/// (`compact_flag_change`).
pub use nail_api::FlagChange;

/// The stored form of a [`FlagChange`]: unset flags and empty tag lists are
/// left out (old payloads without tags still parse: every field defaults).
mod compact_flag_change {
    use super::FlagChange;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(super) fn serialize<S: Serializer>(change: &FlagChange, s: S) -> Result<S::Ok, S::Error> {
        let mut value = serde_json::to_value(change).map_err(serde::ser::Error::custom)?;
        if let serde_json::Value::Object(fields) = &mut value {
            fields.retain(|_, v| !(v.is_null() || v.as_array().is_some_and(Vec::is_empty)));
        }
        value.serialize(s)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<FlagChange, D::Error> {
        FlagChange::deserialize(d)
    }
}

/// Where a message was before a move or delete: what the replayer needs
/// to find it on the server. Recorded by [`Store::enqueue`].
///
/// A UID is only meaningful together with the folder's UIDVALIDITY: the
/// replayer compares `uid_validity` with the server's current one and, on
/// a mismatch, finds the message again by `header_message_id` instead of
/// acting on a stale UID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageSource {
    /// The account it was in.
    pub account_id: AccountId,
    /// The folder it was in.
    pub folder_id: FolderId,
    /// Its UID in that folder (`None` for a local-only message, or while an
    /// earlier queued operation has not reported it yet).
    pub uid: Option<u32>,
    /// The folder's UIDVALIDITY that `uid` belongs to (`None` when unknown,
    /// e.g. for operations queued before it was recorded).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid_validity: Option<u32>,
    /// The message's `Message-ID` header (without angle brackets), to find
    /// it again when the UID is unknown or stale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_message_id: Option<String>,
    /// The message's id on an API server (Gmail; M3b, schema v11), which
    /// API engines replay against instead of a UID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_id: Option<String>,
}

/// A user-initiated write. Stored as JSON in `op_queue.payload`, so variants
/// and fields may only be added, never renamed or removed, once released.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Operation {
    /// Set or clear system flags and tags of one message.
    UpdateFlags {
        /// The message.
        message_id: MessageId,
        /// The flags to change.
        #[serde(with = "compact_flag_change")]
        change: FlagChange,
    },
    /// Move one message to another folder. Within an account the server
    /// moves it (`MOVE`); into another account the replayer copies it to
    /// the target server and deletes it from the source, as one operation.
    /// Locally the message row moves at once (its UID becomes unknown).
    MoveMessage {
        /// The message.
        message_id: MessageId,
        /// The target folder.
        target_folder_id: FolderId,
        /// Filled in by [`Store::enqueue`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<MessageSource>,
    },
    /// Delete one message: move it to its account's Trash, or expunge it
    /// when `permanent` or when it is already in Trash.
    DeleteMessage {
        /// The message.
        message_id: MessageId,
        /// Expunge instead of moving to Trash.
        #[serde(default)]
        permanent: bool,
        /// Filled in by [`Store::enqueue`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<MessageSource>,
        /// The Trash folder it was moved to, filled in by
        /// [`Store::enqueue`]; `None` = expunged (the local row is gone).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trash_folder_id: Option<FolderId>,
    },
    /// File a message that so far exists only locally (a Sent copy) in its
    /// folder on the server (`APPEND`). The local row exists before the
    /// operation is queued and nothing changes locally; the replayer
    /// uploads the row's raw bytes and records the new UID.
    AppendMessage {
        /// The local message (its row holds the raw bytes and flags).
        message_id: MessageId,
        /// The folder to file it in (the row's folder when queued).
        folder_id: FolderId,
    },
}

impl Operation {
    /// The kind name stored in `op_queue.kind` (the serde tag).
    pub fn kind(&self) -> &'static str {
        match self {
            Self::UpdateFlags { .. } => "update_flags",
            Self::MoveMessage { .. } => "move_message",
            Self::DeleteMessage { .. } => "delete_message",
            Self::AppendMessage { .. } => "append_message",
        }
    }

    /// The message the operation is about.
    pub fn message_id(&self) -> &MessageId {
        match self {
            Self::UpdateFlags { message_id, .. }
            | Self::MoveMessage { message_id, .. }
            | Self::DeleteMessage { message_id, .. }
            | Self::AppendMessage { message_id, .. } => message_id,
        }
    }

    /// Where the message is on the server before this operation runs (moves
    /// and deletes; filled in by [`Store::enqueue`]).
    pub fn source(&self) -> Option<&MessageSource> {
        match self {
            Self::MoveMessage { source, .. } | Self::DeleteMessage { source, .. } => {
                source.as_ref()
            }
            Self::UpdateFlags { .. } | Self::AppendMessage { .. } => None,
        }
    }

    fn source_mut(&mut self) -> Option<&mut MessageSource> {
        match self {
            Self::MoveMessage { source, .. } | Self::DeleteMessage { source, .. } => {
                source.as_mut()
            }
            Self::UpdateFlags { .. } | Self::AppendMessage { .. } => None,
        }
    }

    /// Operations with the same key may be replayed as one server call
    /// (P3, ADR 0164: an IMAP UID set, a Gmail `batchModify`, an EWS
    /// multi-item request): the same flag change, or moves / deletes from
    /// the same folder to the same place. `None` = always on its own.
    pub fn group_key(&self) -> Option<String> {
        match self {
            Self::UpdateFlags { change, .. } => {
                Some(format!("flags:{}", serde_json::to_string(change).ok()?))
            }
            Self::MoveMessage {
                target_folder_id,
                source: Some(source),
                ..
            } => Some(format!(
                "move:{}:{}:{target_folder_id}",
                source.account_id, source.folder_id
            )),
            Self::DeleteMessage {
                permanent,
                source: Some(source),
                trash_folder_id,
                ..
            } => Some(format!(
                "delete:{}:{}:{permanent}:{}",
                source.account_id,
                source.folder_id,
                trash_folder_id.as_ref().map_or("", FolderId::as_str)
            )),
            _ => None,
        }
    }

    /// Whether the operation moves the message out of its folder (the
    /// sync merge must then leave the local row alone).
    pub fn takes_message_away(&self) -> bool {
        matches!(self, Self::MoveMessage { .. } | Self::DeleteMessage { .. })
    }

    /// Applies the operation to the local tables. Returns the account it
    /// belongs to, the folders whose contents changed and the operation
    /// as it is stored (with the source filled in).
    fn apply_local(&self, tx: &Transaction<'_>) -> Result<(AccountId, Vec<FolderId>, Operation)> {
        match self {
            Self::UpdateFlags { message_id, change } => {
                if change.is_empty() {
                    return Err(Error::InvalidData("empty flag change".into()));
                }
                let summary = message_in_tx(tx, message_id)?.summary;
                set_flags_in_tx(tx, message_id, change.apply_to(summary.flags))?;
                if change.changes_tags() {
                    let mut tags = summary.tags.clone();
                    change.apply_tags(&mut tags);
                    set_tags_in_tx(tx, message_id, &tags)?;
                }
                Ok((summary.account_id, vec![summary.folder_id], self.clone()))
            }
            Self::MoveMessage {
                message_id,
                target_folder_id,
                ..
            } => {
                let source = source_in_tx(tx, message_id)?;
                if *target_folder_id == source.folder_id {
                    return Err(Error::InvalidData(format!(
                        "message {message_id} is already in folder {target_folder_id}"
                    )));
                }
                let target_account = folder_account_in_tx(tx, target_folder_id)?;
                move_row(tx, message_id, &target_account, target_folder_id)?;
                let changed = vec![source.folder_id.clone(), target_folder_id.clone()];
                Ok((
                    source.account_id.clone(),
                    changed,
                    Self::MoveMessage {
                        message_id: message_id.clone(),
                        target_folder_id: target_folder_id.clone(),
                        source: Some(source),
                    },
                ))
            }
            Self::DeleteMessage {
                message_id,
                permanent,
                ..
            } => {
                let source = source_in_tx(tx, message_id)?;
                let trash = if *permanent {
                    None
                } else {
                    let trash = role_folder_in_tx(tx, &source.account_id, FolderRole::Trash)?
                        .ok_or_else(|| {
                            Error::not_found("trash folder of account", &source.account_id)
                        })?;
                    (trash != source.folder_id).then_some(trash)
                };
                let mut changed = vec![source.folder_id.clone()];
                match &trash {
                    Some(trash) => {
                        move_row(tx, message_id, &source.account_id, trash)?;
                        changed.push(trash.clone());
                    }
                    None => {
                        tx.execute("DELETE FROM messages WHERE id = ?1", [message_id.as_str()])?;
                    }
                }
                Ok((
                    source.account_id.clone(),
                    changed,
                    Self::DeleteMessage {
                        message_id: message_id.clone(),
                        permanent: *permanent,
                        source: Some(source),
                        trash_folder_id: trash,
                    },
                ))
            }
            Self::AppendMessage {
                message_id,
                folder_id,
            } => {
                let summary = message_in_tx(tx, message_id)?.summary;
                if summary.folder_id != *folder_id {
                    return Err(Error::InvalidData(format!(
                        "message {message_id} is not in folder {folder_id}"
                    )));
                }
                Ok((summary.account_id, vec![summary.folder_id], self.clone()))
            }
        }
    }
}

/// What [`Store::dismiss_failed_ops`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DismissedOps {
    /// Failed operations deleted.
    pub count: usize,
    /// Folders whose contents changed (rows put back).
    pub folders: Vec<FolderId>,
    /// The accounts of the deleted operations (their next sync fetches
    /// what was listed to fetch again).
    pub accounts: Vec<AccountId>,
}

/// Undoes the local side of a dismissed move or delete (see
/// [`Store::dismiss_failed_ops`]); returns the folders that changed. A row
/// that has moved on (another write waits for it, or it has a UID again)
/// is left alone; so is one whose source UID is unknown or no longer valid.
fn revert_move_out(tx: &Transaction<'_>, operation: &Operation) -> Result<Vec<FolderId>> {
    let Some(source) = operation.source() else {
        return Ok(Vec::new());
    };
    let id = operation.message_id();
    let current_validity: Option<u32> = tx
        .query_row(
            "SELECT uidvalidity FROM folders WHERE id = ?1",
            [source.folder_id.as_str()],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let Some(uid) = source
        .uid
        .filter(|_| source.uid_validity.is_none() || source.uid_validity == current_validity)
    else {
        return Ok(Vec::new());
    };
    let taken = tx
        .query_row(
            "SELECT 1 FROM messages WHERE folder_id = ?1 AND uid = ?2",
            params![source.folder_id.as_str(), uid],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if taken {
        return Ok(Vec::new());
    }
    let row: Option<(String, Option<u32>)> = tx
        .query_row(
            "SELECT folder_id, uid FROM messages WHERE id = ?1",
            [id.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    match row {
        None => {
            crate::sync_errors::record_refetch_in(
                tx,
                &source.folder_id,
                uid,
                source.header_message_id.as_deref(),
            )?;
            Ok(Vec::new())
        }
        Some((folder, None)) if folder != source.folder_id.as_str() => {
            let waiting: bool = tx.query_row(
                &format!(
                    "SELECT EXISTS (SELECT 1 FROM op_queue
                     WHERE message_id = ?1 AND state IN {WAITING_STATES})"
                ),
                [id.as_str()],
                |r| r.get(0),
            )?;
            if waiting {
                return Ok(Vec::new());
            }
            tx.execute(
                "UPDATE messages SET account_id = ?2, folder_id = ?3, uid = ?4 WHERE id = ?1",
                params![
                    id.as_str(),
                    source.account_id.as_str(),
                    source.folder_id.as_str(),
                    uid
                ],
            )?;
            Ok(vec![FolderId(folder), source.folder_id.clone()])
        }
        Some(_) => Ok(Vec::new()),
    }
}

/// Where a message is now, for [`MessageSource`].
fn source_in_tx(tx: &Transaction<'_>, id: &MessageId) -> Result<MessageSource> {
    let stored = message_in_tx(tx, id)?;
    let uid_validity = match stored.uid {
        Some(_) => tx
            .prepare_cached("SELECT uidvalidity FROM folders WHERE id = ?1")?
            .query_row([stored.summary.folder_id.as_str()], |r| {
                r.get::<_, Option<u32>>(0)
            })
            .optional()?
            .flatten(),
        None => None,
    };
    let (header_message_id, remote_id) = tx
        .prepare_cached("SELECT message_id, remote_id FROM messages WHERE id = ?1")?
        .query_row([id.as_str()], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, Option<String>>(1)?,
            ))
        })
        .optional()?
        .unwrap_or_default();
    Ok(MessageSource {
        account_id: stored.summary.account_id,
        folder_id: stored.summary.folder_id,
        uid: stored.uid,
        uid_validity,
        header_message_id,
        remote_id,
    })
}

/// Moves a message row locally; its UID becomes unknown until the replay
/// (or the next sync) tells.
fn move_row(
    tx: &Transaction<'_>,
    id: &MessageId,
    account: &AccountId,
    folder: &FolderId,
) -> Result<()> {
    tx.prepare_cached(
        "UPDATE messages SET account_id = ?2, folder_id = ?3, uid = NULL WHERE id = ?1",
    )?
    .execute(params![id.as_str(), account.as_str(), folder.as_str()])?;
    Ok(())
}

/// The folder with a role in an account (the first by path).
pub(crate) fn role_folder_in_tx(
    tx: &Transaction<'_>,
    account: &AccountId,
    role: FolderRole,
) -> Result<Option<FolderId>> {
    let role = match serde_json::to_value(role)? {
        serde_json::Value::String(s) => s,
        other => return Err(Error::InvalidData(format!("folder role {other}"))),
    };
    Ok(tx
        .prepare_cached(
            "SELECT id FROM folders WHERE account_id = ?1 AND role = ?2 ORDER BY path LIMIT 1",
        )?
        .query_row(params![account.as_str(), role], |r| r.get::<_, String>(0))
        .optional()?
        .map(FolderId))
}

/// Pending and in-flight operations for one message, oldest first.
pub(crate) fn pending_ops_for_message_in_tx(
    tx: &Transaction<'_>,
    id: &MessageId,
) -> Result<Vec<Operation>> {
    let mut stmt = tx.prepare_cached(&format!(
        "SELECT payload FROM op_queue
         WHERE message_id = ?1 AND state IN {WAITING_STATES} ORDER BY id"
    ))?;
    let payloads = stmt
        .query_map([id.as_str()], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    payloads
        .iter()
        .map(|p| serde_json::from_str(p).map_err(Error::from))
        .collect()
}
/// Lifecycle state of a queued operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpState {
    /// Applied locally, waiting to be replayed.
    Pending,
    /// Currently being replayed.
    InFlight,
    /// Replayed successfully.
    Done,
    /// Given up; see `last_error`.
    Failed,
}

impl OpState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InFlight => "in_flight",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }

    pub(crate) fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "pending" => Self::Pending,
            "in_flight" => Self::InFlight,
            "done" => Self::Done,
            "failed" => Self::Failed,
            _ => return None,
        })
    }
}

/// A row of the operation queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedOp {
    /// Queue id; replay order.
    pub id: OpId,
    /// Account the operation must be replayed against.
    pub account_id: AccountId,
    /// The operation.
    pub operation: Operation,
    /// Current state.
    pub state: OpState,
    /// Number of replay attempts started so far (including the current one
    /// while `in_flight`).
    pub attempts: u32,
    /// Error of the last failed attempt.
    pub last_error: Option<String>,
    /// The error class of the last failed attempt (schema v22, ADR 0230);
    /// `None` for operations that failed before it was recorded.
    pub error_code: Option<ErrorCode>,
    /// The user-facing text of the last failed attempt, when the replayer
    /// had a more specific one than the error class (ADR 0043).
    pub error_localized: Option<LocalizedMessage>,
    /// What an earlier attempt recorded before it filed a copy on another
    /// server (ADR 0285); `None` = no copy can have been filed.
    pub copy_attempt: Option<CopyAttempt>,
    /// When it was enqueued (RFC 3339, UTC).
    pub created_at: String,
    /// When its state last changed (RFC 3339, UTC).
    pub updated_at: String,
}

/// Result of [`Store::enqueue`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enqueued {
    /// The queued operation (state `pending`).
    pub op: QueuedOp,
    /// Folders whose contents changed locally, for `Event::MailChanged`.
    pub changed_folders: Vec<FolderId>,
}

/// Why replaying an operation did not succeed (ADR 0230): the error class
/// and, when the replayer has one, the user-facing text are kept with the
/// operation, so a failure names its real reason also after a restart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpError {
    /// Machine-readable error class.
    pub code: ErrorCode,
    /// The user-facing text, when more specific than the class.
    pub localized: Option<LocalizedMessage>,
    /// Diagnostic detail (English).
    pub message: String,
}

impl OpError {
    /// An error of class `code`.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            localized: None,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for OpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// Only a text: the class is unknown (`internal`).
impl From<String> for OpError {
    fn from(message: String) -> Self {
        Self::new(ErrorCode::Internal, message)
    }
}

/// Only a text: the class is unknown (`internal`).
impl From<&str> for OpError {
    fn from(message: &str) -> Self {
        Self::from(message.to_owned())
    }
}

/// What a [`Replayer`] reports for one operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayOutcome {
    /// The server accepted the operation.
    Done,
    /// A transient problem (offline, timeout); try again in a later pass.
    Retry(OpError),
    /// A permanent problem (e.g. the message no longer exists on the server);
    /// do not try again.
    Fail(OpError),
}

/// Performs queued operations against a server. Implemented by the sync
/// engines in `nail-core`.
pub trait Replayer: Send + Sync {
    /// Replays one operation. Must be idempotent: after a crash the same
    /// operation can be replayed again.
    fn replay(&self, op: &QueuedOp) -> impl Future<Output = ReplayOutcome> + Send;

    /// Most operations [`Self::replay_group`] takes at once (P3, ADR 0164);
    /// `1` (the default) replays every operation on its own.
    fn max_group(&self) -> usize {
        1
    }

    /// Replays consecutive operations of one account with the same
    /// [`Operation::group_key`] together (one server call where the
    /// protocol allows). Answers one outcome per operation, in order; an
    /// answer shorter than `ops` leaves the rest unattempted (they go back
    /// to `pending` without counting the attempt). The default replays
    /// them one by one and stops after the first [`ReplayOutcome::Retry`].
    fn replay_group(&self, ops: &[QueuedOp]) -> impl Future<Output = Vec<ReplayOutcome>> + Send {
        async move {
            let mut out = Vec::with_capacity(ops.len());
            for op in ops {
                let outcome = self.replay(op).await;
                let stop = matches!(outcome, ReplayOutcome::Retry(_));
                out.push(outcome);
                if stop {
                    break;
                }
            }
            out
        }
    }

    /// Called once after the outcomes of a group (or of a single
    /// operation) are recorded in the store, so a caller can report the
    /// queue's new state once per group instead of once per operation
    /// (ADR 0230). The default does nothing.
    fn group_recorded(&self) -> impl Future<Output = ()> + Send {
        async {}
    }
}

/// Limits for [`Store::replay_pending`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplayPolicy {
    /// After this many attempts a [`ReplayOutcome::Retry`] marks the
    /// operation `failed` instead of leaving it `pending`.
    pub max_attempts: u32,
}

impl Default for ReplayPolicy {
    fn default() -> Self {
        Self { max_attempts: 10 }
    }
}

/// Summary of a replay pass ([`Store::replay_account`] /
/// [`Store::replay_pending`]; the PIM queue's with [`crate::pim::PimOpId`]s).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayReport<Id = OpId> {
    /// Operations that were replayed successfully.
    pub done: Vec<Id>,
    /// Operations that failed permanently in this pass (including
    /// conflicts).
    pub failed: Vec<Id>,
    /// Operations that asked to be retried; each ended its account's
    /// (source's) pass, so at most one per account.
    pub deferred: Vec<Id>,
}

impl<Id> Default for ReplayReport<Id> {
    fn default() -> Self {
        Self {
            done: Vec::new(),
            failed: Vec::new(),
            deferred: Vec::new(),
        }
    }
}

impl<Id> ReplayReport<Id> {
    /// The reports of passes that ran concurrently, as one; when a pass
    /// failed, the first error (the others still ran to the end).
    pub(crate) fn merge(results: impl IntoIterator<Item = Result<Self>>) -> Result<Self> {
        let mut report = Self::default();
        let mut first_error = None;
        for result in results {
            match result {
                Ok(r) => {
                    report.done.extend(r.done);
                    report.failed.extend(r.failed);
                    report.deferred.extend(r.deferred);
                }
                Err(err) => {
                    first_error.get_or_insert(err);
                }
            }
        }
        match first_error {
            Some(err) => Err(err),
            None => Ok(report),
        }
    }
}

/// `(id, payload)` of the queued operations a `SELECT id, payload …`
/// finds.
fn op_payloads(
    tx: &Transaction<'_>,
    select: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<(i64, String)>> {
    let mut stmt = tx.prepare_cached(select)?;
    crate::util::collect_rows(&mut stmt, params)
}

/// SQL: the states of an operation still waiting for replay.
pub(crate) const WAITING_STATES: &str = "('pending', 'in_flight')";

/// SQL: the states of an operation whose local change still stands: waiting
/// for replay, or failed and not yet retried or dismissed.
const HELD_STATES: &str = "('pending', 'in_flight', 'failed')";

/// SQL condition: the message `message` (a column, e.g. `m.id`) has an
/// operation waiting for replay. Sync never deletes such a message: it is
/// where the user put it, and the server learns it on replay.
pub(crate) fn has_waiting_op(message: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM op_queue q WHERE q.message_id = {message} AND q.state IN {WAITING_STATES})"
    )
}

const OP_COLS: &str =
    "id, account_id, payload, state, attempts, last_error, created_at, updated_at,
     error_code, error_localized, copy_attempt";

/// Schema v22 (ADR 0230): the error class and user-facing text of an
/// operation's last failed attempt next to its English `last_error`.
pub(crate) const V22: &str = "ALTER TABLE op_queue ADD COLUMN error_code TEXT;
ALTER TABLE op_queue ADD COLUMN error_localized TEXT;";

fn op_from_row(row: &Row<'_>) -> rusqlite::Result<QueuedOp> {
    let payload: String = row.get(2)?;
    let operation = serde_json::from_str(&payload).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, Box::new(e))
    })?;
    let state: String = row.get(3)?;
    let state = OpState::parse(&state).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            format!("unknown op state {state:?}").into(),
        )
    })?;
    Ok(QueuedOp {
        id: OpId(row.get(0)?),
        account_id: AccountId(row.get(1)?),
        operation,
        state,
        attempts: row.get(4)?,
        last_error: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
        // An unknown class (a newer build's) or text reads as none.
        error_code: row
            .get::<_, Option<String>>(8)?
            .and_then(|c| ErrorCode::parse(&c)),
        error_localized: row
            .get::<_, Option<String>>(9)?
            .and_then(|json| serde_json::from_str(&json).ok()),
        // Never read as "no attempt": a copy may be there.
        copy_attempt: row
            .get::<_, Option<String>>(10)?
            .map(|json| serde_json::from_str(&json))
            .transpose()
            .map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    10,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?,
    })
}

/// Applies `operation` locally and queues it, inside `tx`.
/// Enqueues the inverse of an earlier change (undo of a mail batch or a
/// rule run) in a savepoint; `None` (nothing changed) when it no longer
/// applies: its message or folder is gone, or it conflicts.
pub(crate) fn enqueue_if_applies(tx: &Transaction<'_>, op: &Operation) -> Result<Option<Enqueued>> {
    tx.execute_batch("SAVEPOINT undo_op")?;
    match enqueue_in_tx(tx, op) {
        Ok(enqueued) => {
            tx.execute_batch("RELEASE undo_op")?;
            Ok(Some(enqueued))
        }
        Err(err @ (Error::NotFound { .. } | Error::Conflict(_) | Error::InvalidData(_))) => {
            tx.execute_batch("ROLLBACK TO undo_op; RELEASE undo_op")?;
            tracing::debug!(%err, "an inverse no longer applies; skipped");
            Ok(None)
        }
        Err(err) => Err(err),
    }
}

pub(crate) fn enqueue_in_tx(tx: &Transaction<'_>, operation: &Operation) -> Result<Enqueued> {
    let (account_id, changed_folders, stored) = operation.apply_local(tx)?;
    tx.prepare_cached(
        "INSERT INTO op_queue (account_id, kind, payload, message_id) VALUES (?1, ?2, ?3, ?4)",
    )?
    .execute(params![
        account_id.as_str(),
        stored.kind(),
        serde_json::to_string(&stored)?,
        stored.message_id().as_str()
    ])?;
    let op = op_in_tx(tx, OpId(tx.last_insert_rowid()))?;
    tracing::debug!(id = %op.id, kind = stored.kind(), "operation enqueued");
    Ok(Enqueued {
        op,
        changed_folders,
    })
}

fn op_in_tx(tx: &Transaction<'_>, id: OpId) -> Result<QueuedOp> {
    tx.prepare_cached(&format!("SELECT {OP_COLS} FROM op_queue WHERE id = ?1"))?
        .query_row([id.0], op_from_row)
        .optional()?
        .ok_or_else(|| Error::not_found("operation", id))
}

use crate::util::SQL_NOW as NOW;

impl Store {
    /// Applies `operation` locally and queues it for replay, atomically.
    /// Nothing is changed or queued when the local apply fails (e.g. the
    /// message does not exist). The queued operation (in the result) has
    /// the message's source location filled in for moves and deletes.
    pub fn enqueue(&self, operation: &Operation) -> Result<Enqueued> {
        self.with_tx(|tx| enqueue_in_tx(tx, operation))
    }

    /// Enqueues several operations in one transaction (all or nothing),
    /// e.g. one per selected message.
    pub fn enqueue_all(&self, operations: &[Operation]) -> Result<Vec<Enqueued>> {
        self.with_tx(|tx| {
            operations
                .iter()
                .map(|operation| enqueue_in_tx(tx, operation))
                .collect()
        })
    }

    /// The folder with a role (e.g. Trash, Archive) in an account, if any
    /// (the first by path when several have it).
    pub fn folder_with_role(
        &self,
        account: &AccountId,
        role: FolderRole,
    ) -> Result<Option<FolderId>> {
        self.with_tx(|tx| role_folder_in_tx(tx, account, role))
    }

    /// One queued operation.
    pub fn get_op(&self, id: OpId) -> Result<QueuedOp> {
        self.with_tx(|tx| op_in_tx(tx, id))
    }

    /// Queued operations, oldest first; all of them when `state` is `None`.
    pub fn list_ops(&self, state: Option<OpState>) -> Result<Vec<QueuedOp>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(&format!(
                "SELECT {OP_COLS} FROM op_queue WHERE ?1 IS NULL OR state = ?1 ORDER BY id"
            ))?;
            let rows = stmt.query_map([state.map(OpState::as_str)], op_from_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// Operations waiting for replay (`pending` or `in_flight`) that are
    /// about one message, oldest first.
    pub fn pending_ops_for_message(&self, id: &MessageId) -> Result<Vec<QueuedOp>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(&format!(
                "SELECT {OP_COLS} FROM op_queue
                 WHERE message_id = ?1 AND state IN {WAITING_STATES} ORDER BY id"
            ))?;
            let rows = stmt.query_map([id.as_str()], op_from_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// Replaces the stored form of a `pending` or `in_flight` operation,
    /// e.g. when a replayer finished part of it and a retry must not repeat
    /// that part (a recorded [`CopyAttempt`] belongs to that part and goes).
    /// The local tables are not touched. Returns whether the operation was
    /// still waiting.
    pub fn update_op(&self, id: OpId, operation: &Operation) -> Result<bool> {
        let payload = serde_json::to_string(operation)?;
        self.with_conn(|conn| {
            Ok(conn.execute(
                &format!(
                    "UPDATE op_queue SET kind = ?2, payload = ?3, copy_attempt = NULL,
                     updated_at = {NOW}
                     WHERE id = ?1 AND state IN {WAITING_STATES}"
                ),
                params![id.0, operation.kind(), payload],
            )? > 0)
        })
    }

    /// Tells the operations queued after `after` for `message` where an
    /// earlier operation put it on the server: each waiting move or delete
    /// whose recorded source is `folder` with an unknown UID gets `uid` (and
    /// `uid_validity`). Stops at the first operation that takes the message
    /// out of `folder`. Returns how many were updated.
    pub fn rebase_later_ops(
        &self,
        message: &MessageId,
        after: OpId,
        folder: &FolderId,
        uid: u32,
        uid_validity: Option<u32>,
    ) -> Result<usize> {
        self.with_tx(|tx| {
            let rows = op_payloads(
                tx,
                &format!(
                    "SELECT id, payload FROM op_queue
                     WHERE message_id = ?1 AND id > ?2 AND state IN {WAITING_STATES}
                     ORDER BY id"
                ),
                params![message.as_str(), after.0],
            )?;
            let mut updated = 0;
            for (id, payload) in rows {
                let mut operation: Operation = serde_json::from_str(&payload)?;
                let takes_away = operation.takes_message_away();
                if let Some(source) = operation.source_mut() {
                    if source.folder_id != *folder {
                        break;
                    }
                    if source.uid.is_none() {
                        source.uid = Some(uid);
                        source.uid_validity = uid_validity;
                        tx.execute(
                            &format!(
                                "UPDATE op_queue SET payload = ?2, updated_at = {NOW} WHERE id = ?1"
                            ),
                            params![id, serde_json::to_string(&operation)?],
                        )?;
                        updated += 1;
                    }
                }
                if takes_away {
                    break;
                }
            }
            Ok(updated)
        })
    }

    /// Tells the waiting operations of `message` that the server gave the
    /// message a new remote id (EWS `MoveItem` answers a new `ItemId`): each
    /// `pending` / `in_flight` move or delete whose recorded source has
    /// `old` gets `new`, so an undo queued before the forward move replayed
    /// does not act on an id the server no longer has. Returns how many
    /// were updated.
    pub fn rebase_remote_ids(&self, message: &MessageId, old: &str, new: &str) -> Result<usize> {
        if old == new {
            return Ok(0);
        }
        self.with_tx(|tx| {
            let rows = op_payloads(
                tx,
                &format!(
                    "SELECT id, payload FROM op_queue
                     WHERE message_id = ?1 AND state IN {WAITING_STATES}
                     ORDER BY id"
                ),
                params![message.as_str()],
            )?;
            let mut updated = 0;
            for (id, payload) in rows {
                let mut operation: Operation = serde_json::from_str(&payload)?;
                let Some(source) = operation.source_mut() else {
                    continue;
                };
                if source.remote_id.as_deref() != Some(old) {
                    continue;
                }
                source.remote_id = Some(new.to_owned());
                tx.execute(
                    &format!("UPDATE op_queue SET payload = ?2, updated_at = {NOW} WHERE id = ?1"),
                    params![id, serde_json::to_string(&operation)?],
                )?;
                updated += 1;
            }
            Ok(updated)
        })
    }

    /// Number of operations waiting for replay (`pending` or `in_flight`).
    pub fn pending_op_count(&self) -> Result<u32> {
        self.with_conn(|conn| {
            Ok(conn.query_row(
                &format!("SELECT COUNT(*) FROM op_queue WHERE state IN {WAITING_STATES}"),
                [],
                |row| row.get(0),
            )?)
        })
    }

    /// Accounts with operations waiting for replay, in order of their
    /// oldest waiting operation.
    pub fn accounts_with_pending_ops(&self) -> Result<Vec<AccountId>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT account_id FROM op_queue WHERE state = 'pending'
                 GROUP BY account_id ORDER BY MIN(id)",
            )?;
            let rows = stmt.query_map([], |r| Ok(AccountId(r.get(0)?)))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// The write queues per account (ADR 0230): `pending`, `in_flight` and
    /// `failed` message writes (`op_queue`), plus the folder changes, Gmail
    /// label and Exchange writes still waiting, counted as `pending` (they
    /// have no in-flight state). Their failures are not counted: the folder
    /// dialogs and the label / category screens report them, and
    /// `RetryFailedOps` / `DismissFailedOps` act on message writes only.
    /// Accounts in the order of their oldest such write; accounts with none
    /// are left out. `done` writes are not counted.
    pub fn write_queue_counts(&self) -> Result<Vec<nail_api::OpsAccountSummary>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT account_id, SUM(pending), SUM(in_flight), SUM(failed) FROM (
                     SELECT account_id, created_at,
                            state = 'pending' AS pending, state = 'in_flight' AS in_flight,
                            state = 'failed' AS failed
                     FROM op_queue WHERE state <> 'done'
                     UNION ALL
                     SELECT account_id, created_at, 1, 0, 0 FROM folder_ops WHERE state = 'pending'
                     UNION ALL
                     SELECT account_id, created_at, 1, 0, 0 FROM gmail_label_ops
                     WHERE state = 'pending'
                     UNION ALL
                     SELECT account_id, created_at, 1, 0, 0 FROM exchange_ops
                     WHERE state = 'pending'
                 )
                 GROUP BY account_id ORDER BY MIN(created_at), account_id",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(nail_api::OpsAccountSummary {
                    account_id: AccountId(r.get(0)?),
                    pending: r.get(1)?,
                    in_flight: r.get(2)?,
                    failed: r.get(3)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// The `Message-ID`s (normalized) of the messages whose move or delete
    /// out of `folder` waits for replay or failed (kept until retried or
    /// dismissed). The sync must not store the server's copy of such a
    /// message in `folder` as a new row: the write takes it away, and after
    /// a UIDVALIDITY reset the message would show twice (in its new folder
    /// and back in the old one). It lists the copy to fetch again instead
    /// ([`Store::record_refetch`], ADR 0230). One query per sync batch.
    pub fn held_move_outs(&self, folder: &FolderId) -> Result<HashSet<String>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(&format!(
                "SELECT json_extract(payload, '$.source.header_message_id') FROM op_queue
                 WHERE state IN {HELD_STATES}
                   -- Only moves and deletes record a source.
                   AND json_extract(payload, '$.source.folder_id') = ?1
                   AND json_extract(payload, '$.source.header_message_id') IS NOT NULL"
            ))?;
            let rows = stmt.query_map([folder.as_str()], |r| r.get::<_, String>(0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// The most recently failed operation (by the time it failed, then by
    /// id), if any.
    pub fn newest_failed_op(&self) -> Result<Option<QueuedOp>> {
        self.with_conn(|conn| {
            Ok(conn
                .query_row(
                    &format!(
                        "SELECT {OP_COLS} FROM op_queue WHERE state = 'failed'
                         ORDER BY updated_at DESC, id DESC LIMIT 1"
                    ),
                    [],
                    op_from_row,
                )
                .optional()?)
        })
    }

    /// Puts every `failed` operation of `account` (of all accounts when
    /// `None`) back to `pending`, attempt counters reset. Returns their ids,
    /// oldest first.
    pub fn retry_failed_ops(&self, account: Option<&AccountId>) -> Result<Vec<OpId>> {
        let account = account.map(AccountId::as_str);
        self.with_tx(|tx| {
            let ids = {
                let mut stmt = tx.prepare_cached(
                    "SELECT id FROM op_queue
                     WHERE state = 'failed' AND (?1 IS NULL OR account_id = ?1) ORDER BY id",
                )?;
                let rows = stmt.query_map([account], |r| Ok(OpId(r.get(0)?)))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            tx.execute(
                &format!(
                    "UPDATE op_queue SET state = 'pending', attempts = 0, updated_at = {NOW}
                     WHERE state = 'failed' AND (?1 IS NULL OR account_id = ?1)"
                ),
                [account],
            )?;
            Ok(ids)
        })
    }

    /// Deletes the `failed` operations of `account` (of all accounts when
    /// `None`): the user dismissed them. A dismissed move or delete is
    /// undone locally, since the server never saw it: the row goes back to
    /// its source folder with its UID, or, when the row is gone (a
    /// permanent delete), the source UID is listed to fetch again
    /// ([`Store::record_refetch`]). Returns how many were deleted and the
    /// folders whose contents changed.
    pub fn dismiss_failed_ops(&self, account: Option<&AccountId>) -> Result<DismissedOps> {
        let account = account.map(AccountId::as_str);
        self.with_tx(|tx| {
            let failed: Vec<QueuedOp> = {
                let mut stmt = tx.prepare_cached(&format!(
                    "SELECT {OP_COLS} FROM op_queue
                     WHERE state = 'failed' AND (?1 IS NULL OR account_id = ?1) ORDER BY id DESC"
                ))?;
                let rows = stmt.query_map([account], op_from_row)?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            let count = tx.execute(
                "DELETE FROM op_queue WHERE state = 'failed' AND (?1 IS NULL OR account_id = ?1)",
                [account],
            )?;
            let mut dismissed = DismissedOps {
                count,
                ..DismissedOps::default()
            };
            // Newest first: a chain of failed moves ends where it began.
            for op in &failed {
                if !dismissed.accounts.contains(&op.account_id) {
                    dismissed.accounts.push(op.account_id.clone());
                }
                for folder in revert_move_out(tx, &op.operation)? {
                    if !dismissed.folders.contains(&folder) {
                        dismissed.folders.push(folder);
                    }
                }
            }
            Ok(dismissed)
        })
    }

    /// Puts a `failed` operation back to `pending` (e.g. a user's "retry").
    /// Its attempt counter restarts. Returns whether it was failed.
    pub fn retry_op(&self, id: OpId) -> Result<bool> {
        self.with_conn(|conn| {
            Ok(conn.execute(
                &format!(
                    "UPDATE op_queue SET state = 'pending', attempts = 0, updated_at = {NOW}
                     WHERE id = ?1 AND state = 'failed'"
                ),
                [id.0],
            )? > 0)
        })
    }

    /// Deletes `done` operations (they are kept for auditing until then).
    /// Returns how many were deleted.
    pub fn purge_done_ops(&self) -> Result<usize> {
        self.with_conn(|conn| Ok(conn.execute("DELETE FROM op_queue WHERE state = 'done'", [])?))
    }

    /// Crash recovery: operations left `in_flight` go back to `pending`.
    /// Runs on every [`Store::open`]. Returns how many were reset.
    pub(crate) fn recover_in_flight(&self) -> Result<usize> {
        let reset = self.with_conn(|conn| {
            Ok(conn.execute(
                &format!(
                    "UPDATE op_queue SET state = 'pending', updated_at = {NOW} WHERE state = 'in_flight'"
                ),
                [],
            )?)
        })?;
        if reset > 0 {
            tracing::info!(count = reset, "re-queued operations interrupted by a crash");
        }
        Ok(reset)
    }

    /// Puts one `in_flight` operation back to `pending`.
    fn release_op(&self, id: OpId) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                &format!(
                    "UPDATE op_queue SET state = 'pending', updated_at = {NOW}
                     WHERE id = ?1 AND state = 'in_flight'"
                ),
                [id.0],
            )?;
            Ok(())
        })
    }

    /// Puts an `in_flight` operation that was claimed with a group but
    /// never attempted back to `pending`, without counting the attempt.
    fn unclaim_op(&self, id: OpId) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                &format!(
                    "UPDATE op_queue SET state = 'pending', attempts = MAX(attempts - 1, 0),
                     updated_at = {NOW} WHERE id = ?1 AND state = 'in_flight'"
                ),
                [id.0],
            )?;
            Ok(())
        })
    }

    /// Marks the account's oldest `pending` operation and up to `max - 1`
    /// directly following ones with the same [`Operation::group_key`]
    /// (each message at most once) `in_flight`, counting an attempt each.
    fn claim_next_group(&self, account: &AccountId, max: usize) -> Result<Vec<QueuedOp>> {
        if max <= 1 {
            return Ok(self.claim_next_op(account)?.into_iter().collect());
        }
        self.with_tx(|tx| {
            let rows: Vec<(i64, String)> = {
                let mut stmt = tx.prepare_cached(
                    "SELECT id, payload FROM op_queue WHERE account_id = ?1 AND state = 'pending'
                     ORDER BY id LIMIT ?2",
                )?;
                stmt.query_map(
                    params![account.as_str(), i64::try_from(max).unwrap_or(i64::MAX)],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?
                .collect::<rusqlite::Result<_>>()?
            };
            let mut picked: Vec<i64> = Vec::new();
            let mut key: Option<String> = None;
            let mut messages: Vec<MessageId> = Vec::new();
            for (id, payload) in rows {
                let operation: Operation = serde_json::from_str(&payload)?;
                let this = operation.group_key();
                if picked.is_empty() {
                    picked.push(id);
                    key = this;
                    messages.push(operation.message_id().clone());
                    if key.is_none() {
                        break;
                    }
                    continue;
                }
                if this.is_none() || this != key || messages.contains(operation.message_id()) {
                    break;
                }
                messages.push(operation.message_id().clone());
                picked.push(id);
            }
            let mut out = Vec::with_capacity(picked.len());
            for id in picked {
                tx.execute(
                    &format!(
                        "UPDATE op_queue SET state = 'in_flight', attempts = attempts + 1,
                         updated_at = {NOW} WHERE id = ?1"
                    ),
                    [id],
                )?;
                out.push(op_in_tx(tx, OpId(id))?);
            }
            Ok(out)
        })
    }

    /// Marks the account's oldest `pending` operation `in_flight`, counting
    /// an attempt.
    fn claim_next_op(&self, account: &AccountId) -> Result<Option<QueuedOp>> {
        self.with_tx(|tx| {
            let id: Option<i64> = tx
                .query_row(
                    "SELECT id FROM op_queue WHERE account_id = ?1 AND state = 'pending'
                     ORDER BY id LIMIT 1",
                    [account.as_str()],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(id) = id else { return Ok(None) };
            tx.execute(
                &format!(
                    "UPDATE op_queue SET state = 'in_flight', attempts = attempts + 1,
                     updated_at = {NOW} WHERE id = ?1"
                ),
                [id],
            )?;
            op_in_tx(tx, OpId(id)).map(Some)
        })
    }

    fn finish_op(&self, id: OpId, state: OpState, error: Option<&OpError>) -> Result<()> {
        let localized = error
            .and_then(|e| e.localized.as_ref())
            .map(serde_json::to_string)
            .transpose()?;
        self.with_conn(|conn| {
            // An error replaces all three columns; none keeps them.
            conn.execute(
                &format!(
                    "UPDATE op_queue SET state = ?2,
                         last_error = CASE WHEN ?5 THEN ?3 ELSE last_error END,
                         error_code = CASE WHEN ?5 THEN ?4 ELSE error_code END,
                         error_localized = CASE WHEN ?5 THEN ?6 ELSE error_localized END,
                     updated_at = {NOW} WHERE id = ?1"
                ),
                params![
                    id.0,
                    state.as_str(),
                    error.map(|e| e.message.as_str()),
                    error.map(|e| e.code.as_str()),
                    error.is_some(),
                    localized
                ],
            )?;
            Ok(())
        })
    }

    /// The replay lock of one account.
    fn account_lock(&self, account: &AccountId) -> Arc<tokio::sync::Mutex<()>> {
        let mut locks = self
            .replay_locks()
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        locks.entry(account.clone()).or_default().clone()
    }

    /// Replays one account's pending operations in enqueue order until none
    /// is left or one asks to be retried. Only one pass per account runs at
    /// a time; a concurrent call for the same account waits for the running
    /// one. Passes of different accounts run independently.
    ///
    /// Must be called from within a tokio runtime (database access runs on
    /// the blocking pool). Operations enqueued during the pass are picked up
    /// by the same pass.
    pub async fn replay_account<R: Replayer>(
        &self,
        account: &AccountId,
        replayer: &R,
        policy: ReplayPolicy,
    ) -> Result<ReplayReport> {
        let lock = self.account_lock(account);
        let _pass = lock.lock().await;
        let mut report = ReplayReport::default();
        let max = replayer.max_group().max(1);
        loop {
            // Puts the ops back to `pending` unless they are finished below:
            // the pass may be cancelled while `replay` runs, or `finish_op`
            // may fail. Otherwise they would stay `in_flight` until a restart.
            // It exists before the claim, so a pass cancelled while the claim
            // runs on the blocking pool leaves nothing claimed either.
            let claim = ClaimGuard {
                store: self,
                slot: Arc::default(),
            };
            let (claim_account, slot) = (account.clone(), Arc::clone(&claim.slot));
            let ops = self
                .call(move |s| {
                    let mut slot = lock_slot(&slot);
                    if slot.cancelled {
                        return Ok(Vec::new());
                    }
                    let ops = s.claim_next_group(&claim_account, max)?;
                    slot.ids.extend(ops.iter().map(|op| op.id));
                    Ok(ops)
                })
                .await?;
            if ops.is_empty() {
                break;
            }
            let outcomes = if ops.len() == 1 {
                vec![replayer.replay(&ops[0]).await]
            } else {
                replayer.replay_group(&ops).await
            };
            let mut deferred = false;
            for (index, op) in ops.iter().enumerate() {
                let id = op.id;
                let Some(outcome) = outcomes.get(index).cloned() else {
                    self.call(move |s| s.unclaim_op(id)).await?;
                    claim.finished(id);
                    continue;
                };
                let (state, error) = match outcome {
                    ReplayOutcome::Done => {
                        report.done.push(id);
                        (OpState::Done, None)
                    }
                    ReplayOutcome::Fail(err) => {
                        // The caller logs one line per pass (R8).
                        tracing::debug!(%id, error = %err, "operation failed permanently");
                        report.failed.push(id);
                        (OpState::Failed, Some(err))
                    }
                    ReplayOutcome::Retry(err) if op.attempts >= policy.max_attempts => {
                        tracing::debug!(%id, error = %err, attempts = op.attempts, "operation gave up after retries");
                        report.failed.push(id);
                        (OpState::Failed, Some(err))
                    }
                    ReplayOutcome::Retry(err) => {
                        tracing::debug!(%id, error = %err, "operation deferred");
                        if !deferred {
                            report.deferred.push(id);
                        }
                        deferred = true;
                        (OpState::Pending, Some(err))
                    }
                };
                self.call(move |s| s.finish_op(id, state, error.as_ref()))
                    .await?;
                claim.finished(id);
            }
            replayer.group_recorded().await;
            if deferred {
                break;
            }
        }
        Ok(report)
    }

    /// Replays the pending operations of every account: one
    /// [`Store::replay_account`] pass per account, run concurrently, so an
    /// account that is offline (retry) or slow does not hold up the others.
    /// The report lists all accounts' results (per-account order is kept;
    /// `deferred` has at most one operation per account). When a pass
    /// fails, the others still finish and the first error is returned.
    pub async fn replay_pending<R: Replayer>(
        &self,
        replayer: &R,
        policy: ReplayPolicy,
    ) -> Result<ReplayReport> {
        let accounts = self.call(Store::accounts_with_pending_ops).await?;
        let passes = accounts
            .iter()
            .map(|account| self.replay_account(account, replayer, policy));
        ReplayReport::merge(futures_util::future::join_all(passes).await)
    }
}

/// Operations claimed by a replay pass; see [`Store::replay_account`].
struct ClaimGuard<'a> {
    store: &'a Store,
    /// Shared with the claim running on the blocking pool, which holds the
    /// lock while it claims: the guard's drop waits for a running claim and
    /// puts its ops back, or stops a claim that has not started.
    slot: Arc<std::sync::Mutex<ClaimSlot>>,
}

/// What a [`ClaimGuard`] shares with its claim.
#[derive(Default)]
struct ClaimSlot {
    /// The claimed operations not finished yet.
    ids: Vec<OpId>,
    /// The pass was dropped: claim nothing more.
    cancelled: bool,
}

/// The slot, also after a panic elsewhere (it holds only ids and a flag).
fn lock_slot(slot: &std::sync::Mutex<ClaimSlot>) -> std::sync::MutexGuard<'_, ClaimSlot> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ClaimGuard<'_> {
    /// `id` is finished or unclaimed: nothing to put back.
    fn finished(&self, id: OpId) {
        lock_slot(&self.slot).ids.retain(|c| *c != id);
    }
}

impl Drop for ClaimGuard<'_> {
    fn drop(&mut self) {
        let mut slot = lock_slot(&self.slot);
        slot.cancelled = true;
        for id in std::mem::take(&mut slot.ids) {
            // A short, local write; fine to do synchronously here.
            match self.store.release_op(id) {
                Ok(()) => tracing::debug!(%id, "interrupted operation re-queued"),
                Err(err) => tracing::warn!(%id, %err, "cannot re-queue an interrupted operation"),
            }
        }
    }
}

/// Replay locks by account (see [`Store::replay_account`]).
pub(crate) type ReplayLocks = std::sync::Mutex<HashMap<AccountId, Arc<tokio::sync::Mutex<()>>>>;
