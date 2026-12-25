//! Failed folder, label and Exchange writes (ADR 0285): they count, survive
//! a restart, and Retry and Dismiss clear them; a newer write that
//! succeeded takes an older failed one of the same target with it.

use crate::common::{file_store, message, seeded_store};
use nail_api::exchange::{
    AutomaticRepliesSettings, CategoryColor, ExchangeCategorySettings, ExchangeSync,
    InferenceClassification,
};
use nail_api::gmail::{GmailLabelSettings, GmailLabelSync, GmailMessageInfo};
use nail_api::{AccountId, ErrorCode, FolderId, GmailLabelId, LocalizedMessage, WriteQueue};
use nail_store::exchange::{
    ExchangeCategoryRecord, ExchangeItemRecord, ExchangeOp, ExchangeOpOutcome,
};
use nail_store::gmail::{GmailLabelOp, GmailLabelOpOutcome, GmailLabelRecord};
use nail_store::{FolderOp, FolderOpOutcome, OpError, RetriedOps, Store};
use pretty_assertions::assert_eq;

fn account() -> AccountId {
    "a1".into()
}

/// A permanent refusal with its class and text.
fn refused() -> OpError {
    OpError {
        code: ErrorCode::Forbidden,
        localized: Some(LocalizedMessage::new("error-forbidden")),
        message: "refused".into(),
    }
}

/// `(pending, failed)` of the account's writes.
fn counts(store: &Store) -> (u32, u32) {
    let counts = store.write_queue_counts().unwrap();
    assert!(counts.len() <= 1, "{counts:?}");
    counts.first().map_or((0, 0), |c| (c.pending, c.failed))
}

fn row_of(store: &Store) -> i64 {
    let failed = store.failed_writes(None).unwrap();
    assert_eq!(failed.len(), 1);
    WriteQueue::parse_op_id(&failed[0].op_id).unwrap().1
}

/// The life of a failed write of `queue` in a store file: `enqueue` queues
/// it, `fail` lets the first waiting one fail for good, `done` lets it
/// succeed.
fn fails_retries_and_is_dismissed(
    queue: WriteQueue,
    enqueue: impl Fn(&Store),
    fail: impl Fn(&Store),
    done: impl Fn(&Store),
) {
    let dir = tempfile::tempdir().unwrap();
    let (path, store) = file_store(dir.path());
    enqueue(&store);
    assert_eq!(counts(&store), (1, 0));
    fail(&store);
    assert_eq!(counts(&store), (0, 1));
    drop(store);

    // Restart: the failure is still counted, with its class and text.
    let store = Store::open(&path).unwrap();
    assert_eq!(counts(&store), (0, 1));
    let failure = store.newest_failed_write().unwrap().unwrap();
    assert_eq!((failure.queue, failure.code), (queue, ErrorCode::Forbidden));
    assert_eq!(failure.localized, refused().localized);
    let row = row_of(&store);
    assert_eq!(store.write_account(queue, row).unwrap(), Some(account()));
    assert_eq!(store.write_account(queue, row + 100).unwrap(), None);

    // Another account's Retry and Dismiss leave it alone.
    let other = AccountId::from("other");
    assert_eq!(
        store.retry_failed_ops(Some(&other)).unwrap(),
        RetriedOps::default()
    );
    assert_eq!(store.dismiss_failed_ops(Some(&other)).unwrap().count, 0);

    // Retry, and it fails again.
    let retried = store.retry_failed_ops(Some(&account())).unwrap();
    assert_eq!(retried.op_ids, [queue.op_id(row)]);
    assert_eq!(retried.queues, [(account(), queue)]);
    assert_eq!(counts(&store), (1, 0));
    assert_eq!(
        store.retry_failed_op(queue, row).unwrap(),
        RetriedOps::default(),
        "it has not failed now"
    );
    fail(&store);
    assert_eq!(counts(&store), (0, 1));

    // Retried alone, and it succeeds.
    assert_eq!(
        store.retry_failed_op(queue, row).unwrap().op_ids,
        [queue.op_id(row)]
    );
    done(&store);
    assert_eq!(counts(&store), (0, 0));
    assert_eq!(store.newest_failed_write().unwrap(), None);

    // Dismissed: gone, also after a restart.
    enqueue(&store);
    fail(&store);
    let dismissed = store.dismiss_failed_ops(None).unwrap();
    assert_eq!(dismissed.count, 1);
    assert_eq!(dismissed.queues, [(account(), queue)]);
    assert_eq!(counts(&store), (0, 0));
    drop(store);
    assert_eq!(counts(&Store::open(&path).unwrap()), (0, 0));
}

// --- Folder changes ---------------------------------------------------------

fn create_folder(name: &str) -> FolderOp {
    FolderOp::Create {
        parent_id: None,
        name: name.into(),
    }
}

fn rename_folder(folder: &str, name: &str) -> FolderOp {
    FolderOp::Update {
        folder_id: FolderId::from(folder),
        name: name.into(),
        parent_id: None,
    }
}

fn queue_folder(store: &Store, op: &FolderOp) -> i64 {
    store.enqueue_folder_op(&account(), op).unwrap()
}

fn finish_folder(store: &Store, outcome: &FolderOpOutcome) {
    let op = store.pending_folder_ops(&account()).unwrap().remove(0);
    assert_eq!(op.attempts, 0, "a Retry starts over");
    store.finish_folder_op(op.id, outcome).unwrap();
}

#[test]
fn a_failed_folder_change_is_retried_and_dismissed() {
    fails_retries_and_is_dismissed(
        WriteQueue::Folder,
        |s| {
            queue_folder(s, &create_folder("Receipts"));
        },
        |s| finish_folder(s, &FolderOpOutcome::Failed(refused())),
        |s| finish_folder(s, &FolderOpOutcome::Done),
    );
}

#[test]
fn a_done_folder_change_replaces_the_failed_ones_of_its_folder() {
    let store = seeded_store();
    let failed = FolderOpOutcome::Failed(refused());
    for op in [
        rename_folder("archive", "Old"),
        rename_folder("inbox", "Other"),
        create_folder("Receipts"),
        create_folder("Bills"),
    ] {
        let id = queue_folder(&store, &op);
        store.finish_folder_op(id, &failed).unwrap();
    }
    assert_eq!(counts(&store), (0, 4));
    // A newer failure replaces nothing.
    let newer = queue_folder(&store, &rename_folder("archive", "Newer"));
    store.finish_folder_op(newer, &failed).unwrap();
    assert_eq!(counts(&store), (0, 5));
    for op in [
        rename_folder("archive", "Newest"),
        create_folder("Receipts"),
    ] {
        let id = queue_folder(&store, &op);
        store.finish_folder_op(id, &FolderOpOutcome::Done).unwrap();
    }
    store.retry_failed_ops(None).unwrap();
    let left: Vec<FolderOp> = store
        .pending_folder_ops(&account())
        .unwrap()
        .into_iter()
        .map(|op| op.op)
        .collect();
    assert_eq!(
        left,
        [rename_folder("inbox", "Other"), create_folder("Bills")]
    );
}

// --- Gmail labels -----------------------------------------------------------

fn named(name: &str) -> GmailLabelSettings {
    GmailLabelSettings::named(name)
}

fn queue_label(store: &Store, label: &str, op: GmailLabelOp) -> GmailLabelId {
    store
        .enqueue_gmail_label_op(&account(), &label.into(), op)
        .unwrap()
        .0
}

fn finish_label(store: &Store, outcome: &GmailLabelOpOutcome) {
    let op = store.pending_gmail_label_ops(&account()).unwrap().remove(0);
    assert_eq!(op.attempts, 0, "a Retry starts over");
    store.finish_gmail_label_op(op.id, outcome).unwrap();
}

fn fail_label(store: &Store) {
    finish_label(store, &GmailLabelOpOutcome::Failed(refused()));
}

fn label_done(server_id: Option<&str>) -> GmailLabelOpOutcome {
    GmailLabelOpOutcome::Done {
        server_id: server_id.map(str::to_owned),
    }
}

/// The user labels as `(id, name, sync)`.
fn labels(store: &Store) -> Vec<(String, String, GmailLabelSync)> {
    store
        .gmail_labels(&account())
        .unwrap()
        .into_iter()
        .map(|l| (l.id.0, l.name, l.sync))
        .collect()
}

fn tags(store: &Store, id: &str) -> Vec<String> {
    store.get_message(&id.into()).unwrap().summary.tags
}

fn list_labels(store: &Store, on_server: &[(&str, &str)]) {
    let records: Vec<GmailLabelRecord> = on_server
        .iter()
        .map(|(id, name)| GmailLabelRecord::user(*id, &named(name)))
        .collect();
    store.replace_gmail_labels(&account(), &records).unwrap();
}

/// A store with the label `Work` (`Label_1`) on message `m1`, here and on
/// the server.
fn labelled_store() -> Store {
    let store = seeded_store();
    list_labels(&store, &[("Label_1", "Work")]);
    let mut m = message("m1", "a1", "inbox", "2026-01-01T00:00:00Z");
    m.summary.tags = vec!["Work".into()];
    store.upsert_message(&m).unwrap();
    store
        .set_gmail_message(
            &"m1".into(),
            &GmailMessageInfo {
                gmail_id: "18c0".into(),
                thread_id: "t1".into(),
                label_ids: vec!["INBOX".into(), "Label_1".into()],
                category: None,
            },
        )
        .unwrap();
    store
}

#[test]
fn a_failed_label_change_is_retried_and_dismissed() {
    fails_retries_and_is_dismissed(
        WriteQueue::GmailLabel,
        |s| {
            // The label of the earlier round is done and stays.
            let name = format!("Travel {}", labels(s).len());
            queue_label(s, "", GmailLabelOp::Create(named(&name)));
        },
        fail_label,
        |s| finish_label(s, &label_done(Some("Label_9"))),
    );
}

#[test]
fn dismissing_label_changes_leaves_what_the_server_has() {
    let store = labelled_store();
    // A label the server never got, on a message.
    let local = queue_label(&store, "", GmailLabelOp::Create(named("Travel")));
    let mut m = store.get_message(&"m1".into()).unwrap();
    m.summary.tags.push("Travel".into());
    store.upsert_message(&m).unwrap();
    fail_label(&store);
    // The label list keeps it while the failure is there.
    list_labels(&store, &[("Label_1", "Work")]);
    assert_eq!(labels(&store).len(), 2);
    store.dismiss_failed_ops(None).unwrap();
    assert_eq!(tags(&store, "m1"), ["Work"]);
    assert!(!labels(&store).iter().any(|(id, ..)| id == local.as_str()));

    // A rename: the next label list takes it back.
    queue_label(&store, "Label_1", GmailLabelOp::Update(named("Office")));
    fail_label(&store);
    store.dismiss_failed_ops(None).unwrap();
    assert_eq!(labels(&store)[0].2, GmailLabelSync::Synced);
    list_labels(&store, &[("Label_1", "Work")]);
    assert_eq!(tags(&store, "m1"), ["Work"]);

    // A deletion: the label comes back with its tag on its messages.
    queue_label(&store, "Label_1", GmailLabelOp::Delete);
    assert_eq!(tags(&store, "m1").len(), 0);
    fail_label(&store);
    store.dismiss_failed_ops(None).unwrap();
    list_labels(&store, &[("Label_1", "Work")]);
    assert_eq!(tags(&store, "m1"), ["Work"]);
    assert_eq!(labels(&store).len(), 1);
}

#[test]
fn a_retried_label_change_shows_again() {
    let store = labelled_store();
    queue_label(&store, "Label_1", GmailLabelOp::Update(named("Office")));
    fail_label(&store);
    list_labels(&store, &[("Label_1", "Work")]);
    assert_eq!(tags(&store, "m1"), ["Work"]);
    store.retry_failed_ops(None).unwrap();
    assert_eq!(tags(&store, "m1"), ["Office"]);
    assert_eq!(labels(&store)[0].2, GmailLabelSync::Pending);

    // It fails again and a newer change waits: Retry does not hide that one.
    fail_label(&store);
    queue_label(&store, "Label_1", GmailLabelOp::Update(named("Job")));
    store.retry_failed_ops(None).unwrap();
    assert_eq!(tags(&store, "m1"), ["Job"]);
    // Oldest first: the newer change has the last word at the server.
    let waiting: Vec<GmailLabelOp> = store
        .pending_gmail_label_ops(&account())
        .unwrap()
        .into_iter()
        .map(|op| op.op)
        .collect();
    assert_eq!(
        waiting,
        [
            GmailLabelOp::Update(named("Office")),
            GmailLabelOp::Update(named("Job"))
        ]
    );
    // The label is gone on the server and its name taken: nothing to show,
    // and the Retry still works.
    finish_label(&store, &label_done(None));
    fail_label(&store);
    list_labels(&store, &[("Label_2", "Job")]);
    assert_eq!(store.retry_failed_ops(None).unwrap().op_ids.len(), 1);
    assert_eq!(labels(&store).len(), 1);
}

#[test]
fn a_done_label_change_replaces_the_failed_ones_of_its_label() {
    let store = labelled_store();
    queue_label(&store, "Label_1", GmailLabelOp::Update(named("Office")));
    fail_label(&store);
    // A creation and a change of the new label fail; the change is the one
    // that reaches the server (as a creation).
    let local = queue_label(&store, "", GmailLabelOp::Create(named("Tarvel")));
    fail_label(&store);
    queue_label(
        &store,
        local.as_str(),
        GmailLabelOp::Update(named("Travel")),
    );
    finish_label(&store, &label_done(Some("Label_9")));
    assert_eq!(counts(&store), (0, 1), "the failed creation is replaced");
    assert!(labels(&store).contains(&("Label_9".into(), "Travel".into(), GmailLabelSync::Synced)));
    queue_label(&store, "Label_1", GmailLabelOp::Update(named("Job")));
    finish_label(&store, &label_done(None));
    assert_eq!(counts(&store), (0, 0));
}

#[test]
fn a_failed_new_label_the_server_has_by_now_is_that_label() {
    let store = labelled_store();
    queue_label(&store, "", GmailLabelOp::Create(named("Travel")));
    fail_label(&store);
    list_labels(&store, &[("Label_1", "Work"), ("Label_7", "Travel")]);
    assert_eq!(
        labels(&store),
        [
            ("Label_7".into(), "Travel".into(), GmailLabelSync::Synced),
            ("Label_1".into(), "Work".into(), GmailLabelSync::Synced)
        ]
    );
    // Dismissing the creation keeps the server's label.
    store.dismiss_failed_ops(None).unwrap();
    assert_eq!(labels(&store).len(), 2);
}

// --- Exchange writes --------------------------------------------------------

fn category(name: &str) -> ExchangeCategorySettings {
    ExchangeCategorySettings::named(name)
}

fn queue_exchange(store: &Store, op: &ExchangeOp) {
    store.enqueue_exchange_op(&account(), op).unwrap();
}

fn finish_exchange(store: &Store, outcome: &ExchangeOpOutcome) {
    let op = store.pending_exchange_ops(&account()).unwrap().remove(0);
    assert_eq!(op.attempts, 0, "a Retry starts over");
    store.finish_exchange_op(op.id, outcome).unwrap();
}

fn fail_exchange(store: &Store) {
    finish_exchange(store, &ExchangeOpOutcome::Failed(refused()));
}

fn exchange_done(server_id: Option<&str>) -> ExchangeOpOutcome {
    ExchangeOpOutcome::Done {
        server_id: server_id.map(str::to_owned),
    }
}

fn categories(store: &Store) -> Vec<(String, ExchangeSync)> {
    store
        .exchange_category_records(&account())
        .unwrap()
        .into_iter()
        .map(|c| (c.name, c.sync))
        .collect()
}

fn list_categories(store: &Store, on_server: &[(&str, &str)]) {
    let records: Vec<ExchangeCategoryRecord> = on_server
        .iter()
        .map(|(id, name)| ExchangeCategoryRecord {
            id: (*id).into(),
            name: (*name).into(),
            color: CategoryColor::Preset0,
            sync: ExchangeSync::Synced,
        })
        .collect();
    store
        .replace_exchange_categories(&account(), &records)
        .unwrap();
}

#[test]
fn a_failed_exchange_write_is_retried_and_dismissed() {
    fails_retries_and_is_dismissed(
        WriteQueue::Exchange,
        |s| {
            queue_exchange(
                s,
                &ExchangeOp::SetAutomaticReplies {
                    settings: AutomaticRepliesSettings::default(),
                },
            );
        },
        fail_exchange,
        |s| finish_exchange(s, &exchange_done(None)),
    );
}

#[test]
fn a_retried_category_shows_again() {
    let store = seeded_store();
    list_categories(&store, &[("c-red", "Red")]);
    let red = ("Red".to_owned(), ExchangeSync::Synced);
    let green = ("Green".to_owned(), ExchangeSync::Pending);
    queue_exchange(
        &store,
        &ExchangeOp::CreateCategory {
            settings: category("Green"),
        },
    );
    fail_exchange(&store);
    assert_eq!(categories(&store), std::slice::from_ref(&red));
    store.retry_failed_ops(None).unwrap();
    assert_eq!(categories(&store), [green, red.clone()]);
    finish_exchange(&store, &exchange_done(Some("c-green")));
    assert_eq!(categories(&store)[0].1, ExchangeSync::Synced);

    // A rename the settings read took back is shown again; dismissed, the
    // next read takes it back for good.
    let rename = ExchangeOp::UpdateCategory {
        category_id: "c-red".into(),
        settings: category("Crimson"),
    };
    let on_server = [("c-red", "Red"), ("c-green", "Green")];
    queue_exchange(&store, &rename);
    fail_exchange(&store);
    list_categories(&store, &on_server);
    assert!(categories(&store).contains(&red));
    store.retry_failed_ops(None).unwrap();
    assert_eq!(
        categories(&store)[0],
        ("Crimson".into(), ExchangeSync::Pending)
    );
    fail_exchange(&store);
    store.dismiss_failed_ops(None).unwrap();
    list_categories(&store, &on_server);
    assert_eq!(categories(&store)[1], red);

    // The name is taken by now: nothing to show, and the Retry still works.
    queue_exchange(&store, &rename);
    fail_exchange(&store);
    list_categories(&store, &[("c-red", "Red"), ("c-9", "Crimson")]);
    assert_eq!(store.retry_failed_ops(None).unwrap().op_ids.len(), 1);
    assert!(categories(&store).contains(&red));
}

#[test]
fn a_done_exchange_write_replaces_the_failed_ones_of_its_target() {
    let store = seeded_store();
    list_categories(&store, &[("c-red", "Red")]);
    let rename = |name: &str| ExchangeOp::UpdateCategory {
        category_id: "c-red".into(),
        settings: category(name),
    };
    let create = |name: &str| ExchangeOp::CreateCategory {
        settings: category(name),
    };
    let replies = |text: &str| ExchangeOp::SetAutomaticReplies {
        settings: AutomaticRepliesSettings {
            internal_reply: text.into(),
            ..AutomaticRepliesSettings::default()
        },
    };
    for op in [
        rename("Crimson"),
        create("Green"),
        create("Blue"),
        replies("old"),
        ExchangeOp::DeleteRule {
            server_rule_id: "r1".into(),
        },
        ExchangeOp::DeleteRule {
            server_rule_id: "r2".into(),
        },
    ] {
        queue_exchange(&store, &op);
        fail_exchange(&store);
    }
    assert_eq!(counts(&store), (0, 6));
    for (op, server_id) in [
        (rename("Scarlet"), Some("c-scarlet")),
        (create("green"), Some("c-green")),
        (replies("new"), None),
        (
            ExchangeOp::DeleteRule {
                server_rule_id: "r1".into(),
            },
            None,
        ),
    ] {
        queue_exchange(&store, &op);
        finish_exchange(&store, &exchange_done(server_id));
    }
    store.retry_failed_ops(None).unwrap();
    let left: Vec<ExchangeOp> = store
        .pending_exchange_ops(&account())
        .unwrap()
        .into_iter()
        .map(|op| op.op)
        .collect();
    assert_eq!(
        left,
        [
            create("Blue"),
            ExchangeOp::DeleteRule {
                server_rule_id: "r2".into()
            }
        ]
    );
}

/// Where the messages are shown: Focused, Other or neither.
fn shown(store: &Store, ids: &[&str]) -> Vec<Option<InferenceClassification>> {
    ids.iter()
        .map(|id| {
            store
                .exchange_item(&(*id).into())
                .unwrap()
                .and_then(|item| item.inference)
        })
        .collect()
}

#[test]
fn a_failed_move_between_focused_and_other_goes_back() {
    use InferenceClassification::{Focused, Other};
    let store = seeded_store();
    let ids = ["m1", "m2", "m3"];
    for id in ids {
        store
            .upsert_message(&message(id, "a1", "inbox", "2026-01-01T00:00:00Z"))
            .unwrap();
        store
            .set_exchange_item(
                &id.into(),
                &ExchangeItemRecord {
                    inference: Some(Focused),
                    ..ExchangeItemRecord::default()
                },
            )
            .unwrap();
    }
    let classify = |ids: &[&str], classification| ExchangeOp::Classify {
        message_ids: ids.iter().map(|id| (*id).into()).collect(),
        classification,
        always: false,
        previous: std::collections::BTreeMap::new(),
    };
    queue_exchange(&store, &classify(&ids, Other));
    assert_eq!(shown(&store, &ids), [Some(Other); 3]);
    fail_exchange(&store);
    assert_eq!(shown(&store, &ids), [Some(Focused); 3]);

    // One is moved again, one is deleted: Retry is about the rest.
    queue_exchange(&store, &classify(&["m1"], Focused));
    finish_exchange(&store, &exchange_done(None));
    store.delete_message(&"m3".into()).unwrap();
    assert_eq!(store.retry_failed_ops(None).unwrap().op_ids.len(), 1);
    assert_eq!(shown(&store, &ids[..2]), [Some(Focused), Some(Other)]);
    let ExchangeOp::Classify { message_ids, .. } =
        store.pending_exchange_ops(&account()).unwrap().remove(0).op
    else {
        panic!("a move between Focused and Other")
    };
    assert_eq!(message_ids, ["m2".into()]);
    fail_exchange(&store);
    assert_eq!(shown(&store, &ids[..2]), [Some(Focused); 2]);

    // Two that wait and fail: back to what the server has, not to what the
    // first one wanted.
    store.dismiss_failed_ops(None).unwrap();
    queue_exchange(&store, &classify(&["m1"], Other));
    queue_exchange(&store, &classify(&["m1"], Focused));
    queue_exchange(&store, &classify(&["m1"], Other));
    for _ in 0..3 {
        fail_exchange(&store);
    }
    assert_eq!(shown(&store, &["m1"]), [Some(Focused)]);
}

// --- All queues -------------------------------------------------------------

#[test]
fn retry_and_dismiss_act_on_every_queue() {
    let store = labelled_store();
    let queue_and_fail = |category_name: &str| {
        queue_folder(&store, &create_folder("Receipts"));
        finish_folder(&store, &FolderOpOutcome::Failed(refused()));
        queue_label(&store, "Label_1", GmailLabelOp::Update(named("Office")));
        fail_label(&store);
        queue_exchange(
            &store,
            &ExchangeOp::CreateCategory {
                settings: category(category_name),
            },
        );
        fail_exchange(&store);
    };
    queue_and_fail("Green");
    assert_eq!(counts(&store), (0, 3));
    let queues = [
        (account(), WriteQueue::Folder),
        (account(), WriteQueue::GmailLabel),
        (account(), WriteQueue::Exchange),
    ];
    let retried = store.retry_failed_ops(None).unwrap();
    assert_eq!(retried.queues, queues);
    assert_eq!(retried.op_ids.len(), 3);
    assert_eq!(counts(&store), (3, 0));
    finish_folder(&store, &FolderOpOutcome::Done);
    finish_label(&store, &label_done(None));
    finish_exchange(&store, &exchange_done(Some("c-green")));
    assert_eq!(counts(&store), (0, 0));
    queue_and_fail("Blue");
    let dismissed = store.dismiss_failed_ops(None).unwrap();
    assert_eq!((dismissed.count, dismissed.queues.len()), (3, 3));
    assert_eq!(store.failed_writes(None).unwrap(), []);
}
