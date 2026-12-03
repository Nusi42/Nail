//! Schema v30 (R12, ADR 0272): the tag line's facts of each message
//! (`nail_api::SummaryFacts`), stored so the list never loads a message for
//! them.
//!
//! * `attachment_count` — the reader's attachments; `NULL` = not known yet
//!   (rows from before v30, headers-only rows without a structure);
//! * `invitation` — the iTIP method's wire name (`request`, `cancel`, …) of
//!   the calendar part; `NULL` = none;
//! * `warning` — the `SummaryWarning` wire name (`link`, `sender`,
//!   `attachment`); `NULL` = none.
//!
//! Slot of the R12 core list package, which writes and reads them (and may
//! add a backfill from stored bodies to the v30 entry of `MIGRATIONS`).

/// The v30 migration.
pub(crate) const V30: &str = "
ALTER TABLE messages ADD COLUMN attachment_count INTEGER;
ALTER TABLE messages ADD COLUMN invitation TEXT;
ALTER TABLE messages ADD COLUMN warning TEXT;
";
