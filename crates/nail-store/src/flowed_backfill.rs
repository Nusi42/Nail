//! The flowed preview backfill's marker (R14, ADR 0278).
//!
//! R13 (ADR 0277) decodes `text/plain; format=flowed` bodies in `nail-mime`,
//! but previews and search entries of mail stored before it keep their
//! hard-wrapped text. The core's start-up maintenance rebuilds them once
//! from the stored bodies (`nail-core` `ingest`, run from
//! `search::run_maintenance` after the facts backfill of ADR 0272); this
//! marker records that the pass ran to its end, so later starts skip it.
//! Mail stored since R13 got the decoded text when it was stored.

use nail_api::{AccountId, MessageId};
use rusqlite::params;

use crate::blob::BlobHash;
use crate::error::Result;
use crate::store::Store;

/// A stored message the flowed preview backfill reads
/// ([`Store::messages_with_bodies`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPreview {
    /// The row's position: the next batch starts after it.
    pub rowid: i64,
    /// The message.
    pub message_id: MessageId,
    /// Its account (for the search entry).
    pub account_id: AccountId,
    /// Its raw mail.
    pub blob_hash: BlobHash,
    /// The preview as stored.
    pub preview: String,
}

/// The setting that records a complete flowed preview backfill (a
/// store-internal marker, not a user setting).
const FLOWED_PREVIEWS_BACKFILLED_KEY: &str = "mail.flowed-previews-backfilled";

/// The setting that records the last row of the flowed preview backfill's
/// last finished batch (a store-internal resume point).
const FLOWED_PREVIEWS_RESUME_KEY: &str = "mail.flowed-previews-resume";

impl Store {
    /// Whether the flowed preview backfill ran to its end.
    pub fn flowed_previews_backfilled(&self) -> Result<bool> {
        Ok(self
            .setting::<bool>(FLOWED_PREVIEWS_BACKFILLED_KEY)?
            .unwrap_or(false))
    }

    /// Records that the flowed preview backfill ran to its end: later
    /// starts skip it.
    pub fn mark_flowed_previews_backfilled(&self) -> Result<()> {
        self.set_setting(FLOWED_PREVIEWS_BACKFILLED_KEY, &true)
    }

    /// The row after which the flowed preview backfill goes on: the last
    /// row of its last finished batch (0 = from the start).
    pub fn flowed_previews_resume(&self) -> Result<i64> {
        Ok(self
            .setting::<i64>(FLOWED_PREVIEWS_RESUME_KEY)?
            .unwrap_or(0))
    }

    /// Records that the flowed preview backfill finished every row up to
    /// `rowid`: the next start goes on after it.
    pub fn set_flowed_previews_resume(&self, rowid: i64) -> Result<()> {
        self.set_setting(FLOWED_PREVIEWS_RESUME_KEY, &rowid)
    }

    /// Up to `limit` messages with their body stored (not headers-only),
    /// after row `after`, in row order: the backfill's batches.
    pub fn messages_with_bodies(&self, after: i64, limit: u32) -> Result<Vec<StoredPreview>> {
        self.body_rows_after("", after, limit)
    }

    /// Up to `limit` messages with their body stored (not headers-only)
    /// after row `after` (0 = from the start) that also meet `condition`
    /// (an SQL condition starting with `AND`, or empty), in row order.
    /// Paging by row lets a caller move past a row whose blob is missing.
    pub(crate) fn body_rows_after(
        &self,
        condition: &str,
        after: i64,
        limit: u32,
    ) -> Result<Vec<StoredPreview>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(&format!(
                "SELECT rowid, id, account_id, blob_hash, nail_open('messages.preview', preview)
                 FROM messages
                 WHERE rowid > ?1 AND blob_hash IS NOT NULL AND body_state <> 'headers-only'
                   {condition}
                 ORDER BY rowid LIMIT ?2"
            ))?;
            let rows = stmt
                .query_map(params![after, limit], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows.into_iter()
                .map(|(rowid, id, account, hash, preview)| {
                    Ok(StoredPreview {
                        rowid,
                        message_id: MessageId(id),
                        account_id: AccountId(account),
                        blob_hash: BlobHash::parse(&hash)?,
                        preview,
                    })
                })
                .collect()
        })
    }

    /// Replaces the previews of messages (`(message, preview)`); returns
    /// how many rows changed.
    pub fn set_message_previews(&self, previews: &[(MessageId, String)]) -> Result<usize> {
        self.with_tx(|tx| {
            let mut stmt = tx.prepare_cached(
                "UPDATE messages SET preview = nail_seal('messages.preview', ?2) WHERE id = ?1",
            )?;
            let mut written = 0;
            for (id, preview) in previews {
                written += stmt.execute(params![id.as_str(), preview])?;
            }
            Ok(written)
        })
    }
}

#[cfg(test)]
mod tests {
    use nail_api::{MessageSummary, testing};

    use crate::{BlobHash, Store, StoredMessage};

    #[test]
    fn previews_are_read_in_batches_and_replaced() {
        let store = crate::test_store::exchange_store();
        // Two rows with a body, one with headers only (no blob).
        for (id, body) in [("a", Some(b"a".as_slice())), ("b", None), ("c", Some(b"c"))] {
            let mut message = StoredMessage::new(MessageSummary {
                preview: format!("old {id}"),
                headers_only: body.is_none(),
                ..testing::summary(id, "work", "x-inbox")
            });
            message.blob_hash = body.map(BlobHash::of);
            store.upsert_message(&message).unwrap();
        }
        let first = store.messages_with_bodies(0, 1).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].message_id.as_str(), "a");
        assert_eq!(first[0].account_id.as_str(), "work");
        assert_eq!(first[0].preview, "old a");
        let rest = store.messages_with_bodies(first[0].rowid, 10).unwrap();
        let ids: Vec<&str> = rest.iter().map(|m| m.message_id.as_str()).collect();
        assert_eq!(ids, ["c"], "the headers-only row is left out");
        assert_eq!(
            store
                .set_message_previews(&[("c".into(), "Decoded paragraph".into())])
                .unwrap(),
            1
        );
        assert_eq!(
            store.get_message(&"c".into()).unwrap().summary.preview,
            "Decoded paragraph"
        );
    }

    #[test]
    fn the_marker_is_set_once_and_kept() {
        let store = Store::open_in_memory().unwrap();
        assert!(!store.flowed_previews_backfilled().unwrap());
        store.mark_flowed_previews_backfilled().unwrap();
        assert!(store.flowed_previews_backfilled().unwrap());
    }

    #[test]
    fn the_resume_point_starts_at_zero_and_is_kept() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.flowed_previews_resume().unwrap(), 0);
        store.set_flowed_previews_resume(42).unwrap();
        assert_eq!(store.flowed_previews_resume().unwrap(), 42);
    }
}
