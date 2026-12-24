//! The demo's mail accounts with Gmail and Exchange switched on and a second
//! IMAP account, for tests of mail that goes from one account into another
//! (`tags_across_accounts.rs`, `moves_between_accounts.rs`).

use nail_api::accounts::SecretKind;
use nail_api::engine::SecretStore;
use nail_api::{AccountId, Folder, FolderRole, MessageSummary, MoveTarget, Request, SecretRef};
use nail_core::demo::{
    DemoMulti, MULTI_NEW_EMAIL, MULTI_NEW_PASSWORD, MULTI_WORK_ID, start_demo_multi,
};
use nail_core::{Service, ServiceOptions};
use tempfile::TempDir;

use crate::common::{eventually, folders, messages, ok};

/// The second IMAP account (the demo's discoverable server).
pub(crate) const OTHER: &str = "other";

pub(crate) struct Fixture {
    pub(crate) demo: DemoMulti,
    pub(crate) service: Service,
    config: TempDir,
    data: TempDir,
}

/// The demo's accounts with Gmail and Exchange switched on, plus a second
/// IMAP account.
pub(crate) async fn setup() -> Fixture {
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
    let service = open(&demo, &data, &config);
    Fixture {
        demo,
        service,
        config,
        data,
    }
}

/// A service on the demo's accounts and these directories.
fn open(demo: &DemoMulti, data: &TempDir, config: &TempDir) -> Service {
    let options = ServiceOptions::new(data.path(), config.path());
    Service::open(demo.service_options(options)).unwrap()
}

impl Fixture {
    /// Stops the service, runs `meanwhile` and starts it again on the same
    /// data.
    pub(crate) async fn restart(self, meanwhile: impl FnOnce(&DemoMulti)) -> Self {
        let Self {
            demo,
            service,
            config,
            data,
        } = self;
        service.shutdown().await;
        drop(service);
        meanwhile(&demo);
        let service = open(&demo, &data, &config);
        Self {
            demo,
            service,
            config,
            data,
        }
    }

    pub(crate) async fn sync(&self, account: &str) {
        ok(
            &self.service,
            Request::SyncNow {
                account_id: Some(AccountId::new(account)),
            },
        )
        .await;
    }

    /// The account's Inbox once it is listed.
    pub(crate) async fn inbox(&self, account: &str) -> Folder {
        eventually("the account's Inbox", || async {
            inbox_of(&self.service, account).await.is_some()
        })
        .await;
        inbox_of(&self.service, account).await.unwrap()
    }

    /// The local message with `subject` in the work Inbox, once synced.
    pub(crate) async fn work_message(&self, subject: &str) -> MessageSummary {
        let inbox = self.inbox(MULTI_WORK_ID).await;
        eventually("the tagged mail synced", || async {
            self.sync(MULTI_WORK_ID).await;
            with_subject(&self.service, &inbox, subject).await.is_some()
        })
        .await;
        with_subject(&self.service, &inbox, subject).await.unwrap()
    }

    pub(crate) async fn move_to(&self, message: &MessageSummary, folder: &Folder) {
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
    pub(crate) async fn settled(&self) {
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

pub(crate) fn contains(raw: &[u8], text: &str) -> bool {
    raw.windows(text.len()).any(|w| w == text.as_bytes())
}

pub(crate) async fn inbox_of(service: &Service, account: &str) -> Option<Folder> {
    folders(service, account)
        .await
        .into_iter()
        .find(|f| f.role == FolderRole::Inbox && !f.path.starts_with('@'))
}

pub(crate) async fn with_subject(
    service: &Service,
    folder: &Folder,
    subject: &str,
) -> Option<MessageSummary> {
    messages(service, &folder.id)
        .await
        .into_iter()
        .find(|m| m.subject == subject)
}
