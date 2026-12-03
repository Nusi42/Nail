//! Printing and saving as PDF (M4c, ADR 0094).
//!
//! Printing renders in the UI, with the theme: a **print job**
//! ([`crate::Request::CreatePrintJob`]) records what to print
//! ([`PrintTarget`]) and how ([`PrintOptions`]); the UI's print view
//! (route [`print_view_route`]) reads it back
//! ([`crate::Request::GetPrintJob`]), renders it with the theme's `print.*`
//! parts and, once laid out, reports [`crate::Request::PrintViewReady`].
//!
//! * **Printer**: the UI opens the print view and calls the browser's /
//!   WebView2's print dialog (`window.print()`); this also offers "Save as
//!   PDF" in web mode.
//! * **PDF file** (desktop): [`crate::Request::SavePrintPdf`] — the shell
//!   loads the print view in a hidden window, waits for the ready signal
//!   and writes the PDF with WebView2's `PrintToPdf`
//!   ([`crate::desktop::DesktopHost::print_to_pdf`]).
//!
//! Jobs live in memory for [`PRINT_JOB_TTL_SECS`]. Mail bodies are shown as
//! everywhere else (sanitized, remote content only where allowed).
//!
//! **HTML mail** (R12, ADR 0272): the reader's sandboxed frame cannot be
//! measured or split into pages, so the print view asks the core for a
//! print body ([`crate::Request::GetPrintMessage`] → [`PrintMessage`]): the
//! HTML as the reader shows it, made self-contained by the core — inline
//! (`cid:`) images and the remote resources that may load
//! ([`PrintMessage::html`]) embedded as `data:` URLs, nothing else
//! referenced, no scripts, forms, event handlers, `<base>`, `<meta
//! http-equiv>` or `<link>`. The print view renders it in a shadow root of
//! its own document (same origin, so it is measured, paginates like the
//! rest of the page and prints in the desktop app, `PrintToPdf` and the
//! browser's print in web mode alike); it is laid out once every image
//! decoded. Text-only mail prints the text as before.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::ids::{CalendarId, EventId, MessageId, PrintJobId, ThreadId};

/// How long a print job stays readable (seconds).
pub const PRINT_JOB_TTL_SECS: u64 = 600;

/// Longest agenda printed (days).
pub const MAX_AGENDA_DAYS: u32 = 366;

/// The UI route (hash) of the print view for a job: `#/print/<job id>`.
pub fn print_view_route(job_id: &PrintJobId) -> String {
    format!("#/print/{}", job_id.as_str())
}

labeled_enum! {
    /// How an agenda is laid out (`print-agenda-layout-*`).
    #[derive(Default)]
    pub enum AgendaLayout : "print-agenda-layout" {
        /// One page per day with times.
        Day = "day",
        /// A week per page.
        Week = "week",
        /// A month grid.
        Month = "month",
        /// A list of events by day (the default).
        #[default]
        List = "list",
    }
}

/// What to print.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PrintTarget {
    /// One message.
    Message {
        /// The message.
        message_id: MessageId,
    },
    /// A whole conversation, oldest first.
    Thread {
        /// The thread.
        thread_id: ThreadId,
    },
    /// One event (a series' occurrence when `occurrence` is set).
    Event {
        /// The event.
        event_id: EventId,
        /// The occurrence's original start (`RECURRENCE-ID`, as the event
        /// instance lists it); `null` = the event / series itself.
        #[serde(default)]
        occurrence: Option<String>,
    },
    /// The calendars' events in a date range.
    Agenda {
        /// First day (`YYYY-MM-DD`, local).
        start: String,
        /// Last day, inclusive (`YYYY-MM-DD`).
        end: String,
        /// The calendars; empty = the ones shown.
        #[serde(default)]
        calendar_ids: Vec<CalendarId>,
        /// The layout.
        #[serde(default)]
        layout: AgendaLayout,
    },
}

labeled_enum! {
    /// Why a print target is refused (`print-target-issue-*`).
    pub enum PrintTargetIssue : "print-target-issue" {
        /// A date is not `YYYY-MM-DD`.
        InvalidDate = "invalid-date",
        /// The end is before the start.
        EndBeforeStart = "end-before-start",
        /// More than [`MAX_AGENDA_DAYS`].
        RangeTooLong = "range-too-long",
    }
}

/// Days since 1970-01-01 of a `YYYY-MM-DD` date (proleptic Gregorian).
fn day_number(date: &str) -> Option<i64> {
    let (y, m, d) = nail_util::time::parse_iso_date(date)?;
    Some(nail_util::time::days_from_civil(y, m, d))
}

impl PrintTarget {
    /// Problems (agenda dates; other targets are checked when read).
    pub fn issues(&self) -> Vec<PrintTargetIssue> {
        let Self::Agenda { start, end, .. } = self else {
            return Vec::new();
        };
        match (day_number(start), day_number(end)) {
            (Some(s), Some(e)) if e < s => vec![PrintTargetIssue::EndBeforeStart],
            (Some(s), Some(e)) if e - s + 1 > i64::from(MAX_AGENDA_DAYS) => {
                vec![PrintTargetIssue::RangeTooLong]
            }
            (Some(_), Some(_)) => Vec::new(),
            _ => vec![PrintTargetIssue::InvalidDate],
        }
    }
}

labeled_enum! {
    /// Paper size (`print-page-size-*`).
    #[derive(Default)]
    pub enum PageSize : "print-page-size" {
        /// ISO A4 (the default).
        #[default]
        A4 = "a4",
        /// ISO A5.
        A5 = "a5",
        /// US Letter.
        Letter = "letter",
        /// US Legal.
        Legal = "legal",
    }
}

impl PageSize {
    /// Width and height in millimetres (portrait).
    pub fn millimetres(self) -> (f64, f64) {
        match self {
            Self::A4 => (210.0, 297.0),
            Self::A5 => (148.0, 210.0),
            Self::Letter => (215.9, 279.4),
            Self::Legal => (215.9, 355.6),
        }
    }
}

labeled_enum! {
    /// Page orientation (`print-orientation-*`).
    #[derive(Default)]
    pub enum PageOrientation : "print-orientation" {
        /// Portrait (the default).
        #[default]
        Portrait = "portrait",
        /// Landscape.
        Landscape = "landscape",
    }
}

labeled_enum! {
    /// Which mail headers are printed (`print-headers-*`).
    #[derive(Default)]
    pub enum HeaderDetail : "print-headers" {
        /// From, To, Cc, Date, Subject (the default).
        #[default]
        Basic = "basic",
        /// Every header.
        Full = "full",
    }
}

/// How to print.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent print switches (one checkbox each)"
)]
pub struct PrintOptions {
    /// Paper size.
    pub page_size: PageSize,
    /// Orientation.
    pub orientation: PageOrientation,
    /// Mail headers.
    pub headers: HeaderDetail,
    /// Include quoted text of replies (else collapsed to a note).
    pub quoted_text: bool,
    /// List attachments (names and sizes).
    pub attachment_list: bool,
    /// Load remote images (only where remote content is allowed anyway).
    pub remote_images: bool,
    /// Print background colours and images.
    pub backgrounds: bool,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            page_size: PageSize::A4,
            orientation: PageOrientation::Portrait,
            headers: HeaderDetail::Basic,
            quoted_text: true,
            attachment_list: true,
            remote_images: false,
            backgrounds: false,
        }
    }
}

/// A print job ([`crate::Request::CreatePrintJob`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PrintJob {
    /// The job.
    pub job_id: PrintJobId,
    /// What to print.
    pub target: PrintTarget,
    /// How.
    pub options: PrintOptions,
    /// When it was made (RFC 3339).
    pub created_at: String,
    /// The print view's route ([`print_view_route`]).
    pub view: String,
    /// Whether the print view reported it is laid out.
    #[serde(default)]
    pub ready: bool,
}

/// Most bytes of images and remote resources one [`PrintMessage`] embeds
/// (decoded); what would exceed it is left out and counted in
/// [`PrintMessage::left_out`].
pub const MAX_PRINT_EMBED_BYTES: u64 = 25 * 1024 * 1024;

/// The print body of one message of a job ([`crate::Request::GetPrintMessage`],
/// R12, ADR 0272).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PrintMessage {
    /// The message.
    pub message_id: MessageId,
    /// The HTML body, self-contained: sanitized as for the reader, inline
    /// images and the remote resources that may load embedded as `data:`
    /// URLs, no other reference, nothing active. Remote resources load only
    /// where the reader would load them (the message's or sender's
    /// permission, or the user's choice for this message) **and** the job
    /// asks for them ([`PrintOptions::remote_images`]); the core fetches
    /// them through the remote-content proxy. `null` for text-only mail
    /// (the print view prints [`crate::MessageBody::text`]).
    pub html: Option<String>,
    /// Remote resources and images not embedded (not allowed, not asked
    /// for, unreachable or over [`MAX_PRINT_EMBED_BYTES`]); they print as
    /// the reader shows blocked content.
    pub left_out: u32,
}

/// A written PDF ([`crate::Request::SavePrintPdf`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PdfFile {
    /// Where it was written.
    pub path: String,
    /// Its size.
    pub size_bytes: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    #[test]
    fn labels_match_the_wire() {
        assert_wire_labels!(
            AgendaLayout,
            PrintTargetIssue,
            PageSize,
            PageOrientation,
            HeaderDetail
        );
    }

    #[test]
    fn dates() {
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(day_number("2026-10-02"), Some(20_728));
        assert_eq!(day_number("2024-02-29"), Some(19_782));
        assert_eq!(day_number("2023-02-29"), None);
        assert_eq!(day_number("2026-13-01"), None);
        assert_eq!(day_number("2026-1-01"), None);
    }

    #[test]
    fn agenda_checks() {
        let agenda = |start: &str, end: &str| PrintTarget::Agenda {
            start: start.into(),
            end: end.into(),
            calendar_ids: vec![],
            layout: AgendaLayout::Week,
        };
        assert_eq!(agenda("2026-10-01", "2026-10-07").issues().len(), 0);
        assert_eq!(agenda("2026-01-01", "2026-12-31").issues().len(), 0);
        assert_eq!(
            agenda("2026-10-07", "2026-10-01").issues(),
            vec![PrintTargetIssue::EndBeforeStart]
        );
        assert_eq!(
            agenda("2025-01-01", "2026-12-31").issues(),
            vec![PrintTargetIssue::RangeTooLong]
        );
        assert_eq!(
            agenda("tomorrow", "2026-12-31").issues(),
            vec![PrintTargetIssue::InvalidDate]
        );
        let message = PrintTarget::Message {
            message_id: "m1".into(),
        };
        assert_eq!(message.issues().len(), 0);
    }

    #[test]
    fn print_messages_name_what_they_left_out() {
        let message = PrintMessage {
            message_id: "m1".into(),
            html: Some("<p>Hi <img src=\"data:image/png;base64,AA==\"></p>".into()),
            left_out: 2,
        };
        let value = serde_json::to_value(&message).unwrap();
        assert_eq!(value["left_out"], json!(2));
        assert_eq!(
            serde_json::from_value::<PrintMessage>(value).unwrap(),
            message
        );
        assert_eq!(MAX_PRINT_EMBED_BYTES, 26_214_400);
    }

    #[test]
    fn wire_shapes() {
        assert_eq!(
            serde_json::to_value(PrintTarget::Event {
                event_id: "e1".into(),
                occurrence: None
            })
            .unwrap(),
            json!({"type": "event", "event_id": "e1", "occurrence": null})
        );
        let options: PrintOptions = serde_json::from_value(json!({"page_size": "letter"})).unwrap();
        assert_eq!(options.page_size, PageSize::Letter);
        assert!(options.quoted_text);
        assert_eq!(print_view_route(&"p1".into()), "#/print/p1");
        assert_eq!(PageSize::A4.millimetres(), (210.0, 297.0));
    }
}
