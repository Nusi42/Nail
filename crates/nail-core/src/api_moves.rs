//! Moves of API-engine messages out of their account (M4c, WP123
//! leftovers; ADR 0099): Exchange ↔ Exchange (another account) and
//! Exchange ↔ Gmail / Gmail ↔ Gmail ([`move_out`]: copy with the flags into
//! the target, then remove from the source; a source that is gone is not
//! copied), and every upload of a message into an API account
//! ([`file_copy`]), which a retry never repeats silently (ADR 0285). Moves
//! between mailboxes of one Exchange account use the engine's
//! [`ExchangeMailEngine::move_to_mailbox`](nail_api::exchange::engine::ExchangeMailEngine::move_to_mailbox)
//! in the Exchange executor. Tags travel as the target stores them (R15, ADR 0281,
//! [`carried_tags`]): categories on Exchange, user labels on Gmail.

use std::collections::HashSet;
use std::sync::Arc;

use nail_api::accounts::IncomingServer;
use nail_api::engine::{
    DeltaOutcome, EngineError, MailApiEngine, RemoteWrite, SyncDelta, WriteOutcome,
};
use nail_api::exchange::engine::{ExchangeEngine, header_section};
use nail_api::gmail::GmailFolder;
use nail_api::keywords::{TagTarget, carried_tags};
use nail_api::{ErrorCode, FolderId, MessageId};
use nail_exchange::transfer::ApiMailbox;
use nail_mime::{attachment_content, parse_message};
use nail_proto_gmail::messages::{ListQuery, after_query};
use nail_store::exchange::ExchangeFolderRecord;
use nail_store::{CopyAttempt, MessageSource, QueuedOp};

use crate::error::CoreError;
use crate::replay::copies::{self, Earlier, same_message};
use crate::replay::{record_remaining, remaining_expunge, remove_twin};
use crate::service::Service;

/// Where a moved message goes: a folder of an API account.
pub(crate) enum ApiTarget {
    /// An Exchange account's folder.
    Exchange {
        engine: Arc<dyn ExchangeEngine>,
        mailbox: Option<String>,
        folder: String,
        /// The folder's delta cursor of the last sync.
        cursor: Option<String>,
    },
    /// A Gmail account's folder (its label path).
    Gmail {
        engine: Arc<nail_proto_gmail::GmailEngine>,
        folder: String,
    },
}

impl ApiTarget {
    fn folder(&self) -> &str {
        match self {
            Self::Exchange { folder, .. } | Self::Gmail { folder, .. } => folder,
        }
    }
}

/// How a target stores the tags a message takes along.
fn tag_target(target: &ApiTarget) -> TagTarget {
    match target {
        ApiTarget::Exchange { .. } => TagTarget::Exchange,
        ApiTarget::Gmail { .. } => TagTarget::Gmail,
    }
}

/// The flags of a stored message and the tags it takes into `target`.
pub(crate) async fn flags_and_tags(
    service: &Service,
    message: &MessageId,
    target: &ApiTarget,
) -> Result<(nail_api::Flags, Vec<String>), EngineError> {
    let (id, tags_to) = (message.clone(), tag_target(target));
    service
        .store()
        .call(move |s| {
            let summary = s.get_message(&id)?.summary;
            Ok((summary.flags, carried_tags(&summary.tags, tags_to)))
        })
        .await
        .map_err(|e| engine_err(e.into()))
}

fn engine_err(err: CoreError) -> EngineError {
    err.into()
}

/// The API target of a folder in another account; `None` when that
/// account is not an API account (IMAP, POP3, local).
pub(crate) async fn api_target(
    service: &Service,
    folder: &FolderId,
) -> Result<Option<ApiTarget>, EngineError> {
    let id = folder.clone();
    let (local, record) = service
        .store()
        .call(move |s| Ok((s.get_folder(&id)?, s.exchange_folder(&id)?)))
        .await
        .map_err(|e| engine_err(e.into()))?;
    let Some(config) = service
        .inner
        .accounts
        .config()
        .account(&local.account_id)
        .cloned()
    else {
        return Ok(None);
    };
    Ok(match &config.incoming {
        IncomingServer::Exchange { .. } => {
            let Some(record) = record else {
                return Ok(None);
            };
            let engine = crate::exchange::engine_of(service, &config).map_err(engine_err)?;
            Some(ApiTarget::exchange(engine, record))
        }
        IncomingServer::Gmail { .. } => {
            let engine = crate::gmail::engine_for(service, &config).map_err(engine_err)?;
            Some(ApiTarget::Gmail {
                engine: Arc::new(engine),
                folder: local.path,
            })
        }
        IncomingServer::Imap { .. } | IncomingServer::Pop3 { .. } => None,
    })
}

/// Moves `remote_id` from `source` into `target`: fetch, file the copy
/// ([`file_copy`]), record on the (already locally moved) message where it
/// is now, then delete at the source. Once the copy is filed the operation
/// is rewritten to the remaining deletion, so a retry never files it again.
/// A source that is gone copies nothing.
pub(crate) async fn move_out(
    service: &Service,
    op: &QueuedOp,
    source: ApiMailbox<'_>,
    remote_id: &str,
    target: &ApiTarget,
) -> Result<(), EngineError> {
    let message = op.operation.message_id();
    let fetched = match source {
        ApiMailbox::Exchange { engine, mailbox } => engine.fetch_mime(mailbox, remote_id).await,
        ApiMailbox::Api(engine) => engine.fetch_raw(remote_id).await,
    };
    let raw = match fetched {
        Ok(raw) => raw,
        Err(err) if err.code == ErrorCode::NotFound => return Ok(()),
        Err(err) => return Err(err),
    };
    let (flags, tags) = flags_and_tags(service, message, target).await?;
    let filed = file_copy(service, op, target, raw, flags, tags).await?;
    record_remote(service, message, filed).await;
    if let Some(recorded) = op.operation.source() {
        let exact = MessageSource {
            remote_id: Some(remote_id.to_owned()),
            ..recorded.clone()
        };
        record_remaining(service, op, remaining_expunge(op, &exact)).await;
    }
    let delete = RemoteWrite::Delete {
        remote_id: remote_id.to_owned(),
    };
    let deleted = match source {
        ApiMailbox::Exchange { engine, mailbox } => engine.write(mailbox, &delete).await,
        ApiMailbox::Api(engine) => engine.write(&delete).await,
    };
    match deleted {
        Err(err) if err.code != ErrorCode::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// Records the remote id of a filed copy on the local message. A sync that
/// saw the copy first stored it as a second row of the folder; that row
/// goes.
pub(crate) async fn record_remote(service: &Service, message: &MessageId, remote: Option<String>) {
    let Some(remote) = remote else { return };
    let id = message.clone();
    let recorded = service
        .store()
        .call(move |s| {
            let summary = s.get_message(&id)?.summary;
            let twin = match s.message_by_remote_id(&summary.account_id, &remote)? {
                Some(other)
                    if other != id
                        && s.get_message(&other)?.summary.folder_id == summary.folder_id
                        && s.pending_ops_for_message(&other)?.is_empty() =>
                {
                    Some((summary.folder_id, other))
                }
                _ => None,
            };
            s.set_message_remote_id(&id, Some(&remote))?;
            Ok(twin)
        })
        .await;
    match recorded {
        Ok(None) => {}
        Ok(Some((folder, twin))) => remove_twin(service, &folder, twin).await,
        Err(err) => tracing::debug!(%err, "cannot record the remote id of a filed copy"),
    }
}

/// The error of a move into an account without an API engine.
pub(crate) fn unsupported_target() -> EngineError {
    EngineError::permanent(
        ErrorCode::Unsupported,
        "moving messages from this account into IMAP or local folders is not supported yet",
    )
}

// ---------------------------------------------------------------------------
// Filing a copy (ADR 0285)

/// Most messages a retry downloads to compare; with more it cannot tell.
const MAX_COMPARED: usize = 50;

/// How far a listed size may be from the size of the raw message: servers
/// report estimates (Gmail) or the size of their own form (Exchange).
const SIZE_FACTOR: u64 = 2;
/// Added to the upper bound of [`SIZE_FACTOR`], for small messages.
const SIZE_SLACK: u64 = 64 * 1024;

const DAY_SECS: i64 = nail_util::time::SECS_PER_DAY;

/// Files a copy of a message's bytes with its flags and `tags` in an API
/// target, for `op`; answers the new remote id.
///
/// Idempotent across retries. The engines look for the Message-ID before
/// they store anything. Mail they cannot find that way gets the target's
/// state recorded with `op` before the first upload; a retry compares what
/// was added since. When it cannot tell, it fails for good and the source
/// stays.
pub(crate) async fn file_copy(
    service: &Service,
    op: &QueuedOp,
    target: &ApiTarget,
    raw: Vec<u8>,
    flags: nail_api::Flags,
    tags: Vec<String>,
) -> Result<Option<String>, EngineError> {
    // The Graph engine is the strictest about the ids it looks for.
    if nail_proto_graph::mime::message_id(&raw).is_some() {
        let filed = append_raw(target, raw, flags, tags).await?;
        if let Some(id) = &filed {
            target.take_out_of_trash(id).await?;
        }
        return Ok(filed);
    }
    let mut state_is_valid = false;
    if let Some(attempt) = &op.copy_attempt {
        let added = match attempt {
            CopyAttempt::Api { baseline } => target.added_since(baseline).await?,
            CopyAttempt::Imap { .. } => None,
        };
        state_is_valid = added.is_some();
        let candidates = match added {
            Some(added) => Some(added),
            None => target.any_like(&raw, op).await?,
        };
        match earlier_copy(target, candidates, &raw, state_is_valid).await? {
            Earlier::Filed(remote_id) => {
                tracing::debug!(op = %op.id, "already filed by an earlier attempt");
                return Ok(Some(remote_id));
            }
            Earlier::Unclear => return Err(copies::unclear(op)),
            Earlier::Absent => {}
        }
    }
    if !state_is_valid {
        let baseline = target.state().await?;
        copies::record(service, op, CopyAttempt::Api { baseline }).await?;
    }
    append_raw(target, raw, flags, tags).await
}

/// Files the stored bytes of `message` in an API target for `op` (a queued
/// `AppendMessage`: nothing is left at a source, no tags travel). Answers
/// the new remote id; `None` also when the message has no stored bytes.
pub(crate) async fn file_stored(
    service: &Service,
    op: &QueuedOp,
    message: &MessageId,
    target: &ApiTarget,
) -> Result<Option<String>, EngineError> {
    match crate::replay::stored_raw(service, message).await? {
        Some((raw, flags)) => file_copy(service, op, target, raw, flags, Vec::new()).await,
        None => Ok(None),
    }
}

/// A message that may be the copy: its remote id and listed size.
type Candidate = (String, Option<u64>);

/// Which of `candidates` is the copy of `raw`; `None` = too many to look
/// at.
async fn earlier_copy(
    target: &ApiTarget,
    candidates: Option<Vec<Candidate>>,
    raw: &[u8],
    state_is_valid: bool,
) -> Result<Earlier<String>, EngineError> {
    let Some(mut candidates) = candidates else {
        return Ok(Earlier::Unclear);
    };
    candidates.retain(|(_, size)| size.is_none_or(|size| plausible_size(raw.len(), size)));
    if candidates.len() > MAX_COMPARED {
        return Ok(Earlier::Unclear);
    }
    let mut identical = Vec::new();
    for (remote_id, _) in candidates {
        let stored = match target.fetch(&remote_id).await {
            Ok(stored) => stored,
            Err(err) if err.code == ErrorCode::NotFound => continue,
            Err(err) => return Err(err),
        };
        match target.compare(raw, &stored) {
            Likeness::Same => identical.push(remote_id),
            Likeness::Different => {}
            Likeness::Unclear => return Ok(Earlier::Unclear),
        }
    }
    Ok(Earlier::of(identical, state_is_valid))
}

/// Whether a message listed with `size` can be `len` raw bytes.
fn plausible_size(len: usize, size: u64) -> bool {
    let len = u64::try_from(len).unwrap_or(u64::MAX);
    size.saturating_mul(SIZE_FACTOR) >= len
        && size <= len.saturating_mul(SIZE_FACTOR).saturating_add(SIZE_SLACK)
}

/// Whether a stored message is the copy of another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Likeness {
    Same,
    Different,
    /// The same sender, date and subject, but not provably the same
    /// content.
    Unclear,
}

/// Compares a message with one Exchange stored. Exchange keeps its own form
/// and writes the MIME anew when asked, so what the user sees counts: the
/// headers, the text and the attachments.
fn compare_rewritten(original: &[u8], stored: &[u8]) -> Likeness {
    if same_message(original, stored) {
        return Likeness::Same;
    }
    let (a, b) = (parse_message(original), parse_message(stored));
    let emails = |list: &[nail_api::Address]| -> Vec<String> {
        list.iter().map(|a| a.email.to_lowercase()).collect()
    };
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let same_date = match (&a.headers.date, &b.headers.date) {
        (Some(a), Some(b)) => unix(a) == unix(b),
        // Exchange dates mail that has no date.
        (None, _) => true,
        (Some(_), None) => false,
    };
    if !same_date
        || words(&a.headers.subject) != words(&b.headers.subject)
        || emails(&a.headers.from) != emails(&b.headers.from)
    {
        return Likeness::Different;
    }
    let same_attachments = a.attachments.len() == b.attachments.len()
        && a.attachments.iter().zip(&b.attachments).all(|(x, y)| {
            x.filename == y.filename
                && attachment_content(original, x.index).map(|c| c.data)
                    == attachment_content(stored, y.index).map(|c| c.data)
        });
    if same_attachments
        && words(&a.text) == words(&b.text)
        && emails(&a.headers.to) == emails(&b.headers.to)
        && emails(&a.headers.cc) == emails(&b.headers.cc)
    {
        Likeness::Same
    } else {
        Likeness::Unclear
    }
}

/// An RFC 3339 time as Unix seconds.
fn unix(rfc3339: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(rfc3339)
        .ok()
        .map(|d| d.timestamp())
}

/// The Gmail search for messages that can be `raw`, uploaded for an
/// operation queued at `queued_at`: `messages.insert` dates a message by
/// its `Date` header, else by the time of the upload.
fn gmail_day_query(raw: &[u8], queued_at: &str) -> String {
    let date = parse_message(header_section(raw))
        .headers
        .date
        .as_deref()
        .and_then(unix);
    match date {
        Some(date) => format!(
            "{} before:{}",
            after_query(date - DAY_SECS),
            (date + DAY_SECS).max(1)
        ),
        None => after_query(unix(queued_at).unwrap_or(0) - DAY_SECS),
    }
}

impl ApiTarget {
    /// The target of an Exchange folder.
    pub(crate) fn exchange(engine: Arc<dyn ExchangeEngine>, record: ExchangeFolderRecord) -> Self {
        Self::Exchange {
            engine,
            mailbox: record.mailbox,
            folder: record.remote_id,
            cursor: record.cursor,
        }
    }

    /// The target's state now, for [`Self::added_since`]: Gmail's history
    /// id, or the folder's delta cursor on Exchange (which has no other mark
    /// that tells new items from old ones, whatever date they carry).
    async fn state(&self) -> Result<String, EngineError> {
        match self {
            Self::Gmail { engine, .. } => Ok(engine.profile().await?.history_id),
            Self::Exchange { cursor, .. } => {
                // From the cursor of the last sync on, this is short.
                if cursor.is_some()
                    && let Some((_, now)) = self.exchange_items(cursor.clone()).await?
                {
                    return Ok(now);
                }
                match self.exchange_items(None).await? {
                    Some((_, now)) => Ok(now),
                    None => Err(EngineError::temporary(
                        ErrorCode::Unavailable,
                        "the server refused a new listing of the target folder",
                    )),
                }
            }
        }
    }

    /// The messages added since `state`; `None` when the server does not
    /// know that state any more.
    async fn added_since(&self, state: &str) -> Result<Option<Vec<Candidate>>, EngineError> {
        let Self::Gmail { engine, .. } = self else {
            let found = self.exchange_items(Some(state.to_owned())).await?;
            return Ok(found.map(|(items, _)| items));
        };
        let mut cursor = state.to_owned();
        let mut added = Vec::new();
        loop {
            match engine.changes(&cursor).await? {
                DeltaOutcome::CursorExpired => return Ok(None),
                DeltaOutcome::Delta(delta) => {
                    collect(&mut added, &delta);
                    if !delta.more {
                        return Ok(Some(added));
                    }
                    cursor = delta.cursor;
                }
            }
        }
    }

    /// The items of the Exchange folder added since `cursor` (all of them
    /// for `None`) and the cursor after them; `None` when it expired.
    async fn exchange_items(
        &self,
        mut cursor: Option<String>,
    ) -> Result<Option<(Vec<Candidate>, String)>, EngineError> {
        let Self::Exchange {
            engine,
            mailbox,
            folder,
            ..
        } = self
        else {
            return Ok(None);
        };
        let mut items = Vec::new();
        loop {
            let page = engine
                .folder_items(mailbox.as_deref(), folder, cursor.as_deref(), None)
                .await?;
            match page {
                DeltaOutcome::CursorExpired => return Ok(None),
                DeltaOutcome::Delta(delta) => {
                    collect(&mut items, &delta);
                    if !delta.more {
                        return Ok(Some((items, delta.cursor)));
                    }
                    cursor = Some(delta.cursor);
                }
            }
        }
    }

    /// Every message that can be a copy of `raw` by its date or folder,
    /// whenever it was added; `None` when they are too many to compare.
    async fn any_like(
        &self,
        raw: &[u8],
        op: &QueuedOp,
    ) -> Result<Option<Vec<Candidate>>, EngineError> {
        let Self::Gmail { engine, .. } = self else {
            return Ok(self.exchange_items(None).await?.map(|(items, _)| items));
        };
        let page = engine
            .client()
            .list_messages(&ListQuery {
                q: Some(gmail_day_query(raw, &op.created_at)),
                include_spam_trash: true,
                max_results: u32::try_from(MAX_COMPARED).ok(),
                ..ListQuery::default()
            })
            .await?;
        Ok(page
            .next_page_token
            .is_none()
            .then(|| page.messages.into_iter().map(|m| (m.id, None)).collect()))
    }

    async fn fetch(&self, remote_id: &str) -> Result<Vec<u8>, EngineError> {
        match self {
            Self::Exchange {
                engine, mailbox, ..
            } => engine.fetch_mime(mailbox.as_deref(), remote_id).await,
            Self::Gmail { engine, .. } => engine.fetch_raw(remote_id).await,
        }
    }

    fn compare(&self, original: &[u8], stored: &[u8]) -> Likeness {
        match self {
            Self::Exchange { .. } => compare_rewritten(original, stored),
            Self::Gmail { .. } if same_message(original, stored) => Likeness::Same,
            Self::Gmail { .. } => Likeness::Different,
        }
    }

    /// Gmail's engine finds a Message-ID anywhere in the mailbox and then
    /// stores nothing. A message found in Trash or Spam is deleted after 30
    /// days there, so it moves to the target before the source goes.
    async fn take_out_of_trash(&self, remote_id: &str) -> Result<(), EngineError> {
        let Self::Gmail { engine, folder } = self else {
            return Ok(());
        };
        let found = engine.message(remote_id).await?.folder;
        let expires = [GmailFolder::Trash, GmailFolder::Spam].map(GmailFolder::path);
        if found != *folder && expires.contains(&found.as_str()) {
            let write = RemoteWrite::Move {
                remote_id: remote_id.to_owned(),
                from_folder: found,
                to_folder: folder.clone(),
            };
            MailApiEngine::write(engine.as_ref(), &write).await?;
        }
        Ok(())
    }
}

/// Adds the new messages of a delta that are still there.
fn collect(into: &mut Vec<Candidate>, delta: &SyncDelta) {
    into.extend(delta.added.iter().map(|m| (m.remote_id.clone(), m.size)));
    into.retain(|(id, _)| !delta.removed.contains(id));
    // An item that changed again is listed again.
    let mut seen = HashSet::new();
    into.retain(|(id, _)| seen.insert(id.clone()));
}

/// Sends the copy ([`RemoteWrite::Append`]).
async fn append_raw(
    target: &ApiTarget,
    raw: Vec<u8>,
    flags: nail_api::Flags,
    tags: Vec<String>,
) -> Result<Option<String>, EngineError> {
    let write = RemoteWrite::Append {
        folder: target.folder().to_owned(),
        raw,
        flags,
        tags,
    };
    let outcome = match target {
        ApiTarget::Exchange {
            engine, mailbox, ..
        } => engine.write(mailbox.as_deref(), &write).await?,
        ApiTarget::Gmail { engine, .. } => MailApiEngine::write(engine.as_ref(), &write).await?,
    };
    match outcome {
        WriteOutcome::Done { remote_id } => Ok(remote_id),
        // Nothing was filed: the source must stay.
        WriteOutcome::Gone => Err(EngineError::permanent(
            ErrorCode::NotFound,
            format!("the target folder {} is gone", target.folder()),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAW: &[u8] = b"From: Ann <ann@example.org>\r\nTo: ada@example.com\r\nSubject: Scan\r\nDate: Thu, 03 Sep 2026 10:00:00 +0000\r\n\r\nPage one\r\nand two\r\n";

    /// Exchange writes the MIME of an item anew.
    fn rewritten(subject: &str, text: &str) -> Vec<u8> {
        format!(
            "Received: from mbx\r\nFrom: \"Ann\" <Ann@example.org>\r\nTo: \"ada@example.com\" <ada@example.com>\r\nSubject: {subject}\r\nDate: Thu, 3 Sep 2026 12:00:00 +0200\r\nMIME-Version: 1.0\r\nContent-Type: multipart/alternative; boundary=\"b1\"\r\n\r\n--b1\r\nContent-Type: text/plain; charset=\"utf-8\"\r\n\r\n{text}\r\n--b1--\r\n"
        )
        .into_bytes()
    }

    #[test]
    fn a_message_rewritten_by_exchange_is_recognised_by_its_content() {
        assert_eq!(compare_rewritten(RAW, RAW), Likeness::Same);
        assert_eq!(
            compare_rewritten(RAW, &rewritten("Scan", "Page one and two")),
            Likeness::Same
        );
        assert_eq!(
            compare_rewritten(RAW, &rewritten("Scan", "Page three")),
            Likeness::Unclear,
            "the same envelope with another text proves nothing"
        );
        assert_eq!(
            compare_rewritten(RAW, &rewritten("Invoice", "Page one and two")),
            Likeness::Different
        );
    }

    #[test]
    fn listed_sizes_are_estimates() {
        assert!(plausible_size(100, 60_000));
        assert!(plausible_size(1_000_000, 740_000));
        assert!(!plausible_size(1_000_000, 100_000));
        assert!(!plausible_size(100, 1_000_000));
    }

    #[test]
    fn gmail_is_searched_around_the_date_the_upload_gets() {
        let day = unix("2026-09-03T10:00:00Z").unwrap();
        assert_eq!(
            gmail_day_query(RAW, "2026-12-24T10:00:00Z"),
            format!("after:{} before:{}", day - DAY_SECS, day + DAY_SECS)
        );
        let queued = unix("2026-12-24T10:00:00Z").unwrap();
        assert_eq!(
            gmail_day_query(b"Subject: x\r\n\r\ny", "2026-12-24T10:00:00Z"),
            format!("after:{}", queued - DAY_SECS)
        );
    }
}
