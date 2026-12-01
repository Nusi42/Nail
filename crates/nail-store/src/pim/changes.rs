//! Calendar, contact and task changes with their inverse, for undo (R9,
//! ADR 0259; schema v28).
//!
//! Every create, update or delete of an event, contact or task records one
//! change: who made it, the item, and how to reverse it — the item's
//! previous stored version (an update or a delete) or "delete what was
//! created". Undo writes the previous version back through the operation
//! queue, or deletes the created item, unless the item was changed again
//! since (`after_digest` no longer matches). Changes are kept for
//! [`nail_api::undo::PIM_UNDO_SECS`]. The API names a change `change-<n>`
//! ([`pim_change_id`]).
//!
//! The contract defines the table, the ids and the undo state the MCP
//! activity log shows (`change_window`); recording and undoing changes
//! is the PIM undo work package's.

use rusqlite::{Connection, OptionalExtension};

/// Schema v28: the recorded changes. `before` is the sealed JSON of the
/// item's previous stored version (`NULL` for a create); `mail_sent` says
/// whether invitations, replies or cancellations went out with the change
/// (undo then asks, `nail_api::undo::PimUndoQuestion`).
pub(crate) const V28: &str = "CREATE TABLE pim_changes (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    -- Who changed: 'user', 'remote:<session id>', 'mcp:<client id>',
    -- 'plugin:<plug-in id>' (as mail_batches.actor).
    actor         TEXT NOT NULL,
    item_kind     TEXT NOT NULL CHECK (item_kind IN ('event', 'contact', 'task')),
    change        TEXT NOT NULL CHECK (change IN ('create', 'update', 'delete')),
    item_id       TEXT NOT NULL,
    collection_id TEXT NOT NULL,
    before        BLOB,
    -- What the change wrote (a digest of the stored version), to refuse an
    -- undo once the item changed again; NULL after a delete.
    after_digest  TEXT,
    mail_sent     INTEGER NOT NULL DEFAULT 0 CHECK (mail_sent IN (0, 1)),
    state         TEXT NOT NULL DEFAULT 'done' CHECK (state IN ('done', 'undone')),
    -- Unix seconds (UTC).
    created_at    INTEGER NOT NULL
);
CREATE INDEX pim_changes_created ON pim_changes(created_at);
CREATE INDEX pim_changes_item ON pim_changes(item_id);";

/// A change's id as the API names it (`change-<n>`).
#[must_use]
pub fn pim_change_id(n: i64) -> String {
    format!("change-{n}")
}

/// The row id of a `change-<n>` id; `None` for anything else.
#[must_use]
pub fn parse_pim_change_id(id: &str) -> Option<i64> {
    crate::util::parse_row_id(id, "change-")
}

/// Whether change `n` was undone and when it was made; `None` when it is
/// unknown or purged ([`crate::undo`] turns this into the undo state).
pub(crate) fn change_window(conn: &Connection, n: i64) -> rusqlite::Result<Option<(bool, i64)>> {
    conn.query_row(
        "SELECT state = 'undone', created_at FROM pim_changes WHERE id = ?1",
        [n],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn ids_round_trip() {
        assert_eq!(pim_change_id(7), "change-7");
        assert_eq!(parse_pim_change_id("change-7"), Some(7));
        for bad in ["change-", "change-0", "change--1", "batch-7", "change-1x"] {
            assert_eq!(parse_pim_change_id(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_table_takes_a_change() {
        let store = Store::open_in_memory().unwrap();
        store
            .with_conn(|conn| {
                conn.execute(
                    "INSERT INTO pim_changes (actor, item_kind, change, item_id, collection_id,
                                              created_at)
                     VALUES ('user', 'event', 'create', 'ev1', 'cal1', 100)",
                    [],
                )?;
                assert_eq!(change_window(conn, 1)?, Some((false, 100)));
                assert_eq!(change_window(conn, 2)?, None);
                Ok(())
            })
            .unwrap();
    }
}
