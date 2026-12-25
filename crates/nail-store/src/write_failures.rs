//! The four write queues seen as one (ADR 0285): message writes
//! (`op_queue`), folder changes, Gmail label changes and Exchange writes.
//! Each keeps its own table and operations; how an attempt ended, which
//! writes wait or failed, and the user's Retry and Dismiss are the same for
//! all of them.

use nail_api::{
    AccountId, ErrorCode, FolderId, MessageId, OpFailure, OpId, OpsAccountSummary, WriteQueue,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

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

/// The accounts and queues a Retry or Dismiss touched, each pair once.
pub type TouchedQueues = Vec<(AccountId, WriteQueue)>;

/// What [`Store::retry_failed_ops`] and [`Store::retry_failed_op`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RetriedOps {
    /// The operations that wait again, per queue ([`WriteQueue::ALL`]) the
    /// oldest first.
    pub op_ids: Vec<OpId>,
    /// Where they wait.
    pub queues: TouchedQueues,
}

/// What [`Store::dismiss_failed_ops`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DismissedOps {
    /// Failed operations deleted.
    pub count: usize,
    /// Folders whose contents changed (rows put back).
    pub folders: Vec<FolderId>,
    /// Messages whose row went, because the sync stores the server's message
    /// as a row of its own: the caller removes them from the search index.
    pub removed: Vec<MessageId>,
    /// Where they had failed (the accounts' next sync fetches the server's
    /// state again).
    pub queues: TouchedQueues,
}

fn touch(queues: &mut TouchedQueues, account: &AccountId, queue: WriteQueue) {
    if !queues.iter().any(|(a, q)| a == account && *q == queue) {
        queues.push((account.clone(), queue));
    }
}

/// The failed writes a Retry is for.
#[derive(Debug, Clone, Copy)]
enum Selection<'a> {
    /// Every one of an account, or of all accounts.
    Account(Option<&'a str>),
    /// One row.
    Row(i64),
}

/// The selected failed rows of `queue` with their accounts, oldest first.
fn failed_rows(
    tx: &Transaction<'_>,
    queue: WriteQueue,
    selection: Selection<'_>,
) -> Result<Vec<(i64, AccountId)>> {
    let (account, row) = match selection {
        Selection::Account(account) => (account, None),
        Selection::Row(row) => (None, Some(row)),
    };
    let mut stmt = tx.prepare_cached(&format!(
        "SELECT id, account_id FROM {} WHERE state = 'failed'
             AND (?1 IS NULL OR account_id = ?1) AND (?2 IS NULL OR id = ?2) ORDER BY id",
        queue_table(queue)
    ))?;
    let rows = stmt.query_map(params![account, row], |r| {
        Ok((r.get(0)?, AccountId(r.get(1)?)))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Puts the selected failed writes of `queue` back to `pending`, attempts
/// reset, and shows their change locally again.
fn retry_in(
    tx: &Transaction<'_>,
    queue: WriteQueue,
    selection: Selection<'_>,
    retried: &mut RetriedOps,
) -> Result<()> {
    let rows = failed_rows(tx, queue, selection)?;
    let mut requeue = tx.prepare_cached(&format!(
        "UPDATE {} SET state = 'pending', attempts = 0, updated_at = {SQL_NOW} WHERE id = ?1",
        queue_table(queue)
    ))?;
    for (row, account) in rows {
        // Before the state changes: only writes that already waited hide it.
        match queue {
            // A failed message write keeps its local change; a folder change
            // makes none before the server confirmed it.
            WriteQueue::Message | WriteQueue::Folder => {}
            WriteQueue::GmailLabel => crate::gmail::reapply_label_op_in(tx, row)?,
            WriteQueue::Exchange => crate::exchange::reapply_op_in(tx, row)?,
        }
        requeue.execute([row])?;
        retried.op_ids.push(queue.op_id(row));
        touch(&mut retried.queues, &account, queue);
    }
    Ok(())
}

/// Runs `apply` in a savepoint: a local change that is not possible any
/// more (its target is gone, its name is taken) is undone and left out; the
/// queued write itself decides at the server.
pub(crate) fn apply_if_possible(
    tx: &Transaction<'_>,
    apply: impl FnOnce() -> Result<()>,
) -> Result<()> {
    tx.execute_batch("SAVEPOINT local_change")?;
    if let Err(err) = apply() {
        tracing::debug!(%err, "a retried write changes nothing locally");
        tx.execute_batch("ROLLBACK TO local_change")?;
    }
    tx.execute_batch("RELEASE local_change")?;
    Ok(())
}

/// The failures of `queue`, the newest first, at most `limit`.
fn failures_in(
    conn: &Connection,
    queue: WriteQueue,
    account: Option<&str>,
    limit: Option<u32>,
) -> Result<Vec<(i64, OpFailure)>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT id, account_id, error_code, error_localized, last_error, updated_at
         FROM {} WHERE state = 'failed' AND (?1 IS NULL OR account_id = ?1)
         ORDER BY updated_at DESC, id DESC LIMIT ?2",
        queue_table(queue)
    ))?;
    // A negative limit is none.
    let limit = limit.map_or(-1, i64::from);
    let rows = stmt.query_map(params![account, limit], |r| {
        let row: i64 = r.get(0)?;
        let failure = OpFailure {
            op_id: queue.op_id(row),
            queue,
            account_id: AccountId(r.get(1)?),
            // An unknown class (a newer build's) or text reads as none.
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
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

impl Store {
    /// The write queues per account (ADRs 0230, 0285): the `pending`,
    /// `in_flight` (message writes only) and `failed` writes of every
    /// queue. Accounts in the order of their oldest such write; accounts
    /// with none are left out. `done` writes are not counted.
    pub fn write_queue_counts(&self) -> Result<Vec<OpsAccountSummary>> {
        let open: Vec<String> = WriteQueue::ALL
            .into_iter()
            .map(|queue| {
                format!(
                    "SELECT account_id, created_at, state FROM {} WHERE state <> 'done'",
                    queue_table(queue)
                )
            })
            .collect();
        self.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(&format!(
                "SELECT account_id, SUM(state = 'pending'), SUM(state = 'in_flight'),
                     SUM(state = 'failed')
                 FROM ({}) GROUP BY account_id ORDER BY MIN(created_at), account_id",
                open.join(" UNION ALL ")
            ))?;
            let rows = stmt.query_map([], |r| {
                Ok(OpsAccountSummary {
                    account_id: AccountId(r.get(0)?),
                    pending: r.get(1)?,
                    in_flight: r.get(2)?,
                    failed: r.get(3)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// The failed writes of every queue, of `account` or of all accounts
    /// (`None`), the newest failure first. A write that failed before its
    /// class was recorded reads as [`ErrorCode::Internal`].
    pub fn failed_writes(&self, account: Option<&AccountId>) -> Result<Vec<OpFailure>> {
        self.newest_failures(account, None)
    }

    /// The newest of [`Store::failed_writes`] over all accounts.
    pub fn newest_failed_write(&self) -> Result<Option<OpFailure>> {
        Ok(self.newest_failures(None, Some(1))?.into_iter().next())
    }

    /// The failures of every queue, at most `per_queue` of each.
    fn newest_failures(
        &self,
        account: Option<&AccountId>,
        per_queue: Option<u32>,
    ) -> Result<Vec<OpFailure>> {
        let account = account.map(AccountId::as_str);
        self.with_conn(|conn| {
            let mut failed: Vec<(i64, OpFailure)> = Vec::new();
            for queue in WriteQueue::ALL {
                failed.extend(failures_in(conn, queue, account, per_queue)?);
            }
            failed.sort_by(|(a, x), (b, y)| y.failed_at.cmp(&x.failed_at).then(b.cmp(a)));
            Ok(failed.into_iter().map(|(_, failure)| failure).collect())
        })
    }

    /// The account of a queued write; `None` when there is no such row.
    pub fn write_account(&self, queue: WriteQueue, row: i64) -> Result<Option<AccountId>> {
        self.with_conn(|conn| {
            Ok(conn
                .query_row(
                    &format!(
                        "SELECT account_id FROM {} WHERE id = ?1",
                        queue_table(queue)
                    ),
                    [row],
                    |r| Ok(AccountId(r.get(0)?)),
                )
                .optional()?)
        })
    }

    /// Puts every failed write of `account` (of all accounts when `None`)
    /// in every queue back to `pending`, attempt counters reset, each in its
    /// old place in the queue. The local change of a label or Exchange write
    /// is shown again.
    pub fn retry_failed_ops(&self, account: Option<&AccountId>) -> Result<RetriedOps> {
        let selection = Selection::Account(account.map(AccountId::as_str));
        self.with_tx(|tx| {
            let mut retried = RetriedOps::default();
            for queue in WriteQueue::ALL {
                retry_in(tx, queue, selection, &mut retried)?;
            }
            Ok(retried)
        })
    }

    /// [`Store::retry_failed_ops`] of one write; nothing is retried when it
    /// has not failed.
    pub fn retry_failed_op(&self, queue: WriteQueue, row: i64) -> Result<RetriedOps> {
        self.with_tx(|tx| {
            let mut retried = RetriedOps::default();
            retry_in(tx, queue, Selection::Row(row), &mut retried)?;
            Ok(retried)
        })
    }

    /// Deletes the failed writes of `account` (of all accounts when `None`)
    /// in every queue: the user dismissed them. Their local side is undone
    /// or left to the next sync, so that it ends equal to the server's:
    ///
    /// * a move or delete of a message is undone; when its row is gone or
    ///   stands for a copy that was filed, the row stays as it is and the
    ///   message left at the source is fetched again
    ///   ([`Store::refetch_uids`], [`Store::remote_refetches`]),
    /// * a folder change made none,
    /// * a label created only here goes with its tag; a changed or deleted
    ///   one comes back with the next label list,
    /// * an Exchange write was undone when it failed, or its record is
    ///   replaced by the next read of the settings.
    pub fn dismiss_failed_ops(&self, account: Option<&AccountId>) -> Result<DismissedOps> {
        let account = account.map(AccountId::as_str);
        self.with_tx(|tx| {
            let mut dismissed = DismissedOps::default();
            for queue in WriteQueue::ALL {
                let accounts = match queue {
                    WriteQueue::Message => {
                        let (accounts, undone) =
                            crate::queue::dismiss_failed_messages_in(tx, account)?;
                        dismissed.folders = undone.folders;
                        dismissed.removed = undone.removed;
                        accounts
                    }
                    WriteQueue::GmailLabel => {
                        crate::gmail::dismiss_failed_label_ops_in(tx, account)?
                    }
                    WriteQueue::Folder | WriteQueue::Exchange => delete_failed(tx, queue, account)?,
                };
                dismissed.count += accounts.len();
                for account in &accounts {
                    touch(&mut dismissed.queues, account, queue);
                }
            }
            Ok(dismissed)
        })
    }
}

/// Deletes the failed rows of `queue`; their accounts (one entry each).
pub(crate) fn delete_failed(
    tx: &Transaction<'_>,
    queue: WriteQueue,
    account: Option<&str>,
) -> Result<Vec<AccountId>> {
    let accounts = failed_rows(tx, queue, Selection::Account(account))?
        .into_iter()
        .map(|(_, account)| account)
        .collect();
    tx.execute(
        &format!(
            "DELETE FROM {} WHERE state = 'failed' AND (?1 IS NULL OR account_id = ?1)",
            queue_table(queue)
        ),
        [account],
    )?;
    Ok(accounts)
}
