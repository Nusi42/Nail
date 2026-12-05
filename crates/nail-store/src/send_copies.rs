//! Schema v31 (R12, ADR 0272): the copies of an outbox entry and what became
//! of each (`nail_api::compose::SendCopy`), as a JSON array in
//! `outbox.copies_json`; `NULL` until the first attempt built the message.
//! A copy that went out is never sent again.
//!
//! The sender records the copies before it sends the first one and again
//! after each copy the server accepted or refused
//! ([`Store::record_send_copies`]), so a copy that went out stays known even
//! when Nail stops in the middle of an attempt; the attempt's outcome and
//! its copies are written together ([`Store::finish_send_with_copies`]).
//! [`Store::dismiss_send`] gives up the copies that did not go out.
//!
//! Schema v33 (R12 review, ADR 0273): `outbox.side_effects_done` records
//! that the side effects of a sent message (Sent copy, answered flag,
//! on-send rules, `message.sent`) ran. They are owed from the moment any
//! copy went out ([`Store::send_side_effects_owed`]) and claimed once
//! ([`Store::claim_send_side_effects`]), so an attempt cut short by a crash,
//! a retry that sends only the missing copies, or `DismissSend` still runs
//! them, and nothing runs them twice.
//!
//! Schema v34 (R14, ADR 0278): `outbox.message_id` is the `Message-ID`
//! (without angle brackets) of the entry's message, stored when the first
//! attempt builds it ([`Store::claim_outbox_message_id`]); every copy and
//! every retry of the entry carry it. `NULL` until then.

use nail_api::compose::{SendCopy, SendCopyState};
use nail_api::{OutboxEntry, OutboxId, OutboxState};
use rusqlite::params;

use crate::compose::{
    SendOutcome, entry_in_tx, finish_send_in_tx, mark_sent_in_tx, parse_outbox_id, state_str,
};
use crate::error::{Error, Result};
use crate::store::Store;
use crate::util::SQL_NOW as NOW;

/// The v31 migration.
pub(crate) const V31: &str = "ALTER TABLE outbox ADD COLUMN copies_json TEXT;";

/// The v33 migration. Entries sent before it ran their side effects.
pub(crate) const V33: &str = "
ALTER TABLE outbox ADD COLUMN side_effects_done INTEGER NOT NULL DEFAULT 0
    CHECK (side_effects_done IN (0, 1));
UPDATE outbox SET side_effects_done = 1 WHERE state = 'sent';
";

/// The v34 migration (R14, ADR 0278): the entry's stored `Message-ID`.
pub(crate) const V34: &str = "ALTER TABLE outbox ADD COLUMN message_id TEXT;";

/// Whether any copy of an entry went out.
fn any_sent(entry: &OutboxEntry) -> bool {
    entry.copies.iter().any(|c| c.state == SendCopyState::Sent)
}

/// Whether the side effects of entry `n` ran.
fn side_effects_done_in_tx(tx: &rusqlite::Transaction<'_>, n: i64) -> Result<bool> {
    Ok(tx.query_row(
        "SELECT side_effects_done FROM outbox WHERE id = ?1",
        [n],
        |r| r.get(0),
    )?)
}

/// The copies stored in column `index` (`NULL` = none yet).
pub(crate) fn copies_from_sql(
    index: usize,
    text: Option<String>,
) -> rusqlite::Result<Vec<SendCopy>> {
    text.map_or_else(
        || Ok(Vec::new()),
        |text| {
            serde_json::from_str(&text).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    index,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })
        },
    )
}

/// The copies as stored (`NULL` while there are none).
pub(crate) fn copies_to_sql(copies: &[SendCopy]) -> Result<Option<String>> {
    if copies.is_empty() {
        return Ok(None);
    }
    Ok(Some(serde_json::to_string(copies)?))
}

/// The copies of an entry the user sends again: refused copies are
/// pending again (their last error cleared), sent copies stay sent.
pub(crate) fn pending_again(copies: Vec<SendCopy>) -> Vec<SendCopy> {
    copies
        .into_iter()
        .map(|copy| {
            if copy.state == SendCopyState::Failed {
                SendCopy::pending(copy.kind, &copy.recipients)
            } else {
                copy
            }
        })
        .collect()
}

fn write_copies(tx: &rusqlite::Transaction<'_>, n: i64, copies: &[SendCopy]) -> Result<()> {
    tx.execute(
        &format!("UPDATE outbox SET copies_json = ?2, updated_at = {NOW} WHERE id = ?1"),
        params![n, copies_to_sql(copies)?],
    )?;
    Ok(())
}

/// [`Error::Conflict`] unless the entry is `sending`.
fn check_sending(entry: &OutboxEntry) -> Result<()> {
    if entry.state == OutboxState::Sending {
        return Ok(());
    }
    Err(Error::Conflict(format!(
        "outbox entry {} is {}",
        entry.id,
        state_str(entry.state)
    )))
}

impl Store {
    /// The `Message-ID` of entry `id`'s message (R14, ADR 0278): the stored
    /// one, else `candidate`, which is stored. The first attempt that builds
    /// the message stores its id; every later build (a retry, the copies)
    /// gets that id back, so all copies of one message share it.
    pub fn claim_outbox_message_id(&self, id: &OutboxId, candidate: &str) -> Result<String> {
        let n = parse_outbox_id(id)?;
        self.with_tx(|tx| {
            let changed = tx.execute(
                &format!(
                    "UPDATE outbox SET message_id = COALESCE(message_id, ?2),                      updated_at = {NOW} WHERE id = ?1"
                ),
                params![n, candidate],
            )?;
            if changed == 0 {
                return Err(Error::not_found("outbox entry", id));
            }
            Ok(tx.query_row(
                "SELECT message_id FROM outbox WHERE id = ?1",
                [n],
                |r| r.get(0),
            )?)
        })
    }

    /// Records the copies of an entry being sent (before the first copy
    /// goes out and after each one). Fails with [`Error::Conflict`] unless
    /// the entry is `sending`.
    pub fn record_send_copies(&self, id: &OutboxId, copies: &[SendCopy]) -> Result<OutboxEntry> {
        let n = parse_outbox_id(id)?;
        self.with_tx(|tx| {
            check_sending(&entry_in_tx(tx, n)?)?;
            write_copies(tx, n, copies)?;
            entry_in_tx(tx, n)
        })
    }

    /// [`Store::finish_send`] with the attempt's copies, in one
    /// transaction.
    pub fn finish_send_with_copies(
        &self,
        id: &OutboxId,
        outcome: &SendOutcome,
        copies: &[SendCopy],
    ) -> Result<OutboxEntry> {
        let n = parse_outbox_id(id)?;
        self.with_tx(|tx| {
            check_sending(&entry_in_tx(tx, n)?)?;
            write_copies(tx, n, copies)?;
            finish_send_in_tx(tx, n, outcome)
        })
    }

    /// Whether the side effects of a sent message are owed: a copy went
    /// out and they have not run yet.
    pub fn send_side_effects_owed(&self, id: &OutboxId) -> Result<bool> {
        let n = parse_outbox_id(id)?;
        self.with_tx(|tx| Ok(any_sent(&entry_in_tx(tx, n)?) && !side_effects_done_in_tx(tx, n)?))
    }

    /// Claims the side effects of a sent message: `true` exactly once, the
    /// first time this is asked after a copy went out (the caller runs
    /// them then).
    pub fn claim_send_side_effects(&self, id: &OutboxId) -> Result<bool> {
        let n = parse_outbox_id(id)?;
        self.with_tx(|tx| {
            if !any_sent(&entry_in_tx(tx, n)?) {
                return Ok(false);
            }
            Ok(tx.execute(
                "UPDATE outbox SET side_effects_done = 1 WHERE id = ?1 AND side_effects_done = 0",
                [n],
            )? > 0)
        })
    }

    /// `DismissSend`: gives up the copies of a partly sent entry that did
    /// not go out. The entry becomes `sent` (its copies stay as they were,
    /// so the missing recipients remain known) and its draft is deleted.
    /// Fails with [`Error::Conflict`] unless the entry failed with a copy
    /// sent.
    pub fn dismiss_send(&self, id: &OutboxId) -> Result<OutboxEntry> {
        let n = parse_outbox_id(id)?;
        self.with_tx(|tx| {
            let entry = entry_in_tx(tx, n)?;
            if entry.state != OutboxState::Failed || !entry.partly_sent() {
                return Err(Error::Conflict(format!(
                    "outbox entry {id} is not a failed, partly sent message"
                )));
            }
            mark_sent_in_tx(tx, n, &entry.draft_id)?;
            entry_in_tx(tx, n)
        })
    }
}

#[cfg(test)]
mod tests {
    use nail_api::compose::{SendCopy, SendCopyKind, SendCopyState};
    use nail_api::{AccountKind, ErrorCode, OutboxState, testing};

    use crate::test_store::store_with;
    use crate::{Error, SendOutcome, Store};

    fn copy(kind: SendCopyKind, to: &str, state: SendCopyState) -> SendCopy {
        SendCopy {
            state,
            ..SendCopy::pending(kind, &[to.to_owned()])
        }
    }

    /// A store with one entry claimed for sending.
    fn claimed() -> (Store, nail_api::OutboxEntry) {
        let store = store_with(&testing::account("a1", AccountKind::Imap), &[]);
        let mut draft = nail_api::Draft::new("me@example.com");
        draft.to = vec![nail_api::Address {
            name: None,
            email: "bob@example.org".into(),
        }];
        draft.subject = "Hi".into();
        let id = store.save_draft(&draft).unwrap();
        let entry = store.schedule_send(&id, &"a1".into(), 0).unwrap();
        assert!(
            entry.copies.is_empty(),
            "no copies before the first attempt"
        );
        let mut claimed = store.claim_due_sends(0).unwrap();
        assert_eq!(claimed.len(), 1);
        (store, claimed.remove(0))
    }

    fn refused() -> SendOutcome {
        SendOutcome::Failed {
            error: ErrorCode::Rejected,
            message: "550 no such user".into(),
        }
    }

    /// R14 (ADR 0278): the first build's `Message-ID` is stored and every
    /// later build (a retry, after a failed attempt) gets it back.
    #[test]
    fn the_first_message_id_is_kept_for_retries() {
        let (store, entry) = claimed();
        let first = store
            .claim_outbox_message_id(&entry.id, "first@example.com")
            .unwrap();
        assert_eq!(first, "first@example.com");
        store.finish_send(&entry.id, &refused()).unwrap();
        let again = store
            .claim_outbox_message_id(&entry.id, "second@example.com")
            .unwrap();
        assert_eq!(again, "first@example.com", "a retry reuses the stored id");
        assert!(matches!(
            store.claim_outbox_message_id(&"outbox-999".into(), "x@example.com"),
            Err(Error::NotFound { .. })
        ));
    }

    /// R12 (ADR 0272): the copies survive with the entry; a retry makes
    /// refused copies pending and keeps sent ones; the entry can no longer
    /// become a draft; dismissing gives up the rest.
    #[test]
    fn copies_are_recorded_retried_and_dismissed() {
        let (store, entry) = claimed();
        let copies = vec![
            copy(
                SendCopyKind::Visible,
                "bob@example.org",
                SendCopyState::Sent,
            ),
            copy(
                SendCopyKind::Bcc,
                "carol@example.net",
                SendCopyState::Failed,
            ),
        ];
        let recorded = store.record_send_copies(&entry.id, &copies[..1]).unwrap();
        assert_eq!(recorded.copies, copies[..1]);
        let failed = store
            .finish_send_with_copies(&entry.id, &refused(), &copies)
            .unwrap();
        assert_eq!(failed.state, OutboxState::Failed);
        assert_eq!(failed.copies, copies);
        assert!(failed.partly_sent());
        assert_eq!(failed.missing_recipients(), ["carol@example.net"]);
        // Not sending any more: copies are no longer recorded.
        assert!(matches!(
            store.record_send_copies(&entry.id, &copies),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.cancel_send(&entry.id),
            Err(Error::Conflict(m)) if m.contains("partly sent")
        ));
        let retried = store.retry_send(&entry.id, 0).unwrap();
        assert_eq!(
            (retried.state, retried.attempts),
            (OutboxState::Scheduled, 0)
        );
        assert_eq!(retried.copies[0].state, SendCopyState::Sent);
        assert_eq!(retried.copies[1].state, SendCopyState::Pending);
        assert_eq!(retried.copies[1].error, None);
        assert!(matches!(
            store.dismiss_send(&entry.id),
            Err(Error::Conflict(_))
        ));
        store.claim_due_sends(0).unwrap();
        store
            .finish_send_with_copies(&entry.id, &refused(), &copies)
            .unwrap();
        let dismissed = store.dismiss_send(&entry.id).unwrap();
        assert_eq!(dismissed.state, OutboxState::Sent);
        assert_eq!(
            dismissed.copies, copies,
            "the missing recipients stay known"
        );
        assert!(
            store.get_draft(&entry.draft_id).is_err(),
            "the draft is gone"
        );
        assert_eq!(store.list_outbox().unwrap(), []);
    }

    /// R12 review: the side effects are owed once a copy went out, whichever
    /// copy it was, and are claimed exactly once, also across a crash.
    #[test]
    fn side_effects_are_owed_after_any_sent_copy_and_claimed_once() {
        let (store, entry) = claimed();
        assert!(!store.send_side_effects_owed(&entry.id).unwrap());
        assert!(
            !store.claim_send_side_effects(&entry.id).unwrap(),
            "nothing sent"
        );
        // Only a Bcc copy went out, then Nail stopped mid-attempt.
        let copies = vec![
            copy(
                SendCopyKind::Visible,
                "bob@example.org",
                SendCopyState::Failed,
            ),
            copy(SendCopyKind::Bcc, "carol@example.net", SendCopyState::Sent),
        ];
        store.record_send_copies(&entry.id, &copies).unwrap();
        assert_eq!(store.recover_sending().unwrap(), 1);
        assert!(store.send_side_effects_owed(&entry.id).unwrap());
        assert!(store.claim_send_side_effects(&entry.id).unwrap());
        assert!(!store.send_side_effects_owed(&entry.id).unwrap());
        assert!(!store.claim_send_side_effects(&entry.id).unwrap(), "once");
    }

    #[test]
    fn only_partly_sent_failures_are_dismissed() {
        let (store, entry) = claimed();
        let nothing_sent = vec![copy(
            SendCopyKind::Visible,
            "bob@example.org",
            SendCopyState::Failed,
        )];
        store
            .finish_send_with_copies(&entry.id, &refused(), &nothing_sent)
            .unwrap();
        assert!(matches!(
            store.dismiss_send(&entry.id),
            Err(Error::Conflict(_))
        ));
        // Nothing went out: it may still become a draft.
        assert_eq!(store.cancel_send(&entry.id).unwrap(), entry.draft_id);
    }

    #[test]
    fn copies_round_trip_through_the_column() {
        assert_eq!(super::copies_to_sql(&[]).unwrap(), None);
        assert_eq!(super::copies_from_sql(0, None).unwrap(), []);
        let copies = vec![copy(
            SendCopyKind::Bcc,
            "Carol@Example.net ",
            SendCopyState::Sent,
        )];
        let text = super::copies_to_sql(&copies).unwrap();
        assert_eq!(super::copies_from_sql(0, text).unwrap(), copies);
        assert!(super::copies_from_sql(3, Some("{".into())).is_err());
    }
}
