//! iMIP mail for the invitation tests: invitations, updates and
//! cancellations from Grace, delivered to the work inbox of `demo-multi`.

use nail_api::{FolderRole, MessageSummary};
use nail_core::demo::{MULTI_WORK_EMAIL, MULTI_WORK_ID};
use serde_json::json;

use super::{Multi, messages_in, until_some};

/// Delivers a mail to the work inbox and waits until Nail has it.
pub(crate) async fn deliver(f: &Multi, raw: &str, subject: &str) -> MessageSummary {
    f.demo
        .control("imap-deliver", &json!({ "raw": raw }))
        .unwrap();
    until_some(&format!("{subject:?} arrives"), || async {
        messages_in(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .into_iter()
            .find(|m| m.subject == subject)
    })
    .await
}

/// The parts of an iMIP mail ([`imip`]).
pub(crate) struct Imip<'a> {
    pub(crate) from: &'a str,
    pub(crate) to: &'a str,
    pub(crate) subject: &'a str,
    pub(crate) message_id: &'a str,
    pub(crate) method: &'a str,
    pub(crate) uid: &'a str,
    pub(crate) sequence: u32,
    pub(crate) stamp: &'a str,
    pub(crate) body: &'a str,
}

/// An iMIP mail.
pub(crate) fn imip(mail: &Imip<'_>) -> String {
    let Imip {
        from,
        to,
        subject,
        message_id,
        method,
        uid,
        sequence,
        stamp,
        body,
    } = mail;
    format!(
        "From: {from}\r\nTo: {to}\r\nSubject: {subject}\r\nDate: Thu, 01 Oct 2026 08:00:00 +0000\r\n\
         Message-ID: <{message_id}>\r\nMIME-Version: 1.0\r\n\
         Content-Type: text/calendar; method={method}; charset=utf-8\r\n\r\n\
         BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\nMETHOD:{method}\r\nBEGIN:VEVENT\r\n\
         UID:{uid}\r\nDTSTAMP:{stamp}\r\nSEQUENCE:{sequence}\r\n{body}END:VEVENT\r\nEND:VCALENDAR\r\n"
    )
}

/// The organizer of [`invitation`].
pub(crate) const GRACE: &str = "Grace Hopper <grace@example.org>";

/// Grace's invitation `uid` (revision `sequence`) to the work identity: an
/// hour from `start` (`YYYYMMDDT09…Z`) in Room 1.
pub(crate) fn invitation(
    uid: &str,
    sequence: u32,
    title: &str,
    start: &str,
    stamp: &str,
) -> String {
    imip(&Imip {
        from: GRACE,
        to: MULTI_WORK_EMAIL,
        subject: title,
        message_id: &format!("{uid}-{sequence}"),
        method: "REQUEST",
        uid,
        sequence,
        stamp,
        body: &format!(
            "DTSTART:{start}\r\nDTEND:{}\r\nSUMMARY:{title}\r\nLOCATION:Room 1\r\n\
             ORGANIZER;CN=Grace Hopper:mailto:grace@example.org\r\n\
             ATTENDEE;CN=Ada;PARTSTAT=NEEDS-ACTION;RSVP=TRUE:mailto:{MULTI_WORK_EMAIL}\r\n\
             ATTENDEE;CN=Grace Hopper;PARTSTAT=ACCEPTED:mailto:grace@example.org\r\n",
            start.replace("T09", "T10")
        ),
    })
}
