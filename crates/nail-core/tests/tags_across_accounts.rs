//! R15 (ADR 0281): mail moved or copied into another account keeps its
//! tags, as the target stores them: IMAP keywords on the `APPEND`, Gmail
//! user labels (created when missing), Exchange categories. System
//! keywords never travel, and an IMAP folder that keeps only the keywords
//! it listed gets none. Against the demo's mock servers: IMAP → IMAP (a
//! move and a rule's copy), IMAP → Gmail, IMAP → Exchange and Exchange →
//! Gmail.

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
use common::{eventually, folders, messages, ok, run_rule, save_rule, subject_rule};

use nail_api::accounts::SecretKind;
use nail_api::engine::SecretStore;
use nail_api::rules::{FolderRef, RuleAction, RuleTrigger};
use nail_api::{AccountId, Folder, FolderRole, MessageSummary, MoveTarget, Request, SecretRef};
use nail_core::demo::{
    DemoMulti, MULTI_EXCHANGE_ID, MULTI_GMAIL_ID, MULTI_NEW_EMAIL, MULTI_NEW_PASSWORD,
    MULTI_WORK_ID, start_demo_multi,
};
use nail_core::{Service, ServiceOptions};
use pretty_assertions::assert_eq;
use tempfile::TempDir;

/// The second IMAP account (the demo's discoverable server).
const OTHER: &str = "other";

/// The user tags the test mail carries, and system keywords that never
/// travel.
const TAGS: [&str; 2] = ["Receipts", "Project-X"];
const SYSTEM: [&str; 2] = ["$Forwarded", "$MDNSent"];

struct Fixture {
    demo: DemoMulti,
    service: Service,
    _config: TempDir,
    _data: TempDir,
}

/// The demo's accounts with Gmail and Exchange switched on, plus a second
/// IMAP account.
async fn setup() -> Fixture {
    let demo = start_demo_multi().await.unwrap();
    let (config, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let accounts = format!(
        "{}\naccount \"{OTHER}\" email=\"{MULTI_NEW_EMAIL}\" name=\"Other\" {{\n    imap host=\"127.0.0.1\" port={} tls=\"plaintext\"\n}}\n",
        demo.accounts_kdl().replace(" enabled=#false", ""),
        demo.new_imap.port(),
    );
    std::fs::write(config.path().join("accounts.kdl"), accounts).unwrap();
    demo.secrets
        .set(
            &SecretRef::default_for(&AccountId::new(OTHER), SecretKind::Password),
            MULTI_NEW_PASSWORD,
        )
        .unwrap();
    let options = demo.service_options(ServiceOptions::new(data.path(), config.path()));
    let service = Service::open(options).unwrap();
    Fixture {
        demo,
        service,
        _config: config,
        _data: data,
    }
}

impl Fixture {
    /// Delivers a message with the test tags and system keywords into the
    /// work account's server Inbox.
    fn deliver(&self, subject: &str) {
        let raw = format!(
            "From: Ann <ann@example.org>\r\nTo: ada@work.example\r\nSubject: {subject}\r\nMessage-ID: <{}@example.org>\r\nDate: Thu, 03 Sep 2026 10:00:00 +0000\r\n\r\nTagged.\r\n",
            subject.replace(' ', "-").to_lowercase()
        );
        let flags: Vec<&str> = TAGS.iter().chain(&SYSTEM).copied().collect();
        self.demo
            .work
            .store()
            .append("INBOX", raw.as_bytes(), &flags)
            .unwrap();
    }

    /// Delivers a tagged message for each subject, then answers the target
    /// Inboxes: the second IMAP account's, Gmail's and Exchange's.
    async fn deliver_to_targets(&self, subjects: &[&str]) -> (Folder, Folder, Folder) {
        for subject in subjects {
            self.deliver(subject);
        }
        (
            self.inbox(OTHER).await,
            self.inbox(MULTI_GMAIL_ID).await,
            self.inbox(MULTI_EXCHANGE_ID).await,
        )
    }

    /// The keywords of the message with `subject` in the second IMAP
    /// account's server Inbox.
    fn other_server_flags(&self, subject: &str) -> Option<Vec<String>> {
        let header = format!("Subject: {subject}\r\n");
        self.demo
            .new_imap
            .store()
            .mailbox("INBOX")?
            .messages
            .into_iter()
            .find(|m| contains(&m.raw, &header))
            .map(|m| m.flags)
    }

    /// The label names of the message with `subject` on the Gmail server.
    fn gmail_labels(&self, subject: &str) -> Option<Vec<String>> {
        let header = format!("Subject: {subject}\r\n");
        self.demo.gmail.with_mailbox(|mb| {
            let labels = mb.labels();
            let id = mb
                .message_ids()
                .into_iter()
                .find(|id| mb.message(id).is_some_and(|m| contains(&m.raw, &header)))?;
            Some(
                mb.message(&id)?
                    .label_ids
                    .iter()
                    .map(|l| {
                        labels
                            .iter()
                            .find(|label| &label.id == l)
                            .map_or_else(|| l.clone(), |label| label.name.clone())
                    })
                    .collect(),
            )
        })
    }

    /// The categories of the message with `subject` in the Graph Inbox.
    fn exchange_categories(&self, subject: &str) -> Option<Vec<String>> {
        let header = format!("Subject: {subject}\r\n");
        let inbox = self.demo.graph.folder_id(None, "inbox");
        self.demo
            .graph
            .messages_in(None, &inbox)
            .into_iter()
            .find(|m| contains(&m.raw, &header))
            .map(|m| m.categories)
    }

    async fn sync(&self, account: &str) {
        ok(
            &self.service,
            Request::SyncNow {
                account_id: Some(AccountId::new(account)),
            },
        )
        .await;
    }

    /// The account's Inbox once it is listed.
    async fn inbox(&self, account: &str) -> Folder {
        eventually("the account's Inbox", || async {
            inbox_of(&self.service, account).await.is_some()
        })
        .await;
        inbox_of(&self.service, account).await.unwrap()
    }

    /// The local message with `subject` in the work Inbox, once synced.
    async fn work_message(&self, subject: &str) -> MessageSummary {
        let inbox = self.inbox(MULTI_WORK_ID).await;
        eventually("the tagged mail synced", || async {
            self.sync(MULTI_WORK_ID).await;
            with_subject(&self.service, &inbox, subject).await.is_some()
        })
        .await;
        with_subject(&self.service, &inbox, subject).await.unwrap()
    }

    async fn move_to(&self, message: &MessageSummary, folder: &Folder) {
        ok(
            &self.service,
            Request::MoveMessages {
                message_ids: vec![message.id.clone()],
                target: MoveTarget::FolderId(folder.id.clone()),
            },
        )
        .await;
    }

    /// Every queued write replayed, none failed.
    async fn settled(&self) {
        eventually("the queue is replayed", || async {
            self.service.store().pending_op_count().unwrap() == 0
        })
        .await;
        let failed = self
            .service
            .store()
            .list_ops(Some(nail_store::OpState::Failed))
            .unwrap();
        assert!(failed.is_empty(), "failed operations: {failed:?}");
    }
}

fn contains(raw: &[u8], text: &str) -> bool {
    raw.windows(text.len()).any(|w| w == text.as_bytes())
}

async fn inbox_of(service: &Service, account: &str) -> Option<Folder> {
    folders(service, account)
        .await
        .into_iter()
        .find(|f| f.role == FolderRole::Inbox && !f.path.starts_with('@'))
}

async fn with_subject(service: &Service, folder: &Folder, subject: &str) -> Option<MessageSummary> {
    messages(service, &folder.id)
        .await
        .into_iter()
        .find(|m| m.subject == subject)
}

/// Whether `names` hold every test tag and no system keyword.
fn carried(names: &[String]) -> bool {
    TAGS.iter().all(|t| names.iter().any(|n| n == t))
        && !names
            .iter()
            .any(|n| SYSTEM.iter().any(|s| n.eq_ignore_ascii_case(s)))
}

#[tokio::test(flavor = "multi_thread")]
async fn tags_travel_with_mail_into_other_accounts() {
    let f = setup().await;
    let subjects = [
        "Tagged to IMAP",
        "Tagged to Gmail",
        "Tagged to Exchange",
        "Tagged copy",
        "Tagged plain",
    ];
    let (other, gmail, exchange) = f.deliver_to_targets(&subjects).await;

    // IMAP → IMAP: keywords on the APPEND.
    let to_imap = f.work_message("Tagged to IMAP").await;
    assert!(carried(&to_imap.tags), "{:?}", to_imap.tags);
    f.move_to(&to_imap, &other).await;
    f.settled().await;
    let flags = f
        .other_server_flags("Tagged to IMAP")
        .expect("on the server");
    assert!(carried(&flags), "{flags:?}");

    // IMAP → Gmail: user labels, created for the tags.
    let to_gmail = f.work_message("Tagged to Gmail").await;
    f.move_to(&to_gmail, &gmail).await;
    f.settled().await;
    let labels = f.gmail_labels("Tagged to Gmail").expect("on the server");
    assert!(carried(&labels), "{labels:?}");

    // IMAP → Exchange: categories.
    let to_exchange = f.work_message("Tagged to Exchange").await;
    f.move_to(&to_exchange, &exchange).await;
    f.settled().await;
    let categories = f
        .exchange_categories("Tagged to Exchange")
        .expect("on the server");
    assert!(carried(&categories), "{categories:?}");

    // Exchange → Gmail: the same message moves on with its categories.
    let in_exchange = f
        .service
        .store()
        .get_message(&to_exchange.id)
        .unwrap()
        .summary;
    assert_eq!(in_exchange.account_id, AccountId::new(MULTI_EXCHANGE_ID));
    f.move_to(&in_exchange, &gmail).await;
    f.settled().await;
    let labels = f.gmail_labels("Tagged to Exchange").expect("on the server");
    assert!(carried(&labels), "{labels:?}");

    // A rule's copy into the other IMAP account keeps them too.
    let copied = f.work_message("Tagged copy").await;
    let rule = save_rule(
        &f.service,
        subject_rule(
            "Copy tagged mail",
            vec![RuleTrigger::Manual],
            "Tagged copy",
            vec![RuleAction::Copy {
                folder: FolderRef::Role {
                    role: FolderRole::Inbox,
                    account_id: Some(AccountId::new(OTHER)),
                },
            }],
        ),
    )
    .await;
    let run = run_rule(&f.service, &rule.id).await;
    assert_eq!(run.matched, 1, "{run:?}");
    f.settled().await;
    let flags = f
        .other_server_flags("Tagged copy")
        .expect("the copy on the server");
    assert!(carried(&flags), "{flags:?}");
    assert!(
        f.service.store().get_message(&copied.id).is_ok(),
        "the original stays"
    );

    // A folder that keeps only the keywords it listed gets none.
    f.service
        .store()
        .set_folder_keeps_keywords(&other.id, Some(false))
        .unwrap();
    let plain = f.work_message("Tagged plain").await;
    f.move_to(&plain, &other).await;
    f.settled().await;
    let flags = f.other_server_flags("Tagged plain").expect("on the server");
    assert!(
        !flags.iter().any(|k| TAGS.contains(&k.as_str())),
        "{flags:?}"
    );
    f.service.shutdown().await;
}

/// Regression (R15 review): tags never fail the copy. A server that refuses
/// the carried keywords on `APPEND` (its folder's keyword support not
/// known), a Gmail account that refuses the labels and an Exchange account
/// that refuses the categories each get the message without them, and no
/// move fails or leaves a second copy.
#[tokio::test(flavor = "multi_thread")]
async fn targets_that_refuse_tags_still_get_the_mail() {
    let f = setup().await;
    let (other, gmail, exchange) = f
        .deliver_to_targets(&["Refused by IMAP", "Refused by Gmail", "Refused by Exchange"])
        .await;
    assert_eq!(
        f.service.store().folder_keeps_keywords(&other.id).unwrap(),
        None,
        "an ordinary folder's keyword support is not known"
    );

    f.demo.new_imap.refuse_append_keywords(true);
    let to_imap = f.work_message("Refused by IMAP").await;
    f.move_to(&to_imap, &other).await;
    f.settled().await;
    let flags = f
        .other_server_flags("Refused by IMAP")
        .expect("on the server");
    assert!(
        !flags.iter().any(|k| TAGS.contains(&k.as_str())),
        "{flags:?}"
    );

    f.demo.gmail.inject(
        nail_proto_gmail::testing::InjectedError::status(409)
            .method("POST")
            .on("/labels")
            .times(20),
    );
    let to_gmail = f.work_message("Refused by Gmail").await;
    f.move_to(&to_gmail, &gmail).await;
    f.settled().await;
    let labels = f.gmail_labels("Refused by Gmail").expect("on the server");
    assert!(
        !labels.iter().any(|l| TAGS.contains(&l.as_str())),
        "{labels:?}"
    );

    f.demo
        .graph
        .with_mailbox(None, |mb, _| mb.refuse_message_categories = true);
    let to_exchange = f.work_message("Refused by Exchange").await;
    f.move_to(&to_exchange, &exchange).await;
    f.settled().await;
    let categories = f
        .exchange_categories("Refused by Exchange")
        .expect("on the server");
    assert!(categories.is_empty(), "{categories:?}");
    let inbox = f.demo.graph.folder_id(None, "inbox");
    let copies = f
        .demo
        .graph
        .messages_in(None, &inbox)
        .into_iter()
        .filter(|m| contains(&m.raw, "Subject: Refused by Exchange\r\n"))
        .count();
    assert_eq!(copies, 1, "one copy");
    f.service.shutdown().await;
}
