//! [`nail_mcp::CoreData`]: the `McpData` the core gets by implementing
//! `CoreAccess` — requests map to the Client API, raw sources come from the
//! blob store, attachments are the ones the core decodes for the reader.

use std::sync::Mutex;

use base64::Engine as _;
use nail_api::security::{
    CryptoTechnology, DecryptionState, EncryptionInfo, HeaderProtection, SecurityStatus,
};
use nail_api::{
    Account, AccountKind, ApiError, ErrorCode, Event, Folder, FolderRole, MessageId, Request,
    Response, SearchQuery, UiContext,
};
use nail_mcp::{CoreAccess, CoreData, McpData, SearchOutcome};
use nail_store::{BlobStore, Store, StoredMessage};

struct FakeCore {
    store: Store,
    blobs: BlobStore,
    requests: Mutex<Vec<String>>,
    events: Mutex<Vec<Event>>,
    /// What the reader reports for every message (`None` = not protected).
    security: Option<SecurityStatus>,
    /// The bytes `GetMessageAttachment` answers instead of the message's
    /// own (a key locked since `GetMessage`).
    other_bytes: Option<Vec<u8>>,
}

impl FakeCore {
    /// The raw message; a body that is not there is "downloaded" ([`RAW_M1`]).
    ///
    /// [`RAW_M1`]: crate::common::RAW_M1
    fn downloaded(&self, id: &MessageId) -> Vec<u8> {
        let mut stored = self.store.get_message(id).unwrap();
        let hash = stored.blob_hash.clone().unwrap_or_else(|| {
            let hash = self.blobs.put(crate::common::RAW_M1).unwrap();
            stored.blob_hash = Some(hash.clone());
            self.store.upsert_message(&stored).unwrap();
            hash
        });
        self.blobs.get(&hash).unwrap()
    }
}

/// The status of an encrypted message in `state`.
fn encrypted(state: DecryptionState, inline_pgp: bool) -> SecurityStatus {
    SecurityStatus {
        technology: CryptoTechnology::OpenPgp,
        signatures: vec![],
        encryption: Some(EncryptionInfo {
            state,
            key_id: None,
            recipients: vec![],
            algorithm: None,
        }),
        header_protection: HeaderProtection::None,
        partial: inline_pgp,
        inline_pgp,
    }
}

fn name(request: &Request) -> String {
    serde_json::to_value(request).unwrap()["type"]
        .as_str()
        .unwrap()
        .to_owned()
}

impl CoreAccess for FakeCore {
    fn handle(&self, request: Request) -> impl Future<Output = Response> + Send {
        std::future::ready({
            self.requests.lock().unwrap().push(name(&request));
            match request {
                Request::ListAccounts => Response::Accounts {
                    accounts: vec![Account {
                        id: "work".into(),
                        name: "Work".into(),
                        email: "me@work.example".into(),
                        kind: AccountKind::Imap,
                    }],
                },
                Request::ListVirtualAccounts => Response::VirtualAccounts {
                    virtual_accounts: vec![],
                },
                Request::ListRules => Response::Error {
                    code: ErrorCode::Unsupported,
                    message: "rules arrive with WP22".into(),
                    localized: None,
                },
                Request::GetUiContext => Response::UiContext {
                    context: UiContext {
                        message_id: Some("m1".into()),
                        ..UiContext::default()
                    },
                },
                Request::GetMessage { id } => {
                    let mut body =
                        nail_mime::parse_message(&self.downloaded(&id)).into_body(id.clone());
                    body.security.clone_from(&self.security);
                    Response::Message {
                        message: Box::new(body),
                    }
                }
                Request::GetMessageAttachment { message_id, index } => {
                    let content =
                        nail_mime::attachment_content(&self.downloaded(&message_id), index)
                            .unwrap();
                    Response::AttachmentData {
                        mime: content.info.mime,
                        data: base64::engine::general_purpose::STANDARD
                            .encode(self.other_bytes.as_ref().unwrap_or(&content.data)),
                    }
                }
                // One local hit and one found only by the server search.
                Request::Search { query } => Response::SearchResults {
                    offset: query.offset,
                    total: 7,
                    hits: vec![
                        nail_api::SearchHit {
                            message: crate::common::summary("m1", "work", "inbox", "t1"),
                            score: 1.0,
                            from_server: false,
                        },
                        nail_api::SearchHit {
                            message: crate::common::summary("m9", "work", "lists", "t9"),
                            score: 0.0,
                            from_server: true,
                        },
                    ],
                    server: Some(nail_api::search::ServerSearch {
                        accounts: vec!["work".into()],
                        hits: 1,
                        failed: vec![],
                    }),
                },
                _ => Response::Done,
            }
        })
    }

    fn store(&self) -> &Store {
        &self.store
    }

    fn blobs(&self) -> &BlobStore {
        &self.blobs
    }

    fn emit(&self, event: Event) {
        self.events.lock().unwrap().push(event);
    }

    fn is_encrypted(&self, id: &MessageId) -> impl Future<Output = Result<bool, ApiError>> + Send {
        std::future::ready({
            // The core answers from its reader; the fake knows m3.
            self.requests
                .lock()
                .unwrap()
                .push(format!("is_encrypted {id}"));
            Ok(id.as_str() == "m3")
        })
    }
}

fn core(dir: &std::path::Path) -> FakeCore {
    let store = Store::open_in_memory().unwrap();
    let blobs = BlobStore::open(dir).unwrap();
    store
        .upsert_account(&Account {
            id: "work".into(),
            name: "Work".into(),
            email: "me@work.example".into(),
            kind: AccountKind::Imap,
        })
        .unwrap();
    store
        .upsert_folder(&Folder {
            id: "work-inbox".into(),
            account_id: "work".into(),
            parent_id: None,
            name: "Inbox".into(),
            path: "INBOX".into(),
            role: FolderRole::Inbox,
            unread: 0,
            total: 0,
        })
        .unwrap();
    let mut m1 = StoredMessage::new(crate::common::summary("m1", "work", "work-inbox", "t1"));
    m1.blob_hash = Some(blobs.put(crate::common::RAW_M1).unwrap());
    store.upsert_message(&m1).unwrap();
    let encrypted = b"Content-Type: multipart/encrypted; protocol=\"application/pgp-encrypted\"\r\n\r\n--x--\r\n";
    let mut m3 = StoredMessage::new(crate::common::summary("m3", "work", "work-inbox", "t3"));
    m3.blob_hash = Some(blobs.put(encrypted).unwrap());
    store.upsert_message(&m3).unwrap();
    FakeCore {
        store,
        blobs,
        requests: Mutex::new(Vec::new()),
        events: Mutex::new(Vec::new()),
        security: None,
        other_bytes: None,
    }
}

/// Attachments of encrypted mail: served when the reader decrypted the
/// message, else a clear error, never a part of the encrypted message.
#[tokio::test]
async fn attachments_of_encrypted_mail_are_decrypted_or_refused() {
    let dir = tempfile::tempdir().unwrap();
    let m1 = MessageId::new("m1");
    let mut data = CoreData(core(dir.path()));

    data.0.security = Some(encrypted(DecryptionState::Decrypted, false));
    assert_eq!(data.attachment(&m1, 0).await.unwrap().data, b"a,b");
    for (state, code) in [
        (DecryptionState::Locked, ErrorCode::Locked),
        (DecryptionState::NoKey, ErrorCode::NoKey),
        (DecryptionState::Failed, ErrorCode::Crypto),
        (DecryptionState::Unsupported, ErrorCode::Crypto),
    ] {
        data.0.security = Some(encrypted(state, false));
        let err = data.attachment(&m1, 0).await.unwrap_err();
        assert_eq!(err.code, code, "{state:?}");
        // A plain file next to an inline PGP text was never encrypted.
        data.0.security = Some(encrypted(state, true));
        assert_eq!(data.attachment(&m1, 0).await.unwrap().data, b"a,b");
    }

    // A part that is itself PGP next to a locked inline text is refused.
    let armored = b"From: a@example.org\r\nMIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=b\r\n\r\n\
--b\r\nContent-Type: text/plain\r\n\r\nHi\r\n\
--b\r\nContent-Type: text/plain; name=a.asc\r\n\
Content-Disposition: attachment; filename=a.asc\r\n\r\n\
-----BEGIN PGP MESSAGE-----\r\n--b--\r\n";
    let mut m5 = StoredMessage::new(crate::common::summary("m5", "work", "work-inbox", "t5"));
    m5.blob_hash = Some(data.0.blobs.put(armored).unwrap());
    data.0.store.upsert_message(&m5).unwrap();
    data.0.security = Some(encrypted(DecryptionState::Locked, true));
    let err = data.attachment(&"m5".into(), 0).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::Locked);

    // The key was locked after the message was read.
    data.0.security = Some(encrypted(DecryptionState::Decrypted, false));
    data.0.other_bytes = Some(b"ciphertext".to_vec());
    let err = data.attachment(&m1, 0).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
}

/// A caller that asked before the body was downloaded was told "not
/// encrypted": the call that downloads it never decrypts.
#[tokio::test]
async fn an_attachment_fetched_with_the_body_is_never_decrypted_unasked() {
    let dir = tempfile::tempdir().unwrap();
    let mut data = CoreData(core(dir.path()));
    for id in ["h1", "h2"] {
        let headers = StoredMessage::new(crate::common::summary(id, "work", "work-inbox", id));
        data.0.store.upsert_message(&headers).unwrap();
    }
    // Plain mail is served at once.
    assert_eq!(data.attachment(&"h1".into(), 0).await.unwrap().data, b"a,b");
    data.0.security = Some(encrypted(DecryptionState::Decrypted, false));
    let h2 = MessageId::new("h2");
    let err = data.attachment(&h2, 0).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::Forbidden);
    // Now the body is there, and with it the answer to `is_encrypted`.
    assert_eq!(data.attachment(&h2, 0).await.unwrap().data, b"a,b");
}

#[tokio::test]
async fn core_data_reads_through_requests_store_and_blobs() {
    let dir = tempfile::tempdir().unwrap();
    let data = CoreData(core(dir.path()));
    let m1 = MessageId::new("m1");

    assert_eq!(data.accounts().await.unwrap()[0].id.as_str(), "work");
    assert_eq!(data.virtual_accounts().await.unwrap().len(), 0);
    assert_eq!(
        data.message_summary(&m1).await.unwrap().subject,
        "Subject of m1"
    );
    assert_eq!(data.raw_message(&m1).await.unwrap(), crate::common::RAW_M1);

    let attachment = data.attachment(&m1, 0).await.unwrap();
    assert_eq!(attachment.filename.as_deref(), Some("plan.csv"));
    assert_eq!(attachment.mime, "text/csv");
    assert_eq!(attachment.data, b"a,b");
    assert_eq!(
        data.attachment(&m1, 7).await.unwrap_err().code,
        ErrorCode::NotFound
    );

    // The encrypted gate is the core's answer (its reader), not a guess
    // from the raw bytes.
    assert!(!data.is_encrypted(&m1).await.unwrap());
    assert!(data.is_encrypted(&"m3".into()).await.unwrap());
    assert!(
        data.0
            .requests
            .lock()
            .unwrap()
            .contains(&"is_encrypted m3".to_owned())
    );
    assert_eq!(
        data.message_summary(&"nope".into()).await.unwrap_err().code,
        ErrorCode::NotFound
    );

    // Errors and unexpected answers of the core become ApiErrors.
    let err: ApiError = data.rules_text().await.unwrap_err();
    assert_eq!(err.code, ErrorCode::Unsupported);
    let err = data.folders(&"work".into()).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::Internal, "Done is not Folders");

    assert_eq!(
        data.ui_context().await.unwrap().message_id,
        Some("m1".into())
    );
    let query = SearchQuery {
        text: "x".into(),
        account_id: None,
        folder_id: None,
        offset: 3,
        limit: 5,
        sort: nail_api::search::SearchSort::default(),
    };
    // MCP pages over local hits only: server hits and their count go.
    let SearchOutcome::Hits {
        offset,
        total,
        hits,
    } = data.search(query).await.unwrap()
    else {
        panic!("no hits")
    };
    assert_eq!((offset, total), (3, 6));
    assert_eq!(hits.len(), 1);
    assert!(!hits[0].from_server);

    data.emit(Event::McpClientsChanged);
    assert_eq!(data.0.events.lock().unwrap().len(), 1);
    let requests = data.0.requests.lock().unwrap().clone();
    assert!(requests.contains(&"ListRules".to_owned()), "{requests:?}");
}

/// M4a: writes and other queries go through the core's handler (its
/// operation queue); without overrides the server uses its own broker and
/// English texts.
#[tokio::test]
async fn core_data_writes_through_the_handler() {
    let dir = tempfile::tempdir().unwrap();
    let data = CoreData(core(dir.path()));
    let by = nail_api::agents::ActionAttribution::new(
        nail_api::agents::ActionActor::mcp_client("c1"),
        "Claude",
    );
    let response = data
        .write(
            &by,
            None,
            Request::UpdateFlags {
                message_ids: vec!["m1".into()],
                change: nail_api::FlagChange::default(),
            },
        )
        .await
        .unwrap();
    assert_eq!(response, Response::Done);
    assert_eq!(
        data.query(Request::ListRules).await.unwrap_err().code,
        ErrorCode::Unsupported
    );
    let requests = data.0.requests.lock().unwrap().clone();
    assert!(requests.contains(&"UpdateFlags".to_owned()), "{requests:?}");
    assert!(data.confirmations().is_none());
    assert_eq!(
        data.render(&nail_api::LocalizedMessage::new("mcp-tool-value-yes")),
        "Yes"
    );
}
