//! Partial sends (R12, ADR 0272): `RetrySend` and `DismissSend`, and the
//! per-copy send state (`nail_api::compose::SendCopy`) the sender records
//! with each outbox entry (store schema v31, `outbox.copies_json`).
//!
//! Slot of the R12 core sending package: until it lands both requests
//! answer `not_found` for an unknown entry, else `unsupported`, and the
//! sender keeps sending every copy.

use nail_api::{ApiError, OutboxId, Response};

use crate::error::Result;
use crate::service::Service;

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

    /// Sends the copies of a failed entry that did not go out.
    pub(crate) async fn retry_send(&self, outbox_id: &OutboxId) -> Result<Response> {
        self.outbox_entry(outbox_id).await?;
        Err(
            ApiError::unsupported("retrying single copies is not supported by this core yet")
                .into(),
        )
    }

    /// Gives up the copies of a partly sent entry that did not go out.
    pub(crate) async fn dismiss_send(&self, outbox_id: &OutboxId) -> Result<Response> {
        self.outbox_entry(outbox_id).await?;
        Err(
            ApiError::unsupported("dismissing single copies is not supported by this core yet")
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::TempService;
    use nail_api::{ErrorCode, Request, Response};

    #[tokio::test]
    async fn the_slots_know_no_unknown_entries() {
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
}
