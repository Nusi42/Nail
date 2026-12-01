//! Mail writes of agents and plug-ins as one undoable batch (R9, ADR 0259).
//!
//! `update_messages` and `delete_messages` (to Trash) change mail with
//! mail actions (ADR 0164): one [`MailStep`] per action of the call (mark
//! read, flag, tags, then the move, archive, snooze or Trash), each on the
//! messages it reaches — named one by one ([`MessageTarget::message`]),
//! conversations already resolved within the grant. The core runs the
//! steps of one call as **one** batch (`CoreAccess::handle_mail_write`):
//! the user undoes the whole call at once, for [`MAIL_UNDO_SECS`], from
//! the MCP activity log or the mail window's notice. The batch is named
//! after the call's last step, its main action ("archived", "moved").
//!
//! [`MAIL_UNDO_SECS`]: nail_api::mail_actions::MAIL_UNDO_SECS

use std::future::Future;

use nail_api::mail_actions::{MailActionIssue, MailActionResult};
use nail_api::{ApiError, MailAction, MessageTarget, Request, Response};
use serde::{Deserialize, Serialize};

use crate::data::DataResult;

/// One mail action of a write on the messages it reaches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailStep {
    /// The messages (one by one; resolved conversations too).
    pub targets: Vec<MessageTarget>,
    /// The action.
    pub action: MailAction,
    /// How many conversations the messages were resolved from (the
    /// tool resolves them within the grant; the notice counts them).
    #[serde(default)]
    pub conversations: u32,
}

impl MailStep {
    /// `action` on `targets`, resolved from no conversation.
    #[must_use]
    pub fn new(targets: Vec<MessageTarget>, action: MailAction) -> Self {
        Self {
            targets,
            action,
            conversations: 0,
        }
    }

    /// The step as the Client API request that runs it on its own.
    #[must_use]
    pub fn request(&self) -> Request {
        Request::ApplyMailAction {
            targets: self.targets.clone(),
            action: self.action.clone(),
        }
    }
}

/// The answer of a write's steps as one result, in order: the batch (the
/// first step's that recorded one), every queued operation, each message
/// once, the most conversations a step reached, the messages left out,
/// and the last step's kind (the call's main action). `None` for no
/// results.
#[must_use]
pub fn merge_mail_results(results: Vec<MailActionResult>) -> Option<MailActionResult> {
    let mut results = results.into_iter();
    let mut merged = results.next()?;
    for result in results {
        if merged.batch_id.is_none() {
            merged.batch_id = result.batch_id;
            merged.undo_until = result.undo_until;
        }
        merged.op_ids.extend(result.op_ids);
        for id in result.message_ids {
            if !merged.message_ids.contains(&id) {
                merged.message_ids.push(id);
            }
        }
        merged.conversations = merged.conversations.max(result.conversations);
        merged.left_out = merged.left_out.saturating_add(result.left_out);
        merged.kind = result.kind;
    }
    Some(merged)
}

/// The error of a write whose steps reached no message.
#[must_use]
pub fn no_messages() -> ApiError {
    ApiError::invalid_localized(
        "no messages to act on",
        MailActionIssue::NoMessages.message_id(),
    )
}

/// Runs `steps` one request each with `run` (a data provider without
/// batches that join) and merges the answers ([`merge_mail_results`]).
/// Another answer than `MailActionQueued` is returned as it is.
///
/// # Errors
/// The first failing step's error; [`no_messages`] for no steps.
pub async fn run_one_by_one<F, Fut>(steps: Vec<MailStep>, mut run: F) -> DataResult<Response>
where
    F: FnMut(Request) -> Fut,
    Fut: Future<Output = DataResult<Response>>,
{
    let mut results = Vec::with_capacity(steps.len());
    for step in steps {
        match run(step.request()).await? {
            Response::MailActionQueued { result } => results.push(result),
            other => return Ok(other),
        }
    }
    let result = merge_mail_results(results).ok_or_else(no_messages)?;
    Ok(Response::MailActionQueued { result })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nail_api::mail_actions::MailActionKind;
    use nail_api::{MessageId, OpId};

    fn result(
        batch: Option<&str>,
        kind: MailActionKind,
        ids: &[&str],
        conversations: u32,
    ) -> MailActionResult {
        MailActionResult {
            batch_id: batch.map(Into::into),
            op_ids: ids.iter().map(|id| OpId::new(format!("op-{id}"))).collect(),
            kind,
            message_ids: ids.iter().map(|id| MessageId::from(*id)).collect(),
            conversations,
            undo_until: batch.map(|_| "2026-12-01T11:00:00Z".to_owned()),
            left_out: 1,
        }
    }

    #[test]
    fn results_merge_into_one_named_after_the_last_step() {
        assert_eq!(merge_mail_results(Vec::new()), None);
        let merged = merge_mail_results(vec![
            result(None, MailActionKind::MarkRead, &["m1", "m2"], 0),
            result(Some("batch-3"), MailActionKind::Flag, &["m2", "m3"], 2),
            result(Some("batch-4"), MailActionKind::Archive, &["m1"], 1),
        ])
        .unwrap();
        assert_eq!(
            merged.batch_id.as_ref().map(nail_api::MailBatchId::as_str),
            Some("batch-3")
        );
        assert_eq!(merged.undo_until.as_deref(), Some("2026-12-01T11:00:00Z"));
        assert_eq!(merged.kind, MailActionKind::Archive);
        assert_eq!(
            merged.message_ids,
            ["m1", "m2", "m3"].map(MessageId::from).to_vec()
        );
        assert_eq!(merged.op_ids.len(), 5);
        assert_eq!((merged.conversations, merged.left_out), (2, 3));
    }

    #[tokio::test]
    async fn steps_run_one_request_each_and_answer_once() {
        let steps = vec![
            MailStep::new(
                vec![MessageTarget::message("m1")],
                MailAction::MarkRead { read: true },
            ),
            MailStep::new(vec![MessageTarget::message("m1")], MailAction::Archive),
        ];
        let mut sent = Vec::new();
        let answer = run_one_by_one(steps.clone(), |request| {
            sent.push(request.clone());
            let Request::ApplyMailAction { action, .. } = request else {
                panic!("a mail action");
            };
            std::future::ready(Ok(Response::MailActionQueued {
                result: result(Some("batch-1"), action.kind(), &["m1"], 0),
            }))
        })
        .await
        .unwrap();
        assert_eq!(
            sent,
            steps.iter().map(MailStep::request).collect::<Vec<_>>()
        );
        let Response::MailActionQueued { result } = answer else {
            panic!("one answer");
        };
        assert_eq!(result.kind, MailActionKind::Archive);
        // A failing step fails the write; no steps reach no messages.
        let failed = run_one_by_one(steps, |_| {
            std::future::ready(Err(ApiError::not_found("m1")))
        })
        .await;
        assert_eq!(failed.unwrap_err().code, nail_api::ErrorCode::NotFound);
        let none = run_one_by_one(Vec::new(), |_| std::future::ready(Ok(Response::Done))).await;
        assert_eq!(
            none.unwrap_err().localized.map(|l| l.id),
            Some(MailActionIssue::NoMessages.message_id())
        );
    }
}
