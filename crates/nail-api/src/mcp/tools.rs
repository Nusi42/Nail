//! The MCP tool table and the arguments of the write tools (M4a, ADR 0079;
//! design.md, "MCP server" → Tools).
//!
//! [`MCP_TOOLS`] lists every tool Nail's MCP server offers with the scopes
//! a client needs and, for writes, the [`ActionKind`] whose policy decides
//! whether the user confirms first. The argument structs below are what
//! agents send (`snake_case` JSON, ids as strings); with the `json-schema`
//! feature they also derive `schemars::JsonSchema`, so `nail-mcp` publishes
//! exactly these shapes as the tools' input schemas.
//!
//! Every write tool takes an optional `idempotency_key`: a repeated call
//! with the same key (per client, for 24 hours) returns the first call's
//! result instead of acting twice; the key with another tool or other
//! arguments is refused (`conflict`).
//!
//! Plug-in commands exposed under `mcp.expose` are additional tools named
//! [`crate::plugins::plugin_mcp_tool_name`] (`<plugin>__<tool>`); they are
//! not in this table.

use serde::{Deserialize, Serialize};

use crate::agents::ActionKind;
use crate::mcp::McpScope;
use crate::pim::calendar::AlarmRelated;
use crate::pim::{Alarm, AlarmAction, AlarmTrigger, is_utc_instant};
use crate::rules::RuleAction;

/// Longest idempotency key (characters).
pub const MAX_IDEMPOTENCY_KEY: usize = 128;
/// How long an idempotency key is remembered (seconds).
pub const IDEMPOTENCY_TTL_SECS: u64 = 24 * 3600;
/// Most messages one `update_messages` / `delete_messages` call may name.
pub const MAX_BATCH: usize = 500;
/// Largest attachment an agent may add to a draft (bytes, decoded).
pub const MAX_AGENT_ATTACHMENT: usize = 25 * 1024 * 1024;

/// One tool of the MCP server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McpToolSpec {
    /// The tool name.
    pub name: &'static str,
    /// Every scope the client needs (on top of the account / folder
    /// checks of the items it names).
    pub scopes: &'static [McpScope],
    /// For writes: the kind whose policy decides about a confirmation.
    /// Some tools pick a different kind from their arguments (see
    /// [`Self::kind_note`]).
    pub kind: Option<ActionKind>,
    /// When the kind depends on the arguments, how (English, for docs).
    pub kind_note: Option<&'static str>,
}

impl McpToolSpec {
    /// Whether the tool changes data.
    pub fn is_write(&self) -> bool {
        self.kind.is_some()
    }
}

const fn read(name: &'static str, scopes: &'static [McpScope]) -> McpToolSpec {
    McpToolSpec {
        name,
        scopes,
        kind: None,
        kind_note: None,
    }
}

const fn write(
    name: &'static str,
    scopes: &'static [McpScope],
    kind: ActionKind,
    kind_note: Option<&'static str>,
) -> McpToolSpec {
    McpToolSpec {
        name,
        scopes,
        kind: Some(kind),
        kind_note,
    }
}

/// Every built-in tool (design.md's table), reads first.
pub const MCP_TOOLS: &[McpToolSpec] = &[
    read("search_messages", &[McpScope::Read]),
    read("get_message", &[McpScope::Read]),
    read("get_thread", &[McpScope::Read]),
    read("list_folders", &[McpScope::Read]),
    read("get_ui_context", &[McpScope::Context]),
    read("list_events", &[McpScope::Read]),
    read("find_free_time", &[McpScope::Read]),
    read("search_contacts", &[McpScope::Read]),
    read("list_tasks", &[McpScope::Read]),
    // `test_rule` changes nothing: a dry run over existing mail.
    read("test_rule", &[McpScope::Read, McpScope::Rules]),
    write(
        "update_messages",
        &[McpScope::Organize],
        ActionKind::Organize,
        None,
    ),
    write(
        "delete_messages",
        &[McpScope::Organize],
        ActionKind::Trash,
        Some("`permanent: true` is `permanent-delete` and needs the `permanent-delete` scope"),
    ),
    write("create_draft", &[McpScope::Draft], ActionKind::Draft, None),
    write("update_draft", &[McpScope::Draft], ActionKind::Draft, None),
    write("send_message", &[McpScope::Send], ActionKind::Send, None),
    write(
        "create_event",
        &[McpScope::Calendar],
        ActionKind::Calendar,
        Some("with attendees and `send_invitations` it is `invite` and needs `send`"),
    ),
    write(
        CREATE_EVENT_FROM_TEXT_TOOL,
        &[McpScope::Calendar],
        ActionKind::Calendar,
        None,
    ),
    write(
        "update_event",
        &[McpScope::Calendar],
        ActionKind::Calendar,
        Some("with `send_updates` to attendees it is `invite` and needs `send`"),
    ),
    write(
        "respond_to_invite",
        &[McpScope::Calendar],
        ActionKind::Invite,
        Some("with `send: false` it is `calendar` and needs no `send`"),
    ),
    write(
        "upsert_contact",
        &[McpScope::Pim],
        ActionKind::Contact,
        None,
    ),
    write("upsert_task", &[McpScope::Pim], ActionKind::Task, None),
    write("create_rule", &[McpScope::Rules], ActionKind::Rule, None),
    write(
        "run_rules",
        &[McpScope::Rules, McpScope::Organize],
        ActionKind::Organize,
        Some(
            "the strongest action of the rules decides (`run_rules_kind`): forward / redirect / \
             reply is `send` and needs `send`, a permanent delete is `permanent-delete` and needs \
             `permanent-delete`, a delete is `trash`",
        ),
    ),
    write(
        "edit_open_draft",
        &[McpScope::Context, McpScope::Draft],
        ActionKind::Draft,
        None,
    ),
];

/// The tool spec by name.
pub fn tool(name: &str) -> Option<&'static McpToolSpec> {
    MCP_TOOLS.iter().find(|t| t.name == name)
}

/// Names of the write tools.
pub fn write_tool_names() -> Vec<&'static str> {
    MCP_TOOLS
        .iter()
        .filter(|t| t.is_write())
        .map(|t| t.name)
        .collect()
}

/// Whether `key` is an acceptable idempotency key: 1–128 printable ASCII
/// characters without spaces.
pub fn is_idempotency_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= MAX_IDEMPOTENCY_KEY && key.bytes().all(|b| b.is_ascii_graphic())
}

/// The format of a body or inserted text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum McpTextFormat {
    /// Plain text.
    Text,
    /// Markdown (rendered to HTML when sent).
    #[default]
    Markdown,
    /// HTML (sanitized).
    Html,
}

impl McpTextFormat {
    /// The composer mode a body in this format is saved in.
    pub fn mode(self) -> crate::accounts::ComposerMode {
        use crate::accounts::ComposerMode;
        match self {
            Self::Text => ComposerMode::Plain,
            Self::Markdown => ComposerMode::Markdown,
            Self::Html => ComposerMode::Html,
        }
    }

    /// The format of a body saved in `mode` (the inverse of
    /// [`McpTextFormat::mode`]).
    pub fn of_mode(mode: crate::accounts::ComposerMode) -> Self {
        [Self::Text, Self::Markdown, Self::Html]
            .into_iter()
            .find(|f| f.mode() == mode)
            .unwrap_or_default()
    }
}

/// `update_messages`: flag, tag, mark read, move, archive or snooze
/// messages. Fields left out stay as they are.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct UpdateMessagesArgs {
    /// The messages (at most 500).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub message_ids: Vec<String>,
    /// Conversations as listed (P3, ADR 0164; at most 500): read state and
    /// tags reach every message of each, moves / archive / snooze its
    /// messages in the listed folder, `flagged: true` its newest message,
    /// `flagged: false` every flagged one. `message_ids` and
    /// `conversations` may be combined; at least one is needed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conversations: Vec<McpConversationArg>,
    /// Mark read (`true`) or unread (`false`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<bool>,
    /// Flag (`true`) or unflag (`false`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flagged: Option<bool>,
    /// Tags to add.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add_tags: Vec<String>,
    /// Tags to remove.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove_tags: Vec<String>,
    /// Move to this folder (id from `list_folders`; same account).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_to_folder_id: Option<String>,
    /// Move to the account's Archive folder.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archive: bool,
    /// Snooze until this time (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snooze_until: Option<String>,
    /// Repeating the key repeats the first call's result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// `delete_messages`: move messages to Trash, or delete them for good.
/// Always confirmed by the user in Nail.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeleteMessagesArgs {
    /// The messages (at most 500).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub message_ids: Vec<String>,
    /// Conversations as listed (P3, ADR 0164; at most 500): to Trash the
    /// whole thread in its account (archived messages and the user's
    /// replies in Sent too; messages already in Trash stay); `permanent`
    /// only their messages in Trash or Junk.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conversations: Vec<McpConversationArg>,
    /// Delete for good instead of moving to Trash (needs the
    /// `permanent-delete` grant; never confirmed automatically).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub permanent: bool,
    /// Repeating the key repeats the first call's result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// A conversation as a list row shows it (P3, ADR 0164): the thread id of
/// `get_thread` / a search hit, and the folder it is listed in.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct McpConversationArg {
    /// The thread.
    pub thread_id: String,
    /// The folder it is listed in (id from `list_folders`); left out = the
    /// thread in every folder but Drafts, Trash and Junk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,
}

/// An attachment for a draft: either the bytes or an attachment of an
/// existing message.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DraftAttachmentArg {
    /// File name.
    pub filename: String,
    /// MIME type (default: from the file name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// The content, base64 (at most 25 MB decoded).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_base64: Option<String>,
    /// Or: copy an attachment of this message …
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_message_id: Option<String>,
    /// … with this index (from `get_message`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_attachment_index: Option<u32>,
}

/// `create_draft`: a new draft (never sent by this tool).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct CreateDraftArgs {
    /// Sending identity (an id from the `identities` of `nail://accounts`);
    /// default: the account's default identity (of the replied-to
    /// message's account when replying).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_id: Option<String>,
    /// Recipients (`Name <address>` or `address`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to: Vec<String>,
    /// Cc recipients.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cc: Vec<String>,
    /// Bcc recipients.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bcc: Vec<String>,
    /// Subject (default when replying: `Re: <subject>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// The body.
    #[serde(default)]
    pub body: String,
    /// Format of `body` (default Markdown).
    #[serde(default)]
    pub format: McpTextFormat,
    /// Reply to this message (threading headers, quoted original).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_message_id: Option<String>,
    /// With `reply_to_message_id`: reply to all.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reply_all: bool,
    /// Forward this message: its text quoted inline, its attachments
    /// carried along (a message with attachments needs the attachments
    /// grant).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward_message_id: Option<String>,
    /// Attachments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<DraftAttachmentArg>,
    /// Repeating the key repeats the first call's result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// `update_draft`: change a saved draft. Fields left out stay as they are.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct UpdateDraftArgs {
    /// The draft: the id `create_draft` returned, or the message id
    /// reads show for a draft (flagged as a draft or in a Drafts folder).
    pub draft_id: String,
    /// New sending identity (an id from the `identities` of
    /// `nail://accounts`), of the draft's own account. The body is left as
    /// it is: a signature in it is not swapped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_id: Option<String>,
    /// New recipients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Vec<String>>,
    /// New Cc recipients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cc: Option<Vec<String>>,
    /// New Bcc recipients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bcc: Option<Vec<String>>,
    /// New subject.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// New body. It replaces the whole body, including the quoted
    /// original of a reply or forward and the signature: to keep them,
    /// read the draft (`get_message` with the draft id) and send its body
    /// with your changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// Format of `body` (default: the draft's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<McpTextFormat>,
    /// Attachments to add.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add_attachments: Vec<DraftAttachmentArg>,
    /// Positions of attachments to remove.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove_attachments: Vec<u32>,
    /// Repeating the key repeats the first call's result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// `send_message`: send a saved draft. Confirmed by the user unless the
/// user allows this client to send without asking.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SendMessageArgs {
    /// The draft: the id `create_draft` returned, or the message id
    /// reads show for a draft (flagged as a draft or in a Drafts folder).
    pub draft_id: String,
    /// Send later (RFC 3339); default: now (after the user's undo-send
    /// delay).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send_at: Option<String>,
    /// Repeating the key repeats the first call's result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// `create_event`: a new calendar event.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct CreateEventArgs {
    /// Calendar (from `nail://calendars`); default: the default calendar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<String>,
    /// Title.
    pub title: String,
    /// Start: RFC 3339, or `YYYY-MM-DD` for all-day events.
    pub start: String,
    /// End (exclusive): RFC 3339, or `YYYY-MM-DD` for all-day events.
    pub end: String,
    /// IANA zone of the times (default: the system's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
    /// Location.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// Description (plain text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Attendee addresses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attendees: Vec<String>,
    /// An iCalendar `RRULE` value (`FREQ=WEEKLY;BYDAY=MO`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurrence: Option<String>,
    /// Mail invitations to the attendees (needs the `send` grant).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub send_invitations: bool,
    /// Repeating the key repeats the first call's result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// Which occurrences an event change applies to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum McpEditScope {
    /// Only the occurrence named by `occurrence`.
    This,
    /// That occurrence and every later one.
    ThisAndFollowing,
    /// The whole series.
    #[default]
    All,
}

/// `update_event`: change an event. Fields left out stay as they are.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct UpdateEventArgs {
    /// The event (series).
    pub event_id: String,
    /// For recurring events: the occurrence's original start (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<String>,
    /// Which occurrences (default: all).
    #[serde(default)]
    pub scope: McpEditScope,
    /// New title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// New start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    /// New end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    /// New zone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
    /// New location.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// New description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Attendees to add.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add_attendees: Vec<String>,
    /// Attendees to remove.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove_attendees: Vec<String>,
    /// Mail the change to the attendees (needs the `send` grant).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub send_updates: bool,
    /// Repeating the key repeats the first call's result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// An answer to an invitation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum McpInviteResponse {
    /// Accept.
    Accept,
    /// Tentatively accept.
    Tentative,
    /// Decline.
    Decline,
}

/// `respond_to_invite`: answer an invitation (from its message or its
/// event).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct RespondToInviteArgs {
    /// The invitation message …
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    /// … or the event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
    /// For recurring events: the occurrence (RFC 3339 original start);
    /// default: the whole series.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<String>,
    /// The answer.
    pub response: McpInviteResponse,
    /// A note to the organizer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    /// Tell the organizer (default `true`; needs the `send` grant).
    #[serde(default = "yes")]
    pub send: bool,
    /// Repeating the key repeats the first call's result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

fn yes() -> bool {
    true
}

/// `upsert_contact`: create a contact, or change one (`contact_id`).
/// Fields left out stay as they are.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct UpsertContactArgs {
    /// The contact to change; `null` = create one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_id: Option<String>,
    /// For new contacts: the address book (default: the default one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address_book_id: Option<String>,
    /// Full name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full_name: Option<String>,
    /// Email addresses (replace the existing ones).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emails: Option<Vec<String>>,
    /// Phone numbers (replace the existing ones).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phones: Option<Vec<String>>,
    /// Organization.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organization: Option<String>,
    /// Job title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Repeating the key repeats the first call's result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// `upsert_task`: create a task, or change one (`task_id`). Fields left
/// out stay as they are.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct UpsertTaskArgs {
    /// The task to change; `null` = create one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// For new tasks: the task list (default: the default one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_id: Option<String>,
    /// Title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Due: RFC 3339 or `YYYY-MM-DD`; `""` removes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    /// Notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Done or open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed: Option<bool>,
    /// Priority 1 (highest) … 9 (lowest); 0 = none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<u8>,
    /// Link the task to this message (`nail://messages/<id>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub related_message_id: Option<String>,
    /// Reminders (replace the existing ones; `[]` removes them; at most
    /// [`MAX_TASK_REMINDERS`]). R8, ADR 0251.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminders: Option<Vec<TaskReminderArg>>,
    /// Repeating the key repeats the first call's result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// Most reminders one `upsert_task` call (or a plug-in task write) sets.
pub const MAX_TASK_REMINDERS: usize = 10;

/// One reminder of a task written by an agent or a plug-in
/// (`upsert_task`, R8, ADR 0251): exactly one of `minutes_before` (before
/// the due time, or the start of a task without one) and `at`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct TaskReminderArg {
    /// Minutes before the due time (0 = at the due time).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes_before: Option<u32>,
    /// At a fixed instant (RFC 3339 UTC, `…Z`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

impl TaskReminderArg {
    /// The display alarm this reminder stands for; an English reason when
    /// it names neither or both forms, or `at` is not a UTC instant.
    pub fn to_alarm(&self) -> Result<Alarm, String> {
        let trigger = match (self.minutes_before, &self.at) {
            (Some(minutes), None) => AlarmTrigger::Relative {
                offset_secs: -i64::from(minutes) * 60,
                related: AlarmRelated::End,
            },
            (None, Some(at)) if is_utc_instant(at) => AlarmTrigger::Absolute { at: at.clone() },
            (None, Some(at)) => return Err(format!("{at:?} is not an RFC 3339 UTC instant")),
            _ => return Err("a reminder takes exactly one of minutes_before and at".to_owned()),
        };
        Ok(Alarm {
            uid: None,
            action: AlarmAction::Display,
            trigger,
            description: None,
            repeat: None,
            acknowledged: None,
        })
    }
}

/// The display alarms of a task's reminders (`upsert_task` and the plug-in
/// task writes, R8, ADR 0251): the one rule both hosts apply — at most
/// [`MAX_TASK_REMINDERS`], each exactly one form ([`TaskReminderArg::to_alarm`]),
/// and a reminder before the due time needs a due (or start) time
/// (`anchored`). The plug-in SDK's test host runs the same cases
/// (`task-reminders.json` test vectors). An English reason when refused.
pub fn task_reminder_alarms(
    reminders: &[TaskReminderArg],
    anchored: bool,
) -> Result<Vec<Alarm>, String> {
    if reminders.len() > MAX_TASK_REMINDERS {
        return Err(format!("at most {MAX_TASK_REMINDERS} reminders"));
    }
    reminders
        .iter()
        .map(|r| {
            if r.minutes_before.is_some() && !anchored {
                return Err("a reminder before the due time needs a due date".to_owned());
            }
            r.to_alarm()
        })
        .collect()
}

/// `create_event_from_text`: a new event from a sentence ("Lunch with Bob
/// tomorrow 12:30 at Corner café"), read like the calendar's quick add
/// (`ParseEventText`, R8, ADR 0251) and created like `create_event`
/// (policy kind `calendar`, through the operation queue). A sentence
/// without a time is refused; nothing is created then.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct CreateEventFromTextArgs {
    /// The sentence (at most `MAX_EVENT_TEXT` characters).
    pub text: String,
    /// Calendar (from `nail://calendars`); default: the calendar quick add
    /// picks (the preferred one, else the first writable).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<String>,
    /// IANA zone the times are meant in (default: the calendar
    /// preferences' view zone, else the system's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
    /// Language of the sentence (BCP 47; default English).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// Only read the sentence and answer what would be created.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dry_run: bool,
    /// Repeating the key repeats the first call's result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// The `create_event_from_text` tool's name (in [`MCP_TOOLS`]; ADR 0251).
pub const CREATE_EVENT_FROM_TEXT_TOOL: &str = "create_event_from_text";

/// `create_rule`: add a filter rule from its text form.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct CreateRuleArgs {
    /// One `rule "<name>" { … }` node in `rules.kdl` syntax (see
    /// `nail://rules`).
    pub text: String,
    /// Switched on (default `true`).
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Repeating the key repeats the first call's result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// `test_rule`: which existing messages a rule would match and what it
/// would do (changes nothing).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct TestRuleArgs {
    /// One `rule "<name>" { … }` node.
    pub text: String,
    /// Only messages of this folder (default: the rule's folders, else the
    /// inboxes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,
    /// Most messages to report (default 50, at most 500).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// `run_rules`: run saved filter rules now, on named messages, a folder, or
/// each rule's default messages (its folders, else the inboxes).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct RunRulesArgs {
    /// The rules, by id or exact name as in `nail://rules` (1 to
    /// [`MAX_RUN_RULES`]); they run in the file's order.
    pub rules: Vec<String>,
    /// Run on these messages (at most [`MAX_BATCH`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub message_ids: Vec<String>,
    /// Run on this folder's messages (ignored with `message_ids`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,
    /// Repeating the key repeats the first call's result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// Most rules one `run_rules` call may name.
pub const MAX_RUN_RULES: usize = 100;

/// The kind of what one rule action does, for agents running rules
/// (`run_rules`): deletes, sends (forward / redirect / reply), else
/// organizing.
pub fn rule_action_kind(action: &RuleAction) -> ActionKind {
    match action {
        RuleAction::Delete { permanent: true } => ActionKind::PermanentDelete,
        RuleAction::Delete { permanent: false } => ActionKind::Trash,
        RuleAction::Forward { .. } | RuleAction::Redirect { .. } | RuleAction::Reply { .. } => {
            ActionKind::Send
        }
        _ => ActionKind::Organize,
    }
}

/// The kind whose policy decides about running rules with these actions:
/// the strongest one (permanent delete, then sending, then Trash, else
/// organizing).
pub fn run_rules_kind<'a>(actions: impl IntoIterator<Item = &'a RuleAction>) -> ActionKind {
    let rank = |kind: ActionKind| match kind {
        ActionKind::PermanentDelete => 3,
        ActionKind::Send => 2,
        ActionKind::Trash => 1,
        _ => 0,
    };
    actions
        .into_iter()
        .map(rule_action_kind)
        .max_by_key(|kind| rank(*kind))
        .unwrap_or(ActionKind::Organize)
}

/// How `edit_open_draft` changes the open composer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum McpEditOp {
    /// Insert at the cursor.
    Insert,
    /// Replace the selected text (insert at the cursor without one).
    ReplaceSelection,
    /// Replace the whole body.
    ReplaceAll,
}

/// `edit_open_draft`: insert or replace text in the draft open in Nail's
/// composer; the user sees it live. Sending still needs `send_message`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct EditOpenDraftArgs {
    /// What to do.
    pub op: McpEditOp,
    /// The text.
    pub text: String,
    /// Its format (default Markdown; converted to the composer's mode).
    #[serde(default)]
    pub format: McpTextFormat,
    /// Only if this draft is the open one (from `get_ui_context`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_id: Option<String>,
}

/// What a write tool answers (the structured result, `snake_case`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum McpWriteResult {
    /// Done (queued in the operation queue).
    Done {
        /// The queued operations.
        #[serde(default)]
        op_ids: Vec<String>,
        /// Ids of what was created (draft, outbox entry of a sent message,
        /// event, contact, task, rule, rule run; the new series an
        /// `update_event` of the following occurrences split off).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        created: Vec<String>,
        /// `create_draft` / `update_draft`: the draft's id (`draft-N`). It
        /// stays the same across saves, while the message id of the
        /// draft's copy in the Drafts folder changes with every save; read
        /// the draft by this id for its current content.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        draft_id: Option<String>,
        /// The confirmation the user approved, if one was needed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirmation_id: Option<String>,
        /// What the write recorded to undo it, for its MCP audit entry (R9,
        /// ADR 0259). Never serialized: agents and plug-ins get the same
        /// result shape as before (there is no undo tool; the user undoes).
        #[serde(skip)]
        undo: Option<crate::undo::UndoHandle>,
    },
    /// The user denied it; nothing changed.
    Denied {
        /// The confirmation.
        confirmation_id: String,
    },
    /// Nobody decided in time; nothing changed.
    Expired {
        /// The confirmation.
        confirmation_id: String,
    },
    /// A plug-in's before-send check stopped a `send_message`; the draft
    /// is unchanged and the user can send it from Nail.
    Vetoed {
        /// The plug-ins' reasons (`<plug-in name>: <reason>`).
        reasons: Vec<String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_table_covers_the_design() {
        let names: Vec<&str> = MCP_TOOLS.iter().map(|t| t.name).collect();
        for name in [
            "update_messages",
            "delete_messages",
            "create_draft",
            "update_draft",
            "send_message",
            "create_event",
            "update_event",
            "respond_to_invite",
            "upsert_contact",
            "upsert_task",
            "create_rule",
            "test_rule",
            "edit_open_draft",
        ] {
            assert!(names.contains(&name), "{name}");
        }
        let unique: std::collections::BTreeSet<_> = names.iter().collect();
        assert_eq!(unique.len(), names.len());
        // Every read tool of M1b / M3a stays.
        for name in crate::pim::mcp::MCP_PIM_TOOLS {
            assert!(!tool(name).unwrap().is_write());
        }
        assert!(!tool("test_rule").unwrap().is_write());
        assert_eq!(tool("send_message").unwrap().kind, Some(ActionKind::Send));
        assert_eq!(
            tool("delete_messages").unwrap().kind,
            Some(ActionKind::Trash)
        );
        assert_eq!(write_tool_names().len(), 14);
        for t in MCP_TOOLS {
            assert!(!t.scopes.is_empty(), "{}", t.name);
            if let Some(kind) = t.kind {
                // The tool asks for at least the kind's own scopes (or the
                // kind's scopes are decided per item).
                assert!(
                    kind.mcp_scopes().iter().all(|s| t.scopes.contains(s)) || t.kind_note.is_some(),
                    "{}",
                    t.name
                );
            }
        }
        assert_eq!(tool("nope"), None);
    }

    #[test]
    fn task_reminders_become_display_alarms() {
        let args: UpsertTaskArgs = serde_json::from_value(json!({
            "title": "Pay",
            "reminders": [{"minutes_before": 15}, {"at": "2026-12-01T08:00:00Z"}]
        }))
        .unwrap();
        let alarms: Vec<Alarm> = args
            .reminders
            .unwrap()
            .iter()
            .map(|r| r.to_alarm().unwrap())
            .collect();
        assert_eq!(
            alarms[0].trigger,
            AlarmTrigger::Relative {
                offset_secs: -900,
                related: AlarmRelated::End
            }
        );
        assert_eq!(
            alarms[1].trigger,
            AlarmTrigger::Absolute {
                at: "2026-12-01T08:00:00Z".into()
            }
        );
        assert!(TaskReminderArg::default().to_alarm().is_err());
        let both = TaskReminderArg {
            minutes_before: Some(5),
            at: Some("2026-12-01T08:00:00Z".into()),
        };
        assert!(both.to_alarm().is_err());
        let local = TaskReminderArg {
            minutes_before: None,
            at: Some("2026-12-01T08:00:00".into()),
        };
        assert!(local.to_alarm().is_err());
        // Left out = unchanged.
        let plain: UpsertTaskArgs = serde_json::from_value(json!({"title": "x"})).unwrap();
        assert_eq!(plain.reminders, None);
    }

    #[test]
    fn create_event_from_text_args() {
        let args: CreateEventFromTextArgs =
            serde_json::from_value(json!({"text": "Lunch with Bob tomorrow 12:30"})).unwrap();
        assert_eq!(args.text, "Lunch with Bob tomorrow 12:30");
        assert!(!args.dry_run && args.calendar_id.is_none() && args.tz.is_none());
        assert_eq!(
            serde_json::to_value(&args).unwrap(),
            json!({"text": "Lunch with Bob tomorrow 12:30"})
        );
    }

    #[test]
    fn running_rules_asks_as_their_strongest_action() {
        let tag = RuleAction::Tag { tag: "x".into() };
        let trash = RuleAction::Delete { permanent: false };
        let gone = RuleAction::Delete { permanent: true };
        let forward = RuleAction::Forward {
            to: vec!["a@example.org".into()],
            identity_id: None,
        };
        assert_eq!(run_rules_kind([]), ActionKind::Organize);
        assert_eq!(
            run_rules_kind([&tag, &RuleAction::Stop]),
            ActionKind::Organize
        );
        assert_eq!(run_rules_kind([&tag, &trash]), ActionKind::Trash);
        assert_eq!(run_rules_kind([&trash, &forward]), ActionKind::Send);
        assert_eq!(
            run_rules_kind([&forward, &gone, &tag]),
            ActionKind::PermanentDelete
        );
        let args: RunRulesArgs = serde_json::from_value(json!({"rules": ["receipts"]})).unwrap();
        assert!(args.message_ids.is_empty() && args.folder_id.is_none());
        assert_eq!(tool("run_rules").unwrap().kind, Some(ActionKind::Organize));
    }

    #[test]
    fn args_parse_minimal_and_full_calls() {
        let update: UpdateMessagesArgs =
            serde_json::from_value(json!({"message_ids": ["m1"], "flagged": true})).unwrap();
        assert_eq!(update.flagged, Some(true));
        assert!(!update.archive && update.add_tags.is_empty());
        assert_eq!(
            serde_json::to_value(&update).unwrap(),
            json!({"message_ids": ["m1"], "flagged": true})
        );
        let delete: DeleteMessagesArgs =
            serde_json::from_value(json!({"message_ids": ["m1"], "permanent": true})).unwrap();
        assert!(delete.permanent);
        let draft: CreateDraftArgs = serde_json::from_value(json!({
            "to": ["Ada <ada@example.com>"], "subject": "Hi", "body": "**Hello**",
            "attachments": [{"filename": "a.txt", "data_base64": "aGk="}],
            "idempotency_key": "k-1"
        }))
        .unwrap();
        assert_eq!(draft.format, McpTextFormat::Markdown);
        assert_eq!(draft.attachments[0].filename, "a.txt");
        let respond: RespondToInviteArgs =
            serde_json::from_value(json!({"message_id": "m1", "response": "tentative"})).unwrap();
        assert!(respond.send);
        assert_eq!(respond.response, McpInviteResponse::Tentative);
        let event: UpdateEventArgs =
            serde_json::from_value(json!({"event_id": "e1", "scope": "this-and-following"}))
                .unwrap();
        assert_eq!(event.scope, McpEditScope::ThisAndFollowing);
        let rule: CreateRuleArgs =
            serde_json::from_value(json!({"text": "rule \"x\" {}"})).unwrap();
        assert!(rule.enabled);
        let edit: EditOpenDraftArgs =
            serde_json::from_value(json!({"op": "replace-selection", "text": "x"})).unwrap();
        assert_eq!(edit.op, McpEditOp::ReplaceSelection);
        assert!(
            serde_json::from_value::<RespondToInviteArgs>(json!({"response": "maybe"})).is_err()
        );
    }

    #[test]
    fn formats_and_modes_map_both_ways() {
        for format in [
            McpTextFormat::Text,
            McpTextFormat::Markdown,
            McpTextFormat::Html,
        ] {
            assert_eq!(McpTextFormat::of_mode(format.mode()), format);
        }
        assert_eq!(
            McpTextFormat::Text.mode(),
            crate::accounts::ComposerMode::Plain
        );
    }

    #[test]
    fn results_and_keys() {
        assert_eq!(
            serde_json::to_value(McpWriteResult::Denied {
                confirmation_id: "7".into()
            })
            .unwrap(),
            json!({"status": "denied", "confirmation_id": "7"})
        );
        assert_eq!(
            serde_json::to_value(McpWriteResult::Done {
                op_ids: vec!["op-1".into()],
                created: vec![],
                draft_id: None,
                confirmation_id: None,
                undo: Some(crate::undo::UndoHandle::Mail {
                    batch_id: "batch-1".into()
                }),
            })
            .unwrap(),
            json!({"status": "done", "op_ids": ["op-1"]})
        );
        assert!(is_idempotency_key("abc-123_X"));
        assert!(!is_idempotency_key(""));
        assert!(!is_idempotency_key("with space"));
        assert!(!is_idempotency_key(&"k".repeat(129)));
    }

    #[cfg(feature = "json-schema")]
    #[test]
    fn schemas_are_objects_with_descriptions() {
        let schema = schemars::schema_for!(CreateDraftArgs);
        let value = serde_json::to_value(&schema).unwrap();
        assert_eq!(value["type"], "object");
        assert!(value["properties"]["reply_to_message_id"].is_object());
        let required = value["required"].as_array().cloned().unwrap_or_default();
        assert!(required.is_empty(), "{required:?}");
        let send = serde_json::to_value(schemars::schema_for!(SendMessageArgs)).unwrap();
        assert_eq!(send["required"], json!(["draft_id"]));
    }
}
