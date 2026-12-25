//! Gmail accounts end to end through the core (M3b WP85, ADR 0070): the
//! Gmail API engine against the mock Gmail server (OAuth2 tokens from the
//! mock authorization server): full sync with folders from labels, user
//! labels as tags, categories (`category:` search), flag / tag / move
//! replay, sending through the API, server-side changes picked up by
//! history polling, history expiry, the label queue, `TestAccount`.

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
use common::{
    TIMEOUT, api_service, dismiss_failed, eventually, messages_in, mock_oauth, oauth_provider, ok,
    retry_failed, retry_fails_again, until_queued,
};
use nail_core::testing::TempService;

use std::time::Duration;

use nail_api::accounts::{AccountsConfig, SecretKind};
use nail_api::gmail::{GmailCategory, GmailLabelKind, GmailLabelSettings, GmailLabelSync};
use nail_api::{
    AccountId, AccountState, Address, Draft, Event, FlagChange, FolderRole, MessageSummary,
    MoveTarget, Request, Response, SearchQuery, WriteQueue,
};
use nail_core::Service;
use nail_proto_gmail::testing::{InjectedError, MockGmailServer};
use nail_testkit_net::MockOAuthServer;

const ACCOUNT: &str = "gm";

struct Env {
    service: Service,
    gmail: MockGmailServer,
    _oauth: MockOAuthServer,
    _temp: TempService,
}

async fn setup() -> Env {
    let gmail = MockGmailServer::start_demo().await.unwrap();
    let oauth = mock_oauth(&[("refresh-gm", "ada@gmail.example", "mail")]).await;
    let temp = api_service(
        &format!(
            r#"{provider}account "{ACCOUNT}" email="ada@gmail.example" name="Gmail" {{
    gmail host="127.0.0.1" port={port} tls="plaintext" poll-interval=10 max-poll-interval=10 {{
        auth "oauth2" provider="mockg"
    }}
}}
"#,
            provider = oauth_provider("mockg", &oauth, "mail"),
            port = gmail.addr().port(),
        ),
        &[(ACCOUNT, SecretKind::OAuth2, "refresh-gm")],
    );
    Env {
        service: temp.service.clone(),
        gmail,
        _oauth: oauth,
        _temp: temp,
    }
}

async fn messages(service: &Service, role: FolderRole) -> Vec<MessageSummary> {
    messages_in(service, ACCOUNT, role).await
}

/// The account's status.
async fn state(service: &Service) -> AccountState {
    match service.handle(Request::ListAccountStatuses).await {
        Response::AccountStatuses { statuses } => statuses
            .into_iter()
            .find(|s| s.account_id.as_str() == ACCOUNT)
            .map_or(AccountState::Connecting, |s| s.state),
        other => panic!("unexpected {other:?}"),
    }
}

/// Waits for the end of the first sync pass. Messages show up while the
/// pass still runs (they are stored as they are listed), so their count
/// alone does not say the pass is done: the engine reports `Online` only
/// after the whole pass (labels, every folder) succeeded (WP175).
async fn synced(env: &Env) {
    eventually("the first Gmail sync", || async {
        state(&env.service).await == AccountState::Online
            && messages(&env.service, FolderRole::Inbox).await.len() >= 4
    })
    .await;
}

fn by_subject<'a>(list: &'a [MessageSummary], subject: &str) -> &'a MessageSummary {
    list.iter()
        .find(|m| m.subject.contains(subject))
        .unwrap_or_else(|| panic!("no message {subject:?} in {list:?}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_syncs_folders_labels_and_categories() {
    let env = setup().await;
    synced(&env).await;
    let statuses = env.service.handle(Request::ListAccountStatuses).await;
    let Response::AccountStatuses { statuses } = statuses else {
        panic!("{statuses:?}");
    };
    assert_eq!(statuses[0].state, AccountState::Online);

    let inbox = messages(&env.service, FolderRole::Inbox).await;
    let lunch = by_subject(&inbox, "Lunch on Friday");
    assert!(!lunch.flags.seen);
    let gmail = lunch.gmail.as_ref().expect("Gmail data on the summary");
    assert_eq!(gmail.gmail_id, "18c0000000000001");
    // Sent, archive (a starred message with a user label = tag).
    let sent = messages(&env.service, FolderRole::Sent).await;
    assert!(sent.iter().any(|m| m.subject.contains("Re: Lunch")));
    let archive = messages(&env.service, FolderRole::Archive).await;
    let notes = by_subject(&archive, "Analytical engine");
    assert!(notes.flags.flagged);
    assert_eq!(notes.tags, ["Work/Projects"]);
    assert_eq!(
        notes.gmail.as_ref().unwrap().category,
        Some(GmailCategory::Updates)
    );

    // Labels with counts; user labels carry their tag.
    let Response::GmailLabels { labels, .. } = ok(
        &env.service,
        Request::ListGmailLabels {
            account_id: AccountId::new(ACCOUNT),
        },
    )
    .await
    else {
        panic!()
    };
    let work = labels
        .iter()
        .find(|l| l.name == "Work/Projects")
        .expect("user label");
    assert_eq!(work.kind, GmailLabelKind::User);
    assert_eq!(work.tag.as_deref(), Some("Work/Projects"));
    assert_eq!(work.total, 1);
    assert!(labels.iter().any(|l| l.kind == GmailLabelKind::System));

    // Categories are a search field (local index, M3b).
    let Response::SearchResults { hits, .. } = ok(
        &env.service,
        Request::Search {
            query: SearchQuery {
                text: "category:social".into(),
                account_id: Some(AccountId::new(ACCOUNT)),
                folder_id: None,
                offset: 0,
                limit: 50,
                sort: nail_api::search::SearchSort::default(),
            },
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(hits[0].message.subject.contains("Charles mentioned you"));
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_writes_replay_as_label_changes_and_mail_is_sent_through_the_api() {
    let env = setup().await;
    synced(&env).await;
    let inbox = messages(&env.service, FolderRole::Inbox).await;
    let lunch = by_subject(&inbox, "Lunch on Friday").clone();
    let sale = by_subject(&inbox, "Autumn sale").clone();

    // Read + a new tag (creates the label on the server).
    ok(
        &env.service,
        Request::UpdateFlags {
            message_ids: vec![lunch.id.clone()],
            change: FlagChange {
                seen: Some(true),
                add_tags: vec!["Friends".into()],
                ..FlagChange::default()
            },
        },
    )
    .await;
    eventually("the read flag and the new label reach Gmail", || async {
        let labels = env.gmail.labels_of("18c0000000000001");
        let has_friends = env
            .gmail
            .labels()
            .iter()
            .any(|l| l.name == "Friends" && labels.contains(&l.id));
        !labels.iter().any(|l| l == "UNREAD") && has_friends
    })
    .await;

    // Archive: INBOX goes.
    ok(
        &env.service,
        Request::MoveMessages {
            message_ids: vec![sale.id.clone()],
            target: MoveTarget::Role(FolderRole::Archive),
        },
    )
    .await;
    eventually("the archive reaches Gmail", || async {
        !env.gmail
            .labels_of("18c0000000000003")
            .iter()
            .any(|l| l == "INBOX")
    })
    .await;
    // The next history poll keeps it archived (stored once, moved).
    env.service
        .handle(Request::SyncNow {
            account_id: Some(AccountId::new(ACCOUNT)),
        })
        .await;
    eventually("the archived message stays in the archive", || async {
        let archive = messages(&env.service, FolderRole::Archive).await;
        archive.iter().any(|m| m.id == sale.id)
    })
    .await;
    assert!(
        !messages(&env.service, FolderRole::Inbox)
            .await
            .iter()
            .any(|m| m.id == sale.id)
    );

    // Sending goes through messages.send (no SMTP server configured).
    let mut draft = Draft::new("ada@gmail.example");
    draft.to = vec![Address {
        name: None,
        email: "grace@example.org".into(),
    }];
    draft.subject = "Sent through the Gmail API".into();
    draft.text = "Hello".into();
    let Response::DraftSaved { draft_id } = ok(&env.service, Request::SaveDraft { draft }).await
    else {
        panic!()
    };
    ok(
        &env.service,
        Request::SendDraft {
            draft_id,
            delay_secs: Some(0),
            send_at: None,
            crypto: None,
            expected_revision: None,
        },
    )
    .await;
    eventually("Gmail received the sent message", || async {
        env.gmail
            .sent()
            .iter()
            .any(|raw| String::from_utf8_lossy(raw).contains("Sent through the Gmail API"))
    })
    .await;
    // Gmail files it in Sent; the next poll brings it (no local copy).
    env.service
        .handle(Request::SyncNow {
            account_id: Some(AccountId::new(ACCOUNT)),
        })
        .await;
    eventually("the sent message shows in Sent once", || async {
        messages(&env.service, FolderRole::Sent)
            .await
            .iter()
            .filter(|m| m.subject == "Sent through the Gmail API")
            .count()
            == 1
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn server_side_changes_arrive_by_history_and_expiry_resyncs() {
    let env = setup().await;
    synced(&env).await;
    let mut events = env.service.subscribe();
    let id = env.gmail.deliver(
        b"From: Grace Hopper <grace@example.org>\r\nTo: ada@gmail.example\r\nSubject: Compiler news\r\nDate: Thu, 01 Oct 2026 12:00:00 +0000\r\nMessage-ID: <compiler@example.org>\r\n\r\nA-0 works.\r\n",
        &["INBOX", "UNREAD", "CATEGORY_PERSONAL"],
    );
    env.service
        .handle(Request::SyncNow {
            account_id: Some(AccountId::new(ACCOUNT)),
        })
        .await;
    eventually("the new message arrives", || async {
        messages(&env.service, FolderRole::Inbox)
            .await
            .iter()
            .any(|m| m.subject == "Compiler news")
    })
    .await;
    // Announced as new mail (rules, notifications).
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    loop {
        let event = tokio::time::timeout_at(deadline, events.recv())
            .await
            .expect("NewMail in time")
            .unwrap();
        if let Event::NewMail { message_ids, .. } = event {
            assert_eq!(message_ids.len(), 1);
            break;
        }
    }
    // A label change on the server (starred, read).
    env.gmail.modify(&id, &["STARRED"], &["UNREAD"]);
    env.service
        .handle(Request::SyncNow {
            account_id: Some(AccountId::new(ACCOUNT)),
        })
        .await;
    eventually("the server's flags arrive", || async {
        messages(&env.service, FolderRole::Inbox)
            .await
            .iter()
            .any(|m| m.subject == "Compiler news" && m.flags.flagged && m.flags.seen)
    })
    .await;
    // Deleted on the server, and the history expires: a full resync
    // merges (the deleted message goes, the rest stays).
    env.gmail.delete(&id);
    env.gmail.expire_history();
    env.service
        .handle(Request::SyncNow {
            account_id: Some(AccountId::new(ACCOUNT)),
        })
        .await;
    eventually("the resync removes the deleted message", || async {
        let inbox = messages(&env.service, FolderRole::Inbox).await;
        !inbox.iter().any(|m| m.subject == "Compiler news")
            && inbox.iter().any(|m| m.subject.contains("Lunch on Friday"))
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn labels_are_created_renamed_and_deleted_through_the_queue() {
    let env = setup().await;
    synced(&env).await;
    let account = AccountId::new(ACCOUNT);
    let Response::GmailLabelSaved { label, op_ids } = ok(
        &env.service,
        Request::CreateGmailLabel {
            account_id: account.clone(),
            settings: GmailLabelSettings::named("Travel"),
        },
    )
    .await
    else {
        panic!()
    };
    assert!(label.id.as_str().starts_with("local-"));
    assert_eq!(op_ids.len(), 1);
    eventually("the label is created on the server", || async {
        env.gmail.labels().iter().any(|l| l.name == "Travel")
    })
    .await;
    // Duplicates and invalid names are refused with their texts.
    let refused = env
        .service
        .handle(Request::CreateGmailLabel {
            account_id: account.clone(),
            settings: GmailLabelSettings::named("travel"),
        })
        .await;
    let Response::Error { localized, .. } = refused else {
        panic!("{refused:?}")
    };
    assert_eq!(
        localized.as_ref().map(|l| l.id.as_str()),
        Some("gmail-label-issue-duplicate-name")
    );

    // The server id replaced the local one; rename it.
    let server_id = until_label(&env, "Travel").await;
    ok(
        &env.service,
        Request::UpdateGmailLabel {
            account_id: account.clone(),
            label_id: server_id.clone(),
            settings: GmailLabelSettings::named("Trips"),
        },
    )
    .await;
    eventually("the rename reaches the server", || async {
        env.gmail.labels().iter().any(|l| l.name == "Trips")
    })
    .await;
    ok(
        &env.service,
        Request::DeleteGmailLabel {
            account_id: account.clone(),
            label_id: server_id,
        },
    )
    .await;
    eventually("the label is deleted on the server", || async {
        !env.gmail.labels().iter().any(|l| l.name == "Trips")
    })
    .await;
    // Other accounts are refused.
    let other = env
        .service
        .handle(Request::ListGmailLabels {
            account_id: AccountId::new("nope"),
        })
        .await;
    assert!(matches!(other, Response::Error { .. }));
}

async fn until_label(env: &Env, name: &str) -> nail_api::GmailLabelId {
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    loop {
        if let Response::GmailLabels { labels, .. } = env
            .service
            .handle(Request::ListGmailLabels {
                account_id: AccountId::new(ACCOUNT),
            })
            .await
            && let Some(label) = labels
                .iter()
                .find(|l| l.name == name && !l.id.as_str().starts_with("local-"))
        {
            return label.id.clone();
        }
        assert!(tokio::time::Instant::now() < deadline, "label {name}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_account_reads_the_gmail_profile() {
    let env = setup().await;
    let config: AccountsConfig = match env.service.handle(Request::GetAccountsConfig).await {
        Response::AccountsConfig { config } => config,
        other => panic!("{other:?}"),
    };
    let account = config.accounts[0].clone();
    let Response::AccountTested { result } = env
        .service
        .handle(Request::TestAccount {
            config: Box::new(account),
            secrets: Vec::new(),
        })
        .await
    else {
        panic!()
    };
    assert_eq!(result.incoming.error, None, "{:?}", result.incoming);
    assert_eq!(result.incoming.capabilities, ["gmail:ada@gmail.example"]);
    assert!(result.outgoing.is_none());
}

/// An iMIP invitation from Grace to the Gmail user.
fn gmail_invitation(uid: &str, subject: &str) -> Vec<u8> {
    format!(
        "From: Grace Hopper <grace@example.org>\r\nTo: ada@gmail.example\r\nSubject: {subject}\r\n\
         Date: Thu, 01 Oct 2026 12:00:00 +0000\r\nMessage-ID: <{uid}>\r\nMIME-Version: 1.0\r\n\
         Content-Type: text/calendar; method=REQUEST; charset=utf-8\r\n\r\n\
         BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\nMETHOD:REQUEST\r\nBEGIN:VEVENT\r\n\
         UID:{uid}\r\nDTSTAMP:20261001T080000Z\r\nSEQUENCE:0\r\nDTSTART:20261005T090000Z\r\n\
         DTEND:20261005T100000Z\r\nSUMMARY:{subject}\r\nORGANIZER:mailto:grace@example.org\r\n\
         ATTENDEE;RSVP=TRUE:mailto:ada@gmail.example\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
    )
    .into_bytes()
}

async fn invitation_event(env: &Env, message: &MessageSummary) -> Option<nail_api::EventId> {
    match ok(
        &env.service,
        Request::GetInvitation {
            message_id: message.id.clone(),
        },
    )
    .await
    {
        Response::Invitation {
            invitation: Some(card),
        } => card.event_id,
        other => panic!("no card: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_inbox_mail_counts_as_arriving() {
    // Review M3b: new Gmail mail in Sent, Spam or Trash ran through the
    // arrival rules and iTIP processing.
    let env = setup().await;
    synced(&env).await;
    env.gmail.deliver(
        &gmail_invitation("sent-1@example.org", "Copy in Sent"),
        &["SENT"],
    );
    env.gmail.deliver(
        &gmail_invitation("trash-1@example.org", "Copy in Trash"),
        &["TRASH"],
    );
    env.gmail.deliver(
        &gmail_invitation("inbox-1@example.org", "Invitation in the inbox"),
        &["INBOX", "UNREAD"],
    );
    env.service
        .handle(Request::SyncNow {
            account_id: Some(AccountId::new(ACCOUNT)),
        })
        .await;
    eventually("the inbox invitation is added to the calendar", || async {
        let inbox = messages(&env.service, FolderRole::Inbox).await;
        match inbox
            .iter()
            .find(|m| m.subject == "Invitation in the inbox")
        {
            Some(m) => invitation_event(&env, m).await.is_some(),
            None => false,
        }
    })
    .await;
    // R12 (ADR 0272): Gmail mail carries its tag line facts.
    let inbox = messages(&env.service, FolderRole::Inbox).await;
    let invitation = by_subject(&inbox, "Invitation in the inbox");
    assert_eq!(
        invitation.facts.invitation,
        Some(nail_api::scheduling::ItipMethod::Request)
    );
    assert!(invitation.facts.attachment_count.is_some());
    for (role, subject) in [
        (FolderRole::Sent, "Copy in Sent"),
        (FolderRole::Trash, "Copy in Trash"),
    ] {
        let list = messages(&env.service, role).await;
        let message = by_subject(&list, subject);
        assert_eq!(invitation_event(&env, message).await, None, "{subject}");
    }
}

fn plain(message_id: &str, subject: &str) -> Vec<u8> {
    format!(
        "From: Grace Hopper <grace@example.org>\r\nTo: ada@gmail.example\r\nSubject: {subject}\r\n\
         Date: Thu, 01 Oct 2026 12:00:00 +0000\r\nMessage-ID: <{message_id}>\r\n\r\nHello.\r\n"
    )
    .into_bytes()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resumed_full_listing_still_removes_deleted_messages() {
    // Review M3b: after a history expiry, a full listing interrupted and
    // resumed on the next pass skipped the merge, so messages deleted on
    // the server stayed in Nail.
    let env = setup().await;
    synced(&env).await;
    let doomed = env
        .gmail
        .deliver(&plain("doomed@example.org", "Doomed"), &["INBOX"]);
    env.service
        .handle(Request::SyncNow {
            account_id: Some(AccountId::new(ACCOUNT)),
        })
        .await;
    eventually("the message arrives", || async {
        messages(&env.service, FolderRole::Inbox)
            .await
            .iter()
            .any(|m| m.subject == "Doomed")
    })
    .await;
    // More than one listing page (100 messages a page).
    for i in 0..105 {
        env.gmail
            .deliver(&plain(&format!("filler-{i}@example.org"), "Filler"), &[]);
    }
    env.gmail.delete(&doomed);
    env.gmail.expire_history();
    // The second page fails once: the pass ends, the next one resumes.
    env.gmail.clear_requests();
    env.gmail
        .inject(InjectedError::status(400).on("pageToken").method("GET"));
    env.service
        .handle(Request::SyncNow {
            account_id: Some(AccountId::new(ACCOUNT)),
        })
        .await;
    eventually(
        "the resumed listing removes the deleted message",
        || async {
            let resumed = env
                .gmail
                .requests()
                .iter()
                .filter(|r| r.path.ends_with("/messages") && r.query.contains("pageToken"))
                .count()
                >= 2;
            resumed
                && !messages(&env.service, FolderRole::Inbox)
                    .await
                    .iter()
                    .any(|m| m.subject == "Doomed")
        },
    )
    .await;
    // Nothing else went.
    let inbox = messages(&env.service, FolderRole::Inbox).await;
    assert!(inbox.iter().any(|m| m.subject.contains("Lunch on Friday")));
    let archive = messages(&env.service, FolderRole::Archive).await;
    assert!(archive.iter().filter(|m| m.subject == "Filler").count() >= 100);
}

/// P3 (ADR 0164): archiving several Inbox messages is one label change
/// for all of them (`batchModify`), and its undo another.
#[tokio::test(flavor = "multi_thread")]
async fn mail_actions_replay_as_one_batch_modify() {
    let env = setup().await;
    synced(&env).await;
    let list = messages(&env.service, FolderRole::Inbox).await;
    let targets: Vec<nail_api::MessageTarget> = list
        .iter()
        .take(3)
        .map(|m| nail_api::MessageTarget::message(m.id.clone()))
        .collect();
    let remote: Vec<String> = list
        .iter()
        .take(3)
        .map(|m| {
            env.service
                .store()
                .message_remote_id(&m.id)
                .unwrap()
                .unwrap()
        })
        .collect();
    env.gmail.clear_requests();
    let result = match ok(
        &env.service,
        Request::ApplyMailAction {
            targets,
            action: nail_api::MailAction::Archive,
        },
    )
    .await
    {
        Response::MailActionQueued { result } => result,
        other => panic!("unexpected {other:?}"),
    };
    assert_eq!(result.message_ids.len(), 3);
    eventually("archived on Gmail", || async {
        remote
            .iter()
            .all(|id| !env.gmail.labels_of(id).contains(&"INBOX".to_owned()))
    })
    .await;
    let calls = |suffix: &str| {
        env.gmail
            .requests()
            .iter()
            .filter(|r| r.path.ends_with(suffix))
            .count()
    };
    assert_eq!(calls("/batchModify"), 1);
    assert_eq!(calls("/modify"), 0);
    ok(
        &env.service,
        Request::UndoMailAction {
            batch_id: result.batch_id.unwrap(),
        },
    )
    .await;
    eventually("back in the Gmail inbox", || async {
        remote
            .iter()
            .all(|id| env.gmail.labels_of(id).contains(&"INBOX".to_owned()))
    })
    .await;
    assert_eq!(calls("/batchModify"), 2);
}

/// P3 review: Delete reaches the user's replies in Sent; undoing it on a
/// Gmail account takes `TRASH` off them again (Trash → Sent is an untrash,
/// not an unsupported move), so the server agrees with the local Sent.
#[tokio::test(flavor = "multi_thread")]
async fn undoing_a_delete_returns_sent_mail_on_gmail() {
    let env = setup().await;
    synced(&env).await;
    let sent = messages(&env.service, FolderRole::Sent).await;
    let reply = sent.first().expect("a sent message").clone();
    let remote = env
        .service
        .store()
        .message_remote_id(&reply.id)
        .unwrap()
        .unwrap();
    let result = match ok(
        &env.service,
        Request::ApplyMailAction {
            targets: vec![nail_api::MessageTarget::message(reply.id.clone())],
            action: nail_api::MailAction::Trash,
        },
    )
    .await
    {
        Response::MailActionQueued { result } => result,
        other => panic!("unexpected {other:?}"),
    };
    eventually("in Trash on Gmail", || async {
        env.gmail.labels_of(&remote).contains(&"TRASH".to_owned())
    })
    .await;
    ok(
        &env.service,
        Request::UndoMailAction {
            batch_id: result.batch_id.unwrap(),
        },
    )
    .await;
    eventually("out of Trash on Gmail", || async {
        let labels = env.gmail.labels_of(&remote);
        !labels.contains(&"TRASH".to_owned()) && labels.contains(&"SENT".to_owned())
    })
    .await;
    eventually("no failed operation", || async {
        env.service.store().pending_op_count().unwrap() == 0
    })
    .await;
    let failed = env
        .service
        .store()
        .list_ops(Some(nail_store::OpState::Failed))
        .unwrap();
    assert!(failed.is_empty(), "{failed:?}");
    assert!(
        messages(&env.service, FolderRole::Sent)
            .await
            .iter()
            .any(|m| m.id == reply.id)
    );
}

/// R14 (ADR 0278): the snooze sweep deletes the labels of wake times more
/// than a day past that no message carries; a label a message still
/// carries, and one of a recent wake time, stay.
#[tokio::test(flavor = "multi_thread")]
async fn empty_wake_time_labels_are_deleted() {
    let env = setup().await;
    let now = chrono::Utc::now().timestamp();
    let until = nail_api::triage::snooze_until_keyword;
    let (old, carried, recent) = (
        until(now - 3 * 86_400),
        until(now - 2 * 86_400),
        until(now - 3600),
    );
    for name in [&old, &recent] {
        env.gmail.create_label(name);
    }
    let carried_id = env.gmail.create_label(&carried);
    env.gmail.modify("18c0000000000001", &[&carried_id], &[]);
    synced(&env).await;
    let on_server = |name: &str| env.gmail.labels().iter().any(|l| l.name == name);
    eventually("the empty old wake-time label is deleted", || async {
        !on_server(&old)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(on_server(&carried), "a message carries it");
    assert!(on_server(&recent), "within the grace");
    let failed = env
        .service
        .store()
        .list_ops(Some(nail_store::OpState::Failed))
        .unwrap();
    assert!(failed.is_empty(), "{failed:?}");
    env.service.shutdown().await;
}

/// The user labels as `(name, pending)`.
async fn user_labels(env: &Env) -> Vec<(String, bool)> {
    let account_id = AccountId::new(ACCOUNT);
    match ok(&env.service, Request::ListGmailLabels { account_id }).await {
        Response::GmailLabels { labels, .. } => labels
            .into_iter()
            .filter(|l| l.kind == GmailLabelKind::User)
            .map(|l| (l.name, l.sync == GmailLabelSync::Pending))
            .collect(),
        other => panic!("unexpected {other:?}"),
    }
}

/// Lets Gmail refuse the next label write.
fn refuse_label_write(env: &Env, method: &str) {
    env.gmail
        .inject(InjectedError::status(400).on("/labels").method(method));
}

/// ADR 0285: label changes Gmail refused count as failed writes; Retry
/// sends them again and shows them meanwhile, Dismiss brings the server's
/// labels back, with their tags.
#[tokio::test(flavor = "multi_thread")]
async fn failed_label_changes_are_counted_retried_and_dismissed() {
    let env = setup().await;
    synced(&env).await;
    let service = &env.service;
    let on_server = |name: &str| env.gmail.labels().iter().any(|l| l.name == name);
    let create = |name: &str| Request::CreateGmailLabel {
        account_id: AccountId::new(ACCOUNT),
        settings: GmailLabelSettings::named(name),
    };

    refuse_label_write(&env, "POST");
    ok(service, create("Travel")).await;
    let failure = until_queued(service, 0, 1).await.unwrap();
    assert_eq!(failure.queue, WriteQueue::GmailLabel);
    assert!(failure.localized.is_some(), "{failure:?}");
    // Refused again, then taken: one label, not two.
    refuse_label_write(&env, "POST");
    retry_fails_again(service, &failure).await;
    assert!(!on_server("Travel"));
    retry_failed(service).await;
    until_queued(service, 0, 0).await;
    assert!(on_server("Travel"));
    let label_id = until_label(&env, "Travel").await;

    // A rename: shown while it waits, given up with Dismiss.
    let is_listed = |name: &'static str| {
        let env = &env;
        move || async move {
            let labels = user_labels(env).await;
            labels.contains(&(name.to_owned(), false))
        }
    };
    refuse_label_write(&env, "PATCH");
    ok(
        service,
        Request::UpdateGmailLabel {
            account_id: AccountId::new(ACCOUNT),
            label_id,
            settings: GmailLabelSettings::named("Trips"),
        },
    )
    .await;
    until_queued(service, 0, 1).await;
    dismiss_failed(service).await;
    until_queued(service, 0, 0).await;
    eventually("the server's name", is_listed("Travel")).await;
    assert!(!on_server("Trips"));

    // A deletion: the label comes back with its tag on its messages.
    let work = until_label(&env, "Work/Projects").await;
    let tagged = || async {
        let archive = messages(service, FolderRole::Archive).await;
        by_subject(&archive, "Analytical engine").tags == ["Work/Projects"]
    };
    assert!(tagged().await);
    refuse_label_write(&env, "DELETE");
    ok(
        service,
        Request::DeleteGmailLabel {
            account_id: AccountId::new(ACCOUNT),
            label_id: work,
        },
    )
    .await;
    until_queued(service, 0, 1).await;
    dismiss_failed(service).await;
    eventually("the label", is_listed("Work/Projects")).await;
    assert!(tagged().await);

    // A label Gmail never got goes with Dismiss.
    refuse_label_write(&env, "POST");
    ok(service, create("Never")).await;
    until_queued(service, 0, 1).await;
    assert!(user_labels(&env).await.contains(&("Never".into(), true)));
    dismiss_failed(service).await;
    assert!(!user_labels(&env).await.iter().any(|(n, _)| n == "Never"));
}
