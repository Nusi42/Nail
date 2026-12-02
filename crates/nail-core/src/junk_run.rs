//! The junk filter run on demand (R10, ADR 0264): `RunJunkFilter` on a
//! selection or a whole folder list.
//!
//! Contract: the targets resolve like `ApplyMailAction`'s (list targets with
//! `as_of`, in parts); the accounts' classifiers score the messages without
//! learning from them; messages with a verdict of the user, or in Junk or
//! Trash, are skipped; junk is moved to Junk or marked per the account's
//! `JunkSettings`, as one mail batch undone with `UndoMailAction`; the
//! answer counts what happened (`nail_api::triage::JunkRunResult`).
//!
//! The core package of R10 (P1) implements it; until then the request is
//! answered `unsupported`.

use nail_api::{ApiError, MessageTarget, Response};

use crate::error::Result;
use crate::service::Service;

/// `RunJunkFilter` on `targets`.
pub(crate) fn run(_service: &Service, _targets: &[MessageTarget]) -> Result<Response> {
    Err(ApiError::unsupported("running the junk filter on demand is not available yet").into())
}
