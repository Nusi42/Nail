//! M1b core integration (ADR 0023–0026) against the `demo-multi` mock
//! servers: the rich composer (quoting, HTML / Markdown / attachments on
//! the wire, server Drafts autosave, address suggestions), rules (text
//! form, dry run, arrival rules through the op queue, undo), customization
//! (layout write-back, merge + backups + revert, every config error), and
//! the MCP server started with the core as its data provider.

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
use common::{
    Multi, TIMEOUT, archive_and_flag, body, eventually, find, messages, messages_in, next_matching,
    request, run_rule, save, save_rule, send_now, subjects,
};

use std::time::Duration;

use base64::Engine as _;
use nail_api::accounts::ComposerMode;
use nail_api::rules::{
    Condition, FolderRef, Rule, RuleAction, RuleRunState, RuleTrigger, TextMatch, TextOp,
};
use nail_api::{
    AccountId, Address, ConfigFile, Draft, DraftContext, DraftContextMode, DraftId, ErrorCode,
    Event, Folder, FolderRole, LayoutNodeRef, LayoutPatch, MessageId, Request, Response,
};
use nail_core::Service;
use nail_core::demo::{MULTI_HOME_ID, MULTI_WORK_EMAIL, MULTI_WORK_ID};
use serde_json::json;

type Fixture = Multi;

async fn setup() -> Fixture {
    Multi::start().await
}

async fn folder(service: &Service, account: &str, role: FolderRole) -> Option<Folder> {
    let Response::Folders { folders } = request(
        service,
        Request::ListFolders {
            account_id: AccountId::new(account),
        },
    )
    .await
    else {
        panic!()
    };
    folders.into_iter().find(|f| f.role == role)
}

async fn synced(f: &Fixture) {
    eventually("the work inbox synced", || async {
        subjects(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .len()
            == 15
    })
    .await;
}

fn blank_draft(subject: &str) -> Draft {
    let mut draft = Draft::new(MULTI_WORK_EMAIL);
    draft.to = vec![Address {
        name: Some("Bob".into()),
        email: "bob@example.org".into(),
    }];
    draft.subject = subject.into();
    draft
}

async fn sent_with(f: &Fixture, subject: &str) -> String {
    let wanted = format!("Subject: {subject}");
    eventually("the SMTP server received it", || async {
        f.smtp_data().iter().any(|d| d.contains(&wanted))
    })
    .await;
    f.smtp_data()
        .into_iter()
        .find(|d| d.contains(&wanted))
        .unwrap()
}

#[tokio::test]
async fn replies_and_forwards_are_quoted_in_every_mode() {
    let f = setup().await;
    synced(&f).await;
    let original = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Inbox,
        "Welcome to Nail",
    )
    .await;
    let context = |mode| DraftContext {
        mode,
        message_id: original.id.clone(),
    };
    let new_draft = |mode, context| Request::NewDraft {
        identity_id: None,
        account_id: Some(MULTI_WORK_ID.into()),
        mode: Some(mode),
        context: Some(context),
    };

    let Response::Draft { draft } = request(
        &f.service,
        new_draft(ComposerMode::Plain, context(DraftContextMode::Reply)),
    )
    .await
    else {
        panic!()
    };
    assert_eq!(draft.identity_id.as_str(), MULTI_WORK_EMAIL);
    assert!(draft.subject.starts_with("Re: "), "{}", draft.subject);
    assert_eq!(draft.to.len(), 1);
    assert!(draft.text.contains("wrote:"), "{}", draft.text);
    assert!(
        draft.text.lines().any(|l| l.starts_with('>')),
        "{}",
        draft.text
    );
    assert_eq!(
        draft.context.as_ref().map(|c| c.mode),
        Some(DraftContextMode::Reply)
    );

    let Response::Draft { draft } = request(
        &f.service,
        new_draft(ComposerMode::Markdown, context(DraftContextMode::Reply)),
    )
    .await
    else {
        panic!()
    };
    let markdown = draft.markdown.unwrap();
    assert!(markdown.lines().any(|l| l.starts_with("> ")), "{markdown}");

    let Response::Draft { draft } = request(
        &f.service,
        new_draft(ComposerMode::Html, context(DraftContextMode::Forward)),
    )
    .await
    else {
        panic!()
    };
    assert!(draft.subject.starts_with("Fwd: "), "{}", draft.subject);
    assert!(draft.to.is_empty(), "{:?}", draft.to);
    let html = draft.html.unwrap();
    assert!(html.contains("Forwarded message"), "{html}");

    // An unknown original is not found.
    assert!(matches!(
        request(
            &f.service,
            Request::NewDraft {
                identity_id: None,
                account_id: None,
                mode: None,
                context: Some(DraftContext {
                    mode: DraftContextMode::Reply,
                    message_id: "nope".into(),
                }),
            },
        )
        .await,
        Response::Error {
            code: ErrorCode::NotFound,
            ..
        }
    ));
    f.service.shutdown().await;
}

/// P1 review: inline images reach only the reader as `data:` URLs
/// (`MessageBody::reader_html`); `sanitized_html`, which quoting, MCP and
/// plug-ins use, keeps the small `cid:` reference, so a reply carries no
/// megabytes of base64. The parts the body shows are flagged
/// `shown_in_body` (ADR 0162).
#[tokio::test]
async fn inline_images_are_embedded_for_the_reader_only() {
    const PNG_1X1: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let f = setup().await;
    synced(&f).await;
    let raw = [
        "From: Shop <news@shop.example>",
        "To: ada@work.example",
        "Subject: Logo inside",
        "Message-ID: <logo-inside@shop.example>",
        "Date: Mon, 05 Oct 2026 09:00:00 +0000",
        "MIME-Version: 1.0",
        "Content-Type: multipart/related; boundary=\"rel\"",
        "",
        "--rel",
        "Content-Type: text/html; charset=utf-8",
        "",
        "<p>Hi <img alt=\"Logo\" src=\"cid:logo@shop.example\"></p>",
        "--rel",
        "Content-Type: image/png",
        "Content-ID: <logo@shop.example>",
        "Content-Transfer-Encoding: base64",
        "",
        PNG_1X1,
        "--rel",
        "Content-Type: image/png",
        "Content-ID: <photo@shop.example>",
        "Content-Disposition: inline; filename=\"photo.png\"",
        "Content-Transfer-Encoding: base64",
        "",
        PNG_1X1,
        "--rel--",
        "",
    ]
    .join(
        "
",
    );
    f.control("imap-deliver", &json!({ "raw": raw }));
    eventually("the inline-image mail arrived", || async {
        subjects(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .iter()
            .any(|s| s == "Logo inside")
    })
    .await;
    let original = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, "Logo inside").await;
    let Response::Message { message } = request(
        &f.service,
        Request::GetMessage {
            id: original.id.clone(),
        },
    )
    .await
    else {
        panic!()
    };
    // ADR 0162: the logo the body shows is flagged, the inline photo it
    // does not show stays a listed attachment (and the list row's paperclip).
    let shown: Vec<_> = message
        .attachments
        .iter()
        .map(|a| (a.filename.as_deref(), a.inline, a.shown_in_body))
        .collect();
    assert_eq!(
        shown,
        [(None, true, true), (Some("photo.png"), true, false)]
    );
    assert!(original.has_attachments);
    let portable = message.sanitized_html.unwrap();
    assert!(
        portable.contains(r#"src="cid:logo@shop.example""#),
        "{portable}"
    );
    assert!(!portable.contains("data:"), "{portable}");
    let reader = message.reader_html.unwrap();
    assert!(
        reader.contains(r#"src="data:image/png;base64,"#),
        "{reader}"
    );

    for mode in [ComposerMode::Markdown, ComposerMode::Html] {
        let Response::Draft { draft } = request(
            &f.service,
            Request::NewDraft {
                identity_id: None,
                account_id: Some(MULTI_WORK_ID.into()),
                mode: Some(mode),
                context: Some(DraftContext {
                    mode: DraftContextMode::Reply,
                    message_id: original.id.clone(),
                }),
            },
        )
        .await
        else {
            panic!()
        };
        let body = format!("{:?} {:?}", draft.markdown, draft.html);
        assert!(!body.contains("data:image"), "{body}");
    }
    f.service.shutdown().await;
}

#[tokio::test]
async fn html_markdown_and_attachments_reach_the_smtp_server() {
    let f = setup().await;
    synced(&f).await;

    let mut html = blank_draft("HTML mail");
    html.mode = ComposerMode::Html;
    html.html = Some("<p>Hello <strong>Bob</strong></p>".into());
    send_now(&f.service, html).await;
    let data = sent_with(&f, "HTML mail").await;
    assert!(data.contains("multipart/alternative"), "{data}");
    assert!(data.contains("text/html"), "{data}");
    assert!(data.contains("<strong>Bob</strong>"), "{data}");

    let Response::AttachmentUploaded { attachment } = request(
        &f.service,
        Request::UploadAttachment {
            filename: "notes.txt".into(),
            mime: "text/plain".into(),
            data: base64::engine::general_purpose::STANDARD.encode("attached text"),
            content_id: None,
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(attachment.size, 13);

    // A saved draft serves the content of its own attachments (inline
    // image previews after reopening), nothing else.
    let mut with_file = blank_draft("Draft with a file");
    with_file.attachments = vec![attachment.clone()];
    let draft_id = save(&f.service, with_file).await;
    let Response::AttachmentData { mime, data } = request(
        &f.service,
        Request::GetDraftAttachment {
            draft_id: draft_id.clone(),
            blob: attachment.blob.clone(),
        },
    )
    .await
    else {
        panic!("no attachment data")
    };
    assert_eq!(mime, "text/plain");
    assert_eq!(
        base64::engine::general_purpose::STANDARD
            .decode(data)
            .unwrap(),
        b"attached text"
    );
    let other = save(&f.service, blank_draft("Draft without files")).await;
    assert!(matches!(
        request(
            &f.service,
            Request::GetDraftAttachment {
                draft_id: other,
                blob: attachment.blob.clone(),
            },
        )
        .await,
        Response::Error {
            code: ErrorCode::NotFound,
            ..
        }
    ));

    let mut markdown = blank_draft("Markdown mail");
    markdown.mode = ComposerMode::Markdown;
    markdown.markdown = Some("# Title\n\n*emphasis* and `code`".into());
    markdown.markdown_part = true;
    markdown.attachments = vec![attachment];
    send_now(&f.service, markdown).await;
    let data = sent_with(&f, "Markdown mail").await;
    for part in [
        "multipart/mixed",
        "multipart/alternative",
        "text/markdown",
        "text/html",
        "notes.txt",
    ] {
        assert!(data.contains(part), "{part} missing:\n{data}");
    }

    // Recipients are suggested afterwards.
    let Response::AddressSuggestions { addresses } = request(
        &f.service,
        Request::SuggestAddresses {
            prefix: "bo".into(),
            limit: 5,
        },
    )
    .await
    else {
        panic!()
    };
    assert!(
        addresses.iter().any(|a| a.email == "bob@example.org"),
        "{addresses:?}"
    );
    // Before anything is typed: the most-used correspondents, without the
    // user's own addresses (ADR 0227).
    let Response::AddressSuggestions { addresses } = request(
        &f.service,
        Request::SuggestAddresses {
            prefix: " ".into(),
            limit: 50,
        },
    )
    .await
    else {
        panic!()
    };
    assert!(
        addresses.iter().any(|a| a.email == "bob@example.org"),
        "{addresses:?}"
    );
    assert!(
        addresses.len() <= 50
            && !addresses
                .iter()
                .any(|a| a.email.eq_ignore_ascii_case(MULTI_WORK_EMAIL)),
        "{addresses:?}"
    );

    // Bad uploads are refused.
    assert!(matches!(
        request(
            &f.service,
            Request::UploadAttachment {
                filename: "x".into(),
                mime: String::new(),
                data: "not base64!".into(),
                content_id: None,
            },
        )
        .await,
        Response::Error {
            code: ErrorCode::InvalidRequest,
            ..
        }
    ));
    f.service.shutdown().await;
}

#[tokio::test]
async fn preview_and_mode_conversion_come_from_the_core() {
    let f = setup().await;
    let Response::PreviewRendered { html } = request(
        &f.service,
        Request::RenderPreview {
            markdown: "# Hi\n\n<script>x()</script>".into(),
            identity_id: None,
        },
    )
    .await
    else {
        panic!()
    };
    assert!(html.contains("<h1"), "{html}");
    assert!(!html.contains("<script"), "{html}");

    let mut draft = blank_draft("x");
    draft.mode = ComposerMode::Html;
    draft.html = Some("<p><strong>bold</strong></p>".into());
    let Response::DraftConverted { draft, lossy } = request(
        &f.service,
        Request::ConvertDraft {
            draft: Box::new(draft),
            mode: ComposerMode::Plain,
        },
    )
    .await
    else {
        panic!()
    };
    assert!(lossy);
    assert_eq!(draft.mode, ComposerMode::Plain);
    assert!(draft.text.contains("bold"));
    let Response::DraftConverted { lossy, draft } = request(
        &f.service,
        Request::ConvertDraft {
            draft,
            mode: ComposerMode::Markdown,
        },
    )
    .await
    else {
        panic!()
    };
    assert!(!lossy, "plain → Markdown is lossless");
    assert!(draft.markdown.unwrap().contains("bold"));
    f.service.shutdown().await;
}

#[tokio::test]
async fn drafts_are_autosaved_to_the_server_and_removed_after_sending() {
    let f = setup().await;
    synced(&f).await;
    let mut draft = blank_draft("Autosaved v1");
    draft.text = "first".into();
    let id = save(&f.service, draft.clone()).await;
    eventually("the draft on the server", || async {
        f.server_subjects(MULTI_WORK_ID, "Drafts")
            .contains(&"Autosaved v1".to_owned())
    })
    .await;
    // A later save replaces the copy.
    draft.id = Some(id.clone());
    draft.subject = "Autosaved v2".into();
    save(&f.service, draft).await;
    eventually("the copy replaced", || async {
        let on_server = f.server_subjects(MULTI_WORK_ID, "Drafts");
        on_server.contains(&"Autosaved v2".to_owned())
            && !on_server.contains(&"Autosaved v1".to_owned())
    })
    .await;
    assert_eq!(
        subjects(&f.service, MULTI_WORK_ID, FolderRole::Drafts).await,
        ["Autosaved v2"]
    );
    // It is listed for continuing after a restart.
    let Response::Drafts { drafts } = request(&f.service, Request::ListDrafts).await else {
        panic!()
    };
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].id.as_ref(), Some(&id));
    // Sending removes it.
    request(
        &f.service,
        Request::SendDraft {
            draft_id: id,
            delay_secs: Some(0),
            send_at: None,
            crypto: None,
            expected_revision: None,
        },
    )
    .await;
    sent_with(&f, "Autosaved v2").await;
    eventually("the copy deleted after sending", || async {
        f.server_subjects(MULTI_WORK_ID, "Drafts").is_empty()
    })
    .await;
    let Response::Drafts { drafts } = request(&f.service, Request::ListDrafts).await else {
        panic!()
    };
    assert!(drafts.is_empty(), "{drafts:?}");
    f.service.shutdown().await;
}

async fn edit_draft_message(service: &Service, message_id: &MessageId) -> DraftId {
    match request(
        service,
        Request::EditDraftMessage {
            message_id: message_id.clone(),
        },
    )
    .await
    {
        Response::DraftSaved { draft_id } => draft_id,
        other => panic!("unexpected {other:?}"),
    }
}

async fn stored_draft(service: &Service, draft_id: &DraftId) -> Draft {
    match request(
        service,
        Request::GetDraft {
            draft_id: draft_id.clone(),
        },
    )
    .await
    {
        Response::Draft { draft } => *draft,
        other => panic!("unexpected {other:?}"),
    }
}

/// Puts a draft written by another client into the work account's Drafts
/// folder on the server and waits until it is synced; returns the local
/// message and its UID on the server.
async fn foreign_draft(f: &Fixture, subject: &str, raw: String) -> (MessageId, u64) {
    in_drafts(f, subject, raw, &["\\Draft"]).await
}

/// Puts a message with `flags` into the work account's Drafts folder on the
/// server and waits until it is synced; returns the local message and its
/// UID on the server.
async fn in_drafts(f: &Fixture, subject: &str, raw: String, flags: &[&str]) -> (MessageId, u64) {
    let delivered = f.control(
        "imap-deliver",
        &json!({"mailbox": "Drafts", "flags": flags, "raw": raw}),
    );
    request(
        &f.service,
        Request::SyncNow {
            account_id: Some(AccountId::new(MULTI_WORK_ID)),
        },
    )
    .await;
    let id = common::until_some("the foreign draft synced", || async {
        messages_in(&f.service, MULTI_WORK_ID, FolderRole::Drafts)
            .await
            .into_iter()
            .find(|m| m.subject == subject)
            .map(|m| m.id)
    })
    .await;
    (id, delivered["uid"].as_u64().unwrap())
}

/// The UIDs in the work account's Drafts mailbox on the server.
fn server_draft_uids(f: &Fixture) -> Vec<u64> {
    f.control(
        "imap-messages",
        &json!({ "account": MULTI_WORK_ID, "mailbox": "Drafts" }),
    )
    .as_array()
    .unwrap()
    .iter()
    .map(|m| m["uid"].as_u64().unwrap())
    .collect()
}

/// The local message with `subject` in the work Drafts folder that is not
/// `old`.
async fn other_copy(f: &Fixture, subject: &str, old: &MessageId) -> MessageId {
    common::until_some("Nail's copy listed", || async {
        messages_in(&f.service, MULTI_WORK_ID, FolderRole::Drafts)
            .await
            .into_iter()
            .find(|m| m.subject == subject && &m.id != old)
            .map(|m| m.id)
    })
    .await
}

#[tokio::test]
async fn nails_own_draft_copy_continues_its_draft() {
    let f = setup().await;
    synced(&f).await;
    let mut draft = blank_draft("Half written");
    draft.text = "to be continued".into();
    let id = save(&f.service, draft).await;
    eventually("the copy listed in Drafts", || async {
        subjects(&f.service, MULTI_WORK_ID, FolderRole::Drafts)
            .await
            .contains(&"Half written".to_owned())
    })
    .await;
    let copy = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Drafts,
        "Half written",
    )
    .await;
    assert!(copy.flags.draft);
    // The copy names its draft: no second draft is made.
    assert_eq!(edit_draft_message(&f.service, &copy.id).await, id);
    // R14: on the server the copy is a draft too (`\Draft` with the
    // append), so after the next sync it still names its draft.
    eventually("the copy filed as a draft on the server", || async {
        f.server_flags_of(MULTI_WORK_ID, "Drafts", "Half written")
            .is_some_and(|flags| flags.contains(&"\\Draft".to_owned()))
    })
    .await;
    queue_drained(&f).await;
    request(
        &f.service,
        Request::SyncNow {
            account_id: Some(AccountId::new(MULTI_WORK_ID)),
        },
    )
    .await;
    let synced_copy = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Drafts,
        "Half written",
    )
    .await;
    assert!(synced_copy.flags.draft);
    assert_eq!(edit_draft_message(&f.service, &synced_copy.id).await, id);
    let Response::Drafts { drafts } = request(&f.service, Request::ListDrafts).await else {
        panic!()
    };
    assert_eq!(drafts.len(), 1);
    f.service.shutdown().await;
}

#[tokio::test]
async fn a_draft_from_another_client_is_imported_and_replaced_on_save() {
    let f = setup().await;
    synced(&f).await;
    let welcome = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Inbox,
        "Welcome to Nail",
    )
    .await;
    let parent = body(&f.service, &welcome.id)
        .await
        .headers
        .message_id
        .unwrap();
    let raw = [
        format!("From: Ada Lovelace <{MULTI_WORK_EMAIL}>"),
        "To: Grace <grace@example.net>".into(),
        "Cc: carol@example.com".into(),
        "Bcc: dave@example.org".into(),
        "Subject: Written elsewhere".into(),
        "Message-ID: <elsewhere-1@example.org>".into(),
        format!("In-Reply-To: <{parent}>"),
        "MIME-Version: 1.0".into(),
        "Content-Type: multipart/mixed; boundary=\"b1\"".into(),
        String::new(),
        "--b1".into(),
        "Content-Type: text/html; charset=utf-8".into(),
        String::new(),
        "<p>Started on the <b>phone</b></p>".into(),
        "--b1".into(),
        "Content-Type: text/plain; name=\"notes.txt\"".into(),
        "Content-Disposition: attachment; filename=\"notes.txt\"".into(),
        String::new(),
        "step 1".into(),
        "--b1--".into(),
        String::new(),
    ]
    .join("\r\n");
    let (message, _) = foreign_draft(&f, "Written elsewhere", raw).await;

    let id = edit_draft_message(&f.service, &message).await;
    let draft = stored_draft(&f.service, &id).await;
    assert_eq!(draft.identity_id.as_str(), MULTI_WORK_EMAIL);
    let emails = |list: &[Address]| list.iter().map(|a| a.email.clone()).collect::<Vec<_>>();
    assert_eq!(emails(&draft.to), ["grace@example.net"]);
    assert_eq!(emails(&draft.cc), ["carol@example.com"]);
    assert_eq!(emails(&draft.bcc), ["dave@example.org"]);
    assert_eq!(draft.subject, "Written elsewhere");
    assert_eq!(draft.mode, ComposerMode::Html);
    let html = draft.html.clone().unwrap_or_default();
    assert!(html.contains("phone"), "{html}");
    assert_eq!(draft.attachments.len(), 1);
    assert_eq!(draft.attachments[0].filename, "notes.txt");
    assert_eq!(draft.attachments[0].content_id, None);
    assert_eq!(
        draft.context,
        Some(DraftContext {
            mode: DraftContextMode::Reply,
            message_id: welcome.id.clone(),
        })
    );
    // Opening it again continues the same draft.
    assert_eq!(edit_draft_message(&f.service, &message).await, id);

    // Saving replaces the server's message instead of adding a copy.
    let mut edited = draft;
    edited.subject = "Written elsewhere, finished here".into();
    save(&f.service, edited).await;
    eventually("the message replaced on the server", || async {
        f.server_subjects(MULTI_WORK_ID, "Drafts") == ["Written elsewhere, finished here"]
    })
    .await;
    eventually("one copy listed locally", || async {
        subjects(&f.service, MULTI_WORK_ID, FolderRole::Drafts).await
            == ["Written elsewhere, finished here"]
    })
    .await;
    // The new copy still names the draft.
    let copy = other_copy(&f, "Written elsewhere, finished here", &message).await;
    assert_eq!(edit_draft_message(&f.service, &copy).await, id);
    f.service.shutdown().await;
}

#[tokio::test]
async fn a_draft_without_message_id_is_replaced_by_nails_copy_at_once() {
    let f = setup().await;
    synced(&f).await;
    let raw = format!(
        "From: {MULTI_WORK_EMAIL}\r\nTo: grace@example.net\r\nSubject: No id\r\n\r\nPlain draft\r\n"
    );
    let (message, uid) = foreign_draft(&f, "No id", raw).await;
    let id = edit_draft_message(&f.service, &message).await;
    let draft = stored_draft(&f.service, &id).await;
    assert_eq!(draft.mode, ComposerMode::Plain);
    assert!(draft.text.contains("Plain draft"), "{:?}", draft.text);
    // Nothing could find it again: Nail's copy replaces it right away.
    let copy = other_copy(&f, "No id", &message).await;
    eventually("only Nail's copy on the server", || async {
        let uids = server_draft_uids(&f);
        uids.len() == 1 && uids[0] != uid
    })
    .await;
    assert_eq!(edit_draft_message(&f.service, &copy).await, id);
    f.service.shutdown().await;
}

/// Drafts safety (ADR 0230): a received message in Drafts (no `\Draft`)
/// continues as a new draft that never replaces or deletes it.
#[tokio::test]
async fn a_non_draft_in_drafts_is_copied_and_never_replaced() {
    let f = setup().await;
    synced(&f).await;
    let raw = format!(
        "From: Grace <grace@example.net>\r\nTo: {MULTI_WORK_EMAIL}\r\nSubject: Received mail\r\nMessage-ID: <received-1@example.net>\r\n\r\nNot a draft\r\n"
    );
    let (message, uid) = in_drafts(&f, "Received mail", raw, &[]).await;
    let id = edit_draft_message(&f.service, &message).await;
    let mut draft = stored_draft(&f.service, &id).await;
    assert!(draft.text.contains("Not a draft"), "{:?}", draft.text);
    // Saving adds Nail's own copy next to the message.
    draft.subject = "Received mail, edited".into();
    save(&f.service, draft).await;
    eventually("Nail's copy next to the message", || async {
        let mut subjects = f.server_subjects(MULTI_WORK_ID, "Drafts");
        subjects.sort();
        subjects == ["Received mail", "Received mail, edited"]
    })
    .await;
    // Discarding the draft deletes only Nail's copy.
    assert!(matches!(
        request(&f.service, Request::DeleteDraft { draft_id: id }).await,
        Response::Done
    ));
    eventually("only the message left on the server", || async {
        server_draft_uids(&f) == [uid]
    })
    .await;
    f.service.shutdown().await;
}

/// Waits until the work account has no message write left to replay.
async fn queue_drained(f: &Fixture) {
    eventually("every write replayed", || async {
        f.service
            .store()
            .write_queue_counts()
            .unwrap()
            .iter()
            .all(|a| a.waiting() == 0 && a.failed == 0)
    })
    .await;
}

/// Drafts safety (review of ADR 0232): a draft that an older build linked
/// to a received message in Drafts (no `\Draft`) as its server copy never
/// deletes that message, on autosave or discard, and opening the message
/// starts a draft of its own instead of returning the linked one.
#[tokio::test]
async fn an_old_link_to_a_received_message_never_deletes_it() {
    let f = setup().await;
    synced(&f).await;
    let raw = format!(
        "From: Grace <grace@example.net>\r\nTo: {MULTI_WORK_EMAIL}\r\nSubject: Linked mail\r\nMessage-ID: <received-2@example.net>\r\n\r\nNot a draft either\r\n"
    );
    let (message, uid) = in_drafts(&f, "Linked mail", raw, &[]).await;
    let drafts = folder(&f.service, MULTI_WORK_ID, FolderRole::Drafts)
        .await
        .unwrap();
    let mut draft = blank_draft("Mine v1");
    let id = save(&f.service, draft.clone()).await;
    queue_drained(&f).await;
    // What 0.8.8 wrote when the received message was continued.
    f.service
        .store()
        .set_draft_server_copy(
            &id,
            Some(&nail_store::DraftServerCopy {
                folder_id: drafts.id.clone(),
                uid: None,
                message_id: "received-2@example.net".into(),
            }),
        )
        .unwrap();
    let own = edit_draft_message(&f.service, &message).await;
    assert_ne!(own, id, "the received message starts a draft of its own");

    // Autosave: the old link names no copy to delete.
    draft.id = Some(id.clone());
    draft.subject = "Mine v2".into();
    save(&f.service, draft).await;
    eventually("the new copy on the server", || async {
        f.server_subjects(MULTI_WORK_ID, "Drafts")
            .contains(&"Mine v2".to_owned())
    })
    .await;
    queue_drained(&f).await;
    assert!(server_draft_uids(&f).contains(&uid), "kept after autosave");

    // Discarding the draft that the received message started keeps it too.
    assert!(matches!(
        request(&f.service, Request::DeleteDraft { draft_id: own }).await,
        Response::Done
    ));
    queue_drained(&f).await;
    assert!(server_draft_uids(&f).contains(&uid), "kept after discard");
    f.service.shutdown().await;
}

fn invoice_rule() -> Rule {
    common::subject_rule(
        "Invoices to Archive",
        vec![RuleTrigger::Arrival, RuleTrigger::Manual],
        "old invoice",
        archive_and_flag(),
    )
}

#[tokio::test]
async fn arrival_rules_move_new_mail_and_runs_can_be_undone() {
    let f = setup().await;
    synced(&f).await;
    let mut events = f.service.subscribe();
    let Response::RuleSaved { rule } = request(
        &f.service,
        Request::SaveRule {
            rule: Box::new(invoice_rule()),
            position: None,
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(rule.id.as_str(), "invoices-to-archive");
    let text = std::fs::read_to_string(f.config_dir.path().join("rules.kdl")).unwrap();
    assert!(text.contains("rule \"Invoices to Archive\""), "{text}");
    let Response::Rules { rules } = request(&f.service, Request::ListRules).await else {
        panic!()
    };
    assert_eq!(rules.len(), 1);

    // A dry run explains its matches and changes nothing.
    f.control("imap-deliver",
        &json!({"raw": "From: Shop <shop@example.org>\r\nSubject: Old invoice 1\r\nMessage-ID: <old1@example.org>\r\n\r\nPay.\r\n"}),
    );
    eventually("new mail arrived", || async {
        subjects(&f.service, MULTI_WORK_ID, FolderRole::Archive)
            .await
            .iter()
            .any(|s| s == "Old invoice 1")
    })
    .await;
    let mut archived = false;
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    while !archived {
        let event = tokio::time::timeout_at(deadline, events.recv())
            .await
            .expect("a RuleRunFinished event")
            .unwrap();
        if let Event::RuleRunFinished { run } = event {
            assert_eq!(run.rule_id.as_str(), "invoices-to-archive");
            assert_eq!(run.state, RuleRunState::Done);
            assert_eq!(run.matched, 1);
            assert!(run.undoable);
            archived = true;
        }
    }
    eventually("moved on the server", || async {
        f.server_subjects(MULTI_WORK_ID, "Archive")
            .contains(&"Old invoice 1".to_owned())
    })
    .await;
    let moved = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Archive,
        "Old invoice 1",
    )
    .await;
    assert!(moved.flags.flagged);

    // Undo puts it back as one unit.
    let Response::RuleRuns { runs } = request(
        &f.service,
        Request::ListRuleRuns {
            rule_id: None,
            limit: 10,
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(runs.len(), 1, "{runs:#?}");
    let Response::Queued { op_ids } = request(
        &f.service,
        Request::UndoRuleRun {
            run_id: runs[0].id.clone(),
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(op_ids.len(), 2);
    eventually("back in the inbox, unflagged", || async {
        let folder = folder(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .unwrap();
        messages(&f.service, &folder.id)
            .await
            .iter()
            .any(|m| m.subject == "Old invoice 1" && !m.flags.flagged)
    })
    .await;
    eventually("back in the server's inbox", || async {
        f.server_subjects(MULTI_WORK_ID, "INBOX")
            .contains(&"Old invoice 1".to_owned())
    })
    .await;
    assert!(matches!(
        request(
            &f.service,
            Request::UndoRuleRun {
                run_id: runs[0].id.clone(),
            },
        )
        .await,
        Response::Error {
            code: ErrorCode::Conflict,
            ..
        }
    ));

    // The dry run over the inbox now finds it again, with the reason.
    let Response::RuleTested { scanned, matches } = request(
        &f.service,
        Request::TestRule {
            rule: Box::new(invoice_rule()),
            message_ids: vec![],
            folder_id: None,
            limit: 10,
        },
    )
    .await
    else {
        panic!()
    };
    assert!(scanned >= 15);
    assert_eq!(matches.len(), 1, "{matches:#?}");
    assert_eq!(matches[0].message.subject, "Old invoice 1");
    assert!(
        matches[0]
            .explanation
            .iter()
            .any(|h| h.matched && h.path == [0] && h.value.as_deref() == Some("Old invoice 1"))
    );
    assert!(
        subjects(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .contains(&"Old invoice 1".to_owned()),
        "a dry run changes nothing"
    );

    // A manual run moves it again.
    let run = run_rule(&f.service, &rule.id).await;
    assert_eq!(run.matched, 1);
    eventually("moved by the manual run", || async {
        subjects(&f.service, MULTI_WORK_ID, FolderRole::Archive)
            .await
            .contains(&"Old invoice 1".to_owned())
    })
    .await;

    // A dry run on named messages tests exactly those (as a run on them
    // acts on them), not the rule's Inboxes.
    let archived = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Archive,
        "Old invoice 1",
    )
    .await;
    let test_on = |message_ids: Vec<MessageId>| Request::TestRule {
        rule: Box::new(invoice_rule()),
        message_ids,
        folder_id: None,
        limit: 1,
    };
    let Response::RuleTested { matches, .. } = request(&f.service, test_on(vec![])).await else {
        panic!()
    };
    assert!(matches.is_empty(), "{matches:#?}");
    let Response::RuleTested { scanned, matches } =
        request(&f.service, test_on(vec![archived.id.clone()])).await
    else {
        panic!()
    };
    assert_eq!(scanned, 1);
    assert_eq!(matches.len(), 1, "{matches:#?}");
    assert_eq!(matches[0].message.id, archived.id);

    // Text form round trip, and positioned errors.
    let Response::RuleText { text } = request(
        &f.service,
        Request::RuleToText {
            rule: Box::new(rule.as_ref().clone()),
        },
    )
    .await
    else {
        panic!()
    };
    let Response::RuleParsed {
        rule: parsed,
        errors,
    } = request(&f.service, Request::RuleFromText { text, draft: false }).await
    else {
        panic!()
    };
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(parsed.unwrap().name, "Invoices to Archive");
    let Response::RuleParsed { rule, errors } = request(
        &f.service,
        Request::RuleFromText {
            text: "rule \"x\" {\n    when {\n        subject regex=\"(\"\n    }\n}\n".into(),
            draft: false,
        },
    )
    .await
    else {
        panic!()
    };
    assert!(!errors.is_empty(), "{rule:?}");

    // Delete.
    assert!(matches!(
        request(&f.service, Request::DeleteRule { rule_id: rule_id() }).await,
        Response::Done
    ));
    assert!(matches!(
        request(&f.service, Request::DeleteRule { rule_id: rule_id() }).await,
        Response::Error {
            code: ErrorCode::NotFound,
            ..
        }
    ));
    f.service.shutdown().await;
}

/// R1 (ADR 0219): several rules run on one selection, in file order, each
/// as its own run that undoes on its own; a bad id runs nothing.
#[tokio::test]
async fn several_rules_run_on_a_selection_in_file_order() {
    let f = setup().await;
    synced(&f).await;
    f.control(
        "imap-deliver",
        &json!({"raw": "From: Shop <shop@example.org>
Subject: Batch invoice 7
Message-ID: <batch7@example.org>

Pay.
"}),
    );
    eventually("new mail arrived", || async {
        subjects(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .iter()
            .any(|s| s == "Batch invoice 7")
    })
    .await;
    let message = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Inbox,
        "Batch invoice 7",
    )
    .await;
    let manual = || vec![RuleTrigger::Manual];
    let flag = save_rule(
        &f.service,
        common::subject_rule(
            "Flag batches",
            manual(),
            "batch invoice",
            vec![RuleAction::Flag { flagged: true }],
        ),
    )
    .await;
    let tag = save_rule(
        &f.service,
        common::subject_rule(
            "Tag batches",
            manual(),
            "batch invoice",
            vec![RuleAction::Tag {
                tag: "batch".into(),
            }],
        ),
    )
    .await;
    let run_rules = |rule_ids: Vec<nail_api::RuleId>| Request::RunRules {
        rule_ids,
        message_ids: vec![message.id.clone()],
        folder_id: None,
        list: None,
    };

    // Refused before anything runs: no rules, or one unknown rule.
    for (ids, code) in [
        (vec![], ErrorCode::InvalidRequest),
        (vec![flag.id.clone(), "missing".into()], ErrorCode::NotFound),
    ] {
        let response = request(&f.service, run_rules(ids)).await;
        assert!(
            matches!(&response, Response::Error { code: c, .. } if *c == code),
            "{response:?}"
        );
    }
    let Response::RuleRuns { runs } = request(
        &f.service,
        Request::ListRuleRuns {
            rule_id: None,
            limit: 10,
        },
    )
    .await
    else {
        panic!()
    };
    assert!(runs.is_empty(), "a refused request runs nothing: {runs:?}");

    // Asked in another order (and twice), run in file order, once each.
    let Response::RulesRan { runs } = request(
        &f.service,
        run_rules(vec![tag.id.clone(), flag.id.clone(), tag.id.clone()]),
    )
    .await
    else {
        panic!("RulesRan expected")
    };
    let order: Vec<&str> = runs.iter().map(|r| r.rule_id.as_str()).collect();
    assert_eq!(order, [flag.id.as_str(), tag.id.as_str()]);
    assert!(runs.iter().all(|r| r.matched == 1), "{runs:?}");
    eventually("flagged and tagged", || async {
        let m = find(
            &f.service,
            MULTI_WORK_ID,
            FolderRole::Inbox,
            "Batch invoice 7",
        )
        .await;
        m.flags.flagged && m.tags.iter().any(|t| t == "batch")
    })
    .await;

    // Each run undoes on its own.
    assert!(matches!(
        request(
            &f.service,
            Request::UndoRuleRun {
                run_id: runs[1].id.clone()
            }
        )
        .await,
        Response::Queued { .. }
    ));
    eventually("the tag is gone, the flag stays", || async {
        let m = find(
            &f.service,
            MULTI_WORK_ID,
            FolderRole::Inbox,
            "Batch invoice 7",
        )
        .await;
        m.flags.flagged && !m.tags.iter().any(|t| t == "batch")
    })
    .await;
    f.service.shutdown().await;
}

/// R8 (ADR 0251): "Run rules on selected" after select all runs on every
/// row of the list — minus the deselected rows and what arrived after
/// the list was counted — as one run per rule with a `messages` target,
/// undone as a whole.
#[tokio::test]
async fn rules_run_on_a_whole_list_and_undo_as_one() {
    use nail_api::mail_actions::{MailList, MessageTarget};
    let f = setup().await;
    synced(&f).await;
    let inbox = folder(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
        .await
        .unwrap();
    let mut rule = common::subject_rule(
        "Tag the list",
        vec![RuleTrigger::Manual],
        "",
        vec![RuleAction::Tag {
            tag: "listed".into(),
        }],
    );
    rule.conditions = Condition::always();
    let rule = save_rule(&f.service, rule).await;
    let list = |except: Vec<MessageTarget>, as_of: Option<String>| nail_api::ListTarget {
        list: MailList::Messages {
            folder_id: inbox.id.clone(),
        },
        except,
        as_of,
    };
    let run = |list: nail_api::ListTarget| Request::RunRules {
        rule_ids: vec![rule.id.clone()],
        message_ids: Vec::new(),
        folder_id: None,
        list: Some(list),
    };

    // The confirmation counts the list and marks it.
    let Response::MailTargets { resolution } = request(
        &f.service,
        Request::ResolveMailTargets {
            targets: vec![MessageTarget::List(list(Vec::new(), None))],
            action: nail_api::MailAction::Archive,
        },
    )
    .await
    else {
        panic!("MailTargets expected")
    };
    assert_eq!(resolution.messages, 15);
    let as_of = resolution.as_of.clone().expect("a list is marked");

    // A list run takes no other target.
    let mut mixed = run(list(Vec::new(), None));
    if let Request::RunRules { folder_id, .. } = &mut mixed {
        *folder_id = Some(inbox.id.clone());
    }
    let response = request(&f.service, mixed).await;
    assert!(
        matches!(
            &response,
            Response::Error {
                code: ErrorCode::InvalidRequest,
                ..
            }
        ),
        "{response:?}"
    );

    // Mail that arrives after the count is not touched; neither is the
    // deselected row.
    f.control(
        "imap-deliver",
        &json!({"raw": "From: Late <late@example.org>\r\nSubject: Late arrival\r\nMessage-ID: <late@example.org>\r\n\r\nHi.\r\n"}),
    );
    eventually("the late mail arrived", || async {
        subjects(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .iter()
            .any(|s| s == "Late arrival")
    })
    .await;
    let skipped = messages(&f.service, &inbox.id)
        .await
        .into_iter()
        .find(|m| m.subject != "Late arrival")
        .unwrap();
    let Response::RulesRan { runs } = request(
        &f.service,
        run(list(
            vec![MessageTarget::Message {
                message_id: skipped.id.clone(),
            }],
            Some(as_of),
        )),
    )
    .await
    else {
        panic!("RulesRan expected")
    };
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].matched, 14);
    assert_eq!(
        runs[0].target,
        nail_api::rules::RuleRunTarget::Messages { count: 14 }
    );
    let tagged = || async {
        messages(&f.service, &inbox.id)
            .await
            .into_iter()
            .filter(|m| m.tags.iter().any(|t| t == "listed"))
            .map(|m| m.subject)
            .collect::<Vec<_>>()
    };
    eventually("the list is tagged", || async {
        tagged().await.len() == 14
    })
    .await;
    let now = tagged().await;
    assert!(!now.iter().any(|s| s == "Late arrival"), "{now:?}");
    assert!(!now.contains(&skipped.subject), "{now:?}");

    // One undo takes it all back.
    assert!(matches!(
        request(
            &f.service,
            Request::UndoRuleRun {
                run_id: runs[0].id.clone()
            }
        )
        .await,
        Response::Queued { .. }
    ));
    eventually("every tag is gone", || async { tagged().await.is_empty() }).await;
    f.service.shutdown().await;
}

/// R2 (ADR 0222): a message's values for rule conditions, picker values,
/// drafts that survive the text view, and a run history that records its
/// target and goes with its rule.
#[tokio::test]
async fn rule_values_drafts_and_run_history() {
    let f = setup().await;
    synced(&f).await;
    f.control(
        "imap-deliver",
        &json!({"raw": "From: News Desk <desk@example.org>
To: Ann <ann@example.com>
Cc: team@example.net
Reply-To: replies@example.org
List-Id: \"Daily news\" <daily.example.org>
X-Mailer: Example
Subject: Daily list 12
Message-ID: <daily12@example.org>

Read me.
"}),
    );
    eventually("new mail arrived", || async {
        subjects(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .iter()
            .any(|s| s == "Daily list 12")
    })
    .await;
    let message = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Inbox,
        "Daily list 12",
    )
    .await;
    let facts = || async {
        match request(
            &f.service,
            Request::GetMessageFacts {
                message_id: message.id.clone(),
            },
        )
        .await
        {
            Response::MessageFacts { facts } => facts,
            other => panic!("MessageFacts expected: {other:?}"),
        }
    };
    eventually("the raw message is stored", || async {
        facts().await.list_id.is_some()
    })
    .await;
    let facts = facts().await;
    assert_eq!(facts.list_id.as_deref(), Some("daily.example.org"));
    assert_eq!(facts.from[0].email, "desk@example.org");
    assert_eq!(facts.cc[0].email, "team@example.net");
    assert_eq!(facts.reply_to[0].email, "replies@example.org");
    assert_eq!(facts.folder_id, message.folder_id);
    assert!(facts.header_names.iter().any(|n| n == "X-Mailer"));
    assert_eq!(facts.tags, message.tags);
    assert!(matches!(
        request(
            &f.service,
            Request::GetMessageFacts {
                message_id: "missing".into(),
            },
        )
        .await,
        Response::Error {
            code: ErrorCode::NotFound,
            ..
        }
    ));
    let suggest = |kind, prefix: &str| {
        let prefix = prefix.to_owned();
        let service = &f.service;
        async move {
            match request(
                service,
                Request::SuggestValues {
                    kind,
                    prefix,
                    limit: 10,
                },
            )
            .await
            {
                Response::ValueSuggestions { values } => values,
                other => panic!("ValueSuggestions expected: {other:?}"),
            }
        }
    };
    let lists = suggest(nail_api::rules::SuggestKind::MailingList, "daily").await;
    assert_eq!(lists[0].value, "daily.example.org");
    assert_eq!(lists[0].label.as_deref(), Some("Daily news"));
    let headers = suggest(nail_api::rules::SuggestKind::HeaderName, "x-mail").await;
    assert_eq!(headers[0].value, "X-Mailer");

    // Runs record what they ran on.
    let rule = save_rule(
        &f.service,
        common::subject_rule(
            "Tag lists",
            vec![RuleTrigger::Manual],
            "daily list",
            vec![RuleAction::Tag {
                tag: "listed".into(),
            }],
        ),
    )
    .await;
    for (message_ids, folder_id, target) in [
        (
            vec![message.id.clone()],
            None,
            nail_api::rules::RuleRunTarget::Messages { count: 1 },
        ),
        (
            vec![],
            Some(message.folder_id.clone()),
            nail_api::rules::RuleRunTarget::Folder {
                folder_id: message.folder_id.clone(),
            },
        ),
    ] {
        let Response::RulesRan { runs } = request(
            &f.service,
            Request::RunRules {
                rule_ids: vec![rule.id.clone()],
                message_ids,
                folder_id,
                list: None,
            },
        )
        .await
        else {
            panic!("RulesRan expected")
        };
        assert_eq!(runs[0].target, target);
    }
    eventually("the tag is suggested", || async {
        suggest(nail_api::rules::SuggestKind::Tag, "LIST")
            .await
            .iter()
            .any(|v| v.value == "listed")
    })
    .await;

    // A draft without a name survives the text view.
    let Response::RuleParsed {
        rule: draft,
        errors,
    } = request(
        &f.service,
        Request::RuleFromText {
            text: "rule \"\" {\n    when {\n        subject contains=\"\"\n    }\n}\n".into(),
            draft: true,
        },
    )
    .await
    else {
        panic!("RuleParsed expected")
    };
    assert_eq!(draft.expect("the draft comes back").name, "");
    assert_eq!(errors.len(), 2, "{errors:?}");

    // Blank values of a draft's actions are reported once each, by the
    // draft read at their position (R8): no second issue from the rule
    // check.
    let Response::RuleParsed {
        rule: draft,
        errors,
    } = request(
        &f.service,
        Request::RuleFromText {
            text: "rule \"Gaps\" {\n    then {\n        tag \"\"\n        forward \"\"\n        \
                   move \"\"\n        reply \"\"\n    }\n}\n"
                .into(),
            draft: true,
        },
    )
    .await
    else {
        panic!("RuleParsed expected")
    };
    assert_eq!(draft.expect("the draft comes back").actions.len(), 4);
    let ids: Vec<&str> = errors
        .iter()
        .filter_map(|e| e.localized.as_ref().map(|l| l.id.as_str()))
        .collect();
    assert_eq!(ids, ["config-empty"; 4], "{errors:?}");
    let lines: std::collections::BTreeSet<u32> = errors.iter().map(|e| e.line).collect();
    assert_eq!(lines.len(), 4, "each gap at its own line: {errors:?}");

    // Deleting the rule deletes its runs.
    let runs_of = || async {
        match request(
            &f.service,
            Request::ListRuleRuns {
                rule_id: Some(rule.id.clone()),
                limit: 10,
            },
        )
        .await
        {
            Response::RuleRuns { runs } => runs,
            other => panic!("RuleRuns expected: {other:?}"),
        }
    };
    assert_eq!(runs_of().await.len(), 2);
    assert!(matches!(
        request(
            &f.service,
            Request::DeleteRule {
                rule_id: rule.id.clone()
            }
        )
        .await,
        Response::Done
    ));
    assert_eq!(runs_of().await, Vec::new());
    f.service.shutdown().await;
}

fn rule_id() -> nail_api::RuleId {
    "invoices-to-archive".into()
}

#[tokio::test]
async fn invalid_rules_are_refused_and_hand_edits_reported() {
    let f = setup().await;
    let mut bad = invoice_rule();
    bad.conditions = Condition::Subject {
        matches: TextMatch {
            op: TextOp::Regex,
            value: "(".into(),
            case_sensitive: false,
        },
    };
    assert!(matches!(
        request(
            &f.service,
            Request::SaveRule {
                rule: Box::new(bad),
                position: None,
            },
        )
        .await,
        Response::Error {
            code: ErrorCode::InvalidRequest,
            ..
        }
    ));
    // A hand-edited broken rules.kdl is reported with every error.
    let mut events = f.service.subscribe();
    std::fs::write(
        f.config_dir.path().join("rules.kdl"),
        "rule \"a\" trigger=\"never\" { }\nrule \"b\" { then { move } }\n",
    )
    .unwrap();
    let errors = next_matching(
        &mut events,
        "a ConfigErrors event for rules.kdl",
        |e| match e {
            Event::ConfigErrors { file, errors } if file == "rules.kdl" => Some(errors),
            _ => None,
        },
    )
    .await;
    assert!(errors.len() >= 2, "{errors:?}");
    let on_connect = f.service.config_error_events();
    assert!(on_connect.iter().any(|e| matches!(
        e,
        Event::ConfigErrors { file, errors } if file == "rules.kdl" && errors.len() >= 2
    )));
    f.service.shutdown().await;
}

#[tokio::test]
async fn layout_write_back_merge_backups_and_every_error() {
    let f = setup().await;
    let mut events = f.service.subscribe();
    // The three panes: the mail view's window (M5b), its root split.
    let patch = LayoutPatch::SplitSizes {
        node: LayoutNodeRef {
            window: "mail".into(),
            breakpoint: 0,
            path: vec![],
        },
        sizes: vec!["30%".into(), "1fr".into(), "1.4fr".into()],
    };
    let response = request(
        &f.service,
        Request::UpdateLayout {
            patches: vec![patch],
            base_revision: None,
        },
    )
    .await;
    assert!(matches!(response, Response::Done), "{response:?}");
    let text = std::fs::read_to_string(f.config_dir.path().join("layout.kdl")).unwrap();
    assert!(text.contains("30%"), "{text}");
    let changed = tokio::time::timeout(TIMEOUT, async {
        loop {
            if let Ok(Event::ConfigChanged { .. }) = events.recv().await {
                return;
            }
        }
    })
    .await;
    assert!(changed.is_ok(), "ConfigChanged after the write-back");

    // Merge a theme: preview, apply (with a backup), revert.
    let incoming = "theme \"Shared\" extends=\"default\" {\n    tokens {\n        color \"accent\" \"#ff0000\"\n    }\n}\n";
    let Response::ConfigMergePreview { preview } = request(
        &f.service,
        Request::PreviewConfigMerge {
            file: ConfigFile::Theme,
            incoming: incoming.into(),
        },
    )
    .await
    else {
        panic!()
    };
    assert!(!preview.sections.is_empty(), "{preview:#?}");
    let Response::ConfigMergeApplied { backup } = request(
        &f.service,
        Request::ApplyConfigMerge {
            file: ConfigFile::Theme,
            incoming: incoming.into(),
            choices: Vec::new(),
            default: nail_api::customize::MergeTake::Theirs,
        },
    )
    .await
    else {
        panic!()
    };
    let theme = std::fs::read_to_string(f.config_dir.path().join("theme.kdl")).unwrap();
    assert!(theme.contains("#ff0000"), "{theme}");
    let Response::ConfigBackups { backups } = request(
        &f.service,
        Request::ListConfigBackups {
            file: ConfigFile::Theme,
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(backups[0].id, backup.id);
    assert!(matches!(
        request(
            &f.service,
            Request::RevertConfig {
                file: ConfigFile::Theme,
                backup_id: None,
            },
        )
        .await,
        Response::Done
    ));
    let theme = std::fs::read_to_string(f.config_dir.path().join("theme.kdl")).unwrap_or_default();
    assert!(!theme.contains("#ff0000"), "{theme}");

    // Opening an editor is disabled for this (test) session.
    assert!(matches!(
        request(
            &f.service,
            Request::OpenConfigFile {
                file: ConfigFile::Layout,
                line: 1,
                column: 1,
            },
        )
        .await,
        Response::Error {
            code: ErrorCode::Unsupported,
            ..
        }
    ));

    // Every error of a broken accounts.kdl is reported at once.
    let mut events = f.service.subscribe();
    std::fs::write(
        f.config_dir.path().join("accounts.kdl"),
        "account \"a\" email=\"x\" { imap host=\"h\" }\naccount \"b\" email=\"y\" { imap host=\"h\" }\n",
    )
    .unwrap();
    let errors = next_matching(
        &mut events,
        "a ConfigErrors event for accounts.kdl",
        |e| match e {
            Event::ConfigErrors { file, errors } if file == "accounts.kdl" => Some(errors),
            _ => None,
        },
    )
    .await;
    assert_eq!(errors.len(), 2, "{errors:?}");
    f.service.shutdown().await;
}

#[tokio::test]
async fn the_mcp_server_runs_with_the_core_as_data_provider() {
    let f = setup().await;
    let Response::McpServer { info } = request(&f.service, Request::GetMcpServerInfo).await else {
        panic!()
    };
    assert!(!info.running);
    let endpoint = f.config_dir.path().join("mcp-endpoint.json");
    let running = f
        .service
        .start_mcp_server(0, Some(endpoint.clone()))
        .await
        .unwrap();
    assert!(running.url().starts_with("http://127.0.0.1:"));
    assert!(endpoint.exists());
    let Response::McpServer { info } = request(&f.service, Request::GetMcpServerInfo).await else {
        panic!()
    };
    assert!(info.running);
    assert_eq!(info.url.as_deref(), Some(running.url().as_str()));

    let Response::McpClientCreated { client, token } = request(
        &f.service,
        Request::CreateMcpClient {
            name: "Agent".into(),
            grant: nail_api::mcp::McpGrant::default(),
        },
    )
    .await
    else {
        panic!()
    };
    assert!(token.starts_with("nail_mcp_"));
    let Response::McpClients { clients } = request(&f.service, Request::ListMcpClients).await
    else {
        panic!()
    };
    assert_eq!(clients[0].id, client.id);

    running.shutdown().await;
    let Response::McpServer { info } = request(&f.service, Request::GetMcpServerInfo).await else {
        panic!()
    };
    assert!(!info.running);
    let _ = MULTI_HOME_ID;
    f.service.shutdown().await;
}

fn subject_rule(name: &str, trigger: RuleTrigger, subject: &str, action: RuleAction) -> Rule {
    common::subject_rule(name, vec![trigger], subject, vec![action])
}

#[tokio::test]
async fn on_send_and_scheduled_rules_run() {
    let f = setup().await;
    synced(&f).await;
    for rule in [
        subject_rule(
            "Tag what I send",
            RuleTrigger::OnSend,
            "tag me",
            RuleAction::Tag {
                tag: "sent-by-rule".into(),
            },
        ),
        subject_rule(
            "Flag welcomes",
            RuleTrigger::Schedule {
                interval_minutes: 60,
            },
            "Welcome to Nail",
            RuleAction::Flag { flagged: true },
        ),
    ] {
        assert!(matches!(
            request(
                &f.service,
                Request::SaveRule {
                    rule: Box::new(rule),
                    position: None,
                },
            )
            .await,
            Response::RuleSaved { .. }
        ));
    }
    // The scheduled rule runs on the next tick.
    eventually("the scheduled rule flagged the welcome", || async {
        find(
            &f.service,
            MULTI_WORK_ID,
            FolderRole::Inbox,
            "Welcome to Nail",
        )
        .await
        .flags
        .flagged
    })
    .await;
    // The on-send rule tags the Sent copy.
    send_now(&f.service, blank_draft("Please tag me")).await;
    eventually("the Sent copy tagged", || async {
        let Some(sent) = folder(&f.service, MULTI_WORK_ID, FolderRole::Sent).await else {
            return false;
        };
        messages(&f.service, &sent.id)
            .await
            .iter()
            .any(|m| m.subject == "Please tag me" && m.tags.iter().any(|t| t == "sent-by-rule"))
    })
    .await;
    let Response::RuleRuns { runs } = request(
        &f.service,
        Request::ListRuleRuns {
            rule_id: None,
            limit: 10,
        },
    )
    .await
    else {
        panic!()
    };
    let causes: Vec<_> = runs.iter().map(|r| r.cause).collect();
    assert!(
        causes.contains(&nail_api::rules::RuleRunCause::OnSend),
        "{causes:?}"
    );
    assert!(
        causes.contains(&nail_api::rules::RuleRunCause::Schedule),
        "{causes:?}"
    );
    f.service.shutdown().await;
}

#[tokio::test]
async fn rules_forward_redirect_reply_and_copy() {
    let f = setup().await;
    synced(&f).await;
    let rule = Rule {
        actions: vec![
            RuleAction::Copy {
                folder: FolderRef::Role {
                    role: FolderRole::Archive,
                    account_id: None,
                },
            },
            RuleAction::Forward {
                to: vec!["boss@example.org".into()],
                identity_id: None,
            },
            RuleAction::Redirect {
                to: vec!["desk@example.org".into()],
            },
            RuleAction::Reply {
                template: "Hello {sender.name}, thanks for “{subject}”.".into(),
                identity_id: None,
            },
        ],
        triggers: vec![RuleTrigger::Manual],
        ..subject_rule(
            "Everything",
            RuleTrigger::Manual,
            "Welcome to Nail",
            RuleAction::Stop,
        )
    };
    let Response::RuleSaved { rule } = request(
        &f.service,
        Request::SaveRule {
            rule: Box::new(rule),
            position: None,
        },
    )
    .await
    else {
        panic!()
    };
    let run = run_rule(&f.service, &rule.id).await;
    assert_eq!(run.matched, 1);
    assert_eq!(run.state, RuleRunState::Done, "{run:?}");
    // Nothing was queued that could be undone.
    assert!(!run.undoable);

    let forwarded = sent_with(&f, "Fwd: Welcome to Nail").await;
    assert!(forwarded.contains("boss@example.org"), "{forwarded}");
    // Rule mail is marked as automatic (RFC 3834) and with the loop marker.
    assert!(
        forwarded.contains("Auto-Submitted: auto-generated"),
        "{forwarded}"
    );
    assert!(forwarded.contains("X-Nail-Loop: "), "{forwarded}");
    let replied = sent_with(&f, "Re: Welcome to Nail").await;
    assert!(
        replied.contains("Hello Ada Lovelace, thanks for"),
        "{replied}"
    );
    assert!(
        replied.contains("Auto-Submitted: auto-replied"),
        "{replied}"
    );
    eventually("the redirect", || async {
        f.control("smtp-messages", &json!({}))
            .as_array()
            .unwrap()
            .iter()
            .any(|m| {
                m["to"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|t| t == "desk@example.org")
                    && m["data"]
                        .as_str()
                        .unwrap()
                        .contains("Resent-To: desk@example.org")
                    && m["data"].as_str().unwrap().contains("X-Nail-Loop: ")
            })
    })
    .await;
    // The redirect went through the outbox: it has a Sent copy (the
    // original subject; the forward and reply have Fwd: / Re:).
    eventually("the redirect's Sent copy", || async {
        f.server_subjects(MULTI_WORK_ID, "Sent")
            .contains(&"Welcome to Nail".to_owned())
    })
    .await;
    eventually("the copy in Archive", || async {
        subjects(&f.service, MULTI_WORK_ID, FolderRole::Archive)
            .await
            .contains(&"Welcome to Nail".to_owned())
    })
    .await;
    // The original stays where it was.
    assert!(
        subjects(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .contains(&"Welcome to Nail".to_owned())
    );
    f.service.shutdown().await;
}

#[tokio::test]
async fn on_send_forwards_do_not_forward_their_own_forwards() {
    let f = setup().await;
    synced(&f).await;
    let rule = Rule {
        conditions: Condition::All {
            conditions: Vec::new(),
        },
        ..subject_rule(
            "Archive what I send",
            RuleTrigger::OnSend,
            "",
            RuleAction::Forward {
                to: vec!["archive@example.org".into()],
                identity_id: None,
            },
        )
    };
    save_rule(&f.service, rule).await;
    send_now(&f.service, blank_draft("Loop check")).await;
    sent_with(&f, "Fwd: Loop check").await;
    // The forward's own Sent copy is filed without running on-send rules.
    eventually("the forward's Sent copy", || async {
        f.server_subjects(MULTI_WORK_ID, "Sent")
            .contains(&"Fwd: Loop check".to_owned())
    })
    .await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let subjects = f.smtp_subjects();
    assert_eq!(
        subjects.iter().filter(|s| s.contains("Loop check")).count(),
        2,
        "{subjects:?}"
    );
    assert!(
        !subjects.iter().any(|s| s.contains("Fwd: Fwd:")),
        "{subjects:?}"
    );
    f.service.shutdown().await;
}

#[tokio::test]
async fn arrival_rules_leave_rule_mail_alone_and_redirects_survive_a_delete() {
    let f = setup().await;
    synced(&f).await;
    let rule = Rule {
        actions: vec![
            RuleAction::Redirect {
                to: vec!["desk@example.org".into()],
            },
            RuleAction::Reply {
                template: "Away. About **{subject}**: see [help](https://help.example).".into(),
                identity_id: None,
            },
            RuleAction::Delete { permanent: true },
        ],
        ..subject_rule(
            "Redirect everything",
            RuleTrigger::Arrival,
            "incoming",
            RuleAction::Stop,
        )
    };
    save_rule(&f.service, rule).await;
    // Mail a rule sent (here: another Nail's redirect) is left alone …
    f.control("imap-deliver",
        &json!({"raw": "From: Bob <bob@example.org>\r\nSubject: incoming loop\r\nX-Nail-Loop: bob@example.org\r\nMessage-ID: <loop1@example.org>\r\n\r\nHi.\r\n"}),
    );
    // … ordinary mail is redirected (through the outbox, after the
    // message was already deleted by the next action) and answered.
    f.control("imap-deliver",
        &json!({"raw": "From: Bob <bob@example.org>\r\nSubject: incoming plain [Verify](https://evil.example) <img src=https://evil.example/t.png>\r\nMessage-ID: <plain1@example.org>\r\n\r\nHi.\r\n"}),
    );
    eventually("the plain message redirected", || async {
        f.control("smtp-messages", &json!({}))
            .as_array()
            .unwrap()
            .iter()
            .any(|m| {
                let data = m["data"].as_str().unwrap();
                data.contains("Resent-To: desk@example.org")
                    && data.contains("Subject: incoming plain")
            })
    })
    .await;
    // The sender's subject is text in the reply, never a link or image.
    eventually("the reply", || async {
        f.smtp_data()
            .iter()
            .any(|d| d.contains("Auto-Submitted: auto-replied"))
    })
    .await;
    let reply = f
        .smtp_data()
        .into_iter()
        .find(|d| d.contains("Auto-Submitted: auto-replied"))
        .unwrap();
    let html = reply[reply.find("Content-Type: text/html").unwrap()..]
        .replace("=\r\n", "")
        .replace("=\n", "")
        .replace("=3D", "=");
    assert!(html.contains("href=\"https://help.example\""), "{reply}");
    assert!(!html.contains("href=\"https://evil.example\""), "{reply}");
    assert!(!html.contains("<img"), "{reply}");
    eventually("both processed and deleted", || async {
        let inbox = subjects(&f.service, MULTI_WORK_ID, FolderRole::Inbox).await;
        !inbox.iter().any(|s| s.starts_with("incoming"))
    })
    .await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let subjects = f.smtp_subjects();
    assert!(
        !subjects.iter().any(|s| s.contains("incoming loop")),
        "{subjects:?}"
    );
    f.service.shutdown().await;
}

#[tokio::test]
async fn autosaves_racing_uploads_leave_no_stale_server_drafts() {
    let f = setup().await;
    synced(&f).await;
    for (round, finish) in [("sent", true), ("deleted", false)] {
        let mut draft = blank_draft(&format!("Racing {round} 0"));
        let id = save(&f.service, draft.clone()).await;
        draft.id = Some(id.clone());
        // Saves around the upload delay (300 ms in tests), so later saves
        // land while earlier uploads run.
        for n in 1..8 {
            tokio::time::sleep(Duration::from_millis(40 * n)).await;
            draft.subject = format!("Racing {round} {n}");
            save(&f.service, draft.clone()).await;
        }
        tokio::time::sleep(Duration::from_millis(320)).await;
        if finish {
            assert!(matches!(
                request(
                    &f.service,
                    Request::SendDraft {
                        draft_id: id,
                        delay_secs: Some(0),
                        send_at: None,
                        crypto: None,
                        expected_revision: None,
                    },
                )
                .await,
                Response::SendQueued { .. }
            ));
            sent_with(&f, &format!("Racing {round} 7")).await;
        } else {
            assert!(matches!(
                request(&f.service, Request::DeleteDraft { draft_id: id }).await,
                Response::Done
            ));
        }
        eventually("no copy left on the server", || async {
            f.server_subjects(MULTI_WORK_ID, "Drafts").is_empty()
                && subjects(&f.service, MULTI_WORK_ID, FolderRole::Drafts)
                    .await
                    .is_empty()
        })
        .await;
        // … and none appears later.
        tokio::time::sleep(Duration::from_millis(800)).await;
        assert!(
            f.server_subjects(MULTI_WORK_ID, "Drafts").is_empty(),
            "{round}"
        );
        assert!(
            subjects(&f.service, MULTI_WORK_ID, FolderRole::Drafts)
                .await
                .is_empty(),
            "{round}"
        );
    }
    f.service.shutdown().await;
}

#[tokio::test]
async fn undo_restores_what_it_can_when_a_message_was_moved_back_by_hand() {
    let f = setup().await;
    synced(&f).await;
    let rule = save_rule(
        &f.service,
        Rule {
            triggers: vec![RuleTrigger::Manual],
            ..invoice_rule()
        },
    )
    .await;
    for n in ["A", "B"] {
        f.control("imap-deliver",
            &json!({"raw": format!("From: Shop <shop@example.org>\r\nSubject: Old invoice {n}\r\nMessage-ID: <inv{n}@example.org>\r\n\r\nPay.\r\n")}),
        );
    }
    eventually("both invoices arrived", || async {
        let inbox = subjects(&f.service, MULTI_WORK_ID, FolderRole::Inbox).await;
        inbox
            .iter()
            .filter(|s| s.starts_with("Old invoice"))
            .count()
            == 2
    })
    .await;
    let run = run_rule(&f.service, &rule.id).await;
    assert_eq!(run.matched, 2);
    assert!(run.undoable);
    // The user moves A back by hand.
    let a = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Archive,
        "Old invoice A",
    )
    .await;
    assert!(matches!(
        request(
            &f.service,
            Request::MoveMessages {
                message_ids: vec![a.id.clone()],
                target: nail_api::MoveTarget::Role(FolderRole::Inbox),
            },
        )
        .await,
        Response::Queued { .. }
    ));
    // Undo still restores B (and unflags both); A's move back is skipped.
    let Response::Queued { op_ids } = request(
        &f.service,
        Request::UndoRuleRun {
            run_id: run.id.clone(),
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(op_ids.len(), 3, "{op_ids:?}");
    eventually("both back in the inbox, unflagged", || async {
        let folder = folder(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .unwrap();
        messages(&f.service, &folder.id)
            .await
            .iter()
            .filter(|m| m.subject.starts_with("Old invoice") && !m.flags.flagged)
            .count()
            == 2
    })
    .await;
    let Response::RuleRuns { runs } = request(
        &f.service,
        Request::ListRuleRuns {
            rule_id: None,
            limit: 10,
        },
    )
    .await
    else {
        panic!()
    };
    assert_eq!(runs[0].state, RuleRunState::Undone);
    assert!(!runs[0].undoable);
    f.service.shutdown().await;
}

/// Records `notifications/resources/updated`.
#[derive(Clone)]
struct UpdateRecorder(tokio::sync::mpsc::UnboundedSender<String>);

impl rmcp::ClientHandler for UpdateRecorder {
    async fn on_resource_updated(
        &self,
        params: rmcp::model::ResourceUpdatedNotificationParam,
        _context: rmcp::service::NotificationContext<rmcp::RoleClient>,
    ) {
        drop(self.0.send(params.uri));
    }

    fn get_info(&self) -> rmcp::model::ClientConfig {
        rmcp::model::ClientConfig::default()
    }
}

async fn wait_for_update(rx: &mut tokio::sync::mpsc::UnboundedReceiver<String>, uri: &str) {
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    loop {
        let got = tokio::time::timeout_at(deadline, rx.recv())
            .await
            .unwrap_or_else(|_| panic!("no update of {uri}"))
            .expect("the client is connected");
        if got == uri {
            return;
        }
    }
}

#[tokio::test]
#[expect(
    deprecated,
    reason = "rmcp 3.5 deprecates resource subscriptions (SEP-2577); Nail still serves them"
)]
async fn the_core_feeds_new_mail_and_ui_reports_to_mcp_subscriptions() {
    use rmcp::ServiceExt as _;

    let f = setup().await;
    synced(&f).await;
    let running = f.service.start_mcp_server(0, None).await.unwrap();
    let Response::McpClientCreated { token, .. } = request(
        &f.service,
        Request::CreateMcpClient {
            name: "Watcher".into(),
            grant: nail_api::mcp::McpGrant {
                scopes: vec![
                    nail_api::mcp::McpScope::Read,
                    nail_api::mcp::McpScope::Context,
                ],
                accounts: vec![AccountId::new(MULTI_WORK_ID)],
                ..nail_api::mcp::McpGrant::default()
            },
        },
    )
    .await
    else {
        panic!()
    };
    let (tx, mut updates) = tokio::sync::mpsc::unbounded_channel();
    let transport = rmcp::transport::StreamableHttpClientTransport::with_client(
        nail_mcp::bridge::loopback_http_client().unwrap(),
        rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig::with_uri(
            running.url(),
        )
        .auth_header(token),
    );
    let client = UpdateRecorder(tx).serve(transport).await.unwrap();
    let inbox = folder(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
        .await
        .unwrap();
    let messages_uri = nail_mcp::uri::folder_messages(&inbox.id);
    for uri in [messages_uri.as_str(), "nail://ui/context"] {
        client
            .subscribe(rmcp::model::SubscribeRequestParams::new(uri))
            .await
            .unwrap_or_else(|e| panic!("{uri}: {e}"));
    }

    // New mail synced by the core reaches the folder's subscribers.
    f.control("imap-deliver",
        &json!({"raw": "From: Bob <bob@example.org>\r\nSubject: For the agent\r\nMessage-ID: <agent1@example.org>\r\n\r\nHi.\r\n"}),
    );
    wait_for_update(&mut updates, &messages_uri).await;

    // A UI context report wakes the context subscribers.
    assert!(matches!(
        request(
            &f.service,
            Request::ReportUiContext {
                context: nail_api::UiContext {
                    folder_id: Some(inbox.id.clone()),
                    ..nail_api::UiContext::default()
                },
            },
        )
        .await,
        Response::Done
    ));
    wait_for_update(&mut updates, "nail://ui/context").await;

    drop(client.cancel().await);
    running.shutdown().await;
    f.service.shutdown().await;
}

/// Recipients of sent mail that are in no address book land in the
/// Collected book: contact search (the in-memory PIM index, also behind
/// MCP) finds them at once, and open contact views hear `ContactsChanged`.
#[tokio::test]
async fn sent_mail_fills_the_collected_book_and_contact_search() {
    let f = setup().await;
    synced(&f).await;
    let search = |query: &'static str| {
        let service = f.service.clone();
        async move {
            match request(
                &service,
                Request::SearchContacts {
                    query: query.into(),
                    address_book_ids: None,
                    limit: 10,
                },
            )
            .await
            {
                Response::ContactMatches { matches } => matches,
                other => panic!("unexpected {other:?}"),
            }
        }
    };
    // The index is built before the mail goes out.
    assert_eq!(search("zephyrine").await.len(), 0);
    let mut events = f.service.subscribe();
    let mut draft = blank_draft("Collected recipients");
    draft.to = vec![Address {
        name: Some("Zephyrine Quandt".into()),
        email: "zephyrine@example.net".into(),
    }];
    send_now(&f.service, draft).await;
    sent_with(&f, "Collected recipients").await;
    eventually("the recipient is found", || async {
        search("zephyrine")
            .await
            .iter()
            .any(|m| m.contact.display_name == "Zephyrine Quandt")
    })
    .await;
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    let mut announced = false;
    while !announced && tokio::time::Instant::now() < deadline {
        if let Ok(Ok(Event::ContactsChanged { address_book_ids })) =
            tokio::time::timeout(Duration::from_secs(1), events.recv()).await
        {
            announced = address_book_ids
                .iter()
                .any(|b| b.as_str() == nail_store::pim::COLLECTED_BOOK_ID);
        }
    }
    assert!(announced, "ContactsChanged for the Collected book");
}
