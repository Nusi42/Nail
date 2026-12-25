//! Schema v7 (ADR 0043): body state, snooze, junk classifier data,
//! notification settings and the Sieve state; v8 (ADR 0049): Sieve
//! location and server rules, folder marks, atomic snooze wake.

use crate::common::{folder, message, seeded_store};
use nail_api::accounts::TlsMode;
use nail_api::sieve::{VacationIssue, VacationSettings};
use nail_api::sync::BodyState;
use nail_api::triage::{
    JunkSettings, JunkSource, JunkVerdict, NotificationOverride, NotificationScope,
    NotificationSettings, NotifyFolders, QuietHours, Weekday,
};
use nail_api::{AccountId, ApiError, ErrorCode, FolderId, FolderRole, MessageId};
use nail_store::{
    Error, FlagChange, MCP_SETTINGS_KEY, MessageMeta, Operation, SieveLocation, SieveRecord,
    SieveUpload, SyncedMessage, TrainOutcome, UploadedRule, hash_junk_token, hash_sieve_script,
};
use pretty_assertions::assert_eq;

use nail_api::testing::T0;

fn a1() -> AccountId {
    "a1".into()
}

fn with_messages() -> nail_store::Store {
    let store = seeded_store();
    store
        .merge_messages(&[SyncedMessage {
            message: message("m1", "a1", "inbox", "2026-09-01T10:00:00Z"),
            meta: Some(MessageMeta {
                message_id: Some("one@example.org".into()),
                ..MessageMeta::default()
            }),
        }])
        .unwrap();
    store
        .upsert_message(&message("m2", "a1", "inbox", "2026-09-02T10:00:00Z"))
        .unwrap();
    store
}

#[test]
fn body_state_defaults_to_synced_and_marks_summaries() {
    let store = with_messages();
    let m1 = MessageId::from("m1");
    assert_eq!(store.body_state(&m1).unwrap(), BodyState::Synced);
    assert!(!store.get_message(&m1).unwrap().summary.headers_only);

    let changed = store
        .set_body_state(&[m1.clone(), "missing".into()], BodyState::HeadersOnly)
        .unwrap();
    assert_eq!(changed, 1);
    assert_eq!(store.body_state(&m1).unwrap(), BodyState::HeadersOnly);
    assert!(store.get_message(&m1).unwrap().summary.headers_only);
    let page = store.list_messages(&"inbox".into(), 0, 10).unwrap();
    let flags: Vec<(String, bool)> = page
        .messages
        .iter()
        .map(|m| (m.id.to_string(), m.headers_only))
        .collect();
    assert_eq!(flags, [("m2".into(), false), ("m1".into(), true)]);
    assert_eq!(
        store.headers_only_messages(&"inbox".into(), 10).unwrap(),
        std::slice::from_ref(&m1)
    );

    // A sync update keeps the state; fetching on demand changes it.
    store
        .upsert_message(&message("m1", "a1", "inbox", "2026-09-01T10:00:00Z"))
        .unwrap();
    assert_eq!(store.body_state(&m1).unwrap(), BodyState::HeadersOnly);
    store
        .set_body_state(std::slice::from_ref(&m1), BodyState::OnDemand)
        .unwrap();
    assert!(!store.get_message(&m1).unwrap().summary.headers_only);
    assert!(matches!(
        store.body_state(&"missing".into()),
        Err(Error::NotFound { .. })
    ));
}

#[test]
fn snoozes_are_recorded_listed_and_woken() {
    let store = with_messages();
    let inbox = FolderId::from("inbox");
    let r1 = store.snooze(&"m1".into(), T0 + 3600, &inbox, T0).unwrap();
    assert_eq!(r1.account_id, a1());
    assert_eq!(r1.rfc_message_id.as_deref(), Some("one@example.org"));
    store.snooze(&"m2".into(), T0 + 60, &inbox, T0).unwrap();

    let listed: Vec<String> = store
        .list_snoozed(None)
        .unwrap()
        .iter()
        .map(|r| r.message_id.to_string())
        .collect();
    assert_eq!(listed, ["m2", "m1"]);
    assert!(
        store
            .list_snoozed(Some(&"other".into()))
            .unwrap()
            .is_empty(),
        "{:?}",
        store.list_snoozed(Some(&"other".into())).unwrap()
    );
    assert_eq!(store.next_snooze_wake().unwrap(), Some(T0 + 60));
    assert_eq!(store.due_snoozes(T0 + 59).unwrap(), []);
    let due = store.due_snoozes(T0 + 60).unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].message_id, MessageId::from("m2"));

    // Snoozing again moves the wake time.
    store.snooze(&"m1".into(), T0 + 30, &inbox, T0).unwrap();
    assert_eq!(store.next_snooze_wake().unwrap(), Some(T0 + 30));

    // Rebinding after a resync, then waking.
    assert!(store.rebind_snooze(&"m1".into(), &"m1b".into()).unwrap());
    assert!(!store.rebind_snooze(&"nope".into(), &"x".into()).unwrap());
    let woken = store
        .unsnooze(&["m1b".into(), "m2".into(), "never".into()])
        .unwrap();
    assert_eq!(woken.len(), 2);
    assert_eq!(store.next_snooze_wake().unwrap(), None);

    // Refusals: the past, a foreign folder, an unknown message.
    assert!(matches!(
        store.snooze(&"m1".into(), T0, &inbox, T0),
        Err(Error::InvalidData(_))
    ));
    store.upsert_account(&crate::common::account("a2")).unwrap();
    store
        .upsert_folder(&folder("b-inbox", "a2", "INBOX", None, FolderRole::Inbox))
        .unwrap();
    assert!(matches!(
        store.snooze(&"m1".into(), T0 + 10, &"b-inbox".into(), T0),
        Err(Error::InvalidData(_))
    ));
    assert!(matches!(
        store.snooze(&"zz".into(), T0 + 10, &inbox, T0),
        Err(Error::NotFound { .. })
    ));

    // Deleting the account removes its snoozes.
    store.snooze(&"m1".into(), T0 + 10, &inbox, T0).unwrap();
    store.delete_account(&a1()).unwrap();
    assert_eq!(store.list_snoozed(None).unwrap().len(), 0);
}

/// Review fix (ADR 0049): the classifier's storage stays bounded.
#[test]
fn junk_training_storage_is_bounded() {
    let store = with_messages();
    let account = a1();
    let limit = nail_store::JUNK_TRAINING_WITH_TOKENS as usize;
    for i in 0..limit + 5 {
        let tokens = vec![format!("word{i}"), "shared".to_owned()];
        store
            .train_junk(
                &account,
                &format!("k{i:05}"),
                true,
                &tokens,
                T0 + i64::try_from(i).unwrap(),
            )
            .unwrap();
    }
    let stats = store.junk_stats(&account).unwrap();
    assert_eq!(stats.trained_junk as usize, limit + 5, "rows are kept");
    // The oldest rows lost their tokens: untraining them leaves the counts.
    let before = store
        .junk_token_counts(&account, &["word0".to_owned()])
        .unwrap();
    assert_eq!(before.get("word0"), Some(&(1, 0)));
    assert!(store.untrain_junk(&account, "k00000").unwrap());
    assert_eq!(
        store
            .junk_token_counts(&account, &["word0".to_owned()])
            .unwrap(),
        before
    );
    // The newest still move between classes.
    let newest = format!("k{:05}", limit + 4);
    let tokens = vec![format!("word{}", limit + 4), "shared".to_owned()];
    assert_eq!(
        store
            .train_junk(&account, &newest, false, &tokens, T0 + 99_999)
            .unwrap(),
        TrainOutcome::Retrained
    );

    // Random-token spam: above the limit, tokens seen once go.
    let flood: Vec<String> = (0..=nail_store::JUNK_TOKEN_LIMIT)
        .map(|i| format!("rnd{i}"))
        .collect();
    store
        .train_junk(&account, "flood", true, &flood, T0 + 100_000)
        .unwrap();
    let stats = store.junk_stats(&account).unwrap();
    assert!(stats.tokens < 10, "{}", stats.tokens);
    let shared = store
        .junk_token_counts(&account, &["shared".to_owned()])
        .unwrap();
    assert!(!shared.is_empty(), "tokens of several messages stay");
}

#[test]
fn waking_removes_records_and_queues_writes_in_one_transaction() {
    let store = with_messages();
    let inbox = FolderId::from("inbox");
    store.snooze(&"m1".into(), T0 + 60, &inbox, T0).unwrap();
    store.snooze(&"m2".into(), T0 + 60, &inbox, T0).unwrap();
    let untag = |id: &str| Operation::UpdateFlags {
        message_id: id.into(),
        change: FlagChange {
            remove_tags: vec!["$Snoozed".into()],
            ..FlagChange::default()
        },
    };
    // A write that fails (unknown message) keeps every record.
    let err = store.wake_snoozed(&["m1".into()], &[untag("m1"), untag("ghost")]);
    assert!(err.is_err());
    assert_eq!(store.list_snoozed(None).unwrap().len(), 2);
    assert!(
        store
            .pending_ops_for_message(&"m1".into())
            .unwrap()
            .is_empty(),
        "{:?}",
        store.pending_ops_for_message(&"m1".into()).unwrap()
    );

    let (removed, queued) = store.wake_snoozed(&["m1".into()], &[untag("m1")]).unwrap();
    assert_eq!(removed.len(), 1);
    assert_eq!(queued.len(), 1);
    assert_eq!(store.list_snoozed(None).unwrap().len(), 1);
}

/// R15 (ADR 0281): snoozing is one transaction, as waking is: the records
/// are stored with the writes that hide the messages, or nothing is.
#[test]
fn snoozing_records_and_queues_writes_in_one_transaction() {
    let store = with_messages();
    let archive = FolderId::from("archive");
    let snooze = |id: &str| nail_store::NewSnooze {
        message_id: id.into(),
        until: T0 + 60,
        wake_folder_id: "inbox".into(),
        snoozed_at: T0,
    };
    let hide = |id: &str| Operation::MoveMessage {
        message_id: id.into(),
        target_folder_id: archive.clone(),
        source: None,
    };
    let nothing_stored = || {
        assert_eq!(store.list_snoozed(None).unwrap(), Vec::new());
        assert_eq!(
            store.pending_ops_for_message(&"m1".into()).unwrap(),
            Vec::new()
        );
    };
    // A write that fails (unknown message): nothing stored, nothing
    // queued, the message stays where it was.
    let err = store.snooze_hidden(&[snooze("m1")], &[hide("m1"), hide("ghost")]);
    assert!(err.is_err());
    nothing_stored();
    assert_eq!(
        store.get_message(&"m1".into()).unwrap().summary.folder_id,
        FolderId::from("inbox")
    );
    // A snooze that fails (a past time): nothing queued either.
    let past = nail_store::NewSnooze {
        until: T0,
        ..snooze("m2")
    };
    assert!(
        store
            .snooze_hidden(&[snooze("m1"), past], &[hide("m1")])
            .is_err()
    );
    nothing_stored();

    // Both together; a snooze of a message that is gone is left out.
    let queued = store
        .snooze_hidden(&[snooze("m1"), snooze("ghost")], &[hide("m1")])
        .unwrap();
    assert_eq!(queued.len(), 1);
    let records = store.list_snoozed(None).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].message_id, MessageId::from("m1"));
    assert_eq!(
        records[0].rfc_message_id.as_deref(),
        Some("one@example.org")
    );
    assert_eq!(
        store.get_message(&"m1".into()).unwrap().summary.folder_id,
        archive,
        "hidden locally with its record"
    );
}

#[test]
fn orphans_in_the_snoozed_folder_are_found() {
    let store = with_messages();
    store
        .upsert_folder(&folder("snz", "a1", "Snoozed", None, FolderRole::Other))
        .unwrap();
    let snz = FolderId::from("snz");
    for id in ["s1", "s2", "s3"] {
        store
            .upsert_message(&message(id, "a1", "snz", "2026-09-03T10:00:00Z"))
            .unwrap();
    }
    // s1 has a snooze, s2 a queued write, s3 nothing: only s3 is lost.
    store
        .snooze(&"s1".into(), T0 + 60, &"inbox".into(), T0)
        .unwrap();
    store
        .enqueue(&Operation::UpdateFlags {
            message_id: "s2".into(),
            change: FlagChange {
                add_tags: vec!["$Snoozed".into()],
                ..FlagChange::default()
            },
        })
        .unwrap();
    assert_eq!(
        store.orphaned_in_folder(&snz).unwrap(),
        [MessageId::from("s3")]
    );
    // R12 (ADR 0272): what the snooze rule reads of each hidden message.
    store
        .update_flags_and_tags(
            &"s3".into(),
            nail_api::Flags::default(),
            &["$Snoozed".into(), "$NailSnoozeUntil-1767225600".into()],
        )
        .unwrap();
    let hidden = store.hidden_folder_messages(&snz).unwrap();
    let seen: Vec<(&str, Option<i64>, bool, Vec<&str>)> = hidden
        .iter()
        .map(|m| {
            (
                m.id.as_str(),
                m.snoozed_until,
                m.waiting,
                m.keywords.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("s1", Some(T0 + 60), false, vec![]),
            ("s2", None, true, vec!["$Snoozed"]),
            (
                "s3",
                None,
                false,
                vec!["$NailSnoozeUntil-1767225600", "$Snoozed"]
            ),
        ]
    );
    assert!(hidden.iter().all(|m| m.account_id == a1()));
}

#[test]
fn only_marked_folders_are_the_snoozed_folder() {
    let store = with_messages();
    store
        .upsert_folder(&folder("mine", "a1", "Snoozed", None, FolderRole::Other))
        .unwrap();
    store
        .upsert_folder(&folder(
            "nails",
            "a1",
            "Nail Snoozed",
            None,
            FolderRole::Other,
        ))
        .unwrap();
    assert_eq!(store.snoozed_folder_of(&a1()).unwrap(), None);
    assert!(!store.is_snoozed_folder(&"mine".into()).unwrap());
    store.mark_snoozed_folder(&"nails".into()).unwrap();
    assert_eq!(
        store.snoozed_folder_of(&a1()).unwrap(),
        Some(FolderId::from("nails"))
    );
    assert!(store.is_snoozed_folder(&"nails".into()).unwrap());
    assert!(!store.is_snoozed_folder(&"mine".into()).unwrap());
    // A sync update of the folder keeps the mark; deleting it drops it.
    store
        .upsert_folder(&folder(
            "nails",
            "a1",
            "Nail Snoozed",
            None,
            FolderRole::Other,
        ))
        .unwrap();
    assert!(store.is_snoozed_folder(&"nails".into()).unwrap());
    store.delete_folder(&"nails".into()).unwrap();
    assert_eq!(store.snoozed_folder_of(&a1()).unwrap(), None);
    assert!(matches!(
        store.mark_snoozed_folder(&"ghost".into()),
        Err(Error::NotFound { .. })
    ));
}

/// R12 review (ADR 0273): a folder another installation snoozes into is
/// hidden too; this installation's own stays the one it snoozes into, and
/// taking another folder as its own keeps the earlier one hidden.
#[test]
fn other_installations_snoozed_folders_are_hidden_too() {
    let store = with_messages();
    for (id, path) in [("own", "Snoozed"), ("theirs", "Nail Snoozed")] {
        store
            .upsert_folder(&folder(id, "a1", path, None, FolderRole::Other))
            .unwrap();
    }
    store.mark_snoozed_folder(&"own".into()).unwrap();
    store.mark_other_snoozed_folder(&"theirs".into()).unwrap();
    // Marking again keeps the stronger mark.
    store.mark_other_snoozed_folder(&"own".into()).unwrap();
    assert_eq!(
        store.snoozed_folder_of(&a1()).unwrap(),
        Some(FolderId::from("own"))
    );
    assert_eq!(
        store.snoozed_folders_of(&a1()).unwrap(),
        [FolderId::from("own"), FolderId::from("theirs")]
    );
    assert!(store.is_snoozed_folder(&"theirs".into()).unwrap());
    store.mark_snoozed_folder(&"theirs".into()).unwrap();
    assert_eq!(
        store.snoozed_folders_of(&a1()).unwrap(),
        [FolderId::from("theirs"), FolderId::from("own")]
    );
    assert!(store.is_snoozed_folder(&"own".into()).unwrap());
}

/// R14 (ADR 0278): whether the server keeps keywords in a folder is
/// recorded per folder; unknown until a sync reports it.
#[test]
fn keyword_support_is_recorded_per_folder() {
    let store = with_messages();
    let inbox = FolderId::from("inbox");
    assert_eq!(store.folder_keeps_keywords(&inbox).unwrap(), None);
    store.set_folder_keeps_keywords(&inbox, Some(true)).unwrap();
    assert_eq!(store.folder_keeps_keywords(&inbox).unwrap(), Some(true));
    store
        .set_folder_keeps_keywords(&inbox, Some(false))
        .unwrap();
    assert_eq!(store.folder_keeps_keywords(&inbox).unwrap(), Some(false));
    store.set_folder_keeps_keywords(&inbox, None).unwrap();
    assert_eq!(store.folder_keeps_keywords(&inbox).unwrap(), None);
    let ghost = FolderId::from("ghost");
    assert!(matches!(
        store.set_folder_keeps_keywords(&ghost, Some(true)),
        Err(Error::NotFound { .. })
    ));
    assert!(matches!(
        store.folder_keeps_keywords(&ghost),
        Err(Error::NotFound { .. })
    ));
}

#[test]
fn junk_training_counts_each_message_once_and_moves_between_classes() {
    let store = with_messages();
    let account = a1();
    assert_eq!(
        store.junk_settings(&account).unwrap(),
        JunkSettings::default()
    );
    let tokens = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();

    assert_eq!(
        store
            .train_junk(
                &account,
                "spam1@x",
                true,
                &tokens(&["viagra", "cheap", "cheap"]),
                T0
            )
            .unwrap(),
        TrainOutcome::Trained
    );
    assert_eq!(
        store
            .train_junk(&account, "spam1@x", true, &tokens(&["viagra"]), T0)
            .unwrap(),
        TrainOutcome::Unchanged
    );
    store
        .train_junk(
            &account,
            "ham1@x",
            false,
            &tokens(&["meeting", "cheap"]),
            T0 + 5,
        )
        .unwrap();
    let counts = store
        .junk_token_counts(
            &account,
            &tokens(&["viagra", "cheap", "meeting", "unknown"]),
        )
        .unwrap();
    assert_eq!(counts["viagra"], (1, 0));
    assert_eq!(counts["cheap"], (1, 1));
    assert_eq!(counts["meeting"], (0, 1));
    assert!(!counts.contains_key("unknown"));
    let stats = store.junk_stats(&account).unwrap();
    assert_eq!(
        (stats.trained_junk, stats.trained_ham, stats.tokens),
        (1, 1, 3)
    );
    assert_eq!(stats.last_trained_at, Some(T0 + 5));

    // "Not junk" after all: the message moves to the other class.
    assert_eq!(
        store
            .train_junk(
                &account,
                "spam1@x",
                false,
                &tokens(&["viagra", "cheap"]),
                T0 + 9
            )
            .unwrap(),
        TrainOutcome::Retrained
    );
    let counts = store
        .junk_token_counts(&account, &tokens(&["viagra", "cheap"]))
        .unwrap();
    assert_eq!(counts["viagra"], (0, 1));
    assert_eq!(counts["cheap"], (0, 2));
    let stats = store.junk_stats(&account).unwrap();
    assert_eq!((stats.trained_junk, stats.trained_ham), (0, 2));

    // Undoing a first training forgets the message and its token counts.
    assert!(store.untrain_junk(&account, "ham1@x").unwrap());
    assert!(
        !store.untrain_junk(&account, "ham1@x").unwrap(),
        "only once"
    );
    let counts = store
        .junk_token_counts(&account, &tokens(&["viagra", "cheap", "meeting"]))
        .unwrap();
    assert_eq!(counts["cheap"], (0, 1));
    assert!(!counts.contains_key("meeting"), "tokens at 0/0 are dropped");
    let stats = store.junk_stats(&account).unwrap();
    assert_eq!((stats.trained_junk, stats.trained_ham), (0, 1));

    // Words are never stored in clear.
    assert_eq!(hash_junk_token("viagra").len(), 16);
    assert_ne!(hash_junk_token("viagra"), hash_junk_token("Viagra"));

    store.reset_junk(&account).unwrap();
    assert_eq!(
        store.junk_stats(&account).unwrap(),
        nail_store::JunkStats::default()
    );
    assert!(matches!(
        store.train_junk(&account, "", true, &[], T0),
        Err(Error::InvalidData(_))
    ));
}

#[test]
fn junk_settings_and_verdicts() {
    let store = with_messages();
    let account = a1();
    let settings = JunkSettings {
        enabled: true,
        threshold: 80,
        min_training: 2,
        ..JunkSettings::default()
    };
    store.set_junk_settings(&account, &settings).unwrap();
    assert_eq!(store.junk_settings(&account).unwrap(), settings);
    assert!(matches!(
        store.set_junk_settings(
            &account,
            &JunkSettings {
                threshold: 10,
                ..settings.clone()
            }
        ),
        Err(Error::InvalidData(_))
    ));

    let m1 = MessageId::from("m1");
    assert_eq!(store.junk_verdict(&m1).unwrap(), None);
    let verdict = JunkVerdict {
        junk: true,
        score: Some(97),
        source: JunkSource::Classifier,
        unsure: false,
    };
    store.set_junk_verdict(&m1, &verdict, T0).unwrap();
    assert_eq!(store.junk_verdict(&m1).unwrap(), Some(verdict));
    // R8: an unsure verdict stays unsure.
    let unsure = JunkVerdict {
        junk: false,
        score: Some(55),
        source: JunkSource::Classifier,
        unsure: true,
    };
    store.set_junk_verdict(&m1, &unsure, T0).unwrap();
    assert_eq!(store.junk_verdict(&m1).unwrap(), Some(unsure));
    let user = JunkVerdict {
        junk: false,
        score: None,
        source: JunkSource::User,
        unsure: false,
    };
    store.set_junk_verdict(&m1, &user, T0 + 1).unwrap();
    assert_eq!(store.junk_verdict(&m1).unwrap(), Some(user.clone()));
    assert!(matches!(
        store.set_junk_verdict(&"nope".into(), &user, T0),
        Err(Error::NotFound { .. })
    ));
    assert!(matches!(
        store.set_junk_verdict(
            &m1,
            &JunkVerdict {
                score: Some(101),
                ..user
            },
            T0
        ),
        Err(Error::InvalidData(_))
    ));
    store.delete_account(&account).unwrap();
    assert_eq!(store.junk_verdict(&m1).unwrap(), None);
}

#[test]
fn notification_settings_round_trip_with_overrides() {
    let store = with_messages();
    assert_eq!(
        store.notification_settings().unwrap(),
        NotificationSettings::default()
    );
    let settings = NotificationSettings {
        enabled: true,
        show_preview: false,
        sound: false,
        folders: NotifyFolders::All,
        overrides: vec![
            NotificationOverride {
                scope: NotificationScope::Folder {
                    folder_id: "archive".into(),
                },
                notify: false,
            },
            NotificationOverride {
                scope: NotificationScope::Account { account_id: a1() },
                notify: true,
            },
        ],
        quiet_hours: Some(QuietHours {
            start: "22:00".into(),
            end: "07:00".into(),
            days: vec![Weekday::Mon, Weekday::Fri],
        }),
    };
    store.set_notification_settings(&settings).unwrap();
    assert_eq!(store.notification_settings().unwrap(), settings);

    // Unknown targets and invalid settings are refused; nothing changes.
    let mut unknown = settings.clone();
    unknown.overrides.push(NotificationOverride {
        scope: NotificationScope::Folder {
            folder_id: "ghost".into(),
        },
        notify: true,
    });
    assert!(matches!(
        store.set_notification_settings(&unknown),
        Err(Error::NotFound { .. })
    ));
    let mut invalid = settings.clone();
    invalid.quiet_hours = Some(QuietHours {
        start: "25:00".into(),
        end: "07:00".into(),
        days: vec![],
    });
    assert!(matches!(
        store.set_notification_settings(&invalid),
        Err(Error::InvalidData(_))
    ));
    assert_eq!(store.notification_settings().unwrap(), settings);

    // Deleting a folder or account removes its override.
    store.delete_folder(&"archive".into()).unwrap();
    assert_eq!(store.notification_settings().unwrap().overrides.len(), 1);
    store.delete_account(&a1()).unwrap();
    assert_eq!(store.notification_settings().unwrap().overrides.len(), 0);
}

#[test]
fn sieve_state_and_vacation() {
    let store = with_messages();
    let account = a1();
    assert_eq!(
        store.sieve_record(&account).unwrap(),
        SieveRecord::default()
    );

    let vacation = VacationSettings {
        enabled: true,
        subject: "Away".into(),
        body: "Back on Monday.".into(),
        start_date: Some("2026-10-01".into()),
        end_date: Some("2026-10-10".into()),
        ..VacationSettings::default()
    };
    store.set_vacation(&account, &vacation).unwrap();
    let invalid = VacationSettings {
        body: String::new(),
        ..vacation.clone()
    };
    assert_eq!(invalid.issues(), [VacationIssue::EmptyBody]);
    assert!(matches!(
        store.set_vacation(&account, &invalid),
        Err(Error::InvalidData(_))
    ));
    assert!(matches!(
        store.set_vacation(&"ghost".into(), &vacation),
        Err(Error::NotFound { .. })
    ));

    let error = ApiError::new(ErrorCode::Network, "connection refused");
    store.record_sieve_error(&account, Some(&error)).unwrap();
    let script = "require [\"fileinto\"];\nkeep;\n";
    let uploaded = |id: &str| UploadedRule {
        id: id.into(),
        name: Some(id.to_uppercase()),
        digest: Some(id.repeat(8)),
    };
    let lists = uploaded("lists");
    let location = SieveLocation {
        host: "sieve.example.org".into(),
        port: 4190,
        tls: TlsMode::Starttls,
        script_name: "nail".into(),
    };
    store
        .record_sieve_upload(
            &account,
            &SieveUpload {
                script,
                extensions: &["fileinto".into(), "vacation".into()],
                other_scripts: &["roundcube".into()],
                location: &location,
                server_rules: std::slice::from_ref(&lists),
                now: T0,
            },
        )
        .unwrap();
    let record = store.sieve_record(&account).unwrap();
    assert_eq!(
        record,
        SieveRecord {
            script_hash: Some(hash_sieve_script(script)),
            uploaded_at: Some(T0),
            extensions: vec!["fileinto".into(), "vacation".into()],
            other_scripts: vec!["roundcube".into()],
            vacation: vacation.clone(),
            last_error: None,
            location: Some(location.clone()),
            history: record.history.clone(),
        }
    );
    assert_eq!(record.history.active(), std::slice::from_ref(&lists));
    // A failed upload keeps what is known to run on the server.
    store
        .record_sieve_error(&account, Some(&ApiError::new(ErrorCode::Network, "down")))
        .unwrap();
    let failed = store.sieve_record(&account).unwrap();
    assert_eq!(failed.history, record.history);
    assert_eq!(failed.location, Some(location.clone()));
    store.record_sieve_error(&account, Some(&error)).unwrap();
    assert_eq!(
        store.sieve_record(&account).unwrap().last_error,
        Some(error)
    );
    store.record_sieve_error(&account, None).unwrap();
    assert_eq!(store.sieve_record(&account).unwrap().last_error, None);
    // Switching ManageSieve off forgets the upload, not the vacation reply.
    // An upload whose answer is lost is known, also after a restart, until
    // it is confirmed or ruled out.
    store
        .start_sieve_upload(&account, &[uploaded("boss")], &location, T0 + 1_000)
        .unwrap();
    let open = store.sieve_record(&account).unwrap().history;
    assert_eq!(open.unconfirmed().unwrap().rules, [uploaded("boss")]);
    assert_eq!(open.active(), std::slice::from_ref(&lists));
    store.drop_sieve_upload(&account).unwrap();
    assert_eq!(
        store.sieve_record(&account).unwrap().history,
        record.history
    );
    store
        .clear_sieve_upload(&account, Some(&location), T0 + 10_000)
        .unwrap();
    let cleared = store.sieve_record(&account).unwrap();
    assert_eq!((cleared.script_hash, cleared.uploaded_at), (None, None));
    assert_eq!(cleared.location, None);
    assert_eq!(cleared.history.active(), []);
    assert!(
        cleared.history.ran_at(&lists, Some(T0 + 5_000)),
        "mail delivered before the removal was handled by the server"
    );
    assert_eq!(cleared.vacation, vacation);
    store.delete_account(&account).unwrap();
    assert_eq!(
        store.sieve_record(&account).unwrap(),
        SieveRecord::default()
    );
}

/// A first upload without an answer may have put the script on the server:
/// its place is known like that of a confirmed one, and leaving every place
/// ends the script.
#[test]
fn a_lost_first_upload_has_a_place_to_leave() {
    let store = with_messages();
    let account = a1();
    let place = |script_name: &str| SieveLocation {
        host: "sieve.example.org".into(),
        port: 4190,
        tls: TlsMode::Starttls,
        script_name: script_name.into(),
    };
    let rule = UploadedRule {
        id: "boss".into(),
        name: None,
        digest: None,
    };
    for (name, at) in [("nail", T0), ("renamed", T0 + 10)] {
        store
            .start_sieve_upload(&account, std::slice::from_ref(&rule), &place(name), at)
            .unwrap();
    }
    let record = store.sieve_record(&account).unwrap();
    assert_eq!(record.script_hash, None);
    assert_eq!(
        record.places(),
        [Some(place("nail")), Some(place("renamed"))]
    );
    store
        .clear_sieve_upload(&account, Some(&place("nail")), T0 + 1_000)
        .unwrap();
    let left = store.sieve_record(&account).unwrap();
    assert_eq!(left.places(), [Some(place("renamed"))]);
    assert!(left.history.ran_at(&rule, None), "it may still run there");
    store
        .clear_sieve_upload(&account, Some(&place("renamed")), T0 + 2_000)
        .unwrap();
    let gone = store.sieve_record(&account).unwrap();
    assert_eq!(gone.places(), []);
    assert_eq!(gone.history.unconfirmed(), None);
    assert!(gone.history.ran_at(&rule, Some(T0 + 500)));
    assert!(!gone.history.ran_at(&rule, Some(T0 + 5_000)));
}

#[test]
fn mcp_settings_live_in_app_settings() {
    let store = seeded_store();
    let none: Option<nail_api::McpSettings> = store.setting(MCP_SETTINGS_KEY).unwrap();
    assert_eq!(none, None);
    let settings = nail_api::McpSettings { port: Some(4799) };
    store.set_setting(MCP_SETTINGS_KEY, &settings).unwrap();
    assert_eq!(store.setting(MCP_SETTINGS_KEY).unwrap(), Some(settings));
}
