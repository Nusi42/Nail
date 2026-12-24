//! Calendar, contact and task changes with their inverse, for undo (R9,
//! ADR 0259; schema v28).
//!
//! Every create, update or delete of an event, contact or task records one
//! change ([`Store::record_pim_change`]): who made it, the item it is about
//! (its main item) and, per item the write touched (a split series, a task
//! with its subtasks, several contacts), how to reverse it — the item's
//! previous stored version or "delete what was created" — and a digest of
//! what the change left ([`version_digest`]). Undo writes the previous
//! versions back through the operation queue ([`Store::restore_pim_item`])
//! or deletes the created items, unless an item was changed again since
//! (its digest no longer matches, checked in the write's own transaction,
//! [`UndoWrite`]). Changes are kept for
//! [`nail_api::undo::PIM_UNDO_SECS`]. The API names a change `change-<n>`
//! ([`pim_change_id`]).
//!
//! * **One call, one change.** An agent's or plug-in's write call that runs
//!   as several requests (a task changed and then completed) records its
//!   later requests into the change its first one recorded
//!   ([`NewPimChange::joins`]), unless another actor's write or an undo
//!   came in between. Separate calls are separate changes whatever their
//!   timing, and so is each save of the local user or a remote session.
//! * **Mail.** `mail_sent` says whether invitations, updates or
//!   cancellations went out with the change ([`Store::note_pim_change_mail`]);
//!   undo then asks first (`nail_api::undo::PimUndoQuestion`). Writes an
//!   undo queues without telling the attendees are marked quiet
//!   ([`Store::is_quiet_pim_op`]), so a server that mails attendees on its
//!   own (Exchange) is told not to.

use nail_api::pim::{CalendarEvent, Contact, ContactGroup, PimItemKind, PimItemRef, Task};
use nail_api::undo::PIM_UNDO_SECS;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::PimItem;
use super::items::{
    PimWrite, delete_item_tx, kind_str, load_item, move_item_tx, object_by_id, object_of_item,
    parse_kind, save_item_tx,
};
use super::ops::PimOpId;
use crate::error::{Error, Result};
use crate::store::Store;

/// Schema v28: the recorded changes (`pim_changes`, one row per change,
/// naming its main item), the items each touched with their previous
/// version (`pim_change_parts`; `before` is the sealed JSON of the stored
/// version, `NULL` for an item the change created; `after_digest` what the
/// change left, `NULL` for an item it deleted) and the queued writes of an
/// undo that must not mail the attendees (`pim_quiet_ops`).
pub(crate) const V28: &str = "CREATE TABLE pim_changes (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    -- Who changed: 'user', 'remote:<session id>', 'mcp:<client id>',
    -- 'plugin:<plug-in id>' (as mail_batches.actor).
    actor         TEXT NOT NULL,
    -- The item the change is about (the request's) and what it did to it.
    item_kind     TEXT NOT NULL CHECK (item_kind IN ('event', 'contact', 'task')),
    change        TEXT NOT NULL CHECK (change IN ('create', 'update', 'delete')),
    item_id       TEXT NOT NULL,
    collection_id TEXT NOT NULL,
    mail_sent     INTEGER NOT NULL DEFAULT 0 CHECK (mail_sent IN (0, 1)),
    state         TEXT NOT NULL DEFAULT 'done' CHECK (state IN ('done', 'undone')),
    -- Unix seconds (UTC).
    created_at    INTEGER NOT NULL
);
CREATE INDEX pim_changes_created ON pim_changes(created_at);
CREATE INDEX pim_changes_item ON pim_changes(item_id);
CREATE TABLE pim_change_parts (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    change_id     INTEGER NOT NULL REFERENCES pim_changes(id) ON DELETE CASCADE,
    -- Order of the writes (undo runs backwards).
    seq           INTEGER NOT NULL,
    item_kind     TEXT NOT NULL CHECK (item_kind IN ('event', 'contact', 'task', 'group')),
    item_id       TEXT NOT NULL,
    collection_id TEXT NOT NULL,
    before        TEXT,
    after_digest  TEXT,
    UNIQUE (change_id, seq)
);
CREATE INDEX pim_change_parts_item ON pim_change_parts(item_id);
CREATE TABLE pim_quiet_ops (
    op_id INTEGER PRIMARY KEY REFERENCES pim_ops(id) ON DELETE CASCADE
);";

/// A change's id as the API names it (`change-<n>`).
#[must_use]
pub fn pim_change_id(n: i64) -> String {
    format!("change-{n}")
}

/// The row id of a `change-<n>` id; `None` for anything else.
#[must_use]
pub fn parse_pim_change_id(id: &str) -> Option<i64> {
    nail_util::row_id::parse_row_id(id, "change-")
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

/// One stored version of an item: parsed and as the text it is stored as.
#[derive(Debug, Clone, PartialEq)]
pub struct PimVersion {
    /// The parsed item.
    pub item: PimItem,
    /// Its iCalendar / vCard text.
    pub raw: String,
}

/// The sealed `pim_change_parts.before` column.
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum Sealed {
    Event {
        event: CalendarEvent,
        raw: String,
    },
    Task {
        task: Task,
        parent_uid: Option<String>,
        raw: String,
    },
    Contact {
        contact: Contact,
        raw: String,
    },
    Group {
        group: ContactGroup,
        members: Vec<String>,
        raw: String,
    },
}

impl Sealed {
    fn of(version: &PimVersion) -> Self {
        let raw = version.raw.clone();
        match &version.item {
            PimItem::Event(event) => Self::Event {
                event: event.clone(),
                raw,
            },
            PimItem::Task { task, parent_uid } => Self::Task {
                task: task.clone(),
                parent_uid: parent_uid.clone(),
                raw,
            },
            PimItem::Contact(contact) => Self::Contact {
                contact: contact.clone(),
                raw,
            },
            PimItem::Group { group, members } => Self::Group {
                group: group.clone(),
                members: members.clone(),
                raw,
            },
        }
    }

    fn version(self) -> PimVersion {
        let (item, raw) = match self {
            Self::Event { event, raw } => (PimItem::Event(event), raw),
            Self::Task {
                task,
                parent_uid,
                raw,
            } => (PimItem::Task { task, parent_uid }, raw),
            Self::Contact { contact, raw } => (PimItem::Contact(contact), raw),
            Self::Group {
                group,
                members,
                raw,
            } => (PimItem::Group { group, members }, raw),
        };
        PimVersion { item, raw }
    }
}

/// Parts of an item the store recomputes or the sync changes without the
/// item being changed: never part of [`version_digest`]. `sequence` is the
/// iTIP revision count, which every save raises — an undo's restore too,
/// so the version it writes back holds what the earlier one held.
const VOLATILE: &[&str] = &[
    "sync",
    "sequence",
    "updated_at",
    "read_only",
    "subtask_ids",
    "group_ids",
    "linked_ids",
    "member_ids",
    "member_emails",
];

/// A digest of what a version holds (the parsed item without its volatile
/// parts): two versions with the same digest hold the same.
#[must_use]
pub fn version_digest(item: &PimItem) -> String {
    let strip = |value: serde_json::Result<serde_json::Value>| {
        let mut value = value.unwrap_or_default();
        if let Some(map) = value.as_object_mut() {
            for key in VOLATILE {
                map.remove(*key);
            }
        }
        value
    };
    let value = match item {
        PimItem::Event(event) => serde_json::json!({"event": strip(serde_json::to_value(event))}),
        PimItem::Task { task, parent_uid } => serde_json::json!({
            "task": strip(serde_json::to_value(task)),
            "parent_uid": parent_uid,
        }),
        PimItem::Contact(contact) => {
            serde_json::json!({"contact": strip(serde_json::to_value(contact))})
        }
        PimItem::Group { group, members } => {
            let mut members = members.clone();
            members.sort();
            serde_json::json!({"group": strip(serde_json::to_value(group)), "members": members})
        }
    };
    hex::encode(Sha256::digest(value.to_string().as_bytes()))
}

/// What a change did to an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PimChangeKind {
    /// Created it.
    Create,
    /// Changed it.
    Update,
    /// Deleted it.
    Delete,
}

impl PimChangeKind {
    /// The kind of a change that found the item (`before`) and left it
    /// (`after`).
    #[must_use]
    pub fn of(before: bool, after: bool) -> Self {
        match (before, after) {
            (false, _) => Self::Create,
            (true, false) => Self::Delete,
            (true, true) => Self::Update,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Update => "update",
            Self::Delete => "delete",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "create" => Self::Create,
            "delete" => Self::Delete,
            _ => Self::Update,
        }
    }
}

/// One item a change touched.
#[derive(Debug, Clone, PartialEq)]
pub struct PimChangePart {
    /// The item.
    pub item: PimItemRef,
    /// Its calendar or address book before the change (the new one for a
    /// created item).
    pub collection_id: String,
    /// Its version before the change; `None` = the change created it.
    pub before: Option<PimVersion>,
    /// [`version_digest`] of what the change left; `None` = deleted.
    pub after_digest: Option<String>,
}

impl PimChangePart {
    /// What the change did to this item.
    #[must_use]
    pub fn kind(&self) -> PimChangeKind {
        PimChangeKind::of(self.before.is_some(), self.after_digest.is_some())
    }

    /// [`version_digest`] of the version before the change.
    #[must_use]
    pub fn before_digest(&self) -> Option<String> {
        self.before.as_ref().map(|b| version_digest(&b.item))
    }

    /// Whether the change left the item as it was (nothing to undo).
    fn is_no_op(&self) -> bool {
        self.before_digest() == self.after_digest
    }
}

/// A change to record.
#[derive(Debug, Clone, PartialEq)]
pub struct NewPimChange {
    /// Who changed (as `mail_batches.actor`).
    pub actor: String,
    /// The item the request was about (the first part's when `None` or
    /// not among the parts).
    pub main: Option<PimItemRef>,
    /// The touched items in write order.
    pub parts: Vec<PimChangePart>,
    /// Whether mail went out with the change.
    pub mail_sent: bool,
    /// The change (row id) an earlier request of the same agent or plug-in
    /// write call recorded: this one's parts join it, so the call's
    /// activity-log row undoes the whole call. `None` for a call's first
    /// change and for every save of the local user or a remote session.
    pub joins: Option<i64>,
}

/// A recorded change.
#[derive(Debug, Clone, PartialEq)]
pub struct PimChangeRecord {
    /// Row id (`change-<id>`).
    pub id: i64,
    /// Who changed.
    pub actor: String,
    /// The main item.
    pub item: PimItemRef,
    /// What the change did to it.
    pub change: PimChangeKind,
    /// Whether mail went out with it.
    pub mail_sent: bool,
    /// Undone already.
    pub undone: bool,
    /// When (Unix seconds).
    pub created_at: i64,
    /// The touched items in write order.
    pub parts: Vec<PimChangePart>,
}

/// The stored version of an item (`None` when it does not exist or is
/// deleted).
fn version_in(conn: &Connection, item: &PimItemRef) -> Result<Option<PimVersion>> {
    let Some(object_id) = object_of_item(conn, item)? else {
        return Ok(None);
    };
    let Some(object) = object_by_id(conn, object_id)?.filter(|o| !o.deleted) else {
        return Ok(None);
    };
    Ok(Some(PimVersion {
        item: load_item(conn, item.kind(), item.id())?,
        raw: object.raw,
    }))
}

/// Inserts `part` as part `seq` of change `change`.
fn insert_part(tx: &Transaction<'_>, change: i64, seq: i64, part: &PimChangePart) -> Result<()> {
    let before = part
        .before
        .as_ref()
        .map(|v| serde_json::to_string(&Sealed::of(v)))
        .transpose()?;
    tx.execute(
        "INSERT INTO pim_change_parts
             (change_id, seq, item_kind, item_id, collection_id, before, after_digest)
         VALUES (?1, ?2, ?3, ?4, ?5, nail_seal('pim_change_parts.before', ?6), ?7)",
        params![
            change,
            seq,
            kind_str(part.item.kind()),
            part.item.id(),
            part.collection_id,
            before,
            part.after_digest
        ],
    )?;
    Ok(())
}

fn parts_of(conn: &Connection, change: i64) -> Result<Vec<PimChangePart>> {
    let mut stmt = conn.prepare(
        "SELECT item_kind, item_id, collection_id,
                nail_open('pim_change_parts.before', before), after_digest
         FROM pim_change_parts WHERE change_id = ?1 ORDER BY seq",
    )?;
    let rows = stmt.query_map([change], |r| {
        let kind: String = r.get(0)?;
        let item = PimItemRef::new(parse_kind(&kind), r.get::<_, String>(1)?);
        Ok((item, r.get(2)?, r.get::<_, Option<String>>(3)?, r.get(4)?))
    })?;
    let mut parts = Vec::new();
    for row in rows {
        let (item, collection_id, before, after_digest) = row?;
        let before = match before {
            Some(text) => Some(serde_json::from_str::<Sealed>(&text)?.version()),
            None => None,
        };
        parts.push(PimChangePart {
            item,
            collection_id,
            before,
            after_digest,
        });
    }
    Ok(parts)
}

/// The change `new` joins instead of starting its own: the one its call
/// recorded first ([`NewPimChange::joins`]) — the same actor's, not undone,
/// with every shared item left as `new` found it.
fn merge_target(
    tx: &Transaction<'_>,
    new: &NewPimChange,
) -> Result<Option<(i64, Vec<PimChangePart>)>> {
    let Some(joins) = new.joins else {
        return Ok(None);
    };
    let candidate: Option<i64> = tx
        .query_row(
            "SELECT id FROM pim_changes WHERE id = ?1 AND actor = ?2 AND state = 'done'",
            params![joins, new.actor],
            |r| r.get(0),
        )
        .optional()?;
    let Some(id) = candidate else {
        return Ok(None);
    };
    let earlier = parts_of(tx, id)?;
    let fits = new.parts.iter().all(|part| {
        earlier
            .iter()
            .find(|e| e.item == part.item)
            .is_none_or(|e| e.after_digest == part.before_digest())
    });
    Ok(fits.then_some((id, earlier)))
}

/// Extends change `id` (its parts `earlier`) by `new`'s parts.
fn extend(
    tx: &Transaction<'_>,
    id: i64,
    earlier: &[PimChangePart],
    new: &NewPimChange,
) -> Result<i64> {
    let mut seq = i64::try_from(earlier.len()).unwrap_or(i64::MAX);
    for part in &new.parts {
        if earlier.iter().any(|e| e.item == part.item) {
            tx.execute(
                "UPDATE pim_change_parts SET after_digest = ?3
                 WHERE change_id = ?1 AND item_id = ?2",
                params![id, part.item.id(), part.after_digest],
            )?;
        } else if !part.is_no_op() {
            insert_part(tx, id, seq, part)?;
            seq += 1;
        }
    }
    if new.mail_sent {
        tx.execute("UPDATE pim_changes SET mail_sent = 1 WHERE id = ?1", [id])?;
    }
    Ok(tx.query_row(
        "SELECT created_at FROM pim_changes WHERE id = ?1",
        [id],
        |r| r.get(0),
    )?)
}

fn record_in(tx: &Transaction<'_>, new: &NewPimChange, now: i64) -> Result<Option<(i64, i64)>> {
    tx.execute(
        "DELETE FROM pim_changes WHERE created_at <= ?1",
        [crate::undo::undo_closed_since(now, PIM_UNDO_SECS)],
    )?;
    let parts: Vec<&PimChangePart> = new.parts.iter().filter(|p| !p.is_no_op()).collect();
    let Some(main) = new
        .main
        .as_ref()
        .and_then(|m| parts.iter().find(|p| &p.item == m))
        .or_else(|| parts.first())
        .copied()
    else {
        return Ok(None);
    };
    if main.item.kind() == PimItemKind::ContactGroup {
        return Ok(None);
    }
    if let Some((id, earlier)) = merge_target(tx, new)? {
        return Ok(Some((id, extend(tx, id, &earlier, new)?)));
    }
    tx.execute(
        "INSERT INTO pim_changes
             (actor, item_kind, change, item_id, collection_id, mail_sent, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            new.actor,
            kind_str(main.item.kind()),
            main.kind().as_str(),
            main.item.id(),
            main.collection_id,
            new.mail_sent,
            now
        ],
    )?;
    let id = tx.last_insert_rowid();
    for (seq, part) in (0_i64..).zip(&parts) {
        insert_part(tx, id, seq, part)?;
    }
    Ok(Some((id, now)))
}

/// How an undo writes an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoWrite {
    /// The queued server write must not mail the attendees.
    pub quiet: bool,
    /// [`version_digest`] of what the item must still hold when written
    /// (`None` = it must not exist): the version the undo checked. Compared
    /// in the write's transaction, so a change that landed since (a sync, an
    /// agent, another session) is never overwritten.
    pub expected: Option<String>,
}

/// Fails with [`Error::PimItemChanged`] unless `item` holds what `expected`
/// says ([`UndoWrite::expected`]).
fn check_unchanged(tx: &Transaction<'_>, item: &PimItemRef, expected: Option<&str>) -> Result<()> {
    let current = version_in(tx, item)?.map(|v| version_digest(&v.item));
    if current.as_deref() == expected {
        Ok(())
    } else {
        Err(Error::PimItemChanged(item.id().to_owned()))
    }
}

/// Deletes the changes of collections that no longer exist (a removed
/// source, account or collection): the previous versions they keep must
/// not outlive their data.
pub(crate) fn purge_orphan_changes(conn: &Connection) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM pim_changes WHERE id IN (
             SELECT change_id FROM pim_change_parts
             WHERE collection_id NOT IN (SELECT id FROM pim_collections))",
        [],
    )
}

/// Marks the queued operations of an undo that must not mail attendees.
fn mark_quiet(tx: &Transaction<'_>, ops: &[PimOpId]) -> Result<()> {
    for op in ops {
        tx.execute(
            "INSERT OR IGNORE INTO pim_quiet_ops (op_id) VALUES (?1)",
            [op.0],
        )?;
    }
    Ok(())
}

impl Store {
    /// The stored version of an item, parsed and raw; `None` when it does
    /// not exist or is deleted.
    pub fn pim_version(&self, item: &PimItemRef) -> Result<Option<PimVersion>> {
        self.with_conn(|conn| version_in(conn, item))
    }

    /// Records a change at `now` (purging changes older than
    /// [`PIM_UNDO_SECS`]). Returns its row id and when it was made — the
    /// earlier change's when `change` joins one — or `None` when it
    /// changed nothing.
    pub fn record_pim_change(&self, change: &NewPimChange, now: i64) -> Result<Option<(i64, i64)>> {
        self.with_tx(|tx| record_in(tx, change, now))
    }

    /// Deletes the changes past their window at `now` and those of
    /// collections that no longer exist (also done by every recorded
    /// change; this runs at start and daily, so the previous versions a
    /// change keeps never stay much longer than the window). Returns how
    /// many went.
    pub fn purge_pim_changes(&self, now: i64) -> Result<usize> {
        self.with_conn(|conn| {
            let expired = conn.execute(
                "DELETE FROM pim_changes WHERE created_at <= ?1",
                [crate::undo::undo_closed_since(now, PIM_UNDO_SECS)],
            )?;
            Ok(expired + purge_orphan_changes(conn)?)
        })
    }

    /// A recorded change (`None` when unknown or purged).
    pub fn pim_change(&self, id: i64) -> Result<Option<PimChangeRecord>> {
        self.with_conn(|conn| {
            let head = conn
                .query_row(
                    "SELECT actor, item_kind, item_id, change, mail_sent, state = 'undone',
                            created_at
                     FROM pim_changes WHERE id = ?1",
                    [id],
                    |r| {
                        let (kind, change): (String, String) = (r.get(1)?, r.get(3)?);
                        Ok(PimChangeRecord {
                            id,
                            actor: r.get(0)?,
                            item: PimItemRef::new(parse_kind(&kind), r.get::<_, String>(2)?),
                            change: PimChangeKind::parse(&change),
                            mail_sent: r.get(4)?,
                            undone: r.get(5)?,
                            created_at: r.get(6)?,
                            parts: Vec::new(),
                        })
                    },
                )
                .optional()?;
            let Some(mut record) = head else {
                return Ok(None);
            };
            record.parts = parts_of(conn, id)?;
            Ok(Some(record))
        })
    }

    /// Marks change `id` undone. `false` when it is not (any more) a done
    /// change: undone already or purged.
    pub fn claim_pim_change_undo(&self, id: i64) -> Result<bool> {
        self.with_conn(|conn| {
            Ok(conn.execute(
                "UPDATE pim_changes SET state = 'undone' WHERE id = ?1 AND state = 'done'",
                [id],
            )? == 1)
        })
    }

    /// Gives a claimed undo back: it failed before writing anything (an
    /// undo that wrote some of its parts stays claimed).
    pub fn release_pim_change_undo(&self, id: i64) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE pim_changes SET state = 'done' WHERE id = ?1 AND state = 'undone'",
                [id],
            )?;
            Ok(())
        })
    }

    /// Notes that mail (invitations, updates, cancellations) went out about
    /// `item_id`: its newest change, unless undone, has its mail sent.
    /// Returns whether a change was marked.
    pub fn note_pim_change_mail(&self, item_id: &str) -> Result<bool> {
        self.with_conn(|conn| {
            Ok(conn.execute(
                "UPDATE pim_changes SET mail_sent = 1
                 WHERE id = (SELECT MAX(change_id) FROM pim_change_parts WHERE item_id = ?1)
                   AND state = 'done'",
                [item_id],
            )? == 1)
        })
    }

    /// Writes an earlier version of an item back (an undo) like
    /// [`Store::save_pim_item`], also when the item was deleted since: a
    /// server delete not started yet is dropped (the server still has the
    /// item); after one that started, the upload makes a new resource.
    /// Fails with [`Error::PimItemChanged`] when the item no longer holds
    /// [`UndoWrite::expected`]; with [`UndoWrite::quiet`] the queued upload
    /// must not mail the attendees.
    pub fn restore_pim_item(
        &self,
        item: &PimItem,
        raw: &str,
        now: i64,
        how: &UndoWrite,
    ) -> Result<PimWrite> {
        self.with_tx(|tx| {
            check_unchanged(tx, &item.item_ref(), how.expected.as_deref())?;
            let deleted: Option<i64> = tx
                .query_row(
                    "SELECT id FROM pim_objects
                     WHERE collection_id = ?1 AND uid = ?2 AND deleted = 1",
                    params![item.collection_id(), item.uid()],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(object) = deleted {
                let dropped = tx.execute(
                    "DELETE FROM pim_ops WHERE object_id = ?1 AND kind = 'delete'
                         AND state = 'pending'",
                    [object],
                )?;
                if dropped == 0 {
                    tx.execute(
                        "UPDATE pim_objects SET href = NULL, etag = NULL WHERE id = ?1",
                        [object],
                    )?;
                }
            }
            let write = save_item_tx(tx, item, raw, now)?;
            if how.quiet {
                mark_quiet(tx, &write.op_ids)?;
            }
            Ok(write)
        })
    }

    /// Deletes an item for an undo like [`Store::delete_pim_item`], checked
    /// and marked like [`Store::restore_pim_item`].
    pub fn undo_delete_pim_item(
        &self,
        item: &PimItemRef,
        now: i64,
        how: &UndoWrite,
    ) -> Result<PimWrite> {
        self.with_tx(|tx| {
            check_unchanged(tx, item, how.expected.as_deref())?;
            let write = delete_item_tx(tx, item, now)?;
            if how.quiet {
                mark_quiet(tx, &write.op_ids)?;
            }
            Ok(write)
        })
    }

    /// Moves an item back for an undo like [`Store::move_pim_item`], checked
    /// like [`Store::restore_pim_item`]. Returns the write and the
    /// [`version_digest`] of what it left (what the next write expects).
    pub fn undo_move_pim_item(
        &self,
        item: &PimItemRef,
        to: &str,
        now: i64,
        expected: Option<&str>,
    ) -> Result<(PimWrite, Option<String>)> {
        self.with_tx(|tx| {
            check_unchanged(tx, item, expected)?;
            let write = move_item_tx(tx, item, to, now)?;
            let left = version_in(tx, item)?.map(|v| version_digest(&v.item));
            Ok((write, left))
        })
    }

    /// Whether a queued operation must not mail the attendees (an undo the
    /// user did not want them told about).
    pub fn is_quiet_pim_op(&self, op: PimOpId) -> Result<bool> {
        self.with_conn(|conn| {
            Ok(conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM pim_quiet_ops WHERE op_id = ?1)",
                [op.0],
                |r| r.get(0),
            )?)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pim::testing::{self, CAL, DAV_CAL};
    use nail_api::pim::PimItemSync;

    const NOW: i64 = 1_000_000;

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

    fn event_ref(id: &str) -> PimItemRef {
        PimItemRef::Event {
            event_id: id.into(),
        }
    }

    /// Saves `item` and returns its stored version.
    fn saved(store: &Store, item: &PimItem, tag: &str) -> PimVersion {
        store.save_pim_item(item, &testing::raw(tag), NOW).unwrap();
        store.pim_version(&item.item_ref()).unwrap().unwrap()
    }

    /// The part of a write that changed `item` from `before` to what is
    /// stored now.
    fn part(store: &Store, item: &PimItemRef, before: Option<PimVersion>) -> PimChangePart {
        let after = store.pim_version(item).unwrap();
        PimChangePart {
            item: item.clone(),
            collection_id: CAL.into(),
            before,
            after_digest: after.map(|v| version_digest(&v.item)),
        }
    }

    /// Saves event `ev1` titled `title`.
    fn save_ev1(store: &Store, title: &str, tag: &str) -> PimVersion {
        saved(
            store,
            &PimItem::Event(testing::event("ev1", "u1", title)),
            tag,
        )
    }

    /// Records `actor`'s change of `item` from `before` at `at`.
    fn record(
        store: &Store,
        actor: &str,
        item: &PimItemRef,
        before: Option<PimVersion>,
        at: i64,
    ) -> Option<(i64, i64)> {
        store
            .record_pim_change(&change(actor, vec![part(store, item, before)]), at)
            .unwrap()
    }

    /// An undo's write expecting what `item` holds now.
    fn as_now(store: &Store, item: &PimItemRef, quiet: bool) -> UndoWrite {
        UndoWrite {
            quiet,
            expected: store
                .pim_version(item)
                .unwrap()
                .map(|v| version_digest(&v.item)),
        }
    }

    #[test]
    fn an_undo_never_writes_over_a_change_made_since_it_checked() {
        let store = testing::store();
        let item = event_ref("ev1");
        let before = save_ev1(&store, "One", "v1");
        save_ev1(&store, "Two", "v2");
        // The undo checked "Two"; a sync stores "Three" before it writes.
        let checked = as_now(&store, &item, false);
        save_ev1(&store, "Three", "v3");
        let changed = |err: Error| matches!(err, Error::PimItemChanged(id) if id == "ev1");
        assert!(changed(
            store
                .restore_pim_item(&before.item, &before.raw, NOW + 1, &checked)
                .unwrap_err()
        ));
        assert!(changed(
            store
                .undo_delete_pim_item(&item, NOW + 1, &checked)
                .unwrap_err()
        ));
        assert!(changed(
            store
                .undo_move_pim_item(&item, CAL, NOW + 1, checked.expected.as_deref())
                .unwrap_err()
        ));
        // Nothing was written: "Three" stays.
        assert_eq!(
            store.pim_version(&item).unwrap().unwrap().raw,
            testing::raw("v3")
        );
        // An item expected gone that came back is not written over either.
        let gone = UndoWrite {
            quiet: false,
            expected: None,
        };
        assert!(changed(
            store
                .restore_pim_item(&before.item, &before.raw, NOW + 1, &gone)
                .unwrap_err()
        ));
        // A move within the same collection leaves the item as it was.
        let now = as_now(&store, &item, false);
        let (_, left) = store
            .undo_move_pim_item(&item, CAL, NOW + 2, now.expected.as_deref())
            .unwrap();
        assert_eq!(left, now.expected);
    }

    fn change(actor: &str, parts: Vec<PimChangePart>) -> NewPimChange {
        NewPimChange {
            actor: actor.into(),
            main: None,
            parts,
            mail_sent: false,
            joins: None,
        }
    }

    #[test]
    fn old_changes_and_those_of_removed_collections_are_purged() {
        let store = testing::store();
        let item = event_ref("ev1");
        save_ev1(&store, "One", "v1");
        let (old, _) = record(&store, "user", &item, None, NOW).unwrap();
        let mut event = testing::event("ev2", "u2", "Two");
        event.calendar_id = DAV_CAL.into();
        saved(&store, &PimItem::Event(event), "v2");
        let dav = PimChangePart {
            collection_id: DAV_CAL.into(),
            ..part(&store, &event_ref("ev2"), None)
        };
        let (fresh, _) = store
            .record_pim_change(&change("user", vec![dav]), NOW + 10)
            .unwrap()
            .unwrap();
        // Nothing recorded since: the timer purges the expired one.
        let late = crate::undo::undo_deadline(NOW, PIM_UNDO_SECS);
        assert_eq!(store.purge_pim_changes(late).unwrap(), 1);
        assert_eq!(store.pim_change(old).unwrap(), None);
        assert!(store.pim_change(fresh).unwrap().is_some());
        // Its calendar removed, the other goes too (still in its window).
        assert!(store.delete_collection(DAV_CAL).unwrap());
        assert_eq!(store.pim_change(fresh).unwrap(), None);
    }

    #[test]
    fn digests_ignore_what_the_store_and_the_sync_change() {
        let event = testing::event("ev1", "u1", "Standup");
        let mut synced = event.clone();
        synced.sync = PimItemSync::Pending;
        synced.updated_at = Some("2026-10-01T00:00:00Z".into());
        // An undo's restore raises the iTIP sequence of what it writes back.
        synced.sequence = 2;
        let digest = version_digest(&PimItem::Event(event.clone()));
        assert_eq!(digest, version_digest(&PimItem::Event(synced)));
        let mut renamed = event;
        renamed.fields.title = "Retro".into();
        assert_ne!(digest, version_digest(&PimItem::Event(renamed)));
    }

    #[test]
    fn a_change_keeps_the_previous_version_sealed_and_restorable() {
        let store = testing::store();
        let event = PimItem::Event(testing::event("ev1", "u1", "Standup"));
        let before = saved(&store, &event, "v1");
        let mut renamed = testing::event("ev1", "u1", "Retro");
        renamed.sequence = 1;
        saved(&store, &PimItem::Event(renamed), "v2");
        let created = PimItem::Event(testing::event("ev2", "u2", "Lunch"));
        saved(&store, &created, "v3");
        let new = NewPimChange {
            main: Some(event_ref("ev1")),
            ..change(
                "mcp:c1",
                vec![
                    part(&store, &event_ref("ev2"), None),
                    part(&store, &event_ref("ev1"), Some(before.clone())),
                ],
            )
        };
        let (id, at) = store.record_pim_change(&new, NOW).unwrap().unwrap();
        assert_eq!(at, NOW);
        let record = store.pim_change(id).unwrap().unwrap();
        assert_eq!(record.actor, "mcp:c1");
        assert_eq!(record.item, event_ref("ev1"));
        assert_eq!(record.change, PimChangeKind::Update);
        assert!(!record.undone && !record.mail_sent);
        assert_eq!(record.parts.len(), 2);
        assert_eq!(record.parts[0].kind(), PimChangeKind::Create);
        assert_eq!(record.parts[1].before.as_ref(), Some(&before));
        assert_eq!(
            store
                .with_conn(|c| change_window(c, id).map_err(Into::into))
                .unwrap(),
            Some((false, NOW))
        );

        // The previous version goes back.
        store
            .restore_pim_item(
                &before.item,
                &before.raw,
                NOW + 5,
                &as_now(&store, &event_ref("ev1"), false),
            )
            .unwrap();
        assert_eq!(
            store.pim_version(&event_ref("ev1")).unwrap().unwrap().raw,
            testing::raw("v1")
        );

        // Claimed once; released, it can be claimed again.
        assert!(store.claim_pim_change_undo(id).unwrap());
        assert!(!store.claim_pim_change_undo(id).unwrap());
        store.release_pim_change_undo(id).unwrap();
        assert!(store.claim_pim_change_undo(id).unwrap());
        assert!(store.pim_change(id).unwrap().unwrap().undone);
    }

    #[test]
    fn nothing_changed_records_nothing() {
        let store = testing::store();
        let event = PimItem::Event(testing::event("ev1", "u1", "Standup"));
        let before = saved(&store, &event, "v1");
        let unchanged = part(&store, &event_ref("ev1"), Some(before));
        assert_eq!(
            store
                .record_pim_change(&change("user", vec![unchanged]), NOW)
                .unwrap(),
            None
        );
        assert_eq!(
            store
                .record_pim_change(&change("user", vec![]), NOW)
                .unwrap(),
            None
        );
    }

    /// Records `actor`'s change of `item` from `before` as a later
    /// request of the call that recorded `joins`.
    fn record_joining(
        store: &Store,
        actor: &str,
        item: &PimItemRef,
        before: Option<PimVersion>,
        joins: Option<i64>,
    ) -> Option<(i64, i64)> {
        let new = NewPimChange {
            joins,
            ..change(actor, vec![part(store, item, before)])
        };
        store.record_pim_change(&new, NOW + 1).unwrap()
    }

    #[test]
    fn a_calls_later_requests_join_its_change_and_separate_calls_never_do() {
        let store = testing::store();
        let item = event_ref("ev1");
        save_ev1(&store, "One", "v1");
        let (first, _) = record(&store, "mcp:c1", &item, None, NOW).unwrap();
        // The same call's next request (its update, completion, …) joins.
        let v1 = store.pim_version(&item).unwrap();
        save_ev1(&store, "Two", "v2");
        assert_eq!(
            record_joining(&store, "mcp:c1", &item, v1, Some(first)),
            Some((first, NOW))
        );
        let joined = store.pim_change(first).unwrap().unwrap();
        assert_eq!(joined.change, PimChangeKind::Create);
        assert_eq!(joined.parts.len(), 1);
        assert_eq!(
            joined.parts[0].after_digest,
            store
                .pim_version(&item)
                .unwrap()
                .map(|v| version_digest(&v.item))
        );

        // The same agent's next call, a second later: a change of its own,
        // so undoing it keeps the event it created before.
        let v2 = store.pim_version(&item).unwrap();
        save_ev1(&store, "Three", "v3");
        let (second, _) = record(&store, "mcp:c1", &item, v2.clone(), NOW + 1).unwrap();
        assert_ne!(second, first);
        let own = store.pim_change(second).unwrap().unwrap();
        assert_eq!(own.change, PimChangeKind::Update);
        assert_eq!(own.parts[0].before, v2);

        // Another actor's change is never joined, nor an undone one, nor
        // one the item changed after (the joined digest must match).
        let v3 = store.pim_version(&item).unwrap();
        save_ev1(&store, "Four", "v4");
        let (third, _) = record_joining(&store, "user", &item, v3, Some(second)).unwrap();
        assert_ne!(third, second);
        let v4 = store.pim_version(&item).unwrap();
        save_ev1(&store, "Five", "v5");
        let (fourth, _) = record_joining(&store, "mcp:c1", &item, v4, Some(second)).unwrap();
        assert_ne!(fourth, second, "the item changed since the call's change");
        assert!(store.claim_pim_change_undo(fourth).unwrap());
        let v5 = store.pim_version(&item).unwrap();
        save_ev1(&store, "Six", "v6");
        let (fifth, _) = record_joining(&store, "mcp:c1", &item, v5, Some(fourth)).unwrap();
        assert_ne!(fifth, fourth, "undone");
    }

    #[test]
    fn mail_marks_the_items_newest_change_and_old_changes_go() {
        let store = testing::store();
        let item = event_ref("ev1");
        save_ev1(&store, "One", "v1");
        let (id, _) = record(&store, "user", &item, None, NOW).unwrap();
        assert!(store.note_pim_change_mail("ev1").unwrap());
        assert!(!store.note_pim_change_mail("ev9").unwrap());
        assert!(store.pim_change(id).unwrap().unwrap().mail_sent);
        assert!(store.claim_pim_change_undo(id).unwrap());
        assert!(!store.note_pim_change_mail("ev1").unwrap(), "undone");

        // The next record purges changes older than the window.
        saved(
            &store,
            &PimItem::Event(testing::event("ev2", "u2", "Two")),
            "v2",
        );
        let later = crate::undo::undo_deadline(NOW, PIM_UNDO_SECS);
        record(&store, "user", &event_ref("ev2"), None, later).unwrap();
        assert_eq!(store.pim_change(id).unwrap(), None);
    }

    /// A CalDAV event saved and uploaded (it has a URL), then deleted.
    fn uploaded_then_deleted(store: &Store) -> (PimVersion, i64) {
        let mut event = testing::event("ev1", "u1", "Standup");
        event.calendar_id = DAV_CAL.into();
        let item = PimItem::Event(event);
        let write = store
            .save_pim_item(&item, &testing::raw("v1"), NOW)
            .unwrap();
        store
            .with_conn(|c| {
                c.execute(
                    "UPDATE pim_objects SET href = '/cal/u1.ics', etag = '\"1\"' WHERE id = ?1",
                    [write.object_id],
                )?;
                c.execute("UPDATE pim_ops SET state = 'done'", [])?;
                Ok(())
            })
            .unwrap();
        let before = store.pim_version(&item.item_ref()).unwrap().unwrap();
        store.delete_pim_item(&item.item_ref(), NOW).unwrap();
        assert_eq!(store.pim_version(&item.item_ref()).unwrap(), None);
        (before, write.object_id)
    }

    fn object_href(store: &Store, object: i64) -> Option<String> {
        store.pim_object_by_id(object).unwrap().and_then(|o| o.href)
    }

    #[test]
    fn a_delete_not_started_is_dropped_by_the_restore() {
        let store = testing::store();
        let (before, object) = uploaded_then_deleted(&store);
        let write = store
            .restore_pim_item(
                &before.item,
                &before.raw,
                NOW + 1,
                &as_now(&store, &before.item.item_ref(), false),
            )
            .unwrap();
        assert_eq!(write.object_id, object);
        assert!(
            store
                .pim_version(&before.item.item_ref())
                .unwrap()
                .is_some()
        );
        // The server still has it: the upload replaces it at its URL.
        assert_eq!(object_href(&store, object).as_deref(), Some("/cal/u1.ics"));
        let waiting: Vec<String> = store
            .pim_ops(Some(crate::queue::OpState::Pending))
            .unwrap()
            .into_iter()
            .map(|op| op.operation.kind().to_owned())
            .collect();
        assert_eq!(waiting, ["put"]);
        assert!(!store.is_quiet_pim_op(write.op_ids[0]).unwrap());
    }

    #[test]
    fn after_a_started_delete_the_restore_uploads_anew_and_quietly() {
        let store = testing::store();
        let (before, object) = uploaded_then_deleted(&store);
        store
            .with_conn(|c| {
                c.execute(
                    "UPDATE pim_ops SET state = 'in_flight' WHERE kind = 'delete'",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let write = store
            .restore_pim_item(
                &before.item,
                &before.raw,
                NOW + 1,
                &as_now(&store, &before.item.item_ref(), true),
            )
            .unwrap();
        assert_eq!(write.object_id, object);
        assert_eq!(object_href(&store, object), None);
        assert!(store.is_quiet_pim_op(write.op_ids[0]).unwrap());

        // A quiet delete of what an undo removes.
        let gone = store
            .undo_delete_pim_item(
                &before.item.item_ref(),
                NOW + 2,
                &as_now(&store, &before.item.item_ref(), true),
            )
            .unwrap();
        for op in &gone.op_ids {
            assert!(store.is_quiet_pim_op(*op).unwrap());
        }
        assert_eq!(store.pim_version(&before.item.item_ref()).unwrap(), None);
    }

    #[test]
    fn a_local_item_deleted_comes_back() {
        let store = testing::store();
        let task = PimItem::task(testing::task("t1", "ut1", "Write"));
        let before = saved(&store, &task, "v1");
        store.delete_pim_item(&task.item_ref(), NOW).unwrap();
        let write = store
            .restore_pim_item(
                &before.item,
                &before.raw,
                NOW + 1,
                &as_now(&store, &task.item_ref(), false),
            )
            .unwrap();
        assert!(write.op_ids.is_empty(), "local: nothing to upload");
        assert_eq!(store.pim_version(&task.item_ref()).unwrap(), Some(before));
    }
}
