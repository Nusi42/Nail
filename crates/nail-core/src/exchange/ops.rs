//! Replays an account's queued Exchange writes (`exchange_ops`): categories,
//! automatic replies, inbox rules and Focused / Other moves. Mail writes
//! have their own queue (`crate::replay`).

use std::collections::HashMap;

use nail_api::engine::EngineError;
use nail_api::exchange::engine::ExchangeEngine;
use nail_api::exchange::{ExchangeArea, LOCAL_CATEGORY_PREFIX};
use nail_api::{AccountId, ErrorCode, Event, MessageId};
use nail_store::exchange::{ExchangeOp, ExchangeOpOutcome};

use super::changed;
use crate::error::{CoreError, Result};
use crate::replay::AfterFailure;
use crate::service::Service;

/// Replays the Exchange operation queue, one at a time (a create's id
/// moves later operations to the server's id).
pub(super) async fn replay_exchange_ops(
    service: &Service,
    account: &AccountId,
    engine: &dyn ExchangeEngine,
) -> Result<bool> {
    let mut areas: Vec<ExchangeArea> = Vec::new();
    let mut ran = false;
    let mut mail = false;
    for _ in 0..1000 {
        let id = account.clone();
        let pending = service
            .store()
            .call(move |s| s.pending_exchange_ops(&id))
            .await?;
        let Some(op) = pending.into_iter().next() else {
            break;
        };
        ran = true;
        tracing::debug!(%account, op = ?op.op, "Exchange operation");
        let target = op.target.clone().unwrap_or_default();
        // A category whose creation failed keeps its `local-…` id: the
        // server does not know it.
        let on_server = !target.starts_with(LOCAL_CATEGORY_PREFIX);
        let (result, area) = match &op.op {
            ExchangeOp::UpdateCategory { settings, .. } if on_server => (
                engine.update_category(&target, settings).await,
                ExchangeArea::Categories,
            ),
            ExchangeOp::CreateCategory { settings }
            | ExchangeOp::UpdateCategory { settings, .. } => (
                engine.create_category(settings).await.map(Some),
                ExchangeArea::Categories,
            ),
            ExchangeOp::DeleteCategory { .. } if on_server => (
                engine.delete_category(&target).await.map(|()| None),
                ExchangeArea::Categories,
            ),
            ExchangeOp::DeleteCategory { .. } => (Ok(None), ExchangeArea::Categories),
            ExchangeOp::SetAutomaticReplies { settings } => (
                engine.set_automatic_replies(settings).await.map(|()| None),
                ExchangeArea::AutomaticReplies,
            ),
            ExchangeOp::SetRuleEnabled {
                server_rule_id,
                enabled,
            } => {
                let rule = super::settings::server_rule(service, account, server_rule_id).await;
                let result = match rule {
                    Ok(mut rule) => {
                        rule.enabled = *enabled;
                        engine.update_inbox_rule(&rule).await.map(|()| None)
                    }
                    // Gone meanwhile: nothing to switch.
                    Err(err) if err.code() == ErrorCode::NotFound => Ok(None),
                    Err(err) => Err(EngineError::from(err)),
                };
                (result, ExchangeArea::Rules)
            }
            ExchangeOp::DeleteRule { server_rule_id } => (
                engine
                    .delete_inbox_rule(server_rule_id)
                    .await
                    .map(|()| None),
                ExchangeArea::Rules,
            ),
            ExchangeOp::Classify {
                message_ids,
                classification,
                always,
                previous: _,
            } => {
                mail = true;
                (
                    classify(service, engine, message_ids, *classification, *always)
                        .await
                        .map(|()| None),
                    ExchangeArea::Status,
                )
            }
        };
        let (outcome, stop) = match result {
            Ok(server_id) => (ExchangeOpOutcome::Done { server_id }, false),
            Err(err) => match AfterFailure::of(err, op.attempts) {
                AfterFailure::Retry(error) => (ExchangeOpOutcome::Retry(error), true),
                AfterFailure::GiveUp(error) => {
                    tracing::warn!(%account, %error, "an Exchange operation failed");
                    (ExchangeOpOutcome::Failed(error), false)
                }
            },
        };
        let row = op.id;
        service
            .store()
            .call(move |s| s.finish_exchange_op(row, &outcome))
            .await?;
        if !areas.contains(&area) {
            areas.push(area);
        }
        if stop {
            break;
        }
    }
    if ran {
        if !areas.contains(&ExchangeArea::Status) {
            areas.push(ExchangeArea::Status);
        }
        changed(service, account, &areas);
        if mail || areas.contains(&ExchangeArea::Categories) {
            service.broadcast(Event::MailChanged {
                folder_ids: Vec::new(),
            });
        }
        service.broadcast_ops_changed().await;
    }
    Ok(ran)
}

/// Moves messages between Focused and Other on the server (per mailbox).
async fn classify(
    service: &Service,
    engine: &dyn ExchangeEngine,
    messages: &[MessageId],
    classification: nail_api::exchange::InferenceClassification,
    always: bool,
) -> Result<(), EngineError> {
    let ids = messages.to_vec();
    let found: Vec<(Option<String>, String)> = service
        .store()
        .call(move |s| {
            let mut out = Vec::new();
            for id in &ids {
                let Ok(Some(remote)) = s.message_remote_id(id) else {
                    continue;
                };
                let mailbox = s.exchange_item(id)?.and_then(|i| i.mailbox);
                out.push((mailbox, remote));
            }
            Ok(out)
        })
        .await
        .map_err(|e| EngineError::from(CoreError::from(e)))?;
    let mut by_mailbox: HashMap<Option<String>, Vec<String>> = HashMap::new();
    for (mailbox, remote) in found {
        by_mailbox.entry(mailbox).or_default().push(remote);
    }
    for (mailbox, remotes) in by_mailbox {
        engine
            .classify(mailbox.as_deref(), &remotes, classification, always)
            .await?;
    }
    Ok(())
}
