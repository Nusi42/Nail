//! R12 printing and forwarding (ADR 0272) against the `demo-multi` mock
//! servers: the self-contained print body of HTML mail (`GetPrintMessage`:
//! inline images embedded, remote images only where the reader loads them
//! and the job asks for them, fetched through the proxy; nothing else
//! referenced) and forwards of HTML mail with inline images (the images
//! keep their `Content-ID`, so the composer can preview them and the sent
//! forward carries them as inline parts).

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
use common::{Multi, eventually, find, ok, request, send_now, subjects};

use nail_api::accounts::ComposerMode;
use nail_api::print::{PrintMessage, PrintOptions, PrintTarget};
use nail_api::remote_content::{PROXY_URL_SCHEME, RemoteContentScope};
use nail_api::{
    Address, DraftContext, DraftContextMode, ErrorCode, FolderRole, MessageId, MessageSummary,
    PrintJobId, Request, Response,
};
use nail_core::demo::MULTI_WORK_ID;
use nail_core::testing::error_of;
use pretty_assertions::assert_eq;
use serde_json::json;

/// The inline image: a 1×1 GIF (the reader embeds only real images).
const BENCH_GIF_BASE64: &str = "R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";

/// Delivers an HTML mail with an inline (`cid:`) image and two remote
/// images (the mock image host's logo, a private host's pixel) and waits
/// for it.
async fn deliver_designed_mail(f: &Multi, subject: &str) -> MessageSummary {
    let hosts = f.control("remote-content", &json!({}));
    let images = hosts["images"].as_str().unwrap();
    let private = hosts["private"].as_str().unwrap();
    let raw = [
        "From: Shop <news@shop.example>".to_owned(),
        "To: ada@work.example".to_owned(),
        format!("Subject: {subject}"),
        format!("Message-ID: <{}@shop.example>", subject.replace(' ', "-")),
        "Date: Mon, 05 Oct 2026 09:00:00 +0000".to_owned(),
        "MIME-Version: 1.0".to_owned(),
        "Content-Type: multipart/related; boundary=\"rel\"".to_owned(),
        String::new(),
        "--rel".to_owned(),
        "Content-Type: text/html; charset=utf-8".to_owned(),
        String::new(),
        format!(
            "<p>Our bench <img alt=\"Bench\" src=\"cid:bench@shop.example\"></p>\
             <p><img alt=\"Logo\" src=\"{images}/logo.png\"><img alt=\"Inside\" src=\"{private}/pixel.png\"></p>\
             <p onclick=\"steal()\">Thanks<script>steal()</script></p>"
        ),
        "--rel".to_owned(),
        "Content-Type: image/gif".to_owned(),
        "Content-ID: <bench@shop.example>".to_owned(),
        "Content-Disposition: inline; filename=\"bench.gif\"".to_owned(),
        "Content-Transfer-Encoding: base64".to_owned(),
        String::new(),
        BENCH_GIF_BASE64.to_owned(),
        "--rel--".to_owned(),
        String::new(),
    ]
    .join("\r\n");
    f.control("imap-deliver", &json!({ "raw": raw }));
    eventually("the designed mail arrived", || async {
        subjects(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .iter()
            .any(|s| s == subject)
    })
    .await;
    find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, subject).await
}

async fn print_job(f: &Multi, target: PrintTarget, remote_images: bool) -> PrintJobId {
    let Response::PrintJob { job } = ok(
        &f.service,
        Request::CreatePrintJob {
            target,
            options: PrintOptions {
                remote_images,
                ..PrintOptions::default()
            },
        },
    )
    .await
    else {
        panic!()
    };
    job.job_id
}

async fn print_message(f: &Multi, job_id: &PrintJobId, message_id: &MessageId) -> PrintMessage {
    let Response::PrintMessage { message } = ok(
        &f.service,
        Request::GetPrintMessage {
            job_id: job_id.clone(),
            message_id: message_id.clone(),
        },
    )
    .await
    else {
        panic!()
    };
    message
}

/// What every print body must be: self-contained and inert.
fn assert_self_contained(html: &str) {
    for forbidden in [
        PROXY_URL_SCHEME,
        "cid:",
        "http://",
        "https://",
        "<script",
        "onclick",
        "<link",
        "<base",
        "<meta",
        "<form",
        "<iframe",
    ] {
        assert!(!html.contains(forbidden), "{forbidden} in {html}");
    }
}

/// What a print body embedded: inline GIF images, remote PNG images and how many
/// references it left out. Every print body is self-contained.
struct Printed {
    inline: usize,
    remote: usize,
    left_out: u32,
}

async fn printed(f: &Multi, job: &PrintJobId, message: &MessageSummary) -> Printed {
    let printed = print_message(f, job, &message.id).await;
    let html = printed.html.unwrap();
    assert_self_contained(&html);
    assert!(html.contains("Our bench"), "{html}");
    Printed {
        inline: html.matches("data:image/gif;base64,").count(),
        remote: html.matches("data:image/png;base64,").count(),
        left_out: printed.left_out,
    }
}

/// Whether the mock image host was asked for its logo.
fn logo_requested(f: &Multi) -> bool {
    f.control("remote-content", &json!({}))["requests"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r == "/logo.png")
}

#[tokio::test]
async fn html_mail_prints_with_inline_and_allowed_remote_images_embedded() {
    let f = Multi::start().await;
    let message = deliver_designed_mail(&f, "Bench in print").await;
    let target = PrintTarget::Message {
        message_id: message.id.clone(),
    };

    // Remote content blocked: the inline image is embedded, both remote
    // images are left out (as the reader shows them).
    let job = print_job(&f, target.clone(), true).await;
    let blocked = printed(&f, &job, &message).await;
    assert_eq!(
        (blocked.inline, blocked.remote, blocked.left_out),
        (1, 0, 2)
    );
    assert!(!logo_requested(&f));

    // Allowed for the sender: the logo arrives through the proxy and is
    // embedded; the private host stays refused.
    let Response::RemoteContentAllowed { entry } = ok(
        &f.service,
        Request::AllowRemoteContent {
            message_id: message.id.clone(),
            scope: RemoteContentScope::Sender,
        },
    )
    .await
    else {
        panic!("the sender is not allowed")
    };
    assert_eq!(entry.scope, RemoteContentScope::Sender);
    let allowed = printed(&f, &job, &message).await;
    assert_eq!(
        (allowed.inline, allowed.remote, allowed.left_out),
        (1, 1, 1)
    );
    assert!(logo_requested(&f));

    // A job without "Load remote images" embeds no remote image at all.
    let without = print_job(&f, target, false).await;
    let plain = printed(&f, &without, &message).await;
    assert_eq!((plain.inline, plain.remote, plain.left_out), (1, 0, 2));
    f.service.shutdown().await;
}

#[tokio::test]
async fn print_bodies_belong_to_their_job() {
    let f = Multi::start().await;
    let designed = deliver_designed_mail(&f, "Bench for the thread").await;
    let welcome = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Inbox,
        "Welcome to Nail",
    )
    .await;

    // Text-only mail has no print body: the view prints its text.
    let job = print_job(
        &f,
        PrintTarget::Message {
            message_id: welcome.id.clone(),
        },
        false,
    )
    .await;
    let printed = print_message(&f, &job, &welcome.id).await;
    assert_eq!(printed.html, None);
    assert_eq!(printed.left_out, 0);

    // Another message is not part of this job.
    let (code, id) = error_of(
        request(
            &f.service,
            Request::GetPrintMessage {
                job_id: job.clone(),
                message_id: designed.id.clone(),
            },
        )
        .await,
    );
    assert_eq!(code, ErrorCode::NotFound);
    assert_eq!(id.as_deref(), Some("print-message-not-in-job"));

    // A thread's job prints each of its messages.
    let thread_id = designed.thread_id.clone().unwrap();
    let job = print_job(&f, PrintTarget::Thread { thread_id }, false).await;
    assert!(
        print_message(&f, &job, &designed.id)
            .await
            .html
            .is_some_and(|h| h.contains("Our bench"))
    );
    let (code, id) = error_of(
        request(
            &f.service,
            Request::GetPrintMessage {
                job_id: job,
                message_id: welcome.id.clone(),
            },
        )
        .await,
    );
    assert_eq!(code, ErrorCode::NotFound);
    assert_eq!(id.as_deref(), Some("print-message-not-in-job"));

    // An agenda prints no messages; an unknown job has expired.
    let agenda = print_job(
        &f,
        PrintTarget::Agenda {
            start: "2026-10-01".into(),
            end: "2026-10-07".into(),
            calendar_ids: vec![],
            layout: nail_api::print::AgendaLayout::List,
        },
        false,
    )
    .await;
    let (code, _) = error_of(
        request(
            &f.service,
            Request::GetPrintMessage {
                job_id: agenda,
                message_id: welcome.id.clone(),
            },
        )
        .await,
    );
    assert_eq!(code, ErrorCode::NotFound);
    let (code, id) = error_of(
        request(
            &f.service,
            Request::GetPrintMessage {
                job_id: "print-gone".into(),
                message_id: welcome.id.clone(),
            },
        )
        .await,
    );
    assert_eq!(code, ErrorCode::NotFound);
    assert_eq!(id.as_deref(), Some("print-job-expired"));
    f.service.shutdown().await;
}

/// R12 check (backlog "Forwarding HTML with inline images"): a forward of
/// HTML mail keeps the inline images' `Content-ID`s, so its HTML's `cid:`
/// references resolve (composer preview) and the sent forward carries the
/// images as inline parts of a `multipart/related` body.
#[tokio::test]
async fn forwards_of_html_mail_carry_their_inline_images() {
    let f = Multi::start().await;
    let original = deliver_designed_mail(&f, "Bench to forward").await;
    let Response::Draft { draft } = ok(
        &f.service,
        Request::NewDraft {
            identity_id: None,
            account_id: Some(MULTI_WORK_ID.into()),
            mode: Some(ComposerMode::Html),
            context: Some(DraftContext {
                mode: DraftContextMode::Forward,
                message_id: original.id.clone(),
            }),
        },
    )
    .await
    else {
        panic!()
    };
    let html = draft.html.clone().unwrap();
    assert!(html.contains("cid:bench@shop.example"), "{html}");
    let inline: Vec<_> = draft
        .attachments
        .iter()
        .map(|a| (a.filename.as_str(), a.content_id.as_deref()))
        .collect();
    assert_eq!(inline, [("bench.gif", Some("bench@shop.example"))]);

    let mut draft = *draft;
    draft.to = vec![Address {
        name: None,
        email: "bob@example.org".into(),
    }];
    send_now(&f.service, draft).await;
    let wanted = "Subject: Fwd: Bench to forward";
    eventually("the SMTP server received the forward", || async {
        f.smtp_data().iter().any(|d| d.contains(wanted))
    })
    .await;
    let sent = f
        .smtp_data()
        .into_iter()
        .find(|d| d.contains(wanted))
        .unwrap();
    assert!(sent.contains("multipart/related"), "{sent}");
    assert!(sent.contains("Content-ID: <bench@shop.example>"), "{sent}");
    // The HTML part is quoted-printable: undo its soft line breaks.
    let unfolded = sent.replace("=\r\n", "").replace("=\n", "");
    assert!(
        unfolded.contains("src=3D\"cid:bench@shop.example\""),
        "{sent}"
    );
    f.service.shutdown().await;
}
