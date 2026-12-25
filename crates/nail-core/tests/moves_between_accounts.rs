//! Moves between accounts never lose a message and never duplicate one
//! silently (ADR 0285), whatever answer is lost and wherever the process
//! stops: before the `APPEND`, after it but before its answer, before and
//! after the expunge at the source; with and without a Message-ID, with an
//! identical message already in the target, with a UIDVALIDITY change (or
//! an expired history / delta cursor) in between. Against the demo's mock
//! servers: IMAP, Gmail and Exchange (Graph) targets, and Exchange → Gmail.

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
mod cross_account;
use common::{eventually, ok};
use cross_account::{Fixture, OTHER, contains, setup, with_subject};

use nail_api::gmail::system::{INBOX, TRASH};
use nail_api::rules::{FolderRef, RuleAction, RuleTrigger};
use nail_api::{ErrorCode, Folder, FolderRole, MessageId, MessageSummary, Request, Response};
use nail_core::demo::{DemoMulti, MULTI_EXCHANGE_ID, MULTI_GMAIL_ID, MULTI_WORK_ID};
use nail_proto_gmail::testing::InjectedError as GmailError;
use nail_proto_graph::testing::InjectedError as GraphError;
use nail_store::{OpState, QueuedOp};
use nail_testkit::{MockImapServer, NO_FLAGS};
use pretty_assertions::assert_eq;

/// The path of Gmail and Graph uploads.
const MESSAGES: &str = "/messages";
/// The id of the text of a move that cannot tell.
const UNCLEAR: &str = "move-copy-unclear";

/// A message with this subject, with or without a Message-ID.
fn mail(subject: &str, with_id: bool) -> String {
    let id = if with_id {
        format!(
            "Message-ID: <{}@example.org>\r\n",
            subject.replace(' ', "-").to_lowercase()
        )
    } else {
        String::new()
    };
    format!(
        "From: Ann <ann@example.org>\r\nTo: ada@work.example\r\nSubject: {subject}\r\n{id}Date: Thu, 03 Sep 2026 10:00:00 +0000\r\n\r\nThe text of {subject}.\r\n"
    )
}

fn deliver(server: &MockImapServer, raw: &str) {
    server
        .store()
        .append(INBOX, raw.as_bytes(), NO_FLAGS)
        .unwrap();
}

/// How many messages with `subject` a server's Inbox holds.
fn copies(server: &MockImapServer, subject: &str) -> usize {
    let header = format!("Subject: {subject}\r\n");
    server
        .store()
        .mailbox(INBOX)
        .unwrap()
        .messages
        .iter()
        .filter(|m| contains(&m.raw, &header))
        .count()
}

/// The labels of every message with `subject` in the Gmail mailbox.
fn in_gmail(demo: &DemoMulti, subject: &str) -> Vec<Vec<String>> {
    let header = format!("Subject: {subject}\r\n");
    demo.gmail.with_mailbox(|mb| {
        mb.message_ids()
            .iter()
            .filter_map(|id| mb.message(id))
            .filter(|m| contains(&m.raw, &header))
            .map(|m| m.label_ids.clone())
            .collect()
    })
}

fn exchange_inbox(demo: &DemoMulti) -> String {
    demo.graph.folder_id(None, "inbox")
}

/// The ids of the messages with `subject` in the Exchange Inbox.
fn in_exchange(demo: &DemoMulti, subject: &str) -> Vec<String> {
    let header = format!("Subject: {subject}\r\n");
    demo.graph
        .messages_in(None, &exchange_inbox(demo))
        .into_iter()
        .filter(|m| contains(&m.raw, &header))
        .map(|m| m.id)
        .collect()
}

/// The queued moves in `state`.
fn ops(f: &Fixture, state: OpState) -> Vec<QueuedOp> {
    f.service.store().list_ops(Some(state)).unwrap()
}

/// The moves not yet finished after a failed attempt; a further attempt may
/// be running (the Graph client repeats a refused request for seconds).
fn retried(f: &Fixture) -> Vec<QueuedOp> {
    let mut found = ops(f, OpState::Pending);
    found.extend(ops(f, OpState::InFlight));
    found.retain(|op| op.last_error.is_some());
    found
}

/// Waits until an attempt to send the copy failed and left its record.
async fn attempted(f: &Fixture) {
    eventually("an attempt recorded the target's state", || async {
        retried(f).iter().any(|op| op.copy_attempt.is_some())
    })
    .await;
}

/// Delivers `raw` to the work account and moves it into `account`'s Inbox.
async fn move_mail(f: &Fixture, raw: &str, subject: &str, account: &str) -> MessageSummary {
    deliver(&f.demo.work, raw);
    let target = f.inbox(account).await;
    let message = f.work_message(subject).await;
    f.move_to(&message, &target).await;
    message
}

/// The move failed for good because it cannot tell; the status says so.
async fn unclear(f: &Fixture) {
    eventually("the move failed", || async {
        !ops(f, OpState::Failed).is_empty()
    })
    .await;
    let Response::OpsSummary { summary } = ok(&f.service, Request::GetOpsSummary).await else {
        panic!("no summary");
    };
    assert_eq!(summary.failed, 1);
    let failure = summary.newest_failure.unwrap();
    assert_eq!(failure.code, ErrorCode::Conflict, "{failure:?}");
    assert_eq!(failure.localized.unwrap().id, UNCLEAR);
}

async fn dismiss_failed(f: &Fixture) {
    ok(&f.service, Request::DismissFailedOps { account_id: None }).await;
}

async fn retry_failed(f: &Fixture) {
    ok(&f.service, Request::RetryFailedOps { account_id: None }).await;
}

/// Where a move is interrupted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    /// The connection breaks before the server sees the copy.
    BeforeAppend,
    /// The copy is filed, its answer is lost.
    AfterAppend,
    /// The copy is filed and recorded, the source not yet expunged.
    BeforeExpunge,
    /// The source is expunged, the answer is lost.
    AfterExpunge,
}

impl Stop {
    const ALL: [Self; 4] = [
        Self::BeforeAppend,
        Self::AfterAppend,
        Self::BeforeExpunge,
        Self::AfterExpunge,
    ];

    fn arm(self, demo: &DemoMulti) {
        match self {
            Self::BeforeAppend => demo.new_imap.disconnect_on(Some("APPEND")),
            Self::AfterAppend => demo.new_imap.lose_answer_to(Some("APPEND")),
            Self::BeforeExpunge => demo.work.disconnect_on(Some("UID EXPUNGE")),
            Self::AfterExpunge => demo.work.lose_answer_to(Some("UID EXPUNGE")),
        }
    }

    fn disarm(demo: &DemoMulti) {
        for server in [&demo.new_imap, &demo.work] {
            server.disconnect_on(None);
            server.lose_answer_to(None);
        }
    }

    /// Whether the fault was met.
    fn reached(self, demo: &DemoMulti) -> bool {
        match self {
            Self::BeforeAppend | Self::AfterAppend => demo.new_imap.command_count("APPEND") > 0,
            Self::BeforeExpunge | Self::AfterExpunge => demo.work.command_count("UID EXPUNGE") > 0,
        }
    }
}

/// Interrupts a move at every point; `restart` also stops the process
/// there. Each time the message ends in the target exactly once more.
async fn interrupted_moves(restart: bool) {
    let mut f = setup().await;
    for stop in Stop::ALL {
        for with_id in [true, false] {
            for twin in [false, true] {
                let subject = format!("Stop {stop:?} id {with_id} twin {twin}");
                let raw = mail(&subject, with_id);
                if twin {
                    // An identical message was in the target before.
                    deliver(&f.demo.new_imap, &raw);
                }
                f.demo.new_imap.clear_commands();
                f.demo.work.clear_commands();
                stop.arm(&f.demo);
                let moved = move_mail(&f, &raw, &subject, OTHER).await;
                eventually("the fault is met", || async { stop.reached(&f.demo) }).await;
                if restart {
                    f = f.restart(Stop::disarm).await;
                } else {
                    if stop == Stop::BeforeAppend {
                        attempted(&f).await;
                    }
                    Stop::disarm(&f.demo);
                }
                f.settled().await;
                assert_eq!(
                    copies(&f.demo.new_imap, &subject),
                    1 + usize::from(twin),
                    "in the target: {subject}"
                );
                assert_eq!(
                    copies(&f.demo.work, &subject),
                    0,
                    "at the source: {subject}"
                );
                let row = f.service.store().get_message(&moved.id).unwrap();
                assert!(row.uid.is_some(), "the moved row knows its UID: {subject}");
            }
        }
    }
    f.service.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_connection_at_any_point_files_one_copy() {
    interrupted_moves(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_process_at_any_point_files_one_copy() {
    interrupted_moves(true).await;
}

/// The move ended: one copy in the target, none at the source.
async fn moved_once(f: &Fixture, subject: &str) {
    f.settled().await;
    assert_eq!(copies(&f.demo.new_imap, subject), 1);
    assert_eq!(copies(&f.demo.work, subject), 0);
}

/// Moves `raw` while the target takes no copy, stops the process after the
/// first attempt, runs `meanwhile` and starts again with a working target.
async fn refused_then(
    f: Fixture,
    raw: &str,
    subject: &str,
    meanwhile: impl FnOnce(&DemoMulti),
) -> Fixture {
    Stop::BeforeAppend.arm(&f.demo);
    move_mail(&f, raw, subject, OTHER).await;
    attempted(&f).await;
    f.restart(|demo| {
        meanwhile(demo);
        Stop::disarm(demo);
    })
    .await
}

/// The target was renumbered after the copy may have been filed: what is
/// there may be older, so the move fails visibly and keeps the source.
#[tokio::test(flavor = "multi_thread")]
async fn a_renumbered_target_keeps_the_source_when_the_copy_may_be_there() {
    let mut f = setup().await;
    for with_id in [true, false] {
        let subject = format!("Renumbered id {with_id}");
        let raw = mail(&subject, with_id);
        f = refused_then(f, &raw, &subject, |demo| {
            deliver(&demo.new_imap, &raw);
            demo.new_imap.store().reset_uid_validity(INBOX).unwrap();
        })
        .await;
        unclear(&f).await;
        assert_eq!(copies(&f.demo.new_imap, &subject), 1, "nothing was filed");
        assert_eq!(copies(&f.demo.work, &subject), 1, "the source stays");
        // Each server has one, also when the moved row stands for the one
        // in the target.
        let (source, target) = (f.inbox(MULTI_WORK_ID).await, f.inbox(OTHER).await);
        f.sync(OTHER).await;
        dismiss_failed(&f).await;
        eventually("shown in both folders", || async {
            f.sync(MULTI_WORK_ID).await;
            f.sync(OTHER).await;
            shown(&f, &source, &subject).await == 1 && shown(&f, &target, &subject).await == 1
        })
        .await;
    }
    f.service.shutdown().await;
}

/// The target was renumbered and the copy never arrived: it is filed.
#[tokio::test(flavor = "multi_thread")]
async fn a_renumbered_target_without_the_message_gets_the_copy() {
    let mut f = setup().await;
    for with_id in [true, false] {
        let subject = format!("Renumbered empty id {with_id}");
        f = refused_then(f, &mail(&subject, with_id), &subject, |demo| {
            demo.new_imap.store().reset_uid_validity(INBOX).unwrap();
        })
        .await;
        moved_once(&f, &subject).await;
    }
    f.service.shutdown().await;
}

/// Two identical messages arrived since the first attempt: which one is the
/// copy cannot be told, also not by the user's retry. When the user removed
/// one, the retry finds the other.
#[tokio::test(flavor = "multi_thread")]
async fn two_new_identical_messages_keep_the_source() {
    let mut f = setup().await;
    for with_id in [true, false] {
        let subject = format!("Two new id {with_id}");
        let raw = mail(&subject, with_id);
        f = refused_then(f, &raw, &subject, |demo| {
            deliver(&demo.new_imap, &raw);
            deliver(&demo.new_imap, &raw);
        })
        .await;
        unclear(&f).await;
        assert_eq!(copies(&f.demo.new_imap, &subject), 2);
        assert_eq!(copies(&f.demo.work, &subject), 1, "the source stays");
        retry_failed(&f).await;
        unclear(&f).await;
        assert_eq!(copies(&f.demo.work, &subject), 1);
        let store = f.demo.new_imap.store();
        let newest = store.mailbox(INBOX).unwrap().messages.last().unwrap().uid;
        assert!(store.expunge(INBOX, newest));
        retry_failed(&f).await;
        moved_once(&f, &subject).await;
    }
    f.service.shutdown().await;
}

/// The copy of mail without a Message-ID was synced before the move was
/// finished: the message shows once, and the moved row stays.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_synced_before_the_move_ended_shows_once() {
    const SUBJECT: &str = "Synced early";
    let f = setup().await;
    // The copy arrives; the attempts after it fail until it was synced.
    f.demo.new_imap.lose_answer_to(Some("APPEND"));
    f.demo.work.disconnect_on(Some("UID EXPUNGE"));
    let raw = mail(SUBJECT, false);
    let moved = move_mail(&f, &raw, SUBJECT, OTHER).await;
    let inbox = f.inbox(OTHER).await;
    eventually("filed", || async { copies(&f.demo.new_imap, SUBJECT) == 1 }).await;
    f.sync(OTHER).await;
    Stop::disarm(&f.demo);
    f.settled().await;
    eventually("one row, the moved one", || async {
        f.sync(OTHER).await;
        let rows = rows(&f, &inbox, SUBJECT).await;
        rows == [moved.id.clone()]
    })
    .await;
    f.service.shutdown().await;
}

/// The API accounts mail moves into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Api {
    Gmail,
    Exchange,
}

impl Api {
    const ALL: [Self; 2] = [Self::Gmail, Self::Exchange];

    fn account(self) -> &'static str {
        match self {
            Self::Gmail => MULTI_GMAIL_ID,
            Self::Exchange => MULTI_EXCHANGE_ID,
        }
    }

    /// The next `times` uploads fail without storing anything.
    fn refuse_uploads(self, demo: &DemoMulti, times: u32) {
        match self {
            Self::Gmail => demo.gmail.inject(
                GmailError::status(503)
                    .method("POST")
                    .on(MESSAGES)
                    .times(times),
            ),
            Self::Exchange => demo.graph.inject(
                GraphError::status(503)
                    .method("POST")
                    .on(MESSAGES)
                    .times(times),
            ),
        }
    }

    /// Every upload fails for good without storing anything.
    fn forbid_uploads(self, demo: &DemoMulti) {
        match self {
            Self::Gmail => demo.gmail.inject(
                GmailError::insufficient_scope()
                    .method("POST")
                    .on(MESSAGES)
                    .times(ALWAYS),
            ),
            Self::Exchange => demo.graph.inject(
                GraphError::not_found()
                    .method("POST")
                    .on(MESSAGES)
                    .times(ALWAYS),
            ),
        }
    }

    /// Uploads and deletions work again.
    fn clear_errors(self, demo: &DemoMulti) {
        match self {
            Self::Gmail => demo.gmail.clear_errors(),
            Self::Exchange => demo.graph.clear_errors(),
        }
    }

    /// The server refuses every permanent deletion.
    fn refuse_deletions(self, demo: &DemoMulti) {
        match self {
            Self::Gmail => demo.gmail.inject(
                GmailError::insufficient_scope()
                    .method("DELETE")
                    .on(MESSAGES)
                    .times(ALWAYS),
            ),
            Self::Exchange => demo.graph.inject(
                GraphError::access_denied()
                    .method("POST")
                    .on("/permanentDelete")
                    .times(ALWAYS),
            ),
        }
    }

    fn deliver(self, demo: &DemoMulti, raw: &str) {
        match self {
            Self::Gmail => drop(demo.gmail.deliver(raw.as_bytes(), &[INBOX])),
            Self::Exchange => {
                let inbox = exchange_inbox(demo);
                drop(demo.graph.deliver(None, &inbox, raw.as_bytes()));
            }
        }
    }

    /// The server forgets the state a retry compares with.
    fn expire(self, demo: &DemoMulti) {
        match self {
            Self::Gmail => demo.gmail.expire_history(),
            Self::Exchange => demo.graph.expire_deltas(None),
        }
    }

    /// The move ended: one copy more than the `twin` before it.
    async fn filed_once(self, f: &Fixture, subject: &str, twin: bool) {
        f.settled().await;
        assert_eq!(self.copies(&f.demo, subject), 1 + usize::from(twin));
        assert_eq!(copies(&f.demo.work, subject), 0);
    }

    fn copies(self, demo: &DemoMulti, subject: &str) -> usize {
        match self {
            Self::Gmail => in_gmail(demo, subject).len(),
            Self::Exchange => in_exchange(demo, subject).len(),
        }
    }
}

/// More refused uploads than a test's attempts.
const ALWAYS: u32 = 10_000;

/// A lost answer of a Gmail or Exchange upload: the copy is found although
/// the mail has no Message-ID and an identical message was there before.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_upload_answer_files_one_copy_in_api_accounts() {
    let mut f = setup().await;
    for api in Api::ALL {
        for twin in [false, true] {
            // Refused once: the retry sends the copy.
            let subject = format!("{api:?} refused twin {twin}");
            let raw = mail(&subject, false);
            f.inbox(api.account()).await;
            if twin {
                api.deliver(&f.demo, &raw);
            }
            api.refuse_uploads(&f.demo, 1);
            move_mail(&f, &raw, &subject, api.account()).await;
            api.filed_once(&f, &subject, twin).await;
        }
    }
    for api in Api::ALL {
        for twin in [false, true] {
            // Stored, but the answer said otherwise: nothing is sent again
            // (every further upload would fail).
            let subject = format!("{api:?} stored twin {twin}");
            let raw = mail(&subject, false);
            if twin {
                api.deliver(&f.demo, &raw);
            }
            api.refuse_uploads(&f.demo, ALWAYS);
            move_mail(&f, &raw, &subject, api.account()).await;
            attempted(&f).await;
            f = f.restart(|demo| api.deliver(demo, &raw)).await;
            api.filed_once(&f, &subject, twin).await;
        }
    }
    f.service.shutdown().await;
}

/// The copy was filed, its answer was lost and a sync stored it as a second
/// row before the retry found it: the message shows once, as the moved row,
/// which knows its server id.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_synced_before_the_upload_ended_shows_once_in_api_accounts() {
    let f = setup().await;
    for api in Api::ALL {
        for with_id in [true, false] {
            let subject = format!("{api:?} synced early id {with_id}");
            let raw = mail(&subject, with_id);
            let inbox = f.inbox(api.account()).await;
            // The move waits for the user, so the sync is first.
            api.forbid_uploads(&f.demo);
            let moved = move_mail(&f, &raw, &subject, api.account()).await;
            eventually("the move failed", || async {
                !ops(&f, OpState::Failed).is_empty()
            })
            .await;
            api.deliver(&f.demo, &raw);
            eventually("the copy was synced", || async {
                f.sync(api.account()).await;
                shown(&f, &inbox, &subject).await == 2
            })
            .await;
            api.clear_errors(&f.demo);
            retry_failed(&f).await;
            api.filed_once(&f, &subject, false).await;
            f.sync(api.account()).await;
            let rows = rows(&f, &inbox, &subject).await;
            assert_eq!(rows, std::slice::from_ref(&moved.id), "{subject}");
            let remote = f.service.store().message_remote_id(&moved.id).unwrap();
            assert!(remote.is_some(), "{subject}");
        }
    }
    f.service.shutdown().await;
}

/// The history or delta cursor expired in between: an identical message may
/// be older, so the source stays.
#[tokio::test(flavor = "multi_thread")]
async fn an_expired_api_state_keeps_the_source_when_the_copy_may_be_there() {
    for api in Api::ALL {
        let subject = format!("{api:?} expired");
        let raw = mail(&subject, false);
        let f = setup().await;
        api.refuse_uploads(&f.demo, ALWAYS);
        move_mail(&f, &raw, &subject, api.account()).await;
        attempted(&f).await;
        let f = f
            .restart(|demo| {
                api.deliver(demo, &raw);
                api.expire(demo);
            })
            .await;
        unclear(&f).await;
        assert_eq!(api.copies(&f.demo, &subject), 1);
        assert_eq!(copies(&f.demo.work, &subject), 1, "the source stays");
        f.service.shutdown().await;
    }
}

/// The same without a copy: the upload is sent with a new state.
#[tokio::test(flavor = "multi_thread")]
async fn an_expired_api_state_without_the_message_sends_the_copy() {
    for api in Api::ALL {
        let subject = format!("{api:?} expired empty");
        let f = setup().await;
        // Some refusals are left after the restart.
        api.refuse_uploads(&f.demo, 6);
        move_mail(&f, &mail(&subject, false), &subject, api.account()).await;
        attempted(&f).await;
        let f = f.restart(|demo| api.expire(demo)).await;
        eventually("retried", || async {
            f.sync(MULTI_WORK_ID).await;
            f.service.store().pending_op_count().unwrap() == 0
        })
        .await;
        api.filed_once(&f, &subject, false).await;
        f.service.shutdown().await;
    }
}

/// The target folder is gone: nothing was filed, so the source stays.
#[tokio::test(flavor = "multi_thread")]
async fn a_vanished_api_folder_keeps_the_source() {
    const SUBJECT: &str = "Folder gone";
    let f = setup().await;
    f.inbox(MULTI_EXCHANGE_ID).await;
    Api::Exchange.forbid_uploads(&f.demo);
    move_mail(&f, &mail(SUBJECT, true), SUBJECT, MULTI_EXCHANGE_ID).await;
    eventually("the move failed", || async {
        !ops(&f, OpState::Failed).is_empty()
    })
    .await;
    assert_eq!(
        ops(&f, OpState::Failed)[0].error_code,
        Some(ErrorCode::NotFound)
    );
    assert_eq!(copies(&f.demo.work, SUBJECT), 1, "the source stays");
    f.service.shutdown().await;
}

/// Gmail keeps one message per Message-ID. When that one is in Trash, where
/// Gmail deletes it after 30 days, the move takes it out.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_into_gmail_does_not_end_in_its_trash() {
    const SUBJECT: &str = "Trashed before";
    let f = setup().await;
    let raw = mail(SUBJECT, true);
    f.inbox(MULTI_GMAIL_ID).await;
    f.demo.gmail.deliver(raw.as_bytes(), &[TRASH]);
    move_mail(&f, &raw, SUBJECT, MULTI_GMAIL_ID).await;
    f.settled().await;
    let found = in_gmail(&f.demo, SUBJECT);
    assert_eq!(found.len(), 1);
    assert!(found[0].iter().any(|l| l == INBOX), "{found:?}");
    assert!(!found[0].iter().any(|l| l == TRASH), "{found:?}");
    f.service.shutdown().await;
}

/// The message with `subject` in the Exchange Inbox, once synced.
async fn exchange_message(f: &Fixture, inbox: &Folder, subject: &str) -> MessageSummary {
    eventually("the Exchange mail synced", || async {
        f.sync(MULTI_EXCHANGE_ID).await;
        with_subject(&f.service, inbox, subject).await.is_some()
    })
    .await;
    with_subject(&f.service, inbox, subject).await.unwrap()
}

/// A move from Exchange waits while Gmail is listed in full: the local row,
/// which still has Exchange's id, stays, and the move ends with one copy.
#[tokio::test(flavor = "multi_thread")]
async fn a_full_gmail_listing_keeps_mail_that_is_moved_in() {
    const SUBJECT: &str = "Listed meanwhile";
    let f = setup().await;
    let source = f.inbox(MULTI_EXCHANGE_ID).await;
    let gmail = f.inbox(MULTI_GMAIL_ID).await;
    Api::Exchange.deliver(&f.demo, &mail(SUBJECT, true));
    let message = exchange_message(&f, &source, SUBJECT).await;
    Api::Gmail.refuse_uploads(&f.demo, ALWAYS);
    f.move_to(&message, &gmail).await;
    let listings = |demo: &DemoMulti| {
        let requests = demo.gmail.requests();
        requests
            .iter()
            .filter(|r| r.method == "GET" && r.path.ends_with(MESSAGES))
            .count()
    };
    let before = listings(&f.demo);
    Api::Gmail.expire(&f.demo);
    eventually("Gmail was listed again", || async {
        f.sync(MULTI_GMAIL_ID).await;
        let state = f.service.store().gmail_sync(&MULTI_GMAIL_ID.into());
        listings(&f.demo) > before && state.unwrap().history_id.is_some()
    })
    .await;
    assert!(with_subject(&f.service, &gmail, SUBJECT).await.is_some());
    f.demo.gmail.clear_errors();
    f.settled().await;
    assert_eq!(in_gmail(&f.demo, SUBJECT).len(), 1);
    assert_eq!(in_exchange(&f.demo, SUBJECT), Vec::<String>::new());
    f.service.shutdown().await;
}

/// Exchange → Gmail: the copy is recorded before the source is deleted, so
/// a failing deletion never uploads it again, and a lost upload answer is
/// recognised.
#[tokio::test(flavor = "multi_thread")]
async fn moves_out_of_an_api_account_file_one_copy() {
    const DELETE: &str = "/permanentDelete";
    let f = setup().await;
    let source = f.inbox(MULTI_EXCHANGE_ID).await;
    let gmail = f.inbox(MULTI_GMAIL_ID).await;

    let subject = "Out, deletion fails";
    Api::Exchange.deliver(&f.demo, &mail(subject, false));
    let message = exchange_message(&f, &source, subject).await;
    f.demo.graph.inject(
        GraphError::status(503)
            .method("POST")
            .on(DELETE)
            .times(ALWAYS),
    );
    f.move_to(&message, &gmail).await;
    eventually("filed, the deletion remains", || async {
        retried(&f)
            .iter()
            .any(|op| op.operation.kind() == "delete_message")
    })
    .await;
    assert_eq!(in_gmail(&f.demo, subject).len(), 1);
    assert_eq!(in_exchange(&f.demo, subject).len(), 1, "not deleted yet");
    f.service.shutdown().await;

    let f = setup().await;
    let source = f.inbox(MULTI_EXCHANGE_ID).await;
    let gmail = f.inbox(MULTI_GMAIL_ID).await;
    let subject = "Out, answer lost";
    let raw = mail(subject, false);
    Api::Exchange.deliver(&f.demo, &raw);
    let message = exchange_message(&f, &source, subject).await;
    Api::Gmail.refuse_uploads(&f.demo, ALWAYS);
    f.move_to(&message, &gmail).await;
    attempted(&f).await;
    let f = f.restart(|demo| Api::Gmail.deliver(demo, &raw)).await;
    f.settled().await;
    assert_eq!(in_gmail(&f.demo, subject).len(), 1);
    assert_eq!(in_exchange(&f.demo, subject), Vec::<String>::new());
    f.service.shutdown().await;
}

/// The messages with `subject` a folder shows.
async fn rows(f: &Fixture, folder: &Folder, subject: &str) -> Vec<MessageId> {
    common::messages(&f.service, &folder.id)
        .await
        .into_iter()
        .filter(|m| m.subject == subject)
        .map(|m| m.id)
        .collect()
}

/// How many messages with `subject` a folder shows.
async fn shown(f: &Fixture, folder: &Folder, subject: &str) -> usize {
    rows(f, folder, subject).await.len()
}

/// The status bar reports one failed write; the user dismisses it. Then the
/// message shows once, in its source, and stays there through a sync.
async fn dismissed_back_to(f: &Fixture, source: &Folder, target: &Folder, subject: &str) {
    eventually("the failure is in the summary", || async {
        let Response::OpsSummary { summary } = ok(&f.service, Request::GetOpsSummary).await else {
            panic!("no summary");
        };
        summary.failed == 1 && summary.waiting() == 0
    })
    .await;
    assert_eq!(shown(f, target, subject).await, 1, "where it was moved");
    dismiss_failed(f).await;
    eventually("shown in its source only", || async {
        shown(f, source, subject).await == 1 && shown(f, target, subject).await == 0
    })
    .await;
    f.sync(source.account_id.as_str()).await;
    f.sync(target.account_id.as_str()).await;
    assert_eq!(shown(f, source, subject).await, 1);
    assert_eq!(shown(f, target, subject).await, 0);
    f.settled().await;
}

/// Waits until the work Inbox is stored as the server has it now. What the
/// first sync of a folder (or the one after a renumbering) brings is no new
/// mail for the rules.
async fn fully_synced(f: &Fixture, inbox: &Folder) {
    eventually("the work Inbox was synced", || async {
        f.sync(MULTI_WORK_ID).await;
        let server = f.demo.work.store().mailbox(INBOX).unwrap();
        let state = f.service.store().folder_sync_state(&inbox.id).unwrap();
        state.uidvalidity == Some(server.uid_validity) && state.uidnext == Some(server.uid_next)
    })
    .await;
}

/// A rule moves new mail into another account and the move fails: it counts
/// in the summary, and dismissing it neither loses nor duplicates the mail,
/// also when the source folder was renumbered meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_move_by_a_rule_is_counted_and_dismissed() {
    let f = setup().await;
    let source = f.inbox(MULTI_WORK_ID).await;
    let target = f.inbox(MULTI_EXCHANGE_ID).await;
    fully_synced(&f, &source).await;
    let to_exchange = RuleAction::Move {
        folder: FolderRef::Role {
            role: FolderRole::Inbox,
            account_id: Some(MULTI_EXCHANGE_ID.into()),
        },
    };
    common::save_rule(
        &f.service,
        common::subject_rule(
            "To Exchange",
            vec![RuleTrigger::Arrival],
            "Ruled",
            vec![to_exchange],
        ),
    )
    .await;
    Api::Exchange.forbid_uploads(&f.demo);
    for renumbered in [false, true] {
        for with_id in [true, false] {
            let subject = format!("Ruled {renumbered} id {with_id}");
            deliver(&f.demo.work, &mail(&subject, with_id));
            eventually("the rule's move failed", || async {
                f.sync(MULTI_WORK_ID).await;
                !ops(&f, OpState::Failed).is_empty()
            })
            .await;
            if renumbered {
                let store = f.demo.work.store();
                store.reset_uid_validity(INBOX).unwrap();
                fully_synced(&f, &source).await;
            }
            dismissed_back_to(&f, &source, &target, &subject).await;
            assert_eq!(copies(&f.demo.work, &subject), 1, "{subject}");
            assert_eq!(in_exchange(&f.demo, &subject), Vec::<String>::new());
        }
    }
    f.service.shutdown().await;
}

/// The same out of an API account, whose messages have no UID.
#[tokio::test(flavor = "multi_thread")]
async fn a_dismissed_move_out_of_an_api_account_goes_back() {
    const SUBJECT: &str = "Refused by Gmail";
    let f = setup().await;
    let source = f.inbox(MULTI_EXCHANGE_ID).await;
    let target = f.inbox(MULTI_GMAIL_ID).await;
    Api::Exchange.deliver(&f.demo, &mail(SUBJECT, true));
    let message = exchange_message(&f, &source, SUBJECT).await;
    Api::Gmail.forbid_uploads(&f.demo);
    f.move_to(&message, &target).await;
    dismissed_back_to(&f, &source, &target, SUBJECT).await;
    assert_eq!(in_exchange(&f.demo, SUBJECT).len(), 1);
    assert_eq!(in_gmail(&f.demo, SUBJECT).len(), 0);
    f.service.shutdown().await;
}

/// A server refuses the permanent deletion of a message, alone or as the
/// end of a move whose copy is filed. After "Dismiss" the message, which
/// the server still has, shows again; a filed copy stays. No rule takes it
/// for new mail.
#[tokio::test(flavor = "multi_thread")]
async fn a_dismissed_deletion_in_an_api_account_shows_the_message_again() {
    for (api, other) in [(Api::Gmail, Api::Exchange), (Api::Exchange, Api::Gmail)] {
        let f = setup().await;
        let source = f.inbox(api.account()).await;
        let target = f.inbox(other.account()).await;
        let mut messages = Vec::new();
        for subject in ["Deleted", "Moved out"] {
            api.deliver(&f.demo, &mail(subject, true));
            eventually("synced", || async {
                f.sync(api.account()).await;
                shown(&f, &source, subject).await == 1
            })
            .await;
            messages.push(with_subject(&f.service, &source, subject).await.unwrap());
        }
        common::save_rule(
            &f.service,
            common::subject_rule(
                "Seen as new",
                vec![RuleTrigger::Arrival],
                "e",
                vec![RuleAction::Flag { flagged: true }],
            ),
        )
        .await;
        api.refuse_deletions(&f.demo);
        ok(
            &f.service,
            Request::DeleteMessages {
                message_ids: vec![messages[0].id.clone()],
                permanent: true,
            },
        )
        .await;
        f.move_to(&messages[1], &target).await;
        eventually("both deletions failed", || async {
            ops(&f, OpState::Failed).len() == 2
        })
        .await;
        // A full listing does not bring them back while they are held.
        api.expire(&f.demo);
        f.sync(api.account()).await;
        for subject in ["Deleted", "Moved out"] {
            assert_eq!(shown(&f, &source, subject).await, 0, "{api:?} {subject}");
        }
        dismiss_failed(&f).await;
        eventually("shown again", || async {
            f.sync(api.account()).await;
            f.sync(other.account()).await;
            shown(&f, &source, "Deleted").await == 1 && shown(&f, &source, "Moved out").await == 1
        })
        .await;
        assert_eq!(shown(&f, &target, "Moved out").await, 1, "{api:?}");
        assert_eq!(other.copies(&f.demo, "Moved out"), 1);
        for subject in ["Deleted", "Moved out"] {
            let message = with_subject(&f.service, &source, subject).await.unwrap();
            assert!(!message.flags.flagged, "{api:?} {subject}: no new mail");
        }
        // A listing may have been faster; then the next pass forgets them.
        let account = api.account().into();
        eventually("nothing is left to fetch again", || async {
            f.sync(api.account()).await;
            let listed = f.service.store().remote_refetches(&account);
            listed.unwrap().is_empty()
        })
        .await;
        assert_eq!(shown(&f, &source, "Deleted").await, 1);
        f.service.shutdown().await;
    }
}

/// A second mail with the Message-ID of a message whose move failed is held
/// back until the move is dismissed. Then the arrival rules run for it, and
/// not for the message of the move.
#[tokio::test(flavor = "multi_thread")]
async fn mail_held_back_by_a_failed_move_is_new_mail_once_it_is_dismissed() {
    const SUBJECT: &str = "Sent twice";
    let f = setup().await;
    let source = f.inbox(MULTI_WORK_ID).await;
    let target = f.inbox(MULTI_EXCHANGE_ID).await;
    fully_synced(&f, &source).await;
    Api::Exchange.forbid_uploads(&f.demo);
    let raw = mail(SUBJECT, true);
    move_mail(&f, &raw, SUBJECT, MULTI_EXCHANGE_ID).await;
    eventually("the move failed", || async {
        !ops(&f, OpState::Failed).is_empty()
    })
    .await;
    common::save_rule(
        &f.service,
        common::subject_rule(
            "Seen as new",
            vec![RuleTrigger::Arrival],
            SUBJECT,
            vec![RuleAction::Flag { flagged: true }],
        ),
    )
    .await;
    deliver(&f.demo.work, &raw);
    fully_synced(&f, &source).await;
    assert_eq!(shown(&f, &source, SUBJECT).await, 0, "held back");
    dismiss_failed(&f).await;
    eventually("both show, the second one is flagged", || async {
        f.sync(MULTI_WORK_ID).await;
        let mut flagged: Vec<bool> = common::messages(&f.service, &source.id)
            .await
            .iter()
            .filter(|m| m.subject == SUBJECT)
            .map(|m| m.flags.flagged)
            .collect();
        flagged.sort_unstable();
        flagged == [false, true]
    })
    .await;
    assert_eq!(shown(&f, &target, SUBJECT).await, 0);
    f.service.shutdown().await;
}
