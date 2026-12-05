//! M2a (ADR 0034): end-to-end encryption and data protection in the core,
//! against the `demo-multi` mock servers: OpenPGP and S/MIME round trips
//! between the two demo accounts (sent over the mock SMTP server,
//! delivered to the POP3 account), header protection on the wire, Bcc
//! copies, tampered signatures, Autocrypt learning a key from one message,
//! sender authentication and link warnings, key management requests, the
//! Autocrypt setup message, decrypted indexing and encryption at rest.

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
use common::{
    Multi, TIMEOUT, body, eventually, files_under, messages_in, request, until_some, update_account,
};

use std::sync::Arc;
use std::time::Duration;

use nail_api::accounts::ComposerMode;
use nail_api::compose::{SendCopy, SendCopyKind, SendCopyState};
use nail_api::engine::{BoxFuture, EngineError};
use nail_api::security::{
    AuthVerdict, AutocryptRecommendation, ChainState, CryptoTechnology, DecryptionState,
    HeaderProtection, KeyEncoding, KeyFilter, KeyLookupSource, KeySource, MessageWarning,
    SecuritySettings, SendCrypto, SignatureState, TrustDecision, TrustLevel, VaultState,
};
use nail_api::{
    AccountId, Address, Draft, ErrorCode, FolderRole, MessageSummary, OutboxEntry, OutboxId,
    OutboxState, Request, Response, SearchQuery,
};
use nail_core::demo::{MULTI_HOME_EMAIL, MULTI_HOME_ID, MULTI_WORK_EMAIL, MULTI_WORK_ID};
use nail_core::{Service, ServiceOptions};
use nail_pgp::discovery::{HttpClient, HttpResponse};
use nail_testkit::{CryptoFixtures, crypto_fixture};
use serde_json::json;

type Fixture = Multi;

async fn setup() -> Fixture {
    let f = Multi::start().await;
    f.demo.seed_security(&f.service).await.unwrap();
    eventually("both accounts synced", || async {
        messages_in(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .len()
            == 15
            && messages_in(&f.service, MULTI_HOME_ID, FolderRole::Inbox)
                .await
                .len()
                == 3
    })
    .await;
    f
}

fn draft(to: &str, subject: &str, text: &str) -> Draft {
    Draft {
        id: None,
        identity_id: MULTI_WORK_EMAIL.into(),
        to: vec![Address {
            name: None,
            email: to.into(),
        }],
        cc: vec![],
        bcc: vec![],
        subject: subject.into(),
        mode: ComposerMode::Plain,
        text: text.into(),
        html: None,
        markdown: None,
        attachments: vec![],
        context: None,
        signature: nail_api::SignatureChoice::Identity,
        markdown_part: false,
        automatic: None,
        crypto: None,
    }
}

/// Saves and sends a draft; returns the send response.
async fn send(f: &Fixture, draft: Draft, crypto: Option<SendCrypto>) -> Response {
    let Response::DraftSaved { draft_id } = request(&f.service, Request::SaveDraft { draft }).await
    else {
        panic!("draft not saved")
    };
    request(
        &f.service,
        Request::SendDraft {
            draft_id,
            delay_secs: Some(0),
            send_at: None,
            crypto,
            expected_revision: None,
        },
    )
    .await
}

/// What the SMTP server received: `(envelope recipients, data)`.
fn received(f: &Fixture) -> Vec<(Vec<String>, String)> {
    f.control("smtp-messages", &json!({}))
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["to"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| t.as_str().unwrap().to_owned())
                    .collect(),
                m["data"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// Waits until the SMTP server got `count` messages in total.
async fn received_count(f: &Fixture, count: usize) -> Vec<(Vec<String>, String)> {
    eventually("the SMTP server received the mail", || async {
        received(f).len() >= count
    })
    .await;
    received(f)
}

/// Delivers raw mail to the POP3 "home" account and waits for it.
async fn deliver_home(f: &Fixture, raw: &str) -> MessageSummary {
    let before: Vec<_> = messages_in(&f.service, MULTI_HOME_ID, FolderRole::Inbox)
        .await
        .into_iter()
        .map(|m| m.id)
        .collect();
    f.control("pop3-deliver", &json!({ "raw": raw }));
    request(
        &f.service,
        Request::SyncNow {
            account_id: Some(AccountId::new(MULTI_HOME_ID)),
        },
    )
    .await;
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    loop {
        if let Some(new) = messages_in(&f.service, MULTI_HOME_ID, FolderRole::Inbox)
            .await
            .into_iter()
            .find(|m| !before.contains(&m.id))
        {
            return new;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "POP3 mail not downloaded"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Delivers raw mail to the IMAP "work" account's INBOX and waits for it.
async fn deliver_work(f: &Fixture, raw: &str, subject: &str) -> MessageSummary {
    f.control("imap-deliver", &json!({ "raw": raw }));
    request(
        &f.service,
        Request::SyncNow {
            account_id: Some(AccountId::new(MULTI_WORK_ID)),
        },
    )
    .await;
    let mut found = None;
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    while found.is_none() {
        found = messages_in(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .into_iter()
            .find(|m| m.subject == subject);
        assert!(
            tokio::time::Instant::now() < deadline,
            "{subject} not synced"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    found.unwrap()
}

fn signed_encrypted() -> SendCrypto {
    SendCrypto {
        sign: true,
        encrypt: true,
        technology: None,
        protect_headers: None,
    }
}

/// What the work identity knows about sending to alice (no lookup).
async fn alice_keys(f: &Fixture) -> nail_api::security::RecipientKeysReport {
    match request(
        &f.service,
        Request::CheckRecipientKeys {
            identity_id: MULTI_WORK_EMAIL.into(),
            recipients: vec!["alice@example.org".into()],
            lookup: false,
        },
    )
    .await
    {
        Response::RecipientKeys { report } => *report,
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test]
async fn openpgp_round_trip_with_header_protection() {
    let f = setup().await;
    let sent = send(
        &f,
        draft(
            MULTI_HOME_EMAIL,
            "Secret plans",
            "The rocket leaves at dawn.",
        ),
        Some(signed_encrypted()),
    )
    .await;
    assert!(matches!(sent, Response::SendQueued { .. }), "{sent:?}");
    let mail = received_count(&f, 1).await;
    let (to, data) = &mail[0];
    assert_eq!(to, &[MULTI_HOME_EMAIL.to_owned()]);
    // On the wire: PGP/MIME, the subject hidden, the body unreadable, the
    // sender's Autocrypt key attached.
    assert!(data.contains("multipart/encrypted"), "{data}");
    assert!(data.contains("Subject: ..."), "{data}");
    assert!(!data.contains("Secret plans"), "{data}");
    assert!(!data.contains("rocket"), "{data}");
    assert!(data.contains("Autocrypt: addr=ada@work.example"), "{data}");
    assert!(data.contains("prefer-encrypt=mutual"), "{data}");

    // The home account reads it: decrypted, the signature valid, the real
    // subject back from the protected headers.
    let message = deliver_home(&f, data).await;
    assert_eq!(message.subject, "...");
    let shown = body(&f.service, &message.id).await;
    let security = shown.security.clone().expect("a security status");
    assert_eq!(security.technology, CryptoTechnology::OpenPgp);
    assert_eq!(
        security.encryption.as_ref().map(|e| e.state),
        Some(DecryptionState::Decrypted)
    );
    assert_eq!(security.signatures.len(), 1);
    assert_eq!(security.signatures[0].state, SignatureState::Valid);
    assert!(security.signatures[0].signer_matches_from);
    assert_eq!(security.signatures[0].trust, TrustLevel::Own);
    assert_eq!(security.header_protection, HeaderProtection::Protected);
    assert_eq!(shown.headers.subject, "Secret plans");
    assert!(shown.text.contains("rocket"));

    // Only the findings are cached, never the decrypted text.
    let cached = f
        .service
        .store()
        .message_security(&message.id)
        .unwrap()
        .expect("cached");
    assert_eq!(cached.status, shown.security);
    let blob_dir = f.data_dir.path().join("nail.sqlite3");
    let db = std::fs::read(&blob_dir).unwrap();
    assert!(!db.windows(6).any(|w| w == b"rocket"));

    // The Sent copy (encrypted to the sender too) reads the same.
    eventually("the Sent copy", || async {
        !messages_in(&f.service, MULTI_WORK_ID, FolderRole::Sent)
            .await
            .is_empty()
    })
    .await;
    let copy = messages_in(&f.service, MULTI_WORK_ID, FolderRole::Sent)
        .await
        .remove(0);
    let copy = body(&f.service, &copy.id).await;
    assert_eq!(copy.headers.subject, "Secret plans");
    assert_eq!(
        copy.security.unwrap().encryption.unwrap().state,
        DecryptionState::Decrypted
    );
    f.service.shutdown().await;
}

#[tokio::test]
async fn tampered_openpgp_signature_is_invalid() {
    let f = setup().await;
    let sign_only = SendCrypto {
        sign: true,
        ..SendCrypto::none()
    };
    send(
        &f,
        draft(MULTI_HOME_EMAIL, "Signed note", "Pay 10 EUR to Grace."),
        Some(sign_only),
    )
    .await;
    let mail = received_count(&f, 1).await;
    let data = &mail[0].1;
    assert!(data.contains("multipart/signed"), "{data}");
    let good = deliver_home(&f, data).await;
    let shown = body(&f.service, &good.id).await;
    assert_eq!(
        shown.security.unwrap().signatures[0].state,
        SignatureState::Valid
    );
    let tampered = data
        .replace("Pay 10 EUR", "Pay 99 EUR")
        .replace("Message-ID: <", "Message-ID: <tampered-");
    let bad = deliver_home(&f, &tampered).await;
    let shown = body(&f.service, &bad.id).await;
    assert_eq!(
        shown.security.unwrap().signatures[0].state,
        SignatureState::Invalid
    );
    f.service.shutdown().await;
}

#[tokio::test]
async fn smime_round_trip() {
    let f = setup().await;
    let crypto = SendCrypto {
        technology: Some(CryptoTechnology::Smime),
        ..signed_encrypted()
    };
    let sent = send(
        &f,
        draft(MULTI_HOME_EMAIL, "S/MIME hello", "Certified greetings."),
        Some(crypto),
    )
    .await;
    assert!(matches!(sent, Response::SendQueued { .. }), "{sent:?}");
    let mail = received_count(&f, 1).await;
    let data = &mail[0].1;
    assert!(data.contains("application/pkcs7-mime"), "{data}");
    assert!(data.contains("Subject: S/MIME hello"), "{data}");
    assert!(!data.contains("Certified greetings"), "{data}");
    let message = deliver_home(&f, data).await;
    let shown = body(&f.service, &message.id).await;
    let security = shown.security.unwrap();
    assert_eq!(security.technology, CryptoTechnology::Smime);
    assert_eq!(
        security.encryption.unwrap().state,
        DecryptionState::Decrypted
    );
    assert_eq!(security.signatures[0].state, SignatureState::Valid);
    assert_eq!(
        security.signatures[0].chain.as_ref().unwrap().state,
        ChainState::Valid
    );
    assert!(shown.text.contains("Certified greetings"));
    f.service.shutdown().await;
}

#[tokio::test]
async fn bcc_recipients_get_their_own_encrypted_copy() {
    let f = setup().await;
    let mut d = draft(MULTI_HOME_EMAIL, "With Bcc", "Hello.");
    // The sender's own address as a Bcc recipient: it has a key.
    d.bcc = vec![Address {
        name: None,
        email: MULTI_WORK_EMAIL.into(),
    }];
    let crypto = SendCrypto {
        encrypt: true,
        ..SendCrypto::none()
    };
    let sent = send(&f, d, Some(crypto)).await;
    assert!(matches!(sent, Response::SendQueued { .. }), "{sent:?}");
    let mail = received_count(&f, 2).await;
    let envelopes: Vec<&Vec<String>> = mail.iter().map(|(to, _)| to).collect();
    assert!(envelopes.contains(&&vec![MULTI_HOME_EMAIL.to_owned()]));
    assert!(envelopes.contains(&&vec![MULTI_WORK_EMAIL.to_owned()]));
    for (_, data) in &mail {
        assert!(data.contains("multipart/encrypted"), "{data}");
        assert!(!data.contains("Bcc:"), "{data}");
    }
    f.service.shutdown().await;
}

/// Encrypt only (each Bcc recipient gets a copy of their own).
fn encrypt_only() -> SendCrypto {
    SendCrypto {
        encrypt: true,
        ..SendCrypto::none()
    }
}

/// The outbox entry once it is in `state`.
async fn entry_in(f: &Fixture, id: &OutboxId, state: OutboxState) -> OutboxEntry {
    until_some("the outbox entry's state", || async {
        let Response::Outbox { entries } = request(&f.service, Request::ListOutbox).await else {
            panic!("no outbox")
        };
        entries
            .into_iter()
            .find(|e| &e.id == id && e.state == state)
    })
    .await
}

/// Waits until the outbox no longer lists `id` (sent or given up).
async fn entry_gone(f: &Fixture, id: &OutboxId) {
    eventually("the outbox entry finished", || async {
        let Response::Outbox { entries } = request(&f.service, Request::ListOutbox).await else {
            panic!("no outbox")
        };
        entries.iter().all(|e| &e.id != id)
    })
    .await;
}

/// The messages in the work account's Sent folder (encrypted copies hide
/// their subject).
async fn sent_copies(f: &Fixture) -> usize {
    messages_in(&f.service, MULTI_WORK_ID, FolderRole::Sent)
        .await
        .len()
}

/// Sends an encrypted draft and waits until its entry failed.
async fn send_until_failed(f: &Fixture, draft: Draft) -> OutboxEntry {
    let Response::SendQueued { entry } = send(f, draft, Some(encrypt_only())).await else {
        panic!("not queued")
    };
    entry_in(f, &entry.id, OutboxState::Failed).await
}

/// `RetrySend`, which must queue the entry again.
async fn retry(f: &Fixture, id: &OutboxId) {
    let retried = request(
        &f.service,
        Request::RetrySend {
            outbox_id: id.clone(),
        },
    )
    .await;
    assert!(
        matches!(retried, Response::SendQueued { .. }),
        "{retried:?}"
    );
}

/// `DismissSend`, which must finish the entry.
async fn dismiss(f: &Fixture, id: &OutboxId) {
    let dismissed = request(
        &f.service,
        Request::DismissSend {
            outbox_id: id.clone(),
        },
    )
    .await;
    assert!(matches!(dismissed, Response::Done), "{dismissed:?}");
    entry_gone(f, id).await;
}

/// The kind and state of each copy of an entry.
fn copy_states(entry: &OutboxEntry) -> Vec<(SendCopyKind, SendCopyState)> {
    entry.copies.iter().map(|c| (c.kind, c.state)).collect()
}

fn conflict_id(response: &Response) -> Option<&str> {
    match response {
        Response::Error {
            code: ErrorCode::Conflict,
            localized,
            ..
        } => localized.as_ref().map(|l| l.id.as_str()),
        _ => None,
    }
}

/// R12 (ADR 0272): the server refuses the Bcc copy after the visible copy
/// went out. The entry fails partly sent and names who did not get it; it
/// can no longer become a draft; a retry sends only the Bcc copy (the
/// visible recipients get the message exactly once, the Sent copy is filed
/// once); giving up finishes it.
#[tokio::test]
async fn a_refused_bcc_copy_is_retried_alone_and_can_be_given_up() {
    let f = setup().await;
    let sent_before = sent_copies(&f).await;
    f.demo
        .smtp
        .reject_recipient(MULTI_WORK_EMAIL, 550, "5.1.1 No such user");
    let mut d = draft(MULTI_HOME_EMAIL, "Partly sent", "Hello.");
    d.bcc = vec![Address {
        name: None,
        email: MULTI_WORK_EMAIL.into(),
    }];
    let failed = send_until_failed(&f, d).await;
    let entry = failed.clone();
    assert!(failed.partly_sent(), "{failed:?}");
    assert_eq!(failed.missing_recipients(), [MULTI_WORK_EMAIL]);
    assert_eq!(
        copy_states(&failed),
        [
            (SendCopyKind::Visible, SendCopyState::Sent),
            (SendCopyKind::Bcc, SendCopyState::Failed)
        ]
    );
    assert_eq!(failed.copies[1].error, Some(ErrorCode::Rejected));
    assert_eq!(failed.error, Some(ErrorCode::Rejected));
    assert!(
        failed
            .message
            .as_deref()
            .is_some_and(|m| m.contains(&format!("not sent to {MULTI_WORK_EMAIL}"))),
        "{failed:?}"
    );
    eventually("the Sent copy is filed", || async {
        sent_copies(&f).await == sent_before + 1
    })
    .await;
    let refused = request(
        &f.service,
        Request::CancelSend {
            outbox_id: entry.id.clone(),
        },
    )
    .await;
    assert_eq!(
        conflict_id(&refused),
        Some("outbox-partly-sent"),
        "{refused:?}"
    );

    retry(&f, &entry.id).await;
    let again = entry_in(&f, &entry.id, OutboxState::Failed).await;
    assert_eq!(again.attempts, 1, "a retry counts its attempts afresh");
    assert_eq!(again.copies, failed.copies);
    let mail = received(&f);
    assert_eq!(mail.len(), 1, "the visible copy went out once");
    assert_eq!(mail[0].0, [MULTI_HOME_EMAIL]);

    dismiss(&f, &entry.id).await;
    let Response::Drafts { drafts } = request(&f.service, Request::ListDrafts).await else {
        panic!("no drafts")
    };
    assert!(drafts.iter().all(|d| d.subject != "Partly sent"));
    for (request_for, wanted) in [
        (
            Request::RetrySend {
                outbox_id: entry.id.clone(),
            },
            "outbox-not-failed",
        ),
        (
            Request::DismissSend {
                outbox_id: entry.id.clone(),
            },
            "outbox-not-partly-sent",
        ),
    ] {
        let answer = request(&f.service, request_for).await;
        assert_eq!(conflict_id(&answer), Some(wanted), "{answer:?}");
    }
    assert_eq!(sent_copies(&f).await, sent_before + 1);
    assert_eq!(received(&f).len(), 1);
    f.service.shutdown().await;
}

/// R12 (ADR 0272): a retry that succeeds sends only the copy that was
/// refused; the copy that went out is not sent again. The Sent copy is
/// filed once, after the first attempt that sent a copy; the draft goes
/// when no copy is missing.
#[tokio::test]
async fn a_retry_sends_only_the_missing_copy() {
    let f = setup().await;
    let sent_before = sent_copies(&f).await;
    // The first copy's recipient is refused once, then accepted.
    f.demo
        .smtp
        .fail("RCPT", 550, "5.7.1 Refused for now", Some(1));
    let mut d = draft(MULTI_HOME_EMAIL, "Only Bcc", "Hello.");
    d.to = vec![];
    d.bcc = vec![
        Address {
            name: None,
            email: MULTI_HOME_EMAIL.into(),
        },
        Address {
            name: None,
            email: MULTI_WORK_EMAIL.into(),
        },
    ];
    let failed = send_until_failed(&f, d).await;
    let entry = failed.clone();
    assert_eq!(
        copy_states(&failed),
        [
            (SendCopyKind::Bcc, SendCopyState::Failed),
            (SendCopyKind::Bcc, SendCopyState::Sent)
        ],
        "a refused copy does not stop the others"
    );
    let delivered = received(&f);
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].0, failed.copies[1].recipients);
    // A copy went out: the Sent copy is filed although the first failed.
    eventually("the Sent copy is filed", || async {
        sent_copies(&f).await == sent_before + 1
    })
    .await;

    retry(&f, &entry.id).await;
    entry_gone(&f, &entry.id).await;
    let mail = received_count(&f, 2).await;
    assert_eq!(mail.len(), 2, "each copy went out once");
    assert_eq!(mail[1].0, failed.copies[0].recipients);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(sent_copies(&f).await, sent_before + 1, "filed once");
    let Response::Drafts { drafts } = request(&f.service, Request::ListDrafts).await else {
        panic!("no drafts")
    };
    assert!(drafts.iter().all(|d| d.subject != "Only Bcc"));
    f.service.shutdown().await;
}

/// The `Message-ID` header of raw mail (without angle brackets).
fn message_id_of(raw: &str) -> String {
    raw.lines()
        .take_while(|line| !line.is_empty())
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("message-id")
                .then(|| value.trim().trim_matches(['<', '>']).to_owned())
        })
        .unwrap_or_else(|| panic!("no Message-ID in {raw}"))
}

/// R14 (ADR 0278): the server refuses the Bcc copy; after `RetrySend` the
/// Bcc copy carries the Message-ID of the visible copy that went out in the
/// first attempt (stored with the outbox entry), so all recipients see one
/// message.
#[tokio::test]
async fn a_retried_bcc_copy_keeps_the_first_message_id() {
    let f = setup().await;
    f.demo
        .smtp
        .reject_recipient(MULTI_WORK_EMAIL, 550, "5.1.1 No such user");
    let mut d = draft(MULTI_HOME_EMAIL, "One Message-ID", "Hello.");
    d.bcc = vec![Address {
        name: None,
        email: MULTI_WORK_EMAIL.into(),
    }];
    let failed = send_until_failed(&f, d).await;
    let first = received(&f);
    assert_eq!(first.len(), 1, "only the visible copy went out");
    // The id is stored with the entry: a later claim gets it back.
    assert_eq!(
        f.service
            .store()
            .claim_outbox_message_id(&failed.id, "other@example.org")
            .unwrap(),
        message_id_of(&first[0].1)
    );
    f.demo.smtp.accept_recipient(MULTI_WORK_EMAIL);
    retry(&f, &failed.id).await;
    entry_gone(&f, &failed.id).await;
    let mail = received_count(&f, 2).await;
    assert_eq!(mail.len(), 2, "{mail:?}");
    assert_eq!(mail[1].0, [MULTI_WORK_EMAIL]);
    let ids: Vec<String> = mail.iter().map(|(_, raw)| message_id_of(raw)).collect();
    assert_eq!(ids[0], ids[1], "one Message-ID across the copies");
    f.service.shutdown().await;
}

/// An encrypted entry (to the home account, Bcc to the work account) as a
/// crash after its visible copy left it: the visible copy recorded `sent`,
/// the Bcc copy `bcc_state`, the entry `failed`, and the side effects (Sent
/// copy, on-send rules) never ran.
async fn cut_short(f: &Fixture, subject: &str, bcc_state: SendCopyState) -> OutboxEntry {
    let mut d = draft(MULTI_HOME_EMAIL, subject, "Hello.");
    d.bcc = vec![Address {
        name: None,
        email: MULTI_WORK_EMAIL.into(),
    }];
    let Response::DraftSaved { draft_id } =
        request(&f.service, Request::SaveDraft { draft: d }).await
    else {
        panic!("draft not saved")
    };
    let later = chrono::Utc::now() + chrono::Duration::days(30);
    let queued = request(
        &f.service,
        Request::SendDraft {
            draft_id,
            delay_secs: None,
            send_at: Some(later.to_rfc3339()),
            crypto: Some(encrypt_only()),
            expected_revision: None,
        },
    )
    .await;
    let Response::SendQueued { entry } = queued else {
        panic!("not queued: {queued:?}")
    };
    let store = f.service.store();
    let claimed = store.claim_due_sends(later.timestamp() + 1).unwrap();
    assert!(claimed.iter().any(|e| e.id == entry.id), "{claimed:?}");
    let to = |email: &str| vec![email.to_owned()];
    let copies = vec![
        SendCopy {
            state: SendCopyState::Sent,
            ..SendCopy::pending(SendCopyKind::Visible, &to(MULTI_HOME_EMAIL))
        },
        SendCopy {
            state: bcc_state,
            ..SendCopy::pending(SendCopyKind::Bcc, &to(MULTI_WORK_EMAIL))
        },
    ];
    store
        .finish_send_with_copies(
            &entry.id,
            &nail_store::SendOutcome::Failed {
                error: ErrorCode::Unavailable,
                message: "interrupted while sending".into(),
            },
            &copies,
        )
        .unwrap();
    entry_in(f, &entry.id, OutboxState::Failed).await
}

/// R12 review (ADR 0273): Nail stopped while it sent the Bcc copies, after
/// the visible copy went out. The retry sends only the Bcc copy and runs
/// the side effects the cut-short attempt owed: the Sent copy is filed
/// once.
#[tokio::test]
async fn a_retry_after_a_cut_short_attempt_files_the_sent_copy() {
    let f = setup().await;
    let sent_before = sent_copies(&f).await;
    let entry = cut_short(&f, "Cut short", SendCopyState::Pending).await;
    assert_eq!(sent_copies(&f).await, sent_before);
    retry(&f, &entry.id).await;
    entry_gone(&f, &entry.id).await;
    let mail = received_count(&f, 1).await;
    assert_eq!(mail.len(), 1, "only the Bcc copy went out");
    assert_eq!(mail[0].0, [MULTI_WORK_EMAIL]);
    eventually("the Sent copy is filed", || async {
        sent_copies(&f).await == sent_before + 1
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(sent_copies(&f).await, sent_before + 1, "filed once");
    f.service.shutdown().await;
}

/// R12 review (ADR 0273): giving up a cut-short entry still files the Sent
/// copy of the copy that went out.
#[tokio::test]
async fn dismissing_a_cut_short_entry_files_the_sent_copy() {
    let f = setup().await;
    let sent_before = sent_copies(&f).await;
    let entry = cut_short(&f, "Given up", SendCopyState::Failed).await;
    dismiss(&f, &entry.id).await;
    eventually("the Sent copy is filed", || async {
        sent_copies(&f).await == sent_before + 1
    })
    .await;
    assert_eq!(received(&f).len(), 0, "nothing was sent again");
    f.service.shutdown().await;
}

#[tokio::test]
async fn missing_keys_and_locked_keys_refuse_to_send() {
    let f = setup().await;
    // Nobody has a key for grace@navy.example.
    let refused = send(
        &f,
        draft("grace@navy.example", "No key", "x"),
        Some(signed_encrypted()),
    )
    .await;
    assert!(
        matches!(&refused, Response::Error { code: ErrorCode::NoKey, message, .. } if message.contains("grace@navy.example")),
        "{refused:?}"
    );
    // A passphrase key must be unlocked to sign.
    let Response::KeyGenerated { key } = request(
        &f.service,
        Request::GenerateKey {
            identity_id: MULTI_HOME_EMAIL.into(),
            algorithm: nail_api::security::KeyAlgorithm::default(),
            expires_days: None,
            protection: nail_api::security::SecretProtection::Passphrase {
                passphrase: "correct horse".into(),
            },
        },
    )
    .await
    else {
        panic!("key not generated")
    };
    assert!(key.has_secret);
    // Point the home identity at that key.
    update_account(&f.service, MULTI_HOME_ID, |account| {
        account.identities[0]
            .crypto
            .get_or_insert_default()
            .openpgp_key = Some(key.fingerprint.clone());
    })
    .await;
    let mut d = draft(MULTI_WORK_EMAIL, "Locked", "x");
    d.identity_id = MULTI_HOME_EMAIL.into();
    let sign = SendCrypto {
        sign: true,
        ..SendCrypto::none()
    };
    let refused = send(&f, d.clone(), Some(sign.clone())).await;
    assert!(
        matches!(
            &refused,
            Response::Error {
                code: ErrorCode::Locked,
                ..
            }
        ),
        "{refused:?}"
    );
    let wrong = request(
        &f.service,
        Request::UnlockKey {
            key_id: key.id.clone(),
            passphrase: "wrong".into(),
            remember_minutes: None,
        },
    )
    .await;
    assert!(
        matches!(
            &wrong,
            Response::Error {
                code: ErrorCode::AuthFailed,
                ..
            }
        ),
        "{wrong:?}"
    );
    assert_eq!(
        request(
            &f.service,
            Request::UnlockKey {
                key_id: key.id.clone(),
                passphrase: "correct horse".into(),
                remember_minutes: Some(5),
            },
        )
        .await,
        Response::Done
    );
    let sent = send(&f, d, Some(sign)).await;
    assert!(matches!(sent, Response::SendQueued { .. }), "{sent:?}");
    // Nothing went out in plain text.
    let mail = received_count(&f, 1).await;
    assert_eq!(mail.len(), 1);
    assert!(mail[0].1.contains("multipart/signed"));
    f.service.shutdown().await;
}

#[tokio::test]
async fn autocrypt_enables_encryption_after_one_message() {
    let f = setup().await;
    let check = || alice_keys(&f);
    let before = check().await;
    assert_eq!(before.autocrypt, AutocryptRecommendation::Disable);
    assert!(!before.suggested.encrypt);
    assert!(before.recipients[0].openpgp.is_none());

    let raw =
        String::from_utf8(crypto_fixture(CryptoFixtures::Pgp, "autocrypt-alice.eml").unwrap())
            .unwrap();
    deliver_work(&f, &raw, "Hi with Autocrypt").await;
    let mut report = check().await;
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    while report.autocrypt != AutocryptRecommendation::Encrypt {
        assert!(tokio::time::Instant::now() < deadline, "{report:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
        report = check().await;
    }
    assert!(report.suggested.encrypt);
    let alice = &report.recipients[0];
    assert_eq!(alice.openpgp.as_ref().unwrap().source, KeySource::Autocrypt);
    assert!(alice.autocrypt.is_some());
    assert!(report.openpgp.own_key && report.openpgp.all_recipients);
    f.service.shutdown().await;
}

#[tokio::test]
async fn sender_authentication_and_link_warnings() {
    let f = setup().await;
    let raw = "Received: from mail.example.org by mx.nail.example; Tue, 29 Sep 2026 08:00:00 +0000\r\n\
Authentication-Results: mx.nail.example; dkim=pass header.d=example.org header.s=s1; spf=pass smtp.mailfrom=example.org; dmarc=pass header.from=example.org\r\n\
Authentication-Results: evil.example; dkim=pass header.d=bank.example\r\n\
From: Grace <grace@example.org>\r\nTo: ada@work.example\r\nSubject: Your account\r\n\
Date: Tue, 29 Sep 2026 08:00:00 +0000\r\nMessage-ID: <auth@example.org>\r\nMIME-Version: 1.0\r\n\
Content-Type: text/html; charset=utf-8\r\n\r\n\
<p>Please check <a href=\"https://xn--pple-43d.com/login\">your account</a>.</p>\r\n";
    let message = deliver_work(&f, raw, "Your account").await;
    let shown = body(&f.service, &message.id).await;
    let auth = shown.auth_results.expect("trusted results");
    assert_eq!(auth.authserv_id, "mx.nail.example");
    assert_eq!(auth.summary(), AuthVerdict::Pass);
    assert!(
        shown
            .warnings
            .iter()
            .any(|w| matches!(w, MessageWarning::LookalikeDomain { .. })),
        "{:?}",
        shown.warnings
    );
    // An unsigned plain message has no end-to-end status.
    assert!(shown.security.is_none());
    f.service.shutdown().await;
}

/// Answers every URL with `body`.
struct FixedHttp(Vec<u8>);

impl HttpClient for FixedHttp {
    fn get<'a>(&'a self, _url: &'a str) -> BoxFuture<'a, Result<HttpResponse, EngineError>> {
        let body = self.0.clone();
        Box::pin(async move { Ok(HttpResponse { status: 200, body }) })
    }
}

#[tokio::test]
async fn key_requests() {
    let data = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    std::fs::write(
        config.path().join("accounts.kdl"),
        "account \"me\" email=\"me@example.org\" {\n    imap host=\"127.0.0.1\" port=1 tls=\"plaintext\"\n    identity \"me@example.org\" name=\"Me\"\n}\n",
    )
    .unwrap();
    let alice = crypto_fixture(CryptoFixtures::Pgp, "alice.pub.asc").unwrap();
    let mut options =
        nail_core::demo::demo_options(ServiceOptions::new(data.path(), config.path()));
    options.watch_config = false;
    options.start_engines = false;
    options.key_lookup = Some(Arc::new(FixedHttp(alice.clone())));
    let service = Service::open(options).unwrap();
    let call = |r: Request| {
        let service = service.clone();
        async move { service.handle(r).await }
    };

    // Lookup: found, nothing imported.
    let Response::KeyLookup { candidates, .. } = call(Request::LookupKeys {
        email: "Alice@Example.org".into(),
        sources: vec![KeyLookupSource::KeysOpenpgpOrg],
    })
    .await
    else {
        panic!()
    };
    assert_eq!(candidates.len(), 1);
    assert!(candidates[0].known.is_none());
    // Typed addresses Nail refuses carry Nail's own text, never English as
    // the `detail` of "The OpenPGP data is not valid" (M2d review).
    for (email, id) in [
        ("nobody", "pgp-problem-not-an-address"),
        ("@example.org", "pgp-problem-not-an-address"),
        ("a@münchen.de", "pgp-problem-unsupported-domain"),
    ] {
        match call(Request::LookupKeys {
            email: email.into(),
            sources: vec![KeyLookupSource::KeysOpenpgpOrg],
        })
        .await
        {
            Response::Error {
                code: ErrorCode::InvalidRequest,
                localized: Some(localized),
                ..
            } => {
                assert_eq!(localized.id, id, "{email}");
                assert!(!localized.args.contains_key("detail"), "{email}");
            }
            other => panic!("{email}: {other:?}"),
        }
    }
    let Response::Keys { keys } = call(Request::ListKeys {
        filter: KeyFilter::default(),
    })
    .await
    else {
        panic!()
    };
    assert!(keys.is_empty(), "{keys:?}");

    // Import the found key (armored) and an S/MIME certificate (PEM).
    let Response::KeysImported { result } = call(Request::ImportKeys {
        data: candidates[0].armored.clone(),
        encoding: KeyEncoding::Text,
    })
    .await
    else {
        panic!()
    };
    assert_eq!(result.created, 1);
    let alice_id = result.keys[0].id.clone();
    let cert =
        String::from_utf8(crypto_fixture(CryptoFixtures::Smime, "bob.crt").unwrap()).unwrap();
    let Response::KeysImported { result } = call(Request::ImportKeys {
        data: cert,
        encoding: KeyEncoding::Text,
    })
    .await
    else {
        panic!()
    };
    assert_eq!(result.keys[0].technology, CryptoTechnology::Smime);
    let garbage = call(Request::ImportKeys {
        data: "hello".into(),
        encoding: KeyEncoding::Text,
    })
    .await;
    assert!(
        matches!(
            garbage,
            Response::Error {
                code: ErrorCode::Crypto,
                ..
            }
        ),
        "{garbage:?}"
    );

    // A generated own key lists first.
    let Response::KeyGenerated { key: own } = call(Request::GenerateKey {
        identity_id: "me@example.org".into(),
        algorithm: nail_api::security::KeyAlgorithm::default(),
        expires_days: Some(365),
        protection: nail_api::security::SecretProtection::default(),
    })
    .await
    else {
        panic!()
    };
    assert_eq!(own.user_ids, ["Me <me@example.org>"]);
    let Response::Keys { keys } = call(Request::ListKeys {
        filter: KeyFilter::default(),
    })
    .await
    else {
        panic!()
    };
    assert_eq!(keys.len(), 3);
    assert!(keys[0].has_secret);

    // Trust, export, lookup marks it known, delete (own keys need the flag).
    let Response::KeySaved { key } = call(Request::SetKeyTrust {
        key_id: alice_id.clone(),
        decision: TrustDecision::Verified,
    })
    .await
    else {
        panic!()
    };
    assert_eq!(key.trust, TrustLevel::Verified);
    let Response::KeyExported { data, .. } = call(Request::ExportPublicKey {
        key_id: alice_id.clone(),
        encoding: KeyEncoding::Text,
    })
    .await
    else {
        panic!()
    };
    assert!(data.contains("BEGIN PGP PUBLIC KEY BLOCK"));
    let Response::KeyLookup { candidates, .. } = call(Request::LookupKeys {
        email: "alice@example.org".into(),
        sources: vec![],
    })
    .await
    else {
        panic!()
    };
    assert_eq!(candidates[0].known.as_ref(), Some(&alice_id));
    let refused = call(Request::DeleteKey {
        key_id: own.id.clone(),
        delete_secret: false,
    })
    .await;
    assert!(
        matches!(
            refused,
            Response::Error {
                code: ErrorCode::Conflict,
                ..
            }
        ),
        "{refused:?}"
    );
    assert_eq!(
        call(Request::DeleteKey {
            key_id: own.id.clone(),
            delete_secret: true,
        })
        .await,
        Response::Done
    );

    // Lookup off: refused.
    let Response::SecuritySettings { .. } = call(Request::UpdateSecuritySettings {
        settings: SecuritySettings {
            key_lookup: nail_api::security::KeyLookupPolicy::Off,
            ..SecuritySettings::default()
        },
    })
    .await
    else {
        panic!()
    };
    let off = call(Request::LookupKeys {
        email: "alice@example.org".into(),
        sources: vec![],
    })
    .await;
    assert!(
        matches!(
            off,
            Response::Error {
                code: ErrorCode::Unsupported,
                ..
            }
        ),
        "{off:?}"
    );
}

#[tokio::test]
async fn autocrypt_setup_message_is_sent_and_imported() {
    let f = setup().await;
    let Response::AutocryptSetupSent { passcode, .. } = request(
        &f.service,
        Request::SendAutocryptSetup {
            identity_id: MULTI_WORK_EMAIL.into(),
        },
    )
    .await
    else {
        panic!("setup message not sent")
    };
    assert_eq!(passcode.len(), 44);
    let mail = received_count(&f, 1).await;
    let (to, data) = &mail[0];
    assert_eq!(to, &[MULTI_WORK_EMAIL.to_owned()]);
    assert!(data.contains("Autocrypt-Setup-Message: v1"), "{data}");
    assert!(data.contains("Subject: Autocrypt Setup Message"), "{data}");

    // A setup message from another device (GnuPG-made, Bob's key).
    let raw =
        String::from_utf8(crypto_fixture(CryptoFixtures::Pgp, "autocrypt-setup-bob.eml").unwrap())
            .unwrap();
    let code = String::from_utf8(
        crypto_fixture(CryptoFixtures::Pgp, "autocrypt-setup-bob.passcode").unwrap(),
    )
    .unwrap();
    let subject = nail_mime::parse_message(raw.as_bytes()).headers.subject;
    let message = deliver_work(&f, &raw, &subject).await;
    let wrong = request(
        &f.service,
        Request::ImportAutocryptSetup {
            message_id: message.id.clone(),
            passcode: "1111-1111-1111-1111-1111-1111-1111-1111-1111".into(),
        },
    )
    .await;
    assert!(
        matches!(
            wrong,
            Response::Error {
                code: ErrorCode::AuthFailed,
                ..
            }
        ),
        "{wrong:?}"
    );
    let Response::KeysImported { result } = request(
        &f.service,
        Request::ImportAutocryptSetup {
            message_id: message.id,
            passcode: code.trim().into(),
        },
    )
    .await
    else {
        panic!("not imported")
    };
    assert!(result.keys[0].has_secret);
    assert_eq!(result.keys[0].source, KeySource::SetupMessage);
    f.service.shutdown().await;
}

async fn search_count(f: &Fixture, text: &str) -> u32 {
    match request(
        &f.service,
        Request::Search {
            query: SearchQuery::new(text, 50),
        },
    )
    .await
    {
        Response::SearchResults { total, .. } => total,
        // While the vault migration swaps the index, searches answer
        // `unavailable` for a moment; callers poll with `eventually`.
        Response::Error {
            code: ErrorCode::Unavailable,
            ..
        } => 0,
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test]
async fn decrypted_content_is_indexed_only_after_opting_in() {
    let f = setup().await;
    send(
        &f,
        draft(MULTI_HOME_EMAIL, "Indexed secret", "zanzibarian marmalade"),
        Some(SendCrypto {
            encrypt: true,
            ..SendCrypto::none()
        }),
    )
    .await;
    let mail = received_count(&f, 1).await;
    let _first = deliver_home(&f, &mail[0].1).await;
    // Not opted in: the decrypted body is not searchable.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(search_count(&f, "zanzibarian").await, 0);

    // Opt in for the home account: its encrypted mail is reindexed.
    let Response::SecuritySettings { .. } = request(
        &f.service,
        Request::UpdateSecuritySettings {
            settings: SecuritySettings {
                index_decrypted: vec![AccountId::new(MULTI_HOME_ID)],
                ..SecuritySettings::default()
            },
        },
    )
    .await
    else {
        panic!()
    };
    eventually("the decrypted body is searchable", || async {
        search_count(&f, "zanzibarian").await > 0
    })
    .await;
    // Withdrawn again: gone from the index.
    request(
        &f.service,
        Request::UpdateSecuritySettings {
            settings: SecuritySettings::default(),
        },
    )
    .await;
    eventually("the decrypted body is gone", || async {
        search_count(&f, "zanzibarian").await == 0
    })
    .await;
    f.service.shutdown().await;
}

async fn vault_state(f: &Fixture) -> nail_api::security::VaultStatus {
    match request(&f.service, Request::GetVaultStatus).await {
        Response::VaultStatus { status } => status,
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test]
async fn encryption_at_rest_on_and_off_keeps_the_data() {
    let f = setup().await;
    let message = messages_in(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
        .await
        .into_iter()
        .find(|m| m.subject.contains("Release notes"))
        .unwrap();
    let before = body(&f.service, &message.id).await;
    assert!(search_count(&f, "unified").await > 0);
    // Blob files start with the sealed-data magic only when encrypted.
    let blobs = f.data_dir.path().join("blobs");
    let is_sealed = |p: &std::path::PathBuf| {
        std::fs::read(p)
            .unwrap()
            .starts_with(&nail_store::SEALED_MAGIC)
    };
    let files = walk(&blobs);
    assert!(!files.is_empty(), "{files:?}");
    assert!(!files.iter().any(is_sealed));

    let Response::VaultStatus { status } =
        request(&f.service, Request::SetVaultEncryption { enabled: true }).await
    else {
        panic!()
    };
    assert_eq!(status.state, VaultState::Encrypting);
    assert!(status.key_in_keychain);
    eventually("encrypted", || async {
        vault_state(&f).await.state == VaultState::Encrypted
    })
    .await;
    assert_eq!(body(&f.service, &message.id).await, before);
    eventually("the index answers again", || async {
        search_count(&f, "unified").await > 0
    })
    .await;
    // Every blob on disk is sealed now.
    let files = walk(&blobs);
    assert!(!files.is_empty(), "{files:?}");
    assert!(files.iter().all(is_sealed), "{files:?}");

    // Accepted at once: the state says the last switch is done.
    let Response::VaultStatus { status } =
        request(&f.service, Request::SetVaultEncryption { enabled: false }).await
    else {
        panic!()
    };
    assert_eq!(status.state, VaultState::Decrypting);
    eventually("plain again", || async {
        vault_state(&f).await.state == VaultState::Plain
    })
    .await;
    assert!(!walk(&blobs).iter().any(is_sealed));
    assert_eq!(body(&f.service, &message.id).await, before);
    eventually("the index answers again", || async {
        search_count(&f, "unified").await > 0
    })
    .await;
    f.service.shutdown().await;
}

/// The blob files under `dir`. A write in progress (sync of other folders,
/// the conversion) is a `.tmp*` file that is renamed into place or gone a
/// moment later; it is not a blob yet.
fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    files_under(dir)
        .into_iter()
        .filter(|p| {
            !p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(".tmp"))
        })
        .collect()
}

#[tokio::test]
async fn mail_encrypted_to_someone_else_shows_no_key() {
    let f = setup().await;
    let raw =
        String::from_utf8(crypto_fixture(CryptoFixtures::Pgp, "encrypted-to-bob.eml").unwrap())
            .unwrap();
    let subject = nail_mime::parse_message(raw.as_bytes()).headers.subject;
    let message = deliver_work(&f, &raw, &subject).await;
    let shown = body(&f.service, &message.id).await;
    // Not for us: no key.
    assert_eq!(
        shown.security.unwrap().encryption.unwrap().state,
        DecryptionState::NoKey
    );
    f.service.shutdown().await;
}

/// The armored OpenPGP message inside raw mail.
fn armored_block(data: &str) -> &str {
    let start = data.find("-----BEGIN PGP MESSAGE-----").unwrap();
    let end_marker = "-----END PGP MESSAGE-----";
    let end = data[start..].find(end_marker).unwrap() + start + end_marker.len();
    &data[start..end]
}

fn base64_lines(data: &[u8]) -> String {
    use base64::Engine as _;
    let encoded = base64::engine::general_purpose::STANDARD.encode(data);
    encoded
        .as_bytes()
        .chunks(76)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect::<Vec<_>>()
        .join("\r\n")
}

/// The MCP `encrypted` gate is the reader's own result: every wrapping the
/// reader decrypts is gated, not only the top-level encrypted types.
#[tokio::test]
async fn mcp_encrypted_gate_follows_the_reader() {
    use nail_mcp::McpData as _;
    let f = setup().await;
    let data = nail_mcp::CoreData(nail_core::McpCore(f.service.clone()));
    // An OpenPGP and an S/MIME message from work to home.
    send(
        &f,
        draft(MULTI_HOME_EMAIL, "PGP source", "tangerine archipelago"),
        Some(SendCrypto {
            encrypt: true,
            technology: Some(CryptoTechnology::OpenPgp),
            ..SendCrypto::none()
        }),
    )
    .await;
    send(
        &f,
        draft(MULTI_HOME_EMAIL, "S/MIME source", "tangerine archipelago"),
        Some(SendCrypto {
            encrypt: true,
            technology: Some(CryptoTechnology::Smime),
            ..SendCrypto::none()
        }),
    )
    .await;
    let mail = received_count(&f, 2).await;
    let pgp = &mail
        .iter()
        .find(|(_, d)| d.contains("multipart/encrypted"))
        .unwrap()
        .1;
    let smime = &mail
        .iter()
        .find(|(_, d)| d.contains("application/pkcs7-mime"))
        .unwrap()
        .1;
    let armored = armored_block(pgp)
        .replace("\r\n", "\n")
        .replace('\n', "\r\n");
    let (_, smime_body) = smime.split_once("\r\n\r\n").unwrap();
    let head = |subject: &str| {
        format!(
            "From: <{MULTI_WORK_EMAIL}>\r\nTo: <{MULTI_HOME_EMAIL}>\r\nSubject: {subject}\r\n\
             Date: Tue, 29 Sep 2026 10:00:00 +0000\r\nMessage-ID: <{}@test>\r\nMIME-Version: 1.0\r\n",
            subject.replace(' ', "-")
        )
    };
    let variants = [
        // Inline PGP in a base64 text part.
        format!(
            "{}Content-Type: text/plain; charset=us-ascii\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n",
            head("Inline base64"),
            base64_lines(armored.as_bytes())
        ),
        // Inline PGP that does not start a line.
        format!(
            "{}Content-Type: text/plain; charset=us-ascii\r\n\r\nquoted: {armored}\r\n",
            head("Inline midline")
        ),
        // S/MIME relabelled as a .p7m file.
        format!(
            "{}Content-Type: application/octet-stream; name=smime.p7m\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n{smime_body}",
            head("Relabelled smime")
        ),
        // S/MIME enveloped data inside a multipart/signed layer.
        format!(
            "{}Content-Type: multipart/signed; protocol=\"application/pkcs7-signature\"; \
             micalg=sha-256; boundary=\"sig\"\r\n\r\n--sig\r\n\
             Content-Type: application/pkcs7-mime; smime-type=enveloped-data; name=smime.p7m\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n{}\r\n--sig\r\n\
             Content-Type: application/pkcs7-signature; name=smime.p7s\r\n\
             Content-Transfer-Encoding: base64\r\n\r\nMIIB\r\n--sig--\r\n",
            head("Signed smime"),
            smime_body.trim_end()
        ),
    ];
    for raw in &variants {
        let message = deliver_home(&f, raw).await;
        let shown = body(&f.service, &message.id).await;
        assert_eq!(
            shown
                .security
                .as_ref()
                .and_then(|s| s.encryption.as_ref())
                .map(|e| e.state),
            Some(DecryptionState::Decrypted),
            "{}: the reader decrypts it",
            message.subject
        );
        assert!(
            data.is_encrypted(&message.id).await.unwrap(),
            "{}: gated as encrypted",
            message.subject
        );
    }
    // Plain mail is not gated.
    let plain = format!(
        "{}Content-Type: text/plain\r\n\r\nNothing secret.\r\n",
        head("Plain")
    );
    let message = deliver_home(&f, &plain).await;
    assert!(!data.is_encrypted(&message.id).await.unwrap());
    f.service.shutdown().await;
}

fn server_drafts(f: &Fixture) -> Vec<String> {
    f.control("imap-messages", &json!({ "mailbox": "Drafts" }))
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["subject"].as_str().unwrap_or_default().to_owned())
        .collect()
}

async fn save_draft(f: &Fixture, draft: Draft) -> nail_api::DraftId {
    let Response::DraftSaved { draft_id } = request(&f.service, Request::SaveDraft { draft }).await
    else {
        panic!("draft not saved")
    };
    draft_id
}

/// Saves an explicitly plain draft and waits until its copy is on the
/// server: uploads saved before it have run by then.
async fn upload_barrier(f: &Fixture, subject: &str) {
    let mut plain = draft("nokey@example.org", subject, "plain");
    plain.crypto = Some(SendCrypto::none());
    save_draft(f, plain).await;
    eventually("the plain draft on the server", || async {
        server_drafts(f).contains(&subject.to_owned())
    })
    .await;
}

async fn set_work_encrypt_default(f: &Fixture, encrypt: bool) {
    update_account(&f.service, MULTI_WORK_ID, |account| {
        account.identities[0].crypto.get_or_insert_default().encrypt = encrypt;
    })
    .await;
}

#[tokio::test]
async fn encrypted_drafts_never_reach_the_server_drafts_folder() {
    let f = setup().await;
    // Encryption turned on after a plain autosave: the plain copy goes.
    let mut d = draft("nokey@example.org", "Later encrypted", "secret plans");
    let id = save_draft(&f, d.clone()).await;
    eventually("the plain copy on the server", || async {
        server_drafts(&f).contains(&"Later encrypted".to_owned())
    })
    .await;
    d.id = Some(id);
    d.crypto = Some(SendCrypto {
        encrypt: true,
        ..SendCrypto::none()
    });
    save_draft(&f, d).await;
    eventually("the plain copy removed", || async {
        !server_drafts(&f).contains(&"Later encrypted".to_owned())
    })
    .await;
    upload_barrier(&f, "Barrier 1").await;
    assert!(!server_drafts(&f).contains(&"Later encrypted".to_owned()));

    // Encryption from the identity's defaults (no choice in the draft).
    set_work_encrypt_default(&f, true).await;
    save_draft(&f, draft(MULTI_HOME_EMAIL, "Encrypted by default", "x")).await;
    upload_barrier(&f, "Barrier 2").await;
    assert!(!server_drafts(&f).contains(&"Encrypted by default".to_owned()));
    set_work_encrypt_default(&f, false).await;

    // Encryption suggested by Autocrypt (alice prefers mutual, as we do).
    let raw =
        String::from_utf8(crypto_fixture(CryptoFixtures::Pgp, "autocrypt-alice.eml").unwrap())
            .unwrap();
    deliver_work(&f, &raw, "Hi with Autocrypt").await;
    eventually("Autocrypt recommends encryption", || async {
        alice_keys(&f).await.suggested.encrypt
    })
    .await;
    save_draft(&f, draft("alice@example.org", "Autocrypt draft", "x")).await;
    // An explicit "no encryption" is uploaded.
    let mut explicit = draft("alice@example.org", "Explicitly plain", "x");
    explicit.crypto = Some(SendCrypto::none());
    save_draft(&f, explicit).await;
    upload_barrier(&f, "Barrier 3").await;
    let on_server = server_drafts(&f);
    assert!(
        !on_server.contains(&"Autocrypt draft".to_owned()),
        "{on_server:?}"
    );
    eventually("the explicitly plain draft on the server", || async {
        server_drafts(&f).contains(&"Explicitly plain".to_owned())
    })
    .await;
    f.service.shutdown().await;
}

async fn set_work_authserv_ids(f: &Fixture, ids: Vec<String>) {
    update_account(&f.service, MULTI_WORK_ID, |account| {
        account.authserv_ids = ids;
    })
    .await;
}

/// Delivers `count` messages carrying `auth` as their topmost
/// `Authentication-Results` to the work inbox and waits for them.
async fn deliver_auth_burst(f: &Fixture, tag: &str, hour: u8, auth: &str, count: usize) {
    let before = messages_in(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
        .await
        .len();
    for n in 0..count {
        let raw = format!(
            "Received: from evil.example by mx.nail.example; Wed, 30 Dec 2026 08:00:00 +0000\r\n\
             Authentication-Results: {auth}\r\n\
             From: Bank <ceo@bank.example>\r\nTo: ada@work.example\r\nSubject: {tag} {n}\r\n\
             Date: Wed, 30 Dec 2026 {hour:02}:{n:02}:00 +0000\r\nMessage-ID: <{tag}-{n}@bank.example>\r\n\
             Content-Type: text/plain\r\n\r\nPay now.\r\n"
        );
        f.control("imap-deliver", &json!({ "raw": raw }));
    }
    request(
        &f.service,
        Request::SyncNow {
            account_id: Some(AccountId::new(MULTI_WORK_ID)),
        },
    )
    .await;
    eventually("the burst synced", || async {
        messages_in(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .len()
            >= before + count
    })
    .await;
}

async fn suggestion(f: &Fixture) -> Option<String> {
    match request(
        &f.service,
        Request::SuggestAuthservId {
            account_id: AccountId::new(MULTI_WORK_ID),
        },
    )
    .await
    {
        Response::AuthservIdSuggestion {
            account_id,
            authserv_id,
        } => {
            assert_eq!(account_id.as_str(), MULTI_WORK_ID);
            authserv_id
        }
        other => panic!("unexpected {other:?}"),
    }
}

/// Without a configured `authserv-id` no sender check is trusted, however
/// much mail carries the same header; a suggestion only names the
/// receiving server's own domain and counts once the user saves it.
#[tokio::test]
async fn authserv_ids_are_trusted_only_when_configured() {
    let f = setup().await;
    set_work_authserv_ids(&f, Vec::new()).await;
    // A sender floods the inbox with a made-up server's "pass" results.
    deliver_auth_burst(
        &f,
        "Forged",
        8,
        "mx.attacker.example; dkim=pass header.d=bank.example; dmarc=pass header.from=bank.example",
        17,
    )
    .await;
    assert_eq!(suggestion(&f).await, None, "not the receiving server");
    let forged = messages_in(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
        .await
        .into_iter()
        .find(|m| m.subject == "Forged 0")
        .unwrap();
    assert!(body(&f.service, &forged.id).await.auth_results.is_none());

    // Mail whose topmost results name the receiving server's domain: a
    // suggestion, still not trusted.
    deliver_auth_burst(
        &f,
        "Checked",
        9,
        "mx.nail.example; dkim=pass header.d=bank.example; dmarc=pass header.from=bank.example",
        17,
    )
    .await;
    let suggested = suggestion(&f).await;
    assert_eq!(suggested.as_deref(), Some("mx.nail.example"));
    let checked = messages_in(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
        .await
        .into_iter()
        .find(|m| m.subject == "Checked 0")
        .unwrap();
    assert!(body(&f.service, &checked.id).await.auth_results.is_none());

    // The user confirms it: now the badge counts.
    set_work_authserv_ids(&f, vec![suggested.unwrap()]).await;
    let auth = body(&f.service, &checked.id)
        .await
        .auth_results
        .expect("trusted now");
    assert_eq!(auth.summary(), AuthVerdict::Pass);
    assert!(body(&f.service, &forged.id).await.auth_results.is_none());

    // An unknown account is an error.
    assert!(matches!(
        request(
            &f.service,
            Request::SuggestAuthservId {
                account_id: AccountId::new("nope")
            }
        )
        .await,
        Response::Error {
            code: ErrorCode::NotFound,
            ..
        }
    ));
    f.service.shutdown().await;
}
