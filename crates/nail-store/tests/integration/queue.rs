//! Operation queue: local apply, ordering, retry and crash recovery.

use std::collections::VecDeque;
use std::future::Future;
use std::sync::Mutex;
use std::time::Duration;

use crate::common::{account, folder, message, seeded_store};
use nail_api::{FolderId, FolderRole, MessageId, WriteQueue};
use nail_store::{
    CopyAttempt, Error, FlagChange, OpId, OpState, Operation, QueuedOp, ReplayOutcome,
    ReplayPolicy, Replayer, RetriedOps, Store,
};
use pretty_assertions::assert_eq;
use serde_json::json;

fn mark_seen(id: &str, seen: bool) -> Operation {
    Operation::UpdateFlags {
        message_id: id.into(),
        change: FlagChange {
            seen: Some(seen),
            ..FlagChange::default()
        },
    }
}

/// The id the protocol shows for a message write.
fn wire_id(id: OpId) -> nail_api::OpId {
    WriteQueue::Message.op_id(id.0)
}

/// Retries one message write; whether it had failed.
fn retried(store: &Store, id: OpId) -> bool {
    let retried = store.retry_failed_op(WriteQueue::Message, id.0).unwrap();
    retried.op_ids == [wire_id(id)]
}

fn add_messages(store: &Store, ids: &[&str]) {
    for id in ids {
        store
            .upsert_message(&message(id, "a1", "inbox", "2026-01-01T00:00:00Z"))
            .unwrap();
    }
}

fn store_with_messages(ids: &[&str]) -> Store {
    let store = seeded_store();
    add_messages(&store, ids);
    store
}

/// A new store file with the account `a1`, its inbox and messages `ids`.
fn store_on_disk(path: &std::path::Path, ids: &[&str]) -> Store {
    let store = Store::open(path).unwrap();
    store.upsert_account(&account("a1")).unwrap();
    store
        .upsert_folder(&folder("inbox", "a1", "INBOX", None, FolderRole::Inbox))
        .unwrap();
    add_messages(&store, ids);
    store
}

/// Records every replayed op and answers from a script (default: Done).
#[derive(Default)]
struct ScriptedReplayer {
    seen: Mutex<Vec<(OpId, u32, MessageId)>>,
    script: Mutex<VecDeque<ReplayOutcome>>,
}

impl ScriptedReplayer {
    fn with_script(outcomes: impl IntoIterator<Item = ReplayOutcome>) -> Self {
        Self {
            script: Mutex::new(outcomes.into_iter().collect()),
            ..Self::default()
        }
    }

    fn replayed_messages(&self) -> Vec<String> {
        let seen = self.seen.lock().unwrap();
        seen.iter().map(|(_, _, m)| m.0.clone()).collect()
    }
}

impl Replayer for ScriptedReplayer {
    fn replay(&self, op: &QueuedOp) -> impl Future<Output = ReplayOutcome> + Send {
        let Operation::UpdateFlags { message_id, .. } = &op.operation else {
            unreachable!("only flag updates exist")
        };
        self.seen
            .lock()
            .unwrap()
            .push((op.id, op.attempts, message_id.clone()));
        let outcome = self
            .script
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(ReplayOutcome::Done);
        async move {
            tokio::task::yield_now().await;
            outcome
        }
    }
}

#[test]
fn enqueue_applies_locally_and_queues() {
    let store = store_with_messages(&["m1"]);
    let enqueued = store.enqueue(&mark_seen("m1", true)).unwrap();

    assert_eq!(enqueued.changed_folders, [FolderId::from("inbox")]);
    assert_eq!(enqueued.op.state, OpState::Pending);
    assert_eq!(enqueued.op.attempts, 0);
    assert_eq!(enqueued.op.account_id, "a1".into());
    assert_eq!(enqueued.op.operation, mark_seen("m1", true));
    assert!(enqueued.op.created_at.ends_with('Z'));

    // Applied locally at once.
    let m = store.get_message(&"m1".into()).unwrap();
    assert!(m.summary.flags.seen);
    assert_eq!(store.get_folder(&"inbox".into()).unwrap().unread, 0);
    // Other flags untouched.
    assert!(!m.summary.flags.flagged);

    assert_eq!(store.pending_op_count().unwrap(), 1);
    assert_eq!(store.get_op(enqueued.op.id).unwrap(), enqueued.op);
}

#[test]
fn failed_local_apply_queues_nothing() {
    let store = store_with_messages(&["m1"]);
    assert!(
        store
            .enqueue(&mark_seen("missing", true))
            .unwrap_err()
            .is_not_found()
    );
    let empty = Operation::UpdateFlags {
        message_id: "m1".into(),
        change: FlagChange::default(),
    };
    assert!(matches!(store.enqueue(&empty), Err(Error::InvalidData(_))));
    assert_eq!(store.list_ops(None).unwrap().len(), 0);
    assert!(store.get_op(OpId(1)).unwrap_err().is_not_found());
}

#[test]
fn payload_json_is_stable() {
    // The payload is persisted; its shape must not change silently.
    let op = Operation::UpdateFlags {
        message_id: "m1".into(),
        change: FlagChange {
            seen: Some(true),
            flagged: Some(false),
            ..FlagChange::default()
        },
    };
    assert_eq!(
        serde_json::to_value(&op).unwrap(),
        json!({"type": "update_flags", "message_id": "m1", "change": {"seen": true, "flagged": false}})
    );
    assert_eq!(op.kind(), "update_flags");
    let back: Operation = serde_json::from_value(json!({
        "type": "update_flags", "message_id": "m1", "change": {"draft": true}
    }))
    .unwrap();
    assert_eq!(
        back,
        Operation::UpdateFlags {
            message_id: "m1".into(),
            change: FlagChange {
                draft: Some(true),
                ..FlagChange::default()
            }
        }
    );
}

#[tokio::test]
async fn replay_runs_in_enqueue_order() {
    let store = store_with_messages(&["m1", "m2", "m3"]);
    let ids: Vec<OpId> = ["m3", "m1", "m2", "m1"]
        .iter()
        .enumerate()
        .map(|(i, m)| store.enqueue(&mark_seen(m, i % 2 == 0)).unwrap().op.id)
        .collect();

    let replayer = ScriptedReplayer::default();
    let report = store
        .replay_pending(&replayer, ReplayPolicy::default())
        .await
        .unwrap();

    assert_eq!(report.done, ids);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(report.deferred.is_empty(), "{:?}", report.deferred);
    assert_eq!(replayer.replayed_messages(), ["m3", "m1", "m2", "m1"]);
    assert_eq!(store.pending_op_count().unwrap(), 0);
    let done = store.list_ops(Some(OpState::Done)).unwrap();
    assert_eq!(done.iter().map(|o| o.id).collect::<Vec<_>>(), ids);
    assert!(done.iter().all(|o| o.attempts == 1));

    // Nothing left: a second pass replays nothing.
    let again = store
        .replay_pending(&replayer, ReplayPolicy::default())
        .await
        .unwrap();
    assert!(again.done.is_empty(), "{:?}", again.done);

    assert_eq!(store.purge_done_ops().unwrap(), 4);
    assert_eq!(store.list_ops(None).unwrap().len(), 0);
}

/// A store with two queued "mark seen" operations (`m1`, then `m2`).
fn two_queued_ops() -> (Store, OpId, OpId) {
    let store = store_with_messages(&["m1", "m2"]);
    let first = store.enqueue(&mark_seen("m1", true)).unwrap().op.id;
    let second = store.enqueue(&mark_seen("m2", true)).unwrap().op.id;
    (store, first, second)
}

#[tokio::test]
async fn retry_stops_the_pass_and_keeps_order() {
    let (store, first, second) = two_queued_ops();

    let replayer = ScriptedReplayer::with_script([ReplayOutcome::Retry("offline".into())]);
    let report = store
        .replay_pending(&replayer, ReplayPolicy::default())
        .await
        .unwrap();
    assert_eq!(report.deferred, [first]);
    assert!(report.done.is_empty(), "{:?}", report.done);
    assert_eq!(
        replayer.replayed_messages(),
        ["m1"],
        "m2 must not overtake m1"
    );

    let op = store.get_op(first).unwrap();
    assert_eq!(op.state, OpState::Pending);
    assert_eq!(op.attempts, 1);
    assert_eq!(op.last_error.as_deref(), Some("offline"));

    // Next pass: both go through, the first one on its second attempt.
    let report = store
        .replay_pending(&replayer, ReplayPolicy::default())
        .await
        .unwrap();
    assert_eq!(report.done, [first, second]);
    let seen = replayer.seen.lock().unwrap().clone();
    assert_eq!(seen[1], (first, 2, "m1".into()));
    assert_eq!(seen[2], (second, 1, "m2".into()));
}

#[tokio::test]
async fn permanent_failure_and_attempt_limit() {
    let store = store_with_messages(&["m1", "m2", "m3"]);
    let a = store.enqueue(&mark_seen("m1", true)).unwrap().op.id;
    let b = store.enqueue(&mark_seen("m2", true)).unwrap().op.id;
    let c = store.enqueue(&mark_seen("m3", true)).unwrap().op.id;

    let replayer = ScriptedReplayer::with_script([
        ReplayOutcome::Fail("no such message on server".into()),
        ReplayOutcome::Retry("timeout".into()),
        ReplayOutcome::Retry("timeout".into()),
    ]);
    let policy = ReplayPolicy { max_attempts: 2 };

    // Pass 1: a fails permanently, the pass continues; b is deferred.
    let report = store.replay_pending(&replayer, policy).await.unwrap();
    assert_eq!(report.failed, [a]);
    assert_eq!(report.deferred, [b]);
    // Pass 2: b reaches the limit and fails; c proceeds.
    let report = store.replay_pending(&replayer, policy).await.unwrap();
    assert_eq!(report.failed, [b]);
    assert_eq!(report.done, [c]);

    let failed = store.list_ops(Some(OpState::Failed)).unwrap();
    assert_eq!(failed.len(), 2);
    assert_eq!(
        failed[0].last_error.as_deref(),
        Some("no such message on server")
    );
    assert_eq!(failed[1].attempts, 2);
    // A failed op stays applied locally (the next sync corrects it).
    assert!(store.get_message(&"m1".into()).unwrap().summary.flags.seen);

    // Manual retry.
    assert!(retried(&store, a));
    assert!(!retried(&store, c), "only failed ops can be retried");
    let op = store.get_op(a).unwrap();
    assert_eq!((op.state, op.attempts), (OpState::Pending, 0));
    let report = store.replay_pending(&replayer, policy).await.unwrap();
    assert_eq!(report.done, [a]);
}

/// A replayer that never finishes, to simulate a crash mid-replay.
struct Hanging;

impl Replayer for Hanging {
    fn replay(&self, _op: &QueuedOp) -> impl Future<Output = ReplayOutcome> + Send {
        std::future::pending()
    }
}

/// Drives `pass` (replaying with [`Hanging`]) until `op` is on the wire.
/// Waiting for the state instead of a fixed time keeps the tests reliable
/// on a busy machine, where the claim can take longer than any fixed wait.
async fn until_in_flight<F: Future + Unpin>(store: &Store, op: OpId, pass: &mut F) {
    for _ in 0..500 {
        assert!(
            tokio::time::timeout(Duration::from_millis(20), &mut *pass)
                .await
                .is_err(),
            "a pass with a hanging replayer never ends"
        );
        if store.get_op(op).unwrap().state == OpState::InFlight {
            return;
        }
    }
    panic!("the op was never claimed");
}

#[tokio::test]
async fn in_flight_ops_are_recovered_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(nail_store::DB_FILE_NAME);
    let (first, second) = {
        let store = store_on_disk(&path, &["m1", "m2"]);
        let first = store.enqueue(&mark_seen("m1", true)).unwrap().op.id;
        let second = store.enqueue(&mark_seen("m2", true)).unwrap().op.id;

        // "Crash" while the first op is on the wire: the pass never ends and
        // no destructor runs (unlike a cancellation, see below).
        let mut pass = Box::pin(store.replay_pending(&Hanging, ReplayPolicy::default()));
        until_in_flight(&store, first, &mut pass).await;
        std::mem::forget(pass);
        (first, second)
    };

    // Restart: the interrupted op is pending again, local changes survived.
    let store = Store::open(&path).unwrap();
    let op = store.get_op(first).unwrap();
    assert_eq!((op.state, op.attempts), (OpState::Pending, 1));
    assert_eq!(store.pending_op_count().unwrap(), 2);
    assert!(store.get_message(&"m1".into()).unwrap().summary.flags.seen);

    let replayer = ScriptedReplayer::default();
    let report = store
        .replay_pending(&replayer, ReplayPolicy::default())
        .await
        .unwrap();
    assert_eq!(report.done, [first, second]);
    assert_eq!(store.get_op(first).unwrap().attempts, 2);
}

/// Regression: a cancelled pass (task aborted, shutdown) left the claimed op
/// `in_flight` until the next restart, so it was never replayed.
#[tokio::test]
async fn a_cancelled_pass_puts_the_op_back() {
    let (store, first, second) = two_queued_ops();

    let mut pass = Box::pin(store.replay_pending(&Hanging, ReplayPolicy::default()));
    until_in_flight(&store, first, &mut pass).await;
    // Cancelled: the pass is dropped while the op is on the wire.
    drop(pass);
    let op = store.get_op(first).unwrap();
    assert_eq!((op.state, op.attempts), (OpState::Pending, 1));
    assert_eq!(store.pending_op_count().unwrap(), 2);

    // The next pass (no restart) replays it, in order.
    let replayer = ScriptedReplayer::default();
    let report = store
        .replay_pending(&replayer, ReplayPolicy::default())
        .await
        .unwrap();
    assert_eq!(report.done, [first, second]);
}

/// Regression (R11): a pass dropped while its claim still ran on the blocking
/// pool left the claimed op `in_flight`, because the guard that puts ops
/// back did not exist yet. Dropped at many points, it never leaves one.
#[tokio::test]
async fn a_pass_cancelled_during_its_claim_leaves_nothing_in_flight() {
    let (store, first, second) = two_queued_ops();
    for round in 0..200_u64 {
        let mut pass = Box::pin(store.replay_pending(&Hanging, ReplayPolicy::default()));
        let wait = Duration::from_micros(round % 50 * 20);
        assert!(tokio::time::timeout(wait, &mut pass).await.is_err());
        drop(pass);
        for op in [first, second] {
            assert_eq!(
                store.get_op(op).unwrap().state,
                OpState::Pending,
                "round {round}"
            );
        }
    }
}

#[tokio::test]
async fn concurrent_passes_do_not_replay_twice() {
    let store = store_with_messages(&["m1", "m2", "m3", "m4"]);
    for id in ["m1", "m2", "m3", "m4"] {
        store.enqueue(&mark_seen(id, true)).unwrap();
    }
    let replayer = ScriptedReplayer::default();
    let (r1, r2) = tokio::join!(
        store.replay_pending(&replayer, ReplayPolicy::default()),
        store.replay_pending(&replayer, ReplayPolicy::default()),
    );
    assert_eq!(r1.unwrap().done.len() + r2.unwrap().done.len(), 4);
    assert_eq!(replayer.replayed_messages(), ["m1", "m2", "m3", "m4"]);
}

/// Enqueues a follow-up operation while replaying the first one.
struct Chaining {
    store: Store,
    replayed: Mutex<Vec<OpId>>,
}

impl Replayer for Chaining {
    fn replay(&self, op: &QueuedOp) -> impl Future<Output = ReplayOutcome> + Send {
        let mut replayed = self.replayed.lock().unwrap();
        if replayed.is_empty() {
            self.store.enqueue(&mark_seen("m2", true)).unwrap();
        }
        replayed.push(op.id);
        std::future::ready(ReplayOutcome::Done)
    }
}

#[tokio::test]
async fn ops_enqueued_during_a_pass_are_replayed_in_it() {
    let store = store_with_messages(&["m1", "m2"]);
    store.enqueue(&mark_seen("m1", true)).unwrap();
    let replayer = Chaining {
        store: store.clone(),
        replayed: Mutex::default(),
    };
    let report = store
        .replay_pending(&replayer, ReplayPolicy::default())
        .await
        .unwrap();
    assert_eq!(report.done.len(), 2);
}

#[test]
fn deleting_an_account_drops_its_queue() {
    let store = store_with_messages(&["m1"]);
    store.enqueue(&mark_seen("m1", true)).unwrap();
    store.delete_account(&"a1".into()).unwrap();
    assert_eq!(store.list_ops(None).unwrap().len(), 0);
}

#[tokio::test]
async fn queue_counts_retry_and_dismiss_failed_ops() {
    let store = store_with_messages(&["m1", "m2", "m3"]);
    assert_eq!(store.write_queue_counts().unwrap(), []);
    assert_eq!(store.newest_failed_write().unwrap(), None);
    let a = store.enqueue(&mark_seen("m1", true)).unwrap().op.id;
    let b = store.enqueue(&mark_seen("m2", true)).unwrap().op.id;
    store.enqueue(&mark_seen("m3", true)).unwrap();

    let counts = store.write_queue_counts().unwrap();
    assert_eq!(counts.len(), 1);
    assert_eq!(counts[0].account_id, "a1".into());
    assert_eq!(
        (counts[0].pending, counts[0].in_flight, counts[0].failed),
        (3, 0, 0)
    );

    // a and b fail permanently, the third is replayed.
    let replayer = ScriptedReplayer::with_script([
        ReplayOutcome::Fail("gone".into()),
        ReplayOutcome::Fail("gone too".into()),
    ]);
    store
        .replay_pending(&replayer, ReplayPolicy::default())
        .await
        .unwrap();
    let counts = store.write_queue_counts().unwrap();
    assert_eq!(
        (counts[0].pending, counts[0].in_flight, counts[0].failed),
        (0, 0, 2)
    );
    let newest = store.newest_failed_write().unwrap().unwrap();
    assert_eq!(
        newest.op_id,
        wire_id(b),
        "the same second: the higher id is newer"
    );
    assert_eq!(newest.message.as_deref(), Some("gone too"));

    // Another account's filter leaves them alone.
    assert_eq!(
        store.retry_failed_ops(Some(&"other".into())).unwrap(),
        RetriedOps::default()
    );
    let retried = store.retry_failed_ops(Some(&"a1".into())).unwrap();
    assert_eq!(retried.op_ids, [wire_id(a), wire_id(b)]);
    assert_eq!(retried.queues, [("a1".into(), WriteQueue::Message)]);
    let counts = store.write_queue_counts().unwrap();
    assert_eq!((counts[0].pending, counts[0].failed), (2, 0));
    assert_eq!(store.retry_failed_ops(None).unwrap(), RetriedOps::default());

    let replayer = ScriptedReplayer::with_script([ReplayOutcome::Fail("again".into())]);
    store
        .replay_pending(&replayer, ReplayPolicy::default())
        .await
        .unwrap();
    assert_eq!(store.dismiss_failed_ops(None).unwrap().count, 1);
    assert_eq!(store.write_queue_counts().unwrap(), []);
    assert_eq!(store.newest_failed_write().unwrap(), None);
}

/// ADR 0230: a failed write keeps its error class and user-facing text
/// (schema v22); a later attempt's error replaces all three, success keeps
/// them.
#[tokio::test]
async fn a_failure_keeps_its_class_and_text() {
    let store = store_with_messages(&["m1", "m2"]);
    let a = store.enqueue(&mark_seen("m1", true)).unwrap().op.id;
    let b = store.enqueue(&mark_seen("m2", true)).unwrap().op.id;
    let localized = nail_api::LocalizedMessage::new("error-not-found");
    let replayer = ScriptedReplayer::with_script([ReplayOutcome::Retry(nail_store::OpError::new(
        nail_api::ErrorCode::Network,
        "offline",
    ))]);
    store
        .replay_pending(&replayer, ReplayPolicy::default())
        .await
        .unwrap();
    let op = store.get_op(a).unwrap();
    assert_eq!(op.state, OpState::Pending);
    assert_eq!(op.error_code, Some(nail_api::ErrorCode::Network));
    assert_eq!(op.last_error.as_deref(), Some("offline"));

    let replayer = ScriptedReplayer::with_script([ReplayOutcome::Fail(nail_store::OpError {
        code: nail_api::ErrorCode::NotFound,
        localized: Some(localized.clone()),
        message: "gone".into(),
    })]);
    store
        .replay_pending(&replayer, ReplayPolicy::default())
        .await
        .unwrap();
    let failed = store.newest_failed_write().unwrap().unwrap();
    assert_eq!(failed.op_id, wire_id(a));
    assert_eq!(
        (failed.code, failed.localized, failed.message),
        (
            nail_api::ErrorCode::NotFound,
            Some(localized),
            Some("gone".into())
        )
    );
    // b succeeded: nothing recorded; a text-only error is `internal`.
    assert_eq!(store.get_op(b).unwrap().error_code, None);
    assert_eq!(
        nail_store::OpError::from("text only").code,
        nail_api::ErrorCode::Internal
    );
}

/// ADR 0230: waiting folder changes count in the summary as pending.
#[test]
fn write_queue_counts_include_folder_changes() {
    let store = store_with_messages(&["m1"]);
    store.enqueue(&mark_seen("m1", true)).unwrap();
    store
        .enqueue_folder_op(
            &"a1".into(),
            &nail_store::FolderOp::Create {
                parent_id: None,
                name: "Receipts".into(),
            },
        )
        .unwrap();
    let counts = store.write_queue_counts().unwrap();
    assert_eq!(counts.len(), 1);
    assert_eq!(
        (counts[0].pending, counts[0].in_flight, counts[0].failed),
        (2, 0, 0)
    );
}

/// ADR 0285: what a move recorded before it filed a copy stays through a
/// retry by the user and a restart; replacing the operation drops it.
#[tokio::test]
async fn a_copy_attempt_stays_until_the_operation_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(nail_store::DB_FILE_NAME);
    let attempt = CopyAttempt::Imap {
        uid_validity: 7,
        uid_next: 42,
    };
    let id = {
        let store = store_on_disk(&path, &["m1"]);
        let id = store.enqueue(&mark_seen("m1", true)).unwrap().op.id;
        assert_eq!(store.get_op(id).unwrap().copy_attempt, None);
        assert!(store.record_copy_attempt(id, &attempt).unwrap());
        let replayer = ScriptedReplayer::with_script([ReplayOutcome::Fail("lost".into())]);
        store
            .replay_pending(&replayer, ReplayPolicy::default())
            .await
            .unwrap();
        // Only an operation that waits can record one.
        let late = CopyAttempt::Api {
            baseline: "9001".into(),
        };
        assert!(!store.record_copy_attempt(id, &late).unwrap());
        id
    };
    let store = Store::open(&path).unwrap();
    assert_eq!(store.retry_failed_ops(None).unwrap().op_ids, [wire_id(id)]);
    let op = store.get_op(id).unwrap();
    assert_eq!((op.attempts, op.copy_attempt), (0, Some(attempt)));
    assert!(store.update_op(id, &mark_seen("m1", false)).unwrap());
    assert_eq!(store.get_op(id).unwrap().copy_attempt, None);
}

/// ADR 0285: failures of every queue read alike, the newest first.
#[tokio::test]
async fn failed_writes_of_every_queue() {
    use nail_api::{AccountId, ErrorCode};
    use nail_store::{FolderOp, FolderOpOutcome, OpError};

    let store = store_with_messages(&["m1"]);
    let account: AccountId = "a1".into();
    let refused = OpError {
        code: ErrorCode::Conflict,
        localized: Some(nail_api::LocalizedMessage::new("folder-issue-name-taken")),
        message: "taken".into(),
    };
    store.enqueue(&mark_seen("m1", true)).unwrap();
    let replayer = ScriptedReplayer::with_script([ReplayOutcome::Fail("gone".into())]);
    store
        .replay_pending(&replayer, ReplayPolicy::default())
        .await
        .unwrap();
    let folder = store
        .enqueue_folder_op(
            &account,
            &FolderOp::Create {
                parent_id: None,
                name: "Receipts".into(),
            },
        )
        .unwrap();
    // Still waiting: not a failure.
    store
        .finish_folder_op(folder, &FolderOpOutcome::Retry(refused.clone()))
        .unwrap();
    assert_eq!(store.failed_writes(None).unwrap().len(), 1);
    std::thread::sleep(Duration::from_millis(5));
    store
        .finish_folder_op(folder, &FolderOpOutcome::Failed(refused.clone()))
        .unwrap();

    let failed = store.failed_writes(Some(&account)).unwrap();
    let queues: Vec<WriteQueue> = failed.iter().map(|f| f.queue).collect();
    assert_eq!(queues, [WriteQueue::Folder, WriteQueue::Message]);
    assert_eq!(failed[0].op_id, WriteQueue::Folder.op_id(folder));
    assert_eq!(
        (failed[0].code, &failed[0].localized),
        (refused.code, &refused.localized)
    );
    assert_eq!(failed[0].message.as_deref(), Some("taken"));
    assert_eq!(failed[1].code, ErrorCode::Internal, "only a text");
    assert_eq!(store.failed_writes(Some(&"other".into())).unwrap(), []);
}

/// Stores message `id` in the inbox with UID 7 and Message-ID
/// `<id@example.org>`.
fn synced_in_inbox(store: &Store, id: &str) {
    let mut row = nail_store::SyncedMessage {
        message: message(id, "a1", "inbox", "2026-01-01T00:00:00Z"),
        meta: Some(nail_store::MessageMeta {
            message_id: Some(format!("<{id}@example.org>")),
            ..nail_store::MessageMeta::default()
        }),
    };
    row.message.uid = Some(7);
    store.merge_messages(&[row]).unwrap();
}

fn move_to_archive(id: &str) -> Operation {
    Operation::MoveMessage {
        message_id: id.into(),
        target_folder_id: "archive".into(),
        source: None,
    }
}

/// ADR 0230: a move out of a folder that waits for replay or failed holds
/// the message's Message-ID back, until it is replayed or dismissed.
#[tokio::test]
async fn a_waiting_or_failed_move_out_holds_the_message_id() {
    let store = seeded_store();
    synced_in_inbox(&store, "m1");
    let inbox = FolderId::from("inbox");
    let archive = FolderId::from("archive");
    assert!(store.held_move_outs(&inbox).unwrap().is_empty());
    store.enqueue(&move_to_archive("m1")).unwrap();
    let held = store.held_move_outs(&inbox).unwrap();
    assert_eq!(held.into_iter().collect::<Vec<_>>(), ["m1@example.org"]);
    assert!(store.held_move_outs(&archive).unwrap().is_empty());
    fail_waiting(&store).await;
    assert_eq!(store.held_move_outs(&inbox).unwrap().len(), 1, "failed");
    store.retry_failed_ops(None).unwrap();
    store
        .replay_pending(&AllDone, ReplayPolicy::default())
        .await
        .unwrap();
    assert!(store.held_move_outs(&inbox).unwrap().is_empty(), "replayed");
}

/// Review of ADR 0230: dismissing a failed move puts the row back where
/// the server still has it (source folder, UID); the folders are reported.
#[tokio::test]
async fn dismissing_a_failed_move_puts_the_row_back() {
    let store = seeded_store();
    synced_in_inbox(&store, "m1");
    store.enqueue(&move_to_archive("m1")).unwrap();
    let moved = store.get_message(&"m1".into()).unwrap();
    assert_eq!(
        (moved.summary.folder_id.as_str(), moved.uid),
        ("archive", None)
    );
    fail_waiting(&store).await;
    let dismissed = store.dismiss_failed_ops(None).unwrap();
    assert_eq!(dismissed.count, 1);
    assert_eq!(
        dismissed.folders,
        [FolderId::from("archive"), FolderId::from("inbox")]
    );
    assert_eq!(dismissed.queues, [("a1".into(), WriteQueue::Message)]);
    let back = store.get_message(&"m1".into()).unwrap();
    assert_eq!(
        (back.summary.folder_id.as_str(), back.uid),
        ("inbox", Some(7))
    );
    assert_eq!(store.list_ops(None).unwrap().len(), 0);
}

/// The Inbox's UIDs to fetch again now, each with whether a dismissed write
/// left it there.
fn refetched(store: &Store, limit: usize) -> Vec<(u32, bool)> {
    let listed = store.refetch_uids(&"inbox".into(), limit).unwrap();
    listed.into_iter().map(|r| (r.uid, r.dismissed)).collect()
}

/// Review of ADR 0230: dismissing a failed permanent delete (the row is
/// gone) lists the source UID to fetch again; a held-back UID waits.
#[tokio::test]
async fn dismissing_a_failed_delete_lists_the_message_to_fetch_again() {
    let store = seeded_store();
    let inbox = FolderId::from("inbox");
    synced_in_inbox(&store, "m1");
    store
        .enqueue(&Operation::DeleteMessage {
            message_id: "m1".into(),
            permanent: true,
            source: None,
            trash_folder_id: None,
        })
        .unwrap();
    assert!(store.get_message(&"m1".into()).is_err());
    // A sync left another copy out while the delete is held.
    store
        .record_refetch(&inbox, 9, Some("<m1@example.org>"))
        .unwrap();
    assert_eq!(refetched(&store, 10), []);
    fail_waiting(&store).await;
    assert_eq!(refetched(&store, 10), []);
    let dismissed = store.dismiss_failed_ops(Some(&"a1".into())).unwrap();
    assert_eq!(dismissed.count, 1);
    assert_eq!(dismissed.folders, Vec::<FolderId>::new());
    assert_eq!(refetched(&store, 10), [(7, true), (9, false)]);
    assert_eq!(refetched(&store, 1), [(7, true)]);
    assert_eq!(store.remove_refetch(&inbox, &[7]).unwrap(), 1);
    // A UIDVALIDITY reset forgets them.
    store.clear_skipped(&inbox).unwrap();
    assert_eq!(refetched(&store, 10), []);
}

/// Lets every waiting operation fail for good.
async fn fail_waiting(store: &Store) {
    store
        .replay_pending(&AllFail, ReplayPolicy::default())
        .await
        .unwrap();
}

/// Queues `operation` and lets it fail for good.
async fn failed(store: &Store, operation: &Operation) {
    store.enqueue(operation).unwrap();
    fail_waiting(store).await;
}

/// The folder, UID and remote id of a stored message.
fn placed(store: &Store, id: &str) -> (String, Option<u32>, Option<String>) {
    let stored = store.get_message(&id.into()).unwrap();
    (
        stored.summary.folder_id.to_string(),
        stored.uid,
        store.message_remote_id(&id.into()).unwrap(),
    )
}

/// A message of an API account has no UID: its remote id tells that the
/// server still has it at the source.
#[tokio::test]
async fn dismissing_a_failed_move_of_an_api_message_puts_the_row_back() {
    let store = seeded_store();
    let id = MessageId::from("m1");
    store
        .upsert_message(&message("m1", "a1", "inbox", "2026-01-01T00:00:00Z"))
        .unwrap();
    store.set_message_remote_id(&id, Some("r1")).unwrap();
    failed(&store, &move_to_archive("m1")).await;
    assert_eq!(placed(&store, "m1").0, "archive");
    let dismissed = store.dismiss_failed_ops(None).unwrap();
    assert_eq!(
        dismissed.folders,
        [FolderId::from("archive"), FolderId::from("inbox")]
    );
    assert_eq!(dismissed.removed, Vec::<MessageId>::new());
    assert_eq!(
        placed(&store, "m1"),
        ("inbox".into(), None, Some("r1".into()))
    );
}

/// Mail of a local folder (POP3) has neither UID nor remote id, and may be
/// nowhere else: it goes back too.
#[tokio::test]
async fn dismissing_a_failed_move_of_a_local_message_puts_the_row_back() {
    let store = seeded_store();
    store
        .upsert_message(&message("m1", "a1", "inbox", "2026-01-01T00:00:00Z"))
        .unwrap();
    failed(&store, &move_to_archive("m1")).await;
    store.dismiss_failed_ops(None).unwrap();
    assert_eq!(placed(&store, "m1"), ("inbox".into(), None, None));
}

/// The source folder got a new UIDVALIDITY while the move was failed: the
/// sync stores the server's message again, so the moved row goes instead of
/// showing the message twice.
#[tokio::test]
async fn dismissing_a_failed_move_out_of_a_renumbered_folder_leaves_one_row() {
    let store = seeded_store();
    let inbox = FolderId::from("inbox");
    let state = |uidvalidity| nail_store::FolderSyncState {
        uidvalidity: Some(uidvalidity),
        uidnext: Some(8),
        highestmodseq: None,
    };
    store.set_folder_sync_state(&inbox, &state(1)).unwrap();
    synced_in_inbox(&store, "m1");
    failed(&store, &move_to_archive("m1")).await;
    store.set_folder_sync_state(&inbox, &state(2)).unwrap();
    let dismissed = store.dismiss_failed_ops(None).unwrap();
    assert_eq!(dismissed.folders, [FolderId::from("archive")]);
    assert_eq!(dismissed.removed, [MessageId::from("m1")]);
    assert!(store.get_message(&"m1".into()).is_err());
}

/// The copy of a move into another account is filed, only the deletion at
/// the source failed: the copy's row stays and the source's message is
/// fetched again, as both servers have it.
#[tokio::test]
async fn dismissing_the_failed_rest_of_a_move_keeps_the_filed_copy() {
    let store = seeded_store();
    synced_in_inbox(&store, "m1");
    let queued = store.enqueue(&move_to_archive("m1")).unwrap();
    let rest = Operation::DeleteMessage {
        message_id: "m1".into(),
        permanent: true,
        source: queued.op.operation.source().cloned(),
        trash_folder_id: None,
    };
    assert!(store.update_op(queued.op.id, &rest).unwrap());
    fail_waiting(&store).await;
    let dismissed = store.dismiss_failed_ops(None).unwrap();
    assert_eq!(dismissed.count, 1);
    assert_eq!(placed(&store, "m1").0, "archive");
    assert_eq!(refetched(&store, 10), [(7, true)]);
}

/// The target's sync matched the moved row with a message there (it has a
/// UID again): the row stays for that one, and the source's is fetched
/// again.
#[tokio::test]
async fn dismissing_a_move_whose_row_got_another_uid_fetches_the_source_again() {
    let store = seeded_store();
    let id = MessageId::from("m1");
    synced_in_inbox(&store, "m1");
    failed(&store, &move_to_archive("m1")).await;
    store.set_message_uid(&id, Some(3)).unwrap();
    store.dismiss_failed_ops(None).unwrap();
    assert_eq!(placed(&store, "m1"), ("archive".into(), Some(3), None));
    assert_eq!(refetched(&store, 10), [(7, true)]);
}

/// The same for a message of an API account: a refused permanent delete,
/// and the rest of a move whose copy is filed under another id.
#[tokio::test]
async fn dismissing_a_failed_delete_of_an_api_message_lists_its_remote_id() {
    let store = seeded_store();
    let (account, inbox) = (nail_api::AccountId::from("a1"), FolderId::from("inbox"));
    let remote = |id: &str, remote_id| {
        store
            .upsert_message(&message(id, "a1", "inbox", "2026-01-01T00:00:00Z"))
            .unwrap();
        store
            .set_message_remote_id(&id.into(), Some(remote_id))
            .unwrap();
    };
    let delete = |id: &str, source| Operation::DeleteMessage {
        message_id: id.into(),
        permanent: true,
        source,
        trash_folder_id: None,
    };
    remote("m1", "r1");
    store.enqueue(&delete("m1", None)).unwrap();
    remote("m2", "r2");
    let moved = store.enqueue(&move_to_archive("m2")).unwrap();
    store
        .set_message_remote_id(&"m2".into(), Some("filed"))
        .unwrap();
    let rest = delete("m2", moved.op.operation.source().cloned());
    assert!(store.update_op(moved.op.id, &rest).unwrap());
    let held = store.held_remote_ids(&account).unwrap();
    assert_eq!(held, ["r1".to_owned(), "r2".to_owned()].into());
    fail_waiting(&store).await;
    assert_eq!(store.held_remote_ids(&account).unwrap(), held);
    assert_eq!(store.remote_refetches(&account).unwrap(), []);
    store.dismiss_failed_ops(None).unwrap();
    assert_eq!(store.held_remote_ids(&account).unwrap().len(), 0);
    let listed = |id: &str| (inbox.clone(), id.to_owned());
    assert_eq!(
        store.remote_refetches(&account).unwrap(),
        [listed("r1"), listed("r2")]
    );
    assert_eq!(placed(&store, "m2").0, "archive");
    store.remove_remote_refetch(&inbox, "r1").unwrap();
    assert_eq!(store.remote_refetches(&account).unwrap(), [listed("r2")]);
}

/// A sync stored the filed copy as a second row before the move could
/// record its id: the moved row takes the id over, whatever Message-ID the
/// mail has; a second row with waiting writes keeps it.
#[tokio::test]
async fn a_moved_row_takes_the_id_of_its_synced_copy() {
    let store = seeded_store();
    for id in ["m1", "twin"] {
        store
            .upsert_message(&message(id, "a1", "archive", "2026-01-01T00:00:00Z"))
            .unwrap();
    }
    let (moved, twin) = (MessageId::from("m1"), MessageId::from("twin"));
    store.set_message_remote_id(&twin, Some("r1")).unwrap();
    assert_eq!(
        store.claim_remote_id(&moved, "r1").unwrap(),
        Some((FolderId::from("archive"), twin.clone()))
    );
    assert_eq!(placed(&store, "m1").2.as_deref(), Some("r1"));
    assert_eq!(placed(&store, "twin").2, None);
    // Again: nothing to take.
    assert_eq!(store.claim_remote_id(&moved, "r1").unwrap(), None);
    // The user moves the second row.
    store.set_message_remote_id(&twin, Some("r2")).unwrap();
    store
        .enqueue(&Operation::MoveMessage {
            message_id: twin,
            target_folder_id: "inbox".into(),
            source: None,
        })
        .unwrap();
    assert_eq!(store.claim_remote_id(&moved, "r2").unwrap(), None);
    assert_eq!(placed(&store, "twin").2.as_deref(), Some("r2"));
}

/// A folder's reset keeps what a failed move put into it, so Retry and
/// Dismiss still find the message; a failed flag change holds nothing.
#[tokio::test]
async fn clearing_a_folder_keeps_what_a_failed_move_put_there() {
    let store = seeded_store();
    let archive = FolderId::from("archive");
    synced_in_inbox(&store, "m1");
    failed(&store, &move_to_archive("m1")).await;
    store.clear_folder(&archive).unwrap();
    assert_eq!(store.retry_failed_ops(None).unwrap().op_ids.len(), 1);
    assert_eq!(placed(&store, "m1").0, "archive");

    let store = seeded_store();
    synced_in_inbox(&store, "m1");
    failed(&store, &mark_seen("m1", true)).await;
    store.clear_folder(&FolderId::from("inbox")).unwrap();
    assert!(store.get_message(&"m1".into()).is_err());
}

/// Fails every operation permanently.
struct AllFail;

impl Replayer for AllFail {
    fn replay(&self, _op: &QueuedOp) -> impl Future<Output = ReplayOutcome> + Send {
        std::future::ready(ReplayOutcome::Fail("refused".into()))
    }
}

/// Replays every operation successfully.
struct AllDone;

impl Replayer for AllDone {
    fn replay(&self, _op: &QueuedOp) -> impl Future<Output = ReplayOutcome> + Send {
        std::future::ready(ReplayOutcome::Done)
    }
}
