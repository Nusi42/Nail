//! Body-less messages and on-demand bodies (M2c WP53; sync policies of
//! ADR 0043).
//!
//! A folder synced "headers only" (or "recent N days" for older mail)
//! stores its messages with only the header block as their blob and
//! `body_state = 'headers-only'`; the summaries say so
//! (`MessageSummary::headers_only`). Opening one fetches the body from the
//! server and attaches it ([`Store::attach_body`], state `on-demand`); a
//! policy that keeps fewer bodies later detaches them again
//! ([`Store::detach_body`]).
//!
//! These are sync-side writes, like the rest of the message CRUD: the
//! server already has the mail, nothing is replayed.

use nail_api::sync::BodyState;
use nail_api::{AccountId, FolderId, MessageId, SummaryFacts};
use rusqlite::{OptionalExtension, Transaction, params};
use std::collections::BTreeMap;

use crate::blob::BlobHash;
use crate::error::{Error, Result};
use crate::exchange::{RemoteExtras, apply_remote_extras_in};
use crate::mail::{MergeOutcome, MergeReport, SyncedMessage, upsert_message_in_tx};
use crate::store::Store;
use crate::summary_facts::{fact_values, facts_from_row};

/// What the core needs to fetch one message's body from the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyFetchTarget {
    /// The message.
    pub message_id: MessageId,
    /// Its account.
    pub account_id: AccountId,
    /// Its folder.
    pub folder_id: FolderId,
    /// The folder's server path.
    pub folder_path: String,
    /// Its UID in the folder; `None` for a message without one (local
    /// only, or moved and not resynced yet), which cannot be fetched.
    pub uid: Option<u32>,
    /// Where the body is now.
    pub state: BodyState,
}

/// A message whose body is stored, for trimming bodies outside a policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBody {
    /// The message.
    pub message_id: MessageId,
    /// Its blob (the full raw message).
    pub blob_hash: BlobHash,
    /// Where the body is (`synced` or `on-demand`).
    pub state: BodyState,
}

/// A stored row as the sync-side merge reads it before writing.
struct Existing {
    state: String,
    hash: Option<String>,
    size: Option<i64>,
    has_attachments: bool,
    facts: SummaryFacts,
}

fn parse_state(text: &str) -> Result<BodyState> {
    BodyState::parse(text).ok_or_else(|| Error::InvalidData(format!("unknown body state {text:?}")))
}

/// A message's body state and blob.
fn body_of(tx: &Transaction<'_>, id: &MessageId) -> Result<(String, Option<String>)> {
    tx.query_row(
        "SELECT body_state, blob_hash FROM messages WHERE id = ?1",
        [id.as_str()],
        |r| r.try_into(),
    )
    .optional()?
    .ok_or_else(|| Error::not_found("message", id))
}

impl Store {
    /// The sync-side merge ([`Store::merge_messages`]) for messages fetched
    /// with `state`:
    ///
    /// * [`BodyState::Synced`]: full messages; every row becomes `synced`
    ///   (also one that had only its headers before: the policy now keeps
    ///   its body).
    /// * [`BodyState::HeadersOnly`]: the blob is the header block. New rows
    ///   and rows without a body become `headers-only`; a row that already
    ///   has its body (synced before, or fetched on demand) **keeps its
    ///   blob and state** — a resync never throws a downloaded body away.
    /// * [`BodyState::OnDemand`] is refused: bodies fetched on demand are
    ///   attached with [`Store::attach_body`].
    pub fn merge_with_body_state(
        &self,
        messages: &[SyncedMessage],
        state: BodyState,
    ) -> Result<MergeReport> {
        self.merge_with_remote(messages, state, &BTreeMap::new())
    }

    /// [`Store::merge_with_body_state`], and in the same transaction the
    /// API engine's extras per message (server id, Exchange data): a reader
    /// never sees one of these messages without them. Extras apply to
    /// skipped messages too (a pending move owns their place, not their
    /// server id). Extras for ids outside `messages` are ignored.
    pub fn merge_with_remote(
        &self,
        messages: &[SyncedMessage],
        state: BodyState,
        extras: &BTreeMap<MessageId, RemoteExtras>,
    ) -> Result<MergeReport> {
        if state == BodyState::OnDemand {
            return Err(Error::InvalidData(
                "bodies fetched on demand are attached with attach_body".to_owned(),
            ));
        }
        self.with_tx(|tx| {
            let mut report = MergeReport::default();
            for m in messages {
                let mut message = m.message.clone();
                let existing: Option<Existing> = tx
                    .prepare_cached(
                        "SELECT m.body_state, m.blob_hash, m.size, m.has_attachments,
                             m.attachment_count, m.invitation, m.warning
                         FROM messages m WHERE m.id = ?1",
                    )?
                    .query_row([message.summary.id.as_str()], |r| {
                        Ok(Existing {
                            state: r.get(0)?,
                            hash: r.get(1)?,
                            size: r.get(2)?,
                            has_attachments: r.get(3)?,
                            facts: facts_from_row(r, 4)?,
                        })
                    })
                    .optional()?;
                let keep_body = state == BodyState::HeadersOnly
                    && existing
                        .as_ref()
                        .is_some_and(|e| e.state != BodyState::HeadersOnly.as_str());
                let mut meta = m.meta.clone();
                if keep_body && let Some(existing) = &existing {
                    if let Some(hash) = &existing.hash {
                        message.blob_hash = Some(BlobHash::parse(hash)?);
                    }
                    // The size stays the full message's, not the headers'.
                    if let Some(meta) = &mut meta {
                        meta.size = existing.size.map(i64::cast_unsigned);
                    }
                    // So do the attachments and the tag line's facts (R12):
                    // the header block can only guess them.
                    message.summary.has_attachments = existing.has_attachments;
                    message.summary.facts = existing.facts.clone();
                }
                match upsert_message_in_tx(tx, &message, meta.as_ref())? {
                    MergeOutcome::Written => report.written += 1,
                    MergeOutcome::Adjusted => {
                        report.written += 1;
                        report.kept_local.push(message.summary.id.clone());
                    }
                    MergeOutcome::Skipped => {
                        report.skipped.push(message.summary.id.clone());
                        if let Some(extra) = extras.get(&message.summary.id) {
                            apply_remote_extras_in(tx, &message.summary.id, extra)?;
                        }
                        continue;
                    }
                }
                if let Some(extra) = extras.get(&message.summary.id) {
                    apply_remote_extras_in(tx, &message.summary.id, extra)?;
                }
                if !keep_body {
                    tx.prepare_cached("UPDATE messages SET body_state = ?2 WHERE id = ?1")?
                        .execute(params![message.summary.id.as_str(), state.as_str()])?;
                }
            }
            Ok(report)
        })
    }

    /// Attaches a body fetched on demand: the message's blob becomes the
    /// full raw message `blob` (already written to the blob store) of
    /// `size` bytes. A `headers-only` message becomes `on-demand`; a
    /// message that had its body keeps its state. Returns the blob it had
    /// before (the header block), for [`Store::remove_unreferenced_blobs`];
    /// `None` when there was none or it is unchanged. `has_attachments` is
    /// what the full message says (R8): a header block can only guess it;
    /// so are the tag line's `facts` (R12, ADR 0272).
    pub fn attach_body(
        &self,
        id: &MessageId,
        blob: &BlobHash,
        size: u64,
        has_attachments: bool,
        facts: &SummaryFacts,
    ) -> Result<Option<BlobHash>> {
        let size = i64::try_from(size)
            .map_err(|_| Error::InvalidData(format!("size {size} too large")))?;
        self.with_tx(|tx| {
            let (state, old) = body_of(tx, id)?;
            let state = match parse_state(&state)? {
                BodyState::HeadersOnly => BodyState::OnDemand,
                other => other,
            };
            let facts = fact_values(facts);
            tx.execute(
                "UPDATE messages SET blob_hash = ?2, size = ?3, body_state = ?4,
                     has_attachments = ?5, attachment_count = ?6, invitation = ?7,
                     warning = ?8 WHERE id = ?1",
                params![
                    id.as_str(),
                    blob.as_str(),
                    size,
                    state.as_str(),
                    has_attachments,
                    facts.attachment_count,
                    facts.invitation,
                    facts.warning,
                ],
            )?;
            old.map(|h| BlobHash::parse(&h))
                .transpose()
                .map(|old| old.filter(|h| h != blob))
        })
    }

    /// Drops a stored body again (a policy that keeps fewer bodies): the
    /// blob becomes `headers` (the header block, already in the blob store)
    /// and the state `headers-only`. Returns the full message's blob for
    /// [`Store::remove_unreferenced_blobs`]; `None` when the message had no
    /// body to drop.
    pub fn detach_body(&self, id: &MessageId, headers: &BlobHash) -> Result<Option<BlobHash>> {
        self.with_tx(|tx| {
            let (state, old) = body_of(tx, id)?;
            if parse_state(&state)? == BodyState::HeadersOnly {
                return Ok(None);
            }
            tx.execute(
                "UPDATE messages SET blob_hash = ?2, body_state = 'headers-only' WHERE id = ?1",
                params![id.as_str(), headers.as_str()],
            )?;
            old.map(|h| BlobHash::parse(&h))
                .transpose()
                .map(|old| old.filter(|h| h != headers))
        })
    }

    /// Where to fetch the bodies of `ids` from: the messages among them
    /// whose body is not stored (`headers-only`), with folder path and UID,
    /// in the order given. Unknown ids and messages with a body are left
    /// out.
    pub fn body_fetch_targets(&self, ids: &[MessageId]) -> Result<Vec<BodyFetchTarget>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT m.account_id, m.folder_id, f.path, m.uid, m.body_state
                 FROM messages m JOIN folders f ON f.id = m.folder_id
                 WHERE m.id = ?1 AND m.body_state = 'headers-only'",
            )?;
            let mut out = Vec::new();
            for id in ids {
                let row = stmt
                    .query_row([id.as_str()], |r| {
                        <(String, String, String, Option<u32>, String)>::try_from(r)
                    })
                    .optional()?;
                if let Some((account, folder, path, uid, state)) = row {
                    out.push(BodyFetchTarget {
                        message_id: id.clone(),
                        account_id: AccountId(account),
                        folder_id: FolderId(folder),
                        folder_path: path,
                        uid,
                        state: parse_state(&state)?,
                    });
                }
            }
            Ok(out)
        })
    }

    /// Messages of a folder dated before `cutoff` (Unix seconds) whose body
    /// is stored (`synced` or `on-demand`), oldest first: what a "recent N
    /// days" policy no longer keeps once they age out.
    pub fn bodies_before(
        &self,
        folder: &FolderId,
        cutoff: i64,
        limit: u32,
    ) -> Result<Vec<StoredBody>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT id, blob_hash, body_state FROM messages
                 WHERE folder_id = ?1 AND body_state != 'headers-only'
                   AND blob_hash IS NOT NULL AND date_sort < ?2
                 ORDER BY date_sort, id LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![folder.as_str(), cutoff, limit], |r| {
                <(String, String, String)>::try_from(r)
            })?;
            let mut out = Vec::new();
            for row in rows {
                let (id, hash, state) = row?;
                out.push(StoredBody {
                    message_id: MessageId(id),
                    blob_hash: BlobHash::parse(&hash)?,
                    state: parse_state(&state)?,
                });
            }
            Ok(out)
        })
    }

    /// How many messages of a folder have no stored body.
    pub fn headers_only_count(&self, folder: &FolderId) -> Result<u32> {
        self.with_conn(|conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM messages WHERE folder_id = ?1 AND body_state = 'headers-only'",
                [folder.as_str()],
                |r| r.get(0),
            )?)
        })
    }
}
