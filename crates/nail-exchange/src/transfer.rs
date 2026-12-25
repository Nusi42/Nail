//! Either side of a move between mailboxes or accounts of API engines (plan
//! M4c WP123): an Exchange mailbox (an [`ExchangeMailEngine`] plus the
//! shared mailbox, `None` = the user's) or an account of a [`MailApiEngine`]
//! (Gmail).
//!
//! Graph cannot move between mailboxes, EWS only where the server allows it,
//! and nothing moves between accounts. The core therefore files a copy in
//! the target and then deletes at the source (`nail-core` `api_moves.rs`,
//! ADR 0286).

use nail_api::engine::{EngineError, MailApiEngine, RemoteWrite, WriteOutcome};
use nail_api::exchange::engine::ExchangeMailEngine;

/// One side of a move.
#[derive(Clone, Copy)]
pub enum ApiMailbox<'a> {
    /// A mailbox of an Exchange account.
    Exchange {
        /// The account's engine.
        engine: &'a dyn ExchangeMailEngine,
        /// A shared / delegate mailbox (`None` = the user's).
        mailbox: Option<&'a str>,
    },
    /// An account of a REST mail engine (Gmail).
    Api(&'a dyn MailApiEngine),
}

impl std::fmt::Debug for ApiMailbox<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exchange { mailbox, .. } => f
                .debug_struct("Exchange")
                .field("mailbox", mailbox)
                .finish_non_exhaustive(),
            Self::Api(_) => f.write_str("Api"),
        }
    }
}

impl ApiMailbox<'_> {
    /// The raw bytes of a message.
    pub async fn fetch(&self, remote_id: &str) -> Result<Vec<u8>, EngineError> {
        match self {
            Self::Exchange { engine, mailbox } => engine.fetch_mime(*mailbox, remote_id).await,
            Self::Api(engine) => engine.fetch_raw(remote_id).await,
        }
    }

    /// Carries out a write.
    pub async fn write(&self, write: &RemoteWrite) -> Result<WriteOutcome, EngineError> {
        match self {
            Self::Exchange { engine, mailbox } => engine.write(*mailbox, write).await,
            Self::Api(engine) => engine.write(write).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use nail_api::ErrorCode;
    use nail_api::engine::{BoxFuture, DeltaOutcome};
    use nail_api::exchange::InferenceClassification;
    use nail_api::exchange::engine::{ExchangeServerInfo, HierarchyOutcome};

    use super::*;

    /// An Exchange engine with one message, `m1` of a shared mailbox, and
    /// only the methods an engine has to bring.
    #[derive(Debug)]
    struct Fake;

    const SHARED: &str = "support@contoso.example";

    fn found(mailbox: Option<&str>, id: &str) -> Result<(), EngineError> {
        if (mailbox, id) == (Some(SHARED), "m1") {
            Ok(())
        } else {
            Err(EngineError::permanent(ErrorCode::NotFound, "gone"))
        }
    }

    impl ExchangeMailEngine for Fake {
        fn server_info(&self) -> BoxFuture<'_, Result<ExchangeServerInfo, EngineError>> {
            Box::pin(async { Ok(ExchangeServerInfo::default()) })
        }
        fn folder_hierarchy<'a>(
            &'a self,
            _: Option<&'a str>,
            _: Option<&'a str>,
        ) -> BoxFuture<'a, Result<HierarchyOutcome, EngineError>> {
            Box::pin(async { Ok(HierarchyOutcome::CursorExpired) })
        }
        fn folder_items<'a>(
            &'a self,
            _: Option<&'a str>,
            _: &'a str,
            _: Option<&'a str>,
            _: Option<i64>,
        ) -> BoxFuture<'a, Result<DeltaOutcome, EngineError>> {
            Box::pin(async { Ok(DeltaOutcome::CursorExpired) })
        }
        fn fetch_item<'a>(
            &'a self,
            _: Option<&'a str>,
            _: &'a str,
        ) -> BoxFuture<'a, Result<nail_api::engine::RemoteMessage, EngineError>> {
            Box::pin(async { Err(EngineError::permanent(ErrorCode::Unsupported, "fake")) })
        }
        fn fetch_mime<'a>(
            &'a self,
            mailbox: Option<&'a str>,
            remote_id: &'a str,
        ) -> BoxFuture<'a, Result<Vec<u8>, EngineError>> {
            Box::pin(async move { found(mailbox, remote_id).map(|()| b"raw".to_vec()) })
        }
        fn write<'a>(
            &'a self,
            mailbox: Option<&'a str>,
            write: &'a RemoteWrite,
        ) -> BoxFuture<'a, Result<WriteOutcome, EngineError>> {
            Box::pin(async move {
                let RemoteWrite::Delete { remote_id } = write else {
                    return Err(EngineError::permanent(ErrorCode::Unsupported, "fake"));
                };
                found(mailbox, remote_id).map(|()| WriteOutcome::Done { remote_id: None })
            })
        }
        fn classify<'a>(
            &'a self,
            _: Option<&'a str>,
            _: &'a [String],
            _: InferenceClassification,
            _: bool,
        ) -> BoxFuture<'a, Result<(), EngineError>> {
            Box::pin(async { Ok(()) })
        }
        fn wait_for_changes<'a>(
            &'a self,
            _: Option<&'a str>,
            _: &'a [String],
            _: u32,
        ) -> BoxFuture<'a, Result<Option<Vec<String>>, EngineError>> {
            Box::pin(async { Ok(None) })
        }
    }

    #[tokio::test]
    async fn a_shared_mailbox_is_named_in_every_request() {
        let shared = ApiMailbox::Exchange {
            engine: &Fake,
            mailbox: Some(SHARED),
        };
        let own = ApiMailbox::Exchange {
            engine: &Fake,
            mailbox: None,
        };
        let delete = RemoteWrite::Delete {
            remote_id: "m1".into(),
        };
        assert_eq!(shared.fetch("m1").await.unwrap(), b"raw");
        assert!(shared.write(&delete).await.is_ok());
        assert_eq!(own.fetch("m1").await.unwrap_err().code, ErrorCode::NotFound);
        assert_eq!(
            own.write(&delete).await.unwrap_err().code,
            ErrorCode::NotFound
        );
        assert!(format!("{shared:?}").contains(SHARED));
    }

    /// R15 (ADR 0281): an engine without hidden folders refuses the
    /// Snoozed folder instead of creating a visible one.
    #[tokio::test]
    async fn hidden_folders_are_unsupported_by_default() {
        let err = Fake.hidden_folder(None, "Snoozed", true).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::Unsupported);
        assert!(!err.retryable);
    }
}
