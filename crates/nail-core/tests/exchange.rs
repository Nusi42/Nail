//! Exchange accounts end to end through the core (M3c WP95, ADR 0077):
//! the Graph engine against the mock Graph server (OAuth2 tokens from the
//! mock authorization server) and the EWS engine against the mock EWS
//! server (Basic): mail per folder with Focused Inbox and categories as
//! tags, replay of flags / moves / tags, `focus:` search, the Exchange
//! queue (categories, Focused Inbox, automatic replies, server rules),
//! shared mailboxes, rooms and free/busy, sending through the engine,
//! calendars / contacts / To Do, meetings through the meeting API,
//! placement of Nail rules as inbox rules, EWS streaming, `TestAccount`.

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
use common::{
    api_service, assert_distinct_palette_colors, by_subject, dismiss_failed, eventually,
    eventually_progressing, folder_at, folders, messages, messages_in, mock_oauth, next_matching,
    oauth_provider, ok, online, retry_fails_again, send_now, until_queued, until_some,
};
use nail_core::testing::TempService;

use std::sync::Arc;
use std::time::Duration;

use nail_api::accounts::SecretKind;
use nail_api::exchange::oof::{AutomaticRepliesStatus, ExternalAudience};
use nail_api::exchange::{
    AutomaticRepliesSettings, CategoryColor, ExchangeCategorySettings, ExchangeMailboxSettings,
    ExchangeMailboxState, InferenceClassification,
};
use nail_api::{
    AccountId, Address, Draft, Event, FlagChange, FolderRole, MessageSummary, MoveTarget, Request,
    Response, SearchQuery, WriteQueue,
};
use nail_core::Service;
use nail_proto_ews::testing::{MockAuth, MockEwsServer};
use nail_proto_graph::testing::{InjectedError, MockGraphServer};
use nail_testkit_net::MockOAuthServer;

const GRAPH: &str = "contoso";
const EWS: &str = "corp";

struct Env {
    service: Service,
    graph: MockGraphServer,
    ews: Option<MockEwsServer>,
    _oauth: MockOAuthServer,
    _temp: TempService,
    /// The accounts file, for another installation on the same accounts.
    accounts: String,
}

/// The secrets of the test accounts.
const SECRETS: [(&str, SecretKind, &str); 2] = [
    (GRAPH, SecretKind::OAuth2, "refresh-ex"),
    (EWS, SecretKind::Password, "ews-secret"),
];

impl Env {
    /// Another installation on the same accounts (its own data).
    fn another_installation(&self) -> TempService {
        api_service(&self.accounts, &SECRETS)
    }
}

async fn setup(with_ews: bool, extra: &str) -> Env {
    setup_with(with_ews, extra, |_, _| {}).await
}

/// [`setup`] with the mock servers prepared before the core starts.
async fn setup_with(
    with_ews: bool,
    extra: &str,
    prepare: impl FnOnce(&MockGraphServer, Option<&MockEwsServer>),
) -> Env {
    let graph = MockGraphServer::start_demo().await.unwrap();
    let oauth = mock_oauth(&[("refresh-ex", "ada@contoso.example", "graph")]).await;
    let ews = if with_ews {
        Some(
            MockEwsServer::start_with(MockAuth::Basic {
                username: "ada@corp.example".into(),
                password: "ews-secret".into(),
            })
            .await
            .unwrap(),
        )
    } else {
        None
    };
    prepare(&graph, ews.as_ref());
    let ews_node = ews.as_ref().map_or_else(String::new, |ews| {
        format!(
            r#"account "{EWS}" email="ada@corp.example" name="Corp" {{
    exchange engine="ews" host="127.0.0.1" url="{url}" tls="plaintext" poll-interval=10 max-poll-interval=10 {{
        auth "password" username="ada@corp.example"
    }}
    identity "ada@corp.example" name="Ada Lovelace"
}}
"#,
            url = ews.url()
        )
    });
    let accounts = format!(
        r#"{provider}account "{GRAPH}" email="ada@contoso.example" name="Contoso" {{
    exchange host="127.0.0.1" port={port} tls="plaintext" poll-interval=10 max-poll-interval=10 {{
        auth "oauth2" provider="mockms"
    }}
    identity "ada@contoso.example" name="Ada Lovelace"
}}
{ews_node}{extra}"#,
        provider = oauth_provider("mockms", &oauth, "graph"),
        port = graph.addr().port(),
    );
    let temp = api_service(&accounts, &SECRETS);
    Env {
        service: temp.service.clone(),
        graph,
        ews,
        _oauth: oauth,
        _temp: temp,
        accounts,
    }
}

async fn folder_messages(service: &Service, folder: &nail_api::Folder) -> Vec<MessageSummary> {
    messages(service, &folder.id).await
}

/// Waits for the Graph account's first inbox listing.
async fn graph_synced(service: &Service) {
    eventually("the Graph inbox", || async {
        messages_in(service, GRAPH, FolderRole::Inbox).await.len() == 2
    })
    .await;
}

/// Waits until the Graph account ran a whole pass that started after the
/// call: every pass starts with the folder hierarchy, so the second start
/// seen means the first is finished.
async fn graph_pass(env: &Env) {
    let starts = || {
        env.graph
            .requests()
            .iter()
            .filter(|r| r.path.ends_with("/mailFolders/delta"))
            .count()
    };
    let before = starts();
    eventually("a whole Graph pass", || async {
        ok(
            &env.service,
            Request::SyncNow {
                account_id: Some(AccountId::new(GRAPH)),
            },
        )
        .await;
        starts() >= before + 2
    })
    .await;
}

/// Waits for the EWS account's first inbox listing.
async fn ews_synced(service: &Service) {
    eventually("the EWS inbox", || async {
        messages_in(service, EWS, FolderRole::Inbox).await.len() >= 3
    })
    .await;
}

/// The id of the mock tenant's folder `name` (own mailbox).
fn remote_folder(graph: &MockGraphServer, name: &str) -> String {
    graph.with_mailbox(None, |m, _| {
        m.folders
            .values()
            .find(|f| f.name == name)
            .map(|f| f.id.clone())
            .unwrap()
    })
}

/// Turns on the automatic replies of `account` ("Out until Monday.").
async fn out_until_monday(service: &Service, account: AccountId) {
    ok(
        service,
        Request::SetAutomaticReplies {
            account_id: account,
            settings: AutomaticRepliesSettings {
                status: AutomaticRepliesStatus::AlwaysEnabled,
                start: None,
                end: None,
                internal_reply: "Out until Monday.".into(),
                external_reply: "Out until Monday.".into(),
                external_audience: ExternalAudience::All,
            },
        },
    )
    .await;
}

/// The October 2026 instances of `calendars` (`None` = every calendar),
/// in `tz`.
async fn october(
    service: &Service,
    calendars: Option<Vec<nail_api::CalendarId>>,
    tz: &str,
) -> Vec<nail_api::pim::calendar::EventInstance> {
    match service
        .handle(Request::ListEventInstances {
            calendar_ids: calendars,
            from: "2026-10-01T00:00:00Z".into(),
            to: "2026-10-31T00:00:00Z".into(),
            tz: tz.into(),
        })
        .await
    {
        Response::EventInstances { instances, .. } => instances,
        _ => Vec::new(),
    }
}

/// The invitation "Architecture review" in the calendar, once it is there.
async fn architecture_review(service: &Service) -> Option<nail_api::pim::calendar::EventInstance> {
    october(service, None, "UTC")
        .await
        .into_iter()
        .find(|i| i.title == "Architecture review")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_graph_account_syncs_mail_with_focused_inbox_and_categories() {
    let env = setup(false, "").await;
    let service = &env.service;
    eventually("the first Graph sync", || async {
        online(service, GRAPH).await
            && messages_in(service, GRAPH, FolderRole::Inbox).await.len() == 2
    })
    .await;
    let list = messages_in(service, GRAPH, FolderRole::Inbox).await;
    let review = by_subject(&list, "Engine review on Monday");
    assert!(review.flags.flagged && !review.flags.seen);
    assert_eq!(review.tags, ["Red category"]);
    let info = review.exchange.as_ref().expect("Exchange data");
    assert_eq!(info.inference, Some(InferenceClassification::Focused));
    let news = by_subject(&list, "Fabrikam newsletter, October");
    assert_eq!(
        news.exchange.as_ref().unwrap().inference,
        Some(InferenceClassification::Other)
    );
    // The folder tree (paths from the parents) and roles.
    eventually("the subfolders", || async {
        folder_at(service, GRAPH, "Inbox/Receipts").await.is_some()
            && folder_at(service, GRAPH, "Projects/Engine").await.is_some()
    })
    .await;
    let sent = folders(service, GRAPH)
        .await
        .into_iter()
        .find(|f| f.role == FolderRole::Sent)
        .expect("Sent Items");
    assert_eq!(folder_messages(service, &sent).await.len(), 1);
    // `focus:` searches.
    let Response::SearchResults { hits, .. } = ok(
        service,
        Request::Search {
            query: SearchQuery::new("focus:other", 50),
        },
    )
    .await
    else {
        panic!("unexpected answer")
    };
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].message.subject, "Fabrikam newsletter, October");
    // Status.
    let Response::ExchangeStatus { status } = ok(
        service,
        Request::GetExchangeStatus {
            account_id: AccountId::new(GRAPH),
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(status.engine, nail_api::exchange::ExchangeEngine::Graph);
    assert!(status.folders_total >= 5, "{status:?}");
    assert_eq!(status.push, nail_api::exchange::ExchangePush::Polling);
}

#[tokio::test(flavor = "multi_thread")]
async fn writes_replay_against_graph() {
    let env = setup(false, "").await;
    let service = &env.service;
    graph_synced(service).await;
    let list = messages_in(service, GRAPH, FolderRole::Inbox).await;
    let news = by_subject(&list, "Fabrikam newsletter, October").clone();
    let review = by_subject(&list, "Engine review on Monday").clone();
    // Flag + a tag (= a category).
    ok(
        service,
        Request::UpdateFlags {
            message_ids: vec![news.id.clone()],
            change: FlagChange {
                flagged: Some(true),
                add_tags: vec!["Partner".into()],
                ..FlagChange::default()
            },
        },
    )
    .await;
    let inbox_id = env.graph.folder_id(None, "inbox");
    eventually("the flag on the server", || async {
        env.graph.messages_in(None, &inbox_id).iter().any(|m| {
            m.raw.windows(9).any(|w| w == b"Fabrikam ")
                && m.flag == "flagged"
                && m.categories.contains(&"Partner".to_owned())
        })
    })
    .await;
    // Move to Receipts: the server's new id is kept.
    let receipts = folder_at(service, GRAPH, "Inbox/Receipts").await.unwrap();
    ok(
        service,
        Request::MoveMessages {
            message_ids: vec![review.id.clone()],
            target: MoveTarget::FolderId(receipts.id.clone()),
        },
    )
    .await;
    let receipts_remote = remote_folder(&env.graph, "Receipts");
    eventually("the move on the server", || async {
        env.graph
            .messages_in(None, &receipts_remote)
            .iter()
            .any(|m| String::from_utf8_lossy(&m.raw).contains("Engine review on Monday"))
    })
    .await;
    eventually("the moved message stays put", || async {
        folder_messages(service, &receipts)
            .await
            .iter()
            .any(|m| m.subject == "Engine review on Monday")
    })
    .await;
    // Focused Inbox through the Exchange queue.
    ok(
        service,
        Request::ClassifyFocused {
            message_ids: vec![news.id.clone()],
            classification: InferenceClassification::Focused,
            always: false,
        },
    )
    .await;
    eventually("the classification on the server", || async {
        env.graph.messages_in(None, &inbox_id).iter().any(|m| {
            String::from_utf8_lossy(&m.raw).contains("Fabrikam newsletter")
                && m.inference == "focused"
        })
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn categories_automatic_replies_and_rooms() {
    let env = setup(false, "").await;
    let service = &env.service;
    let account = || AccountId::new(GRAPH);
    eventually("the categories", || async {
        matches!(
            service.handle(Request::ListExchangeCategories { account_id: account() }).await,
            Response::ExchangeCategories { categories, .. } if categories.len() == 3
        )
    })
    .await;
    let Response::ExchangeCategorySaved { category, .. } = ok(
        service,
        Request::CreateExchangeCategory {
            account_id: account(),
            settings: ExchangeCategorySettings {
                name: "Blue".into(),
                color: CategoryColor::Preset7,
            },
        },
    )
    .await
    else {
        panic!()
    };
    assert!(category.id.as_str().starts_with("local-"));
    eventually("the category on the server", || async {
        env.graph.with_mailbox(None, |m, _| {
            m.categories.iter().any(|c| c["displayName"] == "Blue")
        })
    })
    .await;
    // A duplicate name is refused with its text.
    let refused = service
        .handle(Request::CreateExchangeCategory {
            account_id: account(),
            settings: ExchangeCategorySettings::named("blue"),
        })
        .await;
    assert!(matches!(
        refused,
        Response::Error {
            code: nail_api::ErrorCode::InvalidRequest,
            ..
        }
    ));

    // Automatic replies: read from the server, then changed.
    eventually("the automatic replies", || async {
        matches!(
            service.handle(Request::GetAutomaticReplies { account_id: account() }).await,
            Response::AutomaticReplies { replies, .. } if replies.fetched_at.is_some()
        )
    })
    .await;
    let Response::AutomaticReplies { replies, .. } = ok(
        service,
        Request::GetAutomaticReplies {
            account_id: account(),
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(replies.settings.status, AutomaticRepliesStatus::Scheduled);
    assert!(replies.settings.internal_reply.contains("conference"));
    out_until_monday(service, account()).await;
    eventually("the automatic replies on the server", || async {
        env.graph.with_mailbox(None, |m, _| {
            m.automatic_replies["status"] == "alwaysEnabled"
                && m.automatic_replies["internalReplyMessage"]
                    .as_str()
                    .is_some_and(|t| t.contains("Out until Monday."))
        })
    })
    .await;
    // The generic vacation reply shows the same.
    let Response::Vacation { settings, .. } = ok(
        service,
        Request::GetVacation {
            account_id: account(),
        },
    )
    .await
    else {
        panic!()
    };
    assert!(settings.enabled && settings.body.contains("Out until Monday."));

    // Rooms with availability.
    let Response::RoomLists { lists, .. } = ok(
        service,
        Request::ListRoomLists {
            account_id: account(),
            refresh: true,
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(lists.len(), 2);
    let Response::Rooms { rooms, .. } = ok(
        service,
        Request::FindRooms {
            account_id: account(),
            room_list: Some("building1@contoso.example".into()),
            from: "2026-10-05T09:00:00Z".into(),
            to: "2026-10-05T10:00:00Z".into(),
            min_capacity: None,
            refresh: true,
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(rooms.len(), 2);
    assert_eq!(rooms[0].room.name, "Conf Room Baker");
    assert_eq!(rooms[0].free, Some(true));
    assert_eq!(rooms[1].free, Some(false));
    // Without consent the rooms answer forbidden with the warning text.
    env.graph.forbid_places(true);
    let Response::Error {
        code, localized, ..
    } = service
        .handle(Request::ListRoomLists {
            account_id: account(),
            refresh: true,
        })
        .await
    else {
        panic!("expected an error")
    };
    assert_eq!(code, nail_api::ErrorCode::Forbidden);
    assert_eq!(localized.unwrap().id, "exchange-warning-rooms-need-consent");
    // Non-Exchange accounts are refused.
    let other = service
        .handle(Request::GetExchangeStatus {
            account_id: AccountId::new("nope"),
        })
        .await;
    assert!(matches!(
        other,
        Response::Error {
            code: nail_api::ErrorCode::NotFound,
            ..
        }
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn shared_mailboxes_sending_and_free_busy() {
    let env = setup(false, "").await;
    let service = &env.service;
    let account = || AccountId::new(GRAPH);
    graph_synced(service).await;
    let Response::ExchangeMailboxSaved { mailbox } = ok(
        service,
        Request::AddExchangeMailbox {
            account_id: account(),
            settings: ExchangeMailboxSettings::shared("support@contoso.example"),
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(mailbox.state, ExchangeMailboxState::Pending);
    ok(
        service,
        Request::SyncNow {
            account_id: Some(account()),
        },
    )
    .await;
    // The mailbox is `Synced` once all of its folders are (its messages
    // show up while that still runs).
    eventually("the shared mailbox", || async {
        let synced = matches!(
            service.handle(Request::ListExchangeMailboxes { account_id: account() }).await,
            Response::ExchangeMailboxes { mailboxes, .. }
                if mailboxes.first().is_some_and(|m| m.state == ExchangeMailboxState::Synced)
        );
        synced
            && match folder_at(service, GRAPH, "@support@contoso.example/Inbox").await {
                Some(f) => folder_messages(service, &f)
                    .await
                    .iter()
                    .any(|m| m.subject == "Ticket 4711: login fails"),
                None => false,
            }
    })
    .await;
    let Response::ExchangeMailboxes { mailboxes, .. } = ok(
        service,
        Request::ListExchangeMailboxes {
            account_id: account(),
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(mailboxes[0].state, ExchangeMailboxState::Synced);
    assert!(mailboxes[0].root_folder_id.is_some());
    // A mailbox the user may not open.
    ok(
        service,
        Request::AddExchangeMailbox {
            account_id: account(),
            settings: ExchangeMailboxSettings::shared("ceo@contoso.example"),
        },
    )
    .await;
    ok(
        service,
        Request::SyncNow {
            account_id: Some(account()),
        },
    )
    .await;
    eventually("the denied mailbox", || async {
        matches!(
            service.handle(Request::ListExchangeMailboxes { account_id: account() }).await,
            Response::ExchangeMailboxes { mailboxes, .. }
                if mailboxes.iter().any(|m| m.settings.address == "ceo@contoso.example" && m.state == ExchangeMailboxState::AccessDenied)
        )
    })
    .await;
    // Removing a mailbox removes its folders.
    ok(
        service,
        Request::RemoveExchangeMailbox {
            account_id: account(),
            address: "support@contoso.example".into(),
        },
    )
    .await;
    assert!(
        folder_at(service, GRAPH, "@support@contoso.example/Inbox")
            .await
            .is_none()
    );

    // Sending goes through Graph.
    let mut draft = Draft::new("ada@contoso.example");
    draft.to = vec![Address {
        name: None,
        email: "bob@contoso.example".into(),
    }];
    draft.subject = "Sent with Graph".into();
    draft.text = "Hello Bob".into();
    send_now(service, draft).await;
    eventually("the mail on Graph", || async {
        env.graph
            .sent()
            .iter()
            .any(|s| String::from_utf8_lossy(&s.raw).contains("Sent with Graph"))
    })
    .await;

    // Free/busy of a colleague through Graph.
    let Response::FreeBusy { result } = ok(
        service,
        Request::QueryFreeBusy {
            attendees: vec!["bob@contoso.example".into()],
            from: "2026-10-05T00:00:00Z".into(),
            to: "2026-10-06T00:00:00Z".into(),
            identity_id: None,
            ignore_event_id: None,
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(result.attendees.len(), 1);
    assert!(
        matches!(
            result.attendees[0].source,
            nail_api::scheduling::FreeBusySource::Exchange { .. }
        ),
        "{:?}",
        result.attendees[0]
    );
    assert_eq!(result.attendees[0].periods.len(), 2);
}

/// The Graph account's calendars and To Do lists, once they are there.
async fn graph_calendars(service: &Service) -> Vec<nail_api::pim::Calendar> {
    let source = nail_api::exchange::exchange_pim_source_id(&AccountId::new(GRAPH));
    let calendars = || async {
        match service
            .handle(Request::ListCalendars { source_id: None })
            .await
        {
            Response::Calendars { calendars } => calendars
                .into_iter()
                .filter(|c| c.source_id == source)
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        }
    };
    eventually("the Exchange calendars and To Do lists", || async {
        calendars().await.len() >= 4
    })
    .await;
    calendars().await
}

#[tokio::test(flavor = "multi_thread")]
async fn graph_calendar_colours_are_kept_or_assigned() {
    let env = setup_with(false, "", |graph, _| {
        graph.with_mailbox(None, |mb, _| {
            mb.calendars[0]["hexColor"] = serde_json::json!("#8e24aa");
        });
    })
    .await;
    let service = &env.service;
    let all = graph_calendars(service).await;
    let color = |name: &str| {
        all.iter()
            .find(|c| c.settings.name == name)
            .and_then(|c| c.settings.color.clone())
            .unwrap_or_else(|| panic!("{name} has no colour"))
    };
    // Graph's exact hexColor wins; a preset colour ("lightGreen") is kept.
    assert_eq!(color("Calendar"), "#8e24aa");
    assert_eq!(
        Some(color("Holidays").as_str()),
        CategoryColor::Preset4.rgb()
    );
    // Lists without a server colour get palette colours of their own.
    let defaults: Vec<String> = all
        .iter()
        .filter(|c| !["Calendar", "Holidays"].contains(&c.settings.name.as_str()))
        .map(|c| c.settings.color.clone().expect("a default colour"))
        .collect();
    assert_ne!(defaults, Vec::<String>::new());
    assert_distinct_palette_colors(&defaults);
}

/// R15 (ADR 0281): `ListPimSources` lists each Exchange account's source
/// after the configured ones, named after the account, so the calendar
/// list can name its group.
#[tokio::test(flavor = "multi_thread")]
async fn exchange_accounts_have_their_pim_source_listed() {
    let env = setup(true, "").await;
    let Response::PimSources { sources } = ok(&env.service, Request::ListPimSources).await else {
        panic!("not the PIM sources");
    };
    let exchange: Vec<(String, String, Option<AccountId>)> = sources
        .iter()
        .filter(|s| s.kind == nail_api::pim::PimSourceKind::Exchange)
        .map(|s| (s.id.to_string(), s.name.clone(), s.account_id.clone()))
        .collect();
    assert_eq!(
        exchange,
        [
            (
                nail_api::exchange::exchange_pim_source_id(&AccountId::new(GRAPH)).to_string(),
                "Contoso".to_owned(),
                Some(AccountId::new(GRAPH))
            ),
            (
                nail_api::exchange::exchange_pim_source_id(&AccountId::new(EWS)).to_string(),
                "Corp".to_owned(),
                Some(AccountId::new(EWS))
            ),
        ]
    );
    assert!(
        sources
            .iter()
            .all(|s| s.kind != nail_api::pim::PimSourceKind::Exchange
                || (s.enabled && s.config.is_none()))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn calendars_contacts_and_to_do() {
    let env = setup(false, "").await;
    let service = &env.service;
    let all = graph_calendars(service).await;
    let calendar = all
        .iter()
        .find(|c| c.settings.name == "Calendar")
        .expect("the default calendar")
        .clone();
    assert!(calendar.exchange.is_some());
    assert_eq!(calendar.account_id, Some(AccountId::new(GRAPH)));
    let todo = all
        .iter()
        .find(|c| c.settings.name == "Tasks")
        .expect("the To Do list")
        .clone();
    assert!(todo.exchange.as_ref().unwrap().todo);
    eventually("the events", || async {
        matches!(
            october(service, Some(vec![calendar.id.clone()]), "Europe/Berlin").await,
            instances if instances.iter().any(|i| i.title == "Dentist")
        )
    })
    .await;
    // To Do with its checklist as subtasks.
    eventually("the To Do tasks", || async {
        match service
            .handle(Request::ListTasks {
                calendar_ids: Some(vec![todo.id.clone()]),
                include_completed: true,
            })
            .await
        {
            Response::Tasks { tasks } => tasks.iter().any(|t| {
                t.fields.title == "Write the quarterly report" && t.subtask_ids.len() == 2
            }),
            _ => false,
        }
    })
    .await;
    // A new event is created on the server.
    let fields = nail_api::pim::EventFields::new(
        "Planning",
        nail_api::pim::PimTime::zoned("2026-10-12T10:00:00", "Europe/Berlin"),
        nail_api::pim::PimTime::zoned("2026-10-12T11:00:00", "Europe/Berlin"),
    );
    ok(
        service,
        Request::CreateEvent {
            calendar_id: calendar.id.clone(),
            fields: Box::new(fields),
            recurrence: None,
        },
    )
    .await;
    eventually("the event on Graph", || async {
        env.graph
            .events()
            .iter()
            .any(|(_, e)| e["subject"] == "Planning")
    })
    .await;
    // Contacts.
    eventually("the contacts", || async {
        match service
            .handle(Request::ListContacts {
                address_book_ids: None,
                group_id: None,
                offset: 0,
                limit: 200,
            })
            .await
        {
            Response::Contacts { contacts, .. } => {
                contacts.iter().any(|c| c.display_name == "Adele Vance")
            }
            _ => false,
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ews_account_syncs_streams_and_tests() {
    let env = setup(true, "").await;
    let service = &env.service;
    ews_synced(service).await;
    let Response::ExchangeStatus { status } = ok(
        service,
        Request::GetExchangeStatus {
            account_id: AccountId::new(EWS),
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(status.engine, nail_api::exchange::ExchangeEngine::Ews);
    assert!(status.server_version.is_some());
    assert!(
        status
            .warnings
            .contains(&nail_api::exchange::ExchangeWarning::FocusedInboxUnavailable)
    );
    // A message delivered on the server arrives through streaming.
    let ews = env.ews.as_ref().unwrap();
    let inbox_id = ews.folder_id(None, "inbox").unwrap();
    ews.deliver(
        &inbox_id,
        &with_agenda("Grace <grace@corp.example>", "Streaming works"),
        false,
    );
    eventually("the streamed message", || async {
        messages_in(service, EWS, FolderRole::Inbox)
            .await
            .iter()
            .any(|m| m.subject == "Streaming works")
    })
    .await;
    // Flags replay on EWS.
    let message = messages_in(service, EWS, FolderRole::Inbox)
        .await
        .into_iter()
        .find(|m| m.subject == "Streaming works")
        .unwrap();
    // R12 (ADR 0272): EWS mail carries its tag line facts.
    assert_eq!(message.facts.attachment_count, Some(1));
    ok(
        service,
        Request::UpdateFlags {
            message_ids: vec![message.id.clone()],
            change: FlagChange {
                seen: Some(true),
                ..FlagChange::default()
            },
        },
    )
    .await;
    eventually("the read flag on EWS", || async {
        ews.items_in(&inbox_id).iter().any(|i| {
            i.text("Subject") == Some("Streaming works") && i.text("IsRead") == Some("true")
        })
    })
    .await;
    // TestAccount with the stored password.
    let config = match ok(service, Request::GetAccountsConfig).await {
        Response::AccountsConfig { config } => {
            config.account(&AccountId::new(EWS)).cloned().unwrap()
        }
        other => panic!("unexpected {other:?}"),
    };
    let Response::AccountTested { result } = ok(
        service,
        Request::TestAccount {
            config: Box::new(config),
            secrets: Vec::new(),
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(result.incoming.error, None, "{result:?}");
    assert!(
        result
            .incoming
            .capabilities
            .contains(&"exchange:ews".to_owned())
    );
}

/// WP175: a streaming subscription reports only what changes after it
/// exists. Mail delivered between a folder's listing and the subscription
/// was missed until the next poll; now the subscription is made first and
/// the folders are synced once more before the engine waits on it.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_streaming_subscription_is_followed_by_a_sync() {
    let env = setup(true, "").await;
    let ews = env.ews.as_ref().unwrap();
    let order = || {
        let ops = ews.operations();
        let subscribe = ops.iter().position(|o| o == "Subscribe");
        let synced = subscribe.and_then(|at| {
            ops[at..]
                .iter()
                .position(|o| o == "SyncFolderItems")
                .map(|p| at + p)
        });
        let streaming = synced.and_then(|at| {
            ops[at..]
                .iter()
                .position(|o| o == "GetStreamingEvents")
                .map(|p| at + p)
        });
        (ops, subscribe, synced, streaming)
    };
    eventually("a sync after the subscription, then streaming", || async {
        order().3.is_some()
    })
    .await;
    let (ops, subscribe, ..) = order();
    // Before the subscription: the first pass listed the folders.
    assert!(
        ops[..subscribe.unwrap()]
            .iter()
            .any(|o| o == "SyncFolderItems"),
        "{ops:?}"
    );
    // One subscription: the extra pass does not subscribe again.
    assert_eq!(
        ops.iter().filter(|o| *o == "Subscribe").count(),
        1,
        "{ops:?}"
    );
    assert_eq!(ews.subscriptions().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn engines_report_online() {
    let env = setup(false, "").await;
    eventually("online", || online(&env.service, GRAPH)).await;
}

fn receipts_rule() -> nail_api::rules::Rule {
    use nail_api::rules::{Condition, FolderRef, Rule, RuleAction, RuleTrigger, TextMatch, TextOp};
    Rule {
        id: "".into(),
        name: "Receipts".into(),
        enabled: true,
        triggers: vec![RuleTrigger::Arrival],
        scope: vec![nail_api::rules::RuleScope::Account {
            account_id: AccountId::new(GRAPH),
        }],
        conditions: Condition::All {
            conditions: vec![Condition::Subject {
                matches: TextMatch {
                    op: TextOp::Contains,
                    value: "receipt".into(),
                    case_sensitive: false,
                },
            }],
        },
        actions: vec![RuleAction::Move {
            folder: FolderRef::Path {
                path: "Inbox/Receipts".into(),
                account_id: None,
            },
        }],
        source: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nail_rules_are_placed_as_inbox_rules() {
    let env = setup(false, "").await;
    let service = &env.service;
    let account = || AccountId::new(GRAPH);
    eventually("the subfolders", || async {
        folder_at(service, GRAPH, "Inbox/Receipts").await.is_some()
    })
    .await;
    ok(
        service,
        Request::SaveRule {
            rule: Box::new(receipts_rule()),
            position: None,
        },
    )
    .await;
    let receipts_remote = remote_folder(&env.graph, "Receipts");
    // Written as an inbox rule (the folder as Graph's id).
    eventually("the inbox rule on the server", || async {
        env.graph.with_mailbox(None, |m, _| {
            m.rules.iter().any(|r| {
                r["displayName"] == "Receipts"
                    && r["actions"]["moveToFolder"] == receipts_remote.as_str()
            })
        })
    })
    .await;
    eventually("the placement", || async {
        match service
            .handle(Request::GetExchangeRules {
                account_id: account(),
            })
            .await
        {
            Response::ExchangeRules { status } => status.rules.iter().any(|r| {
                r.placement == nail_api::sieve::RulePlacement::Server && r.server_rule_id.is_some()
            }),
            _ => false,
        }
    })
    .await;
    let Response::ExchangeRules { status } = ok(
        service,
        Request::GetExchangeRules {
            account_id: account(),
        },
    )
    .await
    else {
        panic!()
    };
    // The user's own rules are listed next to Nail's.
    assert!(
        status
            .server_rules
            .iter()
            .any(|r| r.name == "Newsletters" && r.nail_rule_id.is_none())
    );
    let placed = status
        .server_rules
        .iter()
        .find(|r| r.name == "Receipts")
        .expect("the placed rule");
    // At the store and UI side the folder is the local one.
    let receipts = folder_at(service, GRAPH, "Inbox/Receipts").await.unwrap();
    assert_eq!(placed.actions.move_to_folder.as_ref(), Some(&receipts.id));
    // Switching a server rule off goes through the Exchange queue.
    let newsletters = status
        .server_rules
        .iter()
        .find(|r| r.name == "Newsletters")
        .unwrap()
        .id
        .clone();
    ok(
        service,
        Request::SetExchangeInboxRuleEnabled {
            account_id: account(),
            server_rule_id: newsletters,
            enabled: false,
        },
    )
    .await;
    eventually("the rule switched off", || async {
        env.graph.with_mailbox(None, |m, _| {
            m.rules
                .iter()
                .any(|r| r["displayName"] == "Newsletters" && r["isEnabled"] == false)
        })
    })
    .await;
    // Deleting the Nail rule removes its inbox rule.
    let Response::Rules { rules } = ok(service, Request::ListRules).await else {
        panic!()
    };
    ok(
        service,
        Request::DeleteRule {
            rule_id: rules[0].id.clone(),
        },
    )
    .await;
    eventually("the inbox rule removed", || async {
        env.graph.with_mailbox(None, |m, _| {
            !m.rules.iter().any(|r| r["displayName"] == "Receipts")
        })
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn invitations_are_answered_through_the_meeting_api() {
    use nail_api::scheduling::{InvitationResponse, InvitationTarget};
    let env = setup(false, "").await;
    let service = &env.service;
    let review = || architecture_review(service);
    let event = until_some("the invitation in the calendar", review).await;
    ok(
        service,
        Request::RespondToInvitation {
            target: InvitationTarget::Event {
                event_id: event.event_id.clone(),
                recurrence_id: None,
            },
            response: InvitationResponse::Accept,
            comment: None,
            send: true,
            calendar_id: None,
        },
    )
    .await;
    eventually("the answer on Graph", || async {
        env.graph
            .meeting_actions()
            .iter()
            .any(|a| a.action == "accept")
    })
    .await;
    // No iMIP mail: the server answered.
    assert!(env.graph.sent().is_empty(), "{:?}", env.graph.sent());
}

// ---------------------------------------------------------------------------
// M3c review fixes (ADR 0078)

/// Every message of a folder (no page limit).
async fn all_in(service: &Service, folder: &nail_api::Folder) -> Vec<MessageSummary> {
    match ok(
        service,
        Request::ListMessages {
            folder_id: folder.id.clone(),
            offset: 0,
            limit: 10_000,
        },
    )
    .await
    {
        Response::Messages { messages, .. } => messages,
        other => panic!("unexpected {other:?}"),
    }
}

/// Counts the messages `NewMail` announces for an account from now on.
fn count_new_mail(service: &Service, account: &str) -> Arc<std::sync::atomic::AtomicUsize> {
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut events = service.subscribe();
    let (counter, account) = (count.clone(), account.to_owned());
    tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(Event::NewMail {
                    account_id,
                    message_ids,
                    ..
                }) if account_id.as_str() == account => {
                    counter.fetch_add(message_ids.len(), std::sync::atomic::Ordering::SeqCst);
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });
    count
}

fn new_mail(count: &Arc<std::sync::atomic::AtomicUsize>) -> usize {
    count.load(std::sync::atomic::Ordering::SeqCst)
}

/// How many requests the mock Graph server answered: the progress of a
/// long listing ([`eventually_progressing`]).
fn graph_requests(env: &Env) -> impl Fn() -> usize + '_ {
    || env.graph.requests().len()
}

/// More old messages than the Graph engine reads in one call (5 pages of
/// 100): a listing then takes several calls.
const BULK: usize = 520;

/// A message from `from` with one PDF attachment (R12: tag line facts).
fn with_agenda(from: &str, subject: &str) -> Vec<u8> {
    format!(
        "From: {from}\r\nTo: ada@example.org\r\nSubject: {subject}\r\n\
         Date: Mon, 05 Oct 2026 10:00:00 +0000\r\nMessage-ID: <agenda-{}@example.org>\r\n\
         MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n\
         --b\r\nContent-Type: text/plain\r\n\r\nThe agenda is attached.\r\n\
         --b\r\nContent-Type: application/pdf\r\n\
         Content-Disposition: attachment; filename=\"agenda.pdf\"\r\n\r\n%PDF\r\n--b--\r\n",
        subject.len()
    )
    .into_bytes()
}

/// R12 (ADR 0272): Graph mail carries its tag line facts (from its MIME).
#[tokio::test(flavor = "multi_thread")]
async fn graph_mail_carries_its_tag_line_facts() {
    let env = setup_with(false, "", |graph, _| {
        graph.deliver(
            None,
            "inbox",
            &with_agenda("Grace <grace@contoso.example>", "Agenda for the review"),
        );
    })
    .await;
    let service = &env.service;
    eventually("the Graph inbox with the agenda", || async {
        messages_in(service, GRAPH, FolderRole::Inbox)
            .await
            .iter()
            .any(|m| m.subject == "Agenda for the review")
    })
    .await;
    let list = messages_in(service, GRAPH, FolderRole::Inbox).await;
    let agenda = by_subject(&list, "Agenda for the review");
    assert_eq!(
        agenda.facts,
        nail_api::SummaryFacts {
            attachment_count: Some(1),
            invitation: None,
            warning: None,
        }
    );
}

fn bulk_message(i: usize) -> Vec<u8> {
    format!(
        "From: Archive <archive@contoso.example>\r\nTo: ada@contoso.example\r\nSubject: Old message {i}\r\nDate: Mon, 01 Jun 2026 10:00:00 +0000\r\nMessage-ID: <old-{i}@contoso.example>\r\n\r\nOld mail {i}\r\n"
    )
    .into_bytes()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_interrupted_first_listing_is_not_new_mail() {
    // Old messages over six pages; the sixth (the second call) fails, so
    // the first listing spans two passes.
    let env = setup_with(false, "", |graph, _| {
        for i in 0..BULK {
            graph.deliver(None, "inbox", &bulk_message(i));
        }
        graph.inject(InjectedError::status(400).on(".500"));
    })
    .await;
    let service = &env.service;
    let events = count_new_mail(service, GRAPH);
    let inbox_folder = || async {
        folders(service, GRAPH)
            .await
            .into_iter()
            .find(|f| f.role == FolderRole::Inbox)
    };
    eventually_progressing("the whole inbox", graph_requests(&env), || async {
        match inbox_folder().await {
            Some(f) => all_in(service, &f).await.len() == BULK + 2,
            None => false,
        }
    })
    .await;
    // The listing was interrupted (the failing page was asked again).
    let pages = env
        .graph
        .requests()
        .iter()
        .filter(|r| r.query.contains(".500") && r.path.contains("messages"))
        .count();
    assert!(pages >= 2, "{pages} sixth pages");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        new_mail(&events),
        0,
        "old mail of an interrupted first listing is not new mail"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_interrupted_relisting_merges_after_its_last_page() {
    let env = setup_with(false, "", |graph, _| {
        let bulk = graph.add_folder(None, None, "Bulk");
        for i in 0..BULK {
            graph.deliver(None, &bulk, &bulk_message(i));
        }
    })
    .await;
    let service = &env.service;
    eventually_progressing("the bulk folder", graph_requests(&env), || async {
        match folder_at(service, GRAPH, "Bulk").await {
            Some(f) => all_in(service, &f).await.len() == BULK,
            None => false,
        }
    })
    .await;
    let bulk = folder_at(service, GRAPH, "Bulk").await.unwrap();
    let events = count_new_mail(service, GRAPH);
    // Deleted on the server while the cursor expires; the listing again
    // is interrupted after its first page.
    let remote = env.graph.with_mailbox(None, |m, _| {
        m.folders
            .values()
            .find(|f| f.name == "Bulk")
            .map(|f| f.id.clone())
            .unwrap()
    });
    let gone = env
        .graph
        .messages_in(None, &remote)
        .into_iter()
        .find(|m| String::from_utf8_lossy(&m.raw).contains("Subject: Old message 7\r\n"))
        .unwrap();
    env.graph.delete_message(None, &gone.id);
    env.graph.expire_deltas(None);
    env.graph.inject(InjectedError::status(400).on(".500"));
    ok(
        service,
        Request::SyncNow {
            account_id: Some(AccountId::new(GRAPH)),
        },
    )
    .await;
    let fewest = Arc::new(std::sync::atomic::AtomicUsize::new(usize::MAX));
    eventually_progressing("the deleted message gone", graph_requests(&env), || {
        let fewest = fewest.clone();
        let bulk = bulk.clone();
        async move {
            let list = all_in(service, &bulk).await;
            fewest.fetch_min(list.len(), std::sync::atomic::Ordering::SeqCst);
            !list.iter().any(|m| m.subject == "Old message 7")
        }
    })
    .await;
    let fewest = fewest.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(all_in(service, &bulk).await.len(), BULK - 1);
    // The listing was interrupted after its first call.
    assert!(
        env.graph
            .requests()
            .iter()
            .filter(|r| r.query.contains(".500") && r.path.contains("messages"))
            .count()
            >= 3
    );
    assert!(
        fewest >= BULK - 1,
        "a partial listing removed messages ({fewest})"
    );
    assert_eq!(new_mail(&events), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_moved_by_another_client_keeps_its_local_state() {
    let env = setup(false, "").await;
    let service = &env.service;
    graph_synced(service).await;
    let news = by_subject(
        &messages_in(service, GRAPH, FolderRole::Inbox).await,
        "Fabrikam newsletter, October",
    )
    .clone();
    // A Nail-only tag (not a category).
    ok(
        service,
        Request::UpdateFlags {
            message_ids: vec![news.id.clone()],
            change: FlagChange {
                add_tags: vec!["$later".into()],
                ..FlagChange::default()
            },
        },
    )
    .await;
    let events = count_new_mail(service, GRAPH);
    // Outlook moves it to Inbox/Receipts (Graph ids are immutable).
    let inbox_remote = env.graph.folder_id(None, "inbox");
    let remote = env
        .graph
        .messages_in(None, &inbox_remote)
        .into_iter()
        .find(|m| String::from_utf8_lossy(&m.raw).contains("Fabrikam newsletter"))
        .unwrap()
        .id;
    let receipts_remote = remote_folder(&env.graph, "Receipts");
    let moved = env.graph.move_message(None, &remote, &receipts_remote);
    assert_eq!(moved, remote, "the client asked for immutable ids");
    ok(
        service,
        Request::SyncNow {
            account_id: Some(AccountId::new(GRAPH)),
        },
    )
    .await;
    let receipts = folder_at(service, GRAPH, "Inbox/Receipts").await.unwrap();
    eventually("the message in Receipts", || async {
        folder_messages(service, &receipts)
            .await
            .iter()
            .any(|m| m.id == news.id)
    })
    .await;
    let list = folder_messages(service, &receipts).await;
    let kept = list.iter().find(|m| m.id == news.id).unwrap();
    assert!(kept.tags.contains(&"$later".to_owned()), "{:?}", kept.tags);
    assert!(
        !messages_in(service, GRAPH, FolderRole::Inbox)
            .await
            .iter()
            .any(|m| m.subject == news.subject)
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(new_mail(&events), 0, "a move is not new mail");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ews_message_moved_elsewhere_is_moved_not_downloaded_again() {
    let env = setup(true, "").await;
    let service = &env.service;
    let ews = env.ews.as_ref().unwrap();
    ews_synced(service).await;
    let lunch = by_subject(
        &messages_in(service, EWS, FolderRole::Inbox).await,
        "Lunch on Friday?",
    )
    .clone();
    ok(
        service,
        Request::UpdateFlags {
            message_ids: vec![lunch.id.clone()],
            change: FlagChange {
                add_tags: vec!["$later".into()],
                ..FlagChange::default()
            },
        },
    )
    .await;
    let events = count_new_mail(service, EWS);
    let inbox_id = ews.folder_id(None, "inbox").unwrap();
    let item = ews
        .items_in(&inbox_id)
        .into_iter()
        .find(|i| i.text("Subject") == Some("Lunch on Friday?"))
        .unwrap();
    let receipts_remote = ews.folder_named(None, "Receipts").unwrap();
    // Moved by another client: EWS gives it a new id.
    let new_id = ews.move_item(&item.id, &receipts_remote);
    assert_ne!(new_id, item.id);
    // Streaming may not be subscribed yet: a pass of every folder.
    ok(
        service,
        Request::SyncNow {
            account_id: Some(AccountId::new(EWS)),
        },
    )
    .await;
    let receipts = folder_at(service, EWS, "Inbox/Receipts").await.unwrap();
    eventually("the message in Receipts", || async {
        folder_messages(service, &receipts)
            .await
            .iter()
            .any(|m| m.subject == "Lunch on Friday?")
    })
    .await;
    // Still the same message (no second download), with its tag.
    let list = folder_messages(service, &receipts).await;
    let moved = by_subject(&list, "Lunch on Friday?");
    assert_eq!(moved.id, lunch.id);
    assert!(moved.tags.contains(&"$later".to_owned()));
    eventually("gone from the inbox", || async {
        !messages_in(service, EWS, FolderRole::Inbox)
            .await
            .iter()
            .any(|m| m.subject == "Lunch on Friday?")
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(new_mail(&events), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failing_streaming_subscription_does_not_loop_passes() {
    let env = setup(true, "").await;
    let service = &env.service;
    let ews = env.ews.as_ref().unwrap();
    ews_synced(service).await;
    eventually("streaming", || async { !ews.subscriptions().is_empty() }).await;
    // Every stream is refused from now on (a proxy that does not allow it).
    ews.inject(
        nail_proto_ews::testing::InjectedFault::code(
            "GetStreamingEvents",
            "ErrorProxyRequestNotAllowed",
        )
        .times(10_000),
    );
    ews.close_streams();
    tokio::time::sleep(Duration::from_millis(500)).await;
    ews.clear_requests();
    tokio::time::sleep(Duration::from_secs(3)).await;
    let passes = ews
        .operations()
        .iter()
        .filter(|o| *o == "SyncFolderHierarchy")
        .count();
    assert!(passes <= 2, "{passes} passes in 3 s");
}

#[tokio::test(flavor = "multi_thread")]
async fn editing_an_answered_meeting_does_not_answer_again() {
    use nail_api::scheduling::{InvitationResponse, InvitationTarget};
    let env = setup(false, "").await;
    let service = &env.service;
    let review = || architecture_review(service);
    let instance = until_some("the invitation in the calendar", review).await;
    let mut events = service.subscribe();
    ok(
        service,
        Request::RespondToInvitation {
            target: InvitationTarget::Event {
                event_id: instance.event_id.clone(),
                recurrence_id: None,
            },
            response: InvitationResponse::Accept,
            comment: Some("See you there".into()),
            send: false,
            calendar_id: None,
        },
    )
    .await;
    eventually("the answer on Graph", || async {
        env.graph
            .meeting_actions()
            .iter()
            .any(|a| a.action == "accept")
    })
    .await;
    let action = env
        .graph
        .meeting_actions()
        .into_iter()
        .find(|a| a.action == "accept")
        .unwrap();
    assert_eq!(action.body["comment"], "See you there");
    assert_eq!(action.body["sendResponse"], false);
    // The answer changed the event on the server; its new version is
    // recorded with the answer (not only by a later sync), so a sync before
    // the next change is replayed does not take the answer for a server
    // edit and drop that change as a conflict.
    next_matching(&mut events, "the answer replayed", |event| match event {
        Event::PimOpStatus { status } if status.state == nail_api::OpState::Done => Some(()),
        _ => None,
    })
    .await;
    let stored = service
        .store()
        .pim_object(&nail_api::pim::PimItemRef::Event {
            event_id: instance.event_id.clone(),
        })
        .unwrap()
        .unwrap();
    let remote = stored.href.as_deref().unwrap_or_default();
    let remote = remote.split('#').next().unwrap_or(remote);
    assert_eq!(
        env.graph.event(remote).unwrap()["changeKey"].as_str(),
        stored.etag.as_deref()
    );
    // A sync keeps the answer: the server has it in the event's own
    // response, not in the user's attendee entry.
    graph_pass(&env).await;
    let Response::PimEvent { event, .. } = ok(
        service,
        Request::GetEvent {
            event_id: instance.event_id.clone(),
        },
    )
    .await
    else {
        panic!()
    };
    let me = event
        .fields
        .attendees
        .iter()
        .find(|a| a.email == "ada@contoso.example")
        .expect("the user is invited");
    assert_eq!(
        me.status,
        nail_api::pim::calendar::ParticipationStatus::Accepted
    );
    // A local edit of the own copy (categories) is an update, not a
    // second answer.
    let Response::PimEvent { event, .. } = ok(
        service,
        Request::GetEvent {
            event_id: instance.event_id.clone(),
        },
    )
    .await
    else {
        panic!()
    };
    let mut fields = event.fields.clone();
    fields.categories.push("Work".into());
    ok(
        service,
        Request::UpdateEvent {
            event_id: instance.event_id.clone(),
            scope: nail_api::pim::EditScope::default(),
            recurrence_id: None,
            fields: Box::new(fields),
            recurrence: event.recurrence.clone(),
        },
    )
    .await;
    eventually("the update on Graph", || async {
        env.graph
            .requests()
            .iter()
            .any(|r| r.method == "PATCH" && r.path.contains("/events/") && r.body.contains("Work"))
    })
    .await;
    let patch = env
        .graph
        .requests()
        .into_iter()
        .find(|r| r.method == "PATCH" && r.path.contains("/events/") && r.body.contains("Work"))
        .unwrap();
    assert!(!patch.body.contains("attendees"), "{}", patch.body);
    assert_eq!(
        env.graph
            .meeting_actions()
            .iter()
            .filter(|a| a.action == "accept")
            .count(),
        1,
        "the answer was not sent again"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ews_writes_sending_settings_and_pim() {
    let env = setup(true, "").await;
    let service = &env.service;
    let ews = env.ews.as_ref().unwrap();
    let account = || AccountId::new(EWS);
    ews_synced(service).await;
    let list = messages_in(service, EWS, FolderRole::Inbox).await;
    let numbers = by_subject(&list, "Quarterly numbers").clone();
    let password = by_subject(&list, "Password expires in 7 days").clone();

    // A category (tag) and a move replay through EWS.
    ok(
        service,
        Request::UpdateFlags {
            message_ids: vec![password.id.clone()],
            change: FlagChange {
                add_tags: vec!["Personal".into()],
                ..FlagChange::default()
            },
        },
    )
    .await;
    let inbox_id = ews.folder_id(None, "inbox").unwrap();
    eventually("the category on EWS", || async {
        ews.items_in(&inbox_id).iter().any(|i| {
            i.text("Subject") == Some("Password expires in 7 days")
                && i.props
                    .strings("Categories", "String")
                    .contains(&"Personal".to_owned())
        })
    })
    .await;
    let archive = folder_at(service, EWS, "Archive").await.unwrap();
    ok(
        service,
        Request::MoveMessages {
            message_ids: vec![numbers.id.clone()],
            target: MoveTarget::FolderId(archive.id.clone()),
        },
    )
    .await;
    let archive_remote = ews.folder_named(None, "Archive").unwrap();
    eventually("the move on EWS", || async {
        ews.items_in(&archive_remote)
            .iter()
            .any(|i| i.text("Subject") == Some("Quarterly numbers"))
    })
    .await;
    eventually("the moved message stays put", || async {
        folder_messages(service, &archive)
            .await
            .iter()
            .any(|m| m.id == numbers.id)
    })
    .await;

    // Sending goes through EWS (SendAndSaveCopy).
    let mut draft = Draft::new("ada@corp.example");
    draft.to = vec![Address {
        name: None,
        email: "bob@corp.example".into(),
    }];
    draft.subject = "Sent with EWS".into();
    draft.text = "Hello Bob".into();
    send_now(service, draft).await;
    eventually("the mail on EWS", || async {
        ews.sent()
            .iter()
            .any(|s| String::from_utf8_lossy(&s.raw).contains("Sent with EWS") && s.saved)
    })
    .await;

    // Automatic replies.
    out_until_monday(service, account()).await;
    eventually("the automatic replies on EWS", || async {
        let oof = ews.oof();
        oof.state == "Enabled" && oof.internal.contains("Out until Monday.")
    })
    .await;

    // A Nail rule placed as an inbox rule, with the folder as EWS's id.
    let mut rule = receipts_rule();
    rule.scope = vec![nail_api::rules::RuleScope::Account {
        account_id: account(),
    }];
    ok(
        service,
        Request::SaveRule {
            rule: Box::new(rule),
            position: None,
        },
    )
    .await;
    let receipts_remote = ews.folder_named(None, "Receipts").unwrap();
    eventually("the inbox rule on EWS", || async {
        ews.rules().iter().any(|r| {
            r.child_text("DisplayName") == Some("Receipts")
                && r.child("Actions")
                    .and_then(|a| a.child("MoveToFolder"))
                    .and_then(|f| f.child("FolderId"))
                    .and_then(|f| f.attr("Id"))
                    == Some(receipts_remote.as_str())
        })
    })
    .await;

    // Rooms and free/busy through GetUserAvailability.
    let Response::Rooms { rooms, .. } = ok(
        service,
        Request::FindRooms {
            account_id: account(),
            room_list: None,
            from: "2026-10-05T09:00:00Z".into(),
            to: "2026-10-05T10:00:00Z".into(),
            min_capacity: None,
            refresh: true,
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(rooms.len(), 2, "{rooms:?}");
    let Response::FreeBusy { result } = ok(
        service,
        Request::QueryFreeBusy {
            attendees: vec!["carol@corp.example".into()],
            from: "2026-10-05T00:00:00Z".into(),
            to: "2026-10-06T00:00:00Z".into(),
            identity_id: None,
            ignore_event_id: None,
        },
    )
    .await
    else {
        panic!()
    };
    assert!(
        matches!(
            result.attendees[0].source,
            nail_api::scheduling::FreeBusySource::Exchange { .. }
        ),
        "{:?}",
        result.attendees[0]
    );

    // Calendars, contacts and tasks of the EWS source.
    let source = nail_api::exchange::exchange_pim_source_id(&account());
    let calendar = || async {
        match service
            .handle(Request::ListCalendars { source_id: None })
            .await
        {
            Response::Calendars { calendars } => calendars.into_iter().find(|c| {
                c.source_id == source
                    && c.settings.name == "Calendar"
                    && c.exchange.as_ref().is_some_and(|e| e.mailbox.is_none())
            }),
            _ => None,
        }
    };
    eventually("the EWS calendar", || async { calendar().await.is_some() }).await;
    let calendar = calendar().await.unwrap();
    let board = || october(service, Some(vec![calendar.id.clone()]), "Europe/Berlin");
    eventually("the EWS events", || async {
        let list = board().await;
        list.iter().any(|i| i.title == "Team sync")
            && list.iter().any(|i| i.title == "Board review")
    })
    .await;
    eventually("the EWS contacts and tasks", || async {
        let contacts = matches!(
            service.handle(Request::ListContacts {
                address_book_ids: None,
                group_id: None,
                offset: 0,
                limit: 200,
            }).await,
            Response::Contacts { contacts, .. } if contacts.iter().any(|c| c.display_name == "Bob Builder")
        );
        let tasks = matches!(
            service.handle(Request::ListTasks { calendar_ids: None, include_completed: true }).await,
            Response::Tasks { tasks } if tasks.iter().any(|t| t.fields.title == "Submit expense report")
        );
        contacts && tasks
    })
    .await;
    // A weekly series created in Nail keeps its zone on the server
    // (StartTimeZone W. Europe, not UTC: no drift at the DST change).
    let fields = nail_api::pim::EventFields::new(
        "Weekly planning",
        nail_api::pim::PimTime::zoned("2026-10-12T09:00:00", "Europe/Berlin"),
        nail_api::pim::PimTime::zoned("2026-10-12T10:00:00", "Europe/Berlin"),
    );
    let mut weekly = nail_api::pim::RecurrenceRule::new(nail_api::pim::calendar::Frequency::Weekly);
    weekly.end = nail_api::pim::RecurrenceEnd::Count { count: 10 };
    ok(
        service,
        Request::CreateEvent {
            calendar_id: calendar.id.clone(),
            fields: Box::new(fields),
            recurrence: Some(nail_api::pim::Recurrence::rule(weekly)),
        },
    )
    .await;
    let calendar_remote = ews.folder_id(None, "calendar").unwrap();
    eventually("the series on EWS", || async {
        ews.items_in(&calendar_remote)
            .iter()
            .any(|i| i.text("Subject") == Some("Weekly planning"))
    })
    .await;
    let series = ews
        .items_in(&calendar_remote)
        .into_iter()
        .find(|i| i.text("Subject") == Some("Weekly planning"))
        .unwrap();
    assert_eq!(
        series
            .props
            .child("StartTimeZone")
            .and_then(|z| z.attr("Id")),
        Some("W. Europe Standard Time")
    );
    assert!(
        series
            .text("Start")
            .is_some_and(|s| s.starts_with("2026-10-12T07:00:00")),
        "{:?}",
        series.text("Start")
    );
    // An invitation is answered through the meeting API, with the comment.
    let instance = board()
        .await
        .into_iter()
        .find(|i| i.title == "Board review")
        .unwrap();
    ok(
        service,
        Request::RespondToInvitation {
            target: nail_api::scheduling::InvitationTarget::Event {
                event_id: instance.event_id.clone(),
                recurrence_id: None,
            },
            response: nail_api::scheduling::InvitationResponse::Tentative,
            comment: Some("Might be late".into()),
            send: true,
            calendar_id: None,
        },
    )
    .await;
    eventually("the answer on EWS", || async {
        ews.meeting_messages().iter().any(|m| {
            m.kind == "Tentative"
                && m.subject.contains("Board review")
                && m.comment.as_deref() == Some("Might be late")
        })
    })
    .await;
}

/// P3 (ADR 0164): a mail action on several messages replays as grouped
/// engine calls — Graph `$batch` parts, one EWS `UpdateItem` / `MoveItem`
/// for the set — and its undo puts every message back.
#[tokio::test(flavor = "multi_thread")]
async fn mail_actions_go_out_as_graph_batches_and_ews_multi_item_requests() {
    let env = setup(true, "").await;
    let service = &env.service;
    eventually("both inboxes", || async {
        messages_in(service, GRAPH, FolderRole::Inbox).await.len() == 2
            && messages_in(service, EWS, FolderRole::Inbox).await.len() >= 3
    })
    .await;
    let apply = |targets: Vec<nail_api::MessageTarget>, action: nail_api::MailAction| async move {
        match ok(service, Request::ApplyMailAction { targets, action }).await {
            Response::MailActionQueued { result } => result,
            other => panic!("unexpected {other:?}"),
        }
    };
    let targets = |list: &[MessageSummary]| -> Vec<nail_api::MessageTarget> {
        list.iter()
            .map(|m| nail_api::MessageTarget::message(m.id.clone()))
            .collect()
    };

    // Graph: both inbox messages into Receipts as parts of one $batch.
    let receipts = folder_at(service, GRAPH, "Inbox/Receipts").await.unwrap();
    let receipts_remote = remote_folder(&env.graph, "Receipts");
    let inbox_remote = env.graph.folder_id(None, "inbox");
    env.graph.clear_requests();
    let moved = apply(
        targets(&messages_in(service, GRAPH, FolderRole::Inbox).await),
        nail_api::MailAction::Move {
            target: MoveTarget::FolderId(receipts.id.clone()),
        },
    )
    .await;
    assert_eq!(moved.message_ids.len(), 2);
    eventually("both moved on Graph", || async {
        env.graph.messages_in(None, &inbox_remote).is_empty()
            && env.graph.messages_in(None, &receipts_remote).len() >= 2
    })
    .await;
    let parts = env
        .graph
        .requests()
        .iter()
        .filter(|r| r.in_batch && r.path.ends_with("/move"))
        .count();
    assert_eq!(parts, 2, "{:?}", env.graph.requests());
    ok(
        service,
        Request::UndoMailAction {
            batch_id: moved.batch_id.unwrap(),
        },
    )
    .await;
    eventually("both back in the Graph inbox", || async {
        env.graph.messages_in(None, &inbox_remote).len() == 2
    })
    .await;

    // EWS: the unread inbox read with one UpdateItem, unread again with
    // its undo.
    let ews = env.ews.as_ref().unwrap();
    let ews_inbox = ews.folder_id(None, "inbox").unwrap();
    let list = messages_in(service, EWS, FolderRole::Inbox).await;
    let unread: Vec<MessageSummary> = list.iter().filter(|m| !m.flags.seen).cloned().collect();
    assert!(unread.len() >= 2, "{list:?}");
    let read_on_server = || {
        ews.items_in(&ews_inbox)
            .iter()
            .filter(|i| i.text("IsRead") == Some("true"))
            .count()
    };
    let read_before = read_on_server();
    ews.clear_requests();
    let marked = apply(
        targets(&unread),
        nail_api::MailAction::MarkRead { read: true },
    )
    .await;
    eventually("read on EWS", || async {
        read_on_server() == read_before + unread.len()
    })
    .await;
    let updates = ews
        .operations()
        .iter()
        .filter(|o| *o == "UpdateItem")
        .count();
    assert_eq!(updates, 1, "{:?}", ews.operations());
    ok(
        service,
        Request::UndoMailAction {
            batch_id: marked.batch_id.unwrap(),
        },
    )
    .await;
    eventually("unread again on EWS", || async {
        read_on_server() == read_before
    })
    .await;
}

/// P3 review: EWS gives a moved item a new id. An undo queued while the
/// forward move is still on its way (here: the server is busy for a
/// moment) must move the item back by its new id — not report the old one
/// as gone and leave the message in the target folder on the server.
#[tokio::test(flavor = "multi_thread")]
async fn an_ews_undo_queued_before_the_move_replayed_uses_the_new_item_id() {
    let env = setup(true, "").await;
    let service = &env.service;
    ews_synced(service).await;
    let ews = env.ews.as_ref().unwrap();
    let inbox_remote = ews.folder_id(None, "inbox").unwrap();
    let archive = folder_at(service, EWS, "Archive").await.unwrap();
    let archive_remote = ews.folder_named(None, "Archive").unwrap();
    let message = messages_in(service, EWS, FolderRole::Inbox)
        .await
        .into_iter()
        .next()
        .unwrap();
    let subject = message.subject.clone();
    let on_server = |folder: &str| {
        ews.items_in(folder)
            .iter()
            .any(|i| i.text("Subject") == Some(subject.as_str()))
    };
    assert!(on_server(&inbox_remote));
    // The move waits for the busy server, so the undo is queued before
    // the forward move knows the item's new id.
    ews.inject(nail_proto_ews::testing::InjectedFault::busy(
        Some("MoveItem"),
        1500,
    ));
    let moved = match ok(
        service,
        Request::ApplyMailAction {
            targets: vec![nail_api::MessageTarget::message(message.id.clone())],
            action: nail_api::MailAction::Move {
                target: MoveTarget::FolderId(archive.id.clone()),
            },
        },
    )
    .await
    {
        Response::MailActionQueued { result } => result,
        other => panic!("unexpected {other:?}"),
    };
    ok(
        service,
        Request::UndoMailAction {
            batch_id: moved.batch_id.unwrap(),
        },
    )
    .await;
    eventually("the forward move and its undo replayed", || async {
        ews.operations().iter().filter(|o| *o == "MoveItem").count() >= 2
            && service.store().pending_op_count().unwrap() == 0
    })
    .await;
    assert!(on_server(&inbox_remote), "back in the inbox on the server");
    assert!(!on_server(&archive_remote));
    assert!(
        messages_in(service, EWS, FolderRole::Inbox)
            .await
            .iter()
            .any(|m| m.subject == subject),
        "and locally"
    );
}

/// ADR 0196: folders of a Graph account are created, renamed, moved and
/// deleted on the server; ids stay (they come from the server's ids).
#[tokio::test]
async fn graph_folders_are_created_renamed_moved_and_deleted() {
    let env = setup(false, "").await;
    graph_synced(&env.service).await;
    let path_of = |name: &str| {
        env.graph
            .with_mailbox(None, |m, _| m.folders.values().any(|f| f.name == name))
    };
    ok(
        &env.service,
        Request::CreateFolder {
            account_id: AccountId::new(GRAPH),
            parent_id: None,
            name: "Clients".into(),
        },
    )
    .await;
    eventually("the new folder", || async {
        folder_at(&env.service, GRAPH, "Clients").await.is_some()
    })
    .await;
    assert!(path_of("Clients"));
    let clients = folder_at(&env.service, GRAPH, "Clients").await.unwrap();
    ok(
        &env.service,
        Request::RenameFolder {
            folder_id: clients.id.clone(),
            name: "Customers".into(),
        },
    )
    .await;
    eventually("renamed", || async {
        folder_at(&env.service, GRAPH, "Customers")
            .await
            .is_some_and(|f| f.id == clients.id)
    })
    .await;
    let inbox = folder_at(&env.service, GRAPH, "Inbox").await.unwrap();
    ok(
        &env.service,
        Request::MoveFolder {
            folder_id: clients.id.clone(),
            parent_id: Some(inbox.id.clone()),
        },
    )
    .await;
    eventually("moved below the inbox", || async {
        folder_at(&env.service, GRAPH, "Inbox/Customers")
            .await
            .is_some_and(|f| f.id == clients.id)
    })
    .await;
    ok(
        &env.service,
        Request::DeleteFolder {
            folder_id: clients.id.clone(),
            permanent: true,
        },
    )
    .await;
    eventually("deleted", || async {
        !folders(&env.service, GRAPH)
            .await
            .iter()
            .any(|f| f.id == clients.id)
    })
    .await;
    assert!(!path_of("Customers"));
    // Well-known folders stay as they are.
    let refused = env
        .service
        .handle(Request::RenameFolder {
            folder_id: inbox.id.clone(),
            name: "Post".into(),
        })
        .await;
    assert!(
        matches!(&refused, Response::Error { localized: Some(l), .. }
            if l.id == "folder-issue-system-folder"),
        "{refused:?}"
    );
}

/// The listing tests' wait fails, rather than hangs, when the engine keeps
/// requesting without ever finishing (R8 review): progress resets the
/// stall time-out, but not the overall bound.
#[tokio::test(start_paused = true)]
#[should_panic(expected = "although progressing")]
async fn a_wait_on_endless_progress_still_ends() {
    let requests = std::sync::atomic::AtomicUsize::new(0);
    eventually_progressing(
        "a listing that never ends",
        || requests.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        || async { false },
    )
    .await;
}

/// R14 (ADR 0278): the snooze sweep deletes the categories of wake times
/// more than a day past that no message carries; a category a message
/// still carries, and one of a recent wake time, stay. A delete that finds
/// its category gone (another installation's clean-up; here the first
/// `DELETE` answers 404) is done, not failed.
#[tokio::test(flavor = "multi_thread")]
async fn empty_wake_time_categories_are_deleted() {
    let now = chrono::Utc::now().timestamp();
    let until = nail_api::triage::snooze_until_keyword;
    let (old, older, carried, recent) = (
        until(now - 3 * 86_400),
        until(now - 4 * 86_400),
        until(now - 2 * 86_400),
        until(now - 3600),
    );
    let env = setup_with(false, "", |graph, _| {
        graph.with_mailbox(None, |m, ids| {
            for name in [&old, &older, &carried, &recent] {
                m.categories.push(serde_json::json!({
                    "id": ids.make("cat"),
                    "displayName": name,
                    "color": "preset0",
                }));
            }
            let inbox = m
                .folders
                .values()
                .find(|f| f.name == "Inbox")
                .map(|f| f.id.clone())
                .unwrap();
            let message = m
                .messages
                .values_mut()
                .find(|msg| msg.folder == inbox)
                .unwrap();
            message.categories.push(carried.clone());
        });
        graph.inject(
            InjectedError::not_found()
                .method("DELETE")
                .on("masterCategories/"),
        );
    })
    .await;
    graph_synced(&env.service).await;
    let on_server = |name: &str| has_category(&env.graph, name);
    let listed = || category_names(&env.service);
    eventually(
        "both empty old wake-time categories are deleted",
        || async {
            let names = listed().await;
            !names.contains(&old) && !names.contains(&older)
        },
    )
    .await;
    let failed = || {
        env.service
            .store()
            .failed_exchange_op_count(&AccountId::new(GRAPH))
            .unwrap()
    };
    // One delete went through; the other found its category "gone".
    eventually("the deletes replayed", || async {
        on_server(&old) != on_server(&older)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(on_server(&carried), "a message carries it");
    assert!(on_server(&recent), "within the grace");
    assert!(listed().await.contains(&carried));
    assert_eq!(failed(), 0, "a delete of a category already gone is done");
    env.service.shutdown().await;
}

/// The snoozes `service` lists: `(subject, wake folder)`.
async fn snoozed_subjects(service: &Service) -> Vec<(String, nail_api::FolderId)> {
    match ok(service, Request::ListSnoozed { account_id: None }).await {
        Response::Snoozed { messages } => messages
            .into_iter()
            .map(|s| (s.message.subject, s.wake_folder_id))
            .collect(),
        other => panic!("unexpected {other:?}"),
    }
}

/// Every queued write of `service` replayed, none failed.
async fn queue_settled(service: &Service) {
    eventually("the queue is replayed", || async {
        service.store().pending_op_count().unwrap() == 0
    })
    .await;
    let failed = service
        .store()
        .list_ops(Some(nail_store::OpState::Failed))
        .unwrap();
    assert!(failed.is_empty(), "failed operations: {failed:?}");
}

/// The subjects of the messages in the server's folder `remote` of
/// `account` (Graph or EWS).
fn server_subjects(env: &Env, account: &str, remote: &str) -> Vec<String> {
    let subject = |raw: &[u8]| {
        String::from_utf8_lossy(raw)
            .lines()
            .find_map(|l| l.strip_prefix("Subject: ").map(str::to_owned))
            .unwrap_or_default()
    };
    if account == GRAPH {
        env.graph
            .messages_in(None, remote)
            .iter()
            .map(|m| subject(&m.raw))
            .collect()
    } else {
        let ews = env.ews.as_ref().unwrap();
        ews.items_in(remote)
            .iter()
            .filter_map(|i| i.mime.as_deref().map(subject))
            .collect()
    }
}

/// The hidden top-level folders of the account's server mailbox:
/// `(remote id, name)`.
fn server_hidden_folders(env: &Env, account: &str) -> Vec<(String, String)> {
    if account == GRAPH {
        env.graph.with_mailbox(None, |mb, _| {
            mb.folders
                .values()
                .filter(|f| f.hidden)
                .map(|f| (f.id.clone(), f.name.clone()))
                .collect()
        })
    } else {
        env.ews
            .as_ref()
            .unwrap()
            .mailbox(None)
            .unwrap()
            .folders
            .into_iter()
            .filter(|f| f.hidden)
            .map(|f| (f.id, f.name))
            .collect()
    }
}

/// The remote id of the server's Inbox of `account`.
fn server_inbox(env: &Env, account: &str) -> String {
    if account == GRAPH {
        env.graph.folder_id(None, "inbox")
    } else {
        env.ews.as_ref().unwrap().folder_id(None, "inbox").unwrap()
    }
}

/// R15 (ADR 0281): snoozing Exchange mail (Graph and EWS) creates the
/// hidden Snoozed folder on the server and moves the mail there; another
/// installation shares that folder and follows the snooze; unsnoozing
/// brings the mail back to the server's Inbox.
#[tokio::test(flavor = "multi_thread")]
async fn exchange_mail_is_snoozed_into_a_shared_hidden_folder_and_back() {
    let env = setup(true, "").await;
    let service = &env.service;
    graph_synced(service).await;
    ews_synced(service).await;
    let until = (chrono::Utc::now() + chrono::Duration::hours(1)).to_rfc3339();
    for account in [GRAPH, EWS] {
        let inbox = common::folder(service, account, FolderRole::Inbox)
            .await
            .unwrap();
        let message = folder_messages(service, &inbox).await.remove(0);
        let answer = ok(
            service,
            Request::SnoozeMessages {
                message_ids: vec![message.id.clone()],
                until: until.clone(),
                wake_folder_id: None,
            },
        )
        .await;
        assert!(matches!(answer, Response::Queued { .. }), "{answer:?}");
        queue_settled(service).await;
        let hidden = server_hidden_folders(&env, account);
        assert_eq!(hidden.len(), 1, "{account}: one hidden folder {hidden:?}");
        let (remote, name) = hidden[0].clone();
        assert_eq!(name, "Snoozed");
        assert_eq!(
            server_subjects(&env, account, &remote),
            std::slice::from_ref(&message.subject),
            "{account}: hidden on the server"
        );
        assert!(
            !server_subjects(&env, account, &server_inbox(&env, account))
                .contains(&message.subject)
        );
        assert!(
            !folders(service, account)
                .await
                .iter()
                .any(|f| f.path == "Snoozed"),
            "{account}: not listed"
        );
        // Later passes keep the folder and the snooze.
        ok(
            service,
            Request::SyncNow {
                account_id: Some(AccountId::new(account)),
            },
        )
        .await;
        assert!(
            snoozed_subjects(service)
                .await
                .contains(&(message.subject.clone(), inbox.id.clone()))
        );
    }

    // Another installation finds the hidden folders and follows both
    // snoozes, without a folder of its own.
    let other = env.another_installation();
    let b = &other.service;
    eventually("B follows both snoozes", || async {
        snoozed_subjects(b).await.len() == 2
    })
    .await;
    for account in [GRAPH, EWS] {
        assert_eq!(
            server_hidden_folders(&env, account).len(),
            1,
            "{account}: shared"
        );
    }
    b.shutdown().await;
    drop(other);

    // Unsnoozed: back in the server's Inbox, the hidden folder empty.
    let snoozed: Vec<nail_api::MessageId> =
        match ok(service, Request::ListSnoozed { account_id: None }).await {
            Response::Snoozed { messages } => messages.into_iter().map(|s| s.message.id).collect(),
            other => panic!("unexpected {other:?}"),
        };
    ok(
        service,
        Request::UnsnoozeMessages {
            message_ids: snoozed,
        },
    )
    .await;
    queue_settled(service).await;
    for account in [GRAPH, EWS] {
        let (remote, _) = server_hidden_folders(&env, account).remove(0);
        assert!(
            server_subjects(&env, account, &remote).is_empty(),
            "{account}"
        );
    }
    assert_eq!(snoozed_subjects(service).await, Vec::new());
}

/// ADR 0285: Exchange writes the server refused count as failed writes;
/// Retry sends them again and shows them meanwhile, Dismiss ends with what
/// the server has.
#[tokio::test(flavor = "multi_thread")]
async fn failed_exchange_writes_are_counted_retried_and_dismissed() {
    let env = setup(false, "").await;
    let service = &env.service;
    let account = || AccountId::new(GRAPH);
    let names = || category_names(service);
    let on_server = |name: &str| has_category(&env.graph, name);
    let refuse = |method: &str, path: &str| {
        env.graph
            .inject(InjectedError::access_denied().method(method).on(path));
    };
    graph_synced(service).await;
    eventually("the categories", || async { names().await.len() == 3 }).await;

    // A category: refused twice, then taken.
    refuse("POST", "masterCategories");
    ok(
        service,
        Request::CreateExchangeCategory {
            account_id: account(),
            settings: ExchangeCategorySettings::named("Blue"),
        },
    )
    .await;
    let failure = until_queued(service, 0, 1).await.unwrap();
    assert_eq!(failure.queue, WriteQueue::Exchange);
    assert_eq!(failure.code, nail_api::ErrorCode::Forbidden);
    assert!(failure.localized.is_some(), "{failure:?}");
    assert!(!names().await.contains(&"Blue".to_owned()));
    refuse("POST", "masterCategories");
    retry_fails_again(service, &failure).await;
    let one = Request::RetryOp {
        op_id: failure.op_id,
    };
    ok(service, one).await;
    until_queued(service, 0, 0).await;
    assert!(on_server("Blue"));
    assert!(names().await.contains(&"Blue".to_owned()));

    // Focused Inbox: back where the server has it as soon as it failed.
    let inference = |subject: &'static str| async move {
        let list = messages_in(service, GRAPH, FolderRole::Inbox).await;
        let message = by_subject(&list, subject);
        message.exchange.as_ref().unwrap().inference
    };
    let subject = "Fabrikam newsletter, October";
    let list = messages_in(service, GRAPH, FolderRole::Inbox).await;
    let news = by_subject(&list, subject).id.clone();
    assert_eq!(
        inference(subject).await,
        Some(InferenceClassification::Other)
    );
    refuse("PATCH", "/messages/");
    ok(
        service,
        Request::ClassifyFocused {
            message_ids: vec![news],
            classification: InferenceClassification::Focused,
            always: false,
        },
    )
    .await;
    until_queued(service, 0, 1).await;
    assert_eq!(
        inference(subject).await,
        Some(InferenceClassification::Other)
    );
    dismiss_failed(service).await;
    until_queued(service, 0, 0).await;

    // Automatic replies: Dismiss reads the server's again.
    let internal_reply = || async {
        let request = Request::GetAutomaticReplies {
            account_id: account(),
        };
        match ok(service, request).await {
            Response::AutomaticReplies { replies, .. } => replies.settings.internal_reply,
            other => panic!("{other:?}"),
        }
    };
    eventually("the automatic replies", || async {
        internal_reply().await.contains("conference")
    })
    .await;
    refuse("PATCH", "mailboxSettings");
    out_until_monday(service, account()).await;
    until_queued(service, 0, 1).await;
    dismiss_failed(service).await;
    eventually("the server's automatic replies", || async {
        internal_reply().await.contains("conference")
    })
    .await;
    until_queued(service, 0, 0).await;
}

/// The category names Nail lists.
async fn category_names(service: &Service) -> Vec<String> {
    let account_id = AccountId::new(GRAPH);
    match service
        .handle(Request::ListExchangeCategories { account_id })
        .await
    {
        Response::ExchangeCategories { categories, .. } => {
            categories.into_iter().map(|c| c.name).collect()
        }
        other => panic!("{other:?}"),
    }
}

/// Whether the server has a category `name`.
fn has_category(graph: &MockGraphServer, name: &str) -> bool {
    graph.with_mailbox(None, |m, _| {
        m.categories.iter().any(|c| c["displayName"] == name)
    })
}
