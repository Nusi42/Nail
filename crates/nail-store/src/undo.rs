//! The undo state of a recorded write (R9, ADR 0259): what an MCP audit
//! entry's undo handle ([`UndoHandle`]) shows now — undoable until when,
//! done, or expired — from the mail batch (`mail_batches`) or the PIM
//! change (`pim_changes`) it names.

use nail_api::mail_actions::MAIL_UNDO_SECS;
use nail_api::undo::{ChangeUndo, NotUndoableReason, PIM_UNDO_SECS, UndoHandle};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::mail_batches::parse_mail_batch_id;
use crate::pim::changes::{change_window, parse_pim_change_id};

/// What an audited write recorded about its undo (the `mcp_audit.undo`
/// column, JSON).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditUndo {
    /// The batch or change to undo.
    Handle(UndoHandle),
    /// The write has no undo.
    NotUndoable(NotUndoableReason),
}

/// The state of `handle`'s record at `now` (Unix seconds).
pub(crate) fn handle_state(conn: &Connection, handle: UndoHandle, now: i64) -> Result<ChangeUndo> {
    let (row, secs) = match &handle {
        UndoHandle::Mail { batch_id } => {
            let row = match parse_mail_batch_id(batch_id.as_str()) {
                Some(n) => conn
                    .query_row(
                        "SELECT state = 'undone', created_at FROM mail_batches WHERE id = ?1",
                        [n],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?,
                None => None,
            };
            (row, MAIL_UNDO_SECS)
        }
        UndoHandle::Pim { change_id } => {
            let row = match parse_pim_change_id(change_id.as_str()) {
                Some(n) => change_window(conn, n)?,
                None => None,
            };
            (row, PIM_UNDO_SECS)
        }
    };
    Ok(window_state(handle, row, secs, now))
}

/// The state of a record (`(undone, created_at)`, `None` = unknown or
/// purged) kept for `secs`.
fn window_state(handle: UndoHandle, row: Option<(bool, i64)>, secs: u64, now: i64) -> ChangeUndo {
    match row {
        Some((true, _)) => ChangeUndo::Done { handle },
        Some((false, at)) if undo_open(at, secs, now) => ChangeUndo::Undoable {
            handle,
            until: undo_until(at, secs),
        },
        _ => ChangeUndo::Expired { handle },
    }
}

/// When a write made at `created_at` and undoable for `secs` stops being
/// undoable (Unix seconds): the one rule of the mail and the PIM undo
/// windows.
#[must_use]
pub fn undo_deadline(created_at: i64, secs: u64) -> i64 {
    created_at.saturating_add(i64::try_from(secs).unwrap_or(i64::MAX))
}

/// Whether a write made at `created_at` is still undoable at `now`.
#[must_use]
pub fn undo_open(created_at: i64, secs: u64, now: i64) -> bool {
    undo_deadline(created_at, secs) > now
}

/// [`undo_deadline`] as the API shows it (RFC 3339, UTC).
#[must_use]
pub fn undo_until(created_at: i64, secs: u64) -> String {
    nail_util::time::rfc3339_utc(undo_deadline(created_at, secs))
}

/// Records made at or before this are past their window at `now`: purges
/// delete `created_at <= undo_closed_since(..)` (the complement of
/// [`undo_open`]).
pub(crate) fn undo_closed_since(now: i64, secs: u64) -> i64 {
    now.saturating_sub(i64::try_from(secs).unwrap_or(i64::MAX))
}

/// The audit entry's undo as the API shows it.
pub(crate) fn audit_state(conn: &Connection, undo: AuditUndo, now: i64) -> Result<ChangeUndo> {
    match undo {
        AuditUndo::Handle(handle) => handle_state(conn, handle, now),
        AuditUndo::NotUndoable(reason) => Ok(ChangeUndo::NotUndoable { reason }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    fn mail(n: u32) -> UndoHandle {
        UndoHandle::Mail {
            batch_id: format!("batch-{n}").into(),
        }
    }

    #[test]
    fn a_record_is_undoable_within_its_window_then_expired() {
        let open = window_state(mail(1), Some((false, 100)), 3600, 200);
        assert_eq!(
            open,
            ChangeUndo::Undoable {
                handle: mail(1),
                until: "1970-01-01T01:01:40Z".into(),
            }
        );
        assert_eq!(
            window_state(mail(1), Some((false, 100)), 3600, 3700),
            ChangeUndo::Expired { handle: mail(1) }
        );
        assert_eq!(
            window_state(mail(1), Some((true, 100)), 3600, 200),
            ChangeUndo::Done { handle: mail(1) }
        );
        assert_eq!(
            window_state(mail(1), None, 3600, 200),
            ChangeUndo::Expired { handle: mail(1) }
        );
    }

    #[test]
    fn the_window_closes_at_its_deadline_for_every_reader() {
        let (at, secs) = (100, 3600);
        let deadline = undo_deadline(at, secs);
        assert_eq!(deadline, 3700);
        assert!(undo_open(at, secs, deadline - 1));
        assert!(!undo_open(at, secs, deadline));
        // A purge at the deadline removes it, one second before keeps it.
        assert!(at <= undo_closed_since(deadline, secs));
        assert!(at > undo_closed_since(deadline - 1, secs));
        assert_eq!(undo_until(at, secs), "1970-01-01T01:01:40Z");
        assert_eq!(undo_deadline(i64::MAX - 1, secs), i64::MAX);
    }

    #[test]
    fn states_come_from_the_batches_and_the_changes() {
        let store = Store::open_in_memory().unwrap();
        store
            .with_conn(|conn| {
                conn.execute(
                    "INSERT INTO mail_batches (actor, kind, created_at, message_count)
                     VALUES ('mcp:mcp-1', 'archive', 1000, 3)",
                    [],
                )?;
                conn.execute(
                    "INSERT INTO pim_changes (actor, item_kind, change, item_id, collection_id,
                                              state, created_at)
                     VALUES ('user', 'task', 'update', 't1', 'list1', 'undone', 1000)",
                    [],
                )?;
                assert!(matches!(
                    handle_state(conn, mail(1), 1500)?,
                    ChangeUndo::Undoable { .. }
                ));
                assert_eq!(
                    handle_state(conn, mail(2), 1500)?,
                    ChangeUndo::Expired { handle: mail(2) }
                );
                let change = UndoHandle::Pim {
                    change_id: "change-1".into(),
                };
                assert_eq!(
                    handle_state(conn, change.clone(), 1500)?,
                    ChangeUndo::Done { handle: change }
                );
                let bad = UndoHandle::Pim {
                    change_id: "nonsense".into(),
                };
                assert_eq!(
                    handle_state(conn, bad.clone(), 1500)?,
                    ChangeUndo::Expired { handle: bad }
                );
                assert_eq!(
                    audit_state(
                        conn,
                        AuditUndo::NotUndoable(NotUndoableReason::MailSent),
                        1500
                    )?,
                    ChangeUndo::NotUndoable {
                        reason: NotUndoableReason::MailSent
                    }
                );
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn the_column_round_trips() {
        let undo = AuditUndo::Handle(mail(4));
        let json = serde_json::to_string(&undo).unwrap();
        assert_eq!(json, r#"{"handle":{"kind":"mail","batch_id":"batch-4"}}"#);
        assert_eq!(serde_json::from_str::<AuditUndo>(&json).unwrap(), undo);
    }
}
