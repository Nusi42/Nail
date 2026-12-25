//! The real state of the write queues (ADRs 0230, 0285: message writes,
//! folder changes, Gmail label changes, Exchange writes): the summary the
//! status bar shows ([`Request::GetOpsSummary`]), the coalesced
//! [`Event::OpsChanged`] that replaces one event per operation, and the
//! Retry / Dismiss of failed writes.
//!
//! [`Request::GetOpsSummary`]: nail_api::Request::GetOpsSummary

use std::time::{Duration, Instant};

use nail_api::exchange::ExchangeArea;
use nail_api::{AccountId, ApiError, ErrorCode, Event, OpId, OpsSummary, WriteQueue};
use nail_store::{RetriedOps, TouchedQueues};

use crate::error::Result;
use crate::service::Service;

/// Shortest time between two [`Event::OpsChanged`] sent while a replay pass
/// runs ([`Service::ops_changed_throttled`]); the pass's end always sends
/// one.
pub(crate) const OPS_CHANGED_INTERVAL: Duration = Duration::from_millis(250);

impl Service {
    /// The queues' state now: counts per account and in total, and the
    /// newest failure with the class and user-facing text recorded for it.
    pub async fn ops_summary(&self) -> Result<OpsSummary> {
        let (accounts, newest_failure) = self
            .inner
            .store
            .call(|s| Ok((s.write_queue_counts()?, s.newest_failed_write()?)))
            .await?;
        Ok(OpsSummary::from_accounts(accounts, newest_failure))
    }

    /// Sends [`Event::OpsChanged`] with the summary now and returns it.
    /// Calls are serialized, so summaries go out in the order they were
    /// read.
    pub(crate) async fn broadcast_ops_changed(&self) -> Option<OpsSummary> {
        self.send_ops_changed(None).await
    }

    /// [`Self::broadcast_ops_changed`] unless one went out less than
    /// [`OPS_CHANGED_INTERVAL`] ago (a replay pass of single operations).
    pub(crate) async fn ops_changed_throttled(&self) {
        self.send_ops_changed(Some(OPS_CHANGED_INTERVAL)).await;
    }

    async fn send_ops_changed(&self, min_gap: Option<Duration>) -> Option<OpsSummary> {
        let mut last = self.inner.ops_events.lock().await;
        if let (Some(gap), Some(at)) = (min_gap, *last)
            && at.elapsed() < gap
        {
            return None;
        }
        match self.ops_summary().await {
            Ok(summary) => {
                self.broadcast(Event::OpsChanged {
                    summary: summary.clone(),
                });
                *last = Some(Instant::now());
                Some(summary)
            }
            Err(err) => {
                tracing::warn!(%err, "cannot read the operation queue's summary");
                None
            }
        }
    }

    /// [`Self::broadcast_ops_changed`] from synchronous code (a task).
    pub(crate) fn spawn_ops_changed(&self) {
        let service = self.clone();
        tokio::spawn(async move {
            service.broadcast_ops_changed().await;
        });
    }

    /// `RetryOp`: puts one failed write of any queue back and replays it.
    pub(crate) async fn retry_op(&self, id: &OpId) -> Result<Vec<OpId>> {
        let not_found = || ApiError::not_found(format!("operation {id}"));
        let (queue, row) = WriteQueue::parse_op_id(id).ok_or_else(not_found)?;
        let store = &self.inner.store;
        if store
            .call(move |s| s.write_account(queue, row))
            .await?
            .is_none()
        {
            return Err(not_found().into());
        }
        let retried = store.call(move |s| s.retry_failed_op(queue, row)).await?;
        if retried.op_ids.is_empty() {
            return Err(ApiError::new(
                ErrorCode::Conflict,
                format!("operation {id} has not failed"),
            )
            .into());
        }
        Ok(self.replay_retried(retried).await)
    }

    /// `RetryFailedOps`: every failed write of `account` (or of all
    /// accounts) back into its queue.
    pub(crate) async fn retry_failed_ops(&self, account: Option<AccountId>) -> Result<Vec<OpId>> {
        let retried = self
            .inner
            .store
            .call(move |s| s.retry_failed_ops(account.as_ref()))
            .await?;
        Ok(self.replay_retried(retried).await)
    }

    /// Tells the clients about retried writes and wakes their engines.
    async fn replay_retried(&self, retried: RetriedOps) -> Vec<OpId> {
        if !retried.op_ids.is_empty() {
            self.announce_local_changes(&retried.queues);
            self.broadcast_ops_changed().await;
        }
        for account in accounts_of(&retried.queues) {
            self.request_replay(account);
        }
        retried.op_ids
    }

    /// `DismissFailedOps`: forgets the failed writes of `account` (or of
    /// all accounts). What the store could undo locally is undone
    /// ([`nail_store::Store::dismiss_failed_ops`]); a sync of their accounts
    /// fetches what the server still holds.
    pub(crate) async fn dismiss_failed_ops(&self, account: Option<AccountId>) -> Result<()> {
        let dismissed = self
            .inner
            .store
            .call(move |s| s.dismiss_failed_ops(account.as_ref()))
            .await?;
        if dismissed.count == 0 {
            return Ok(());
        }
        if let Err(err) = crate::ingest::remove_messages(self, dismissed.removed).await {
            tracing::warn!(%err, "cannot remove dismissed moves from the index");
        }
        if !dismissed.folders.is_empty() {
            self.broadcast(Event::MailChanged {
                folder_ids: dismissed.folders,
            });
        }
        self.announce_local_changes(&dismissed.queues);
        self.broadcast_ops_changed().await;
        for account in accounts_of(&dismissed.queues) {
            self.inner.engines.request_sync(account);
        }
        Ok(())
    }

    /// A Retry shows the local side of label and Exchange writes again, a
    /// Dismiss takes it back: clients read those lists again.
    fn announce_local_changes(&self, queues: &TouchedQueues) {
        let mut tags = false;
        for (account, queue) in queues {
            match queue {
                WriteQueue::Message | WriteQueue::Folder => {}
                WriteQueue::GmailLabel => {
                    tags = true;
                    self.broadcast(Event::GmailLabelsChanged {
                        account_id: account.clone(),
                    });
                }
                WriteQueue::Exchange => {
                    tags = true;
                    crate::exchange::changed(
                        self,
                        account,
                        &[
                            ExchangeArea::Categories,
                            ExchangeArea::AutomaticReplies,
                            ExchangeArea::Rules,
                            ExchangeArea::Status,
                        ],
                    );
                }
            }
        }
        if tags {
            // Tags and Focused / Other show on messages of any folder.
            self.broadcast(Event::MailChanged {
                folder_ids: Vec::new(),
            });
        }
    }
}

/// The accounts of `queues`, each once.
fn accounts_of(queues: &TouchedQueues) -> Vec<&AccountId> {
    let mut accounts: Vec<&AccountId> = Vec::new();
    for (account, _) in queues {
        if !accounts.contains(&account) {
            accounts.push(account);
        }
    }
    accounts
}
