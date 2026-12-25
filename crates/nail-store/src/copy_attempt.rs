//! What a queued write records before it files a copy of a message on
//! another server (ADR 0285), so that a retry recognises the copy an earlier
//! attempt filed although its answer was lost.

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::queue::{OpId, WAITING_STATES};
use crate::store::Store;
use crate::util::SQL_NOW;

/// The state of the target just before the first attempt to file the copy.
/// Only a message that is newer than this can be the copy. Stored as JSON,
/// so variants and fields may only be added once released.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "target", rename_all = "kebab-case")]
pub enum CopyAttempt {
    /// An IMAP folder: the copy has a UID of at least `uid_next`, as long as
    /// the folder still has this UIDVALIDITY.
    Imap {
        /// The folder's UIDVALIDITY.
        uid_validity: u32,
        /// Its UIDNEXT.
        uid_next: u32,
    },
    /// A Gmail or Exchange account: a mark its engine made and alone
    /// understands (Gmail: the mailbox's history id; Exchange: the
    /// folder's delta cursor).
    Api {
        /// The mark.
        baseline: String,
    },
}

impl Store {
    /// Records `attempt` with a `pending` or `in_flight` operation. It must
    /// be stored before the copy is sent, and it stays through retries,
    /// restarts and [`Store::retry_failed_ops`] until
    /// [`Store::update_op`] replaces the operation. Returns whether the
    /// operation was still waiting.
    pub fn record_copy_attempt(&self, id: OpId, attempt: &CopyAttempt) -> Result<bool> {
        let json = serde_json::to_string(attempt)?;
        self.with_conn(|conn| {
            Ok(conn.execute(
                &format!(
                    "UPDATE op_queue SET copy_attempt = ?2, updated_at = {SQL_NOW}
                     WHERE id = ?1 AND state IN {WAITING_STATES}"
                ),
                params![id.0, json],
            )? > 0)
        })
    }
}
