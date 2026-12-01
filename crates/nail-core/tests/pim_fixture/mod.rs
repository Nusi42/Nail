//! The calendar, contact and task side of `demo-multi` for the core's
//! integration tests: the CalDAV / CardDAV sources synced, the mock DAV
//! server's objects, the MCP server running (`mcp_pim.rs`, `pim_undo.rs`).

use std::future::Future;

use chrono::{Duration, NaiveDate};
use nail_api::pim::calendar::CalendarEvent;
use nail_api::pim::{Contact, PimItemSync, Task};
use nail_api::undo::PimUndoResult;
use nail_api::{PimChangeId, Request, Response};
use nail_core::McpRunning;
use nail_core::demo::{MULTI_CALDAV_ID, MULTI_CARDDAV_ID};
use serde_json::{Value, json};

use crate::common::mcp::{McpTestClient, call_tool as call, grant_all, mcp_client};
use crate::common::{Multi, eventually, ok, until_some};
use nail_api::mcp::McpScope;

/// `demo-multi` with its PIM sources synced and the MCP server running.
pub(crate) struct Pim {
    pub(crate) f: Multi,
    pub(crate) running: McpRunning,
    /// The CalDAV "Personal" calendar (events and tasks).
    pub(crate) personal: String,
    /// The CalDAV "Tasks" list.
    pub(crate) tasks: String,
    /// The CardDAV "Contacts" address book.
    pub(crate) book: String,
    /// The day the demo's calendar content counts from (the day of the
    /// weekly "Team sync"'s first occurrence).
    pub(crate) today: NaiveDate,
}

impl Pim {
    pub(crate) async fn start() -> Self {
        let f = Multi::start().await;
        let (personal, tasks) = until_some("the CalDAV calendars", || async {
            let Response::Calendars { calendars } = ok(
                &f.service,
                Request::ListCalendars {
                    source_id: Some(MULTI_CALDAV_ID.into()),
                },
            )
            .await
            else {
                return None;
            };
            let named = |name: &str| {
                calendars
                    .iter()
                    .find(|c| c.settings.name == name)
                    .map(|c| c.id.as_str().to_owned())
            };
            Some((named("Personal")?, named("Tasks")?))
        })
        .await;
        let book = until_some("the CardDAV address book", || async {
            let Response::AddressBooks { address_books } = ok(
                &f.service,
                Request::ListAddressBooks {
                    source_id: Some(MULTI_CARDDAV_ID.into()),
                },
            )
            .await
            else {
                return None;
            };
            address_books
                .into_iter()
                .next()
                .map(|b| b.id.as_str().to_owned())
        })
        .await;
        let team_sync = dav_object(&f, "personal", "Team sync");
        let start = team_sync
            .lines()
            .find_map(|l| l.strip_prefix("DTSTART:"))
            .unwrap();
        let today = NaiveDate::parse_from_str(&start[..8], "%Y%m%d").unwrap();
        // The seeded events and contacts are in the core.
        let pim = Self {
            running: f.service.start_mcp_server(0, None).await.unwrap(),
            f,
            personal,
            tasks,
            book,
            today,
        };
        eventually("the seeded events and contacts", || async {
            pim.event_titled("Quarterly review").await.is_some()
                && pim.contact_named("Grace Hopper").await.is_some()
        })
        .await;
        pim
    }

    /// A client with `scopes` on every account (so every PIM source).
    pub(crate) async fn client(&self, name: &str, scopes: &[McpScope]) -> McpTestClient {
        mcp_client(
            &self.f.service,
            &self.running.url(),
            name,
            grant_all(scopes),
        )
        .await
    }

    /// `HH:00` UTC `days` after the demo's today, RFC 3339.
    pub(crate) fn at(&self, days: i64, hour: u32) -> String {
        format!("{}T{hour:02}:00:00Z", self.today + Duration::days(days))
    }

    /// `list_events` of the Personal calendar on the day `days` after the
    /// demo's today.
    pub(crate) async fn day(&self, client: &McpTestClient, days: i64) -> Value {
        call(
            client,
            "list_events",
            json!({"from": self.at(days, 0), "to": self.at(days + 1, 0), "calendar_ids": [self.personal]}),
        )
        .await
    }

    /// The event the core has with `id`.
    pub(crate) async fn event(&self, id: &str) -> Option<CalendarEvent> {
        match self
            .f
            .service
            .handle(Request::GetEvent {
                event_id: id.into(),
            })
            .await
        {
            Response::PimEvent { event } => Some(*event),
            _ => None,
        }
    }

    /// The event the core shows with `title` in the next weeks.
    pub(crate) async fn event_titled(&self, title: &str) -> Option<CalendarEvent> {
        let Response::EventInstances { instances, .. } = ok(
            &self.f.service,
            Request::ListEventInstances {
                from: self.at(-1, 0),
                to: self.at(90, 0),
                calendar_ids: None,
                tz: "UTC".into(),
            },
        )
        .await
        else {
            return None;
        };
        let id = instances
            .iter()
            .find(|i| i.title == title)?
            .event_id
            .clone();
        self.event(id.as_str()).await
    }

    pub(crate) async fn contact(&self, id: &str) -> Option<Contact> {
        match self
            .f
            .service
            .handle(Request::GetContact {
                contact_id: id.into(),
            })
            .await
        {
            Response::PimContact { contact } => Some(*contact),
            _ => None,
        }
    }

    pub(crate) async fn contact_named(&self, name: &str) -> Option<Contact> {
        let Response::ContactMatches { matches } = ok(
            &self.f.service,
            Request::SearchContacts {
                query: name.into(),
                address_book_ids: None,
                limit: 5,
            },
        )
        .await
        else {
            return None;
        };
        let id = matches.first()?.contact.id.clone();
        self.contact(id.as_str()).await
    }

    pub(crate) async fn task(&self, id: &str) -> Option<Task> {
        match self
            .f
            .service
            .handle(Request::GetTask { task_id: id.into() })
            .await
        {
            Response::PimTask { task } => Some(*task),
            _ => None,
        }
    }

    /// Waits until the mock server's `collection` has an object with
    /// `text` and the core marks the item synced (`synced` answers its
    /// state); returns the object.
    pub(crate) async fn written_back<F, Fut>(
        &self,
        collection: &str,
        text: &str,
        synced: F,
    ) -> String
    where
        F: Fn() -> Fut,
        Fut: Future<Output = Option<PimItemSync>>,
    {
        let object = until_some(&format!("{text:?} on the server"), || async {
            dav_objects(&self.f, collection)
                .into_iter()
                .find(|o| o.contains(text))
        })
        .await;
        eventually(&format!("{text:?} synced"), || async {
            synced().await == Some(PimItemSync::Synced)
        })
        .await;
        object
    }

    /// Syncs every PIM source once more (what the next poll does).
    pub(crate) async fn sync_again(&self) {
        ok(&self.f.service, Request::SyncPimSources { source_id: None }).await;
    }

    /// Moves the demo clock on (past the window in which one actor's
    /// writes of an item join one change, or past the undo window).
    pub(crate) fn advance(&self, secs: i64) {
        self.f.demo.clock.advance(secs);
    }

    /// `UndoPimChange` as the local user.
    pub(crate) async fn undo(&self, change: &PimChangeId, send_update: Option<bool>) -> Response {
        self.f
            .service
            .handle(Request::UndoPimChange {
                change_id: change.clone(),
                send_update,
            })
            .await
    }

    /// An undo that worked: the queued operations and whether mail went
    /// to attendees.
    pub(crate) async fn undone(
        &self,
        change: &PimChangeId,
        send_update: Option<bool>,
    ) -> (Vec<nail_api::OpId>, bool) {
        match self.undo(change, send_update).await {
            Response::PimChangeUndone {
                result: PimUndoResult::Undone { op_ids, mail_sent },
            } => (op_ids, mail_sent),
            other => panic!("undo of {change}: {other:?}"),
        }
    }

    pub(crate) async fn stop(self) {
        self.running.shutdown().await;
        self.f.service.shutdown().await;
    }
}

/// The objects of the mock DAV server's `collection` (their data).
pub(crate) fn dav_objects(f: &Multi, collection: &str) -> Vec<String> {
    f.control("dav-objects", &json!({ "collection": collection }))
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["data"].as_str().unwrap().to_owned())
        .collect()
}

/// The one object of `collection` that contains `text`.
pub(crate) fn dav_object(f: &Multi, collection: &str, text: &str) -> String {
    let found: Vec<String> = dav_objects(f, collection)
        .into_iter()
        .filter(|o| o.contains(text))
        .collect();
    assert_eq!(found.len(), 1, "one {text:?} in {collection}: {found:?}");
    found.into_iter().next().unwrap()
}
