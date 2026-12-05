//! M2c carry-over (WP65): snoozes survive a restart of the [`Service`].
//!
//! `m2c_wired.rs` covers a wake time that passed while Nail was not
//! running. These tests cover snoozes that are *not yet due* when the
//! service stops: after reopening the same data directory they are still
//! listed with the same wake time and folder, the mail stays hidden, the
//! reloaded scheduler wakes each one on time (across a second restart,
//! too), and an unsnooze after a restart returns the mail at once.
//!
//! R12 (ADR 0272): two installations on one account (two services with
//! their own data against the same mock IMAP server) never wake each
//! other's snoozed mail early: each keeps the other's snoozes hidden until
//! their time, follows a new time, and the mail comes back once.
//!
//! R15 (ADR 0281): a snooze is stored in the transaction that queues the
//! writes hiding its message, so a stop at any step of a snooze, or a
//! snooze poll running beside it, never forgets it or its wake folder.
//!
//! R14 (ADR 0278): the sweep returns stray mail only where the server's
//! `PERMANENTFLAGS` lists `\*`; a wake write for a message the other
//! installation already brought back counts as done (no failed operation in
//! either queue).

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
use common::{eventually, messages};

use std::time::Duration;

use nail_api::triage::SnoozedMessage;
use nail_api::{AccountId, Folder, FolderId, FolderRole, MessageId, Request, Response};
use nail_core::demo::{DemoMulti, MULTI_WORK_ID, start_demo_multi};
use nail_core::{Service, ServiceOptions};
use nail_store::OpState;
use nail_testkit::PermanentFlags;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use tempfile::TempDir;

struct Fixture {
    demo: DemoMulti,
    config_dir: TempDir,
    data_dir: TempDir,
}

impl Fixture {
    async fn new() -> Self {
        let demo = start_demo_multi().await.unwrap();
        let config_dir = tempfile::tempdir().unwrap();
        let data_dir = tempfile::tempdir().unwrap();
        demo.write_config(config_dir.path()).unwrap();
        Self {
            demo,
            config_dir,
            data_dir,
        }
    }

    /// Opens a service on the fixture's (persistent) data directory.
    fn open(&self) -> Service {
        self.open_in(&self.data_dir, &self.config_dir)
    }

    /// Opens a service on other directories: another installation on the
    /// same accounts.
    fn open_in(&self, data: &TempDir, config: &TempDir) -> Service {
        self.open_with(data, config, |_| {})
    }

    /// Opens a service on `data` and `config` with options changed by
    /// `change`.
    fn open_with(
        &self,
        data: &TempDir,
        config: &TempDir,
        change: impl FnOnce(&mut ServiceOptions),
    ) -> Service {
        self.demo.write_config(config.path()).unwrap();
        let mut options = self
            .demo
            .service_options(ServiceOptions::new(data.path(), config.path()));
        change(&mut options);
        Service::open(options).unwrap()
    }

    fn now(&self) -> i64 {
        nail_triage::Clock::unix(&*self.demo.clock)
    }

    /// Subjects of the messages in a server mailbox and whether each one
    /// carries `$Snoozed`.
    fn server_mailbox(&self, mailbox: &str) -> Vec<(String, bool)> {
        self.server_flags(mailbox)
            .into_iter()
            .map(|(subject, flags)| (subject, flags.iter().any(|f| f == "$Snoozed")))
            .collect()
    }

    /// Subjects and flags of the messages in a server mailbox.
    fn server_flags(&self, mailbox: &str) -> Vec<(String, Vec<String>)> {
        let Ok(Value::Array(messages)) = self
            .demo
            .control("imap-messages", &json!({ "mailbox": mailbox }))
        else {
            return Vec::new();
        };
        messages
            .iter()
            .map(|m| {
                (
                    m["subject"].as_str().unwrap_or_default().to_owned(),
                    common::json_flags(m),
                )
            })
            .collect()
    }

    /// The flags of the message with `subject` in a server mailbox, once
    /// for each copy.
    fn server_copies(&self, mailbox: &str, subject: &str) -> Vec<Vec<String>> {
        self.server_flags(mailbox)
            .into_iter()
            .filter(|(s, _)| s == subject)
            .map(|(_, flags)| flags)
            .collect()
    }
}

async fn folders(service: &Service) -> Vec<Folder> {
    match service
        .handle(Request::ListFolders {
            account_id: AccountId::new(MULTI_WORK_ID),
        })
        .await
    {
        Response::Folders { folders } => folders,
        other => panic!("unexpected {other:?}"),
    }
}

async fn folder(service: &Service, role: FolderRole) -> Option<Folder> {
    folders(service).await.into_iter().find(|f| f.role == role)
}

async fn contains(service: &Service, folder: &FolderId, id: &MessageId) -> bool {
    messages(service, folder).await.iter().any(|m| &m.id == id)
}

async fn snoozed(service: &Service) -> Vec<SnoozedMessage> {
    match service
        .handle(Request::ListSnoozed { account_id: None })
        .await
    {
        Response::Snoozed { messages } => messages,
        other => panic!("unexpected {other:?}"),
    }
}

/// `(message id, wake time, wake folder)` of every snooze, soonest first.
async fn snooze_records(service: &Service) -> Vec<(MessageId, i64, FolderId)> {
    snoozed(service)
        .await
        .into_iter()
        .map(|s| {
            let until = chrono::DateTime::parse_from_rfc3339(&s.until)
                .unwrap()
                .timestamp();
            (s.message.id, until, s.wake_folder_id)
        })
        .collect()
}

async fn snooze(service: &Service, id: &MessageId, until: i64, wake: Option<FolderId>) {
    let until = chrono::DateTime::from_timestamp(until, 0)
        .unwrap()
        .to_rfc3339();
    let answer = service
        .handle(Request::SnoozeMessages {
            message_ids: vec![id.clone()],
            until,
            wake_folder_id: wake,
        })
        .await;
    assert!(matches!(answer, Response::Queued { .. }), "{answer:?}");
}

async fn synced_inbox(service: &Service) -> Folder {
    inbox_with(service, 15).await
}

/// The Inbox once it holds at least `count` messages.
async fn inbox_with(service: &Service, count: usize) -> Folder {
    eventually("the work account synced", || async {
        match folder(service, FolderRole::Inbox).await {
            Some(inbox) => messages(service, &inbox.id).await.len() >= count,
            None => false,
        }
    })
    .await;
    folder(service, FolderRole::Inbox).await.unwrap()
}

/// Nail's hidden folders never show up in the folder list.
async fn assert_hidden_folder_stays_hidden(service: &Service) {
    let listed = folders(service).await;
    assert!(
        !listed
            .iter()
            .any(|f| f.path == "Snoozed" || f.path.starts_with("Nail Snoozed")),
        "the hidden Snoozed folder is not listed: {:?}",
        listed.iter().map(|f| &f.path).collect::<Vec<_>>()
    );
}

/// The synced work Inbox, its Archive and the Inbox's mail.
async fn inbox_and_archive(service: &Service) -> (Folder, Folder, Vec<nail_api::MessageSummary>) {
    let inbox = synced_inbox(service).await;
    let archive = folder(service, FolderRole::Archive)
        .await
        .expect("demo-multi work has an Archive folder");
    let mail = messages(service, &inbox.id).await;
    (inbox, archive, mail)
}

/// Waits until every message of `mail` is back in `folder`; then nothing
/// is snoozed.
async fn all_back(service: &Service, folder: &Folder, mail: &[&nail_api::MessageSummary]) {
    eventually("all are back in their wake folder", || async {
        let there = messages(service, &folder.id).await;
        mail.iter()
            .all(|m| there.iter().any(|a| a.subject == m.subject))
    })
    .await;
    assert_eq!(snoozed(service).await, Vec::new());
}

#[tokio::test]
async fn pending_snoozes_survive_restarts_and_wake_on_time() {
    let f = Fixture::new().await;
    let service = f.open();
    let (inbox, archive, mut inbox_mail) = inbox_and_archive(&service).await;
    let first = inbox_mail.remove(0);
    let second = inbox_mail.remove(0);
    let now = f.now();
    // The first comes back to the Inbox in an hour, the second to the
    // Archive (an explicit wake folder) in two hours.
    snooze(&service, &first.id, now + 3600, None).await;
    snooze(&service, &second.id, now + 7200, Some(archive.id.clone())).await;
    let before = snooze_records(&service).await;
    assert_eq!(
        before,
        vec![
            (first.id.clone(), now + 3600, inbox.id.clone()),
            (second.id.clone(), now + 7200, archive.id.clone()),
        ]
    );
    // Let the queue write both moves to the server before stopping.
    eventually("both are in the server's Snoozed folder", || async {
        let hidden = f.server_mailbox("Snoozed");
        [&first.subject, &second.subject]
            .iter()
            .all(|s| hidden.iter().any(|(subject, flag)| subject == *s && *flag))
    })
    .await;
    service.shutdown().await;
    drop(service);

    // Restart before any wake time: nothing is due yet.
    let service = f.open();
    assert_eq!(snooze_records(&service).await, before, "the same snoozes");
    assert!(
        !contains(&service, &inbox.id, &first.id).await,
        "still hidden"
    );
    assert!(!contains(&service, &archive.id, &second.id).await);
    assert_hidden_folder_stays_hidden(&service).await;
    // Give the reloaded wake task a few polls: nothing may wake early.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(snooze_records(&service).await, before);
    assert!(!contains(&service, &inbox.id, &first.id).await);

    // The clock passes the first wake time: only the first returns, woken
    // by the reloaded scheduler (no request touches the snoozes).
    f.demo.clock.advance(3601);
    eventually("the first is back in the Inbox", || async {
        contains(&service, &inbox.id, &first.id).await
    })
    .await;
    assert_eq!(
        snooze_records(&service).await,
        vec![(second.id.clone(), now + 7200, archive.id.clone())]
    );
    assert!(!contains(&service, &archive.id, &second.id).await);
    eventually(
        "the server's Inbox has the first without $Snoozed",
        || async {
            f.server_mailbox("INBOX")
                .iter()
                .any(|(subject, flag)| subject == &first.subject && !flag)
        },
    )
    .await;
    service.shutdown().await;
    drop(service);

    // A second restart keeps the remaining snooze.
    let service = f.open();
    assert_eq!(
        snooze_records(&service).await,
        vec![(second.id.clone(), now + 7200, archive.id.clone())]
    );
    assert!(contains(&service, &inbox.id, &first.id).await);
    assert_hidden_folder_stays_hidden(&service).await;
    f.demo.clock.advance(3600);
    eventually("the second is back in the Archive", || async {
        contains(&service, &archive.id, &second.id).await
    })
    .await;
    assert_eq!(snoozed(&service).await.len(), 0);
    assert!(
        !contains(&service, &inbox.id, &second.id).await,
        "its own wake folder"
    );
    eventually("the server's Snoozed folder is empty", || async {
        f.server_mailbox("Snoozed").is_empty()
    })
    .await;
    service.shutdown().await;
}

#[tokio::test]
async fn unsnoozing_after_a_restart_returns_the_mail_at_once() {
    let f = Fixture::new().await;
    let service = f.open();
    let inbox = synced_inbox(&service).await;
    let message = messages(&service, &inbox.id).await.remove(0);
    snooze(&service, &message.id, f.now() + 86_400, None).await;
    eventually("it is in the server's Snoozed folder", || async {
        f.server_mailbox("Snoozed")
            .iter()
            .any(|(subject, flag)| subject == &message.subject && *flag)
    })
    .await;
    service.shutdown().await;
    drop(service);

    let service = f.open();
    assert_eq!(snoozed(&service).await.len(), 1, "the snooze survived");
    assert!(!contains(&service, &inbox.id, &message.id).await);
    let answer = service
        .handle(Request::UnsnoozeMessages {
            message_ids: vec![message.id.clone()],
        })
        .await;
    assert!(matches!(answer, Response::Queued { .. }), "{answer:?}");
    assert_eq!(snoozed(&service).await.len(), 0);
    assert!(
        contains(&service, &inbox.id, &message.id).await,
        "back in the Inbox at once"
    );
    eventually("the server's Inbox has it without $Snoozed", || async {
        f.server_mailbox("INBOX")
            .iter()
            .any(|(subject, flag)| subject == &message.subject && !flag)
    })
    .await;
    service.shutdown().await;
    drop(service);

    // Nothing comes back after another restart, even past the old wake time.
    let service = f.open();
    f.demo.clock.advance(2 * 86_400);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(snoozed(&service).await.len(), 0);
    let copies = messages(&service, &inbox.id)
        .await
        .iter()
        .filter(|m| m.id == message.id)
        .count();
    assert_eq!(copies, 1, "exactly one copy in the Inbox");
    service.shutdown().await;
}

/// Syncs the work account now (other folders than the Inbox sync at the
/// poll interval otherwise).
async fn sync_now(service: &Service) {
    let answer = service
        .handle(Request::SyncNow {
            account_id: Some(AccountId::new(MULTI_WORK_ID)),
        })
        .await;
    assert!(!matches!(answer, Response::Error { .. }), "{answer:?}");
}

/// `(message subject, wake time)` of every snooze of `service`.
async fn snoozed_subjects(service: &Service) -> Vec<(String, i64)> {
    let mut out: Vec<(String, i64)> = snoozed(service)
        .await
        .into_iter()
        .map(|s| {
            let until = chrono::DateTime::parse_from_rfc3339(&s.until)
                .unwrap()
                .timestamp();
            (s.message.subject, until)
        })
        .collect();
    out.sort();
    out
}

/// Installation A on the fixture's data, synced, with its Inbox mail.
async fn installation_with_mail(f: &Fixture) -> (Service, Vec<nail_api::MessageSummary>) {
    let a = f.open();
    let inbox = synced_inbox(&a).await;
    let mail = messages(&a, &inbox.id).await;
    (a, mail)
}

/// Neither installation lists a snooze any more, and each subject is in
/// the server's Inbox exactly once, also a while later.
async fn nothing_snoozed_and_back_once(
    f: &Fixture,
    services: [&Service; 2],
    subjects: [&String; 2],
) {
    for service in services {
        eventually("nothing is snoozed", || async {
            sync_now(service).await;
            snoozed(service).await.is_empty()
        })
        .await;
    }
    tokio::time::sleep(Duration::from_millis(1000)).await;
    for subject in subjects {
        assert_eq!(f.server_copies("INBOX", subject).len(), 1, "{subject}");
    }
    for service in services {
        no_failed_operation(service).await;
    }
}

/// Every queued write of `service` was replayed and none failed (R14, ADR
/// 0278: a wake write for mail the other installation moved is done).
async fn no_failed_operation(service: &Service) {
    eventually("the queue is replayed", || async {
        let store = service.store();
        [OpState::Pending, OpState::InFlight]
            .into_iter()
            .all(|state| store.list_ops(Some(state)).unwrap().is_empty())
    })
    .await;
    let failed = service.store().list_ops(Some(OpState::Failed)).unwrap();
    assert!(failed.is_empty(), "failed operations: {failed:?}");
}

/// R12 (ADR 0272): installation A snoozes mail; installation B on the same
/// account keeps it hidden until its time (its sweep returns only a snooze
/// without a wake time), A follows B's snoozes and their new times, and
/// each message comes back to the server's Inbox once.
#[tokio::test]
async fn two_installations_never_wake_each_others_snoozed_mail() {
    let f = Fixture::new().await;
    let (data_b, config_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, mut mail) = installation_with_mail(&f).await;
    let (first, second) = (mail.remove(0), mail.remove(0));
    let now = f.now();
    let (t1, t2, t3) = (now + 3600, now + 7200, now + 5400);
    snooze(&a, &first.id, t1, None).await;
    let until = |t: i64| nail_api::triage::snooze_until_keyword(t);
    eventually("A's snooze is on the server with its wake time", || async {
        f.server_copies("Snoozed", &first.subject)
            .iter()
            .any(|flags| flags.contains(&"$Snoozed".to_owned()) && flags.contains(&until(t1)))
    })
    .await;
    // A snooze lost by an older version: hidden, but no wake time.
    f.demo
        .control(
            "imap-deliver",
            &json!({
                "mailbox": "Snoozed",
                "flags": ["$Snoozed"],
                "raw": "From: Ann <ann@example.org>\nTo: someone@example.com\nSubject: Lost snooze\nMessage-ID: <lost-snooze@example.org>\nDate: Thu, 03 Sep 2026 10:00:00 +0000\n\nLost.\n",
            }),
        )
        .unwrap();

    // B starts: A's snooze stays hidden, listed with A's time.
    let b = f.open_in(&data_b, &config_b);
    let inbox_b = inbox_with(&b, 14).await;
    eventually("B follows A's snooze", || async {
        snoozed_subjects(&b).await == [(first.subject.clone(), t1)]
    })
    .await;
    assert_eq!(snoozed(&b).await[0].wake_folder_id, inbox_b.id);
    assert_hidden_folder_stays_hidden(&b).await;
    assert!(
        !messages(&b, &inbox_b.id)
            .await
            .iter()
            .any(|m| m.subject == first.subject)
    );
    // A restart of B sweeps the hidden folder: only the lost snooze returns.
    b.shutdown().await;
    drop(b);
    let b = f.open_in(&data_b, &config_b);
    eventually("the lost snooze is back in the server's Inbox", || async {
        f.server_copies("INBOX", "Lost snooze").len() == 1
    })
    .await;
    assert_eq!(
        f.server_copies("Snoozed", &first.subject).len(),
        1,
        "A's stays hidden"
    );
    assert_eq!(snoozed_subjects(&b).await, [(first.subject.clone(), t1)]);

    // B snoozes too, and changes its time: A follows both.
    let inbox_b = inbox_with(&b, 14).await;
    let second_b = messages(&b, &inbox_b.id)
        .await
        .into_iter()
        .find(|m| m.subject == second.subject)
        .unwrap();
    snooze(&b, &second_b.id, t2, None).await;
    eventually("A follows B's snooze", || async {
        sync_now(&a).await;
        snoozed_subjects(&a)
            .await
            .contains(&(second.subject.clone(), t2))
    })
    .await;
    let resnoozed = snoozed(&b)
        .await
        .into_iter()
        .find(|s| s.message.subject == second.subject)
        .unwrap();
    snooze(&b, &resnoozed.message.id, t3, None).await;
    eventually("A follows the new time", || async {
        sync_now(&a).await;
        snoozed_subjects(&a)
            .await
            .contains(&(second.subject.clone(), t3))
    })
    .await;
    eventually("only the new time is on the server", || async {
        f.server_copies("Snoozed", &second.subject)
            .iter()
            .any(|flags| flags.contains(&until(t3)) && !flags.contains(&until(t2)))
    })
    .await;
    // Give both wake tasks a few polls: nothing wakes early.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(f.server_copies("Snoozed", &first.subject).len(), 1);
    assert_eq!(f.server_copies("Snoozed", &second.subject).len(), 1);

    // The first wake time passes: the first comes back once, without its
    // keywords, and neither installation lists it any more.
    f.demo.clock.advance(3601);
    eventually("the first is back in the server's Inbox", || async {
        !f.server_copies("INBOX", &first.subject).is_empty()
            && f.server_copies("Snoozed", &first.subject).is_empty()
    })
    .await;
    let back = f.server_copies("INBOX", &first.subject);
    assert_eq!(back.len(), 1, "back once");
    assert!(
        !back[0]
            .iter()
            .any(|k| k == "$Snoozed" || k.starts_with("$NailSnoozeUntil-")),
        "{back:?}"
    );
    for service in [&a, &b] {
        eventually("the first is no longer snoozed", || async {
            sync_now(service).await;
            snoozed_subjects(service).await == [(second.subject.clone(), t3)]
        })
        .await;
    }

    // The second's new time passes: it comes back once too.
    f.demo.clock.advance(1800);
    eventually("the second is back in the server's Inbox", || async {
        f.server_copies("INBOX", &second.subject).len() == 1
            && f.server_copies("Snoozed", &second.subject).is_empty()
    })
    .await;
    nothing_snoozed_and_back_once(&f, [&a, &b], [&first.subject, &second.subject]).await;
    a.shutdown().await;
    b.shutdown().await;
}

/// R12 review (ADR 0273): A's Snoozed folder exists but is empty (its snooze
/// woke) when B snoozes for the first time, so B snoozes into a folder of
/// its own. Each installation still hides and follows the other's folder,
/// and the mail comes back once, on time.
#[tokio::test]
async fn installations_with_different_snoozed_folders_follow_each_other() {
    let f = Fixture::new().await;
    let (data_b, config_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, mut mail) = installation_with_mail(&f).await;
    let (first, second, third) = (mail.remove(0), mail.remove(0), mail.remove(0));
    snooze(&a, &first.id, f.now() + 60, None).await;
    eventually("A's snooze is on the server", || async {
        f.server_copies("Snoozed", &first.subject).len() == 1
    })
    .await;
    f.demo.clock.advance(61);
    eventually("A's Snoozed folder is empty again", || async {
        f.server_copies("INBOX", &first.subject).len() == 1 && f.server_flags("Snoozed").is_empty()
    })
    .await;

    // B snoozes into a folder of its own; A follows and hides it.
    let b = f.open_in(&data_b, &config_b);
    let inbox_b = inbox_with(&b, 15).await;
    let second_b = messages(&b, &inbox_b.id)
        .await
        .into_iter()
        .find(|m| m.subject == second.subject)
        .unwrap();
    let now = f.now();
    let (t2, t3) = (now + 3600, now + 7200);
    snooze(&b, &second_b.id, t2, None).await;
    eventually("B's snooze is in a folder of its own", || async {
        f.server_copies("Nail Snoozed", &second.subject).len() == 1
    })
    .await;
    eventually("A follows B's snooze", || async {
        sync_now(&a).await;
        snoozed_subjects(&a).await == [(second.subject.clone(), t2)]
    })
    .await;
    assert_hidden_folder_stays_hidden(&a).await;

    // A snoozes into its own folder; B follows that one too.
    snooze(&a, &third.id, t3, None).await;
    eventually("B follows A's snooze", || async {
        sync_now(&b).await;
        snoozed_subjects(&b)
            .await
            .contains(&(third.subject.clone(), t3))
    })
    .await;
    assert_hidden_folder_stays_hidden(&b).await;
    // Restarts sweep both folders: nothing comes back early.
    for (service, data, config) in [(a, &f.data_dir, &f.config_dir), (b, &data_b, &config_b)] {
        service.shutdown().await;
        drop(service);
        let again = f.open_in(data, config);
        tokio::time::sleep(Duration::from_millis(1000)).await;
        assert_eq!(f.server_copies("Nail Snoozed", &second.subject).len(), 1);
        assert_eq!(f.server_copies("Snoozed", &third.subject).len(), 1);
        again.shutdown().await;
    }
    let a = f.open();
    let b = f.open_in(&data_b, &config_b);

    // Both wake on time, once.
    f.demo.clock.advance(7201);
    eventually("both are back in the server's Inbox", || async {
        f.server_copies("INBOX", &second.subject).len() == 1
            && f.server_copies("INBOX", &third.subject).len() == 1
    })
    .await;
    nothing_snoozed_and_back_once(&f, [&a, &b], [&second.subject, &third.subject]).await;
    a.shutdown().await;
    b.shutdown().await;
}

/// R12 review (ADR 0272): a snooze set before the wake time travelled with
/// the message has only `$Snoozed`. After a restart the installation that
/// set it adds its wake time, so another installation's sweep keeps it
/// hidden instead of returning it early.
#[tokio::test]
async fn older_snoozes_get_their_wake_time_after_a_restart() {
    let f = Fixture::new().await;
    let a = f.open();
    let inbox = synced_inbox(&a).await;
    let first = messages(&a, &inbox.id).await.remove(0);
    let t1 = f.now() + 3600;
    snooze(&a, &first.id, t1, None).await;
    let until = nail_api::triage::snooze_until_keyword(t1);
    eventually("the snooze is on the server", || async {
        f.server_copies("Snoozed", &first.subject)
            .iter()
            .any(|flags| flags.contains(&until))
    })
    .await;
    // As an older version left it: `$Snoozed` only.
    f.demo
        .control(
            "imap-flags",
            &json!({ "mailbox": "Snoozed", "subject": first.subject, "flags": ["$Snoozed"] }),
        )
        .unwrap();
    eventually("A sees the snooze without its wake time", || async {
        sync_now(&a).await;
        snoozed(&a).await.iter().all(|s| {
            !s.message
                .tags
                .iter()
                .any(|t| t.starts_with("$NailSnoozeUntil-"))
        })
    })
    .await;
    a.shutdown().await;
    drop(a);

    let a = f.open();
    eventually("the wake time is back on the server", || async {
        f.server_copies("Snoozed", &first.subject)
            .iter()
            .any(|flags| flags.contains(&until) && flags.contains(&"$Snoozed".to_owned()))
    })
    .await;
    // Another installation now keeps it hidden.
    let (data_b, config_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let b = f.open_in(&data_b, &config_b);
    eventually("B follows the snooze", || async {
        snoozed_subjects(&b).await == [(first.subject.clone(), t1)]
    })
    .await;
    assert_eq!(f.server_copies("Snoozed", &first.subject).len(), 1);
    assert_eq!(
        f.server_copies("INBOX", &first.subject),
        Vec::<Vec<String>>::new()
    );
    a.shutdown().await;
    b.shutdown().await;
}

/// R14 (ADR 0278): B was not running when A woke its snooze; B starts with
/// the server out of reach, wakes the same message from its own record and
/// replays the wake writes once the server is back. The message is no
/// longer in the hidden folder: the writes are done, not failed, and it is
/// in the server's Inbox once.
#[tokio::test]
async fn a_wake_the_other_installation_did_first_is_done() {
    let f = Fixture::new().await;
    let (data_b, config_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, mut mail) = installation_with_mail(&f).await;
    let first = mail.remove(0);
    let t1 = f.now() + 3600;
    snooze(&a, &first.id, t1, None).await;
    let b = f.open_in(&data_b, &config_b);
    eventually("B follows A's snooze", || async {
        sync_now(&b).await;
        snoozed_subjects(&b).await == [(first.subject.clone(), t1)]
    })
    .await;
    b.shutdown().await;
    drop(b);

    f.demo.clock.advance(3601);
    eventually("A brought it back on the server", || async {
        f.server_copies("INBOX", &first.subject).len() == 1
            && f.server_copies("Snoozed", &first.subject).is_empty()
    })
    .await;
    no_failed_operation(&a).await;

    f.demo.work.set_offline(true);
    let b = f.open_in(&data_b, &config_b);
    eventually("B wakes it from its own record", || async {
        snoozed(&b).await.is_empty()
    })
    .await;
    assert!(
        !b.store()
            .list_ops(Some(OpState::Pending))
            .unwrap()
            .is_empty(),
        "B's wake writes wait for the server"
    );
    f.demo.work.set_offline(false);
    no_failed_operation(&b).await;
    sync_now(&b).await;
    assert_eq!(f.server_copies("INBOX", &first.subject).len(), 1);
    assert_eq!(
        f.server_copies("Snoozed", &first.subject),
        Vec::<Vec<String>>::new()
    );
    nothing_snoozed_and_back_once(&f, [&a, &b], [&first.subject, &first.subject]).await;
    a.shutdown().await;
    b.shutdown().await;
}

/// The id of the hidden Snoozed folder `service` snoozes into.
async fn hidden_folder(service: &Service) -> FolderId {
    let id = snoozed(service).await.remove(0).message.folder_id;
    assert!(!folders(service).await.iter().any(|f| f.id == id), "hidden");
    id
}

/// Stray mail (`$Snoozed` but no wake time, no local snooze) in the hidden
/// folder of a server whose `SELECT` answers `flags`: checks that the sweep
/// after a restart returns it to the Inbox exactly when `returns`, and
/// gives the keyword support the sync recorded for the folder.
async fn stray_mail_with(flags: PermanentFlags, returns: bool) -> Option<bool> {
    let f = Fixture::new().await;
    f.demo.work.set_permanent_flags(flags);
    let (a, mut mail) = installation_with_mail(&f).await;
    let first = mail.remove(0);
    snooze(&a, &first.id, f.now() + 3600, None).await;
    eventually("the snooze is on the server", || async {
        f.server_copies("Snoozed", &first.subject).len() == 1
    })
    .await;
    f.demo
        .control(
            "imap-deliver",
            &json!({
                "mailbox": "Snoozed",
                "flags": ["$Snoozed"],
                "raw": "From: Ann <ann@example.org>\nTo: someone@example.com\nSubject: Stray snooze\nMessage-ID: <stray-snooze@example.org>\nDate: Thu, 03 Sep 2026 10:00:00 +0000\n\nStray.\n",
            }),
        )
        .unwrap();
    let hidden = hidden_folder(&a).await;
    eventually("the stray mail synced into the hidden folder", || async {
        sync_now(&a).await;
        messages(&a, &hidden).await.len() == 2
            || f.server_copies("INBOX", "Stray snooze").len() == 1
    })
    .await;
    // One more sync: the hidden folder's keyword support is learned.
    sync_now(&a).await;
    let keeps = a.store().folder_keeps_keywords(&hidden).unwrap();
    if keeps.is_some() {
        // Known support is not asked again: once the writes (a sweep's
        // too) are done, later syncs send no SELECT (R15, ADR 0281).
        no_failed_operation(&a).await;
        tokio::time::sleep(Duration::from_millis(1200)).await;
        no_failed_operation(&a).await;
        let selects = f.demo.work.command_count("SELECT");
        sync_now(&a).await;
        sync_now(&a).await;
        assert_eq!(
            f.demo.work.command_count("SELECT"),
            selects,
            "no repeated SELECT"
        );
    }
    a.shutdown().await;
    drop(a);

    let a = f.open();
    inbox_with(&a, 14).await;
    let returned = || f.server_copies("INBOX", "Stray snooze").len() == 1;
    if returns {
        // The sweep, its queued move and the move's replay: however long
        // they take under load.
        eventually("the stray mail back in the Inbox", || async { returned() }).await;
    } else {
        // Give the sweep a few polls.
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert!(!returned(), "the stray mail stays");
    }
    assert_eq!(
        f.server_copies("Snoozed", "Stray snooze").len(),
        usize::from(!returns)
    );
    assert_eq!(
        f.server_copies("Snoozed", &first.subject).len(),
        1,
        "the real snooze stays"
    );
    a.shutdown().await;
    keeps
}

/// R14 (ADR 0278): `PERMANENTFLAGS` with `\*`: the server keeps keywords,
/// so stray mail comes back.
#[tokio::test]
async fn stray_mail_returns_where_the_server_keeps_any_keyword() {
    assert_eq!(stray_mail_with(PermanentFlags::Any, true).await, Some(true));
}

/// R14 (ADR 0278): only listed keywords persist (a new wake time would be
/// lost), so another installation's snooze cannot be told from a lost one:
/// nothing comes back.
#[tokio::test]
async fn stray_mail_stays_where_the_server_keeps_only_listed_keywords() {
    let listed = PermanentFlags::Listed(vec!["$Snoozed".to_owned()]);
    assert_eq!(stray_mail_with(listed, false).await, Some(false));
}

/// R15 (ADR 0281): no `PERMANENTFLAGS` at all means every flag persists
/// (RFC 3501 7.1): the support is learned with one `SELECT`, and the sweep
/// returns the stray mail.
#[tokio::test]
async fn stray_mail_returns_where_the_server_reports_no_permanent_flags() {
    assert_eq!(
        stray_mail_with(PermanentFlags::Omitted, true).await,
        Some(true)
    );
}

/// Stops `service` (as closing Nail does).
async fn stop(service: Service) {
    service.shutdown().await;
    drop(service);
}

/// The number of queued operations of `service` not finished yet.
fn unfinished_operations(service: &Service) -> usize {
    let store = service.store();
    [OpState::Pending, OpState::InFlight]
        .into_iter()
        .map(|state| store.list_ops(Some(state)).unwrap().len())
        .sum()
}

/// Moves the message with `subject` from the server's `from` to `to`
/// with `flags` added, as a replayed move does on the server (or another
/// client): copied, then expunged from `from`.
fn move_on_server(f: &Fixture, subject: &str, from: &str, to: &str, flags: &[String]) {
    let server = f.demo.work.store();
    let header = format!("Subject: {subject}\r\n");
    let message = server
        .mailbox(from)
        .unwrap()
        .messages
        .into_iter()
        .find(|m| m.raw.windows(header.len()).any(|w| w == header.as_bytes()))
        .unwrap_or_else(|| panic!("{subject} is in the server's {from}"));
    if server.mailbox(to).is_none() {
        server.add_mailbox(to, FolderRole::Other);
    }
    let mut kept = message.flags.clone();
    kept.extend(flags.iter().cloned());
    server.append(to, &message.raw, &kept).unwrap();
    assert!(server.expunge(from, message.uid));
}

/// R15 (ADR 0281): Nail stops at each step of a snooze. A refused snooze
/// stores and queues nothing and leaves the mail where it was; a snooze
/// stopped with its move still queued, one whose move the server carried
/// out before the operation finished, and a finished one are each still
/// listed after the restart with their time and wake folder, stay hidden
/// and come back on time to the chosen folder.
#[tokio::test]
async fn a_snooze_survives_a_stop_at_each_step() {
    let f = Fixture::new().await;
    let service = f.open();
    let (inbox, archive, mut mail) = inbox_and_archive(&service).await;
    let (refused, queued, moved, finished) = (
        mail.remove(0),
        mail.remove(0),
        mail.remove(0),
        mail.remove(0),
    );
    let until = f.now() + 3600;
    let wake = Some(archive.id.clone());

    // The snooze is refused (its time passed): nothing stored or queued.
    let before = unfinished_operations(&service);
    let past = chrono::DateTime::from_timestamp(f.now() - 60, 0)
        .unwrap()
        .to_rfc3339();
    let answer = service
        .handle(Request::SnoozeMessages {
            message_ids: vec![refused.id.clone()],
            until: past,
            wake_folder_id: wake.clone(),
        })
        .await;
    assert!(matches!(answer, Response::Error { .. }), "{answer:?}");
    assert_eq!(snoozed(&service).await, Vec::new());
    assert_eq!(unfinished_operations(&service), before, "nothing queued");
    assert!(
        contains(&service, &inbox.id, &refused.id).await,
        "still visible"
    );

    // Committed, its move still queued (the server is out of reach): stop.
    f.demo.work.set_offline(true);
    snooze(&service, &queued.id, until, wake.clone()).await;
    assert!(unfinished_operations(&service) > 0, "the move waits");
    stop(service).await;
    // The same, then the server carries out the move but Nail stops
    // before the operation finishes.
    let service = f.open();
    snooze(&service, &moved.id, until, wake.clone()).await;
    stop(service).await;
    let keywords = [
        "$Snoozed".to_owned(),
        nail_api::triage::snooze_until_keyword(until),
    ];
    move_on_server(&f, &moved.subject, "INBOX", "Snoozed", &keywords);
    f.demo.work.set_offline(false);
    // Finished: the queue replayed everything before the stop.
    let service = f.open();
    snooze(&service, &finished.id, until, wake.clone()).await;
    no_failed_operation(&service).await;
    stop(service).await;

    let service = f.open();
    let mut expected: Vec<(String, i64)> = [&queued, &moved, &finished]
        .iter()
        .map(|m| (m.subject.clone(), until))
        .collect();
    expected.sort();
    assert_eq!(
        snoozed_subjects(&service).await,
        expected,
        "every snooze kept"
    );
    for s in snoozed(&service).await {
        assert_eq!(
            s.wake_folder_id, archive.id,
            "{}: its wake folder",
            s.message.subject
        );
    }
    no_failed_operation(&service).await;
    sync_now(&service).await;
    eventually("the polls keep every snooze", || async {
        snoozed_subjects(&service).await == expected
    })
    .await;
    for m in [&queued, &moved, &finished] {
        assert_eq!(
            f.server_copies("Snoozed", &m.subject).len(),
            1,
            "{} hidden once",
            m.subject
        );
        assert!(
            f.server_copies("INBOX", &m.subject).is_empty(),
            "{}",
            m.subject
        );
    }
    assert_hidden_folder_stays_hidden(&service).await;

    // On time, each comes back to the chosen folder, once.
    f.demo.clock.advance(3601);
    all_back(&service, &archive, &[&queued, &moved, &finished]).await;
    no_failed_operation(&service).await;
    for m in [&queued, &moved, &finished] {
        assert_eq!(
            f.server_copies(&archive.path, &m.subject).len(),
            1,
            "{}",
            m.subject
        );
        assert!(
            f.server_copies("Snoozed", &m.subject).is_empty(),
            "{}",
            m.subject
        );
    }
    service.shutdown().await;
}

/// R15 (ADR 0281): snoozes set while the snooze poll runs all the time
/// (through `SnoozeMessages` and through mail actions) are never forgotten
/// and keep their wake folders: no poll sees a snooze before its writes.
#[tokio::test]
async fn snoozes_set_while_the_poll_runs_keep_their_wake_folders() {
    let f = Fixture::new().await;
    let service = f.open_with(&f.data_dir, &f.config_dir, |options| {
        // The shortest wait the wake task takes.
        options.timing.snooze_poll = Duration::from_millis(50);
    });
    let (_, archive, mail) = inbox_and_archive(&service).await;
    let mail: Vec<_> = mail.into_iter().take(8).collect();
    let until = f.now() + 3600;
    let at = chrono::DateTime::from_timestamp(until, 0)
        .unwrap()
        .to_rfc3339();
    for (n, m) in mail.iter().enumerate() {
        if n % 2 == 0 {
            snooze(&service, &m.id, until, Some(archive.id.clone())).await;
        } else {
            let answer = service
                .handle(Request::ApplyMailAction {
                    targets: vec![nail_api::MessageTarget::message(m.id.clone())],
                    action: nail_api::MailAction::Snooze {
                        until: at.clone(),
                        wake_folder_id: Some(archive.id.clone()),
                    },
                })
                .await;
            assert!(
                matches!(answer, Response::MailActionQueued { .. }),
                "{answer:?}"
            );
        }
        assert_eq!(
            snoozed(&service).await.len(),
            n + 1,
            "{} listed at once",
            m.subject
        );
    }
    let mut expected: Vec<(String, i64)> =
        mail.iter().map(|m| (m.subject.clone(), until)).collect();
    expected.sort();
    // Many polls run while the writes replay: none forgets a snooze.
    no_failed_operation(&service).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(snoozed_subjects(&service).await, expected);
    assert!(
        snoozed(&service)
            .await
            .iter()
            .all(|s| s.wake_folder_id == archive.id),
        "every wake folder kept"
    );
    f.demo.clock.advance(3601);
    all_back(&service, &archive, &mail.iter().collect::<Vec<_>>()).await;
    service.shutdown().await;
}
