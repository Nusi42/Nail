//! The four write queues seen as one (ADR 0285): message writes
//! (`op_queue`), folder changes, Gmail label changes and Exchange writes.
//! Each keeps its own table and operations; how an attempt ended and which
//! writes failed is the same for all of them.

use nail_api::{AccountId, ErrorCode, OpFailure, WriteQueue};
use rusqlite::{Connection, params};

use crate::error::Result;
use crate::queue::OpError;
use crate::store::Store;
use crate::util::SQL_NOW;

/// The table of a queue.
pub(crate) const fn queue_table(queue: WriteQueue) -> &'static str {
    match queue {
        WriteQueue::Message => "op_queue",
        WriteQueue::Folder => "folder_ops",
        WriteQueue::GmailLabel => "gmail_label_ops",
        WriteQueue::Exchange => "exchange_ops",
    }
}

/// How an attempt of a folder, label or Exchange write ended.
#[derive(Debug, Clone, Copy)]
pub(crate) enum AttemptEnd<'a> {
    Done,
    Retry(&'a OpError),
    Failed(&'a OpError),
}

/// Records how an attempt of row `row` ended: its state, one more attempt
/// and the error (a success clears it). For the queues without an in-flight
/// state (every one but [`WriteQueue::Message`]).
pub(crate) fn finish_attempt(
    conn: &Connection,
    queue: WriteQueue,
    row: i64,
    end: AttemptEnd<'_>,
) -> Result<()> {
    let (state, error) = match end {
        AttemptEnd::Done => ("done", None),
        AttemptEnd::Retry(error) => ("pending", Some(error)),
        AttemptEnd::Failed(error) => ("failed", Some(error)),
    };
    let localized = error
        .and_then(|e| e.localized.as_ref())
        .map(serde_json::to_string)
        .transpose()?;
    conn.execute(
        &format!(
            "UPDATE {} SET state = ?2, last_error = ?3, error_code = ?4, error_localized = ?5,
                 attempts = attempts + 1, updated_at = {SQL_NOW} WHERE id = ?1",
            queue_table(queue)
        ),
        params![
            row,
            state,
            error.map(|e| e.message.as_str()),
            error.map(|e| e.code.as_str()),
            localized
        ],
    )?;
    Ok(())
}

impl Store {
    /// The failed writes of every queue, of `account` or of all accounts
    /// (`None`), the newest failure first. A write that failed before its
    /// class was recorded reads as [`ErrorCode::Internal`].
    pub fn failed_writes(&self, account: Option<&AccountId>) -> Result<Vec<OpFailure>> {
        let account = account.map(AccountId::as_str);
        self.with_conn(|conn| {
            let mut failed: Vec<(i64, OpFailure)> = Vec::new();
            for queue in WriteQueue::ALL {
                let mut stmt = conn.prepare_cached(&format!(
                    "SELECT id, account_id, error_code, error_localized, last_error, updated_at
                     FROM {} WHERE state = 'failed' AND (?1 IS NULL OR account_id = ?1)",
                    queue_table(queue)
                ))?;
                let rows = stmt.query_map([account], |r| {
                    let row: i64 = r.get(0)?;
                    let failure = OpFailure {
                        op_id: queue.op_id(row),
                        queue,
                        account_id: AccountId(r.get(1)?),
                        // An unknown class (a newer build's) or text reads
                        // as none.
                        code: r
                            .get::<_, Option<String>>(2)?
                            .and_then(|c| ErrorCode::parse(&c))
                            .unwrap_or(ErrorCode::Internal),
                        localized: r
                            .get::<_, Option<String>>(3)?
                            .and_then(|json| serde_json::from_str(&json).ok()),
                        message: r.get(4)?,
                        failed_at: r.get(5)?,
                    };
                    Ok((row, failure))
                })?;
                for row in rows {
                    failed.push(row?);
                }
            }
            failed.sort_by(|(a, x), (b, y)| y.failed_at.cmp(&x.failed_at).then(b.cmp(a)));
            Ok(failed.into_iter().map(|(_, failure)| failure).collect())
        })
    }
}
