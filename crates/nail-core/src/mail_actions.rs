//! Mail actions on conversations (P3, ADR 0164; WP-actions-core).
//!
//! `ApplyMailAction` / `ResolveMailTargets` / `UndoMailAction`:
//!
//! * **Targets** resolve per [`MailAction::reach`] to **every stored copy**
//!   (`nail_store::thread::targets`): a conversation's messages in the
//!   listed folder (a virtual folder: its member folders; none: everywhere
//!   but Drafts, Trash, Junk), plus the user's replies from Sent for the
//!   `whole` actions, or the row's own message for Flag. A remote session's
//!   grant narrows the folders before anything else: it acts on exactly
//!   the conversation it sees and is never refused for hidden messages.
//! * **One batch**: the planned per-message operations are applied
//!   locally, queued and recorded with their inverses in one store
//!   transaction (`Store::apply_mail_batch_part`); the queue groups them
//!   again for the engines (one `UID MOVE` per folder, a Gmail
//!   `batchModify`, an EWS multi-item request). An action on more than
//!   `MAIL_ACTION_PART_MESSAGES` messages runs in parts of that size, one
//!   transaction and one `MailChanged` / `OpsChanged` each, all in the
//!   same batch (R5, ADR 0235).
//! * **Lists** (R5): a list target stands for the rows of its list
//!   (`mail_lists.rs`), resolved [`ROWS_PER_STORE_CALL`] rows per store
//!   call. `ResolveMailTargets` answers a list with the count and an
//!   `as_of` mark (the store's message mark); an apply with the mark
//!   leaves out messages stored after it.
//! * **Agents and plug-ins** (R9, ADR 0259): the mail actions of one
//!   MCP or plug-in write (`update_messages`, `delete_messages` to Trash)
//!   run as steps of **one** batch ([`Service::apply_mail_steps`]), named
//!   after the write's last step (its main action).
//! * **Undo** queues the inverses of a batch (newest first) and marks it
//!   undone; a snooze also cancels its wake timer, a junk verdict its
//!   training. Inverses of messages changed since are skipped.
//! * **Actors**: `user` (the UI), `remote:<session>`, `mcp:<client>`,
//!   `plugin:<id>` — the actor of a batch can undo it, and the local user
//!   any batch, an agent's or a plug-in's too (R9).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use nail_api::agents::ActionActor;
use nail_api::mail_actions::{
    MAIL_ACTION_PART_MESSAGES, MAIL_UNDO_SECS, MAX_MAIL_ACTION_TARGETS, MailActionIssue,
    MailActionKind, MailActionResult, MailTargetResolution, PERMANENT_DELETE_ROLES,
    explicit_target_count, has_list, has_nested_list,
};
use nail_api::{
    AccountId, ApiError, ErrorCode, Event, FolderId, FolderRole, LocalizedMessage, MailAction,
    MailBatchId, MessageId, MessageTarget, MoveTarget, OpId, ThreadId,
};
use nail_store::{
    ConversationFolders, MailBatchApplied, MailBatchPlan, MailBatchUndo, Operation, OwnAddresses,
    TargetMessage, mail_batch_id, parse_mail_batch_id,
};

use crate::conversations::{FolderFilter, as_keep};
use crate::error::Result;
use crate::mail_lists::within;
use crate::service::Service;

/// How many of a Sent folder's newest messages tell which addresses the
/// user writes from (restoring from Trash).
const SENT_SAMPLE: u32 = 200;

/// How many rows one store call resolves (a list of tens of thousands of
/// rows takes a few dozen calls, and other requests get the store between
/// them).
const ROWS_PER_STORE_CALL: usize = 500;

/// The prefix of an `as_of` mark (ADR 0235; opaque to clients): the
/// store's message mark ([`nail_store::Store::message_mark`]) as text.
const MARK_PREFIX: &str = "mark-";

/// An `as_of` mark as the API carries it.
fn mark_text(mark: i64) -> String {
    format!("{MARK_PREFIX}{mark}")
}

/// The store's mark in an `as_of` mark.
fn parse_mark(text: &str) -> Result<i64> {
    text.strip_prefix(MARK_PREFIX)
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| ApiError::invalid_request(format!("invalid as_of mark {text:?}")).into())
}

/// The UI's own actor.
pub(crate) const USER_ACTOR: &str = "user";

/// The batch actor of a remote session.
pub(crate) fn remote_actor(session: &impl std::fmt::Display) -> String {
    format!("remote:{session}")
}

/// The actor prefix of an MCP client.
const MCP_ACTOR_PREFIX: &str = "mcp:";
/// The actor prefix of a plug-in.
const PLUGIN_ACTOR_PREFIX: &str = "plugin:";

/// The batch actor of an MCP client or a plug-in.
pub(crate) fn agent_actor(actor: &ActionActor) -> String {
    match actor {
        ActionActor::McpClient { client_id } => format!("{MCP_ACTOR_PREFIX}{client_id}"),
        ActionActor::Plugin { plugin_id } => format!("{PLUGIN_ACTOR_PREFIX}{plugin_id}"),
    }
}

/// Whose batches `actor` may undo (`only_of` of the store's undo): its
/// own, or for the local user ([`USER_ACTOR`]) any actor's (R9, ADR 0259).
/// Remote sessions, agents and plug-ins never undo another actor's batch.
fn only_of(actor: &str) -> Option<String> {
    (actor != USER_ACTOR).then(|| actor.to_owned())
}

/// The batch a mail action records into: who acts, the batch's kind (the
/// action's, or the write's main action for the steps of an agent's
/// write), and the batch of the parts or steps before.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Batch<'a> {
    pub(crate) actor: &'a str,
    pub(crate) kind: MailActionKind,
    pub(crate) into: Option<i64>,
}

/// A mail action that reached no message.
pub(crate) fn no_messages() -> crate::error::CoreError {
    nail_mcp::mail_steps::no_messages().into()
}

/// How many messages `resolved` reach in all.
fn resolved_messages(resolved: &[Resolved]) -> usize {
    resolved.iter().map(|r| r.messages.len()).sum()
}

/// What resolving a message row that is no longer stored does.
#[derive(Debug, Clone, Copy)]
enum Gone {
    /// Fail with `not_found` (a message named one by one).
    Fail,
    /// Reach nothing (a whole list's rows and exceptions).
    Skip,
}

/// The messages a set of targets resolves to.
pub(crate) struct Resolved {
    pub(crate) messages: Vec<TargetMessage>,
    /// The distinct conversations the rows reached: two rows of one
    /// conversation (two search hits in it) count once, so there are
    /// never more conversations than messages.
    pub(crate) conversations: u32,
}

impl Resolved {
    fn ids(&self) -> Vec<MessageId> {
        self.messages.iter().map(|m| m.id.clone()).collect()
    }
}

/// The conversation a row stands for (`None` for a message row).
fn conversation_of(row: &MessageTarget) -> Option<&ThreadId> {
    match row {
        MessageTarget::Conversation(c) => Some(&c.thread_id),
        MessageTarget::Message { .. } | MessageTarget::List(_) => None,
    }
}

/// Which messages a row reaches.
#[derive(Debug, Clone, Copy)]
struct Reach {
    /// The messages of a conversation row.
    reach: nail_api::mail_actions::ConversationReach,
    /// Leave out messages already in Trash (Trash never deletes for good).
    trash: bool,
}

impl Reach {
    /// The reach of a mail action.
    fn of(action: &MailAction) -> Self {
        Self {
            reach: action.reach(),
            trash: matches!(action, MailAction::Trash),
        }
    }
}

/// The `as_of` mark of an answer about `targets`: a list's own mark, else
/// the store's mark `fresh` taken for the answer (`None` without a list).
fn answer_mark(targets: &[MessageTarget], fresh: Option<i64>) -> Option<String> {
    targets
        .iter()
        .find_map(|t| match t {
            MessageTarget::List(l) => l.as_of.clone(),
            _ => None,
        })
        .or_else(|| fresh.map(mark_text))
}

/// The checks every target set passes before it is resolved: at least one
/// target, not too many rows named one by one, no list inside a list.
fn check_targets(targets: &[MessageTarget]) -> Result<()> {
    if targets.is_empty() {
        return Err(issue(MailActionIssue::NoTargets, "no targets").into());
    }
    if explicit_target_count(targets) > MAX_MAIL_ACTION_TARGETS {
        return Err(issue(
            MailActionIssue::TooManyTargets,
            &format!("at most {MAX_MAIL_ACTION_TARGETS} rows named one by one"),
        )
        .into());
    }
    if has_nested_list(targets) {
        return Err(issue(
            MailActionIssue::NestedList,
            "a list among a list's exceptions",
        )
        .into());
    }
    Ok(())
}

fn issue(issue: MailActionIssue, detail: &str) -> ApiError {
    ApiError::invalid_localized(detail.to_owned(), issue.message_id())
}

impl Service {
    /// Resolves `targets` for `action` within `filter` (a remote session's
    /// grant; `None` = everything). A list target (R5, ADR 0235) stands for
    /// its rows, each resolved like the target it stands for, minus the
    /// messages its exceptions resolve to, and — with an `as_of` mark, or
    /// `fresh` for a list without one — minus the messages stored after the
    /// mark. No limit on the messages: large actions run in parts
    /// ([`MAIL_ACTION_PART_MESSAGES`]).
    pub(crate) async fn resolve_targets(
        &self,
        targets: &[MessageTarget],
        action: &MailAction,
        filter: Option<&FolderFilter>,
        fresh: Option<i64>,
    ) -> Result<Resolved> {
        check_targets(targets)?;
        if action.is_empty() {
            return Err(issue(MailActionIssue::NothingToChange, "nothing to change").into());
        }
        let out = self
            .resolve_reach(targets, Reach::of(action), filter, fresh)
            .await?;
        if matches!(action, MailAction::DeletePermanently)
            && let Some(m) = out.messages.iter().find(|m| !deletes_permanently(&m.role))
        {
            return Err(issue(
                MailActionIssue::NotInTrash,
                &format!("message {} is not in Trash or Junk", m.id),
            )
            .into());
        }
        Ok(out)
    }

    /// The messages a tag change on `targets` reaches, with the `as_of`
    /// mark an answer about them carries (R12, ADR 0272: `GetTagStates`
    /// counts what `MailAction::Tags` would change; an empty tag change is
    /// no error here). Errors as for `ResolveMailTargets`.
    pub(crate) async fn resolve_tag_reach(
        &self,
        targets: &[MessageTarget],
        filter: Option<&FolderFilter>,
    ) -> Result<(Vec<MessageId>, Option<String>)> {
        check_targets(targets)?;
        let fresh = self.fresh_mark(targets).await?;
        let tags = MailAction::Tags {
            add: Vec::new(),
            remove: Vec::new(),
        };
        let resolved = self
            .resolve_reach(targets, Reach::of(&tags), filter, fresh)
            .await?;
        Ok((resolved.ids(), answer_mark(targets, fresh)))
    }

    /// The store's message mark now when a target is a list (what an
    /// answer counts up to), `None` without a list.
    async fn fresh_mark(&self, targets: &[MessageTarget]) -> Result<Option<i64>> {
        if !has_list(targets) {
            return Ok(None);
        }
        Ok(Some(
            self.inner
                .store
                .call(nail_store::Store::message_mark)
                .await?,
        ))
    }

    /// [`Self::resolve_targets`] after its checks: the rows and lists of
    /// `targets` in `reach`, each message once.
    async fn resolve_reach(
        &self,
        targets: &[MessageTarget],
        reach: Reach,
        filter: Option<&FolderFilter>,
        fresh: Option<i64>,
    ) -> Result<Resolved> {
        let own = self.own_addresses_by_account().await?;
        let mut out = Resolved {
            messages: Vec::new(),
            conversations: 0,
        };
        let mut seen = HashSet::new();
        let mut threads: HashSet<ThreadId> = HashSet::new();
        let mut push = |out: &mut Resolved, picked: Vec<TargetMessage>, row: Option<&ThreadId>| {
            if let Some(thread) = row
                && !picked.is_empty()
                && threads.insert(thread.clone())
            {
                out.conversations += 1;
            }
            for message in picked {
                if seen.insert(message.id.clone()) {
                    out.messages.push(message);
                }
            }
        };
        let rows: Vec<MessageTarget> = targets
            .iter()
            .filter(|t| !matches!(t, MessageTarget::List(_)))
            .cloned()
            .collect();
        for (row, picked) in rows.iter().zip(
            self.resolve_rows(&rows, reach, filter, &own, Gone::Fail)
                .await?,
        ) {
            push(&mut out, picked, conversation_of(row));
        }
        for target in targets {
            let MessageTarget::List(list) = target else {
                continue;
            };
            for (row, picked) in self.resolve_list(list, reach, filter, &own, fresh).await? {
                push(&mut out, picked, conversation_of(&row));
            }
        }
        // Grouped by account and folder (stable), so the queue hands each
        // folder's operations to the engine together (one `UID MOVE` per
        // folder, not one per alternating Inbox / Sent message), and each
        // part of a large action holds whole folders where it can.
        out.messages
            .sort_by(|a, b| (&a.account_id, &a.folder_id).cmp(&(&b.account_id, &b.folder_id)));
        Ok(out)
    }

    /// The rows of a list target with the messages each stands for (in
    /// `reach`), minus the messages its exceptions resolve to, and — with
    /// an `as_of` mark, or `fresh` for a list without one — minus the
    /// messages stored after the mark.
    async fn resolve_list(
        &self,
        list: &nail_api::ListTarget,
        reach: Reach,
        filter: Option<&FolderFilter>,
        own: &OwnAddresses,
        fresh: Option<i64>,
    ) -> Result<Vec<(MessageTarget, Vec<TargetMessage>)>> {
        let mark = match &list.as_of {
            Some(text) => Some(parse_mark(text)?),
            None => fresh,
        };
        let except: HashSet<MessageId> = self
            .resolve_rows(&list.except, reach, filter, own, Gone::Skip)
            .await?
            .into_iter()
            .flat_map(|picked| picked.into_iter().map(|m| m.id))
            .collect();
        let rows = self.mail_list_rows(&list.list, filter).await?;
        let resolved = self
            .resolve_rows(&rows, reach, filter, own, Gone::Skip)
            .await?;
        Ok(rows
            .into_iter()
            .zip(resolved)
            .map(|(row, mut picked)| {
                picked.retain(|m| {
                    !except.contains(&m.id)
                        && mark.is_none_or(|mark| m.listed_seq <= mark)
                        && within(filter, &m.folder_id, &m.account_id)
                });
                (row, picked)
            })
            .collect())
    }

    /// The messages a whole list stands for when rules run on it (R8, ADR
    /// 0251): each row as a picked row in the "listed" reach (a
    /// conversation = its messages in the listed folder), minus the
    /// exceptions, only those stored at the list's `as_of` mark (or now);
    /// each message once, grouped by account and folder.
    pub(crate) async fn list_target_messages(
        &self,
        list: &nail_api::ListTarget,
        filter: Option<&FolderFilter>,
    ) -> Result<Vec<MessageId>> {
        if has_nested_list(&list.except) {
            return Err(issue(
                MailActionIssue::NestedList,
                "a list among a list's exceptions",
            )
            .into());
        }
        let own = self.own_addresses_by_account().await?;
        let now = self
            .inner
            .store
            .call(nail_store::Store::message_mark)
            .await?;
        let reach = Reach {
            reach: nail_api::mail_actions::ConversationReach::Listed,
            trash: false,
        };
        let mut seen = HashSet::new();
        let mut messages: Vec<TargetMessage> = self
            .resolve_list(list, reach, filter, &own, Some(now))
            .await?
            .into_iter()
            .flat_map(|(_, picked)| picked)
            .filter(|m| seen.insert(m.id.clone()))
            .collect();
        messages.sort_by(|a, b| (&a.account_id, &a.folder_id).cmp(&(&b.account_id, &b.folder_id)));
        Ok(messages.into_iter().map(|m| m.id).collect())
    }

    /// The messages each row target (a message or a conversation) reaches,
    /// in order. A
    /// message row no longer stored fails with `not_found`, or reaches
    /// nothing with [`Gone::Skip`] (a whole list's rows and exceptions: a
    /// message removed meanwhile is simply gone). Trash
    /// never deletes for good: for Trash, messages already in Trash are
    /// left out (Delete permanently has its own scope and question). The
    /// rows are read [`ROWS_PER_STORE_CALL`] at a time, so a list of tens
    /// of thousands of rows costs a few dozen store calls, and other
    /// requests get the store in between.
    async fn resolve_rows(
        &self,
        rows: &[MessageTarget],
        reach: Reach,
        filter: Option<&FolderFilter>,
        own: &OwnAddresses,
        gone: Gone,
    ) -> Result<Vec<Vec<TargetMessage>>> {
        let mut scopes: HashMap<FolderId, ConversationFolders> = HashMap::new();
        for row in rows {
            match row {
                MessageTarget::Conversation(c) => {
                    if let Some(folder) = &c.folder_id
                        && !scopes.contains_key(folder)
                    {
                        let scope = self.conversation_scope(folder, filter).await?;
                        scopes.insert(folder.clone(), scope);
                    }
                }
                MessageTarget::Message { .. } => {}
                MessageTarget::List(_) => {
                    return Err(issue(MailActionIssue::NestedList, "a list is not a row").into());
                }
            }
        }
        let scopes = Arc::new(scopes);
        let Reach { reach, trash } = reach;
        let mut out = Vec::with_capacity(rows.len());
        for chunk in rows.chunks(ROWS_PER_STORE_CALL) {
            let (chunk, scopes, own, keep) =
                (chunk.to_vec(), scopes.clone(), own.clone(), filter.cloned());
            let part = self
                .inner
                .store
                .call(move |s| {
                    let mut out = Vec::with_capacity(chunk.len());
                    for row in &chunk {
                        let mut picked = match row {
                            MessageTarget::Conversation(c) => {
                                let scope = c.folder_id.as_ref().and_then(|f| scopes.get(f));
                                s.conversation_targets(
                                    &c.thread_id,
                                    scope,
                                    &own,
                                    as_keep(keep.as_ref()),
                                    reach,
                                )?
                            }
                            MessageTarget::Message { message_id } => {
                                let id = std::slice::from_ref(message_id);
                                match gone {
                                    Gone::Fail => s.target_messages(id)?,
                                    Gone::Skip => s.stored_target_messages(id)?,
                                }
                            }
                            MessageTarget::List(_) => Vec::new(),
                        };
                        if trash {
                            picked.retain(|m| m.role != "trash");
                        }
                        out.push(picked);
                    }
                    Ok(out)
                })
                .await?;
            out.extend(part);
        }
        Ok(out)
    }

    /// `ResolveMailTargets`. With a list among the targets the answer
    /// carries the count only and an `as_of` mark: the list's own mark, or
    /// the store's mark now (the count leaves out what came later, so the
    /// apply with that mark acts on exactly what was counted).
    pub(crate) async fn resolve_mail_targets(
        &self,
        targets: &[MessageTarget],
        action: &MailAction,
        filter: Option<&FolderFilter>,
    ) -> Result<MailTargetResolution> {
        let list = has_list(targets);
        let fresh = self.fresh_mark(targets).await?;
        let resolved = self.resolve_targets(targets, action, filter, fresh).await?;
        let accounts: BTreeSet<AccountId> = resolved
            .messages
            .iter()
            .map(|m| m.account_id.clone())
            .collect();
        Ok(MailTargetResolution {
            // A list's ids can be many: the count only (ADR 0235).
            message_ids: if list { Vec::new() } else { resolved.ids() },
            messages: u32::try_from(resolved.messages.len()).unwrap_or(u32::MAX),
            account_ids: accounts.into_iter().collect(),
            conversations: resolved.conversations,
            as_of: answer_mark(targets, fresh),
        })
    }
}

/// A part's batch as the store records it ([`MailBatchPlan`]), owned so a
/// blocking call can take it.
struct PartPlan {
    actor: String,
    kind: MailActionKind,
    into: Option<i64>,
    conversations: u32,
    undoable: bool,
    now: i64,
}

impl PartPlan {
    /// The batch of a part: `who` = the batch, the action's conversations
    /// and whether it is still undoable.
    fn of(now: i64, who: (Batch<'_>, u32, bool)) -> Self {
        let (Batch { actor, kind, into }, conversations, undoable) = who;
        Self {
            actor: actor.to_owned(),
            kind,
            into,
            conversations,
            undoable,
            now,
        }
    }

    /// Applies, queues and records `operations` (with `snoozes`) in one
    /// store transaction.
    fn commit(
        &self,
        store: &nail_store::Store,
        operations: &[Operation],
        snoozes: &[nail_store::NewSnooze],
    ) -> nail_store::Result<MailBatchApplied> {
        store.apply_mail_batch_part(
            &MailBatchPlan {
                actor: &self.actor,
                kind: self.kind.as_str(),
                conversations: self.conversations,
                undoable: self.undoable,
                now: self.now,
                snoozes,
            },
            self.into,
            operations,
        )
    }
}

/// The operations of a part that were queued: operations on messages that
/// vanished in the transaction were never queued, and the answer names
/// what was done.
fn done_operations(operations: Vec<Operation>, applied: &MailBatchApplied) -> Vec<Operation> {
    operations
        .into_iter()
        .filter(|op| !applied.gone.contains(op.message_id()))
        .collect()
}

impl Service {
    /// The per-message operations of `action` on `messages`.
    async fn plan_mail_action(
        &self,
        messages: &[TargetMessage],
        action: &MailAction,
    ) -> Result<Vec<Operation>> {
        let ids: Vec<MessageId> = messages.iter().map(|m| m.id.clone()).collect();
        let flags = |change: nail_store::FlagChange| -> Vec<Operation> {
            ids.iter()
                .map(|id| Operation::UpdateFlags {
                    message_id: id.clone(),
                    change: change.clone(),
                })
                .collect()
        };
        Ok(match action {
            MailAction::Archive => {
                // Messages already in their account's Archive stay.
                let movable: Vec<MessageId> = messages
                    .iter()
                    .filter(|m| m.role != "archive")
                    .map(|m| m.id.clone())
                    .collect();
                self.plan_moves(&movable, &MoveTarget::Role(FolderRole::Archive))
                    .await?
            }
            MailAction::Move { target } => {
                let moves = self.plan_moves(&ids, target).await?;
                self.restore_own_to_sent(messages, moves).await?
            }
            MailAction::Trash | MailAction::DeletePermanently => ids
                .iter()
                .map(|id| Operation::DeleteMessage {
                    message_id: id.clone(),
                    permanent: matches!(action, MailAction::DeletePermanently),
                    source: None,
                    trash_folder_id: None,
                })
                .collect(),
            MailAction::MarkRead { read } => flags(nail_store::FlagChange {
                seen: Some(*read),
                ..nail_store::FlagChange::default()
            }),
            MailAction::Flag { flagged } => flags(nail_store::FlagChange {
                flagged: Some(*flagged),
                ..nail_store::FlagChange::default()
            }),
            MailAction::Tags { add, remove } => {
                for tag in add.iter().chain(remove) {
                    if !crate::mail::is_valid_tag(tag) {
                        return Err(
                            ApiError::invalid_request(format!("invalid tag {tag:?}")).into()
                        );
                    }
                }
                let mut change = nail_store::FlagChange {
                    add_tags: add.clone(),
                    remove_tags: remove.clone(),
                    ..nail_store::FlagChange::default()
                };
                // R11 (ADR 0269): tag actions never touch system keywords.
                crate::user_tags::drop_system_keywords(&mut change);
                if change.is_empty() {
                    return Err(ApiError::invalid_request("the tag change changes nothing").into());
                }
                flags(change)
            }
            // Planned with its records ([`Self::snooze_part`]).
            MailAction::Snooze { .. } => {
                return Err(ApiError::internal("a snooze is planned with its records").into());
            }
            MailAction::Junk { junk } => {
                let (ops, _) = self.plan_mark_junk(ids, *junk).await?;
                self.triage_operations(ops).await?
            }
        })
    }

    /// Moves from Trash to an Inbox put the user's own messages (the
    /// replies a Delete took from Sent) back into the account's Sent folder
    /// instead, like Gmail's restore. "Own" = sent from one of the account's
    /// addresses, or from an address the account's Sent folder sends from
    /// (its newest [`SENT_SAMPLE`] messages: the addresses the user really
    /// writes from, also when the account's configured address differs).
    async fn restore_own_to_sent(
        &self,
        messages: &[TargetMessage],
        moves: Vec<Operation>,
    ) -> Result<Vec<Operation>> {
        let from_trash: Vec<MessageId> = messages
            .iter()
            .filter(|m| m.role == "trash")
            .map(|m| m.id.clone())
            .collect();
        if from_trash.is_empty() {
            return Ok(moves);
        }
        let mut own = self.own_addresses_by_account().await?;
        self.inner
            .store
            .call(move |s| {
                let summaries = s.message_summaries(&from_trash)?;
                let accounts: BTreeSet<AccountId> =
                    summaries.iter().map(|m| m.account_id.clone()).collect();
                for account in accounts {
                    if let Some(sent) = s.folder_with_role(&account, FolderRole::Sent)? {
                        for m in s.list_messages(&sent, 0, SENT_SAMPLE)?.messages {
                            if let Some(from) = &m.from {
                                own.add(&account, &from.email);
                            }
                        }
                    }
                }
                let mut out = Vec::with_capacity(moves.len());
                for op in moves {
                    let Operation::MoveMessage {
                        message_id,
                        target_folder_id,
                        source,
                    } = op
                    else {
                        out.push(op);
                        continue;
                    };
                    let mine = summaries.iter().find(|m| m.id == message_id).filter(|m| {
                        m.from
                            .as_ref()
                            .is_some_and(|a| own.is_mine(&m.account_id, &a.email))
                    });
                    let sent = match mine {
                        Some(m) if s.get_folder(&target_folder_id)?.role == FolderRole::Inbox => {
                            s.folder_with_role(&m.account_id, FolderRole::Sent)?
                        }
                        _ => None,
                    };
                    out.push(Operation::MoveMessage {
                        message_id,
                        target_folder_id: sent.unwrap_or(target_folder_id),
                        source,
                    });
                }
                Ok(out)
            })
            .await
            .map_err(Into::into)
    }

    /// `ApplyMailAction` as `actor` within `filter`. An action on more than
    /// [`MAIL_ACTION_PART_MESSAGES`] messages runs in parts (R5, ADR 0235):
    /// each part is planned, applied locally, queued and recorded in its own
    /// store transaction (so the store stays free for the UI in between)
    /// and joins the first part's batch, so one undo reverses the whole
    /// action. Each part sends one `MailChanged` and one `OpsChanged`,
    /// never one event per message. When a later part fails, the parts
    /// done stay applied and undoable: the answer names what was done.
    pub(crate) async fn apply_mail_action(
        &self,
        targets: &[MessageTarget],
        action: MailAction,
        filter: Option<&FolderFilter>,
        actor: &str,
    ) -> Result<MailActionResult> {
        let resolved = self.resolve_targets(targets, &action, filter, None).await?;
        let batch = Batch {
            actor,
            kind: action.kind(),
            into: None,
        };
        self.apply_resolved(&resolved, action, batch, MAIL_ACTION_PART_MESSAGES)
            .await?
            .ok_or_else(no_messages)
    }

    /// The mail actions of one write of an MCP client or plug-in as one
    /// batch of `actor` (R9, ADR 0259): every step is resolved first (an
    /// invalid one changes nothing), then applied in order, each joining
    /// the batch of the steps before, so one undo reverses the whole
    /// write. The batch is named after the last step (the write's main
    /// action: archive after its flag changes). A step that reaches nothing
    /// to change (an archive of archived mail) is left out; when a later
    /// step fails, the steps done stay applied and undoable and the answer
    /// counts the messages of the steps not done as left out.
    pub(crate) async fn apply_mail_steps(
        &self,
        steps: &[nail_mcp::MailStep],
        actor: &str,
    ) -> Result<MailActionResult> {
        let Some(last) = steps.last() else {
            return Err(issue(MailActionIssue::NoTargets, "no targets").into());
        };
        let kind = last.action.kind();
        let mut resolved = Vec::with_capacity(steps.len());
        for step in steps {
            let mut reached = self
                .resolve_targets(&step.targets, &step.action, None, None)
                .await?;
            // Conversations the tool resolved within the grant.
            reached.conversations = reached.conversations.max(step.conversations);
            resolved.push(reached);
        }
        let mut results: Vec<MailActionResult> = Vec::new();
        let mut into = None;
        for (n, (step, reached)) in steps.iter().zip(&resolved).enumerate() {
            let batch = Batch { actor, kind, into };
            let part = MAIL_ACTION_PART_MESSAGES;
            match self
                .apply_resolved(reached, step.action.clone(), batch, part)
                .await
            {
                Ok(Some(result)) => {
                    into = result
                        .batch_id
                        .as_ref()
                        .and_then(|b| parse_mail_batch_id(b.as_str()));
                    results.push(result);
                }
                Ok(None) => {}
                Err(err) if results.is_empty() => return Err(err),
                Err(err) => {
                    let left = resolved_messages(&resolved[n..]);
                    tracing::warn!(%err, step = n, left, "a later step of an agent's mail write failed; the steps done stay");
                    if let Some(first) = results.first_mut() {
                        first.left_out = first
                            .left_out
                            .saturating_add(u32::try_from(left).unwrap_or(u32::MAX));
                    }
                    break;
                }
            }
        }
        let mut result =
            nail_mcp::mail_steps::merge_mail_results(results).ok_or_else(no_messages)?;
        result.kind = kind;
        Ok(result)
    }

    /// Applies resolved messages in parts of `part_size` into `target` (see
    /// [`Self::apply_mail_action`]); `None` when no message was left to act
    /// on.
    async fn apply_resolved(
        &self,
        resolved: &Resolved,
        action: MailAction,
        target: Batch<'_>,
        part_size: usize,
    ) -> Result<Option<MailActionResult>> {
        if resolved.messages.is_empty() {
            return Ok(None);
        }
        let Batch { actor, kind, into } = target;
        let now = self.triage_now();
        let mut batch: Option<i64> = into;
        let mut undoable = action.undoable();
        let mut op_ids = Vec::new();
        let mut message_ids: Vec<MessageId> = Vec::new();
        let mut named: HashSet<MessageId> = HashSet::new();
        let mut done: Vec<&TargetMessage> = Vec::new();
        let mut left_out = 0_usize;
        let parts: Vec<&[TargetMessage]> = resolved.messages.chunks(part_size.max(1)).collect();
        for (n, part) in parts.iter().copied().enumerate() {
            let into = Batch {
                actor,
                kind,
                into: batch,
            };
            let who = (into, resolved.conversations, undoable);
            let applied = match self.apply_part(part, &action, now, who).await {
                Ok(applied) => applied,
                Err(err) => {
                    if n == 0 {
                        return Err(err);
                    }
                    // The parts done stay applied and undoable; the answer
                    // says how many messages were left as they were.
                    left_out = parts[n..].iter().map(|p| p.len()).sum();
                    tracing::warn!(%err, part = n, left_out, "a later part of a mail action failed; the parts done stay");
                    break;
                }
            };
            let Some((operations, applied)) = applied else {
                continue;
            };
            if !applied.undoable || !undoable {
                undoable = false;
            }
            batch = applied.batch;
            for op in &operations {
                if named.insert(op.message_id().clone()) {
                    message_ids.push(op.message_id().clone());
                }
            }
            done.extend(part);
            op_ids.extend(self.announce_enqueued(&applied.queued));
        }
        if message_ids.is_empty() {
            return Ok(None);
        }
        match &action {
            MailAction::Snooze { .. } => {
                self.inner.snooze.wake.notify_one();
                self.broadcast(Event::SnoozeChanged);
            }
            MailAction::Junk { .. } => {
                let accounts: BTreeSet<AccountId> =
                    done.iter().map(|m| m.account_id.clone()).collect();
                for account_id in accounts {
                    self.broadcast(Event::JunkStatusChanged { account_id });
                }
            }
            _ => {}
        }
        Ok(Some(MailActionResult {
            batch_id: batch.map(|n| MailBatchId(mail_batch_id(n))),
            op_ids,
            kind,
            message_ids,
            conversations: resolved.conversations,
            undo_until: batch.map(|_| nail_store::undo_until(now, MAIL_UNDO_SECS)),
            left_out: u32::try_from(left_out).unwrap_or(u32::MAX),
        }))
    }

    /// Plans and applies one part of a mail action in one store
    /// transaction, joining the batch of the parts (or steps) before.
    /// `None` when the part plans no operation. `who` = the batch, the
    /// action's conversations and whether it is still undoable. Messages
    /// removed since the action was resolved (deleted elsewhere, expunged
    /// by the sync) are left out, not an error: before planning, and in
    /// the transaction itself ([`Store::apply_mail_batch_part`]); a message
    /// that vanishes while the part is planned makes it plan once more.
    ///
    /// [`Store::apply_mail_batch_part`]: nail_store::Store::apply_mail_batch_part
    async fn apply_part(
        &self,
        part: &[TargetMessage],
        action: &MailAction,
        now: i64,
        who: (Batch<'_>, u32, bool),
    ) -> Result<Option<(Vec<Operation>, MailBatchApplied)>> {
        let mut retried = false;
        loop {
            let stored = self.still_stored(part).await?;
            if stored.is_empty() {
                return Ok(None);
            }
            let applied = match action {
                MailAction::Snooze {
                    until,
                    wake_folder_id,
                } => {
                    self.snooze_part(&stored, until, wake_folder_id.clone(), now, who)
                        .await
                }
                _ => match self.plan_mail_action(&stored, action).await {
                    Ok(operations) => return self.apply_planned(operations, now, who).await,
                    Err(err) => Err(err),
                },
            };
            match applied {
                Ok(applied) => return Ok(applied),
                Err(err) if !retried && err.code() == ErrorCode::NotFound => retried = true,
                Err(err) => return Err(err),
            }
        }
    }

    /// The messages of `part` still stored (one store call).
    async fn still_stored(&self, part: &[TargetMessage]) -> Result<Vec<TargetMessage>> {
        let ids: Vec<MessageId> = part.iter().map(|m| m.id.clone()).collect();
        let stored: HashSet<MessageId> = self
            .inner
            .store
            .call(move |s| s.stored_target_messages(&ids))
            .await?
            .into_iter()
            .map(|m| m.id)
            .collect();
        Ok(part
            .iter()
            .filter(|m| stored.contains(&m.id))
            .cloned()
            .collect())
    }

    /// Applies a part's planned operations in one store transaction.
    pub(crate) async fn apply_planned(
        &self,
        operations: Vec<Operation>,
        now: i64,
        who: (Batch<'_>, u32, bool),
    ) -> Result<Option<(Vec<Operation>, MailBatchApplied)>> {
        if operations.is_empty() {
            return Ok(None);
        }
        let part = PartPlan::of(now, who);
        let planned = operations.clone();
        let applied = self
            .inner
            .store
            .call(move |s| part.commit(s, &planned, &[]))
            .await?;
        Ok(Some((done_operations(operations, &applied), applied)))
    }

    /// Snoozes one part of a snooze action (R15, ADR 0281): the snooze
    /// records are stored in the transaction that applies and queues the
    /// part's writes and records its batch ([`Service::snooze_now`]), so a
    /// failed part stores nothing. A snooze that only repeats a stored one
    /// plans no write: its record is stored, and the part answers `None`.
    async fn snooze_part(
        &self,
        part: &[TargetMessage],
        until: &str,
        wake_folder: Option<FolderId>,
        now: i64,
        who: (Batch<'_>, u32, bool),
    ) -> Result<Option<(Vec<Operation>, MailBatchApplied)>> {
        let ids: Vec<MessageId> = part.iter().map(|m| m.id.clone()).collect();
        let until = crate::snooze::snooze_time(until, &ids)?;
        let batch = PartPlan::of(now, who);
        let (applied, operations) = self
            .blocking(move |service| {
                service.snooze_now(&ids, until, wake_folder.as_ref(), |store, snoozes, ops| {
                    if ops.is_empty() {
                        store.snooze_hidden(snoozes, &[])?;
                        return Ok((None, Vec::new()));
                    }
                    let applied = batch.commit(store, ops, snoozes)?;
                    let gone = applied.gone.clone();
                    Ok((Some(applied), gone))
                })
            })
            .await?;
        Ok(applied.map(|applied| (done_operations(operations, &applied), applied)))
    }

    /// `UndoMailAction` as `actor`: the actor's own batch only, or for the
    /// local user ([`USER_ACTOR`]) a batch of any actor, an agent's or a
    /// plug-in's too (R9, ADR 0259). A large
    /// batch is undone in parts of [`MAIL_ACTION_PART_MESSAGES`] inverses,
    /// each in its own store transaction with one `MailChanged` and one
    /// `OpsChanged`.
    pub(crate) async fn undo_mail_action(
        &self,
        batch: &MailBatchId,
        actor: &str,
    ) -> Result<Vec<OpId>> {
        let expired = || -> crate::error::CoreError {
            ApiError::not_found(format!("batch {batch}"))
                .with_localized(LocalizedMessage::new(
                    MailActionIssue::UndoExpired.message_id(),
                ))
                .into()
        };
        let Some(n) = parse_mail_batch_id(batch.as_str()) else {
            return Err(expired());
        };
        let (only_of, now) = (only_of(actor), self.triage_now());
        let who = only_of.clone();
        let undone = self
            .inner
            .store
            .call(move |s| {
                s.undo_mail_batch_part(n, who.as_deref(), now, MAIL_ACTION_PART_MESSAGES)
            })
            .await?;
        let (record, queued, mut skipped, mut rest) = match undone {
            MailBatchUndo::Undone {
                record,
                queued,
                skipped,
                rest,
            } => (record, queued, skipped, rest),
            MailBatchUndo::Expired => return Err(expired()),
            MailBatchUndo::UndoneAlready => {
                return Err(ApiError::new(
                    ErrorCode::Conflict,
                    format!("batch {batch} was undone already"),
                )
                .with_localized(LocalizedMessage::new(
                    MailActionIssue::UndoneAlready.message_id(),
                ))
                .into());
            }
        };
        let mut op_ids = self.announce_enqueued(&queued);
        while let Some(below) = rest {
            let who = only_of.clone();
            match self
                .inner
                .store
                .call(move |s| {
                    s.undo_mail_batch_rest(n, who.as_deref(), below, MAIL_ACTION_PART_MESSAGES)
                })
                .await
            {
                Ok(Some(part)) => {
                    skipped += part.skipped;
                    rest = part.rest;
                    op_ids.extend(self.announce_enqueued(&part.queued));
                }
                Ok(None) => break,
                Err(err) => {
                    tracing::warn!(%batch, %err, "a later part of an undo failed; the parts done stay");
                    break;
                }
            }
        }
        if skipped > 0 {
            tracing::info!(%batch, skipped, "undo skipped messages that moved on since");
        }
        let kind = MailActionKind::ALL
            .iter()
            .copied()
            .find(|k| k.as_str() == record.kind);
        match kind {
            Some(MailActionKind::Snooze) => {
                self.forget_snoozes(record.message_ids.clone()).await?;
            }
            // A user's mark trained the classifier; a junk filter run
            // (`JunkRun`) did not, so it has nothing to untrain and must not
            // erase training done since (R10, ADR 0264).
            Some(MailActionKind::Junk | MailActionKind::NotJunk) => {
                for account_id in self.untrain_junk(record.message_ids.clone()).await? {
                    self.broadcast(Event::JunkStatusChanged { account_id });
                }
            }
            _ => {}
        }
        Ok(op_ids)
    }
}

/// Whether messages of a folder of `role` (its wire name) can be deleted
/// for good ([`PERMANENT_DELETE_ROLES`]).
fn deletes_permanently(role: &str) -> bool {
    serde_json::from_value::<FolderRole>(serde_json::Value::String(role.to_owned()))
        .is_ok_and(|role| PERMANENT_DELETE_ROLES.contains(&role))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempService;

    #[test]
    fn only_trash_and_junk_delete_for_good() {
        for role in ["trash", "junk"] {
            assert!(deletes_permanently(role), "{role}");
        }
        for role in ["inbox", "sent", "drafts", "archive", "other", "", "Trash"] {
            assert!(!deletes_permanently(role), "{role}");
        }
    }
    use nail_api::testing;

    /// Plain messages `ids` in `folder` of `account`, as the action resolved
    /// them.
    fn stored(t: &TempService, account: &str, folder: &str, ids: &[&str]) -> Vec<TargetMessage> {
        let store = t.service.store();
        let messages: Vec<nail_store::StoredMessage> = ids
            .iter()
            .map(|id| nail_store::StoredMessage::new(testing::summary(id, account, folder)))
            .collect();
        store.upsert_messages(&messages).unwrap();
        let ids: Vec<MessageId> = ids.iter().map(|id| MessageId::from(*id)).collect();
        store.target_messages(&ids).unwrap()
    }

    /// A second account, "other", with an inbox `other-In` and no
    /// Archive folder (archiving its mail fails).
    fn other_account_without_archive(t: &TempService) {
        let store = t.service.store();
        store
            .upsert_account(&testing::account("other", nail_api::AccountKind::Local))
            .unwrap();
        store
            .upsert_folder(&testing::folder(
                "other-In",
                "other",
                "INBOX",
                FolderRole::Inbox,
            ))
            .unwrap();
    }

    fn resolved(messages: Vec<TargetMessage>) -> Resolved {
        Resolved {
            messages,
            conversations: 0,
        }
    }

    fn inbox(t: &TempService) -> FolderId {
        role_folder(t, FolderRole::Inbox)
    }

    /// The demo account's folder with `role`.
    fn role_folder(t: &TempService, role: FolderRole) -> FolderId {
        t.service
            .store()
            .folder_with_role(&crate::demo::DEMO_ACCOUNT_ID.into(), role)
            .unwrap()
            .unwrap()
    }

    #[tokio::test]
    async fn a_message_of_a_later_part_that_vanished_is_left_out() {
        let t = TempService::seeded();
        let inbox = inbox(&t);
        let messages = stored(
            &t,
            crate::demo::DEMO_ACCOUNT_ID,
            inbox.as_str(),
            &["g-1", "g-2", "g-3"],
        );
        // The sync expunges g-2 while the first part runs.
        assert!(t.service.store().delete_message(&"g-2".into()).unwrap());
        for part_size in [1, 2] {
            let result = t
                .service
                .apply_resolved(
                    &resolved(messages.clone()),
                    MailAction::Flag {
                        flagged: part_size == 1,
                    },
                    user(MailActionKind::Flag),
                    part_size,
                )
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                result.message_ids,
                [MessageId::from("g-1"), MessageId::from("g-3")],
                "parts of {part_size}"
            );
            assert_eq!(result.left_out, 0);
            assert!(result.batch_id.is_some(), "one undoable batch");
        }
    }

    #[tokio::test]
    async fn a_later_part_that_fails_is_reported_as_left_out() {
        let t = TempService::seeded();
        let store = t.service.store();
        // A second account without an Archive folder: its part fails.
        other_account_without_archive(&t);
        store
            .upsert_folder(&testing::folder(
                "demo-Arch",
                crate::demo::DEMO_ACCOUNT_ID,
                "Archived",
                FolderRole::Archive,
            ))
            .unwrap();
        let inbox = inbox(&t);
        let mut messages = stored(&t, crate::demo::DEMO_ACCOUNT_ID, inbox.as_str(), &["p-1"]);
        messages.extend(stored(&t, "other", "other-In", &["p-2", "p-3"]));
        let result = t
            .service
            .apply_resolved(
                &resolved(messages.clone()),
                MailAction::Archive,
                user(MailActionKind::Archive),
                1,
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result.message_ids, [MessageId::from("p-1")]);
        assert_eq!(result.left_out, 2, "the failed part and the one after it");
        assert!(result.batch_id.is_some(), "the part done stays undoable");
        // A failure in the first part fails the action (nothing changed).
        messages.reverse();
        let first = t
            .service
            .apply_resolved(
                &resolved(messages),
                MailAction::Archive,
                user(MailActionKind::Archive),
                1,
            )
            .await;
        assert!(first.is_err());
    }

    /// The user's own batch of `kind`.
    fn user(kind: MailActionKind) -> Batch<'static> {
        Batch {
            actor: USER_ACTOR,
            kind,
            into: None,
        }
    }

    /// A step on messages named by id.
    fn step(ids: &[&str], action: MailAction) -> nail_mcp::MailStep {
        nail_mcp::MailStep::new(
            ids.iter().map(|id| MessageTarget::message(*id)).collect(),
            action,
        )
    }

    /// The stored message `id`.
    fn summary(t: &TempService, id: &str) -> nail_api::MessageSummary {
        t.service.store().get_message(&id.into()).unwrap().summary
    }

    #[tokio::test]
    async fn an_agents_write_is_one_batch_the_user_undoes() {
        let t = TempService::seeded();
        let store = t.service.store();
        let (inbox, archive) = (inbox(&t), role_folder(&t, FolderRole::Archive));
        stored(
            &t,
            crate::demo::DEMO_ACCOUNT_ID,
            inbox.as_str(),
            &["a-1", "a-2"],
        );
        let agent = agent_actor(&ActionActor::mcp_client("c1"));
        let steps = [
            step(&["a-1", "a-2"], MailAction::MarkRead { read: true }),
            step(&["a-1", "a-2"], MailAction::Flag { flagged: true }),
            step(&["a-1", "a-2"], MailAction::Archive),
        ];
        let result = t.service.apply_mail_steps(&steps, &agent).await.unwrap();
        assert_eq!(result.kind, MailActionKind::Archive, "named after the move");
        assert_eq!(result.message_ids.len(), 2);
        assert!(result.undo_until.is_some());
        let batch = result.batch_id.clone().unwrap();
        let record = store
            .mail_batch(parse_mail_batch_id(batch.as_str()).unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(
            (record.actor.as_str(), record.kind.as_str()),
            (agent.as_str(), "archive")
        );
        for id in ["a-1", "a-2"] {
            let m = summary(&t, id);
            assert!(m.flags.seen && m.flags.flagged, "{id}");
            assert_eq!(m.folder_id, archive);
        }
        // Another agent, a plug-in and a remote session cannot undo it.
        for other in [
            agent_actor(&ActionActor::mcp_client("c2")),
            agent_actor(&ActionActor::plugin("p.x")),
            remote_actor(&"s1"),
        ] {
            let refused = t.service.undo_mail_action(&batch, &other).await;
            let err = ApiError::from(refused.unwrap_err());
            assert_eq!(err.code, ErrorCode::NotFound, "{other}");
        }
        // The user undoes the whole write at once.
        let op_ids = t
            .service
            .undo_mail_action(&batch, USER_ACTOR)
            .await
            .unwrap();
        assert_ne!(op_ids.len(), 0);
        for id in ["a-1", "a-2"] {
            let m = summary(&t, id);
            assert!(!m.flags.seen && !m.flags.flagged, "{id}");
            assert_eq!(m.folder_id, inbox);
        }
        let again = t.service.undo_mail_action(&batch, USER_ACTOR).await;
        assert_eq!(ApiError::from(again.unwrap_err()).code, ErrorCode::Conflict);
    }

    #[tokio::test]
    async fn steps_with_nothing_to_do_are_left_out_and_failures_counted() {
        let t = TempService::seeded();
        let archive = role_folder(&t, FolderRole::Archive);
        stored(&t, crate::demo::DEMO_ACCOUNT_ID, archive.as_str(), &["b-1"]);
        let agent = agent_actor(&ActionActor::plugin("p.x"));
        // Archiving archived mail changes nothing: the flag alone runs.
        let result = t
            .service
            .apply_mail_steps(
                &[
                    step(&["b-1"], MailAction::Flag { flagged: true }),
                    step(&["b-1"], MailAction::Archive),
                ],
                &agent,
            )
            .await
            .unwrap();
        assert_eq!(result.kind, MailActionKind::Archive);
        assert!(result.batch_id.is_some());
        assert!(summary(&t, "b-1").flags.flagged);
        // Nothing at all to do answers like the user's action.
        let nothing = t
            .service
            .apply_mail_steps(&[step(&["b-1"], MailAction::Archive)], &agent)
            .await;
        let err = ApiError::from(nothing.unwrap_err());
        assert_eq!(
            err.localized.map(|l| l.id),
            Some(MailActionIssue::NoMessages.message_id())
        );
        // A later step that fails (no Archive in the other account) leaves
        // the steps done applied and undoable.
        other_account_without_archive(&t);
        stored(&t, "other", "other-In", &["c-1"]);
        let result = t
            .service
            .apply_mail_steps(
                &[
                    step(&["c-1"], MailAction::MarkRead { read: true }),
                    step(&["c-1"], MailAction::Archive),
                ],
                &agent,
            )
            .await
            .unwrap();
        assert_eq!(result.left_out, 1);
        assert!(result.batch_id.is_some());
        assert!(summary(&t, "c-1").flags.seen);
        // An invalid step fails the write before anything changes.
        let invalid = t
            .service
            .apply_mail_steps(
                &[
                    step(&["c-1"], MailAction::MarkRead { read: false }),
                    step(&["gone"], MailAction::Archive),
                ],
                &agent,
            )
            .await;
        assert!(invalid.is_err());
        assert!(summary(&t, "c-1").flags.seen, "nothing changed");
        assert!(t.service.apply_mail_steps(&[], &agent).await.is_err());
    }

    #[test]
    fn actors_are_named_by_kind() {
        assert_eq!(USER_ACTOR, "user");
        assert_eq!(remote_actor(&"s1"), "remote:s1");
        assert_eq!(agent_actor(&ActionActor::mcp_client("c1")), "mcp:c1");
        assert_eq!(agent_actor(&ActionActor::plugin("p.x")), "plugin:p.x");
        assert_eq!(FolderRole::Trash.as_str(), "trash");
        assert_eq!(FolderRole::Archive.as_str(), "archive");
    }
}
