//! Undo of calendar, contact and task changes (R9, ADR 0259).
//!
//! * **Recording.** A write request (create, update, move or delete of an
//!   event, task or contact) runs with a recording ([`recorded`]): every
//!   item [`Service::save_item`], [`Service::delete_item`] or
//!   [`Service::move_item`] touches is noted with its stored version before
//!   the first write ([`Service::touch_item`]). After the request the
//!   touched items become one change in the store
//!   (`nail_store::pim::changes`), and the answer (`EventSaved`,
//!   `TaskSaved`, `ContactSaved`, `PimDeleted`) names it ([`PimUndo`]).
//!   Scheduling (answers, cancellations) and sync never record.
//! * **Mail.** A meeting the user organizes in an Exchange calendar is
//!   mailed by the server on every write: its change has its mail sent.
//!   Invitations Nail sends (`SendInvitations`) mark the event's newest
//!   change.
//! * **Undo** ([`undo_change`]): refused when the change is unknown or
//!   older than [`PIM_UNDO_SECS`], undone already, or an item changed
//!   since; asks when mail went out and the request has no `send_update`.
//!   Then, backwards, created items are deleted and earlier versions are
//!   written back through the operation queue. With `send_update` the
//!   attendees get a cancellation (a created meeting, attendees the change
//!   added) and an update (the restored meeting) through the scheduling
//!   paths (iMIP), or from Exchange itself; without, the writes are quiet
//!   (`SCHEDULE-AGENT=CLIENT`, Exchange's `pim_quiet_ops`).

use std::sync::{Arc, Mutex, PoisonError};

use nail_api::pim::{CalendarEvent, PimItemRef};
use nail_api::scheduling::CancelScope;
use nail_api::undo::{PIM_UNDO_SECS, PimUndo, PimUndoIssue, PimUndoQuestion, PimUndoResult};
use nail_api::{
    ApiError, ErrorCode, LocalizedMessage, OpId, PimChangeId, PimSourceId, Request, Response,
};
use nail_itip::address::same;
use nail_store::pim::PimItem;
use nail_store::pim::changes::{
    NewPimChange, PimChangeKind, PimChangePart, PimChangeRecord, PimVersion, UndoWrite,
    parse_pim_change_id, pim_change_id, version_digest,
};

use super::events::ItemWrite;
use crate::error::{CoreError, Result};
use crate::mail_actions::USER_ACTOR;
use crate::service::Service;

/// The items a recorded request touched, in write order, with their
/// version before.
#[derive(Default)]
struct Recording {
    touched: Vec<(PimItemRef, String, Option<PimVersion>)>,
}

tokio::task_local! {
    /// The recording of the request running on this task (none outside a
    /// recorded request).
    static RECORDING: Arc<Mutex<Recording>>;
}

/// Whether a request records its change for undo.
pub(super) fn records(request: &Request) -> bool {
    matches!(
        request,
        Request::CreateEvent { .. }
            | Request::UpdateEvent { .. }
            | Request::DeleteEvent { .. }
            | Request::MoveEvent { .. }
            | Request::CreateTask { .. }
            | Request::UpdateTask { .. }
            | Request::CompleteTask { .. }
            | Request::MoveTask { .. }
            | Request::DeleteTask { .. }
            | Request::CreateContact { .. }
            | Request::UpdateContact { .. }
            | Request::DeleteContacts { .. }
            | Request::MoveContact { .. }
    )
}

/// The item a request is about (none for a create: the first item it
/// writes).
fn named_item(request: &Request) -> Option<PimItemRef> {
    match request {
        Request::UpdateEvent { event_id, .. }
        | Request::DeleteEvent { event_id, .. }
        | Request::MoveEvent { event_id, .. } => Some(PimItemRef::Event {
            event_id: event_id.clone(),
        }),
        Request::UpdateTask { task_id, .. }
        | Request::CompleteTask { task_id, .. }
        | Request::MoveTask { task_id, .. }
        | Request::DeleteTask { task_id, .. } => Some(PimItemRef::Task {
            task_id: task_id.clone(),
        }),
        Request::UpdateContact { contact_id, .. } | Request::MoveContact { contact_id, .. } => {
            Some(PimItemRef::Contact {
                contact_id: contact_id.clone(),
            })
        }
        Request::DeleteContacts { contact_ids } => {
            contact_ids.first().map(|id| PimItemRef::Contact {
                contact_id: id.clone(),
            })
        }
        _ => None,
    }
}

/// The answer with its undo.
fn with_undo(mut response: Response, change: Option<PimUndo>) -> Response {
    match &mut response {
        Response::EventSaved { undo, .. }
        | Response::TaskSaved { undo, .. }
        | Response::ContactSaved { undo, .. }
        | Response::PimDeleted { undo, .. } => *undo = change,
        _ => {}
    }
    response
}

/// Runs a write request of [`records`] as `actor`, recording what it
/// changed — into `joins`, the change an earlier request of the same agent
/// or plug-in write call recorded, so one call is one change (ADR 0261);
/// the answer names the change.
pub(super) async fn recorded(
    service: &Service,
    request: Request,
    actor: &str,
    joins: Option<&PimChangeId>,
) -> Result<Response> {
    let main = named_item(&request);
    let recording = Arc::new(Mutex::new(Recording::default()));
    let response = RECORDING
        .scope(
            Arc::clone(&recording),
            Box::pin(super::dispatch(service, request)),
        )
        .await?;
    let touched = std::mem::take(
        &mut recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .touched,
    );
    let undo = match service.record_change(actor, main, touched, joins).await {
        Ok(undo) => undo,
        Err(err) => {
            tracing::warn!(%err, "cannot record a calendar, contact or task change for undo");
            None
        }
    };
    Ok(with_undo(response, undo))
}

/// `conflict` or `not_found` with the issue's text.
fn issue(issue: PimUndoIssue, change: &PimChangeId) -> CoreError {
    let code = if issue == PimUndoIssue::Expired {
        ErrorCode::NotFound
    } else {
        ErrorCode::Conflict
    };
    ApiError::new(code, format!("change {change}: {}", issue.as_str()))
        .with_localized(LocalizedMessage::new(issue.message_id()))
        .into()
}

/// What a change does to the attendees of its events when undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tell {
    /// Nothing went out with the change: the undo writes as usual.
    Nothing,
    /// Mail went out; the user chose to send an update or cancellation.
    Attendees,
    /// Mail went out; the user chose to leave the attendees alone.
    Nobody,
}

/// `UndoPimChange` as `actor`: the local user undoes any change; another
/// actor only its own (another's answers like an expired one).
pub(super) async fn undo_change(
    service: &Service,
    change_id: &PimChangeId,
    send_update: Option<bool>,
    actor: &str,
) -> Result<PimUndoResult> {
    let n = parse_pim_change_id(change_id.as_str())
        .ok_or_else(|| issue(PimUndoIssue::Expired, change_id))?;
    let record = service
        .inner
        .store
        .call(move |s| s.pim_change(n))
        .await?
        .filter(|r| actor == USER_ACTOR || r.actor == actor)
        .filter(|r| nail_store::undo_open(r.created_at, PIM_UNDO_SECS, service.pim_now()))
        .ok_or_else(|| issue(PimUndoIssue::Expired, change_id))?;
    if record.undone {
        return Err(issue(PimUndoIssue::UndoneAlready, change_id));
    }
    for part in &record.parts {
        let current = service.item_version(&part.item).await?;
        if current.map(|v| version_digest(&v.item)) != part.after_digest {
            return Err(issue(PimUndoIssue::ChangedSince, change_id));
        }
    }
    let tell = match (record.mail_sent, send_update) {
        (false, _) => Tell::Nothing,
        (true, None) => {
            return Ok(PimUndoResult::Ask {
                question: question(&record),
            });
        }
        (true, Some(true)) => Tell::Attendees,
        (true, Some(false)) => Tell::Nobody,
    };
    if !service
        .inner
        .store
        .call(move |s| s.claim_pim_change_undo(n))
        .await?
    {
        return Err(issue(PimUndoIssue::UndoneAlready, change_id));
    }
    let mut written = false;
    match service.apply_undo(&record, tell, &mut written).await {
        Ok((op_ids, mail_sent)) => Ok(PimUndoResult::Undone { op_ids, mail_sent }),
        Err(err) => {
            // Nothing written: the change can be undone again later. Some
            // parts written: it stays undone as far as it got (a retry
            // would find the written parts changed).
            if written {
                tracing::warn!(%err, change = %change_id, "undo stopped after some of its writes");
            } else {
                tracing::warn!(%err, change = %change_id, "undo failed");
                if let Err(release) = service
                    .inner
                    .store
                    .call(move |s| s.release_pim_change_undo(n))
                    .await
                {
                    tracing::warn!(%release, "cannot release a failed undo");
                }
            }
            Err(changed_since(err, change_id))
        }
    }
}

/// An item changed between the check and the undo's write
/// ([`nail_store::Error::PimItemChanged`]) answers like one changed before
/// the check.
fn changed_since(err: CoreError, change: &PimChangeId) -> CoreError {
    match err {
        CoreError::Store(nail_store::Error::PimItemChanged(_)) => {
            issue(PimUndoIssue::ChangedSince, change)
        }
        other => other,
    }
}

/// What to ask before undoing a change whose mail went out.
fn question(record: &PimChangeRecord) -> PimUndoQuestion {
    if record.change == PimChangeKind::Create {
        PimUndoQuestion::SendCancellation
    } else {
        PimUndoQuestion::SendUpdate
    }
}

/// The event of a version.
fn event_of(version: Option<&PimVersion>) -> Option<&CalendarEvent> {
    match version.map(|v| &v.item) {
        Some(PimItem::Event(event)) => Some(event),
        _ => None,
    }
}

/// Attendees of `from` that `to` does not have.
fn dropped_attendees(from: &CalendarEvent, to: Option<&CalendarEvent>) -> Vec<String> {
    from.fields
        .attendees
        .iter()
        .map(|a| a.email.clone())
        .filter(|email| {
            to.is_none_or(|t| !t.fields.attendees.iter().any(|a| same(&a.email, email)))
        })
        .collect()
}

/// Whether the server of `source` mails attendees itself (Exchange).
fn server_mails(source: &PimSourceId) -> bool {
    nail_api::exchange::exchange_pim_source_account(source).is_some()
}

impl Service {
    /// The stored version of an item.
    async fn item_version(&self, item: &PimItemRef) -> Result<Option<PimVersion>> {
        let key = item.clone();
        Ok(self.inner.store.call(move |s| s.pim_version(&key)).await?)
    }

    /// Notes an item a recorded request is about to write (its version
    /// before the first write). Outside a recorded request: nothing.
    pub(crate) async fn touch_item(&self, item: &PimItemRef, collection: &str) {
        let Ok(recording) = RECORDING.try_with(Arc::clone) else {
            return;
        };
        let seen = recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .touched
            .iter()
            .any(|(i, ..)| i == item);
        if seen {
            return;
        }
        let before = match self.item_version(item).await {
            Ok(version) => version,
            Err(err) => {
                tracing::warn!(%err, "cannot keep an item's version for undo");
                return;
            }
        };
        let collection = before
            .as_ref()
            .map_or(collection, |v| v.item.collection_id())
            .to_owned();
        recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .touched
            .push((item.clone(), collection, before));
    }

    /// Records what a request changed; its undo.
    async fn record_change(
        &self,
        actor: &str,
        main: Option<PimItemRef>,
        touched: Vec<(PimItemRef, String, Option<PimVersion>)>,
        joins: Option<&PimChangeId>,
    ) -> Result<Option<PimUndo>> {
        let mut parts = Vec::with_capacity(touched.len());
        let mut mail_sent = false;
        for (item, collection_id, before) in touched {
            let after = self.item_version(&item).await?;
            for event in [event_of(before.as_ref()), event_of(after.as_ref())]
                .into_iter()
                .flatten()
            {
                if let Ok(source) = self.collection_source(event.calendar_id.as_str()).await {
                    mail_sent |= crate::exchange::pim::server_mails_attendees(self, &source, event);
                }
            }
            parts.push(PimChangePart {
                item,
                collection_id,
                before,
                after_digest: after.map(|v| version_digest(&v.item)),
            });
        }
        let change = NewPimChange {
            actor: actor.to_owned(),
            main,
            parts,
            mail_sent,
            joins: joins.and_then(|id| parse_pim_change_id(id.as_str())),
        };
        let now = self.pim_now();
        let recorded = self
            .inner
            .store
            .call(move |s| s.record_pim_change(&change, now))
            .await?;
        Ok(recorded.map(|(id, at)| PimUndo {
            change_id: PimChangeId::new(pim_change_id(id)),
            until: nail_store::undo_until(at, PIM_UNDO_SECS),
        }))
    }

    /// Notes that invitations or updates of an event went out: its newest
    /// change has its mail sent (undo asks first).
    pub(crate) async fn note_change_mail(&self, event_id: &str) {
        let id = event_id.to_owned();
        if let Err(err) = self
            .inner
            .store
            .call(move |s| s.note_pim_change_mail(&id))
            .await
        {
            tracing::warn!(%err, "cannot note the mail of a calendar change");
        }
    }

    /// Undoes a claimed change: its parts backwards. Returns the queued
    /// operations and whether mail went to attendees; `written` says whether
    /// anything was written (also when it fails part-way). Every store
    /// write checks in its own transaction that the item still holds what
    /// the change, or the undo's own write before it, left ([`UndoWrite`]).
    async fn apply_undo(
        &self,
        record: &PimChangeRecord,
        tell: Tell,
        written: &mut bool,
    ) -> Result<(Vec<OpId>, bool)> {
        let quiet = tell == Tell::Nobody;
        let mut ops = Vec::new();
        let mut mailed = false;
        let mut update = Vec::new();
        for part in record.parts.iter().rev() {
            let mut expected = part.after_digest.clone();
            let current = self.item_version(&part.item).await?;
            // Who tells the attendees: Nail (iMIP) or the server, which does
            // when the undo's writes replay (Exchange).
            let event = event_of(current.as_ref()).or_else(|| event_of(part.before.as_ref()));
            let route = match event {
                Some(event) if tell == Tell::Attendees => {
                    Some(self.collection_source(event.calendar_id.as_str()).await?)
                }
                _ => None,
            };
            let imip = route.as_ref().is_some_and(|source| !server_mails(source));
            if let (Some(source), Some(event)) = (&route, event)
                && server_mails(source)
            {
                mailed |= crate::exchange::pim::server_mails_attendees(self, source, event);
            }
            match (&part.before, current) {
                (None, None) => {}
                (None, Some(current)) => {
                    let how = UndoWrite { quiet, expected };
                    let (o, m) = self.undo_create(&part.item, &current, imip, how).await?;
                    *written = true;
                    ops.extend(o);
                    mailed |= m;
                }
                (Some(before), current) => {
                    if imip
                        && let (Some(was), Some(PimItem::Event(now))) =
                            (event_of(Some(before)), current.as_ref().map(|c| &c.item))
                    {
                        let dropped = dropped_attendees(now, Some(was));
                        if !dropped.is_empty() {
                            let sent = self
                                .cancel_meeting(
                                    &now.id,
                                    CancelScope::Attendees,
                                    None,
                                    &dropped,
                                    None,
                                )
                                .await?;
                            *written = true;
                            mailed |= !sent.sent.is_empty();
                            ops.extend(sent.op_ids);
                            // The cancellation wrote the meeting without
                            // them: the restore expects that version.
                            expected = sent.event.map(|e| version_digest(&PimItem::Event(*e)));
                        }
                    }
                    let current = self.item_version(&part.item).await?;
                    let how = UndoWrite { quiet, expected };
                    ops.extend(self.restore(before, current.as_ref(), how, written).await?);
                    if imip && let Some(event) = event_of(Some(before)) {
                        update.push(event.id.clone());
                    }
                }
            }
        }
        for event_id in update {
            let event = self.event(&event_id).await?;
            if dropped_attendees(&event, None).is_empty() {
                continue;
            }
            let sent = self.send_invitations(&event_id, None, &[], None).await?;
            mailed |= !sent.sent.is_empty();
        }
        Ok((ops, mailed))
    }

    /// Deletes what a change created; with `imip` a meeting is cancelled
    /// for its attendees (Nail mails them), else it is deleted as `how`
    /// says.
    async fn undo_create(
        &self,
        item: &PimItemRef,
        current: &PimVersion,
        imip: bool,
        how: UndoWrite,
    ) -> Result<(Vec<OpId>, bool)> {
        if imip
            && let PimItem::Event(event) = &current.item
            && !dropped_attendees(event, None).is_empty()
        {
            let result = self
                .cancel_meeting(&event.id, CancelScope::Meeting, None, &[], None)
                .await?;
            return Ok((result.op_ids, !result.sent.is_empty()));
        }
        let write = self
            .remove_item(item.clone(), current.item.collection_id(), Some(how))
            .await?;
        Ok((super::op_ids(&write.op_ids), false))
    }

    /// Writes `before` back as `how` says (moved back first when the change
    /// moved it).
    async fn restore(
        &self,
        before: &PimVersion,
        current: Option<&PimVersion>,
        mut how: UndoWrite,
        written: &mut bool,
    ) -> Result<Vec<OpId>> {
        let mut ops = Vec::new();
        let item = before.item.item_ref();
        if let Some(current) = current
            && current.item.collection_id() != before.item.collection_id()
        {
            let (moved, left) = self
                .undo_move(
                    item,
                    current.item.collection_id(),
                    before.item.collection_id(),
                    how.expected,
                )
                .await?;
            *written = true;
            ops.extend(moved);
            how.expected = left;
        }
        let (item, raw) = match &before.item {
            // A meeting's attendees take only a higher SEQUENCE as news.
            PimItem::Event(event) => {
                let mut event = event.clone();
                let newest = event_of(current).map_or(event.sequence, |c| c.sequence);
                event.sequence = event.sequence.max(newest) + 1;
                event.updated_at = Some(nail_store::pim::time::utc_string(self.pim_now()));
                let raw = self.event_text(&event, Some(&before.raw), None);
                (PimItem::Event(event), raw)
            }
            other => (other.clone(), before.raw.clone()),
        };
        let write = self.write_item(item, raw, ItemWrite::Restore(how)).await?;
        *written = true;
        ops.extend(super::op_ids(&write.op_ids));
        Ok(ops)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nail_api::pim::{Attendee, EventFields, PimItemSync, PimTime};

    fn meeting(attendees: &[&str]) -> CalendarEvent {
        let mut fields = EventFields::new(
            "Review",
            PimTime::utc("2026-10-05T09:00:00"),
            PimTime::utc("2026-10-05T10:00:00"),
        );
        fields.attendees = attendees.iter().map(|a| Attendee::new(*a)).collect();
        CalendarEvent {
            id: "ev1".into(),
            calendar_id: "cal".into(),
            uid: "u1".into(),
            fields,
            recurrence: None,
            overrides: Vec::new(),
            sequence: 0,
            created_at: None,
            updated_at: None,
            read_only: false,
            sync: PimItemSync::Synced,
        }
    }

    #[test]
    fn write_requests_record_and_name_their_item() {
        let delete = Request::DeleteContacts {
            contact_ids: vec!["ct1".into(), "ct2".into()],
        };
        assert!(records(&delete));
        assert_eq!(
            named_item(&delete),
            Some(PimItemRef::Contact {
                contact_id: "ct1".into()
            })
        );
        let complete = Request::CompleteTask {
            task_id: "t1".into(),
            completed: true,
        };
        assert!(records(&complete));
        assert_eq!(
            named_item(&complete),
            Some(PimItemRef::Task {
                task_id: "t1".into()
            })
        );
        assert!(!records(&Request::ListPimSources));
        assert!(!records(&Request::DeleteContactGroup {
            group_id: "g1".into()
        }));
    }

    #[test]
    fn saves_and_deletes_carry_their_undo() {
        let undo = PimUndo {
            change_id: "change-3".into(),
            until: "2026-12-01T11:00:00Z".into(),
        };
        let deleted = with_undo(
            Response::PimDeleted {
                op_ids: Vec::new(),
                undo: None,
            },
            Some(undo.clone()),
        );
        assert_eq!(
            deleted,
            Response::PimDeleted {
                op_ids: Vec::new(),
                undo: Some(undo.clone()),
            }
        );
        assert_eq!(with_undo(Response::Done, Some(undo)), Response::Done);
    }

    #[test]
    fn attendees_a_change_added_are_the_ones_to_cancel() {
        let after = meeting(&["a@example.org", "b@example.org"]);
        let before = meeting(&["A@example.org"]);
        assert_eq!(dropped_attendees(&after, Some(&before)), ["b@example.org"]);
        assert_eq!(dropped_attendees(&after, None).len(), 2);
        assert_eq!(
            dropped_attendees(&before, Some(&after)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn undoing_a_created_meeting_asks_about_a_cancellation() {
        let record = |change| PimChangeRecord {
            id: 1,
            actor: USER_ACTOR.into(),
            item: PimItemRef::Event {
                event_id: "ev1".into(),
            },
            change,
            mail_sent: true,
            undone: false,
            created_at: 0,
            parts: Vec::new(),
        };
        assert_eq!(
            question(&record(PimChangeKind::Create)),
            PimUndoQuestion::SendCancellation
        );
        assert_eq!(
            question(&record(PimChangeKind::Update)),
            PimUndoQuestion::SendUpdate
        );
        assert_eq!(
            question(&record(PimChangeKind::Delete)),
            PimUndoQuestion::SendUpdate
        );
    }

    #[test]
    fn refusals_carry_their_issue() {
        let change = PimChangeId::new("change-4");
        let expired: ApiError = issue(PimUndoIssue::Expired, &change).into();
        assert_eq!(expired.code, ErrorCode::NotFound);
        assert_eq!(
            expired.localized.unwrap().id,
            PimUndoIssue::Expired.message_id()
        );
        let changed: ApiError = issue(PimUndoIssue::ChangedSince, &change).into();
        assert_eq!(changed.code, ErrorCode::Conflict);
        assert_eq!(
            changed.localized.unwrap().id,
            PimUndoIssue::ChangedSince.message_id()
        );
        // A change that landed between the check and the write answers the
        // same; other errors stay as they are.
        let raced: ApiError = changed_since(
            nail_store::Error::PimItemChanged("ev1".into()).into(),
            &change,
        )
        .into();
        assert_eq!(
            raced.localized.unwrap().id,
            PimUndoIssue::ChangedSince.message_id()
        );
        let other: ApiError =
            changed_since(nail_store::Error::Conflict("busy".into()).into(), &change).into();
        assert_eq!(other.localized, None);
    }
}
