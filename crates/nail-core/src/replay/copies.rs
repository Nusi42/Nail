//! Recognising the copy an earlier attempt filed on another server
//! (ADR 0285, section 2).
//!
//! An `APPEND` or an API upload whose answer was lost may or may not have
//! been carried out. Before the first one, the operation records the state
//! of the target ([`CopyAttempt`]); a retry looks at what is newer than that
//! and decides ([`Earlier`]): its own copy is there, nothing was filed, or
//! it cannot tell. In the last case nothing is filed and nothing deleted:
//! the operation fails visibly and the source stays.
//!
//! Two messages count as the same only when the stored one contains
//! everything the original has ([`same_message`]). When in doubt they are
//! different: that costs a second copy at most, never the only one.

use nail_api::engine::EngineError;
use nail_api::{ErrorCode, LocalizedMessage};
use nail_proto_imap::{BodyFetch, FolderStatus, ImapClient, ImapError, SearchKey};
use nail_store::{CopyAttempt, Operation, QueuedOp};

use crate::service::Service;

/// The text of a move that cannot tell whether its copy was filed.
const UNCLEAR_MOVE: &str = "move-copy-unclear";
/// The same of an upload of a message that is only on this computer.
const UNCLEAR_UPLOAD: &str = "upload-copy-unclear";

/// How much a server may add to a message while filing it (header fields
/// such as `Received` or `Message-ID`), in bytes.
const ADDED_HEADERS: usize = 4096;

/// Header blocks fetched per command while comparing.
const HEADER_BATCH: usize = 200;

/// What a retry found out about the attempts before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Earlier<T> {
    /// The copy is there.
    Filed(T),
    /// No copy was filed.
    Absent,
    /// There may be one, but nothing tells which message it is.
    Unclear,
}

impl<T> Earlier<T> {
    /// The verdict on the identical messages in a target. While the
    /// recorded state is valid they are all newer than the first attempt,
    /// so a single one is the copy; otherwise any of them may be older.
    pub(crate) fn of(mut identical: Vec<T>, state_is_valid: bool) -> Self {
        match (identical.pop(), identical.is_empty()) {
            (None, _) => Self::Absent,
            (Some(only), true) if state_is_valid => Self::Filed(only),
            _ => Self::Unclear,
        }
    }
}

/// The permanent failure of an operation that cannot tell whether its copy
/// was filed; its text names the message and the target folder.
pub(crate) async fn unclear(service: &Service, op: &QueuedOp) -> EngineError {
    let id = op.operation.message_id().clone();
    let (text, folder) = match &op.operation {
        Operation::MoveMessage {
            target_folder_id, ..
        } => (UNCLEAR_MOVE, Some(target_folder_id.clone())),
        Operation::AppendMessage { folder_id, .. } => (UNCLEAR_UPLOAD, Some(folder_id.clone())),
        _ => (UNCLEAR_MOVE, None),
    };
    let names = service
        .store()
        .call(move |s| {
            let folder = folder.map(|f| s.get_folder(&f)).transpose()?;
            Ok((s.get_message(&id)?.summary.subject, folder))
        })
        .await;
    let (subject, folder) = names.unwrap_or_else(|err| {
        tracing::warn!(op = %op.id, %err, "cannot name the message of a failed write");
        (String::new(), None)
    });
    let account = folder.as_ref().and_then(|f| {
        let config = service.inner.accounts.config();
        config.account(&f.account_id).map(|a| a.name.clone())
    });
    EngineError::permanent(
        ErrorCode::Conflict,
        format!(
            "cannot tell whether an earlier attempt filed a copy of message {}; the original stays",
            op.operation.message_id()
        ),
    )
    .with_localized(unclear_text(
        text,
        &subject,
        &folder.map(|f| f.name).unwrap_or_default(),
        &account.unwrap_or_default(),
    ))
}

/// The text `id` ([`UNCLEAR_MOVE`], [`UNCLEAR_UPLOAD`]) with its arguments.
fn unclear_text(id: &str, subject: &str, folder: &str, account: &str) -> LocalizedMessage {
    LocalizedMessage::new(id)
        .arg("named", if subject.is_empty() { "no" } else { "yes" })
        .arg("subject", subject)
        .arg("folder", folder)
        .arg("account", account)
}

/// Records the target's state with `op`. The copy may only be sent after
/// this succeeded; a failure leaves the operation queued.
pub(crate) async fn record(
    service: &Service,
    op: &QueuedOp,
    attempt: CopyAttempt,
) -> Result<(), EngineError> {
    let id = op.id;
    let recorded = service
        .store()
        .call(move |s| s.record_copy_attempt(id, &attempt))
        .await;
    match recorded {
        Ok(true) => Ok(()),
        Ok(false) => Err(EngineError::temporary(
            ErrorCode::Conflict,
            "the operation is not waiting any more; no copy was sent",
        )),
        Err(err) => Err(EngineError::temporary(
            ErrorCode::Internal,
            format!("cannot record the target's state, no copy was sent: {err}"),
        )),
    }
}

// ---------------------------------------------------------------------------
// Comparing messages

/// A message in comparable form: line ends unified, header fields unfolded.
struct Comparable {
    fields: Vec<String>,
    body: Vec<u8>,
}

impl Comparable {
    fn of(raw: &[u8]) -> Self {
        let mut text = Vec::with_capacity(raw.len());
        for (i, byte) in raw.iter().enumerate() {
            if *byte != b'\r' || raw.get(i + 1) != Some(&b'\n') {
                text.push(*byte);
            }
        }
        let (head, mut body) = if text.starts_with(b"\n") {
            (Vec::new(), text.split_off(1))
        } else if let Some(end) = text.windows(2).position(|w| w == b"\n\n") {
            let body = text.split_off(end + 2);
            (text, body)
        } else {
            (text, Vec::new())
        };
        // Servers may add or drop line ends at the very end.
        while body.last() == Some(&b'\n') {
            body.pop();
        }
        let mut fields: Vec<String> = Vec::new();
        // Lossless for the comparison of 8-bit headers: one char per byte.
        let head: String = head.iter().map(|b| char::from(*b)).collect();
        for line in head.split('\n').filter(|l| !l.is_empty()) {
            let words = line.split([' ', '\t']).filter(|w| !w.is_empty());
            let words = words.collect::<Vec<_>>().join(" ");
            match fields.last_mut() {
                Some(field) if line.starts_with([' ', '\t']) => {
                    field.push(' ');
                    field.push_str(&words);
                }
                _ => fields.push(words),
            }
        }
        Self { fields, body }
    }

    /// Whether `stored` has every header field of this message, in order
    /// (servers only add fields).
    fn headers_kept_in(&self, stored: &Self) -> bool {
        let mut rest = stored.fields.iter();
        self.fields.iter().all(|field| rest.any(|f| f == field))
    }

    fn kept_in(&self, stored: &Self) -> bool {
        self.body == stored.body && self.headers_kept_in(stored)
    }
}

/// Whether `stored` is `original` as a server keeps it: the same body and
/// every header field of the original, in order. Line ends, folding and
/// header fields the server added do not count.
pub(crate) fn same_message(original: &[u8], stored: &[u8]) -> bool {
    Comparable::of(original).kept_in(&Comparable::of(stored))
}

// ---------------------------------------------------------------------------
// IMAP

/// What `op`'s earlier attempts left in the IMAP folder `path`, which was
/// just selected with `status`.
pub(crate) async fn earlier_imap_copy(
    client: &mut ImapClient,
    op: &QueuedOp,
    path: &str,
    status: &FolderStatus,
    header_message_id: Option<&str>,
    raw: &[u8],
) -> Result<Earlier<u32>, ImapError> {
    if op.copy_attempt.is_none() {
        // Queued before the state was recorded: only the Message-ID tells.
        return Ok(match header_message_id {
            Some(header) if op.attempts > 1 => client
                .find_by_message_id(path, header)
                .await?
                .first()
                .map_or(Earlier::Absent, |uid| Earlier::Filed(*uid)),
            _ => Earlier::Absent,
        });
    }
    let first_uid = valid_uid_next(op, status);
    let identical = imap_copies(client, path, first_uid, header_message_id, raw).await?;
    Ok(Earlier::of(identical, first_uid.is_some()))
}

/// The UIDNEXT `op` recorded, while the folder still counts its UIDs the
/// same way.
pub(crate) fn valid_uid_next(op: &QueuedOp, status: &FolderStatus) -> Option<u32> {
    match &op.copy_attempt {
        Some(CopyAttempt::Imap {
            uid_validity,
            uid_next,
        }) if *uid_validity == status.uid_validity => Some(*uid_next),
        _ => None,
    }
}

/// The messages of `path` (from `first_uid` on, else all) that are the same
/// as `raw`: by the Message-ID where there is one, else by size and content.
/// Messages marked `\Deleted` do not count, they are about to go.
pub(crate) async fn imap_copies(
    client: &mut ImapClient,
    path: &str,
    first_uid: Option<u32>,
    header_message_id: Option<&str>,
    raw: &[u8],
) -> Result<Vec<u32>, ImapError> {
    let mut found = match header_message_id {
        Some(header) => client.find_by_message_id(path, header).await?,
        None => {
            client
                .search_messages(path, &by_size(first_uid, raw))
                .await?
        }
    };
    found.retain(|uid| first_uid.is_none_or(|first| *uid >= first));
    let original = Comparable::of(raw);
    let (mut present, mut alike) = (Vec::new(), Vec::new());
    for uids in found.chunks(HEADER_BATCH) {
        for message in client
            .fetch_batch_with(uids, BodyFetch::HeadersOnly)
            .await?
        {
            if message.deleted {
                continue;
            }
            present.push(message.uid);
            if original.headers_kept_in(&Comparable::of(&message.raw)) {
                alike.push(message.uid);
            }
        }
    }
    if header_message_id.is_some() && present.len() < 2 {
        return Ok(present);
    }
    let mut identical = Vec::new();
    for uid in alike {
        if let Some(message) = client.fetch_body(path, uid).await?
            && original.kept_in(&Comparable::of(&message.raw))
        {
            identical.push(uid);
        }
    }
    // Several messages with this Message-ID: the content may single out one.
    if header_message_id.is_some() && identical.len() != 1 {
        return Ok(present);
    }
    Ok(identical)
}

/// The messages that can be `raw` by their size.
fn by_size(first_uid: Option<u32>, raw: &[u8]) -> SearchKey {
    let bytes = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let line_ends = raw.split(|b| *b == b'\n').count() - 1;
    let mut keys: Vec<SearchKey> = first_uid.map(SearchKey::UidFrom).into_iter().collect();
    keys.push(SearchKey::Larger(bytes(
        raw.len().saturating_sub(line_ends + 1),
    )));
    keys.push(SearchKey::Smaller(bytes(
        raw.len() + line_ends + ADDED_HEADERS,
    )));
    SearchKey::And(keys)
}

#[cfg(test)]
mod tests {
    use nail_testkit::{MailStore, MockCapabilities, MockImapConfig, MockImapServer};

    use super::*;

    const RAW: &[u8] =
        b"From: Ann <ann@example.org>\r\nSubject: Scan of\r\n page 1\r\n\r\nHello\r\nyou\r\n";

    #[test]
    fn a_stored_copy_may_differ_in_what_servers_change() {
        assert!(same_message(RAW, RAW));
        // Line ends, folding, a line end at the end.
        let unix = b"From: Ann <ann@example.org>\nSubject: Scan of page 1\n\nHello\nyou\n\n";
        assert!(same_message(RAW, unix));
        // Added header fields, before and between.
        let added = b"Received: by mx\r\nFrom: Ann <ann@example.org>\r\nMessage-ID: <new@mx>\r\nSubject: Scan of page 1\r\n\r\nHello\r\nyou";
        assert!(same_message(RAW, added));
        // The stored one lacks what the server added elsewhere: not the same.
        assert!(!same_message(added, RAW));
    }

    #[test]
    fn different_messages_are_never_the_same() {
        for other in [
            &b"From: Ann <ann@example.org>\r\nSubject: Scan of page 1\r\n\r\nHello\r\nall\r\n"[..],
            b"From: Ann <ann@example.org>\r\nSubject: Scan of page 2\r\n\r\nHello\r\nyou\r\n",
            b"Subject: Scan of page 1\r\n\r\nHello\r\nyou\r\n",
            b"Subject: Scan of page 1\r\nFrom: Ann <ann@example.org>\r\n\r\nHello\r\nyou\r\n",
            b"\r\nHello\r\nyou\r\n",
            b"",
        ] {
            assert!(
                !same_message(RAW, other),
                "{}",
                String::from_utf8_lossy(other)
            );
        }
        // 8-bit headers compare byte by byte.
        assert!(!same_message(b"Subject: \xe4\n\nx", b"Subject: \xf6\n\nx"));
    }

    #[test]
    fn one_new_identical_message_is_the_copy() {
        assert_eq!(Earlier::of(vec![7], true), Earlier::Filed(7));
        assert_eq!(Earlier::<u32>::of(vec![], true), Earlier::Absent);
        assert_eq!(Earlier::<u32>::of(vec![], false), Earlier::Absent);
        assert_eq!(Earlier::of(vec![7, 8], true), Earlier::Unclear);
        assert_eq!(Earlier::of(vec![7], false), Earlier::Unclear);
    }

    #[test]
    fn the_failure_names_the_message_and_the_folder() {
        let render =
            |id, subject| crate::strings::render(None, &unclear_text(id, subject, "Inbox", "Work"));
        let moved = render(UNCLEAR_MOVE, "Lunch?");
        assert!(moved.contains("“Lunch?”"), "{moved}");
        assert!(moved.contains("Inbox (Work)"), "{moved}");
        assert!(moved.contains("Choose Dismiss"), "{moved}");
        let uploaded = render(UNCLEAR_UPLOAD, "Lunch?");
        assert!(uploaded.contains("“Lunch?”"), "{uploaded}");
        assert!(uploaded.contains("Inbox (Work)"), "{uploaded}");
        assert!(!uploaded.contains("original"), "{uploaded}");
        for id in [UNCLEAR_MOVE, UNCLEAR_UPLOAD] {
            let unnamed = render(id, "");
            assert!(unnamed.contains("message without a subject"), "{unnamed}");
            assert!(!unnamed.contains('“'), "{unnamed}");
        }
    }

    /// Only new, identical messages that are not about to be deleted count,
    /// also on a server without UIDPLUS or CONDSTORE.
    #[tokio::test]
    async fn imap_copies_are_found_by_content_or_message_id() {
        const FOLDER: &str = "Target";
        let store = MailStore::new();
        store.add_mailbox(FOLDER, nail_api::FolderRole::Archive);
        let config = MockImapConfig {
            capabilities: MockCapabilities::imap4rev1(),
            ..MockImapConfig::default()
        };
        let server = MockImapServer::start(config, store).await.unwrap();
        let add = |raw: &[u8], flags: &[&str]| server.store().append(FOLDER, raw, flags).unwrap();
        let similar = String::from_utf8_lossy(RAW).replace("you", "all");
        let old = add(RAW, &[]);
        let deleted = add(RAW, &["\\Deleted"]);
        add(similar.as_bytes(), &[]);
        let copy = add(RAW, &[]);

        let settings = nail_proto_imap::ImapConfig::new(server.host())
            .with_port(server.port())
            .with_security(nail_proto_imap::Security::InsecurePlaintext);
        let credentials =
            nail_proto_imap::Credentials::new(&server.config().username, &server.config().password);
        let mut client = ImapClient::connect(&settings, &credentials).await.unwrap();
        client.select(FOLDER).await.unwrap();
        let mut find = async |first, header, raw: &[u8]| {
            imap_copies(&mut client, FOLDER, first, header, raw)
                .await
                .unwrap()
        };
        assert_eq!(find(None, None, RAW).await, [old, copy]);
        assert_eq!(find(Some(deleted), None, RAW).await, [copy]);
        // `n:*` always names the newest message: the bound is checked.
        assert_eq!(find(Some(copy + 1), None, RAW).await, Vec::<u32>::new());

        // With a Message-ID it decides alone; the content only picks one of
        // several.
        let with_id = [b"Message-ID: <a@example.org>\r\n", RAW].concat();
        let changed = [b"Message-ID: <a@example.org>\r\n", similar.as_bytes()].concat();
        let id = Some("a@example.org");
        let first = add(&changed, &[]);
        assert_eq!(find(None, id, &with_id).await, [first]);
        let second = add(&with_id, &[]);
        assert_eq!(find(None, id, &with_id).await, [second]);
        let third = add(&with_id, &[]);
        assert_eq!(find(None, id, &with_id).await, [first, second, third]);
    }

    #[test]
    fn the_size_search_covers_line_ends_and_added_headers() {
        let raw = b"A: b\n\nxy\n";
        assert_eq!(
            by_size(Some(5), raw).to_command().unwrap(),
            "UID 5:* LARGER 5 SMALLER 4108"
        );
        assert_eq!(
            by_size(None, raw).to_command().unwrap(),
            "LARGER 5 SMALLER 4108"
        );
    }
}
