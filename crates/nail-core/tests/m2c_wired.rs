//! M2c integration (ADR 0048) against the `demo-multi` mock servers:
//! Sieve uploads and rule placement, vacation, junk training and
//! classification, the junk filter run on demand (R10), snooze with the adjustable clock, new-mail
//! notifications and quiet hours, headers-only sync with on-demand bodies,
//! and the server-side search fallback.

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
use common::{
    Multi, TIMEOUT, archive_and_flag, eventually, folder, folders, messages, recv_event, save_rule,
    update_account,
};
use nail_api::Folder;

use std::time::Duration;

use nail_api::rules::{Rule, RuleTrigger};
use nail_api::sieve::{RulePlacement, SieveState, StaleRuleChange, VacationSettings};
use nail_api::triage::{
    JUNK_RUN_NOT_READY, JunkSettings, JunkSource, NotificationKind, NotificationSettings,
    QuietHours,
};
use nail_api::{
    AccountId, ErrorCode, Event, FolderId, FolderRole, MessageId, MessageSummary, MessageTarget,
    Request, Response, RuleId, SearchQuery,
};
use nail_core::Service;
use nail_core::demo::{MULTI_HEADERS_ONLY_FOLDER, MULTI_WORK_ID, start_demo_multi};
use nail_core::testing::error_of;
use nail_store::SieveHistory;
use serde_json::json;
use tokio::sync::broadcast;

type Fixture = Multi;

async fn setup() -> Fixture {
    Multi::start().await
}

async fn in_folder(service: &Service, role: FolderRole, subject: &str) -> Option<MessageSummary> {
    let folder = folder(service, MULTI_WORK_ID, role).await?;
    messages(service, &folder.id)
        .await
        .into_iter()
        .find(|m| m.subject.contains(subject))
}

async fn synced(f: &Fixture) {
    eventually("the work account synced", || async {
        match folder(&f.service, MULTI_WORK_ID, FolderRole::Inbox).await {
            Some(inbox) => messages(&f.service, &inbox.id).await.len() >= 15,
            None => false,
        }
    })
    .await;
}

/// Whether the mock IMAP server has a message with `subject` in Junk.
fn in_server_junk(f: &Fixture, subject: &str) -> bool {
    let junk = f
        .demo
        .control("imap-messages", &json!({ "mailbox": "Junk" }))
        .unwrap();
    junk.as_array()
        .unwrap()
        .iter()
        .any(|m| m["subject"] == subject)
}

/// Delivers a message now.
fn deliver(f: &Fixture, subject: &str, body: &str) {
    deliver_at(f, subject, body, chrono::Utc::now());
}

/// Delivers a message as if at `at` (the mock server takes its delivery
/// time from the `Date` header).
fn deliver_at(f: &Fixture, subject: &str, body: &str, at: chrono::DateTime<chrono::Utc>) {
    let raw = format!(
        "From: Someone <someone@example.net>\r\nTo: ada@work.example\r\nSubject: {subject}\r\n\
         Date: {}\r\nMessage-ID: <{}@example.net>\r\n\r\n{body}\r\n",
        at.to_rfc2822(),
        subject.replace(' ', "-")
    );
    f.demo
        .control("imap-deliver", &json!({ "raw": raw }))
        .unwrap();
}

async fn sieve_status(service: &Service) -> nail_api::sieve::SieveAccountStatus {
    match service
        .handle(Request::GetSieveStatus {
            account_id: Some(MULTI_WORK_ID.into()),
        })
        .await
    {
        Response::SieveStatus { mut accounts } => accounts.remove(0),
        other => panic!("unexpected {other:?}"),
    }
}

fn subject_rule(name: &str, subject: &str) -> Rule {
    common::subject_rule(
        name,
        vec![RuleTrigger::Arrival, RuleTrigger::Manual],
        subject,
        archive_and_flag(),
    )
}

async fn next_notification(
    events: &mut broadcast::Receiver<Event>,
    within: Duration,
) -> Option<nail_api::triage::MailNotification> {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(left, recv_event(events)).await {
            Ok(Event::NotificationRequested { notification }) => return Some(notification),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

/// Turns the demo account's ManageSieve on or off (demo-multi starts with
/// it off: the mock server stores scripts but does not run them).
async fn set_sieve(service: &Service, enabled: bool) {
    update_account(service, MULTI_WORK_ID, |work| {
        work.sieve.as_mut().unwrap().enabled = Some(enabled);
    })
    .await;
}

/// Saves the rule "Invoices" and waits until it runs on the server.
async fn invoices_on_the_server(f: &Fixture) -> Rule {
    let rule = save_rule(&f.service, subject_rule("Invoices", "old invoice")).await;
    eventually("the rule runs on the server", || async {
        let status = sieve_status(&f.service).await;
        status.state == SieveState::InSync
            && status
                .rules
                .iter()
                .any(|r| r.rule_id == rule.id && r.placement == RulePlacement::Server)
    })
    .await;
    rule
}

/// The work account's inbox.
async fn work_inbox(f: &Fixture) -> Folder {
    folder(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
        .await
        .unwrap()
}

#[tokio::test]
async fn rules_and_vacation_run_on_the_sieve_server() {
    let f = setup().await;
    synced(&f).await;
    assert_eq!(sieve_status(&f.service).await.state, SieveState::Disabled);
    set_sieve(&f.service, true).await;
    eventually("Nail's script is active on the server", || async {
        f.demo.sieve.active().as_deref() == Some("nail")
    })
    .await;
    eventually("in sync", || async {
        sieve_status(&f.service).await.state == SieveState::InSync
    })
    .await;

    let rule = invoices_on_the_server(&f).await;
    let script = f.demo.sieve.script("nail").unwrap();
    assert!(script.contains("old invoice"), "{script}");
    assert!(script.contains("fileinto"), "{script}");

    // The mock server does not run scripts: the message stays in the Inbox
    // because the client leaves server rules alone.
    deliver(&f, "An old invoice", "Please pay.");
    eventually("the message arrived", || async {
        in_folder(&f.service, FolderRole::Inbox, "An old invoice")
            .await
            .is_some()
    })
    .await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let arrived = in_folder(&f.service, FolderRole::Inbox, "An old invoice")
        .await
        .expect("still in the Inbox");
    assert!(!arrived.flags.flagged, "the client did not run the rule");

    // Vacation reply.
    let away = VacationSettings {
        enabled: true,
        subject: "Away".into(),
        body: "I am away until Monday.".into(),
        ..VacationSettings::default()
    };
    assert!(matches!(
        f.service
            .handle(Request::UpdateVacation {
                account_id: MULTI_WORK_ID.into(),
                settings: away,
            })
            .await,
        Response::Vacation { .. }
    ));
    eventually("the vacation reply is uploaded", || async {
        f.demo
            .sieve
            .script("nail")
            .is_some_and(|s| s.contains("vacation"))
            && sieve_status(&f.service).await.vacation_active
    })
    .await;
    let Response::SieveScript { script, rules, .. } = f
        .service
        .handle(Request::PreviewSieveScript {
            account_id: MULTI_WORK_ID.into(),
        })
        .await
    else {
        panic!("no preview")
    };
    assert!(script.contains("I am away until Monday."), "{script}");
    assert!(rules.iter().any(|r| r.rule_id == rule.id));

    // A forced upload answers `uploading` and ends in sync.
    let uploads = f.demo.sieve.uploads().len();
    let Response::SieveStatus { accounts } = f
        .service
        .handle(Request::SyncSieve {
            account_id: MULTI_WORK_ID.into(),
        })
        .await
    else {
        panic!("no status")
    };
    assert_eq!(accounts[0].state, SieveState::Uploading);
    eventually("uploaded again", || async {
        let state = sieve_status(&f.service).await.state;
        assert!(
            matches!(state, SieveState::Uploading | SieveState::InSync),
            "{state:?} between the upload and its record"
        );
        f.demo.sieve.uploads().len() > uploads && state == SieveState::InSync
    })
    .await;

    // Switching ManageSieve off removes Nail's script.
    set_sieve(&f.service, false).await;
    eventually("the script is removed", || async {
        f.demo.sieve.script("nail").is_none()
    })
    .await;
    assert_eq!(sieve_status(&f.service).await.state, SieveState::Disabled);
    eventually("the removal is recorded", || async {
        sieve_status(&f.service)
            .await
            .rules
            .iter()
            .all(|r| r.placement != RulePlacement::Server)
    })
    .await;
    f.service.shutdown().await;
}

/// R8: the status digest of the last upload is kept in the store, so
/// after a restart the account shows `in-sync` with the server's rules at
/// once (before any upload of the new run).
#[tokio::test]
async fn the_sieve_status_survives_a_restart() {
    let f = setup().await;
    synced(&f).await;
    set_sieve(&f.service, true).await;
    let rule = invoices_on_the_server(&f).await;
    f.service.shutdown().await;

    let mut options = f.options();
    options.start_engines = false;
    let service = Service::open(options).unwrap();
    let status = sieve_status(&service).await;
    assert_eq!(status.state, SieveState::InSync);
    assert!(
        status
            .rules
            .iter()
            .any(|r| r.rule_id == rule.id && r.placement == RulePlacement::Server),
        "{status:?}"
    );
    service.shutdown().await;

    // A rule changed while Nail was not running: pending again.
    let mut options = f.options();
    options.start_engines = false;
    let service = Service::open(options).unwrap();
    save_rule(&service, subject_rule("Receipts", "receipt")).await;
    assert_eq!(sieve_status(&service).await.state, SieveState::Pending);
    service.shutdown().await;
}

async fn set_vacation(service: &Service, body: Option<&str>) {
    let settings = VacationSettings {
        enabled: body.is_some(),
        subject: "Away".into(),
        body: body.unwrap_or("Back soon.").into(),
        ..VacationSettings::default()
    };
    assert!(matches!(
        service
            .handle(Request::UpdateVacation {
                account_id: MULTI_WORK_ID.into(),
                settings,
            })
            .await,
        Response::Vacation { .. }
    ));
}

async fn in_state(service: &Service, state: SieveState) {
    eventually(&format!("the script is {state:?}"), || async {
        sieve_status(service).await.state == state
    })
    .await;
}

/// The mock server refuses every upload until the vacation reply set here
/// is switched off (`set_vacation(…, None)`); its script stays active.
async fn refuse_uploads(f: &Fixture) {
    f.demo
        .sieve
        .reject_scripts_containing("Gone fishing", "vacation replies are disabled");
    set_vacation(&f.service, Some("Gone fishing.")).await;
    in_state(&f.service, SieveState::Failed).await;
}

/// The rules the status names as running in their old form.
async fn stale_rules(service: &Service) -> Vec<(String, StaleRuleChange)> {
    sieve_status(service)
        .await
        .stale_rules
        .into_iter()
        .map(|s| (s.name, s.change))
        .collect()
}

/// Where the rule `id` runs by the status (`None`: not listed).
async fn placement(service: &Service, id: &RuleId) -> Option<RulePlacement> {
    let status = sieve_status(service).await;
    status
        .rules
        .iter()
        .find(|r| r.rule_id == *id)
        .map(|r| r.placement)
}

/// Delivers a message per subject in `server` and then one that only the
/// rule "Fresh" matches, which Nail runs: once that one is archived, the
/// arrival rules are through with the others, and none acted on them.
async fn only_fresh_acts(f: &Fixture, service: &Service, server: &[&str], fresh: &str) {
    for subject in server {
        deliver(f, subject, "Left to the server.");
    }
    deliver(f, fresh, "For Nail.");
    eventually("Nail ran its own rule", || async {
        in_folder(service, FolderRole::Archive, fresh)
            .await
            .is_some_and(|m| m.flags.flagged)
    })
    .await;
    for subject in server {
        let message = in_folder(service, FolderRole::Inbox, subject)
            .await
            .unwrap_or_else(|| panic!("{subject} is not in the Inbox: Nail acted on it too"));
        assert!(!message.flags.flagged, "{subject}");
    }
}

/// ADR 0285: while uploads fail the status names the rules the server still
/// runs in their old form (not a new or moved one), also after a restart;
/// Nail runs neither form of them, and a successful upload ends it.
#[tokio::test]
async fn changed_rules_are_named_and_left_to_the_server_until_an_upload_succeeds() {
    let f = setup().await;
    synced(&f).await;
    set_sieve(&f.service, true).await;
    let mut edited = invoices_on_the_server(&f).await;
    let mut switched_off = save_rule(&f.service, subject_rule("Notices", "old notice")).await;
    let deleted = save_rule(&f.service, subject_rule("Tickets", "old ticket")).await;
    let kept = save_rule(&f.service, subject_rule("Letters", "old letter")).await;
    eventually("all rules run on the server", || async {
        f.demo
            .sieve
            .script("nail")
            .is_some_and(|s| s.contains("old letter"))
            && sieve_status(&f.service).await.state == SieveState::InSync
    })
    .await;
    assert_eq!(stale_rules(&f.service).await, []);

    // A failed upload alone makes no rule old: all still run there.
    refuse_uploads(&f).await;
    assert_eq!(stale_rules(&f.service).await, []);
    for rule in [&edited, &switched_off, &deleted, &kept] {
        assert_eq!(
            placement(&f.service, &rule.id).await,
            Some(RulePlacement::Server),
            "{}",
            rule.name
        );
    }

    // Edit, switch off, delete, add and reorder.
    edited.conditions = subject_rule("", "new invoice").conditions;
    let edited = save_rule(&f.service, edited).await;
    switched_off.enabled = false;
    let switched_off = save_rule(&f.service, switched_off).await;
    common::ok(
        &f.service,
        Request::DeleteRule {
            rule_id: deleted.id.clone(),
        },
    )
    .await;
    let fresh = save_rule(&f.service, subject_rule("Fresh", "fresh")).await;
    common::ok(
        &f.service,
        Request::ReorderRules {
            rule_ids: [&fresh, &kept, &switched_off, &edited]
                .map(|r| r.id.clone())
                .to_vec(),
        },
    )
    .await;
    let old_forms = [
        ("Invoices".to_owned(), StaleRuleChange::Edited),
        ("Notices".to_owned(), StaleRuleChange::Disabled),
        ("Tickets".to_owned(), StaleRuleChange::Deleted),
    ];
    assert_eq!(stale_rules(&f.service).await, old_forms);
    in_state(&f.service, SieveState::Failed).await;
    assert_eq!(stale_rules(&f.service).await, old_forms);
    for (rule, expected) in [
        (&edited, RulePlacement::Server),
        (&kept, RulePlacement::Server),
        (&fresh, RulePlacement::Client),
    ] {
        assert_eq!(
            placement(&f.service, &rule.id).await,
            Some(expected),
            "{}",
            rule.name
        );
    }
    only_fresh_acts(
        &f,
        &f.service,
        &["An old invoice", "A new invoice", "An old letter"],
        "A fresh start",
    )
    .await;

    // The same after a restart, while uploads go on failing.
    f.service.shutdown().await;
    let service = Service::open(f.options()).unwrap();
    assert_eq!(stale_rules(&service).await, old_forms);
    in_state(&service, SieveState::Failed).await;
    assert_eq!(stale_rules(&service).await, old_forms);
    only_fresh_acts(
        &f,
        &service,
        &["Another new invoice", "One more old invoice"],
        "Another fresh start",
    )
    .await;

    // The next successful upload brings the new forms.
    set_vacation(&service, None).await;
    in_state(&service, SieveState::InSync).await;
    assert_eq!(stale_rules(&service).await, []);
    let script = f.demo.sieve.script("nail").unwrap();
    for (text, there) in [
        ("new invoice", true),
        ("old letter", true),
        ("fresh", true),
        ("old invoice", false),
        ("old notice", false),
        ("old ticket", false),
    ] {
        assert_eq!(script.contains(text), there, "{text}: {script}");
    }
    assert_eq!(
        placement(&service, &fresh.id).await,
        Some(RulePlacement::Server)
    );
    service.shutdown().await;
}

/// A rule moved to the server handles what is delivered from then on: mail
/// the server took before that, fetched only now, is Nail's (ADR 0285).
#[tokio::test]
async fn mail_delivered_before_the_script_is_handled_by_nail() {
    let f = setup().await;
    synced(&f).await;
    set_sieve(&f.service, true).await;
    invoices_on_the_server(&f).await;

    let before = chrono::Utc::now() - chrono::Duration::hours(1);
    deliver(&f, "An old invoice of today", "Please pay.");
    deliver_at(&f, "An old invoice from before", "Please pay.", before);
    eventually("Nail ran the rule on the earlier one", || async {
        in_folder(&f.service, FolderRole::Archive, "from before")
            .await
            .is_some_and(|m| m.flags.flagged)
    })
    .await;
    let today = in_folder(&f.service, FolderRole::Inbox, "of today")
        .await
        .expect("left to the server's script");
    assert!(!today.flags.flagged);
    f.service.shutdown().await;
}

/// Waits until an upload failed and `settled` holds for the recorded
/// scripts, then until an upload succeeded.
async fn failed_then_uploaded(f: &Fixture, settled: impl Fn(&SieveHistory) -> bool) {
    let account = AccountId::new(MULTI_WORK_ID);
    let history = || f.service.store().sieve_record(&account).unwrap().history;
    eventually("the failed upload is recorded", || async {
        sieve_status(&f.service).await.state == SieveState::Failed && settled(&history())
    })
    .await;
    in_state(&f.service, SieveState::InSync).await;
    assert_eq!(history().unconfirmed(), None, "settled by the upload");
}

/// ADR 0285: after an upload whose answer was lost its new rule may run on
/// the server, so Nail does not run it; after a refused one Nail does. The
/// rules of the script from before count in both cases.
#[tokio::test]
async fn a_lost_answer_keeps_the_upload_recorded_and_a_refusal_does_not() {
    let f = setup().await;
    synced(&f).await;
    set_sieve(&f.service, true).await;
    let invoices = invoices_on_the_server(&f).await;

    for _ in 0..3 {
        f.demo.sieve.disconnect_on("PUTSCRIPT");
    }
    let receipts = save_rule(&f.service, subject_rule("Receipts", "receipt")).await;
    failed_then_uploaded(&f, |h| {
        h.unconfirmed().is_some()
            && h.ran_at(&(&invoices).into(), None)
            && h.ran_at(&(&receipts).into(), None)
    })
    .await;

    f.demo.sieve.fail("PUTSCRIPT", "try again later", 3);
    let tickets = save_rule(&f.service, subject_rule("Tickets", "ticket")).await;
    failed_then_uploaded(&f, |h| {
        h.unconfirmed().is_none()
            && h.ran_at(&(&receipts).into(), None)
            && !h.ran_at(&(&tickets).into(), None)
    })
    .await;
    f.service.shutdown().await;
}

/// A first upload stored the script, but its answer was lost: switching
/// ManageSieve off and deleting the account still remove it, and Nail runs
/// the rule again.
#[tokio::test]
async fn a_first_upload_without_an_answer_is_removed_too() {
    for delete in [false, true] {
        let f = setup().await;
        synced(&f).await;
        let account = AccountId::new(MULTI_WORK_ID);
        let rule = save_rule(&f.service, subject_rule("Invoices", "old invoice")).await;
        for _ in 0..100 {
            f.demo.sieve.disconnect_on("PUTSCRIPT");
        }
        set_sieve(&f.service, true).await;
        in_state(&f.service, SieveState::Failed).await;
        eventually("the upload may have arrived", || async {
            let record = f.service.store().sieve_record(&account).unwrap();
            record.script_hash.is_none() && !record.places().is_empty()
        })
        .await;
        let Response::SieveScript { script, .. } = f
            .service
            .handle(Request::PreviewSieveScript {
                account_id: account.clone(),
            })
            .await
        else {
            panic!("no script");
        };
        f.demo.sieve.set_script("nail", &script, true);
        if delete {
            common::ok(
                &f.service,
                Request::RemoveAccount {
                    account_id: account.clone(),
                },
            )
            .await;
        } else {
            set_sieve(&f.service, false).await;
        }
        eventually("the script left the server", || async {
            f.demo.sieve.script("nail").is_none()
        })
        .await;
        if !delete {
            eventually("no rule runs there any more", || async {
                let record = f.service.store().sieve_record(&account).unwrap();
                record.places().is_empty() && record.history.unconfirmed().is_none()
            })
            .await;
            let history = f.service.store().sieve_record(&account).unwrap().history;
            assert_eq!(history.active(), []);
            assert!(!history.ran_at(&(&rule).into(), Some(i64::MAX)));
        }
        f.service.shutdown().await;
    }
}

/// Review fixes (ADR 0049): server rules stay skipped while an upload
/// fails (the old script is still active), a renamed script leaves its
/// old place, and switching off / deleting the account removes the script
/// under its recorded name.
#[tokio::test]
async fn the_server_script_is_tracked_across_failures_renames_and_deletion() {
    let f = setup().await;
    synced(&f).await;
    set_sieve(&f.service, true).await;
    invoices_on_the_server(&f).await;

    // Uploads fail from now on; the uploaded script stays active.
    refuse_uploads(&f).await;
    deliver(&f, "Another old invoice", "Please pay.");
    eventually("the message arrived", || async {
        in_folder(&f.service, FolderRole::Inbox, "Another old invoice")
            .await
            .is_some()
    })
    .await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let arrived = in_folder(&f.service, FolderRole::Inbox, "Another old invoice")
        .await
        .expect("still in the Inbox: the server runs the rule");
    assert!(!arrived.flags.flagged, "the client did not run it too");
    set_vacation(&f.service, None).await;
    eventually("in sync again", || async {
        sieve_status(&f.service).await.state == SieveState::InSync
    })
    .await;

    // A new script name: the old script goes, the new one is active and
    // never includes the old one.
    update_account(&f.service, MULTI_WORK_ID, |w| {
        w.sieve.as_mut().unwrap().script_name = Some("nail-renamed".into());
    })
    .await;
    eventually("the renamed script is active", || async {
        f.demo.sieve.active().as_deref() == Some("nail-renamed")
            && f.demo.sieve.script("nail").is_none()
    })
    .await;
    let script = f.demo.sieve.script("nail-renamed").unwrap();
    assert!(!script.contains("\"nail\""), "{script}");

    // Removing the node switches off under the recorded name.
    update_account(&f.service, MULTI_WORK_ID, |w| w.sieve = None).await;
    eventually("the renamed script is removed", || async {
        f.demo.sieve.script("nail-renamed").is_none()
    })
    .await;
    assert_eq!(f.demo.sieve.active(), None);

    // Deleting the account removes its script too.
    update_account(&f.service, MULTI_WORK_ID, |w| {
        w.sieve = Some(nail_api::sieve::ManageSieveConfig {
            port: Some(f.demo.sieve.port()),
            host: Some("127.0.0.1".into()),
            tls: Some(nail_api::accounts::TlsMode::Plaintext),
            ..nail_api::sieve::ManageSieveConfig::default()
        });
    })
    .await;
    eventually("uploaded again", || async {
        f.demo.sieve.active().as_deref() == Some("nail")
    })
    .await;
    // The core has recorded the upload (what deleting the account removes):
    // the server shows the script a moment before the upload is recorded.
    eventually("the upload recorded", || async {
        sieve_status(&f.service).await.state == SieveState::InSync
    })
    .await;
    assert!(matches!(
        f.service
            .handle(Request::RemoveAccount {
                account_id: MULTI_WORK_ID.into(),
            })
            .await,
        Response::Done
    ));
    assert_eq!(f.demo.sieve.script("nail"), None);
    f.service.shutdown().await;
}

/// A message the tests' junk classifier learns as junk.
const SPAM: &str = concat!(
    "Congratulations winner! Claim your lottery prize money now, cheap pills, ",
    "exclusive casino bonus, click here to claim the prize today"
);
/// A message it learns as not junk.
const HAM: &str = "Notes from the design review meeting about the parser and the release plan";

/// Saves the work account's junk settings.
async fn set_junk_settings(f: &Fixture, settings: JunkSettings) {
    assert!(matches!(
        f.service
            .handle(Request::UpdateJunkSettings {
                account_id: MULTI_WORK_ID.into(),
                settings,
            })
            .await,
        Response::JunkStatus { .. }
    ));
}

/// The junk status of the work account.
async fn junk_status(f: &Fixture) -> nail_api::triage::JunkStatus {
    let Response::JunkStatus { status } = f
        .service
        .handle(Request::GetJunkStatus {
            account_id: MULTI_WORK_ID.into(),
        })
        .await
    else {
        panic!("no status")
    };
    status
}

/// `RunJunkFilter` on `targets`: its result.
async fn run_junk_filter(
    f: &Fixture,
    targets: Vec<MessageTarget>,
) -> nail_api::triage::JunkRunResult {
    match f.service.handle(Request::RunJunkFilter { targets }).await {
        Response::JunkFilterRan { result } => result,
        other => panic!("{other:?}"),
    }
}

/// R10 (ADR 0264): "Run junk filter" on a selection and on the whole
/// Inbox. The classifier scores without learning; the user's decisions
/// (a verdict here, `$NotJunk` from another client) stay untouched; the
/// junk found moves to Junk as one batch that one undo restores.
#[tokio::test]
async fn running_the_junk_filter_moves_junk_once_and_undo_restores_it() {
    let f = setup().await;
    synced(&f).await;
    // Arriving mail is not classified (the classifier is off) and the
    // server's keywords are not verdicts: only the run decides.
    let settings = JunkSettings {
        enabled: false,
        min_training: 1,
        threshold: 60,
        honor_server_flags: false,
        ..JunkSettings::default()
    };
    set_junk_settings(&f, settings).await;
    let spam = SPAM;
    let ham = HAM;
    deliver(&f, "Trained lottery winner", spam);
    deliver(&f, "Trained design review", ham);
    deliver(&f, "Fresh lottery winner", spam);
    deliver(&f, "Second lottery winner", spam);
    deliver(&f, "Fresh design review", ham);
    // Decided "not junk" in another client.
    f.demo
        .control(
            "imap-deliver",
            &json!({
                "raw": format!("From: Someone <someone@example.net>\r\nSubject: Kept lottery winner\r\n\
                        Date: Wed, 30 Sep 2026 09:00:00 +0000\r\nMessage-ID: <kept@example.net>\r\n\r\n{spam}\r\n"),
                "flags": ["$NotJunk"],
            }),
        )
        .unwrap();
    let subjects = [
        "Trained lottery winner",
        "Trained design review",
        "Fresh lottery winner",
        "Second lottery winner",
        "Fresh design review",
        "Kept lottery winner",
    ];
    eventually("everything arrived", || async {
        for subject in subjects {
            if in_folder(&f.service, FolderRole::Inbox, subject)
                .await
                .is_none()
            {
                return false;
            }
        }
        true
    })
    .await;
    let service = &f.service;
    let id = |subject: &'static str| async move {
        in_folder(service, FolderRole::Inbox, subject)
            .await
            .unwrap()
            .id
    };
    let fresh_ham = id("Fresh design review").await;
    let inbox = work_inbox(&f).await;
    let list = |as_of: Option<String>| {
        MessageTarget::List(nail_api::ListTarget {
            list: nail_api::MailList::Messages {
                folder_id: inbox.id.clone(),
            },
            except: Vec::new(),
            as_of,
        })
    };

    // Untrained: refused, nothing changes.
    assert_eq!(
        error_of(
            f.service
                .handle(Request::RunJunkFilter {
                    targets: vec![list(None)],
                })
                .await
        ),
        (
            ErrorCode::InvalidRequest,
            Some(JUNK_RUN_NOT_READY.to_owned())
        )
    );

    let kept = id("Kept lottery winner").await;
    let trained_ham = id("Trained design review").await;
    for (subject, junk) in [
        ("Trained lottery winner", true),
        ("Trained design review", false),
    ] {
        let message_ids = vec![id(subject).await];
        assert!(matches!(
            f.service
                .handle(Request::MarkJunk { message_ids, junk })
                .await,
            Response::Queued { .. }
        ));
    }
    let trained = junk_status(&f).await;
    assert!(trained.ready);
    assert_eq!((trained.trained_junk, trained.trained_ham), (1, 1));

    // A selection without junk: checked, nothing changes, no batch.
    let result = run_junk_filter(&f, vec![MessageTarget::message(fresh_ham.clone())]).await;
    assert_eq!((result.checked, result.found), (1, 0), "{result:?}");
    assert_eq!(result.batch_id, None);
    assert_eq!(result.message_ids, Vec::<MessageId>::new());

    // The whole Inbox, as counted by the confirmation.
    let Response::MailTargets { resolution } = f
        .service
        .handle(Request::ResolveMailTargets {
            targets: vec![list(None)],
            action: nail_api::MailAction::Junk { junk: true },
        })
        .await
    else {
        panic!("no resolution")
    };
    let fresh = [
        id("Fresh lottery winner").await,
        id("Second lottery winner").await,
    ];
    let result = run_junk_filter(&f, vec![list(resolution.as_of)]).await;
    for message in &fresh {
        assert!(result.message_ids.contains(message), "{result:?}");
    }
    for message in [&fresh_ham, &kept, &trained_ham] {
        assert!(!result.message_ids.contains(message), "{result:?}");
    }
    assert_eq!(result.found, result.moved + result.marked);
    assert_eq!(
        result.moved,
        u32::try_from(result.message_ids.len()).unwrap()
    );
    assert!(result.skipped >= 2, "the user's decisions: {result:?}");
    assert_eq!(result.not_ready, 0);
    assert_eq!(
        result.checked + result.skipped + result.not_ready,
        resolution.messages,
        "every message counted once"
    );
    let batch_id = result.batch_id.clone().expect("one batch");
    assert!(result.undo_until.is_some());
    // Moved at once locally, then on the server; nothing trained.
    for subject in ["Fresh lottery winner", "Second lottery winner"] {
        assert!(
            in_folder(&f.service, FolderRole::Junk, subject)
                .await
                .is_some()
        );
    }
    eventually("the server moved the junk", || async {
        in_server_junk(&f, "Fresh lottery winner") && in_server_junk(&f, "Second lottery winner")
    })
    .await;
    let after = junk_status(&f).await;
    assert_eq!((after.trained_junk, after.trained_ham), (1, 1));
    for subject in [
        "Kept lottery winner",
        "Trained design review",
        "Fresh design review",
    ] {
        assert!(
            in_folder(&f.service, FolderRole::Inbox, subject)
                .await
                .is_some(),
            "{subject}"
        );
    }

    // The user corrects the run before undoing it: "Mark as not junk"
    // trains that message as ham (a batch of its own).
    let corrected = fresh[1].clone();
    assert!(matches!(
        f.service
            .handle(Request::MarkJunk {
                message_ids: vec![corrected],
                junk: false,
            })
            .await,
        Response::Queued { .. }
    ));
    let corrected_status = junk_status(&f).await;
    assert_eq!(
        (corrected_status.trained_junk, corrected_status.trained_ham),
        (1, 2)
    );

    // One undo restores the whole run.
    assert!(matches!(
        f.service.handle(Request::UndoMailAction { batch_id }).await,
        Response::Queued { .. }
    ));
    eventually("the junk is back in the Inbox", || async {
        in_folder(&f.service, FolderRole::Inbox, "Fresh lottery winner")
            .await
            .is_some()
            && in_folder(&f.service, FolderRole::Inbox, "Second lottery winner")
                .await
                .is_some()
    })
    .await;
    eventually("and on the server", || async {
        !in_server_junk(&f, "Fresh lottery winner") && !in_server_junk(&f, "Second lottery winner")
    })
    .await;
    // The run never trained, so its undo untrains nothing: the user's
    // correction made after the run stays learned.
    let undone = junk_status(&f).await;
    assert_eq!((undone.trained_junk, undone.trained_ham), (1, 2));
    f.service.shutdown().await;
}

#[tokio::test]
async fn marking_junk_trains_and_similar_mail_lands_in_junk() {
    let f = setup().await;
    synced(&f).await;
    let spam = SPAM;
    deliver(&f, "You are a lottery winner", spam);
    deliver(&f, "Minutes of the design review", HAM);
    eventually("both arrived", || async {
        in_folder(&f.service, FolderRole::Inbox, "lottery winner")
            .await
            .is_some()
            && in_folder(&f.service, FolderRole::Inbox, "design review")
                .await
                .is_some()
    })
    .await;
    let settings = JunkSettings {
        enabled: true,
        min_training: 1,
        threshold: 60,
        ..JunkSettings::default()
    };
    set_junk_settings(&f, settings).await;
    let spam_id = in_folder(&f.service, FolderRole::Inbox, "lottery winner")
        .await
        .unwrap()
        .id;
    let ham_id = in_folder(&f.service, FolderRole::Inbox, "design review")
        .await
        .unwrap()
        .id;
    for (id, junk) in [(spam_id.clone(), true), (ham_id, false)] {
        assert!(matches!(
            f.service
                .handle(Request::MarkJunk {
                    message_ids: vec![id],
                    junk,
                })
                .await,
            Response::Queued { .. }
        ));
    }
    // The junk mail moved to Junk (locally at once, on the server by replay).
    assert!(
        in_folder(&f.service, FolderRole::Junk, "lottery winner")
            .await
            .is_some()
    );
    let Response::JunkStatus { status } = f
        .service
        .handle(Request::GetJunkStatus {
            account_id: MULTI_WORK_ID.into(),
        })
        .await
    else {
        panic!("no status")
    };
    assert_eq!((status.trained_junk, status.trained_ham), (1, 1));
    assert!(status.ready);
    let user_verdict = || async {
        let Response::Message { message } = f
            .service
            .handle(Request::GetMessage {
                id: spam_id.clone(),
            })
            .await
        else {
            panic!("no message")
        };
        message.junk.map(|v| (v.junk, v.source))
    };
    assert_eq!(user_verdict().await, Some((true, JunkSource::User)));

    // Similar new mail is classified and filed as junk.
    deliver(&f, "Another lottery winner", spam);
    eventually("the classifier files it in Junk", || async {
        in_folder(&f.service, FolderRole::Junk, "Another lottery winner")
            .await
            .is_some()
    })
    .await;
    eventually("the server moved it too", || async {
        in_server_junk(&f, "Another lottery winner")
    })
    .await;
    // By now the sync has seen the marked mail again in Junk, with the
    // server's $Junk: the user's verdict stays, it is not the server's.
    eventually("the server filed the marked mail", || async {
        in_server_junk(&f, "You are a lottery winner")
    })
    .await;
    f.service
        .handle(Request::SyncNow {
            account_id: Some(MULTI_WORK_ID.into()),
        })
        .await;
    eventually("the sync saw the marked mail in Junk", || async {
        folder(&f.service, MULTI_WORK_ID, FolderRole::Junk)
            .await
            .is_some_and(|junk| junk.total >= 2)
    })
    .await;
    assert_eq!(user_verdict().await, Some((true, JunkSource::User)));
    f.service.shutdown().await;
}

#[tokio::test]
async fn snoozed_mail_hides_and_returns_at_the_wake_time() {
    let f = setup().await;
    synced(&f).await;
    let inbox = work_inbox(&f).await;
    let message = messages(&f.service, &inbox.id).await.remove(0);
    let until = f.in_an_hour();
    let mut events = f.service.subscribe();
    assert!(matches!(
        f.service
            .handle(Request::SnoozeMessages {
                message_ids: vec![message.id.clone()],
                until: until.clone(),
                wake_folder_id: None,
            })
            .await,
        Response::Queued { .. }
    ));
    assert!(
        !messages(&f.service, &inbox.id)
            .await
            .iter()
            .any(|m| m.id == message.id),
        "hidden at once"
    );
    assert!(
        !folders(&f.service, MULTI_WORK_ID)
            .await
            .iter()
            .any(|f| f.path == "Snoozed"),
        "the Snoozed folder is hidden"
    );
    let Response::Snoozed { messages: snoozed } = f
        .service
        .handle(Request::ListSnoozed { account_id: None })
        .await
    else {
        panic!("no list")
    };
    assert_eq!(snoozed.len(), 1);
    assert_eq!(snoozed[0].wake_folder_id, inbox.id);
    eventually("the server has it in Snoozed with $Snoozed", || async {
        f.demo
            .control("imap-messages", &json!({ "mailbox": "Snoozed" }))
            .ok()
            .and_then(|v| v.as_array().cloned())
            .is_some_and(|m| {
                m.iter().any(|m| {
                    m["flags"]
                        .as_array()
                        .is_some_and(|f| f.iter().any(|f| f == "$Snoozed"))
                })
            })
    })
    .await;
    // Too early: nothing happens.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(
        !messages(&f.service, &inbox.id)
            .await
            .iter()
            .any(|m| m.id == message.id)
    );
    // The clock passes the wake time.
    f.demo.clock.advance(3601);
    eventually("back in the Inbox", || async {
        messages(&f.service, &inbox.id)
            .await
            .iter()
            .any(|m| m.id == message.id)
    })
    .await;
    let woke = next_notification(&mut events, TIMEOUT).await.unwrap();
    assert_eq!(woke.kind, NotificationKind::SnoozeWoke);
    assert_eq!(woke.message_ids, vec![message.id.clone()]);
    let Response::Snoozed { messages: snoozed } = f
        .service
        .handle(Request::ListSnoozed { account_id: None })
        .await
    else {
        panic!("no list")
    };
    assert!(snoozed.is_empty(), "{snoozed:?}");
    // A wake time in the past is refused with its text.
    let past = chrono::DateTime::from_timestamp(nail_triage::Clock::unix(&*f.demo.clock) - 60, 0)
        .unwrap()
        .to_rfc3339();
    let Response::Error { localized, .. } = f
        .service
        .handle(Request::SnoozeMessages {
            message_ids: vec![message.id.clone()],
            until: past,
            wake_folder_id: None,
        })
        .await
    else {
        panic!("a past time is refused")
    };
    assert_eq!(
        localized.map(|l| l.id).as_deref(),
        Some("snooze-error-not-in-future")
    );
    f.service.shutdown().await;
}

/// Review fixes (ADR 0049): snoozes survive a restart (missed wake times
/// are due at once), and each folder the mail returns to gets its own
/// notification, so none names mail of another account or folder.
#[tokio::test]
async fn snoozes_survive_a_restart_and_notify_per_folder() {
    let f = setup().await;
    synced(&f).await;
    let inbox = work_inbox(&f).await;
    let lists = folders(&f.service, MULTI_WORK_ID)
        .await
        .into_iter()
        .find(|x| x.path == MULTI_HEADERS_ONLY_FOLDER)
        .unwrap();
    let a = messages(&f.service, &inbox.id).await.remove(0);
    eventually("the other folder synced", || async {
        !messages(&f.service, &lists.id).await.is_empty()
    })
    .await;
    let b = messages(&f.service, &lists.id).await.remove(0);
    let until = f.in_an_hour();
    assert!(matches!(
        f.service
            .handle(Request::SnoozeMessages {
                message_ids: vec![a.id.clone(), b.id.clone()],
                until,
                wake_folder_id: None,
            })
            .await,
        Response::Queued { .. }
    ));
    f.service.shutdown().await;

    // Nail is not running when the wake time passes.
    f.demo.clock.advance(7200);
    let service = Service::open(f.options()).unwrap();
    let mut events = service.subscribe();
    eventually("both came back after the restart", || async {
        messages(&service, &inbox.id)
            .await
            .iter()
            .any(|m| m.id == a.id)
            && messages(&service, &lists.id)
                .await
                .iter()
                .any(|m| m.id == b.id)
    })
    .await;
    let mut woke = Vec::new();
    while woke.len() < 2 {
        let n = next_notification(&mut events, TIMEOUT)
            .await
            .expect("a notification per folder");
        if n.kind == NotificationKind::SnoozeWoke {
            woke.push(n);
        }
    }
    woke.sort_by_key(|n| n.folder_id.clone());
    let mut expected = vec![
        (Some(inbox.id.clone()), vec![a.id.clone()]),
        (Some(lists.id.clone()), vec![b.id.clone()]),
    ];
    expected.sort();
    let got: Vec<(Option<FolderId>, Vec<MessageId>)> = woke
        .iter()
        .map(|n| (n.folder_id.clone(), n.message_ids.clone()))
        .collect();
    assert_eq!(got, expected);
    assert!(
        woke.iter()
            .all(|n| n.account_id.as_ref().map(AccountId::as_str) == Some(MULTI_WORK_ID))
    );
    service.shutdown().await;
}

/// Review fixes (ADR 0049): a folder of the user called `Snoozed` stays
/// visible and is not used; Nail's own hidden folder gets another name;
/// mail stranded there without a snooze comes back to the Inbox after a
/// restart.
#[tokio::test]
async fn a_users_snoozed_folder_stays_visible_and_stranded_mail_returns() {
    let demo = start_demo_multi().await.unwrap();
    assert!(demo.work.store().add_mailbox("Snoozed", FolderRole::Other));
    demo.control(
        "imap-deliver",
        &json!({
            "mailbox": "Snoozed",
            "raw": "From: Me <ada@work.example>\r\nSubject: My own snoozed note\r\n\
                    Date: Wed, 30 Sep 2026 09:00:00 +0000\r\nMessage-ID: <note@work.example>\r\n\r\nmine\r\n",
        }),
    )
    .unwrap();
    let f = Multi::with(demo, |_, _| {});
    synced(&f).await;
    eventually(
        "the user's Snoozed folder is listed with its mail",
        || async {
            match folders(&f.service, MULTI_WORK_ID)
                .await
                .into_iter()
                .find(|x| x.path == "Snoozed")
            {
                Some(mine) => messages(&f.service, &mine.id)
                    .await
                    .iter()
                    .any(|m| m.subject == "My own snoozed note"),
                None => false,
            }
        },
    )
    .await;

    let inbox = work_inbox(&f).await;
    let message = messages(&f.service, &inbox.id).await.remove(0);
    let until = f.in_an_hour();
    assert!(matches!(
        f.service
            .handle(Request::SnoozeMessages {
                message_ids: vec![message.id.clone()],
                until,
                wake_folder_id: None,
            })
            .await,
        Response::Queued { .. }
    ));
    let listed = folders(&f.service, MULTI_WORK_ID).await;
    assert!(listed.iter().any(|x| x.path == "Snoozed"), "still visible");
    assert!(!listed.iter().any(|x| x.path == "Nail Snoozed"), "hidden");
    eventually(
        "the snoozed message is in Nail's own folder on the server",
        || async {
            f.demo
                .control("imap-messages", &json!({ "mailbox": "Nail Snoozed" }))
                .ok()
                .and_then(|v| v.as_array().map(Vec::len))
                == Some(1)
        },
    )
    .await;
    let mine = f
        .demo
        .control("imap-messages", &json!({ "mailbox": "Snoozed" }))
        .unwrap();
    assert_eq!(
        mine.as_array().unwrap().len(),
        1,
        "the user's folder is untouched"
    );

    // A message lands in Nail's hidden folder without a snooze (another
    // client, or a snooze lost to a crash of an older version).
    f.demo
        .control(
            "imap-deliver",
            &json!({
                "mailbox": "Nail Snoozed",
                "raw": "From: Someone <someone@example.net>\r\nSubject: Stranded mail\r\n\
                        Date: Wed, 30 Sep 2026 09:00:00 +0000\r\n\r\nlost\r\n",
            }),
        )
        .unwrap();
    let Response::Snoozed { messages: snoozed } = f
        .service
        .handle(Request::ListSnoozed { account_id: None })
        .await
    else {
        panic!("no list")
    };
    let hidden = snoozed[0].message.folder_id.clone();
    eventually(
        "the stranded mail synced into the hidden folder",
        || async {
            f.service
                .handle(Request::SyncNow {
                    account_id: Some(MULTI_WORK_ID.into()),
                })
                .await;
            messages(&f.service, &hidden).await.len() == 2
        },
    )
    .await;
    f.service.shutdown().await;

    let service = Service::open(f.options()).unwrap();
    eventually("the stranded mail is back in the Inbox", || async {
        messages(&service, &inbox.id)
            .await
            .iter()
            .any(|m| m.subject == "Stranded mail")
    })
    .await;
    let still: Vec<MessageId> = messages(&service, &hidden)
        .await
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(
        still,
        std::slice::from_ref(&message.id),
        "the real snooze stays"
    );
    service.shutdown().await;
}

#[tokio::test]
async fn new_mail_notifies_except_in_quiet_hours() {
    let f = setup().await;
    synced(&f).await;
    // Local noon today, so a quiet-hours range around it is simple.
    let noon = chrono::Local::now()
        .date_naive()
        .and_hms_opt(12, 0, 0)
        .unwrap()
        .and_local_timezone(chrono::Local)
        .earliest()
        .unwrap()
        .timestamp();
    f.demo.clock.set(noon);
    let mut events = f.service.subscribe();
    deliver(&f, "Lunch on Friday?", "Shall we?");
    let notification = next_notification(&mut events, TIMEOUT)
        .await
        .expect("a new-mail notification");
    assert_eq!(notification.kind, NotificationKind::NewMail);
    assert_eq!(notification.title.id, "notification-new-mail-title");
    assert_eq!(notification.message_ids.len(), 1);

    let quiet = NotificationSettings {
        quiet_hours: Some(QuietHours {
            start: "11:00".into(),
            end: "13:00".into(),
            days: Vec::new(),
        }),
        ..NotificationSettings::default()
    };
    assert!(matches!(
        f.service
            .handle(Request::UpdateNotificationSettings { settings: quiet })
            .await,
        Response::NotificationSettings { .. }
    ));
    deliver(&f, "Quiet please", "Shh.");
    eventually("the quiet mail arrived", || async {
        in_folder(&f.service, FolderRole::Inbox, "Quiet please")
            .await
            .is_some()
    })
    .await;
    assert!(
        next_notification(&mut events, Duration::from_secs(4))
            .await
            .is_none(),
        "quiet hours suppress it"
    );
    f.service.shutdown().await;
}

async fn search_page(
    service: &Service,
    offset: u32,
    limit: u32,
) -> (
    u32,
    Vec<nail_api::SearchHit>,
    Option<nail_api::search::ServerSearch>,
) {
    match service
        .handle(Request::Search {
            query: SearchQuery {
                text: "platypus".into(),
                account_id: None,
                folder_id: None,
                offset,
                limit,
                sort: nail_api::search::SearchSort::default(),
            },
        })
        .await
    {
        Response::SearchResults {
            total,
            hits,
            server,
            ..
        } => (total, hits, server),
        other => panic!("unexpected {other:?}"),
    }
}

/// Review fix (ADR 0049): server hits come on top of the first page, are
/// marked, at most a page of them, and paging counts local hits only, so
/// the second page does not skip local hits.
#[tokio::test]
async fn server_search_hits_do_not_shift_the_pages() {
    let f = setup().await;
    synced(&f).await;
    for n in 0..3 {
        deliver(
            &f,
            &format!("Local platypus {n}"),
            "A platypus in the body.",
        );
    }
    for n in 0..2 {
        let raw = format!(
            "From: List <list@example.net>\r\nSubject: Letter {n}\r\n\
             Date: Wed, 30 Sep 2026 09:00:00 +0000\r\nMessage-ID: <letter{n}@example.net>\r\n\r\n\
             More platypus news.\r\n"
        );
        f.demo
            .control(
                "imap-deliver",
                &json!({ "mailbox": MULTI_HEADERS_ONLY_FOLDER, "raw": raw }),
            )
            .unwrap();
    }
    eventually("everything synced and indexed", || async {
        f.service
            .handle(Request::SyncNow {
                account_id: Some(MULTI_WORK_ID.into()),
            })
            .await;
        let (_, hits, _) = search_page(&f.service, 0, 50).await;
        hits.iter().filter(|h| !h.from_server).count() == 3
            && hits.iter().filter(|h| h.from_server).count() == 3
    })
    .await;

    let (total, first, server) = search_page(&f.service, 0, 2).await;
    let local: Vec<MessageId> = first
        .iter()
        .filter(|h| !h.from_server)
        .map(|h| h.message.id.clone())
        .collect();
    let from_server = first.iter().filter(|h| h.from_server).count();
    assert_eq!(local.len(), 2);
    assert_eq!(from_server, 2, "at most a page of server hits");
    assert_eq!(server.unwrap().hits, 2);
    assert_eq!(total, 3 + 2, "local total plus the server hits shown");
    assert!(
        first
            .iter()
            .filter(|h| h.from_server)
            .all(|h| h.message.headers_only)
    );

    // The next page starts after the local hits: the third local hit.
    let (total, second, server) = search_page(&f.service, 2, 2).await;
    assert!(
        server.is_none(),
        "the servers are asked on the first page only"
    );
    assert_eq!(total, 3);
    assert_eq!(second.len(), 1);
    assert!(!second[0].from_server);
    assert!(!local.contains(&second[0].message.id));
    f.service.shutdown().await;
}

/// R8: the server can only approximate `has:attachment` (a
/// `multipart/mixed` header) and `filename:` (a body substring); the core
/// fetches such hits' bodies and keeps only those whose attachments match.
#[tokio::test]
async fn inexact_server_hits_are_checked_against_their_attachments() {
    let f = setup().await;
    synced(&f).await;
    let mixed = |n: u32, parts: &str| {
        format!(
            "From: List <list@example.net>\r\nSubject: Wombat {n}\r\n\
             Date: Wed, 30 Sep 2026 09:00:00 +0000\r\nMessage-ID: <wombat{n}@example.net>\r\n\
             MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n\
             --b\r\nContent-Type: text/plain\r\n\r\nThe wombat-report follows.\r\n{parts}--b--\r\n"
        )
    };
    let attached = "--b\r\nContent-Type: application/pdf\r\n\
                    Content-Disposition: attachment; filename=\"wombat-report.pdf\"\r\n\r\nPDF\r\n";
    for raw in [mixed(1, attached), mixed(2, "")] {
        f.demo
            .control(
                "imap-deliver",
                &json!({ "mailbox": MULTI_HEADERS_ONLY_FOLDER, "raw": raw }),
            )
            .unwrap();
    }
    let search = |text: &'static str| {
        let service = f.service.clone();
        async move {
            match service
                .handle(Request::Search {
                    query: SearchQuery::new(text, 50),
                })
                .await
            {
                Response::SearchResults { hits, .. } => {
                    let mut subjects: Vec<String> =
                        hits.into_iter().map(|h| h.message.subject).collect();
                    subjects.sort();
                    subjects
                }
                other => panic!("unexpected {other:?}"),
            }
        }
    };
    eventually("both letters synced without their bodies", || async {
        f.service
            .handle(Request::SyncNow {
                account_id: Some(MULTI_WORK_ID.into()),
            })
            .await;
        search("wombat").await.len() == 2
    })
    .await;
    assert_eq!(search("filename:wombat-report").await, ["Wombat 1"]);
    assert_eq!(search("has:attachment wombat").await, ["Wombat 1"]);
    assert_eq!(
        search("wombat -has:attachment").await,
        ["Wombat 2"],
        "the fetched bodies decide locally now"
    );
    f.service.shutdown().await;
}

#[tokio::test]
async fn headers_only_mail_is_found_on_the_server_and_fetched_on_open() {
    let f = setup().await;
    synced(&f).await;
    eventually("the headers-only folder is synced", || async {
        match folders(&f.service, MULTI_WORK_ID)
            .await
            .into_iter()
            .find(|f| f.path == MULTI_HEADERS_ONLY_FOLDER)
        {
            Some(folder) => !messages(&f.service, &folder.id).await.is_empty(),
            None => false,
        }
    })
    .await;
    let newsletters = folders(&f.service, MULTI_WORK_ID)
        .await
        .into_iter()
        .find(|f| f.path == MULTI_HEADERS_ONLY_FOLDER)
        .unwrap();
    let listed = messages(&f.service, &newsletters.id).await.remove(0);
    assert!(listed.headers_only, "synced without its body");
    // R12 (ADR 0272): a header block cannot tell the attachments.
    assert_eq!(listed.facts.attachment_count, None);

    // The word is only in the body: the server search finds it.
    let Response::SearchResults { hits, server, .. } = f
        .service
        .handle(Request::Search {
            query: SearchQuery::new("platypus", 50),
        })
        .await
    else {
        panic!("no results")
    };
    assert!(
        hits.iter().any(|h| h.message.id == listed.id),
        "{hits:?} {server:?}"
    );
    let server = server.expect("the server was asked");
    assert_eq!(server.accounts, vec![AccountId::new(MULTI_WORK_ID)]);
    assert_eq!(server.hits, 1);
    assert!(server.failed.is_empty(), "{:?}", server.failed);

    // Opening it fetches the body.
    let Response::Message { message } = f
        .service
        .handle(Request::GetMessage {
            id: listed.id.clone(),
        })
        .await
    else {
        panic!("no message")
    };
    assert!(message.text.contains("platypus"), "{}", message.text);
    let opened = messages(&f.service, &newsletters.id)
        .await
        .into_iter()
        .find(|m| m.id == listed.id)
        .unwrap();
    assert_eq!(
        opened.facts.attachment_count,
        Some(
            u32::try_from(
                message
                    .attachments
                    .iter()
                    .filter(|a| !a.shown_in_body)
                    .count()
            )
            .unwrap()
        ),
        "the body brought the facts"
    );
    let listed: Vec<MessageId> = messages(&f.service, &newsletters.id)
        .await
        .into_iter()
        .filter(|m| m.headers_only)
        .map(|m| m.id)
        .collect();
    assert!(listed.is_empty(), "the body is stored now");
    f.service.shutdown().await;
}
