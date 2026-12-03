//! Schema v30 (R12, ADR 0272): the tag line's facts of each message
//! (`nail_api::SummaryFacts`), stored so the list never loads a message for
//! them.
//!
//! * `attachment_count` — the reader's attachments; `NULL` = not known yet
//!   (rows from before v30, headers-only rows without a structure);
//! * `invitation` — the iTIP method's wire name (`request`, `cancel`, …) of
//!   the calendar part; `NULL` = none;
//! * `warning` — the `SummaryWarning` wire name (`link`, `sender`,
//!   `attachment`); `NULL` = none.
//!
//! Every message write carries them ([`crate::StoredMessage`]'s summary,
//! [`Store::attach_body`] for a body fetched on demand); a headers-only
//! resync of a row that has its body keeps the facts the body gave.
//!
//! **Rows stored before v30** stay `NULL` after the migration (SQL cannot
//! parse MIME): the core's start-up maintenance parses the stored bodies of
//! such rows again ([`Store::messages_missing_facts`],
//! [`Store::set_summary_facts`]), and a row with only its headers gets its
//! facts when its body arrives. Until then the row shows no facts, as it
//! did before. The pass runs until it is complete once
//! ([`Store::facts_backfilled`], [`Store::mark_facts_backfilled`]): rows
//! stored since then got their facts when they were stored, and a row whose
//! facts stay unknown (encrypted mail keeps `attachment_count` `NULL`) is
//! not parsed again at every start.

use nail_api::scheduling::ItipMethod;
use nail_api::security::SummaryWarning;
use nail_api::{MessageId, SummaryFacts};
use rusqlite::{Row, params};

use crate::blob::BlobHash;
use crate::error::Result;
use crate::store::Store;

/// The v30 migration.
pub(crate) const V30: &str = "
ALTER TABLE messages ADD COLUMN attachment_count INTEGER;
ALTER TABLE messages ADD COLUMN invitation TEXT;
ALTER TABLE messages ADD COLUMN warning TEXT;
";

/// The setting that records a complete facts backfill (a store-internal
/// marker, not a user setting).
const FACTS_BACKFILLED_KEY: &str = "mail.summary-facts-backfilled";

/// The facts as their column values.
pub(crate) struct FactValues {
    pub(crate) attachment_count: Option<u32>,
    pub(crate) invitation: Option<String>,
    pub(crate) warning: Option<&'static str>,
}

/// The column values of `facts`.
pub(crate) fn fact_values(facts: &SummaryFacts) -> FactValues {
    FactValues {
        attachment_count: facts.attachment_count,
        invitation: facts.invitation.and_then(invitation_name),
        warning: facts.warning.map(SummaryWarning::as_str),
    }
}

/// The wire name of an iTIP method (its serde name).
fn invitation_name(method: ItipMethod) -> Option<String> {
    match serde_json::to_value(method) {
        Ok(serde_json::Value::String(name)) => Some(name),
        _ => None,
    }
}

/// The iTIP method of a wire name; an unknown one (a newer build's) reads
/// as none.
fn invitation_of(name: String) -> Option<ItipMethod> {
    serde_json::from_value(serde_json::Value::String(name)).ok()
}

/// Reads the facts selected as `attachment_count, invitation, warning`
/// (part of [`crate::mail::MESSAGE_COLS`]) starting at column `start`.
/// Values this build does not know (written by a newer one) read as none.
pub(crate) fn facts_from_row(row: &Row<'_>, start: usize) -> rusqlite::Result<SummaryFacts> {
    Ok(SummaryFacts {
        attachment_count: row.get(start)?,
        invitation: row
            .get::<_, Option<String>>(start + 1)?
            .and_then(invitation_of),
        warning: row
            .get::<_, Option<String>>(start + 2)?
            .as_deref()
            .and_then(SummaryWarning::parse),
    })
}

/// A message's facts as [`Store::set_summary_facts`] writes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageFacts {
    /// The message.
    pub message_id: MessageId,
    /// Whether it has an attachment the reader lists
    /// (`MessageSummary::has_attachments`).
    pub has_attachments: bool,
    /// Its tag line's facts.
    pub facts: SummaryFacts,
}

impl Store {
    /// Up to `limit` messages after `after` (a `rowid`, 0 = from the start)
    /// that have their body stored but no facts yet (stored before schema
    /// v30), with their `rowid` and blob, in `rowid` order: what the core
    /// parses again to fill them ([`Store::set_summary_facts`]). Paging by
    /// `rowid` lets the caller move past a row whose blob is missing.
    pub fn messages_missing_facts(
        &self,
        after: i64,
        limit: u32,
    ) -> Result<Vec<(i64, MessageId, BlobHash)>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT rowid, id, blob_hash FROM messages
                 WHERE rowid > ?1 AND attachment_count IS NULL AND blob_hash IS NOT NULL
                   AND body_state <> 'headers-only'
                 ORDER BY rowid LIMIT ?2",
            )?;
            let rows = stmt
                .query_map(params![after, limit], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows.into_iter()
                .map(|(rowid, id, hash)| Ok((rowid, MessageId(id), BlobHash::parse(&hash)?)))
                .collect()
        })
    }

    /// Whether the facts backfill of rows stored before schema v30 ran to
    /// its end once.
    pub fn facts_backfilled(&self) -> Result<bool> {
        Ok(self.setting::<bool>(FACTS_BACKFILLED_KEY)?.unwrap_or(false))
    }

    /// Records that the facts backfill ran to its end: later starts skip
    /// it.
    pub fn mark_facts_backfilled(&self) -> Result<()> {
        self.set_setting(FACTS_BACKFILLED_KEY, &true)
    }

    /// Writes the facts (and `has_attachments`) of messages parsed again
    /// from their bodies, in one transaction. Only rows that still have no
    /// facts are written: a sync that stored the message meanwhile wins.
    /// Returns how many rows were written.
    pub fn set_summary_facts(&self, facts: &[MessageFacts]) -> Result<usize> {
        self.with_tx(|tx| {
            let mut stmt = tx.prepare_cached(
                "UPDATE messages SET has_attachments = ?2, attachment_count = ?3,
                     invitation = ?4, warning = ?5
                 WHERE id = ?1 AND attachment_count IS NULL",
            )?;
            let mut written = 0;
            for m in facts {
                let v = fact_values(&m.facts);
                written += stmt.execute(params![
                    m.message_id.as_str(),
                    m.has_attachments,
                    v.attachment_count,
                    v.invitation,
                    v.warning,
                ])?;
            }
            Ok(written)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invitation_names_round_trip() {
        for method in ItipMethod::ALL {
            let name = invitation_name(method).unwrap();
            assert_eq!(invitation_of(name), Some(method));
        }
        assert_eq!(
            invitation_name(ItipMethod::DeclineCounter).as_deref(),
            Some("decline-counter")
        );
        assert_eq!(invitation_of("shout".to_owned()), None);
    }
}
