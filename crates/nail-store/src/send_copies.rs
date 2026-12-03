//! Schema v31 (R12, ADR 0272): the copies of an outbox entry and what became
//! of each (`nail_api::compose::SendCopy`), as a JSON array in
//! `outbox.copies_json`; `NULL` until the first attempt built the message.
//! A copy that went out is never sent again.
//!
//! Slot of the R12 core sending package, which writes and reads it.

/// The v31 migration.
pub(crate) const V31: &str = "ALTER TABLE outbox ADD COLUMN copies_json TEXT;";
