//! The flowed preview backfill's marker (R14, ADR 0278).
//!
//! R13 (ADR 0277) decodes `text/plain; format=flowed` bodies in `nail-mime`,
//! but previews and search entries of mail stored before it keep their
//! hard-wrapped text. The core's start-up maintenance rebuilds them once
//! from the stored bodies (`nail-core` `ingest`, run from
//! `search::run_maintenance` after the facts backfill of ADR 0272); this
//! marker records that the pass ran to its end, so later starts skip it.
//! Mail stored since R13 got the decoded text when it was stored.

use crate::error::Result;
use crate::store::Store;

/// The setting that records a complete flowed preview backfill (a
/// store-internal marker, not a user setting).
const FLOWED_PREVIEWS_BACKFILLED_KEY: &str = "mail.flowed-previews-backfilled";

impl Store {
    /// Whether the flowed preview backfill ran to its end.
    pub fn flowed_previews_backfilled(&self) -> Result<bool> {
        Ok(self
            .setting::<bool>(FLOWED_PREVIEWS_BACKFILLED_KEY)?
            .unwrap_or(false))
    }

    /// Records that the flowed preview backfill ran to its end: later
    /// starts skip it.
    pub fn mark_flowed_previews_backfilled(&self) -> Result<()> {
        self.set_setting(FLOWED_PREVIEWS_BACKFILLED_KEY, &true)
    }
}

#[cfg(test)]
mod tests {
    use crate::Store;

    #[test]
    fn the_marker_is_set_once_and_kept() {
        let store = Store::open_in_memory().unwrap();
        assert!(!store.flowed_previews_backfilled().unwrap());
        store.mark_flowed_previews_backfilled().unwrap();
        assert!(store.flowed_previews_backfilled().unwrap());
    }
}
