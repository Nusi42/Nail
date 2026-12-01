//! Undo of calendar, contact and task changes against the real core
//! (`demo-multi`: the mock CalDAV / CardDAV server and SMTP server; R9,
//! ADR 0259): creates, updates and deletes of events (one occurrence, a
//! split series), contacts and tasks undone on the server; a change made
//! since is never overwritten; changes expire and survive a restart; a
//! change whose invitations went out asks first and then sends the
//! attendees a cancellation or an update — or nothing.

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod pim_fixture;
use common::{eventually, ok, until_some};
use pim_fixture::{Pim, dav_objects};

use chrono::{Duration, NaiveDate, NaiveDateTime};
use nail_api::pim::calendar::{Attendee, CalendarEvent, EventFields};
use nail_api::pim::{ContactFields, EditScope, PimTime, TaskFields, TaskStatus};
use nail_api::undo::{PIM_UNDO_SECS, PimUndoIssue, PimUndoQuestion, PimUndoResult};
use nail_api::{ErrorCode, EventId, PimChangeId, Request, Response};
use nail_core::Service;
use nail_core::demo::MULTI_DAV_OTHER_EMAIL;
use serde_json::json;

/// Past the window in which one actor's writes of an item join one
/// change: the next write is a change of its own.
const NEXT_CHANGE: i64 = 3;

/// The time `days` days after `time`.
fn shifted(time: &PimTime, days: i64) -> PimTime {
    let later = |local: &str| {
        (NaiveDateTime::parse_from_str(local, "%Y-%m-%dT%H:%M:%S").unwrap() + Duration::days(days))
            .format("%Y-%m-%dT%H:%M:%S")
            .to_string()
    };
    match time {
        PimTime::Zoned { local, tz } => PimTime::zoned(later(local), tz.clone()),
        PimTime::Floating { local } => PimTime::floating(later(local)),
        PimTime::Date { date } => PimTime::date(
            (NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap() + Duration::days(days))
                .format("%Y-%m-%d")
                .to_string(),
        ),
    }
}

/// The change a save or delete names for its undo.
pub(crate) fn change_of(response: &Response) -> PimChangeId {
    match response {
        Response::EventSaved { undo, .. }
        | Response::TaskSaved { undo, .. }
        | Response::ContactSaved { undo, .. }
        | Response::PimDeleted { undo, .. } => undo
            .as_ref()
            .map_or_else(|| panic!("no undo: {response:?}"), |u| u.change_id.clone()),
        other => panic!("not a calendar, contact or task write: {other:?}"),
    }
}

/// The issue an undo was refused with.
pub(crate) fn refusal(response: &Response) -> (ErrorCode, String) {
    match response {
        Response::Error {
            code, localized, ..
        } => (
            *code,
            localized.as_ref().map(|l| l.id.clone()).unwrap_or_default(),
        ),
        other => panic!("not refused: {other:?}"),
    }
}

/// The refusal of an undo for `issue`.
fn refused(issue: PimUndoIssue) -> (ErrorCode, String) {
    let code = if issue == PimUndoIssue::Expired {
        ErrorCode::NotFound
    } else {
        ErrorCode::Conflict
    };
    (code, issue.message_id())
}

/// Whether one of the mock server's objects in `collection` has `text`.
fn on_server(pim: &Pim, collection: &str, text: &str) -> bool {
    dav_objects(&pim.f, collection)
        .iter()
        .any(|o| o.contains(text))
}

impl Pim {
    /// A one-hour event in the Personal calendar, `days` from today at
    /// 11:00 UTC.
    fn fields(&self, title: &str, days: i64) -> EventFields {
        let utc = |hour| PimTime::utc(&self.at(days, hour)[..19]);
        EventFields::new(title, utc(11), utc(12))
    }

    /// Creates an event; its answer.
    async fn create_event(&self, fields: EventFields) -> Response {
        ok(
            &self.f.service,
            Request::CreateEvent {
                calendar_id: self.personal.as_str().into(),
                fields: Box::new(fields),
                recurrence: None,
            },
        )
        .await
    }

    /// Creates an event and waits until the server has it; its id and the
    /// change.
    async fn uploaded_event(&self, fields: EventFields) -> (EventId, PimChangeId) {
        let title = fields.title.clone();
        let saved = self.create_event(fields).await;
        let Response::EventSaved { event, .. } = &saved else {
            panic!("{saved:?}")
        };
        let id = event.id.clone();
        self.written_back("personal", &format!("SUMMARY:{title}"), || async {
            self.event(id.as_str()).await.map(|e| e.sync)
        })
        .await;
        (id, change_of(&saved))
    }

    /// Changes an event as a whole.
    async fn update_event(&self, id: &EventId, fields: EventFields) -> Response {
        ok(
            &self.f.service,
            Request::UpdateEvent {
                event_id: id.clone(),
                scope: EditScope::All,
                recurrence_id: None,
                fields: Box::new(fields),
                recurrence: None,
            },
        )
        .await
    }

    /// Sends the invitations of an event to every attendee.
    async fn invite(&self, id: &EventId) {
        ok(
            &self.f.service,
            Request::SendInvitations {
                event_id: id.clone(),
                recurrence_id: None,
                attendees: Vec::new(),
                comment: None,
            },
        )
        .await;
    }

    /// Whether the SMTP server got an iTIP `method` about `title` for
    /// `to`.
    fn mailed(&self, method: &str, title: &str, to: &str) -> bool {
        self.f.smtp_data().iter().any(|m| {
            m.contains(&format!("METHOD:{method}"))
                && m.contains(&format!("SUMMARY:{title}"))
                && m.contains(to)
        })
    }
}

#[tokio::test]
async fn created_changed_and_deleted_events_are_undone_on_the_caldav_server() {
    let pim = Pim::start().await;

    // A created event goes again, also from the server.
    let (id, change) = pim.uploaded_event(pim.fields("Undo review", 3)).await;
    let (ops, mailed) = pim.undone(&change, None).await;
    assert!(!ops.is_empty() && !mailed, "{ops:?}");
    assert!(pim.event(id.as_str()).await.is_none());
    eventually("the created event gone from the server", || async {
        !on_server(&pim, "personal", "SUMMARY:Undo review")
    })
    .await;
    assert_eq!(
        refusal(&pim.undo(&change, None).await),
        refused(PimUndoIssue::UndoneAlready)
    );

    // A changed event gets its earlier version back.
    pim.advance(NEXT_CHANGE);
    let (id, _) = pim.uploaded_event(pim.fields("Planning", 4)).await;
    pim.advance(NEXT_CHANGE);
    let mut moved = pim.fields("Planning (moved)", 5);
    moved.location = Some("Room 4".into());
    let change = change_of(&pim.update_event(&id, moved).await);
    pim.written_back("personal", "SUMMARY:Planning (moved)", || async {
        pim.event(id.as_str()).await.map(|e| e.sync)
    })
    .await;
    pim.undone(&change, None).await;
    let event = pim.event(id.as_str()).await.unwrap();
    assert_eq!(event.fields, pim.fields("Planning", 4));
    eventually("the earlier version on the server", || async {
        on_server(&pim, "personal", "SUMMARY:Planning")
            && !on_server(&pim, "personal", "Planning (moved)")
            && !on_server(&pim, "personal", "Room 4")
    })
    .await;

    // A deleted event comes back after the server deleted it.
    pim.advance(NEXT_CHANGE);
    let deleted = ok(
        &pim.f.service,
        Request::DeleteEvent {
            event_id: id.clone(),
            scope: EditScope::All,
            recurrence_id: None,
        },
    )
    .await;
    let change = change_of(&deleted);
    eventually("the event deleted on the server", || async {
        !on_server(&pim, "personal", "SUMMARY:Planning")
    })
    .await;
    pim.undone(&change, None).await;
    assert_eq!(
        pim.event(id.as_str()).await.unwrap().fields.title,
        "Planning"
    );
    pim.written_back("personal", "SUMMARY:Planning", || async {
        pim.event(id.as_str()).await.map(|e| e.sync)
    })
    .await;
    pim.sync_again().await;
    assert!(pim.event(id.as_str()).await.is_some(), "the id stays");

    pim.stop().await;
}

#[tokio::test]
async fn occurrence_edits_and_split_series_are_undone() {
    let pim = Pim::start().await;
    let original = pim.event_titled("Team sync").await.unwrap();
    let id = original.id.clone();
    let rrule = |object: &str| {
        object
            .lines()
            .find(|l| l.starts_with("RRULE"))
            .map(str::to_owned)
    };
    let series_rule = || {
        dav_objects(&pim.f, "personal")
            .iter()
            .find(|o| o.contains("SUMMARY:Team sync") && o.contains("RRULE"))
            .and_then(|o| rrule(o))
    };
    let rule_before = series_rule().unwrap();
    let occurrence = |days: i64, title: &str| {
        let mut fields = original.fields.clone();
        fields.title = title.into();
        fields.start = shifted(&original.fields.start, days);
        fields.end = shifted(&original.fields.end, days);
        fields
    };
    let update = |scope, days: i64, title: &str| Request::UpdateEvent {
        event_id: id.clone(),
        scope,
        recurrence_id: Some(shifted(&original.fields.start, days)),
        fields: Box::new(occurrence(days, title)),
        recurrence: original.recurrence.clone(),
    };
    let same_series = |event: &CalendarEvent| {
        assert_eq!(event.fields, original.fields);
        assert_eq!(event.recurrence, original.recurrence);
        assert_eq!(event.overrides, original.overrides);
    };

    // One occurrence.
    let one = ok(
        &pim.f.service,
        update(EditScope::This, 7, "Team sync (moved)"),
    )
    .await;
    assert_eq!(
        pim.event(id.as_str()).await.unwrap().overrides.len(),
        original.overrides.len() + 1
    );
    eventually("the occurrence on the server", || async {
        on_server(&pim, "personal", "SUMMARY:Team sync (moved)")
    })
    .await;
    pim.undone(&change_of(&one), None).await;
    same_series(&pim.event(id.as_str()).await.unwrap());
    eventually("the occurrence gone from the server", || async {
        !on_server(&pim, "personal", "Team sync (moved)")
    })
    .await;

    // The following occurrences: the split-off series goes again.
    pim.advance(NEXT_CHANGE);
    let split = ok(
        &pim.f.service,
        update(EditScope::ThisAndFollowing, 21, "Team sync (new)"),
    )
    .await;
    let Response::EventSaved {
        split: Some(new), ..
    } = &split
    else {
        panic!("{split:?}")
    };
    eventually("the split on the server", || async {
        on_server(&pim, "personal", "SUMMARY:Team sync (new)")
            && series_rule().as_deref() != Some(rule_before.as_str())
    })
    .await;
    pim.undone(&change_of(&split), None).await;
    assert!(pim.event(new.id.as_str()).await.is_none());
    same_series(&pim.event(id.as_str()).await.unwrap());
    eventually("one series again on the server", || async {
        !on_server(&pim, "personal", "Team sync (new)")
            && series_rule().as_deref() == Some(rule_before.as_str())
    })
    .await;

    // One deleted occurrence comes back.
    pim.advance(NEXT_CHANGE);
    let deleted = ok(
        &pim.f.service,
        Request::DeleteEvent {
            event_id: id.clone(),
            scope: EditScope::This,
            recurrence_id: Some(shifted(&original.fields.start, 14)),
        },
    )
    .await;
    assert_ne!(
        pim.event(id.as_str()).await.unwrap().recurrence,
        original.recurrence
    );
    pim.undone(&change_of(&deleted), None).await;
    same_series(&pim.event(id.as_str()).await.unwrap());

    pim.stop().await;
}

#[tokio::test]
async fn contacts_and_tasks_are_undone_through_the_dav_servers() {
    let pim = Pim::start().await;
    let service = &pim.f.service;

    // A created contact goes again.
    let saved = ok(
        service,
        Request::CreateContact {
            address_book_id: pim.book.as_str().into(),
            fields: Box::new(ContactFields::named("Ada Undo")),
        },
    )
    .await;
    let Response::ContactSaved { contact, .. } = &saved else {
        panic!("{saved:?}")
    };
    let ada = contact.id.clone();
    pim.written_back("contacts", "FN:Ada Undo", || async {
        pim.contact(ada.as_str()).await.map(|c| c.sync)
    })
    .await;
    pim.undone(&change_of(&saved), None).await;
    assert!(pim.contact(ada.as_str()).await.is_none());
    eventually("the contact gone from the server", || async {
        !on_server(&pim, "contacts", "FN:Ada Undo")
    })
    .await;

    // A changed contact gets its name back; a deleted one returns.
    pim.advance(NEXT_CHANGE);
    let grace = pim.contact_named("Grace Hopper").await.unwrap();
    let mut renamed = grace.fields.clone();
    renamed.display_name = "Rear Admiral Hopper".into();
    let updated = ok(
        service,
        Request::UpdateContact {
            contact_id: grace.id.clone(),
            fields: Box::new(renamed),
        },
    )
    .await;
    eventually("the new name on the server", || async {
        on_server(&pim, "contacts", "FN:Rear Admiral Hopper")
    })
    .await;
    pim.undone(&change_of(&updated), None).await;
    assert_eq!(
        pim.contact(grace.id.as_str()).await.unwrap().fields,
        grace.fields
    );
    eventually("the old name on the server", || async {
        on_server(&pim, "contacts", "FN:Grace Hopper")
            && !on_server(&pim, "contacts", "Rear Admiral")
    })
    .await;
    pim.advance(NEXT_CHANGE);
    let deleted = ok(
        service,
        Request::DeleteContacts {
            contact_ids: vec![grace.id.clone()],
        },
    )
    .await;
    eventually("the contact deleted on the server", || async {
        !on_server(&pim, "contacts", "FN:Grace Hopper")
    })
    .await;
    pim.undone(&change_of(&deleted), None).await;
    assert_eq!(
        pim.contact(grace.id.as_str()).await.unwrap().fields,
        grace.fields
    );
    eventually("the contact back on the server", || async {
        on_server(&pim, "contacts", "FN:Grace Hopper")
    })
    .await;

    // The user's task changed and then completed at once: two changes,
    // undone one by one (only an agent's call joins its requests).
    pim.advance(NEXT_CHANGE);
    let task = |fields: TaskFields| Request::CreateTask {
        calendar_id: pim.tasks.as_str().into(),
        fields: Box::new(fields),
        recurrence: None,
    };
    let created = ok(service, task(TaskFields::titled("Ship release"))).await;
    let Response::TaskSaved { task: parent, .. } = &created else {
        panic!("{created:?}")
    };
    let parent = parent.as_ref().clone();
    pim.advance(NEXT_CHANGE);
    let mut renamed = parent.fields.clone();
    renamed.title = "Ship release now".into();
    let updated = ok(
        service,
        Request::UpdateTask {
            task_id: parent.id.clone(),
            fields: Box::new(renamed),
            recurrence: None,
        },
    )
    .await;
    let completed = ok(
        service,
        Request::CompleteTask {
            task_id: parent.id.clone(),
            completed: true,
        },
    )
    .await;
    assert_ne!(change_of(&updated), change_of(&completed));
    pim.undone(&change_of(&completed), None).await;
    let back = pim.task(parent.id.as_str()).await.unwrap();
    assert_eq!(back.fields.title, "Ship release now");
    assert_eq!(back.fields.status, TaskStatus::NeedsAction);
    pim.undone(&change_of(&updated), None).await;
    let back = pim.task(parent.id.as_str()).await.unwrap();
    assert_eq!(back.fields.title, "Ship release");

    // A task deleted with its subtask: both return, still related.
    pim.advance(NEXT_CHANGE);
    let mut sub = TaskFields::titled("Write the notes");
    sub.parent_id = Some(parent.id.clone());
    let child = ok(service, task(sub)).await;
    let Response::TaskSaved { task: child, .. } = &child else {
        panic!("{child:?}")
    };
    let child = child.id.clone();
    pim.written_back("tasks", "SUMMARY:Write the notes", || async {
        pim.task(child.as_str()).await.map(|t| t.sync)
    })
    .await;
    pim.advance(NEXT_CHANGE);
    let deleted = ok(
        service,
        Request::DeleteTask {
            task_id: parent.id.clone(),
            with_subtasks: true,
        },
    )
    .await;
    assert!(pim.task(child.as_str()).await.is_none());
    pim.undone(&change_of(&deleted), None).await;
    assert_eq!(
        pim.task(child.as_str()).await.unwrap().fields.parent_id,
        Some(parent.id.clone())
    );
    assert_eq!(
        pim.task(parent.id.as_str()).await.unwrap().subtask_ids,
        std::slice::from_ref(&child)
    );
    eventually("both tasks on the server", || async {
        on_server(&pim, "tasks", "SUMMARY:Ship release")
            && on_server(&pim, "tasks", "SUMMARY:Write the notes")
    })
    .await;

    pim.stop().await;
}

#[tokio::test]
async fn changes_made_since_are_kept_and_undo_survives_a_restart_but_expires() {
    let pim = Pim::start().await;

    // Another client changes the event after Nail did: the undo is
    // refused and the newer version stays.
    let (id, _) = pim.uploaded_event(pim.fields("Budget", 6)).await;
    pim.advance(NEXT_CHANGE);
    let change = change_of(&pim.update_event(&id, pim.fields("Budget v2", 6)).await);
    pim.written_back("personal", "SUMMARY:Budget v2", || async {
        pim.event(id.as_str()).await.map(|e| e.sync)
    })
    .await;
    let object = pim
        .f
        .control("dav-objects", &json!({"collection": "personal"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["data"].as_str().unwrap().contains("SUMMARY:Budget v2"))
        .cloned()
        .unwrap();
    pim.f.control(
        "dav-put",
        &json!({
            "collection": "personal",
            "name": object["name"],
            "data": object["data"].as_str().unwrap().replace("Budget v2", "Budget v3"),
        }),
    );
    until_some("the other client's change", || async {
        pim.sync_again().await;
        pim.event(id.as_str())
            .await
            .filter(|e| e.fields.title == "Budget v3")
    })
    .await;
    assert_eq!(
        refusal(&pim.undo(&change, None).await),
        refused(PimUndoIssue::ChangedSince)
    );
    assert_eq!(
        pim.event(id.as_str()).await.unwrap().fields.title,
        "Budget v3"
    );

    // An undo after the window is refused.
    pim.advance(NEXT_CHANGE);
    let late = change_of(&pim.update_event(&id, pim.fields("Budget v4", 6)).await);
    pim.advance(i64::try_from(PIM_UNDO_SECS).unwrap());
    assert_eq!(
        refusal(&pim.undo(&late, None).await),
        refused(PimUndoIssue::Expired)
    );
    assert_eq!(
        refusal(&pim.undo(&"change-999".into(), None).await),
        refused(PimUndoIssue::Expired)
    );

    // A change is kept over a restart.
    let saved = pim.create_event(pim.fields("Kept over a restart", 7)).await;
    let change = change_of(&saved);
    let Response::EventSaved { event, .. } = saved else {
        panic!("{saved:?}")
    };
    let kept = event.id;
    let Pim { f, running, .. } = pim;
    running.shutdown().await;
    f.service.shutdown().await;
    let service = Service::open(f.options()).unwrap();
    let undone = service
        .handle(Request::UndoPimChange {
            change_id: change,
            send_update: None,
        })
        .await;
    assert!(
        matches!(
            undone,
            Response::PimChangeUndone {
                result: PimUndoResult::Undone { .. }
            }
        ),
        "{undone:?}"
    );
    let gone = service.handle(Request::GetEvent { event_id: kept }).await;
    assert!(
        matches!(
            gone,
            Response::Error {
                code: ErrorCode::NotFound,
                ..
            }
        ),
        "{gone:?}"
    );
    service.shutdown().await;
}

#[tokio::test]
async fn undoing_a_change_whose_invitations_went_out_asks_and_tells_the_attendees_or_not() {
    let pim = Pim::start().await;
    let meeting = |title: &str, days: i64, attendees: &[&str]| {
        let mut fields = pim.fields(title, days);
        fields.attendees = attendees.iter().map(|a| Attendee::new(*a)).collect();
        fields
    };
    let created = |response: &Response| match response {
        Response::EventSaved { event, .. } => event.id.clone(),
        other => panic!("{other:?}"),
    };

    // A created meeting: asked first, then cancelled for the attendees.
    let saved = pim
        .create_event(meeting("Undo planning", 8, &[MULTI_DAV_OTHER_EMAIL]))
        .await;
    let (id, change) = (created(&saved), change_of(&saved));
    pim.invite(&id).await;
    eventually("the invitation is sent", || async {
        pim.mailed("REQUEST", "Undo planning", MULTI_DAV_OTHER_EMAIL)
    })
    .await;
    assert_eq!(
        pim.undo(&change, None).await,
        Response::PimChangeUndone {
            result: PimUndoResult::Ask {
                question: PimUndoQuestion::SendCancellation
            }
        }
    );
    assert!(
        pim.event(id.as_str()).await.is_some(),
        "nothing changed yet"
    );
    let (_, mailed) = pim.undone(&change, Some(true)).await;
    assert!(mailed);
    assert!(pim.event(id.as_str()).await.is_none());
    eventually("the cancellation is sent", || async {
        pim.mailed("CANCEL", "Undo planning", MULTI_DAV_OTHER_EMAIL)
    })
    .await;

    // The user may leave the attendees alone.
    pim.advance(NEXT_CHANGE);
    let saved = pim
        .create_event(meeting("Quiet planning", 9, &[MULTI_DAV_OTHER_EMAIL]))
        .await;
    let (id, change) = (created(&saved), change_of(&saved));
    pim.invite(&id).await;
    eventually("the quiet invitation is sent", || async {
        pim.mailed("REQUEST", "Quiet planning", MULTI_DAV_OTHER_EMAIL)
    })
    .await;
    let (_, mailed) = pim.undone(&change, Some(false)).await;
    assert!(!mailed);
    assert!(pim.event(id.as_str()).await.is_none());
    eventually("the quiet meeting gone from the server", || async {
        !on_server(&pim, "personal", "SUMMARY:Quiet planning")
    })
    .await;
    assert!(!pim.mailed("CANCEL", "Quiet planning", MULTI_DAV_OTHER_EMAIL));

    // A changed meeting: the added attendee's invitation is cancelled,
    // the others get the earlier version as an update.
    pim.advance(NEXT_CHANGE);
    let added = "carol@example.org";
    let saved = pim
        .create_event(meeting("Review planning", 10, &[MULTI_DAV_OTHER_EMAIL]))
        .await;
    let id = created(&saved);
    pim.invite(&id).await;
    pim.advance(NEXT_CHANGE);
    // The editor sends the whole event, its organizer too.
    let mut more = meeting("Review planning", 10, &[MULTI_DAV_OTHER_EMAIL, added]);
    more.organizer = pim.event(id.as_str()).await.unwrap().fields.organizer;
    let change = change_of(&pim.update_event(&id, more).await);
    pim.invite(&id).await;
    eventually("the added attendee is invited", || async {
        pim.mailed("REQUEST", "Review planning", added)
    })
    .await;
    assert_eq!(
        pim.undo(&change, None).await,
        Response::PimChangeUndone {
            result: PimUndoResult::Ask {
                question: PimUndoQuestion::SendUpdate
            }
        }
    );
    let requests = || {
        pim.f
            .smtp_data()
            .iter()
            .filter(|m| {
                m.contains("METHOD:REQUEST")
                    && m.contains("SUMMARY:Review planning")
                    && m.contains(MULTI_DAV_OTHER_EMAIL)
            })
            .count()
    };
    let before = requests();
    let (_, mailed) = pim.undone(&change, Some(true)).await;
    assert!(mailed);
    let event = pim.event(id.as_str()).await.unwrap();
    let emails: Vec<&str> = event
        .fields
        .attendees
        .iter()
        .map(|a| a.email.as_str())
        .collect();
    assert_eq!(emails, [MULTI_DAV_OTHER_EMAIL]);
    eventually("the cancellation and the update are sent", || async {
        pim.mailed("CANCEL", "Review planning", added) && requests() > before
    })
    .await;

    pim.stop().await;
}

/// A remote session records its changes as its own (ADR 0259): it undoes
/// them, but not the local user's, which the user still can.
#[tokio::test]
async fn a_remote_session_undoes_only_its_own_changes() {
    let pim = Pim::start().await;
    let service = &pim.f.service;
    let ctx = common::remote_session(
        service,
        "tablet",
        nail_api::remote::RemoteAccessPreset::NoSend.grant(),
    )
    .await;
    let create = |name: &str| Request::CreateContact {
        address_book_id: pim.book.as_str().into(),
        fields: Box::new(ContactFields::named(name)),
    };
    let undo = |change: &PimChangeId| Request::UndoPimChange {
        change_id: change.clone(),
        send_update: None,
    };

    // The user's change: the session is told it does not exist.
    let users = change_of(&ok(service, create("Ada User")).await);
    let refused_for_session = service.handle_remote(&ctx, undo(&users)).await;
    assert_eq!(
        refusal(&refused_for_session),
        refused(PimUndoIssue::Expired)
    );

    // The session's own change: it undoes it.
    let saved = service.handle_remote(&ctx, create("Ada Session")).await;
    let Response::ContactSaved { contact, .. } = &saved else {
        panic!("{saved:?}")
    };
    let theirs = change_of(&saved);
    assert!(matches!(
        service.handle_remote(&ctx, undo(&theirs)).await,
        Response::PimChangeUndone {
            result: PimUndoResult::Undone { .. }
        }
    ));
    assert!(pim.contact(contact.id.as_str()).await.is_none());

    // The user undoes their own change.
    pim.undone(&users, None).await;

    pim.stop().await;
}
