//! The junk filter run on demand (R10, ADR 0264): `RunJunkFilter` on a
//! selection or a whole folder list.
//!
//! * **Targets** resolve like `ApplyMailAction`'s with the reach of
//!   marking as junk (list targets with `as_of`; a remote session's grant
//!   narrows the folders first).
//! * **Scoring** uses each account's classifier **without learning**: a
//!   run never trains, so running it again does not reinforce its own
//!   mistakes. Messages with a verdict of the user (`$Junk` / `$NotJunk`,
//!   or the stored verdict), or in Junk or Trash, are skipped; messages of
//!   an account whose classifier is not ready are left alone
//!   (`nail_triage::classifier::plan_run`).
//! * **Writes**: junk gets `$Junk` and moves to the account's Junk folder,
//!   or is only marked when `JunkSettings::move_to_junk` is off or there is
//!   no Junk folder. Nothing is deleted. The messages are scored and
//!   written in parts of `MAIL_ACTION_PART_MESSAGES` (one store
//!   transaction each, so the store stays free for the UI in between), all
//!   recorded in **one** mail batch of kind `junk`: `UndoMailAction` undoes
//!   the run as a whole.
//! * **Answer**: the counts of `nail_api::triage::JunkRunResult`; refused
//!   with `junk-run-issue-not-ready` when no account of the targets has a
//!   ready classifier.

use std::collections::{BTreeSet, HashMap, HashSet};

use nail_api::mail_actions::{MAIL_ACTION_PART_MESSAGES, MAIL_UNDO_SECS, MailActionKind};
use nail_api::triage::{JUNK_RUN_NOT_READY, JunkRunResult, JunkSettings, JunkSource};
use nail_api::{
    AccountId, ApiError, FolderRole, MailAction, MailBatchId, MessageId, MessageTarget, Response,
};
use nail_store::{MailBatchApplied, TargetMessage, mail_batch_id};
use nail_triage::TriageOp;
use nail_triage::classifier::{self, ClassifierParams, JunkStore, MessageFacts, RunOutcome};

use crate::conversations::FolderFilter;
use crate::error::Result;
use crate::junk::{StoreJunk, junk_input};
use crate::mail_actions::{Batch, no_messages};
use crate::service::Service;

/// An account whose classifier can score: its settings and whether it has
/// a Junk folder to move to.
#[derive(Debug, Clone)]
struct ReadyAccount {
    settings: JunkSettings,
    junk_folder: bool,
}

/// The accounts of `accounts` whose classifier is ready (one store call).
async fn ready_accounts(
    service: &Service,
    accounts: BTreeSet<AccountId>,
) -> Result<HashMap<AccountId, ReadyAccount>> {
    service
        .blocking(move |service| {
            let store = service.store();
            let mut ready = HashMap::new();
            for account in accounts {
                let settings = store.junk_settings(&account)?;
                if !classifier::is_ready(&settings, StoreJunk(store).trained(&account)?) {
                    continue;
                }
                let junk_folder = store
                    .folder_with_role(&account, FolderRole::Junk)?
                    .is_some();
                ready.insert(
                    account,
                    ReadyAccount {
                        settings,
                        junk_folder,
                    },
                );
            }
            Ok(ready)
        })
        .await
}

/// What the run does with each message of a part, and the writes (one
/// blocking call: the messages' tokens are read and scored).
async fn plan_part(
    service: &Service,
    part: Vec<TargetMessage>,
    ready: HashMap<AccountId, ReadyAccount>,
) -> Result<(Vec<(MessageId, RunOutcome)>, Vec<TriageOp>)> {
    service
        .blocking(move |service| {
            let store = service.store();
            let params = ClassifierParams::default();
            let mut outcomes = Vec::with_capacity(part.len());
            let mut ops = Vec::new();
            for message in part {
                let id = message.id;
                let Some(account) = ready.get(&message.account_id) else {
                    outcomes.push((id, RunOutcome::NotReady));
                    continue;
                };
                let user = store
                    .junk_verdict(&id)?
                    .is_some_and(|v| v.source == JunkSource::User);
                // Gone since it was resolved: nothing to do.
                let Some(input) = junk_input(store, service.blobs(), &id) else {
                    outcomes.push((id, RunOutcome::Skipped));
                    continue;
                };
                let facts = MessageFacts {
                    message_id: Some(&id),
                    folder_role: input.folder_role,
                    keywords: &input.keywords,
                };
                if classifier::run_skips(&facts, user) {
                    outcomes.push((id, RunOutcome::Skipped));
                    continue;
                }
                let classification = classifier::classify(
                    &StoreJunk(store),
                    &params,
                    &input.account_id,
                    &account.settings,
                    &input.tokens,
                )?;
                let (outcome, planned) = classifier::plan_run(
                    &account.settings,
                    &facts,
                    &input.account_id,
                    &classification,
                    account.junk_folder,
                );
                ops.extend(planned);
                outcomes.push((id, outcome));
            }
            Ok((outcomes, ops))
        })
        .await
}

/// Counts one message in `result`.
fn count(result: &mut JunkRunResult, outcome: RunOutcome) {
    match outcome {
        RunOutcome::Skipped => result.skipped += 1,
        RunOutcome::NotReady => result.not_ready += 1,
        RunOutcome::Clean => result.checked += 1,
        RunOutcome::Moved | RunOutcome::Marked => {
            result.checked += 1;
            result.found += 1;
            if outcome == RunOutcome::Moved {
                result.moved += 1;
            } else {
                result.marked += 1;
            }
        }
    }
}

/// `RunJunkFilter` on `targets` as `actor` within `filter` (a remote
/// session's grant; `None` = everything). See the module documentation.
pub(crate) async fn run(
    service: &Service,
    targets: &[MessageTarget],
    filter: Option<&FolderFilter>,
    actor: &str,
) -> Result<Response> {
    let reach = MailAction::Junk { junk: true };
    let resolved = service
        .resolve_targets(targets, &reach, filter, None)
        .await?;
    if resolved.messages.is_empty() {
        return Err(no_messages());
    }
    let accounts = resolved
        .messages
        .iter()
        .map(|m| m.account_id.clone())
        .collect();
    let ready = ready_accounts(service, accounts).await?;
    if ready.is_empty() {
        return Err(ApiError::invalid_localized(
            "no account of the targets has a junk classifier with enough training".to_owned(),
            JUNK_RUN_NOT_READY,
        )
        .into());
    }

    let now = service.triage_now();
    let mut result = JunkRunResult::default();
    let mut batch: Option<i64> = None;
    let mut named: HashSet<MessageId> = HashSet::new();
    let parts: Vec<&[TargetMessage]> = resolved
        .messages
        .chunks(MAIL_ACTION_PART_MESSAGES)
        .collect();
    for (n, part) in parts.iter().enumerate() {
        let into = Batch {
            actor,
            kind: MailActionKind::JunkRun,
            into: batch,
        };
        let (outcomes, applied) = match run_part(
            service,
            part,
            &ready,
            now,
            (into, resolved.conversations),
        )
        .await
        {
            Ok(done) => done,
            Err(err) if n == 0 => return Err(err),
            Err(err) => {
                // The parts done stay applied and undoable; the rest is
                // left as it was.
                let left: usize = parts[n..].iter().map(|p| p.len()).sum();
                tracing::warn!(%err, part = n, left, "a later part of a junk filter run failed; the parts done stay");
                result.skipped = result
                    .skipped
                    .saturating_add(u32::try_from(left).unwrap_or(u32::MAX));
                break;
            }
        };
        let gone: HashSet<&MessageId> = applied.iter().flat_map(|a| a.gone.iter()).collect();
        for (id, outcome) in outcomes {
            let changes = matches!(outcome, RunOutcome::Moved | RunOutcome::Marked);
            if changes && gone.contains(&id) {
                count(&mut result, RunOutcome::Skipped);
                continue;
            }
            count(&mut result, outcome);
            if changes && named.insert(id.clone()) {
                result.message_ids.push(id);
            }
        }
        if let Some(applied) = applied {
            batch = applied.batch.or(batch);
            result
                .op_ids
                .extend(service.announce_enqueued(&applied.queued));
        }
    }
    if !result.message_ids.is_empty() {
        result.batch_id = batch.map(|n| MailBatchId(mail_batch_id(n)));
        result.undo_until = batch.map(|_| nail_store::undo_until(now, MAIL_UNDO_SECS));
    }
    Ok(Response::JunkFilterRan { result })
}

/// Scores one part and applies its writes in one store transaction into
/// `who` (the batch of the parts before, and the run's conversations).
/// The writes are `None` when the part changes nothing.
async fn run_part(
    service: &Service,
    part: &[TargetMessage],
    ready: &HashMap<AccountId, ReadyAccount>,
    now: i64,
    who: (Batch<'_>, u32),
) -> Result<(Vec<(MessageId, RunOutcome)>, Option<MailBatchApplied>)> {
    let (batch, conversations) = who;
    let (outcomes, ops) = plan_part(service, part.to_vec(), ready.clone()).await?;
    let operations = service.triage_operations(ops).await?;
    let applied = service
        .apply_planned(operations, now, (batch, conversations, true))
        .await?
        .map(|(_, applied)| applied);
    Ok((outcomes, applied))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_message_counts_once_and_junk_counts_as_checked_and_found() {
        let mut result = JunkRunResult::default();
        for outcome in [
            RunOutcome::Skipped,
            RunOutcome::NotReady,
            RunOutcome::Clean,
            RunOutcome::Moved,
            RunOutcome::Moved,
            RunOutcome::Marked,
        ] {
            count(&mut result, outcome);
        }
        assert_eq!(
            (
                result.checked,
                result.found,
                result.moved,
                result.marked,
                result.skipped,
                result.not_ready
            ),
            (4, 3, 2, 1, 1, 1)
        );
    }
}
