//! `GetTagStates` (R12, ADR 0272): the label / category window's checked,
//! mixed and unchecked tags over its targets, a whole list included,
//! counted in the core (`nail_api::mail_actions::TagStateCounts::count`)
//! over the messages a tag change on the same targets reaches.
//!
//! Slot of the R12 core list package: until it lands the request answers
//! `unsupported` and the UI keeps counting the rows it holds.

use nail_api::ApiError;
use nail_api::mail_actions::{MessageTarget, TagStateCounts};

use crate::conversations::FolderFilter;
use crate::error::Result;

/// The tag states of `targets` (`filter`: a remote session's grant). The
/// package makes this an `async` method of `Service` (it reads the store).
pub(crate) fn tag_states(
    targets: &[MessageTarget],
    filter: Option<&FolderFilter>,
) -> Result<TagStateCounts> {
    let _ = (targets, filter);
    Err(ApiError::unsupported("tag states are not counted by this core yet").into())
}

#[cfg(test)]
mod tests {
    use crate::testing::TempService;
    use nail_api::{ErrorCode, Request, Response};

    #[tokio::test]
    async fn the_slot_answers_unsupported() {
        let t = TempService::quiet();
        let answer = t
            .service
            .handle(Request::GetTagStates { targets: vec![] })
            .await;
        assert!(
            matches!(
                answer,
                Response::Error {
                    code: ErrorCode::Unsupported,
                    ..
                }
            ),
            "{answer:?}"
        );
    }
}
