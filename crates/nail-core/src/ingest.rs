//! Turning raw messages into stored ones: blob store + MIME parsing +
//! metadata rows (with threading headers) + the search index. Shared by the
//! IMAP and POP3 engines, the outbox (local Sent copies) and the demo seed.
//!
//! Two steps (post-M4c performance work, ADR 0101):
//!
//! 1. [`prepare`] writes the blobs and parses the MIME of a batch on
//!    several threads; it needs no store, so the IMAP sync runs it while
//!    the previous batch is being stored and the next one fetched;
//! 2. [`ingest_prepared`] merges the rows (one transaction), records
//!    addresses and indexes the batch — the part that needs the store.
//!
//! [`ingest`] does both for callers with a single message or batch.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::num::NonZeroUsize;

use nail_api::engine::EngineError;
use nail_api::{
    AccountId, Address, ErrorCode, Flags, Folder, FolderId, FolderRole, MessageId, SummaryFacts,
};
use nail_mime::{ParsedMessage, SummaryIds};
use nail_search::{IndexDocument, SearchIndex};
use nail_store::exchange::RemoteExtras;
use nail_store::{
    Arrival, BlobHash, BlobStore, MessageFilter, MessageMeta, RemovalMark, Store, StoredMessage,
    SyncedMessage,
};

use crate::dates::unix_of;
use crate::ids;

/// A raw message as delivered by a server (or the demo corpus).
#[derive(Debug, Clone, Default)]
pub(crate) struct IncomingMessage {
    /// IMAP UID within the folder; `None` for POP3 and local messages.
    pub uid: Option<u32>,
    /// The id to store it under; `None` derives it from the UID.
    pub id: Option<MessageId>,
    /// System flags.
    pub flags: Flags,
    /// Keywords (IMAP) → tags.
    pub keywords: Vec<String>,
    /// Server receive date (RFC 3339), used when the `Date` header is missing.
    pub internal_date: Option<String>,
    /// Raw RFC 5322 bytes (only the header block when `headers_only`).
    pub raw: Vec<u8>,
    /// Only the header block was fetched (sync policy `headers-only` /
    /// `recent`; the body is fetched on demand).
    pub headers_only: bool,
    /// The full message's size (`RFC822.SIZE`), when known.
    pub size: Option<u64>,
    /// The server's thread / conversation id (Gmail `threadId`, Graph /
    /// EWS conversation id; M4c): messages with the same one are one
    /// thread ([`MessageMeta::remote_thread_id`]).
    pub remote_thread_id: Option<String>,
}

/// A message whose blob is written and whose MIME is parsed
/// ([`prepare`]).
#[derive(Debug, Clone)]
pub(crate) struct PreparedMessage {
    /// The message as delivered.
    pub message: IncomingMessage,
    /// Its blob (already in the blob store).
    pub blob_hash: BlobHash,
    /// Its parsed form.
    pub parsed: ParsedMessage,
    /// The tag line's facts ([`summary_facts`], worked out here so the
    /// parallel step does the work).
    pub facts: SummaryFacts,
}

/// A batch [`prepare`]d for [`ingest_prepared`].
#[derive(Debug, Clone)]
pub(crate) struct PreparedBatch {
    /// The messages, in the order given.
    pub messages: Vec<PreparedMessage>,
    /// The blob store's removals before the blobs were written: only when
    /// one ran since are the blobs checked again before the rows commit.
    pub mark: RemovalMark,
}

/// Most threads [`prepare`] uses for one batch (blob writes end with an
/// fsync each, which overlap well; parsing is CPU work).
const MAX_PREPARE_THREADS: usize = 8;

/// Messages per [`prepare`] thread at least (smaller batches use fewer
/// threads; one message runs on the caller's thread).
const MIN_MESSAGES_PER_THREAD: usize = 4;

fn prepare_threads(messages: usize) -> usize {
    let cpus = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    cpus.min(MAX_PREPARE_THREADS)
        .min(messages.div_ceil(MIN_MESSAGES_PER_THREAD))
        .max(1)
}

fn prepare_one(blobs: &BlobStore, message: IncomingMessage) -> nail_store::Result<PreparedMessage> {
    let blob_hash = blobs.put(&message.raw)?;
    let parsed = nail_mime::parse_message(&message.raw);
    let facts = summary_facts(&message.raw, &parsed, message.headers_only);
    Ok(PreparedMessage {
        message,
        blob_hash,
        parsed,
        facts,
    })
}

/// The tag line's facts of a raw message (R12, ADR 0272), from the parse
/// the reader uses (`nail-mime`) and the calendar part its invitation card
/// reads (`nail-itip`). Every engine stores its mail through here (IMAP,
/// POP3, Gmail `raw`, Graph / EWS MIME, local mail), and bodies fetched on
/// demand get theirs from here too.
///
/// A header block (`headers_only`) tells only the sender check and the
/// invitation of a bare `text/calendar` message: the attachment count stays
/// unknown until the body arrives. So does an encrypted message's: its
/// attachments and links are inside the encryption, which sync never opens.
pub(crate) fn summary_facts(
    raw: &[u8],
    parsed: &ParsedMessage,
    headers_only: bool,
) -> SummaryFacts {
    if headers_only || crate::crypto::is_encrypted_raw(raw) {
        return parsed.header_facts();
    }
    let mut facts = parsed.summary_facts();
    if let Some(method) = itip_method(raw) {
        facts.invitation = Some(method);
    }
    facts
}

/// The iTIP method of a message's calendar part as the invitation card
/// reads it (`METHOD` before the part's `method` parameter). The message is
/// parsed again only when it names a calendar type at all.
fn itip_method(raw: &[u8]) -> Option<nail_api::scheduling::ItipMethod> {
    const CALENDAR_HINTS: [&[u8]; 3] = [b"text/calendar", b"application/ics", b".ics"];
    let hinted = CALENDAR_HINTS.iter().any(|hint| {
        raw.windows(hint.len())
            .any(|w| w.eq_ignore_ascii_case(hint))
    });
    if !hinted {
        return None;
    }
    nail_itip::find_itip(raw).and_then(|imip| imip.parse().method)
}

/// Writes the blobs of `messages` and parses them, on up to
/// [`MAX_PREPARE_THREADS`] threads. The result keeps the order. Blocking;
/// needs no store.
pub(crate) fn prepare(
    blobs: &BlobStore,
    messages: Vec<IncomingMessage>,
) -> nail_store::Result<PreparedBatch> {
    let mark = blobs.removal_mark();
    let threads = prepare_threads(messages.len());
    if threads <= 1 {
        let messages = messages
            .into_iter()
            .map(|m| prepare_one(blobs, m))
            .collect::<nail_store::Result<_>>()?;
        return Ok(PreparedBatch { messages, mark });
    }
    let per_thread = messages.len().div_ceil(threads);
    let mut chunks: Vec<Vec<IncomingMessage>> = Vec::with_capacity(threads);
    let mut rest = messages.into_iter().peekable();
    while rest.peek().is_some() {
        chunks.push(rest.by_ref().take(per_thread).collect());
    }
    let prepared = std::thread::scope(|scope| {
        let handles: Vec<_> = chunks
            .into_iter()
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .into_iter()
                        .map(|m| prepare_one(blobs, m))
                        .collect::<nail_store::Result<Vec<_>>>()
                })
            })
            .collect();
        let mut out = Vec::new();
        for handle in handles {
            match handle.join() {
                Ok(part) => out.extend(part?),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        Ok::<_, nail_store::Error>(out)
    })?;
    Ok(PreparedBatch {
        messages: prepared,
        mark,
    })
}

/// What [`ingest`] wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct IngestReport {
    /// Messages written (new or updated).
    pub stored: Vec<MessageId>,
    /// The subset that did not exist before.
    pub new: Vec<MessageId>,
    /// When the server received the new ones (Unix seconds), where it said
    /// so (IMAP `INTERNALDATE`).
    pub delivered: HashMap<MessageId, i64>,
}

impl IngestReport {
    /// The new messages as the arrival rules take them.
    pub(crate) fn arrivals(&self) -> Vec<Arrival> {
        self.new
            .iter()
            .map(|id| Arrival {
                message_id: id.clone(),
                delivered_at: self.delivered.get(id).copied(),
            })
            .collect()
    }
}

/// The threading headers and size of a parsed message.
pub(crate) fn meta_of(parsed: &ParsedMessage, size: usize) -> MessageMeta {
    MessageMeta {
        message_id: parsed.headers.message_id.clone(),
        in_reply_to: parsed.in_reply_to.clone(),
        references: parsed.references.clone(),
        size: Some(size as u64),
        remote_thread_id: None,
    }
}

/// Picks the id for an incoming message: an explicit one, the row already
/// holding this UID, a row moved here by the user whose UID is not known
/// yet (same Message-ID, no UID; the oldest), or the id derived from the
/// UID. Id-only lookups with cached statements (the sync calls this for
/// every message).
///
/// `None` = not stored: the user moved or deleted this message (same
/// Message-ID) out of `folder` and the write waits for replay or failed
/// (`held`, [`Store::held_move_outs`]). The server's copy is the one the
/// write will take away; stored as a new row it would show the message
/// twice, e.g. when a UIDVALIDITY reset makes the sync fetch the folder
/// again with new UIDs (ADR 0230). Its UID is listed to fetch again
/// ([`Store::record_refetch`]) once nothing holds it back: a second copy
/// with the same Message-ID, or one a failed and dismissed write leaves on
/// the server, still shows up.
fn resolve_id(
    store: &Store,
    folder: &Folder,
    uid_validity: u32,
    message: &IncomingMessage,
    parsed: &ParsedMessage,
    held: &HashSet<String>,
) -> nail_store::Result<Option<MessageId>> {
    if let Some(id) = &message.id {
        return Ok(Some(id.clone()));
    }
    let uid = message.uid.unwrap_or(0);
    if let Some(existing) = store.message_id_by_uid(&folder.id, uid)? {
        return Ok(Some(existing));
    }
    if let Some(mid) = &parsed.headers.message_id {
        if let Some(moved) = store.uidless_message_by_message_id(&folder.id, mid)? {
            store.set_message_uid(&moved, Some(uid))?;
            return Ok(Some(moved));
        }
        if nail_store::normalize_msgid(mid).is_some_and(|m| held.contains(&m)) {
            tracing::debug!(folder = %folder.id, uid, "deferred: a move out of the folder is pending");
            if let Some(uid) = message.uid {
                store.record_refetch(&folder.id, uid, Some(mid))?;
            }
            return Ok(None);
        }
    }
    // Messages keep their ids when Nail renames their folder (ADR 0196),
    // so a new folder at the old path could derive a taken id: then the
    // first free variant.
    first_free_id(
        &folder.path,
        |path| ids::message_id(&folder.account_id, path, uid_validity, uid),
        |id| store.message_exists(id),
    )
    .map(Some)
}

/// The id `derive` makes of `key`, or the first variant of it that is not
/// `taken` by another message.
fn first_free_id(
    key: &str,
    derive: impl Fn(&str) -> MessageId,
    taken: impl Fn(&MessageId) -> nail_store::Result<bool>,
) -> nail_store::Result<MessageId> {
    let mut id = derive(key);
    let mut n = 0u32;
    while taken(&id)? {
        n = n.saturating_add(1);
        id = derive(&format!("{key}\u{1}{n}"));
    }
    Ok(id)
}

/// The id for the message `remote_id` of an API account that no row of the
/// account has yet; `derive` makes it from the account and the server's id.
/// A message moved into another account keeps the id it got here, so a
/// message that stayed on this server (the move's last step was refused and
/// dismissed) gets a variant of it.
pub(crate) async fn api_message_id(
    service: &crate::Service,
    account: &AccountId,
    remote_id: &str,
    derive: fn(&AccountId, &str) -> MessageId,
) -> crate::error::Result<MessageId> {
    let (account, remote_id) = (account.clone(), remote_id.to_owned());
    Ok(service
        .store()
        .call(move |s| {
            first_free_id(
                &remote_id,
                |key| derive(&account, key),
                |id| {
                    if !s.message_exists(id)? {
                        return Ok(false);
                    }
                    let other = s.message_remote_id(id)?.is_some_and(|r| r != remote_id);
                    Ok(other || s.get_message(id)?.summary.account_id != account)
                },
            )
        })
        .await?)
}

/// The messages of an API account, by their ids on the server, that a
/// listing must not take for new ones.
pub(crate) struct KnownRemotes {
    /// Their move or delete waits or failed
    /// ([`nail_store::Store::held_remote_ids`]): they are not stored again,
    /// as [`resolve_id`] does not for IMAP.
    pub held: HashSet<String>,
    /// Their failed write was dismissed and they are not fetched again yet
    /// ([`remote_refetches`]): when a listing is faster, they are stored,
    /// but are no new mail.
    pub dismissed: HashSet<String>,
}

pub(crate) async fn known_remotes(
    service: &crate::Service,
    account: &AccountId,
) -> crate::error::Result<KnownRemotes> {
    let account = account.clone();
    Ok(service
        .store()
        .call(move |s| {
            // In this order: a dismissal in between is seen in one of them.
            let held = s.held_remote_ids(&account)?;
            let listed = s.remote_refetches(&account)?;
            let dismissed = listed.into_iter().map(|(_, remote)| remote).collect();
            Ok(KnownRemotes { held, dismissed })
        })
        .await?)
}

/// The messages of an API account to fetch again after their failed writes
/// were dismissed ([`nail_store::Store::remote_refetches`]).
pub(crate) async fn remote_refetches(
    service: &crate::Service,
    account: &AccountId,
) -> crate::error::Result<Vec<(FolderId, String)>> {
    let account = account.clone();
    Ok(service
        .store()
        .call(move |s| s.remote_refetches(&account))
        .await?)
}

/// What to do about a message of [`remote_refetches`] that the server
/// answered with `fetched`: the message to store, or `None` when there is
/// none (it is gone, or cannot be read now and stays listed).
pub(crate) async fn refetched<T>(
    service: &crate::Service,
    folder: &FolderId,
    remote_id: &str,
    fetched: Result<T, EngineError>,
) -> crate::error::Result<Option<T>> {
    match fetched {
        Ok(message) => Ok(Some(message)),
        Err(err) if err.code == ErrorCode::NotFound => {
            refetch_done(service, folder, remote_id, None).await?;
            Ok(None)
        }
        Err(err) if err.retryable => Err(err.into()),
        Err(err) => {
            tracing::warn!(%folder, %err, "cannot fetch a message again after a dismissed write");
            Ok(None)
        }
    }
}

/// A message of [`remote_refetches`] was stored in the folder `shown`, or
/// is gone.
pub(crate) async fn refetch_done(
    service: &crate::Service,
    folder: &FolderId,
    remote_id: &str,
    shown: Option<FolderId>,
) -> crate::error::Result<()> {
    let (listed, remote_id) = (folder.clone(), remote_id.to_owned());
    service
        .store()
        .call(move |s| s.remove_remote_refetch(&listed, &remote_id))
        .await?;
    if let Some(folder) = shown {
        service.broadcast(nail_api::Event::MailChanged {
            folder_ids: vec![folder],
        });
    }
    Ok(())
}

/// Stores the raw bytes of `messages` in the blob store and merges their
/// metadata into `folder` in one transaction (keeping pending local
/// changes, see [`Store::merge_messages`]), then indexes them. Blocking;
/// run it on the blocking pool. [`prepare`] + [`ingest_prepared`].
pub(crate) fn ingest(
    store: &Store,
    blobs: &BlobStore,
    index: Option<&SearchIndex>,
    folder: &Folder,
    uid_validity: u32,
    messages: &[IncomingMessage],
) -> nail_store::Result<IngestReport> {
    if messages.is_empty() {
        return Ok(IngestReport::default());
    }
    let batch = prepare(blobs, messages.to_vec())?;
    ingest_prepared(store, blobs, index, folder, uid_validity, &batch)
}

/// [`ingest`] with the API engine's extras per message (server id,
/// Exchange data) written in the same transaction as the messages
/// ([`Store::merge_with_remote`]). Blocking.
pub(crate) fn ingest_with_remote(
    store: &Store,
    blobs: &BlobStore,
    index: Option<&SearchIndex>,
    folder: &Folder,
    messages: &[IncomingMessage],
    extras: &BTreeMap<MessageId, RemoteExtras>,
) -> nail_store::Result<IngestReport> {
    if messages.is_empty() {
        return Ok(IngestReport::default());
    }
    let batch = prepare(blobs, messages.to_vec())?;
    merge_prepared(store, blobs, index, folder, 0, &batch, extras)
}

/// Merges a [`prepare`]d batch into `folder` (see [`ingest`]). Blocking.
pub(crate) fn ingest_prepared(
    store: &Store,
    blobs: &BlobStore,
    index: Option<&SearchIndex>,
    folder: &Folder,
    uid_validity: u32,
    batch: &PreparedBatch,
) -> nail_store::Result<IngestReport> {
    merge_prepared(
        store,
        blobs,
        index,
        folder,
        uid_validity,
        batch,
        &BTreeMap::new(),
    )
}

fn merge_prepared(
    store: &Store,
    blobs: &BlobStore,
    index: Option<&SearchIndex>,
    folder: &Folder,
    uid_validity: u32,
    batch: &PreparedBatch,
    extras: &BTreeMap<MessageId, RemoteExtras>,
) -> nail_store::Result<IngestReport> {
    let mut report = IngestReport::default();
    if batch.messages.is_empty() {
        return Ok(report);
    }
    let mut rows = Vec::with_capacity(batch.messages.len());
    let mut addresses: Vec<(MessageId, Vec<Address>)> = Vec::new();
    let mut docs = Vec::with_capacity(batch.messages.len());
    let mut keeps_body: Vec<MessageId> = Vec::new();
    // The messages behind `rows`, in the same order (some are skipped).
    let mut kept: Vec<&PreparedMessage> = Vec::with_capacity(batch.messages.len());
    let held = store.held_move_outs(&folder.id)?;
    for prepared in &batch.messages {
        let message = &prepared.message;
        let parsed = &prepared.parsed;
        let blob_hash = prepared.blob_hash.clone();
        let Some(id) = resolve_id(store, folder, uid_validity, message, parsed, &held)? else {
            continue;
        };
        kept.push(prepared);
        if !store.message_exists(&id)? {
            report.new.push(id.clone());
            if let Some(at) = message.internal_date.as_deref().and_then(unix_of) {
                report.delivered.insert(id.clone(), at);
            }
        } else if message.headers_only
            && store
                .body_state(&id)
                .is_ok_and(|s| s != nail_api::sync::BodyState::HeadersOnly)
        {
            // A resync with headers only keeps a downloaded body (and its
            // index entry).
            keeps_body.push(id.clone());
        }
        let mut summary = parsed.to_summary_with(
            SummaryIds {
                id: id.clone(),
                folder_id: folder.id.clone(),
                account_id: folder.account_id.clone(),
            },
            message.flags,
            message.internal_date.as_deref(),
            prepared.facts.clone(),
        );
        summary.tags.clone_from(&message.keywords);
        // Address autocomplete learns who writes to the user, and whom the
        // user writes to (Sent), never from junk.
        let learned: Vec<Address> = match folder.role {
            FolderRole::Sent => parsed
                .headers
                .to
                .iter()
                .chain(&parsed.headers.cc)
                .cloned()
                .collect(),
            FolderRole::Junk | FolderRole::Trash | FolderRole::Drafts => Vec::new(),
            _ => parsed.headers.from.clone(),
        };
        addresses.push((id.clone(), learned));
        docs.push(IndexDocument::from_parsed(
            id.clone(),
            folder.account_id.clone(),
            parsed,
        ));
        rows.push(SyncedMessage {
            message: StoredMessage {
                summary,
                uid: message.uid,
                blob_hash: Some(blob_hash),
                thread_key: thread_key(parsed),
            },
            meta: Some(MessageMeta {
                remote_thread_id: message.remote_thread_id.clone(),
                ..meta_of(
                    parsed,
                    message
                        .size
                        .filter(|_| message.headers_only)
                        .map_or(message.raw.len(), |s| {
                            usize::try_from(s).unwrap_or(usize::MAX)
                        }),
                )
            }),
        });
    }
    let mut merged = nail_store::MergeReport::default();
    for (headers_only, state) in [
        (false, nail_api::sync::BodyState::Synced),
        (true, nail_api::sync::BodyState::HeadersOnly),
    ] {
        let group: Vec<SyncedMessage> = rows
            .iter()
            .zip(&kept)
            .filter(|(_, m)| m.message.headers_only == headers_only)
            .map(|(r, _)| r.clone())
            .collect();
        if group.is_empty() {
            continue;
        }
        let part = store.merge_with_remote(&group, state, extras)?;
        merged.written += part.written;
        merged.kept_local.extend(part.kept_local);
        merged.skipped.extend(part.skipped);
    }
    // Blob garbage collection (after folder deletions) may have removed a
    // blob between `put` and the row that references it; store it again.
    // Only a removal since the batch was prepared can have done that.
    if blobs.removed_since(batch.mark) {
        for (prepared, row) in kept.iter().zip(&rows) {
            if let Some(hash) = &row.message.blob_hash
                && !blobs.contains(hash)
            {
                blobs.put(&prepared.message.raw)?;
            }
        }
    }
    // WP123: sets, not `Vec::contains` in loops (large batches).
    let skipped: HashSet<&MessageId> = merged.skipped.iter().collect();
    report.new.retain(|id| !skipped.contains(id));
    for row in &rows {
        if !skipped.contains(&row.message.summary.id) {
            report.stored.push(row.message.summary.id.clone());
        }
    }
    let new: HashSet<&MessageId> = report.new.iter().collect();
    let learned: Vec<Address> = addresses
        .into_iter()
        .filter(|(id, _)| new.contains(id))
        .flat_map(|(_, a)| a)
        .collect();
    if !learned.is_empty()
        && let Err(err) = store.record_addresses(&learned, nail_util::time::unix_now())
    {
        tracing::debug!(%err, "cannot record addresses");
    }
    if let Some(index) = index {
        let stored: HashSet<&MessageId> = report.stored.iter().collect();
        let keeps_body: HashSet<&MessageId> = keeps_body.iter().collect();
        docs.retain(|d| stored.contains(&d.message_id) && !keeps_body.contains(&d.message_id));
        if let Err(err) = index.add(&docs) {
            tracing::warn!(%err, "cannot index new messages");
        }
    }
    Ok(report)
}

/// The M0 thread grouping key (root of the `References` chain, else the
/// parent, else the message itself). The store threads by the full headers
/// ([`MessageMeta`]); this key only matters for rows without them.
fn thread_key(parsed: &ParsedMessage) -> Option<String> {
    parsed
        .references
        .first()
        .or_else(|| parsed.in_reply_to.first())
        .cloned()
        .or_else(|| parsed.headers.message_id.clone())
}

/// Fills in threading headers and sizes for messages stored before schema
/// v2 (parsed again from their blobs). Returns how many were updated.
pub(crate) fn backfill_meta(store: &Store, blobs: &BlobStore) -> nail_store::Result<usize> {
    let mut updated = 0;
    loop {
        let batch = store.messages_missing_meta(200)?;
        if batch.is_empty() {
            break;
        }
        let mut rows = Vec::with_capacity(batch.len());
        let mut stuck = 0;
        for (id, hash) in &batch {
            let message = store.get_message(id)?;
            let Ok(raw) = blobs.get(hash) else {
                stuck += 1;
                continue;
            };
            let parsed = nail_mime::parse_message(&raw);
            // The size is always set, so the row is not picked up again.
            rows.push(SyncedMessage {
                message,
                meta: Some(meta_of(&parsed, raw.len())),
            });
        }
        let written = store.merge_messages(&rows)?.written;
        updated += written;
        if written == 0 || stuck == batch.len() {
            break;
        }
    }
    Ok(updated)
}

/// Rows the facts backfill parses per store transaction.
const FACTS_BACKFILL_BATCH: u32 = 200;

/// Fills in the tag line's facts (R12, ADR 0272) of messages stored before
/// schema v30 that have their body, parsed again from their blobs
/// (start-up maintenance; a headers-only row gets its facts when its body
/// arrives). A row whose blob is gone is passed over. Runs to its end once
/// (later rows get their facts when stored; encrypted mail keeps an
/// unknown count and must not be parsed again at every start). Returns how
/// many rows were filled.
pub(crate) fn backfill_facts(store: &Store, blobs: &BlobStore) -> nail_store::Result<usize> {
    if store.facts_backfilled()? {
        return Ok(0);
    }
    let mut filled = 0;
    let mut after = 0;
    loop {
        let batch = store.messages_missing_facts(after, FACTS_BACKFILL_BATCH)?;
        let Some((last, _, _)) = batch.last() else {
            break;
        };
        after = *last;
        let facts: Vec<nail_store::MessageFacts> = batch
            .iter()
            .filter_map(|(_, id, hash)| {
                let raw = blobs.get(hash).ok()?;
                let parsed = nail_mime::parse_message(&raw);
                Some(nail_store::MessageFacts {
                    message_id: id.clone(),
                    has_attachments: parsed.has_attachments(),
                    facts: summary_facts(&raw, &parsed, false),
                })
            })
            .collect();
        filled += store.set_summary_facts(&facts)?;
    }
    store.mark_facts_backfilled()?;
    Ok(filled)
}

/// Rows the flowed preview backfill reads per batch.
const FLOWED_BACKFILL_BATCH: u32 = 200;

/// Whether raw mail has a `format=flowed` part (a cheap test before
/// parsing; quoted or not, any case).
fn has_flowed_part(raw: &[u8]) -> bool {
    [b"format=flowed".as_slice(), b"format=\"flowed\""]
        .iter()
        .any(|needle| {
            raw.windows(needle.len())
                .any(|w| w.eq_ignore_ascii_case(needle))
        })
}

/// Rebuilds the previews and search entries of `format=flowed` mail stored
/// before R13 decoded it (R14, ADR 0278) from the stored bodies: rows whose
/// preview differs from the decoded one get it, and their search entries
/// are replaced. Start-up maintenance after [`backfill_facts`]; runs to its
/// end once ([`Store::flowed_previews_backfilled`]). Each finished batch
/// records its last row ([`Store::flowed_previews_resume`]), so a start
/// after an interrupted pass goes on where it stopped. Returns how many
/// rows changed.
pub(crate) fn backfill_flowed_previews(
    store: &Store,
    blobs: &BlobStore,
    index: &SearchIndex,
) -> Result<usize, nail_search::Error> {
    backfill_flowed_previews_in(store, blobs, index, FLOWED_BACKFILL_BATCH, None)
}

/// [`backfill_flowed_previews`] with its batch size and, for tests, a stop
/// after `max_batches` batches (an interrupted pass).
fn backfill_flowed_previews_in(
    store: &Store,
    blobs: &BlobStore,
    index: &SearchIndex,
    batch_size: u32,
    max_batches: Option<usize>,
) -> Result<usize, nail_search::Error> {
    if store.flowed_previews_backfilled()? {
        return Ok(0);
    }
    let mut changed = 0;
    let mut after = store.flowed_previews_resume()?;
    let mut batches = 0;
    loop {
        if max_batches.is_some_and(|max| batches >= max) {
            return Ok(changed);
        }
        batches += 1;
        let batch = store.messages_with_bodies(after, batch_size)?;
        let Some(last) = batch.last() else {
            break;
        };
        after = last.rowid;
        let mut previews = Vec::new();
        let mut docs = Vec::new();
        for row in batch {
            let Ok(raw) = blobs.get(&row.blob_hash) else {
                continue;
            };
            if !has_flowed_part(&raw) {
                continue;
            }
            let parsed = nail_mime::parse_message(&raw);
            if parsed.preview == row.preview {
                continue;
            }
            docs.push(IndexDocument::from_parsed(
                row.message_id.clone(),
                row.account_id,
                &parsed,
            ));
            previews.push((row.message_id, parsed.preview));
        }
        changed += store.set_message_previews(&previews)?;
        if !docs.is_empty() {
            index.add(&docs)?;
            index.commit()?;
        }
        store.set_flowed_previews_resume(after)?;
    }
    store.mark_flowed_previews_backfilled()?;
    Ok(changed)
}

/// Rebuilds the search index from every stored message's blob. Returns the
/// number of indexed messages.
pub(crate) fn reindex_all(
    store: &Store,
    blobs: &BlobStore,
    index: &SearchIndex,
) -> Result<usize, nail_search::Error> {
    index.clear()?;
    let ids = store.filter_message_ids(&MessageFilter::All)?;
    let mut count = 0;
    for chunk in ids.chunks(200) {
        let mut docs = Vec::with_capacity(chunk.len());
        for id in chunk {
            let Ok(message) = store.get_message(id) else {
                continue;
            };
            let Some(raw) = message.blob_hash.and_then(|h| blobs.get(&h).ok()) else {
                continue;
            };
            docs.push(IndexDocument::from_raw(
                id.clone(),
                message.summary.account_id,
                &raw,
            ));
        }
        count += docs.len();
        index.add(&docs)?;
    }
    index.commit()?;
    Ok(count)
}

/// Messages of an API engine (Gmail, Exchange) fetched per store transaction.
pub(crate) const API_INGEST_CHUNK: usize = 25;

/// Stores messages of an API engine (Gmail, Exchange) in `folder` with
/// their server data in one transaction: no reader sees one without them
/// (ADR 0120).
pub(crate) async fn ingest_api_messages(
    service: &crate::Service,
    folder: Folder,
    messages: Vec<(IncomingMessage, RemoteExtras)>,
) -> crate::error::Result<IngestReport> {
    let mut incoming = Vec::with_capacity(messages.len());
    let mut extras = BTreeMap::new();
    for (message, remote) in messages {
        let id = message
            .id
            .clone()
            .ok_or_else(|| nail_api::ApiError::internal("an API message without its id"))?;
        extras.insert(id, remote);
        incoming.push(message);
    }
    let blobs = service.blobs().clone();
    let index = service.inner.search.get();
    Ok(service
        .store()
        .call(move |s| ingest_with_remote(s, &blobs, Some(&index), &folder, &incoming, &extras))
        .await?)
}

/// Removes messages that left the server: their rows, and their index
/// entries (a failure there is logged, the rows go anyway).
pub(crate) async fn remove_messages(
    service: &crate::Service,
    ids: Vec<MessageId>,
) -> crate::error::Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let index = service.inner.search.get();
    service
        .store()
        .call(move |s| {
            for id in &ids {
                s.delete_message(id)?;
            }
            if let Err(err) = index.remove(&ids) {
                tracing::warn!(%err, "cannot remove deleted messages from the index");
            }
            Ok(())
        })
        .await?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use nail_api::{Account, AccountKind, FolderRole};

    pub(crate) fn setup() -> (Store, BlobStore, tempfile::TempDir, Folder) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_in_memory().unwrap();
        let blobs = BlobStore::open(dir.path().join("blobs")).unwrap();
        store
            .upsert_account(&Account {
                id: "a".into(),
                name: "A".into(),
                email: "a@x".into(),
                kind: AccountKind::Imap,
            })
            .unwrap();
        let folder = Folder {
            id: ids::folder_id(&"a".into(), "INBOX"),
            account_id: "a".into(),
            parent_id: None,
            name: "INBOX".into(),
            path: "INBOX".into(),
            role: FolderRole::Inbox,
            unread: 0,
            total: 0,
        };
        store.upsert_folder(&folder).unwrap();
        (store, blobs, dir, folder)
    }

    pub(crate) fn mail(uid: u32, mid: &str, extra: &str) -> IncomingMessage {
        IncomingMessage {
            uid: Some(uid),
            raw: format!(
                "Message-ID: <{mid}>\r\n{extra}Subject: s{uid}\r\nFrom: x@y\r\nDate: Mon, 1 Jan 2024 10:00:00 +0000\r\n\r\nbody {uid} kangaroo"
            )
            .into_bytes(),
            keywords: vec!["$label1".into()],
            ..IncomingMessage::default()
        }
    }

    /// Ingests `messages` into `folder` with a search index in memory.
    fn ingest_indexed(
        store: &Store,
        blobs: &BlobStore,
        folder: &Folder,
        uid_validity: u32,
        messages: &[IncomingMessage],
    ) -> (SearchIndex, IngestReport) {
        let index = SearchIndex::open_in_ram(nail_search::CommitPolicy::default()).unwrap();
        let report = ingest(store, blobs, Some(&index), folder, uid_validity, messages).unwrap();
        (index, report)
    }

    #[test]
    fn stores_threads_and_indexes() {
        let (store, blobs, _dir, folder) = setup();
        let (index, report) = ingest_indexed(
            &store,
            &blobs,
            &folder,
            7,
            &[mail(1, "a@x", ""), mail(2, "b@x", "In-Reply-To: <a@x>\r\n")],
        );
        assert_eq!(report.new.len(), 2);
        assert_eq!(report.stored, report.new);
        let first = store.get_message(&report.stored[0]).unwrap();
        assert_eq!(first.summary.tags, ["$label1"]);
        let meta = store.message_meta(&report.stored[1]).unwrap();
        assert_eq!(meta.in_reply_to, ["a@x"]);
        assert!(meta.size.unwrap() > 0);
        assert_eq!(
            store.thread_of(&report.stored[0]).unwrap(),
            store.thread_of(&report.stored[1]).unwrap()
        );
        index.commit().unwrap();
        assert_eq!(index.doc_count().unwrap(), 2);

        // Again: nothing new, same ids.
        let again = ingest(&store, &blobs, None, &folder, 7, &[mail(1, "a@x", "")]).unwrap();
        assert!(again.new.is_empty(), "{:?}", again.new);
        assert_eq!(again.stored, report.stored[..1]);
    }

    #[test]
    fn adopts_a_moved_row_without_uid() {
        let (store, blobs, _dir, folder) = setup();
        let first = ingest(&store, &blobs, None, &folder, 1, &[mail(1, "m@x", "")]).unwrap();
        let id = first.stored[0].clone();
        store.set_message_uid(&id, None).unwrap();
        let next = ingest(&store, &blobs, None, &folder, 1, &[mail(9, "m@x", "")]).unwrap();
        assert_eq!(next.stored, std::slice::from_ref(&id));
        assert!(next.new.is_empty(), "{:?}", next.new);
        assert_eq!(store.get_message(&id).unwrap().uid, Some(9));
    }

    #[test]
    fn prepared_batches_keep_their_order() {
        let (store, blobs, _dir, folder) = setup();
        let messages: Vec<IncomingMessage> = (1..=40)
            .map(|uid| mail(uid, &format!("m{uid}@x"), ""))
            .collect();
        let batch = prepare(&blobs, messages.clone()).unwrap();
        assert_eq!(batch.messages.len(), 40);
        for (prepared, message) in batch.messages.iter().zip(&messages) {
            assert_eq!(prepared.message.uid, message.uid);
            assert_eq!(prepared.blob_hash, BlobHash::of(&message.raw));
            assert!(blobs.contains(&prepared.blob_hash));
            assert_eq!(
                prepared.parsed.headers.message_id.as_deref(),
                Some(format!("m{}@x", message.uid.unwrap()).as_str())
            );
        }
        let report = ingest_prepared(&store, &blobs, None, &folder, 3, &batch).unwrap();
        assert_eq!(report.new.len(), 40);
        let uids: Vec<u32> = report
            .stored
            .iter()
            .map(|id| store.get_message(id).unwrap().uid.unwrap())
            .collect();
        assert_eq!(uids, (1..=40).collect::<Vec<_>>());
        assert!(prepare_threads(1) == 1 && prepare_threads(40) >= 1);
        assert!(prepare_threads(10_000) <= MAX_PREPARE_THREADS);
    }

    #[test]
    fn a_blob_removed_after_prepare_is_stored_again() {
        let (store, blobs, _dir, folder) = setup();
        let batch = prepare(&blobs, vec![mail(1, "gone@x", "")]).unwrap();
        // A garbage collection between prepare and the merge.
        let hash = batch.messages[0].blob_hash.clone();
        assert!(blobs.remove(&hash).unwrap());
        let report = ingest_prepared(&store, &blobs, None, &folder, 1, &batch).unwrap();
        assert_eq!(report.new.len(), 1);
        assert!(blobs.contains(&hash), "the blob was written again");
        let stored = store.get_message(&report.new[0]).unwrap();
        assert_eq!(stored.blob_hash, Some(hash));
    }

    #[test]
    fn existing_uids_and_moved_rows_keep_their_ids() {
        let (store, blobs, _dir, folder) = setup();
        let first = ingest(&store, &blobs, None, &folder, 5, &[mail(1, "a@x", "")]).unwrap();
        // The same UID again (a resync): same row, not new.
        let again = ingest(&store, &blobs, None, &folder, 5, &[mail(1, "a@x", "")]).unwrap();
        assert_eq!(again.stored, first.stored);
        assert!(again.new.is_empty(), "{:?}", again.new);
        // Two UID-less rows with one Message-ID: the oldest is adopted.
        let older = ingest(&store, &blobs, None, &folder, 5, &[mail(2, "dup@x", "")]).unwrap();
        let newer = ingest(
            &store,
            &blobs,
            None,
            &folder,
            5,
            &[IncomingMessage {
                raw: b"Message-ID: <dup@x>\r\nSubject: s\r\nFrom: x@y\r\nDate: Tue, 2 Jan 2024 10:00:00 +0000\r\n\r\nb"
                    .to_vec(),
                ..mail(3, "dup@x", "")
            }],
        )
        .unwrap();
        store.set_message_uid(&older.stored[0], None).unwrap();
        store.set_message_uid(&newer.stored[0], None).unwrap();
        let adopted = ingest(&store, &blobs, None, &folder, 5, &[mail(9, "dup@x", "")]).unwrap();
        assert_eq!(adopted.stored, older.stored);
        assert!(adopted.new.is_empty(), "{:?}", adopted.new);
        assert_eq!(store.get_message(&older.stored[0]).unwrap().uid, Some(9));
        assert_eq!(store.get_message(&newer.stored[0]).unwrap().uid, None);
    }

    #[test]
    fn reindexes_from_blobs() {
        let (store, blobs, _dir, folder) = setup();
        ingest(&store, &blobs, None, &folder, 1, &[mail(1, "m@x", "")]).unwrap();
        let index = SearchIndex::open_in_ram(nail_search::CommitPolicy::default()).unwrap();
        assert_eq!(reindex_all(&store, &blobs, &index).unwrap(), 1);
        assert_eq!(index.doc_count().unwrap(), 1);
        assert_eq!(backfill_meta(&store, &blobs).unwrap(), 0);
    }

    /// A message with a PDF, an executable and an iTIP part whose
    /// `METHOD` (CANCEL) differs from the part's `method` parameter.
    const RICH: &str = "Message-ID: <rich@x>\r\nFrom: Grace <grace@example.org>\r\n\
Subject: Rich\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=outer\r\n\r\n\
--outer\r\nContent-Type: multipart/alternative; boundary=alt\r\n\r\n\
--alt\r\nContent-Type: text/plain\r\n\r\nThe meeting is off.\r\n\
--alt\r\nContent-Type: text/calendar; method=REQUEST; charset=utf-8\r\n\r\n\
BEGIN:VCALENDAR\r\nVERSION:2.0\r\nMETHOD:CANCEL\r\nBEGIN:VEVENT\r\nUID:rich-1\r\n\
DTSTAMP:20261001T080000Z\r\nDTSTART:20261005T090000Z\r\nSUMMARY:Review\r\n\
ORGANIZER:mailto:grace@example.org\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n--alt--\r\n\
--outer\r\nContent-Type: application/pdf\r\n\
Content-Disposition: attachment; filename=\"agenda.pdf\"\r\n\r\n%PDF\r\n\
--outer\r\nContent-Type: application/octet-stream\r\n\
Content-Disposition: attachment; filename=\"tool.exe\"\r\n\r\nMZ\r\n--outer--\r\n";

    /// An OpenPGP/MIME message (sync never decrypts it).
    const ENCRYPTED: &str = "Message-ID: <enc@x>\r\nFrom: ada@example.org\r\nMIME-Version: 1.0\r\n\
Content-Type: multipart/encrypted; protocol=\"application/pgp-encrypted\"; boundary=b\r\n\r\n\
--b\r\nContent-Type: application/pgp-encrypted\r\n\r\nVersion: 1\r\n\
--b\r\nContent-Type: application/octet-stream; name=\"encrypted.asc\"\r\n\r\n\
-----BEGIN PGP MESSAGE-----\r\nhQEMA\r\n-----END PGP MESSAGE-----\r\n--b--\r\n";

    fn raw_mail(uid: u32, raw: &str, headers_only: bool) -> IncomingMessage {
        let raw = if headers_only {
            let end = raw.find("\r\n\r\n").unwrap() + 4;
            &raw[..end]
        } else {
            raw
        };
        IncomingMessage {
            uid: Some(uid),
            raw: raw.as_bytes().to_vec(),
            headers_only,
            ..IncomingMessage::default()
        }
    }

    fn facts_of(store: &Store, id: &MessageId) -> SummaryFacts {
        store.get_message(id).unwrap().summary.facts
    }

    /// R12 (ADR 0272): every engine stores its mail through `ingest`, which
    /// fills the tag line's facts from the reader's parse and the
    /// invitation card's iTIP reading.
    #[test]
    fn ingest_fills_the_tag_line_facts() {
        use nail_api::scheduling::ItipMethod;
        use nail_api::security::SummaryWarning;
        let (store, blobs, _dir, folder) = setup();
        let report = ingest(
            &store,
            &blobs,
            None,
            &folder,
            1,
            &[raw_mail(1, RICH, false)],
        )
        .unwrap();
        let id = &report.stored[0];
        let facts = facts_of(&store, id);
        assert_eq!(facts.invitation, Some(ItipMethod::Cancel), "METHOD wins");
        assert_eq!(facts.warning, Some(SummaryWarning::Attachment));
        let listed = store.get_message(id).unwrap();
        assert!(listed.summary.has_attachments);
        // The reader's tag-line count: the listed attachments without the
        // unnamed calendar part, which is the invitation itself.
        let raw = blobs.get(listed.blob_hash.as_ref().unwrap()).unwrap();
        let parsed = nail_mime::parse_message(&raw);
        let counted = parsed.summary_facts().attachment_count;
        assert!(counted >= Some(2), "{:?}", parsed.attachments);
        assert_eq!(facts.attachment_count, counted);

        // Plain mail: no attachments, no invitation, no warning.
        let report = ingest(&store, &blobs, None, &folder, 1, &[mail(2, "plain@x", "")]).unwrap();
        assert_eq!(
            facts_of(&store, &report.stored[0]),
            SummaryFacts {
                attachment_count: Some(0),
                invitation: None,
                warning: None,
            }
        );
    }

    /// R12: a header block leaves the attachment count unknown until the
    /// body arrives; so does encrypted mail (sync never decrypts).
    #[test]
    fn header_blocks_and_encrypted_mail_leave_the_count_unknown() {
        let (store, blobs, _dir, folder) = setup();
        let report = ingest(&store, &blobs, None, &folder, 1, &[raw_mail(3, RICH, true)]).unwrap();
        let id = report.stored[0].clone();
        assert_eq!(facts_of(&store, &id), SummaryFacts::default());
        // The body arrives with a full sync of the folder.
        ingest(
            &store,
            &blobs,
            None,
            &folder,
            1,
            &[raw_mail(3, RICH, false)],
        )
        .unwrap();
        assert!(facts_of(&store, &id).attachment_count.is_some());

        let report = ingest(
            &store,
            &blobs,
            None,
            &folder,
            1,
            &[raw_mail(4, ENCRYPTED, false)],
        )
        .unwrap();
        assert_eq!(facts_of(&store, &report.stored[0]).attachment_count, None);
    }

    /// R12: rows stored before schema v30 get their facts from their
    /// stored bodies once; a row whose blob is gone is passed over.
    #[test]
    fn the_backfill_fills_old_rows_from_their_bodies() {
        let (store, blobs, _dir, folder) = setup();
        let report = ingest(
            &store,
            &blobs,
            None,
            &folder,
            1,
            &[raw_mail(5, RICH, false), mail(6, "gone@x", "")],
        )
        .unwrap();
        let expected = facts_of(&store, &report.stored[0]);
        // Both rows as an older version stored them: no facts. The second
        // one's blob is gone.
        for (i, id) in report.stored.iter().enumerate() {
            let mut old = store.get_message(id).unwrap();
            old.summary.facts = SummaryFacts::default();
            if i == 1 {
                old.blob_hash = Some(BlobHash::of(b"missing"));
            }
            store.upsert_message(&old).unwrap();
        }
        assert_eq!(backfill_facts(&store, &blobs).unwrap(), 1);
        assert_eq!(facts_of(&store, &report.stored[0]), expected);
        assert_eq!(facts_of(&store, &report.stored[1]), SummaryFacts::default());
        assert!(store.facts_backfilled().unwrap());
        assert_eq!(backfill_facts(&store, &blobs).unwrap(), 0, "once");
    }

    /// R12 review: encrypted mail keeps an unknown attachment count, so its
    /// row still looks unfilled after the backfill; a later start does not
    /// parse it again.
    #[test]
    fn the_backfill_does_not_parse_encrypted_mail_at_every_start() {
        let (store, blobs, _dir, folder) = setup();
        let encrypted = &ENCRYPTED.replace("<enc@x>", "<enc-old@x>");
        let report = ingest(
            &store,
            &blobs,
            None,
            &folder,
            1,
            &[raw_mail(7, encrypted, false)],
        )
        .unwrap();
        let id = &report.stored[0];
        assert_eq!(backfill_facts(&store, &blobs).unwrap(), 1, "parsed once");
        assert_eq!(facts_of(&store, id).attachment_count, None);
        // Still selected by the store's query, but the pass is done.
        assert_eq!(store.messages_missing_facts(0, 10).unwrap().len(), 1);
        assert_eq!(backfill_facts(&store, &blobs).unwrap(), 0, "not again");
    }

    /// A `format=flowed; delsp=yes` body whose soft break splits a word.
    const FLOWED: &str = "Message-ID: <flowed@x>\r\nSubject: Flowed\r\nFrom: x@y\r\n\
        Date: Mon, 1 Jan 2024 10:00:00 +0000\r\nMIME-Version: 1.0\r\n\
        Content-Type: text/plain; charset=utf-8; format=flowed; delsp=yes\r\n\r\n\
        The wallaby met a platy \r\npus today.\r\n";

    /// R14 (ADR 0278): a store from before R13 holds a flowed message
    /// with the hard-wrapped preview and search entry. The backfill
    /// rebuilds both once from the stored body; other mail is untouched.
    #[test]
    fn the_flowed_backfill_rebuilds_old_previews_and_search_entries_once() {
        let (store, blobs, _dir, folder) = setup();
        let (index, report) = ingest_indexed(
            &store,
            &blobs,
            &folder,
            1,
            &[raw_mail(1, FLOWED, false), mail(2, "plain@x", "")],
        );
        let (flowed, plain) = (report.stored[0].clone(), report.stored[1].clone());
        let decoded = store.get_message(&flowed).unwrap().summary.preview;
        assert!(decoded.contains("platypus"), "{decoded}");
        // As R12 stored it: the body read as fixed text.
        let fixed = nail_mime::parse_message(FLOWED.replace("format=flowed; ", "").as_bytes());
        assert!(fixed.preview.contains("platy pus"), "{}", fixed.preview);
        store
            .set_message_previews(&[(flowed.clone(), fixed.preview.clone())])
            .unwrap();
        index
            .add(&[IndexDocument::from_parsed(
                flowed.clone(),
                folder.account_id.clone(),
                &fixed,
            )])
            .unwrap();
        index.commit().unwrap();
        let found = |word: &str| {
            index
                .search_text(nail_search::query::TextField::Body, word)
                .unwrap()
                .into_iter()
                .map(|(id, _)| id)
                .collect::<Vec<_>>()
        };
        assert_eq!(found("platypus"), Vec::<MessageId>::new(), "the old entry");
        let plain_before = store.get_message(&plain).unwrap().summary.preview;

        assert_eq!(backfill_flowed_previews(&store, &blobs, &index).unwrap(), 1);
        assert_eq!(store.get_message(&flowed).unwrap().summary.preview, decoded);
        assert_eq!(found("platypus"), std::slice::from_ref(&flowed));
        assert!(found("pus").is_empty(), "the old entry is replaced");
        assert_eq!(
            store.get_message(&plain).unwrap().summary.preview,
            plain_before
        );
        assert!(store.flowed_previews_backfilled().unwrap());

        // Once: a later start reads nothing.
        store
            .set_message_previews(&[(flowed.clone(), fixed.preview)])
            .unwrap();
        assert_eq!(backfill_flowed_previews(&store, &blobs, &index).unwrap(), 0);
    }

    /// An interrupted pass goes on after the last finished batch at the
    /// next start instead of reading every row again.
    #[test]
    fn an_interrupted_flowed_backfill_resumes_after_its_last_batch() {
        let (store, blobs, _dir, folder) = setup();
        let second = FLOWED.replace("<flowed@x>", "<flowed2@x>");
        let (index, report) = ingest_indexed(
            &store,
            &blobs,
            &folder,
            1,
            &[raw_mail(1, FLOWED, false), raw_mail(2, &second, false)],
        );
        let decoded = store
            .get_message(&report.stored[0])
            .unwrap()
            .summary
            .preview;
        let fixed =
            nail_mime::parse_message(FLOWED.replace("format=flowed; ", "").as_bytes()).preview;
        let as_r12: Vec<_> = report
            .stored
            .iter()
            .map(|id| (id.clone(), fixed.clone()))
            .collect();
        store.set_message_previews(&as_r12).unwrap();

        // Closed after the first batch of one row.
        assert_eq!(
            backfill_flowed_previews_in(&store, &blobs, &index, 1, Some(1)).unwrap(),
            1
        );
        assert!(!store.flowed_previews_backfilled().unwrap());
        assert!(store.flowed_previews_resume().unwrap() > 0);
        let preview = |id: &MessageId| store.get_message(id).unwrap().summary.preview;
        assert_eq!(preview(&report.stored[0]), decoded);
        assert_eq!(preview(&report.stored[1]), fixed);

        // The first row is not read again: an old preview put back on it
        // stays, and only the second row changes.
        store.set_message_previews(&as_r12[..1]).unwrap();
        assert_eq!(backfill_flowed_previews(&store, &blobs, &index).unwrap(), 1);
        assert_eq!(preview(&report.stored[0]), fixed);
        assert_eq!(preview(&report.stored[1]), decoded);
        assert!(store.flowed_previews_backfilled().unwrap());
    }

    #[test]
    fn flowed_parts_are_found_in_raw_mail() {
        assert!(has_flowed_part(FLOWED.as_bytes()));
        assert!(has_flowed_part(
            b"Content-Type: text/plain; FORMAT=\"Flowed\""
        ));
        assert!(!has_flowed_part(b"Content-Type: text/plain; format=fixed"));
    }
}
