//! Snooze (ADR 0048, logic in `nail-triage`, ADR 0045): the store as the
//! scheduler's [`SnoozeStore`], `SnoozeMessages` / `UnsnoozeMessages`, and
//! the wake task.
//!
//! Snoozing sets `$Snoozed` and moves the message into the hidden
//! `Snoozed` folder (queue writes; the folder is created on the server by
//! the first move into it); the wake time is local, so a message comes
//! back on time while offline, and after a restart the scheduler reloads
//! every snooze from the store (times that passed are due at once). The
//! wake task sleeps until the next wake time, at most
//! [`EngineTiming::snooze_poll`](crate::EngineTiming) so clock changes are
//! noticed.
//!
//! Waking is atomic (ADR 0049): the snooze records are removed in the same
//! store transaction that applies and queues the writes bringing the
//! messages back ([`Store::wake_snoozed`]); when that fails they stay
//! scheduled. Messages in the hidden folder that no record covers (a snooze
//! lost to an older version, or a resync that renumbered a message without
//! `Message-ID`) are returned to the Inbox: at the first poll after start
//! and whenever a snooze had to be forgotten.
//!
//! Several installations on one account (R12, ADR 0272): the wake time
//! also travels with the message as the keyword `$NailSnoozeUntil-<secs>`
//! (`nail_api::triage::snooze_until_keyword`), set with `$Snoozed` and
//! replaced or removed with the local snooze. Every poll reads the hidden
//! folders ([`follow_other_installations`]): a message there that carries
//! the keyword but no local snooze is another installation's, recorded here
//! with that time (it returns to the Inbox, since only its own installation
//! knows its wake folder) and woken then by whichever installation comes
//! first; a changed keyword moves the local time. Every top-level folder
//! of a Snoozed name that holds such mail is hidden and read: the first
//! becomes this installation's own when it has none yet, the others are
//! followed as other installations' (store `snoozed-other` marks), so two
//! installations that picked different folders still follow each other.
//! Local snoozes set before R12 get their keyword at the first poll after
//! a start ([`untagged_snoozes`]). The sweep returns only mail with
//! neither the keyword nor a local snooze, and only where the server keeps
//! keywords (IMAP: some message in the hidden folder carries one; Gmail
//! and Exchange always); a snooze whose message another installation woke
//! (it left the hidden folder) is forgotten rather than followed.

use std::sync::{Arc, Mutex};

use nail_api::triage::{SNOOZE_KEYWORD, parse_snooze_until_keyword, snooze_until_of};
use nail_api::{AccountId, ApiError, Event, FolderId, FolderRole, IncomingServer, MessageId, OpId};
use nail_store::{HiddenMessage, Store};
use nail_triage::snooze::{SnoozeRequest, WakePlan};
use nail_triage::{Clock, SnoozeEntry, SnoozeScheduler, SnoozeStore};
use nail_triage::{FolderTarget, TriageOp};
use tokio::sync::Notify;

use crate::error::Result;
use crate::service::{Service, lock};

/// The store as the scheduler's persistence.
#[derive(Clone)]
pub(crate) struct StoreSnooze(pub Store);

impl SnoozeStore for StoreSnooze {
    type Error = nail_store::Error;

    fn load(&self) -> nail_store::Result<Vec<SnoozeEntry>> {
        Ok(self
            .0
            .list_snoozed(None)?
            .into_iter()
            .map(|r| SnoozeEntry {
                message_id: r.message_id,
                account_id: r.account_id,
                until: r.until,
                wake_folder_id: r.wake_folder_id,
                snoozed_at: r.snoozed_at,
                rfc_message_id: r.rfc_message_id,
            })
            .collect())
    }

    fn save(&self, entry: &SnoozeEntry) -> nail_store::Result<()> {
        // The store refuses past times; the scheduler checked the time with
        // its own clock, which may run ahead of the system clock (tests).
        let now = entry.snoozed_at.min(entry.until - 1);
        self.0
            .snooze(&entry.message_id, entry.until, &entry.wake_folder_id, now)?;
        Ok(())
    }

    fn remove(&self, messages: &[MessageId]) -> nail_store::Result<()> {
        self.0.unsnooze(messages)?;
        Ok(())
    }

    fn rebind(&self, old: &MessageId, new: &MessageId) -> nail_store::Result<bool> {
        self.0.rebind_snooze(old, new)
    }
}

type Scheduler = SnoozeScheduler<StoreSnooze, Arc<dyn Clock>>;

/// The scheduler (loaded on first use) and the wake task's signal.
#[derive(Default)]
pub(crate) struct SnoozeCtl {
    scheduler: Mutex<Option<Scheduler>>,
    /// Look for messages stranded in the hidden folder at the next poll.
    sweep: std::sync::atomic::AtomicBool,
    /// A snooze changed: the wake task recomputes its deadline.
    pub(crate) wake: Notify,
}

impl Service {
    /// Now, as the triage logic sees it (Unix seconds).
    pub(crate) fn triage_now(&self) -> i64 {
        self.inner.clock.unix()
    }

    /// Runs `work` on the scheduler (blocking; loads it on first use).
    fn with_scheduler<T>(&self, work: impl FnOnce(&mut Scheduler) -> Result<T>) -> Result<T> {
        let mut guard = lock(&self.inner.snooze.scheduler);
        let scheduler = if let Some(scheduler) = guard.take() {
            scheduler
        } else {
            let loaded = SnoozeScheduler::load(
                StoreSnooze(self.inner.store.clone()),
                Arc::clone(&self.inner.clock),
            )?;
            // First use after the start: sweep the hidden folders once.
            self.inner
                .snooze
                .sweep
                .store(true, std::sync::atomic::Ordering::Release);
            loaded
        };
        work(guard.insert(scheduler))
    }

    /// `SnoozeMessages`.
    pub(crate) async fn snooze_messages(
        &self,
        ids: Vec<MessageId>,
        until: &str,
        wake_folder: Option<FolderId>,
    ) -> Result<Vec<OpId>> {
        let ops = self.plan_snooze(ids, until, wake_folder).await?;
        let op_ids = self.run_triage_ops(ops).await?;
        self.inner.snooze.wake.notify_one();
        self.broadcast(Event::SnoozeChanged);
        Ok(op_ids)
    }

    /// Schedules the snoozes of [`Self::snooze_messages`] (the records are
    /// stored at once) and answers the writes that hide the messages.
    pub(crate) async fn plan_snooze(
        &self,
        ids: Vec<MessageId>,
        until: &str,
        wake_folder: Option<FolderId>,
    ) -> Result<Vec<TriageOp>> {
        let until = chrono::DateTime::parse_from_rfc3339(until)
            .map_err(|_| ApiError::invalid_request(format!("invalid time {until:?}")))?
            .timestamp();
        if ids.is_empty() {
            return Err(ApiError::invalid_request("no messages to snooze").into());
        }
        let plan = self
            .blocking(move |service| {
                let store = service.store();
                let mut requests = Vec::with_capacity(ids.len());
                for id in &ids {
                    let message = store.get_message(id)?;
                    if let Some(folder) = &wake_folder {
                        let folder = store.get_folder(folder)?;
                        if folder.account_id != message.summary.account_id {
                            return Err(ApiError::invalid_request(format!(
                                "folder {} is not in the account of message {id}",
                                folder.id
                            ))
                            .into());
                        }
                    }
                    requests.push(SnoozeRequest {
                        message_id: id.clone(),
                        account_id: message.summary.account_id.clone(),
                        folder_id: message.summary.folder_id.clone(),
                        rfc_message_id: store.message_meta(id)?.message_id,
                        until,
                        wake_folder_id: wake_folder.clone(),
                    });
                }
                let plan = service.with_scheduler(|s| {
                    s.snooze(&requests).map_err(|err| {
                        let id = err.message_id();
                        ApiError::invalid_localized(err.to_string(), id).into()
                    })
                })?;
                // Wake times other than the new one leave the message.
                let mut ops = stale_until_keywords(
                    store,
                    requests.iter().map(|r| (&r.message_id, Some(r.until))),
                    &plan.ops,
                );
                ops.extend(plan.ops);
                Ok(ops)
            })
            .await?;
        Ok(plan)
    }

    /// Cancels the snoozes of `ids` without bringing anything back (an
    /// undone snooze, P3: the batch's inverses move the messages).
    pub(crate) async fn forget_snoozes(&self, ids: Vec<MessageId>) -> Result<()> {
        self.blocking(move |service| {
            service.with_scheduler(|s| {
                s.forget(&ids)?;
                Ok(())
            })
        })
        .await?;
        self.inner.snooze.wake.notify_one();
        self.broadcast(Event::SnoozeChanged);
        Ok(())
    }

    /// `UnsnoozeMessages`: the messages come back now.
    pub(crate) async fn unsnooze_messages(&self, ids: Vec<MessageId>) -> Result<Vec<OpId>> {
        let plan = self
            .blocking(move |service| {
                let store = service.store().clone();
                service.with_scheduler(|s| {
                    Ok(s.unsnooze(&ids, &|f: &FolderId| store.get_folder(f).is_ok())?)
                })
            })
            .await?;
        self.woke(plan, false).await
    }

    /// Carries out a wake plan: removes the records and queues the writes
    /// in one transaction (scheduled again when that fails), then
    /// `SnoozeChanged` and (for messages that came back on their own) a
    /// notification.
    async fn woke(&self, plan: WakePlan, notify: bool) -> Result<Vec<OpId>> {
        if plan.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<MessageId> = plan
            .woken
            .iter()
            .map(|w| w.entry.message_id.clone())
            .collect();
        // R12: every wake-time keyword leaves the message, also one another
        // installation set.
        let ops = {
            let (woken, planned) = (ids.clone(), plan.ops.clone());
            self.blocking(move |service| {
                let mut ops = stale_until_keywords(
                    service.store(),
                    woken.iter().map(|id| (id, None)),
                    &planned,
                );
                ops.extend(planned);
                Ok(ops)
            })
            .await?
        };
        let committed = match self.triage_operations(ops).await {
            Ok(operations) => self
                .inner
                .store
                .call(move |s| Ok(s.wake_snoozed(&ids, &operations)?.1))
                .await
                .map_err(crate::error::CoreError::from),
            Err(err) => Err(err),
        };
        let queued = match committed {
            Ok(queued) => queued,
            Err(err) => {
                let woken = plan.woken.clone();
                self.blocking(move |service| {
                    service.with_scheduler(|s| {
                        s.restore(&woken);
                        Ok(())
                    })
                })
                .await?;
                self.inner.snooze.wake.notify_one();
                return Err(err);
            }
        };
        let op_ids = self.announce_enqueued(&queued);
        self.broadcast(Event::SnoozeChanged);
        if notify {
            self.notify_snooze_woke(&plan.woken).await;
        }
        Ok(op_ids)
    }

    /// Wakes the messages that are due; returns how many came back.
    pub(crate) async fn poll_snoozes(&self) -> Result<usize> {
        let (plan, forgot) = self
            .blocking(|service| {
                let store = service.store().clone();
                service.with_scheduler(|s| {
                    let forgot = rebind_moved(&store, s)?;
                    follow_other_installations(&store, s, service.triage_now())?;
                    Ok((s.poll(&|f: &FolderId| store.get_folder(f).is_ok())?, forgot))
                })
            })
            .await?;
        let count = plan.woken.len();
        self.woke(plan, true).await?;
        if forgot {
            self.inner
                .snooze
                .sweep
                .store(true, std::sync::atomic::Ordering::Release);
        }
        let swept = if self
            .inner
            .snooze
            .sweep
            .swap(false, std::sync::atomic::Ordering::AcqRel)
        {
            self.tag_untagged_snoozes().await?;
            self.sweep_snoozed_folders().await?
        } else {
            0
        };
        Ok(count + swept)
    }

    /// Adds the wake-time keyword to local snoozes whose message lacks it
    /// (snoozes set before R12, ADR 0272): another installation's sweep
    /// would take them for lost and return them early. Runs with the
    /// sweep (at the first poll after a start). Returns how many it tagged.
    async fn tag_untagged_snoozes(&self) -> Result<usize> {
        let ops = self
            .blocking(|service| {
                let store = service.store().clone();
                service.with_scheduler(|s| untagged_snoozes(&store, s))
            })
            .await?;
        let count = ops.len();
        if count > 0 {
            tracing::info!(count, "adding the wake time to older snoozes");
            self.run_triage_ops(ops).await?;
        }
        Ok(count)
    }

    /// Returns messages stranded in the hidden Snoozed folders (no snooze
    /// record, no wake-time keyword, no queued write) to their account's
    /// Inbox, where the server keeps keywords ([`stray_snoozes`]).
    async fn sweep_snoozed_folders(&self) -> Result<usize> {
        let orphans: Vec<(AccountId, Vec<MessageId>)> = self
            .blocking(|service| {
                let store = service.store();
                let config = service.inner.accounts.config();
                let mut out = Vec::new();
                for account in store.list_accounts()? {
                    let imap = config
                        .account(&account.id)
                        .is_some_and(|a| matches!(a.incoming, IncomingServer::Imap { .. }));
                    let mut lost = Vec::new();
                    for folder in store.snoozed_folders_of(&account.id)? {
                        lost.extend(stray_snoozes(&store.hidden_folder_messages(&folder)?, imap));
                    }
                    if !lost.is_empty() {
                        out.push((account.id, lost));
                    }
                }
                Ok(out)
            })
            .await?;
        let mut count = 0;
        for (account, ids) in orphans {
            tracing::warn!(
                %account,
                count = ids.len(),
                "returning messages without a snooze from the Snoozed folder to the Inbox"
            );
            count += ids.len();
            let ops = vec![
                TriageOp::RemoveKeyword {
                    message_ids: ids.clone(),
                    keyword: SNOOZE_KEYWORD.to_owned(),
                },
                TriageOp::Move {
                    message_ids: ids,
                    to: FolderTarget::Role {
                        account_id: account,
                        role: FolderRole::Inbox,
                    },
                },
            ];
            self.run_triage_ops(ops).await?;
        }
        if count > 0 {
            self.broadcast(Event::SnoozeChanged);
        }
        Ok(count)
    }

    /// The next wake time, if anything is snoozed.
    pub(crate) async fn next_snooze_wake(&self) -> Result<Option<i64>> {
        self.blocking(|service| service.with_scheduler(|s| Ok(s.next_wake())))
            .await
    }
}

/// Snoozes whose message got a new id in the hidden folder (a resync
/// renumbered it) follow it by `Message-ID`; snoozes whose message is gone
/// or left the hidden folder without a queued write of ours (another
/// installation woke it, R12) are forgotten. Returns whether any was: the
/// hidden folders are swept then, since the message may sit there under a
/// new id.
fn rebind_moved(store: &Store, scheduler: &mut Scheduler) -> Result<bool> {
    let entries: Vec<SnoozeEntry> = scheduler.list().into_iter().cloned().collect();
    let mut gone = Vec::new();
    for entry in entries {
        let hidden = !store.snoozed_folders_of(&entry.account_id)?.is_empty();
        // Without a hidden folder (not marked yet) the message cannot be
        // judged by its folder.
        let left = |folder: &FolderId, id: &MessageId| {
            hidden
                && !store.is_snoozed_folder(folder).unwrap_or(true)
                && store
                    .pending_ops_for_message(id)
                    .is_ok_and(|ops| ops.is_empty())
        };
        if let Ok(message) = store.get_message(&entry.message_id) {
            if left(&message.summary.folder_id, &entry.message_id) {
                gone.push(entry.message_id);
            }
            continue;
        }
        let found = entry.rfc_message_id.as_deref().and_then(|rfc| {
            store
                .find_messages_by_message_id(rfc.trim_matches(|c| c == '<' || c == '>'))
                .ok()?
                .into_iter()
                .find(|m| m.account_id == entry.account_id)
                .map(|m| (rfc.to_owned(), m))
        });
        match found {
            Some((_, message)) if left(&message.folder_id, &message.id) => {
                gone.push(entry.message_id);
            }
            Some((rfc, message)) => {
                scheduler.rebind_by_message_id(&entry.account_id, &rfc, &message.id)?;
            }
            None => gone.push(entry.message_id),
        }
    }
    if !gone.is_empty() {
        tracing::info!(
            count = gone.len(),
            "forgetting snoozes of messages that are gone"
        );
        scheduler.forget(&gone)?;
    }
    Ok(!gone.is_empty())
}

/// Follows the snoozes other installations set (R12, ADR 0272; see the
/// module docs): records the ones the hidden folders hold with a wake-time
/// keyword but no local snooze, and moves a local snooze to its message's
/// keyword when another installation changed it. Messages with a queued
/// write are left until it is done. Returns how many snoozes it recorded
/// or moved.
fn follow_other_installations(store: &Store, scheduler: &mut Scheduler, now: i64) -> Result<usize> {
    let mut changed = 0;
    for account in store.list_accounts()? {
        let folders = hidden_folders(store, &account.id)?;
        if folders.is_empty() {
            continue;
        }
        let inbox = store.folder_with_role(&account.id, FolderRole::Inbox)?;
        let mut adopted = Vec::new();
        let mut messages = Vec::new();
        for folder in &folders {
            messages.extend(store.hidden_folder_messages(folder)?);
        }
        for message in messages {
            if message.waiting {
                continue;
            }
            let Some(until) = snooze_until_of(&message.keywords) else {
                continue;
            };
            match (message.snoozed_until, &inbox) {
                (Some(local), _) if local != until => {
                    changed += usize::from(scheduler.retime(&message.id, until)?);
                }
                (Some(_), _) | (None, None) => {}
                (None, Some(inbox)) => adopted.push(SnoozeEntry {
                    message_id: message.id,
                    account_id: account.id.clone(),
                    until,
                    wake_folder_id: inbox.clone(),
                    snoozed_at: now.min(until - 1),
                    rfc_message_id: message.rfc_message_id,
                }),
            }
        }
        if !adopted.is_empty() {
            let recorded = scheduler.adopt(adopted)?;
            tracing::info!(
                account = %account.id,
                count = recorded.len(),
                "following snoozes another installation set"
            );
            changed += recorded.len();
        }
    }
    Ok(changed)
}

/// Every hidden Snoozed folder of the account (R12 review, ADR 0273): the
/// ones marked, after marking each top-level folder of a Snoozed name that
/// holds mail with a wake-time keyword ([`unmarked_nail_snoozed_folders`]).
/// Such a folder becomes this installation's own when it has none yet,
/// else it is followed as another installation's: two installations that
/// chose different folders (one's was empty when the other first snoozed)
/// still hide and follow each other's snoozes.
fn hidden_folders(store: &Store, account: &AccountId) -> Result<Vec<FolderId>> {
    for folder in unmarked_nail_snoozed_folders(store, account)? {
        let own = store
            .snoozed_folder_of(account)?
            .is_some_and(|id| store.get_folder(&id).is_ok());
        if own {
            tracing::info!(%account, %folder, "following another installation's Snoozed folder");
            store.mark_other_snoozed_folder(&folder)?;
        } else {
            tracing::info!(%account, %folder, "using another installation's Snoozed folder");
            store.mark_snoozed_folder(&folder)?;
        }
    }
    Ok(store.snoozed_folders_of(account)?)
}

/// The account's top-level folders of a Snoozed name
/// ([`crate::junk::snoozed_folder_names`]) that are not marked yet but hold
/// mail with a wake-time keyword: hidden Snoozed folders of other
/// installations (a user's own folder of that name never holds one).
pub(crate) fn unmarked_nail_snoozed_folders(
    store: &Store,
    account: &AccountId,
) -> nail_store::Result<Vec<FolderId>> {
    let folders = store.list_folders(account)?;
    let mut out = Vec::new();
    for name in crate::junk::snoozed_folder_names() {
        let Some(folder) = folders
            .iter()
            .find(|f| f.parent_id.is_none() && f.path == name)
        else {
            continue;
        };
        if store.is_snoozed_folder(&folder.id)? {
            continue;
        }
        let theirs = store
            .hidden_folder_messages(&folder.id)?
            .iter()
            .any(|m| snooze_until_of(&m.keywords).is_some());
        if theirs {
            out.push(folder.id.clone());
        }
    }
    Ok(out)
}

/// Writes that add the wake-time keyword to local snoozes whose message
/// lacks it (set before R12) and has no queued write.
fn untagged_snoozes(store: &Store, scheduler: &Scheduler) -> Result<Vec<TriageOp>> {
    let mut ops = Vec::new();
    for entry in scheduler.list() {
        let Ok(message) = store.get_message(&entry.message_id) else {
            continue;
        };
        let keyword = nail_api::triage::snooze_until_keyword(entry.until);
        let tagged = message
            .summary
            .tags
            .iter()
            .any(|t| t.eq_ignore_ascii_case(&keyword));
        if tagged || !store.pending_ops_for_message(&entry.message_id)?.is_empty() {
            continue;
        }
        ops.push(TriageOp::AddKeyword {
            message_ids: vec![entry.message_id.clone()],
            keyword,
        });
    }
    Ok(ops)
}

/// The messages of a hidden folder the sweep returns to the Inbox: no
/// local snooze, no wake-time keyword, no queued write. On an IMAP server
/// only when the folder shows that the server keeps keywords (a message
/// carries `$Snoozed` or a wake time); elsewhere another installation's
/// snooze could not be told from a lost one, so nothing is returned.
fn stray_snoozes(messages: &[HiddenMessage], imap: bool) -> Vec<MessageId> {
    let keeps_keywords = !imap
        || messages.iter().any(|m| {
            m.keywords.iter().any(|k| {
                k.eq_ignore_ascii_case(SNOOZE_KEYWORD) || parse_snooze_until_keyword(k).is_some()
            })
        });
    if !keeps_keywords {
        return Vec::new();
    }
    messages
        .iter()
        .filter(|m| {
            m.snoozed_until.is_none() && !m.waiting && snooze_until_of(&m.keywords).is_none()
        })
        .map(|m| m.id.clone())
        .collect()
}

/// Writes that remove the wake-time keywords of `messages` other than the
/// one for `keep` (a time another installation or an older snooze left),
/// except the ones `planned` removes already.
fn stale_until_keywords<'a>(
    store: &Store,
    messages: impl IntoIterator<Item = (&'a MessageId, Option<i64>)>,
    planned: &[TriageOp],
) -> Vec<TriageOp> {
    let removed = |id: &MessageId, keyword: &str| {
        planned.iter().any(|op| {
            matches!(op, TriageOp::RemoveKeyword { message_ids, keyword: k }
                if k.eq_ignore_ascii_case(keyword) && message_ids.contains(id))
        })
    };
    let mut ops = Vec::new();
    for (id, keep) in messages {
        let Ok(message) = store.get_message(id) else {
            continue;
        };
        for tag in &message.summary.tags {
            let Some(until) = parse_snooze_until_keyword(tag) else {
                continue;
            };
            if Some(until) != keep && !removed(id, tag) {
                ops.push(TriageOp::RemoveKeyword {
                    message_ids: vec![id.clone()],
                    keyword: tag.clone(),
                });
            }
        }
    }
    ops
}

/// The wake task: sleeps until the next wake time (at most
/// `timing.snooze_poll`), then brings due messages back.
pub(crate) async fn run_snoozes(service: Service) {
    let cap = service.inner.timing.snooze_poll;
    loop {
        match service.poll_snoozes().await {
            Ok(0) => {}
            Ok(count) => tracing::info!(count, "snoozed messages came back"),
            Err(err) => tracing::warn!(%err, "cannot wake snoozed messages"),
        }
        let next = service.next_snooze_wake().await.ok().flatten();
        let wait = crate::clock::timer_wait(next, service.triage_now(), cap);
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            () = service.inner.snooze.wake.notified() => {}
        }
    }
}
