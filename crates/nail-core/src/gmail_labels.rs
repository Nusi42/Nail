//! Replays an account's queued Gmail label changes (`gmail_label_ops`).

use std::sync::Arc;

use nail_api::engine::EngineError;
use nail_api::{AccountId, Event};
use nail_proto_gmail::GmailEngine;
use nail_store::gmail::{GmailLabelOp, GmailLabelOpOutcome};

use crate::error::Result;
use crate::replay::op_error;
use crate::service::Service;

/// Replays queued label operations; a failure that may pass keeps the
/// rest queued.
pub(crate) async fn replay_label_ops(
    service: &Service,
    account: &AccountId,
    engine: &Arc<GmailEngine>,
) -> Result<()> {
    let id = account.clone();
    let ops = service
        .store()
        .call(move |s| s.pending_gmail_label_ops(&id))
        .await?;
    if ops.is_empty() {
        return Ok(());
    }
    for op in ops {
        let result = match &op.op {
            GmailLabelOp::Create(settings) => engine
                .create_label(settings)
                .await
                .map(|info| Some(info.id)),
            GmailLabelOp::Update(settings) => engine
                .update_label(op.label_id.as_str(), settings)
                .await
                .map(|_| None),
            GmailLabelOp::Delete => engine
                .delete_label(op.label_id.as_str())
                .await
                .map(|()| None),
        };
        let (outcome, stop) = match result {
            Ok(server_id) => (GmailLabelOpOutcome::Done { server_id }, false),
            Err(err) => {
                let err: EngineError = err.into();
                if err.retryable && op.attempts < 5 {
                    (GmailLabelOpOutcome::Retry(op_error(err)), true)
                } else {
                    tracing::warn!(%account, error = %err, "a Gmail label operation failed");
                    (GmailLabelOpOutcome::Failed(op_error(err)), false)
                }
            }
        };
        let row = op.id;
        service
            .store()
            .call(move |s| s.finish_gmail_label_op(row, &outcome))
            .await?;
        if stop {
            break;
        }
    }
    service.broadcast(Event::GmailLabelsChanged {
        account_id: account.clone(),
    });
    service.broadcast_ops_changed().await;
    Ok(())
}
