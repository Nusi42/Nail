//! Undo of agent, plug-in and calendar changes (R9, ADR 0259).
//!
//! Mail actions already record one batch with one undo (P3, ADR 0164,
//! [`crate::mail_actions`]). R9 adds:
//!
//! * **The undo handle of an agent's or plug-in's write** ([`UndoHandle`]):
//!   the mail batch or the PIM change a write recorded, stored with its
//!   MCP audit entry and shown with its state ([`ChangeUndo`]) on
//!   [`crate::mcp::McpAuditEntry::undo`] (the MCP activity log and the
//!   plug-in activity view, [`crate::Request::ListMcpAudit`]'s
//!   `plugin_id`). The local user undoes a mail batch of any actor with
//!   [`crate::Request::UndoMailAction`] (an agent or a remote session still
//!   undoes only its own); a PIM change with [`crate::Request::UndoPimChange`].
//! * **PIM changes**: every create, update or delete of an event, contact
//!   or task records its inverse as one change ([`PimUndo`] on
//!   `EventSaved` / `ContactSaved` / `TaskSaved` / `PimDeleted`), kept for
//!   [`PIM_UNDO_SECS`]. Undoing a change whose mail went out (invitations,
//!   replies, cancellations) asks first ([`PimUndoResult::Ask`]).
//! * **The notice of an agent's mail change** ([`AgentMailChange`],
//!   [`crate::Event::AgentChangedMail`]) for the mail window.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::agents::{ActionActor, ActionKind};
use crate::ids::{MailBatchId, OpId, PimChangeId};
use crate::localized::LocalizedMessage;
use crate::mail_actions::{MAIL_UNDO_SECS, MailActionKind};

/// How long a calendar, contact or task change can be undone (seconds):
/// the same window as a mail action's ([`MAIL_UNDO_SECS`]).
pub const PIM_UNDO_SECS: u64 = MAIL_UNDO_SECS;

/// What a write recorded to undo it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum UndoHandle {
    /// A mail action batch ([`crate::Request::UndoMailAction`]).
    Mail {
        /// The batch.
        batch_id: MailBatchId,
    },
    /// A calendar, contact or task change ([`crate::Request::UndoPimChange`]).
    Pim {
        /// The change.
        change_id: PimChangeId,
    },
}

/// Whether and until when a recorded change can be undone (the MCP audit
/// entry's [`crate::mcp::McpAuditEntry::undo`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum ChangeUndo {
    /// Can be undone now.
    Undoable {
        /// What to undo.
        handle: UndoHandle,
        /// Until when (RFC 3339).
        until: String,
    },
    /// Undone already.
    Done {
        /// What was undone.
        handle: UndoHandle,
    },
    /// The window ([`MAIL_UNDO_SECS`], [`PIM_UNDO_SECS`]) has passed, or
    /// the record was purged.
    Expired {
        /// What could have been undone.
        handle: UndoHandle,
    },
    /// The write cannot be undone at all.
    NotUndoable {
        /// Why.
        reason: NotUndoableReason,
    },
}

impl ChangeUndo {
    /// The handle, when the write recorded one.
    pub fn handle(&self) -> Option<&UndoHandle> {
        match self {
            Self::Undoable { handle, .. } | Self::Done { handle } | Self::Expired { handle } => {
                Some(handle)
            }
            Self::NotUndoable { .. } => None,
        }
    }
}

labeled_enum! {
    /// Why a write has no undo (`undo-not-undoable-*`).
    pub enum NotUndoableReason : "undo-not-undoable" {
        /// Messages deleted permanently.
        DeletePermanently = "delete-permanently",
        /// A sent message cannot be taken back.
        MailSent = "mail-sent",
        /// A draft the agent made or changed (delete or edit it instead).
        Draft = "draft",
        /// A reply to an invitation went out.
        InviteResponse = "invite-response",
        /// This kind of write has no undo.
        Unsupported = "unsupported",
    }
}

/// Whether the writes of `kind` record their undo (a mail batch, a PIM
/// change) whenever they change something: a finished one that recorded
/// none and queued nothing changed nothing (the items were already as
/// asked).
pub fn records_undo(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::Organize
            | ActionKind::Trash
            | ActionKind::Calendar
            | ActionKind::Contact
            | ActionKind::Task
            | ActionKind::PimDelete
    )
}

impl NotUndoableReason {
    /// Why a finished write of `kind` that recorded no undo handle has
    /// none: mail sent, a permanent delete, a draft, an invitation answer;
    /// [`Self::Unsupported`] for every kind whose writes normally record
    /// one (a write that could not).
    pub fn of_kind(kind: ActionKind) -> Self {
        match kind {
            ActionKind::PermanentDelete => Self::DeletePermanently,
            ActionKind::Send => Self::MailSent,
            ActionKind::Draft => Self::Draft,
            ActionKind::Invite => Self::InviteResponse,
            ActionKind::Organize
            | ActionKind::Trash
            | ActionKind::Calendar
            | ActionKind::Contact
            | ActionKind::Task
            | ActionKind::PimDelete
            | ActionKind::Rule => Self::Unsupported,
        }
    }
}

/// The undo of one calendar, contact or task change, on the answers of the
/// writes (`EventSaved`, `ContactSaved`, `TaskSaved`, `PimDeleted`);
/// absent when the change cannot be undone (or from a core without PIM
/// undo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PimUndo {
    /// The change ([`crate::Request::UndoPimChange`]).
    pub change_id: PimChangeId,
    /// Until when it can be undone (RFC 3339; [`PIM_UNDO_SECS`] after the
    /// change).
    pub until: String,
}

labeled_enum! {
    /// What [`crate::Request::UndoPimChange`] asks before it undoes a
    /// change whose mail went out (`pim-undo-question-*`): mail already
    /// sent cannot be taken back, so the attendees get an update — or are
    /// left alone — only when the user says so.
    pub enum PimUndoQuestion : "pim-undo-question" {
        /// Send the attendees an update with the restored event (undoing
        /// an update or a delete).
        SendUpdate = "send-update",
        /// Send the attendees a cancellation (undoing the creation of an
        /// event whose invitations went out).
        SendCancellation = "send-cancellation",
    }
}

labeled_enum! {
    /// Why [`crate::Request::UndoPimChange`] was refused (`pim-undo-issue-*`,
    /// the `localized` id of the error).
    pub enum PimUndoIssue : "pim-undo-issue" {
        /// Unknown, purged or older than [`PIM_UNDO_SECS`] (`not_found`).
        Expired = "expired",
        /// Undone before (`conflict`).
        UndoneAlready = "undone-already",
        /// The item was changed again since (`conflict`): the undo would
        /// overwrite the newer change.
        ChangedSince = "changed-since",
        /// The change cannot be undone (`conflict`).
        NotUndoable = "not-undoable",
    }
}

/// What [`crate::Request::UndoPimChange`] did
/// ([`crate::Response::PimChangeUndone`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "outcome", rename_all = "kebab-case")]
pub enum PimUndoResult {
    /// The previous version is queued (or the created item's delete).
    Undone {
        /// The queued operations.
        op_ids: Vec<OpId>,
        /// Whether an update or cancellation went to the attendees.
        mail_sent: bool,
    },
    /// Nothing changed yet: mail went out with this change, and the request
    /// had no `send_update`. Ask the user, then send the request again with
    /// `send_update` set.
    Ask {
        /// What to ask.
        question: PimUndoQuestion,
    },
}

/// An agent or plug-in changed mail ([`crate::Event::AgentChangedMail`]):
/// the mail window's notice ("Claude archived 20 messages", Undo), one per
/// batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AgentMailChange {
    /// Who acted.
    pub actor: ActionActor,
    /// The client's or plug-in's name at the time.
    pub actor_name: String,
    /// What was done.
    pub kind: MailActionKind,
    /// How many messages it touched.
    pub messages: u32,
    /// How many conversation targets reached at least one message.
    pub conversations: u32,
    /// The batch to undo ([`crate::Request::UndoMailAction`]).
    pub batch_id: MailBatchId,
    /// Until when it can be undone (RFC 3339).
    pub undo_until: String,
    /// The notice's text ([`agent_mail_summary`]).
    pub summary: LocalizedMessage,
}

/// The Fluent id of the notice text of an agent's `kind` of mail change
/// (`undo-agent-mail-<kind>`).
pub fn agent_mail_summary_id(kind: MailActionKind) -> String {
    format!("undo-agent-mail-{}", kind.as_str())
}

/// The notice text "`actor` archived `messages` messages"
/// ([`agent_mail_summary_id`], arguments `actor` and `count`).
pub fn agent_mail_summary(actor: &str, kind: MailActionKind, messages: u32) -> LocalizedMessage {
    LocalizedMessage::new(agent_mail_summary_id(kind))
        .arg("actor", actor)
        .arg("count", messages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn labels_match_the_wire() {
        assert_wire_labels!(NotUndoableReason, PimUndoQuestion, PimUndoIssue);
    }

    #[test]
    fn writes_without_a_handle_say_why() {
        assert_eq!(
            NotUndoableReason::of_kind(ActionKind::Send),
            NotUndoableReason::MailSent
        );
        assert_eq!(
            NotUndoableReason::of_kind(ActionKind::PermanentDelete),
            NotUndoableReason::DeletePermanently
        );
        assert_eq!(
            NotUndoableReason::of_kind(ActionKind::Organize),
            NotUndoableReason::Unsupported
        );
    }

    #[test]
    fn the_pim_window_is_the_mail_window() {
        assert_eq!(PIM_UNDO_SECS, MAIL_UNDO_SECS);
    }

    #[test]
    fn undo_states_are_tagged() {
        let handle = UndoHandle::Mail {
            batch_id: "batch-3".into(),
        };
        let undoable = ChangeUndo::Undoable {
            handle: handle.clone(),
            until: "2026-12-01T10:00:00Z".into(),
        };
        assert_eq!(
            serde_json::to_value(&undoable).unwrap(),
            json!({
                "state": "undoable",
                "handle": {"kind": "mail", "batch_id": "batch-3"},
                "until": "2026-12-01T10:00:00Z",
            })
        );
        assert_eq!(undoable.handle(), Some(&handle));
        let pim = ChangeUndo::Done {
            handle: UndoHandle::Pim {
                change_id: "change-1".into(),
            },
        };
        assert_eq!(
            serde_json::to_value(&pim).unwrap(),
            json!({"state": "done", "handle": {"kind": "pim", "change_id": "change-1"}})
        );
        let never = ChangeUndo::NotUndoable {
            reason: NotUndoableReason::MailSent,
        };
        assert_eq!(
            serde_json::to_value(&never).unwrap(),
            json!({"state": "not-undoable", "reason": "mail-sent"})
        );
        assert_eq!(never.handle(), None);
        for value in [undoable, pim, never] {
            let text = serde_json::to_string(&value).unwrap();
            assert_eq!(serde_json::from_str::<ChangeUndo>(&text).unwrap(), value);
        }
    }

    #[test]
    fn undo_results_say_what_happened_or_what_to_ask() {
        assert_eq!(
            serde_json::to_value(PimUndoResult::Ask {
                question: PimUndoQuestion::SendCancellation,
            })
            .unwrap(),
            json!({"outcome": "ask", "question": "send-cancellation"})
        );
        assert_eq!(
            serde_json::to_value(PimUndoResult::Undone {
                op_ids: vec!["op-1".into()],
                mail_sent: false,
            })
            .unwrap(),
            json!({"outcome": "undone", "op_ids": ["op-1"], "mail_sent": false})
        );
    }

    #[test]
    fn agent_mail_summaries_name_the_actor_and_the_count() {
        let summary = agent_mail_summary("Claude", MailActionKind::Archive, 20);
        assert_eq!(summary.id, "undo-agent-mail-archive");
        assert_eq!(
            serde_json::to_value(&summary).unwrap()["args"],
            json!({"actor": "Claude", "count": 20})
        );
        for kind in MailActionKind::ALL {
            assert!(crate::localized::is_message_id(&agent_mail_summary_id(
                *kind
            )));
        }
    }
}
