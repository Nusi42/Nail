//! MCP calendar, contact and task access against the real core
//! (`demo-multi`: the mock CalDAV / CardDAV server, the mock IMAP inbox
//! and SMTP server), through a real MCP client: the resources and read
//! tools, every PIM write tool, the ids a write returns staying valid
//! after the item is written back to the server, reads right after a
//! write, idempotency keys, grants and confirmations; the user's undo of
//! an agent's writes from the activity log (R9).

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
mod pim_fixture;
use common::itip::{deliver, invitation};
use common::mcp::{
    call_tool as call, confirmed_call, grant, grant_all, mcp_client, read_json, read_refused,
};
use common::{eventually, messages_in, ok, until_some};
use pim_fixture::{Pim, dav_object, dav_objects};

use chrono::Duration;
use nail_api::agents::{ActionActor, ActionKind, ActionPolicyMode};
use nail_api::mcp::McpScope;
use nail_api::pim::TaskStatus;
use nail_api::pim::calendar::{CalendarEvent, ParticipationStatus};
use nail_api::undo::{ChangeUndo, PimUndoQuestion, PimUndoResult, UndoHandle};
use nail_api::{FolderRole, PimChangeId, Request, Response};
use nail_core::demo::{MULTI_DAV_OTHER_EMAIL, MULTI_WORK_EMAIL, MULTI_WORK_ID};
use serde_json::{Value, json};

/// The one id a write created.
fn created(result: &Value) -> String {
    assert_eq!(result["status"], "done", "{result}");
    let created = result["created"].as_array().unwrap();
    assert_eq!(created.len(), 1, "{result}");
    created[0].as_str().unwrap().to_owned()
}

/// The titles of the occurrences in a `list_events` answer, by start.
fn titles(events: &Value) -> Vec<(String, String)> {
    events["instances"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["start_utc"].as_str().unwrap().to_owned(),
                i["title"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[tokio::test]
async fn resources_show_the_dav_calendars_events_contacts_and_tasks() {
    let pim = Pim::start().await;
    let reader = pim.client("Reader", &[McpScope::Read]).await;

    // Calendars: the CalDAV ones, the local ones and the read-only feed.
    let calendars = read_json(&reader, "nail://calendars").await;
    let calendars = calendars["calendars"].as_array().unwrap();
    let names: Vec<(&str, bool)> = calendars
        .iter()
        .map(|c| {
            (
                c["settings"]["name"].as_str().unwrap(),
                c["read_only"].as_bool().unwrap(),
            )
        })
        .collect();
    for expected in [
        ("Personal", false),
        ("Tasks", false),
        ("Holidays", true),
        ("My calendar", false),
    ] {
        assert!(names.contains(&expected), "{expected:?} in {names:?}");
    }

    // A calendar's events: by default the next 30 days, the weekly series
    // expanded, the series and their iCalendar text once.
    let uri = format!("nail://calendars/{}/events", pim.personal);
    let events = read_json(&reader, &uri).await;
    let listed = titles(&events);
    let syncs = listed.iter().filter(|(_, t)| t == "Team sync").count();
    assert!((4..=5).contains(&syncs), "weekly in 30 days: {listed:?}");
    assert!(listed.iter().any(|(_, t)| t == "Quarterly review"));
    assert!(listed.iter().any(|(_, t)| t == "Project kickoff"));
    let series = events["events"].as_array().unwrap();
    assert_eq!(series.len(), 3, "each series once: {series:?}");
    let ical = events["icalendar"].as_str().unwrap();
    assert_eq!(ical.matches("UID:team-sync@nail.example").count(), 1);
    assert!(ical.contains("RRULE:FREQ=WEEKLY;COUNT=12"), "{ical}");

    // `from` / `to` narrow it: tomorrow holds only the review.
    let uri = format!(
        "nail://calendars/{}/events?from={}&to={}",
        pim.personal,
        pim.at(1, 0),
        pim.at(2, 0)
    );
    let tomorrow = read_json(&reader, &uri).await;
    assert_eq!(
        titles(&tomorrow),
        [(pim.at(1, 14), "Quarterly review".to_owned())]
    );
    // All 12 occurrences of the series within a long range.
    let uri = format!(
        "nail://calendars/{}/events?from={}&to={}",
        pim.personal,
        pim.at(0, 0),
        pim.at(120, 0)
    );
    let long = read_json(&reader, &uri).await;
    let syncs: Vec<_> = titles(&long)
        .into_iter()
        .filter(|(_, t)| t == "Team sync")
        .collect();
    assert_eq!(syncs.len(), 12, "{syncs:?}");
    assert_eq!(syncs[1].0, pim.at(7, 9));

    // Contacts and one contact with its vCard.
    let contacts = read_json(&reader, "nail://contacts").await;
    let grace = contacts["contacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["display_name"] == "Grace Hopper")
        .unwrap()
        .clone();
    assert_eq!(grace["address_book_id"], pim.book.as_str());
    let uri = format!("nail://contacts/{}", grace["id"].as_str().unwrap());
    let one = read_json(&reader, &uri).await;
    assert_eq!(one["contact"]["fields"]["display_name"], "Grace Hopper");
    let vcard = one["vcard"].as_str().unwrap();
    assert!(vcard.contains("FN:Grace Hopper"), "{vcard}");
    assert!(vcard.contains("grace@navy.example"), "{vcard}");

    // Tasks: the task lists (no tasks yet).
    let tasks = read_json(&reader, "nail://tasks").await;
    let lists: Vec<&str> = tasks["lists"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["id"].as_str().unwrap())
        .collect();
    assert!(lists.contains(&pim.tasks.as_str()), "{lists:?}");
    assert_eq!(tasks["tasks"], json!([]));

    drop(reader.cancel().await);
    pim.stop().await;
}

#[tokio::test]
async fn read_tools_list_events_free_time_contacts_and_tasks() {
    let pim = Pim::start().await;
    let reader = pim.client("Reader", &[McpScope::Read]).await;

    let events = call(
        &reader,
        "list_events",
        json!({"from": pim.at(0, 0), "to": pim.at(3, 0), "calendar_ids": [pim.personal]}),
    )
    .await;
    assert_eq!(
        titles(&events),
        [
            (pim.at(0, 9), "Team sync".to_owned()),
            (pim.at(1, 14), "Quarterly review".to_owned()),
            (pim.at(2, 15), "Project kickoff".to_owned()),
        ]
    );
    // Without calendar ids: every visible calendar (the feed's all-day
    // holiday too).
    let all = call(
        &reader,
        "list_events",
        json!({"from": pim.at(2, 0), "to": pim.at(3, 0)}),
    )
    .await;
    let names: Vec<String> = titles(&all).into_iter().map(|(_, t)| t).collect();
    assert!(names.contains(&"Founders' Day".to_owned()), "{names:?}");
    assert!(names.contains(&"Project kickoff".to_owned()), "{names:?}");

    // Free time tomorrow around the review (14:00–15:00 UTC).
    let free = |extra: Value| {
        let mut args = json!({
            "from": pim.at(1, 0), "to": pim.at(2, 0), "duration_minutes": 60,
            "calendar_ids": [pim.personal], "tz": "UTC",
        });
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        args
    };
    let slots = |result: &Value| -> Vec<(String, String)> {
        result["slots"]
            .as_array()
            .unwrap_or_else(|| panic!("{result}"))
            .iter()
            .map(|s| {
                (
                    s["start"].as_str().unwrap().to_owned(),
                    s["end"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    };
    let any = call(&reader, "find_free_time", free(json!({}))).await;
    assert_eq!(
        slots(&any),
        [(pim.at(1, 0), pim.at(1, 14)), (pim.at(1, 15), pim.at(2, 0))]
    );
    let day = call(
        &reader,
        "find_free_time",
        free(json!({"day_start": "09:00", "day_end": "17:00"})),
    )
    .await;
    assert_eq!(
        slots(&day),
        [
            (pim.at(1, 9), pim.at(1, 14)),
            (pim.at(1, 15), pim.at(1, 17))
        ]
    );
    // The working hours of the preferences (every day 10–16 here), and
    // `day_start` over them.
    let Response::CalendarPreferences { mut preferences } =
        ok(&pim.f.service, Request::GetCalendarPreferences).await
    else {
        panic!("preferences expected")
    };
    preferences.work_hours.start_minute = 10 * 60;
    preferences.work_hours.end_minute = 16 * 60;
    preferences.work_days = nail_api::triage::Weekday::ALL.to_vec();
    ok(
        &pim.f.service,
        Request::SetCalendarPreferences { preferences },
    )
    .await;
    let working = call(
        &reader,
        "find_free_time",
        free(json!({"working_hours": true})),
    )
    .await;
    assert_eq!(
        slots(&working),
        [
            (pim.at(1, 10), pim.at(1, 14)),
            (pim.at(1, 15), pim.at(1, 16))
        ]
    );
    let later = call(
        &reader,
        "find_free_time",
        free(json!({"working_hours": true, "day_start": "11:00"})),
    )
    .await;
    assert_eq!(
        slots(&later),
        [
            (pim.at(1, 11), pim.at(1, 14)),
            (pim.at(1, 15), pim.at(1, 16))
        ]
    );

    let found = call(&reader, "search_contacts", json!({"query": "babbage"})).await;
    let matches = found["matches"].as_array().unwrap();
    assert_eq!(matches.len(), 1, "{found}");
    assert_eq!(matches[0]["contact"]["email"], "charles@engine.example");
    let none = call(&reader, "search_contacts", json!({"query": "nobody"})).await;
    assert_eq!(none["matches"], json!([]));

    let tasks = call(&reader, "list_tasks", json!({})).await;
    assert_eq!(tasks["tasks"], json!([]), "{tasks}");

    drop(reader.cancel().await);
    pim.stop().await;
}

#[tokio::test]
async fn created_events_keep_their_id_after_the_caldav_upload() {
    let pim = Pim::start().await;
    let agent = pim
        .client("Agent", &[McpScope::Read, McpScope::Calendar])
        .await;
    let args = json!({
        "calendar_id": pim.personal, "title": "Design review",
        "start": pim.at(3, 11), "end": pim.at(3, 12), "location": "Room 2",
        "idempotency_key": "design-review-1",
    });
    let result = call(&agent, "create_event", args.clone()).await;
    let id = created(&result);
    assert!(!result["op_ids"].as_array().unwrap().is_empty(), "{result}");

    // A read right after shows it, under the returned id.
    let listed = pim.day(&agent, 3).await;
    let instance = listed["instances"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["title"] == "Design review")
        .unwrap_or_else(|| panic!("{listed}"))
        .clone();
    assert_eq!(instance["event_id"], id.as_str());
    assert_eq!(instance["location"], "Room 2");

    // Written back to the server; the id stays.
    let object = pim
        .written_back("personal", "SUMMARY:Design review", || async {
            pim.event(&id).await.map(|e| e.sync)
        })
        .await;
    assert!(object.contains("LOCATION:Room 2"), "{object}");
    pim.sync_again().await;
    let event = pim.event(&id).await.expect("the id after the upload");
    assert_eq!(event.fields.title, "Design review");
    assert_eq!(
        pim.event_titled("Design review").await.unwrap().id.as_str(),
        id
    );

    // The same key repeats the result; nothing is created twice.
    let again = call(&agent, "create_event", args).await;
    assert_eq!(again, result);
    assert_eq!(
        dav_objects(&pim.f, "personal")
            .iter()
            .filter(|o| o.contains("SUMMARY:Design review"))
            .count(),
        1
    );

    // The id works in the next call, after the upload.
    let moved = call(
        &agent,
        "update_event",
        json!({"event_id": id, "start": pim.at(3, 13), "end": pim.at(3, 14), "location": ""}),
    )
    .await;
    assert_eq!(moved["status"], "done", "{moved}");
    let event = pim.event(&id).await.unwrap();
    assert_eq!(event.fields.location, None);
    let listed = pim.day(&agent, 3).await;
    assert!(
        titles(&listed).contains(&(pim.at(3, 13), "Design review".to_owned())),
        "{listed}"
    );
    eventually("the moved event on the server", || async {
        dav_objects(&pim.f, "personal")
            .iter()
            .any(|o| o.contains("SUMMARY:Design review") && !o.contains("LOCATION"))
    })
    .await;
    let object = dav_object(&pim.f, "personal", "SUMMARY:Design review");
    assert!(
        object.contains(&format!(
            "DTSTART:{}",
            (pim.today + Duration::days(3)).format("%Y%m%dT130000Z")
        )),
        "{object}"
    );

    drop(agent.cancel().await);
    pim.stop().await;
}

#[tokio::test]
async fn update_event_changes_one_occurrence_the_following_ones_or_the_series() {
    let pim = Pim::start().await;
    let agent = pim
        .client("Agent", &[McpScope::Read, McpScope::Calendar])
        .await;
    let series = pim.event_titled("Team sync").await.unwrap();
    let id = series.id.as_str().to_owned();
    let weeks = |result: &Value| -> Vec<String> {
        titles(result)
            .into_iter()
            .filter(|(_, t)| t.starts_with("Team sync"))
            .map(|(start, title)| format!("{start} {title}"))
            .collect()
    };
    let list = || async {
        call(
            &agent,
            "list_events",
            json!({"from": pim.at(0, 0), "to": pim.at(35, 0), "calendar_ids": [pim.personal]}),
        )
        .await
    };

    // One occurrence: next week's moves an hour and gets its own title.
    let one = call(
        &agent,
        "update_event",
        json!({"event_id": id, "scope": "this", "occurrence": pim.at(7, 9),
               "title": "Team sync (moved)", "start": pim.at(7, 10), "end": pim.at(7, 11)}),
    )
    .await;
    assert_eq!(one["status"], "done", "{one}");
    assert_eq!(
        weeks(&list().await),
        [
            format!("{} Team sync", pim.at(0, 9)),
            format!("{} Team sync (moved)", pim.at(7, 10)),
            format!("{} Team sync", pim.at(14, 9)),
            format!("{} Team sync", pim.at(21, 9)),
            format!("{} Team sync", pim.at(28, 9)),
        ]
    );
    // Only the title of the week after: it keeps its own time.
    let titled = call(
        &agent,
        "update_event",
        json!({"event_id": id, "scope": "this", "occurrence": pim.at(14, 9),
               "title": "Team sync (demo)"}),
    )
    .await;
    assert_eq!(titled["status"], "done", "{titled}");
    assert!(titled.get("created").is_none(), "{titled}");
    assert_eq!(
        weeks(&list().await)[2],
        format!("{} Team sync (demo)", pim.at(14, 9))
    );
    // An occurrence needs its original start.
    let missing = call(
        &agent,
        "update_event",
        json!({"event_id": id, "scope": "this", "title": "x"}),
    )
    .await;
    assert_eq!(missing["error"], "invalid_request", "{missing}");

    // The whole series: a new location everywhere, the override kept.
    let all = call(
        &agent,
        "update_event",
        json!({"event_id": id, "scope": "all", "location": "Room 3"}),
    )
    .await;
    assert_eq!(all["status"], "done", "{all}");
    let event = pim.event(&id).await.unwrap();
    assert_eq!(event.fields.location.as_deref(), Some("Room 3"));
    assert_eq!(event.overrides.len(), 2, "{:?}", event.overrides);

    // From the fourth week on: a new series with a new title.
    let following = call(
        &agent,
        "update_event",
        json!({"event_id": id, "scope": "this-and-following", "occurrence": pim.at(21, 9),
               "title": "Team sync (new)"}),
    )
    .await;
    assert_eq!(following["status"], "done", "{following}");
    let listed = list().await;
    assert_eq!(
        weeks(&listed),
        [
            format!("{} Team sync", pim.at(0, 9)),
            format!("{} Team sync (moved)", pim.at(7, 10)),
            format!("{} Team sync (demo)", pim.at(14, 9)),
            format!("{} Team sync (new)", pim.at(21, 9)),
            format!("{} Team sync (new)", pim.at(28, 9)),
        ]
    );
    // The split-off series is the one the result names.
    let split = created(&following);
    let new_series = pim.event(&split).await.expect("the new series");
    assert_eq!(new_series.fields.title, "Team sync (new)");
    assert!(new_series.is_recurring());
    assert_eq!(pim.event(&id).await.unwrap().id.as_str(), id);

    // The server has both series, the first with its override.
    eventually("both series on the server", || async {
        let objects = dav_objects(&pim.f, "personal");
        objects
            .iter()
            .any(|o| o.contains("SUMMARY:Team sync (new)") && o.contains("RRULE"))
            && objects
                .iter()
                .any(|o| o.contains("RECURRENCE-ID") && o.contains("SUMMARY:Team sync (moved)"))
    })
    .await;
    pim.sync_again().await;
    assert!(
        pim.event(&id).await.is_some(),
        "the first id after the sync"
    );
    assert!(
        pim.event(&split).await.is_some(),
        "the new id after the sync"
    );

    drop(agent.cancel().await);
    pim.stop().await;
}

#[tokio::test]
async fn events_from_a_sentence_are_created_or_only_previewed() {
    let pim = Pim::start().await;
    let agent = pim
        .client("Agent", &[McpScope::Read, McpScope::Calendar])
        .await;
    let day = (pim.today + Duration::days(4)).format("%Y-%m-%d");
    let text = format!("Lunch with Bob {day} 12:30 at Corner cafe");

    let preview = call(
        &agent,
        "create_event_from_text",
        json!({"text": text, "calendar_id": pim.personal, "tz": "UTC", "dry_run": true}),
    )
    .await;
    assert_eq!(preview["dry_run"], true, "{preview}");
    assert!(pim.event_titled("Lunch with Bob").await.is_none());

    let result = call(
        &agent,
        "create_event_from_text",
        json!({"text": text, "calendar_id": pim.personal, "tz": "UTC"}),
    )
    .await;
    let id = created(&result);
    let event = pim.event(&id).await.unwrap();
    assert_eq!(event.fields.title, "Lunch with Bob");
    assert_eq!(event.fields.location.as_deref(), Some("Corner cafe"));
    let object = pim
        .written_back("personal", "SUMMARY:Lunch with Bob", || async {
            pim.event(&id).await.map(|e| e.sync)
        })
        .await;
    assert!(
        object.contains(&format!(
            "DTSTART:{}",
            (pim.today + Duration::days(4)).format("%Y%m%dT123000Z")
        )),
        "{object}"
    );
    assert!(pim.event(&id).await.is_some());

    let vague = call(
        &agent,
        "create_event_from_text",
        json!({"text": "Lunch with Bob", "calendar_id": pim.personal}),
    )
    .await;
    assert_eq!(vague["error"], "invalid_request", "{vague}");

    drop(agent.cancel().await);
    pim.stop().await;
}

#[tokio::test]
async fn invitations_go_out_only_after_the_user_approves() {
    let pim = Pim::start().await;
    let agent = pim
        .client(
            "Agent",
            &[McpScope::Read, McpScope::Calendar, McpScope::Send],
        )
        .await;
    let meeting = |title: &str, invite: bool| {
        json!({
            "calendar_id": pim.personal, "title": title,
            "start": pim.at(5, 9), "end": pim.at(5, 10),
            "attendees": [format!("Bob <{MULTI_DAV_OTHER_EMAIL}>")],
            "send_invitations": invite,
        })
    };

    // Attendees without invitations: created at once, nothing mailed.
    let quiet = call(&agent, "create_event", meeting("Quiet planning", false)).await;
    let quiet_id = created(&quiet);
    let event = pim.event(&quiet_id).await.unwrap();
    assert_eq!(event.fields.attendees[0].email, MULTI_DAV_OTHER_EMAIL);

    // With invitations: the user is asked; denied, nothing happens.
    let (denied, confirmation) = confirmed_call(
        &pim.f.service,
        &agent,
        "create_event",
        meeting("Denied planning", true),
        false,
    )
    .await;
    assert_eq!(confirmation.kind, ActionKind::Invite);
    assert_eq!(denied["status"], "denied", "{denied}");
    assert!(pim.event_titled("Denied planning").await.is_none());

    // Approved: created, and the invitation reaches the SMTP server.
    let (approved, confirmation) = confirmed_call(
        &pim.f.service,
        &agent,
        "create_event",
        meeting("Team planning", true),
        true,
    )
    .await;
    let id = created(&approved);
    assert_eq!(approved["confirmation_id"], confirmation.id.as_str());
    let event = pim.event(&id).await.unwrap();
    assert_eq!(
        event.fields.organizer.as_ref().unwrap().email,
        MULTI_WORK_EMAIL
    );
    eventually("the invitation is sent", || async {
        pim.f.smtp_data().iter().any(|m| {
            m.contains("METHOD:REQUEST")
                && m.contains("SUMMARY:Team planning")
                && m.contains(MULTI_DAV_OTHER_EMAIL)
        })
    })
    .await;
    assert!(
        !pim.f
            .smtp_data()
            .iter()
            .any(|m| m.contains("Quiet planning") || m.contains("Denied planning"))
    );
    pim.written_back("personal", "SUMMARY:Team planning", || async {
        pim.event(&id).await.map(|e| e.sync)
    })
    .await;
    assert!(pim.event(&id).await.is_some());

    drop(agent.cancel().await);
    pim.stop().await;
}

#[tokio::test]
async fn invitations_in_the_inbox_are_answered() {
    let pim = Pim::start().await;
    let agent = mcp_client(
        &pim.f.service,
        &pim.running.url(),
        "Agent",
        grant_all(&[McpScope::Read, McpScope::Calendar, McpScope::Send]),
    )
    .await;
    // Invitations are added when they arrive after the first sync.
    eventually("the work inbox synced", || async {
        messages_in(&pim.f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .len()
            >= 15
    })
    .await;
    let start = (pim.today + Duration::days(6)).format("%Y%m%dT090000Z");
    let message = deliver(
        &pim.f,
        &invitation(
            "offsite@example.org",
            0,
            "Offsite",
            &start.to_string(),
            "20261001T080000Z",
        ),
        "Offsite",
    )
    .await;
    let event = until_some("the invitation in the calendar", || async {
        pim.event_titled("Offsite").await
    })
    .await;
    let my_status = |event: &CalendarEvent| {
        event
            .fields
            .attendees
            .iter()
            .find(|a| a.email == MULTI_WORK_EMAIL)
            .unwrap()
            .status
    };
    assert_eq!(my_status(&event), ParticipationStatus::NeedsAction);

    // Tentative from the message, without telling the organizer: no
    // confirmation, no mail.
    let quiet = call(
        &agent,
        "respond_to_invite",
        json!({"message_id": message.id, "response": "tentative", "send": false}),
    )
    .await;
    assert_eq!(quiet["status"], "done", "{quiet}");
    let event = pim.event(event.id.as_str()).await.unwrap();
    assert_eq!(my_status(&event), ParticipationStatus::Tentative);
    assert!(!pim.f.smtp_data().iter().any(|m| m.contains("METHOD:REPLY")));

    // Accept by the event, telling the organizer: asked, approved, the
    // reply goes out.
    let (accepted, confirmation) = confirmed_call(
        &pim.f.service,
        &agent,
        "respond_to_invite",
        json!({"event_id": event.id, "response": "accept", "comment": "Count me in"}),
        true,
    )
    .await;
    assert_eq!(confirmation.kind, ActionKind::Invite);
    assert_eq!(accepted["status"], "done", "{accepted}");
    let event = pim.event(event.id.as_str()).await.unwrap();
    assert_eq!(my_status(&event), ParticipationStatus::Accepted);
    eventually("the reply reaches the organizer", || async {
        pim.f.smtp_data().iter().any(|m| {
            m.contains("METHOD:REPLY")
                && m.contains("PARTSTAT=ACCEPTED")
                && m.contains("Count me in")
                && m.contains("grace@example.org")
        })
    })
    .await;
    let read = call(
        &agent,
        "list_events",
        json!({"from": pim.at(6, 0), "to": pim.at(7, 0)}),
    )
    .await;
    let series = read["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["fields"]["title"] == "Offsite")
        .unwrap_or_else(|| panic!("{read}"))
        .clone();
    let me = series["fields"]["attendees"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["email"] == MULTI_WORK_EMAIL)
        .unwrap()
        .clone();
    assert_eq!(me["status"], "accepted", "{me}");

    // A client without the work account cannot answer from its message.
    let other = mcp_client(
        &pim.f.service,
        &pim.running.url(),
        "Other",
        grant(&[McpScope::Read, McpScope::Calendar], &["home"]),
    )
    .await;
    let refused = call(
        &other,
        "respond_to_invite",
        json!({"message_id": message.id, "response": "decline", "send": false}),
    )
    .await;
    assert!(refused["error"].is_string(), "{refused}");
    assert_eq!(
        my_status(&pim.event(event.id.as_str()).await.unwrap()),
        ParticipationStatus::Accepted
    );

    drop(other.cancel().await);
    drop(agent.cancel().await);
    pim.stop().await;
}

#[tokio::test]
async fn contacts_are_created_and_changed_through_carddav() {
    let pim = Pim::start().await;
    let agent = pim.client("Agent", &[McpScope::Read, McpScope::Pim]).await;
    let args = json!({
        "address_book_id": pim.book, "full_name": "Ada Byron",
        "emails": ["ada.byron@example.net"], "organization": "Analytical Engines",
        "idempotency_key": "ada-byron",
    });
    let result = call(&agent, "upsert_contact", args.clone()).await;
    let id = created(&result);

    // Read right after, by the returned id and by a search.
    let uri = format!("nail://contacts/{id}");
    let read = read_json(&agent, &uri).await;
    assert_eq!(read["contact"]["fields"]["display_name"], "Ada Byron");
    assert!(read["vcard"].as_str().unwrap().contains("FN:Ada Byron"));
    let found = call(&agent, "search_contacts", json!({"query": "byron"})).await;
    assert_eq!(found["matches"][0]["contact"]["id"], id.as_str(), "{found}");

    // On the server; the id stays.
    let vcard = pim
        .written_back("contacts", "FN:Ada Byron", || async {
            pim.contact(&id).await.map(|c| c.sync)
        })
        .await;
    assert!(vcard.contains("ada.byron@example.net"), "{vcard}");
    assert!(vcard.contains("Analytical Engines"), "{vcard}");
    pim.sync_again().await;
    assert!(pim.contact(&id).await.is_some(), "the id after the upload");

    // The same key repeats the result.
    assert_eq!(call(&agent, "upsert_contact", args).await, result);
    assert_eq!(
        dav_objects(&pim.f, "contacts")
            .iter()
            .filter(|o| o.contains("FN:Ada Byron"))
            .count(),
        1
    );

    // Changing it by the id: read right after, then on the server.
    let changed = call(
        &agent,
        "upsert_contact",
        json!({"contact_id": id, "phones": ["+1 555 0100"], "title": "Countess"}),
    )
    .await;
    assert_eq!(changed["status"], "done", "{changed}");
    assert!(changed.get("created").is_none(), "{changed}");
    let read = read_json(&agent, &uri).await;
    assert_eq!(
        read["contact"]["fields"]["phones"][0]["value"],
        "+1 555 0100"
    );
    assert_eq!(read["contact"]["fields"]["title"], "Countess");
    eventually("the change on the server", || async {
        dav_objects(&pim.f, "contacts")
            .iter()
            .any(|o| o.contains("FN:Ada Byron") && o.contains("+1 555 0100"))
    })
    .await;
    let read = read_json(&agent, &uri).await;
    assert!(
        read["vcard"].as_str().unwrap().contains("+1 555 0100"),
        "{read}"
    );
    assert_eq!(read["contact"]["id"], id.as_str());

    // Nothing to change is refused.
    let nothing = call(
        &agent,
        "upsert_contact",
        json!({"contact_id": id, "title": "Countess"}),
    )
    .await;
    assert_eq!(nothing["error"], "invalid_request", "{nothing}");

    drop(agent.cancel().await);
    pim.stop().await;
}

#[tokio::test]
async fn tasks_are_created_changed_completed_and_remind() {
    let pim = Pim::start().await;
    let agent = pim.client("Agent", &[McpScope::Read, McpScope::Pim]).await;
    let due = pim.at(2, 17);
    let args = json!({
        "list_id": pim.tasks, "title": "File the report", "due": due,
        "notes": "Quarterly numbers", "priority": 1,
        "reminders": [{"minutes_before": 30}],
        "idempotency_key": "file-report",
    });
    let result = call(&agent, "upsert_task", args.clone()).await;
    let id = created(&result);

    let listed = call(&agent, "list_tasks", json!({})).await;
    let task = listed["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id.as_str())
        .unwrap_or_else(|| panic!("{listed}"))
        .clone();
    assert_eq!(task["fields"]["title"], "File the report");
    assert_eq!(task["fields"]["alarms"].as_array().unwrap().len(), 1);
    // Due filters.
    let soon = call(&agent, "list_tasks", json!({"due_before": pim.at(3, 0)})).await;
    assert_eq!(soon["tasks"].as_array().unwrap().len(), 1, "{soon}");
    let early = call(&agent, "list_tasks", json!({"due_before": pim.at(1, 0)})).await;
    assert_eq!(early["tasks"], json!([]), "{early}");
    let range = call(
        &agent,
        "list_tasks",
        json!({"due_after": pim.at(2, 0), "due_before": pim.at(3, 0)}),
    )
    .await;
    assert_eq!(range["tasks"].as_array().unwrap().len(), 1, "{range}");

    let todo = pim
        .written_back("tasks", "SUMMARY:File the report", || async {
            pim.task(&id).await.map(|t| t.sync)
        })
        .await;
    assert!(todo.contains("BEGIN:VALARM"), "{todo}");
    assert!(todo.contains("PRIORITY:1"), "{todo}");
    pim.sync_again().await;
    assert!(pim.task(&id).await.is_some(), "the id after the upload");
    assert_eq!(call(&agent, "upsert_task", args).await, result);

    // Changed by the id: a new title, no reminders.
    let changed = call(
        &agent,
        "upsert_task",
        json!({"task_id": id, "title": "File the Q4 report", "reminders": []}),
    )
    .await;
    assert_eq!(changed["status"], "done", "{changed}");
    let task = pim.task(&id).await.unwrap();
    assert_eq!(task.fields.title, "File the Q4 report");
    assert_eq!(task.fields.alarms, []);

    // Completed: gone from the open tasks, listed with the completed ones,
    // completed on the server.
    let done = call(
        &agent,
        "upsert_task",
        json!({"task_id": id, "completed": true}),
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    assert_eq!(
        pim.task(&id).await.unwrap().fields.status,
        TaskStatus::Completed
    );
    let open = call(&agent, "list_tasks", json!({})).await;
    assert_eq!(open["tasks"], json!([]), "{open}");
    let all = call(&agent, "list_tasks", json!({"include_completed": true})).await;
    assert_eq!(all["tasks"][0]["id"], id.as_str(), "{all}");
    eventually("completed on the server", || async {
        dav_objects(&pim.f, "tasks").iter().any(|o| {
            o.contains("SUMMARY:File the Q4 report")
                && o.contains("STATUS:COMPLETED")
                && !o.contains("VALARM")
        })
    })
    .await;
    pim.sync_again().await;
    let task = pim.task(&id).await.expect("the id after the second upload");
    assert_eq!(task.fields.status, TaskStatus::Completed);

    // A reminder before the due time needs a due time.
    let refused = call(
        &agent,
        "upsert_task",
        json!({"list_id": pim.tasks, "title": "Someday", "reminders": [{"minutes_before": 5}]}),
    )
    .await;
    assert_eq!(refused["error"], "invalid_request", "{refused}");

    drop(agent.cancel().await);
    pim.stop().await;
}

#[tokio::test]
async fn grants_scopes_and_read_only_calendars_hold() {
    let pim = Pim::start().await;
    let holidays = {
        let Response::Calendars { calendars } =
            ok(&pim.f.service, Request::ListCalendars { source_id: None }).await
        else {
            panic!("calendars expected")
        };
        calendars
            .into_iter()
            .find(|c| c.read_only)
            .unwrap()
            .id
            .as_str()
            .to_owned()
    };
    let grace = pim.contact_named("Grace Hopper").await.unwrap();
    let review = pim.event_titled("Quarterly review").await.unwrap();

    // A grant for the work mail account does not reach standalone DAV
    // servers or local calendars (ADR 0058).
    let narrow = mcp_client(
        &pim.f.service,
        &pim.running.url(),
        "Narrow",
        grant(
            &[McpScope::Read, McpScope::Calendar, McpScope::Pim],
            &[MULTI_WORK_ID],
        ),
    )
    .await;
    let calendars = read_json(&narrow, "nail://calendars").await;
    assert_eq!(calendars["calendars"], json!([]));
    let contacts = read_json(&narrow, "nail://contacts").await;
    assert_eq!(contacts["contacts"], json!([]));
    let found = call(&narrow, "search_contacts", json!({"query": "grace"})).await;
    assert_eq!(found["matches"], json!([]), "{found}");
    let events = call(
        &narrow,
        "list_events",
        json!({"calendar_ids": [pim.personal]}),
    )
    .await;
    assert_eq!(events["error"], "not_found", "{events}");
    for (tool, args) in [
        (
            "create_event",
            json!({"calendar_id": pim.personal, "title": "x", "start": pim.at(3, 9), "end": pim.at(3, 10)}),
        ),
        (
            "update_event",
            json!({"event_id": review.id, "title": "Hijacked"}),
        ),
        (
            "upsert_contact",
            json!({"contact_id": grace.id, "title": "Admiral"}),
        ),
        ("upsert_task", json!({"list_id": pim.tasks, "title": "x"})),
    ] {
        let refused = call(&narrow, tool, args).await;
        assert_eq!(refused["error"], "not_found", "{tool}: {refused}");
    }
    let refused = read_refused(&narrow, &format!("nail://contacts/{}", grace.id)).await;
    assert!(refused.contains("not found"), "{refused}");

    // Scopes: reading alone writes nothing; calendar does not reach
    // contacts and tasks; invitations need send.
    let reader = pim.client("Reader", &[McpScope::Read]).await;
    let refused = call(
        &reader,
        "create_event",
        json!({"calendar_id": pim.personal, "title": "x", "start": pim.at(3, 9), "end": pim.at(3, 10)}),
    )
    .await;
    assert_eq!(refused["error"], "denied", "{refused}");
    let calendar = pim
        .client("Calendar", &[McpScope::Read, McpScope::Calendar])
        .await;
    for (tool, args) in [
        ("upsert_contact", json!({"full_name": "x"})),
        ("upsert_task", json!({"title": "x"})),
        (
            "create_event",
            json!({"calendar_id": pim.personal, "title": "x", "start": pim.at(3, 9),
                   "end": pim.at(3, 10), "attendees": ["bob@example.org"], "send_invitations": true}),
        ),
        (
            "respond_to_invite",
            json!({"event_id": review.id, "response": "accept", "send": true}),
        ),
    ] {
        let refused = call(&calendar, tool, args).await;
        assert_eq!(refused["error"], "denied", "{tool}: {refused}");
    }
    // A read-only calendar refuses writes.
    let refused = call(
        &calendar,
        "create_event",
        json!({"calendar_id": holidays, "title": "x", "start": pim.at(3, 9), "end": pim.at(3, 10)}),
    )
    .await;
    assert_eq!(refused["error"], "forbidden", "{refused}");
    // Nothing of it reached the core or the server.
    assert_eq!(
        pim.event(review.id.as_str()).await.unwrap().fields.title,
        "Quarterly review"
    );
    assert_eq!(
        pim.contact(grace.id.as_str()).await.unwrap().fields.title,
        None
    );
    assert!(
        !dav_objects(&pim.f, "personal")
            .iter()
            .any(|o| o.contains("SUMMARY:x\r"))
    );

    for client in [narrow, reader, calendar] {
        drop(client.cancel().await);
    }
    pim.stop().await;
}

#[tokio::test]
async fn pim_writes_under_the_ask_policy_wait_for_the_user() {
    let pim = Pim::start().await;
    let agent = pim
        .client(
            "Agent",
            &[McpScope::Read, McpScope::Calendar, McpScope::Pim],
        )
        .await;
    let Response::McpClients { clients } = ok(&pim.f.service, Request::ListMcpClients).await else {
        panic!("clients expected")
    };
    let client = clients.into_iter().find(|c| c.name == "Agent").unwrap();
    let actor = ActionActor::mcp_client(client.id);
    for kind in [ActionKind::Contact, ActionKind::Calendar] {
        ok(
            &pim.f.service,
            Request::SetActionPolicy {
                actor: actor.clone(),
                kind,
                mode: Some(ActionPolicyMode::Ask),
            },
        )
        .await;
    }

    // Denied: nothing is created, the result says so.
    let contact = |name: &str| json!({"address_book_id": pim.book, "full_name": name});
    let (denied, confirmation) = confirmed_call(
        &pim.f.service,
        &agent,
        "upsert_contact",
        contact("Denied Person"),
        false,
    )
    .await;
    assert_eq!(confirmation.kind, ActionKind::Contact);
    assert_eq!(denied["status"], "denied", "{denied}");
    assert!(pim.contact_named("Denied Person").await.is_none());

    // Approved: created; the id works and the server gets it.
    let (approved, confirmation) = confirmed_call(
        &pim.f.service,
        &agent,
        "upsert_contact",
        contact("Approved Person"),
        true,
    )
    .await;
    let id = created(&approved);
    assert_eq!(approved["confirmation_id"], confirmation.id.as_str());
    pim.written_back("contacts", "FN:Approved Person", || async {
        pim.contact(&id).await.map(|c| c.sync)
    })
    .await;

    // An event change asks too; approved, it is read right after.
    let review = pim.event_titled("Quarterly review").await.unwrap();
    let (updated, confirmation) = confirmed_call(
        &pim.f.service,
        &agent,
        "update_event",
        json!({"event_id": review.id, "title": "Quarterly review (Q4)"}),
        true,
    )
    .await;
    assert_eq!(confirmation.kind, ActionKind::Calendar);
    assert_eq!(updated["status"], "done", "{updated}");
    let listed = pim.day(&agent, 1).await;
    assert_eq!(
        titles(&listed),
        [(pim.at(1, 14), "Quarterly review (Q4)".to_owned())]
    );

    drop(agent.cancel().await);
    pim.stop().await;
}

/// What the activity log shows about the undo of the newest `tool` call.
async fn audit_undo(pim: &Pim, tool: &str) -> ChangeUndo {
    let Response::McpAudit { entries } = ok(
        &pim.f.service,
        Request::ListMcpAudit {
            client_id: None,
            plugin_id: None,
            before: None,
            limit: 50,
        },
    )
    .await
    else {
        panic!("no audit")
    };
    let entry = entries
        .into_iter()
        .find(|e| e.name == tool)
        .unwrap_or_else(|| panic!("no {tool} call audited"));
    entry
        .undo
        .unwrap_or_else(|| panic!("{tool}: no undo audited"))
}

/// The change the newest `tool` call recorded, undoable now.
async fn audited_change(pim: &Pim, tool: &str) -> PimChangeId {
    match audit_undo(pim, tool).await {
        ChangeUndo::Undoable {
            handle: UndoHandle::Pim { change_id },
            ..
        } => change_id,
        other => panic!("{tool}: {other:?}"),
    }
}

#[tokio::test]
async fn agent_calendar_contact_and_task_writes_are_undone_by_the_user() {
    let pim = Pim::start().await;
    let agent = pim
        .client(
            "Agent",
            &[
                McpScope::Read,
                McpScope::Calendar,
                McpScope::Pim,
                McpScope::Send,
            ],
        )
        .await;

    // A created event: the agent's result is as before, the activity log
    // names the change and the user undoes it.
    let result = call(
        &agent,
        "create_event",
        json!({"calendar_id": pim.personal, "title": "Agent review",
               "start": pim.at(3, 11), "end": pim.at(3, 12)}),
    )
    .await;
    let id = created(&result);
    assert!(result.get("undo").is_none(), "{result}");
    let change = audited_change(&pim, "create_event").await;
    // Recorded as the agent's change, not the local user's.
    let record = nail_store::pim::changes::parse_pim_change_id(change.as_str())
        .and_then(|n| pim.f.service.store().pim_change(n).unwrap())
        .expect("the recorded change");
    assert!(record.actor.starts_with("mcp:"), "{}", record.actor);
    pim.undone(&change, None).await;
    assert!(pim.event(&id).await.is_none());
    assert_eq!(
        audit_undo(&pim, "create_event").await,
        ChangeUndo::Done {
            handle: UndoHandle::Pim { change_id: change }
        }
    );

    // One occurrence the agent changed.
    pim.advance(3);
    let series = pim.event_titled("Team sync").await.unwrap();
    let one = call(
        &agent,
        "update_event",
        json!({"event_id": series.id, "scope": "this", "occurrence": pim.at(7, 9),
               "title": "Team sync (agent)"}),
    )
    .await;
    assert_eq!(one["status"], "done", "{one}");
    pim.undone(&audited_change(&pim, "update_event").await, None)
        .await;
    assert_eq!(
        pim.event(series.id.as_str()).await.unwrap().overrides,
        series.overrides
    );

    // A contact the agent created.
    pim.advance(3);
    let contact = created(
        &call(
            &agent,
            "upsert_contact",
            json!({"address_book_id": pim.book, "full_name": "Agent Contact"}),
        )
        .await,
    );
    pim.undone(&audited_change(&pim, "upsert_contact").await, None)
        .await;
    assert!(pim.contact(&contact).await.is_none());

    // A task changed and completed in one call is one change.
    pim.advance(3);
    let task = created(
        &call(
            &agent,
            "upsert_task",
            json!({"list_id": pim.tasks, "title": "Agent task"}),
        )
        .await,
    );
    pim.advance(3);
    let done = call(
        &agent,
        "upsert_task",
        json!({"task_id": task, "title": "Agent task v2", "completed": true}),
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    pim.undone(&audited_change(&pim, "upsert_task").await, None)
        .await;
    let back = pim.task(&task).await.unwrap();
    assert_eq!(back.fields.title, "Agent task");
    assert_eq!(back.fields.status, TaskStatus::NeedsAction);

    // A meeting whose invitations went out: the user is asked first.
    pim.advance(3);
    let (approved, _) = confirmed_call(
        &pim.f.service,
        &agent,
        "create_event",
        json!({"calendar_id": pim.personal, "title": "Agent planning",
               "start": pim.at(5, 9), "end": pim.at(5, 10),
               "attendees": [MULTI_DAV_OTHER_EMAIL], "send_invitations": true}),
        true,
    )
    .await;
    let meeting = created(&approved);
    let change = audited_change(&pim, "create_event").await;
    assert_eq!(
        pim.undo(&change, None).await,
        Response::PimChangeUndone {
            result: PimUndoResult::Ask {
                question: PimUndoQuestion::SendCancellation
            }
        }
    );
    let (_, mailed) = pim.undone(&change, Some(true)).await;
    assert!(mailed);
    assert!(pim.event(&meeting).await.is_none());
    eventually("the cancellation is sent", || async {
        pim.f.smtp_data().iter().any(|m| {
            m.contains("METHOD:CANCEL")
                && m.contains("SUMMARY:Agent planning")
                && m.contains(MULTI_DAV_OTHER_EMAIL)
        })
    })
    .await;

    drop(agent.cancel().await);
    pim.stop().await;
}

#[tokio::test]
async fn each_agent_call_is_undone_on_its_own_however_close_the_calls() {
    let pim = Pim::start().await;
    let agent = pim
        .client("Agent", &[McpScope::Read, McpScope::Calendar])
        .await;
    // Two calls at the same moment: the update must not join the create.
    let id = created(
        &call(
            &agent,
            "create_event",
            json!({"calendar_id": pim.personal, "title": "Agent draft",
                   "start": pim.at(3, 11), "end": pim.at(3, 12)}),
        )
        .await,
    );
    let renamed = call(
        &agent,
        "update_event",
        json!({"event_id": id, "title": "Agent final"}),
    )
    .await;
    assert_eq!(renamed["status"], "done", "{renamed}");
    let create = audited_change(&pim, "create_event").await;
    let update = audited_change(&pim, "update_event").await;
    assert_ne!(create, update);

    // Undoing the update row brings the old title back and keeps the event.
    pim.undone(&update, None).await;
    let back = pim.event(&id).await.expect("the event stays");
    assert_eq!(back.fields.title, "Agent draft");
    // Undoing the create row then removes it: the restored version holds
    // what the create left (only its iTIP sequence went up).
    pim.undone(&create, None).await;
    assert!(pim.event(&id).await.is_none());

    drop(agent.cancel().await);
    pim.stop().await;
}
