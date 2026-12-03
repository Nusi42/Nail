//! Partial sends (R12, ADR 0272): `RetrySend` and `DismissSend`, and the
//! per-copy send state (`nail_api::compose::SendCopy`) the sender records
//! with each outbox entry (store schema v31, `outbox.copies_json`).
//!
//! An outbox entry goes out as one or more copies: the visible copy (`To` /
//! `Cc`, and the Bcc recipients too when the message is not encrypted) and,
//! for an encrypted message, one copy per Bcc recipient
//! (`crypto::secure_outgoing`). Every transport takes one copy per call
//! with its own envelope: SMTP one transaction (a refused `RCPT` refuses
//! the whole copy), the Gmail, Graph and EWS engines one API send. So a
//! message that is not encrypted is one copy everywhere and has no partial
//! state: the API engines send its Bcc recipients in the same call as the
//! visible ones, and SMTP in the same transaction.
//!
//! Every attempt builds the message again and sends only the copies whose
//! recorded copy ([`SendCopy::same_copy`]) is not `sent` ([`plan_copies`]);
//! the copies are recorded before the first one goes out and after each
//! one, so a copy that went out is never sent again, not even after a
//! crash in the middle of an attempt.

use nail_api::compose::{SendCopy, SendCopyState};
use nail_api::{ApiError, ErrorCode, LocalizedMessage, OutboxId, OutboxState, Response};

use crate::error::{CoreError, Result};
use crate::service::Service;
use nail_util::time::unix_now;

/// The copies an attempt sends, in the order of the rebuilt message's
/// copies: a rebuilt copy whose recorded copy went out stays `sent` (and
/// is skipped), every other one is pending. Recorded copies that went out
/// and match no rebuilt copy are kept after them, so what was sent stays
/// known.
#[must_use]
pub(crate) fn plan_copies(recorded: &[SendCopy], rebuilt: Vec<SendCopy>) -> Vec<SendCopy> {
    let sent = |copy: &SendCopy| {
        recorded
            .iter()
            .find(|r| r.state == SendCopyState::Sent && r.same_copy(copy))
            .cloned()
    };
    let mut out: Vec<SendCopy> = rebuilt
        .into_iter()
        .map(|copy| sent(&copy).unwrap_or(copy))
        .collect();
    let gone: Vec<SendCopy> = recorded
        .iter()
        .filter(|r| r.state == SendCopyState::Sent && !out.iter().any(|c| c.same_copy(r)))
        .cloned()
        .collect();
    out.extend(gone);
    out
}

/// The diagnostic text of a failed attempt: the error, and who did not
/// get the message when some copy went out.
#[must_use]
pub(crate) fn partial_message(copies: &[SendCopy], message: &str) -> String {
    let any_sent = copies.iter().any(|c| c.state == SendCopyState::Sent);
    let missing: Vec<&str> = copies
        .iter()
        .filter(|c| c.state != SendCopyState::Sent)
        .flat_map(|c| c.recipients.iter().map(String::as_str))
        .collect();
    if any_sent && !missing.is_empty() {
        format!("{message} (not sent to {})", missing.join(", "))
    } else {
        message.to_owned()
    }
}

/// `conflict` with the user-facing text `id` (`core.ftl`).
fn conflict(message: String, id: &str) -> CoreError {
    ApiError::new(ErrorCode::Conflict, message)
        .with_localized(LocalizedMessage::new(id))
        .into()
}

impl Service {
    /// The entry, or `not_found`.
    async fn outbox_entry(&self, outbox_id: &OutboxId) -> Result<nail_api::OutboxEntry> {
        let id = outbox_id.clone();
        Ok(self
            .inner
            .store
            .call(move |s| s.get_outbox_entry(&id))
            .await?)
    }

    /// `RetrySend`: a failed entry goes out again now; the sender sends
    /// only its copies that did not go out.
    pub(crate) async fn retry_send(&self, outbox_id: &OutboxId) -> Result<Response> {
        let entry = self.outbox_entry(outbox_id).await?;
        let not_failed = || {
            conflict(
                format!("outbox entry {outbox_id} has not failed"),
                "outbox-not-failed",
            )
        };
        if entry.state != OutboxState::Failed {
            return Err(not_failed());
        }
        let id = outbox_id.clone();
        let entry = self
            .inner
            .store
            .call(move |s| s.retry_send(&id, unix_now()))
            .await
            .map_err(|err| match err {
                nail_store::Error::Conflict(_) => not_failed(),
                other => other.into(),
            })?;
        crate::outbox::send_status(self, &entry, None);
        self.inner.outbox_wake.notify_one();
        Ok(Response::SendQueued {
            entry: Box::new(entry),
        })
    }

    /// `DismissSend`: gives up the copies of a partly sent entry that did
    /// not go out; the entry becomes `sent` and its draft is deleted. Side
    /// effects still owed (an attempt cut short) run now.
    pub(crate) async fn dismiss_send(&self, outbox_id: &OutboxId) -> Result<Response> {
        let entry = self.outbox_entry(outbox_id).await?;
        let refused = || {
            conflict(
                format!("outbox entry {outbox_id} is not a failed, partly sent message"),
                "outbox-not-partly-sent",
            )
        };
        if entry.state != OutboxState::Failed || !entry.partly_sent() {
            return Err(refused());
        }
        // Side effects an attempt cut short left owed (R12 review, ADR
        // 0273): built before the draft goes.
        let owed = {
            let id = outbox_id.clone();
            self.inner
                .store
                .call(move |s| s.send_side_effects_owed(&id))
                .await?
        };
        let sent = if owed {
            // Boxed: building a message is a large future.
            match Box::pin(self.build_copies(&entry)).await {
                Ok(built) => Some(built.into_sent()),
                Err(err) => {
                    tracing::warn!(outbox = %outbox_id, %err, "cannot build a dismissed message's Sent copy");
                    None
                }
            }
        } else {
            None
        };
        let id = outbox_id.clone();
        let updated = self
            .inner
            .store
            .call(move |s| s.dismiss_send(&id))
            .await
            .map_err(|err| match err {
                nail_store::Error::Conflict(_) => refused(),
                other => other.into(),
            })?;
        self.forget_plugin_headers(&entry.draft_id);
        crate::outbox::send_status(self, &updated, None);
        if let Some(sent) = sent {
            Box::pin(self.run_side_effects(outbox_id, sent)).await;
        }
        Ok(Response::Done)
    }

    /// The refusal of `CancelSend` for an entry with a copy out
    /// (`outbox-partly-sent`), when that is why it cannot be cancelled.
    pub(crate) async fn partly_sent_refusal(&self, outbox_id: &OutboxId) -> Option<CoreError> {
        let entry = self.outbox_entry(outbox_id).await.ok()?;
        entry.partly_sent().then(|| {
            conflict(
                format!("outbox entry {outbox_id} is partly sent"),
                "outbox-partly-sent",
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{partial_message, plan_copies};
    use crate::testing::TempService;
    use nail_api::compose::{SendCopy, SendCopyKind, SendCopyState};
    use nail_api::{ErrorCode, Request, Response};

    fn copy(kind: SendCopyKind, to: &[&str], state: SendCopyState) -> SendCopy {
        let to: Vec<String> = to.iter().map(|t| (*t).to_owned()).collect();
        SendCopy {
            state,
            ..SendCopy::pending(kind, &to)
        }
    }

    #[tokio::test]
    async fn unknown_entries_are_not_found() {
        let t = TempService::quiet();
        for request in [
            Request::RetrySend {
                outbox_id: "1".into(),
            },
            Request::DismissSend {
                outbox_id: "1".into(),
            },
        ] {
            let answer = t.service.handle(request).await;
            assert!(
                matches!(
                    answer,
                    Response::Error {
                        code: ErrorCode::NotFound,
                        ..
                    }
                ),
                "{answer:?}"
            );
        }
    }

    /// R12 (ADR 0272): a retry skips the copies that went out (matched by
    /// kind and recipients, whatever their order or spelling) and keeps
    /// the record of sent copies the rebuilt message no longer has.
    #[test]
    fn a_retry_sends_only_the_copies_not_sent() {
        use SendCopyKind::{Bcc, Visible};
        use SendCopyState::{Failed, Pending, Sent};
        let recorded = vec![
            copy(Visible, &["bob@example.org", "amy@example.org"], Sent),
            copy(Bcc, &["carol@example.net"], Failed),
            copy(Bcc, &["dave@example.net"], Sent),
            copy(Bcc, &["erin@example.net"], Sent),
        ];
        let rebuilt = vec![
            copy(Visible, &["Amy@Example.org", "bob@example.org"], Pending),
            copy(Bcc, &["carol@example.net"], Pending),
            copy(Bcc, &["dave@example.net"], Pending),
            copy(Bcc, &["frank@example.net"], Pending),
        ];
        let planned = plan_copies(&recorded, rebuilt);
        let states: Vec<(SendCopyKind, &str, SendCopyState)> = planned
            .iter()
            .map(|c| (c.kind, c.recipients[0].as_str(), c.state))
            .collect();
        assert_eq!(
            states,
            [
                (Visible, "amy@example.org", Sent),
                (Bcc, "carol@example.net", Pending),
                (Bcc, "dave@example.net", Sent),
                (Bcc, "frank@example.net", Pending),
                (Bcc, "erin@example.net", Sent),
            ]
        );
        // A first attempt: everything is pending.
        let first = plan_copies(&[], vec![copy(Visible, &["bob@example.org"], Pending)]);
        assert_eq!(first[0].state, Pending);
        // The same people in a copy of another kind is another copy.
        let other_kind = plan_copies(
            &[copy(Bcc, &["bob@example.org"], Sent)],
            vec![copy(Visible, &["bob@example.org"], Pending)],
        );
        assert_eq!(other_kind[0].state, Pending);
    }

    #[test]
    fn failures_name_the_recipients_not_reached_after_a_partial_send() {
        use SendCopyKind::{Bcc, Visible};
        use SendCopyState::{Failed, Pending, Sent};
        let partial = [
            copy(Visible, &["bob@example.org"], Sent),
            copy(Bcc, &["carol@example.net"], Failed),
            copy(Bcc, &["dave@example.net"], Pending),
        ];
        assert_eq!(
            partial_message(&partial, "550 no such user"),
            "550 no such user (not sent to carol@example.net, dave@example.net)"
        );
        let nothing = [copy(Visible, &["bob@example.org"], Failed)];
        assert_eq!(partial_message(&nothing, "offline"), "offline");
    }
}
