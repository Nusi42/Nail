//! The mail side of the MCP server against the real core (`demo-multi`
//! mock servers), through a real MCP client: every resource and read tool,
//! and every mail write, checked against what the core, the UI's requests
//! and the mock servers then hold — and the user's undo of an agent's mail
//! changes from the activity log (R9, ADR 0259).

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
use common::mcp::{
    McpFixture, McpTestClient, WORK_INBOX_MESSAGES, allow, assert_nothing_pending,
    call_tool as call, confirmed_call, get_prompt, grant, grant_all, read_blob, read_json,
    read_refused, read_text,
};
use common::{Multi, eventually, find, folder, messages_in, request, subjects, until_some};

use nail_api::agents::{ActionActor, ActionAttribution, ActionKind};
use nail_api::context::UiContext;
use nail_api::mail_actions::{MAIL_UNDO_SECS, MailActionIssue, MailActionKind};
use nail_api::mcp::{McpGrant, McpScope};
use nail_api::security::{
    CryptoTechnology, DecryptionState, KeyAlgorithm, SecretProtection, SendCrypto,
};
use nail_api::undo::{AgentMailChange, ChangeUndo, NotUndoableReason, UndoHandle};
use nail_api::{
    ErrorCode, Event, Folder, FolderRole, MailBatchId, MessageId, MessageSummary, Request, Response,
};
use nail_core::McpCore;
use nail_core::demo::{
    MULTI_HEADERS_ONLY_FOLDER, MULTI_HOME_EMAIL, MULTI_HOME_ID, MULTI_WORK_EMAIL, MULTI_WORK_ID,
};
use nail_mcp::{CoreAccess as _, McpData as _};
use serde_json::{Value, json};
use tokio::sync::broadcast;

/// The phishing test message in the work inbox.
const HOSTILE: &str = "verify your mailbox";

/// The invoice in the work inbox (a PDF and a CSV attached).
const INVOICE: &str = "Your invoice for September 2026";

/// The work account's newsletter folder (synced headers only), which the
/// restricted grants exclude.
async fn newsletters(f: &Multi) -> Folder {
    common::folder_at(&f.service, MULTI_WORK_ID, MULTI_HEADERS_ONLY_FOLDER)
        .await
        .unwrap()
}

/// `scopes` on the work account, without its newsletter folder.
fn work_grant(newsletters: &Folder, scopes: &[McpScope]) -> McpGrant {
    McpGrant {
        excluded_folders: vec![newsletters.id.clone()],
        ..grant(scopes, &[MULTI_WORK_ID])
    }
}

/// The message in the work account's newsletter folder, once synced.
async fn the_newsletter(f: &Multi) -> MessageSummary {
    let folder = newsletters(f).await;
    until_some("the newsletter", || async {
        common::messages(&f.service, &folder.id)
            .await
            .into_iter()
            .next()
    })
    .await
}

/// The ids of a list of message summaries.
fn ids(list: &Value) -> Vec<&str> {
    list.as_array()
        .unwrap_or_else(|| panic!("a list: {list}"))
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn mail_resources_show_what_the_core_holds_within_the_grant() {
    let m = McpFixture::start().await;
    let f = &m.f;
    let newsletters = newsletters(f).await;
    let limited = work_grant(&newsletters, &[McpScope::Read]);
    let reader = m.client("Reader", limited).await;

    // Accounts: only the granted one, with its folders' URI.
    let accounts = read_json(&reader, "nail://accounts").await;
    let accounts = accounts["accounts"].as_array().unwrap();
    assert_eq!(accounts.len(), 1, "{accounts:?}");
    assert_eq!(accounts[0]["id"], MULTI_WORK_ID);
    let folders_uri = accounts[0]["folders_uri"].as_str().unwrap();

    // Folders: the core's, without the excluded one.
    let folders = read_json(&reader, folders_uri).await;
    let listed: Vec<&str> = folders["folders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_str().unwrap())
        .collect();
    let core: Vec<String> = common::folders(&f.service, MULTI_WORK_ID)
        .await
        .into_iter()
        .filter(|f| f.id != newsletters.id)
        .map(|f| f.id.as_str().to_owned())
        .collect();
    assert_eq!(listed, core);
    let inbox = folder(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
        .await
        .unwrap();
    let inbox_entry = folders["folders"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == inbox.id.as_str())
        .unwrap();
    let messages_uri = inbox_entry["messages_uri"].as_str().unwrap().to_owned();

    // Messages of a folder, paged: the pages join up to the core's list.
    let first = read_json(&reader, &format!("{messages_uri}?offset=0&limit=10")).await;
    assert_eq!(first["total"], WORK_INBOX_MESSAGES);
    assert_eq!(first["next_offset"], 10);
    let second = read_json(&reader, &format!("{messages_uri}?offset=10&limit=10")).await;
    assert_eq!(second["next_offset"], Value::Null);
    let mut paged: Vec<&str> = ids(&first["messages"]);
    paged.extend(ids(&second["messages"]));
    let core: Vec<String> = common::messages(&f.service, &inbox.id)
        .await
        .into_iter()
        .map(|m| m.id.as_str().to_owned())
        .collect();
    assert_eq!(paged, core);

    // One message: headers, text and the attachment with its URI.
    let invoice = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE).await;
    let message = read_json(&reader, &format!("nail://messages/{}", invoice.id)).await;
    assert_eq!(message["id"], invoice.id.as_str());
    assert_eq!(message["thread_id"], json!(invoice.thread_id));
    let core_body = common::body(&f.service, &invoice.id).await;
    assert_eq!(message["text"], json!(core_body.text));
    let attachment = &message["attachments"][0];
    let attachment_uri = attachment["uri"].as_str().unwrap().to_owned();
    let raw_uri = message["raw_uri"].as_str().unwrap().to_owned();
    // Raw source and attachment bytes need their own grants.
    assert!(
        read_refused(&reader, &raw_uri)
            .await
            .contains("access denied")
    );
    assert!(
        read_refused(&reader, &attachment_uri)
            .await
            .contains("access denied")
    );

    // A thread: the core's messages, oldest first.
    let nightingale = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Inbox,
        common::NIGHTINGALE,
    )
    .await;
    let thread = read_json(
        &reader,
        &format!("nail://threads/{}", nightingale.thread_id.clone().unwrap()),
    )
    .await;
    let Response::Thread { messages, .. } = request(
        &f.service,
        Request::GetThread {
            thread_id: nightingale.thread_id.clone().unwrap(),
        },
    )
    .await
    else {
        panic!("no thread")
    };
    let core_ids: Vec<&str> = messages.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids(&thread["messages"]), core_ids);
    assert!(core_ids.len() > 1, "a thread of several messages");

    // The excluded folder, the other accounts, the rules (all accounts)
    // and the screen (context) are refused.
    for uri in [
        nail_mcp::uri::folder_messages(&newsletters.id),
        nail_mcp::uri::folders(&nail_api::AccountId::new(MULTI_HOME_ID)),
        "nail://rules".to_owned(),
        "nail://ui/context".to_owned(),
    ] {
        assert!(
            read_refused(&reader, &uri).await.contains("access denied"),
            "{uri}"
        );
    }
    let newsletter = the_newsletter(f).await;
    assert!(
        read_refused(&reader, &format!("nail://messages/{}", newsletter.id))
            .await
            .contains("access denied")
    );
    drop(reader.cancel().await);

    // With the raw-source, attachment, context grants on every account.
    let full = m
        .client(
            "Full",
            grant_all(&[
                McpScope::Read,
                McpScope::RawSource,
                McpScope::Attachments,
                McpScope::Context,
            ]),
        )
        .await;
    let (raw, mime) = read_blob(&full, &raw_uri).await;
    assert_eq!(mime, "message/rfc822");
    assert!(String::from_utf8_lossy(&raw).contains(INVOICE));
    let (bytes, mime) = read_blob(&full, &attachment_uri).await;
    assert_eq!(mime, attachment["mime"].as_str().unwrap());
    assert_eq!(bytes.len() as u64, attachment["size"].as_u64().unwrap());
    let rules = read_text(&full, "nail://rules").await;
    assert!(!rules.contains("rule \""), "no rules yet: {rules}");

    // What is on screen, as the UI reported it.
    request(
        &f.service,
        Request::ReportUiContext {
            context: UiContext {
                account_id: Some(invoice.account_id.clone()),
                folder_id: Some(inbox.id.clone()),
                message_id: Some(invoice.id.clone()),
                thread_id: invoice.thread_id.clone(),
                selected_message_ids: vec![invoice.id.clone(), nightingale.id.clone()],
                selected_text: Some("Total".into()),
                ..UiContext::default()
            },
        },
    )
    .await;
    let context = read_json(&full, "nail://ui/context").await;
    assert_eq!(context["message"]["id"], invoice.id.as_str());
    assert_eq!(context["message"]["selected_text"], "Total");
    assert_eq!(context["folder_id"], inbox.id.as_str());
    assert_eq!(
        context["selected_message_ids"],
        json!([invoice.id, nightingale.id])
    );
    let tool = call(&full, "get_ui_context", json!({})).await;
    assert_eq!(tool, context, "the tool answers what the resource shows");

    m.stop([full]).await;
}

#[tokio::test]
async fn read_tools_answer_like_the_core_and_hide_what_the_grant_leaves_out() {
    let m = McpFixture::start().await;
    let f = &m.f;
    let newsletters = newsletters(f).await;
    let all = m.client("All", grant_all(&[McpScope::Read])).await;
    let limited = work_grant(&newsletters, &[McpScope::Read]);
    let work = m.client("Work", limited).await;

    // `search_messages` pages through the core's hits. R14: only the work
    // Inbox is known to be synced here; the account's other folders (more
    // Nightingale mail) may still be indexed between two calls, so a
    // `total` is compared with pages read while the index stood still.
    let page = |offset: u64, limit: u64| {
        call(
            &all,
            "search_messages",
            json!({"query": "Nightingale", "offset": offset, "limit": limit}),
        )
    };
    let (hits, rest) = until_some("a search that stands still", || async {
        let hits = page(0, 2).await;
        let rest = page(2, 200).await;
        let again = page(0, 2).await;
        (hits["total"] == again["total"]).then_some((hits, rest))
    })
    .await;
    let total = hits["total"].as_u64().unwrap();
    assert!(total > 2, "{hits}");
    assert_eq!(hits["messages"].as_array().unwrap().len(), 2);
    assert_eq!(hits["next_offset"], 2);
    assert_eq!(
        hits["messages"].as_array().unwrap().len() + rest["messages"].as_array().unwrap().len(),
        usize::try_from(total).unwrap()
    );
    // An invalid query names the problem.
    let invalid = call(&all, "search_messages", json!({"query": "(from:"})).await;
    assert_eq!(invalid["error"], "invalid_query", "{invalid}");

    // A restricted grant never finds mail of other accounts or excluded
    // folders, whatever the query names.
    let newsletter = the_newsletter(f).await;
    let everywhere = call(&all, "search_messages", json!({"query": "Nature"})).await;
    assert!(
        ids(&everywhere["messages"]).contains(&newsletter.id.as_str()),
        "{everywhere}"
    );
    let hidden = call(&work, "search_messages", json!({"query": "Nature"})).await;
    assert!(
        !ids(&hidden["messages"]).contains(&newsletter.id.as_str()),
        "{hidden}"
    );
    assert_eq!(
        hidden["total"],
        Value::Null,
        "no total that hints at hidden mail"
    );
    let home = call(
        &work,
        "search_messages",
        json!({"query": "Garden party", "account_id": MULTI_HOME_ID}),
    )
    .await;
    assert_eq!(home["error"], "denied", "{home}");

    // `get_message` / `get_thread` / `list_folders` match the resources.
    let invoice = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE).await;
    let message = call(&work, "get_message", json!({"message_id": invoice.id})).await;
    assert_eq!(
        message,
        read_json(&work, &format!("nail://messages/{}", invoice.id)).await
    );
    assert!(!message["headers"]["from"].is_null(), "{message}");
    let thread = call(&work, "get_thread", json!({"thread_id": invoice.thread_id})).await;
    assert_eq!(ids(&thread["messages"]), [invoice.id.as_str()]);
    let folders = call(&work, "list_folders", json!({"account_id": MULTI_WORK_ID})).await;
    assert_eq!(
        folders,
        read_json(&work, &nail_mcp::uri::folders(&invoice.account_id)).await
    );
    // Refusals: excluded folder, other account, unknown message.
    let refused = call(&work, "get_message", json!({"message_id": newsletter.id})).await;
    assert_eq!(refused["error"], "denied", "{refused}");
    let refused = call(&work, "list_folders", json!({"account_id": MULTI_HOME_ID})).await;
    assert_eq!(refused["error"], "denied", "{refused}");
    let missing = call(
        &work,
        "get_message",
        json!({"message_id": "no-such-message"}),
    )
    .await;
    assert_eq!(missing["error"], "not_found", "{missing}");
    // Without the context grant, the screen stays hidden.
    let screen = call(&work, "get_ui_context", json!({})).await;
    assert_eq!(screen["error"], "denied", "{screen}");

    m.stop([work, all]).await;
}

/// The IMAP flags of the message whose subject contains `subject` in
/// `mailbox` of the work account's mock server.
fn server_flags(f: &Multi, mailbox: &str, subject: &str) -> Vec<String> {
    f.server_flags_of(MULTI_WORK_ID, mailbox, subject)
        .unwrap_or_else(|| panic!("no {subject:?} in {mailbox}"))
}

/// The message in the work folder with `role` whose subject contains
/// `subject`, once the core lists it there.
async fn arrived(f: &Multi, role: FolderRole, subject: &str) -> MessageSummary {
    until_some(&format!("{subject:?} in {role:?}"), || async {
        messages_in(&f.service, MULTI_WORK_ID, role)
            .await
            .into_iter()
            .find(|m| m.subject.contains(subject))
    })
    .await
}

/// The first message of the Nightingale thread and the work inbox it is
/// listed in.
async fn nightingale_in_inbox(f: &Multi) -> (MessageSummary, Folder) {
    let message = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Inbox,
        common::NIGHTINGALE,
    )
    .await;
    let inbox = folder(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
        .await
        .unwrap();
    (message, inbox)
}

/// Whether the work folder with `role` in the core lists `subject`.
async fn lists(f: &Multi, role: FolderRole, subject: &str) -> bool {
    subjects(&f.service, MULTI_WORK_ID, role)
        .await
        .iter()
        .any(|s| s.contains(subject))
}

/// An agent that may read and organize the work account's mail.
async fn organizer(m: &McpFixture) -> McpTestClient {
    m.client(
        "Organizer",
        grant(&[McpScope::Read, McpScope::Organize], &[MULTI_WORK_ID]),
    )
    .await
}

/// An agent that may also delete the work account's mail for good.
async fn cleaner(m: &McpFixture) -> McpTestClient {
    m.client(
        "Cleaner",
        grant(
            &[
                McpScope::Read,
                McpScope::Organize,
                McpScope::PermanentDelete,
            ],
            &[MULTI_WORK_ID],
        ),
    )
    .await
}

/// `agent` archives the welcome message by id; answers it once the core
/// and the server have it in Archive.
async fn archive_welcome(f: &Multi, agent: &McpTestClient) -> MessageSummary {
    let welcome = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Inbox,
        "Welcome to Nail",
    )
    .await;
    let done = call(
        agent,
        "update_messages",
        json!({"message_ids": [welcome.id], "archive": true}),
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    let archived = arrived(f, FolderRole::Archive, "Welcome to Nail").await;
    eventually("the server archived it", || async {
        f.server_subjects(MULTI_WORK_ID, "Archive")
            .iter()
            .any(|s| s == "Welcome to Nail")
    })
    .await;
    archived
}

/// The phishing message once the core and the server have it in Trash.
async fn trashed_hostile(f: &Multi) -> MessageSummary {
    let trashed = arrived(f, FolderRole::Trash, HOSTILE).await;
    eventually("the server trashed it", || async {
        f.server_subjects(MULTI_WORK_ID, "Trash")
            .iter()
            .any(|s| s.contains(HOSTILE))
    })
    .await;
    trashed
}

/// R11 (ADR 0269): system keywords on the server (`$NotJunk`, `NonJunk`,
/// `$Forwarded`) are stored but never reach an agent as tags, and an
/// agent's tag change never adds or removes one.
#[tokio::test]
async fn agents_never_read_or_write_system_keywords_as_tags() {
    let m = McpFixture::start().await;
    let f = &m.f;
    let agent = organizer(&m).await;
    let invoice = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE).await;
    f.control(
        "imap-flags",
        &json!({
            "subject": INVOICE,
            "flags": ["$Forwarded", "$NotJunk", "NonJunk", "billing"],
        }),
    );
    let raw = || {
        f.service
            .store()
            .get_message(&invoice.id)
            .unwrap()
            .summary
            .tags
    };
    eventually("the keywords are stored", || async {
        common::ok(
            &f.service,
            Request::SyncNow {
                account_id: Some(nail_api::AccountId::new(MULTI_WORK_ID)),
            },
        )
        .await;
        raw().iter().any(|t| t == "$NotJunk")
    })
    .await;
    // The core keeps them for its own readers (the junk verdict) …
    assert_eq!(raw(), ["$Forwarded", "$NotJunk", "NonJunk", "billing"]);
    // … but nothing reads them as tags: the UI's list, MCP's get_message
    // and search.
    let summary = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE).await;
    assert_eq!(summary.tags, ["billing"]);
    let read = call(&agent, "get_message", json!({"message_id": invoice.id})).await;
    assert_eq!(read["tags"], json!(["billing"]), "{read}");
    let found = call(&agent, "search_messages", json!({"query": "tag:billing"})).await;
    assert_eq!(found["messages"][0]["tags"], json!(["billing"]), "{found}");

    // Naming only system keywords changes nothing …
    let refused = call(
        &agent,
        "update_messages",
        json!({"message_ids": [invoice.id], "add_tags": ["$Junk"], "remove_tags": ["$NotJunk"]}),
    )
    .await;
    assert_eq!(refused["error"], "invalid_request", "{refused}");
    // … and beside a real tag they are left out.
    let done = call(
        &agent,
        "update_messages",
        json!({"message_ids": [invoice.id], "add_tags": ["paid", "$Junk"], "remove_tags": ["NonJunk"]}),
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    assert_eq!(
        raw(),
        ["$Forwarded", "$NotJunk", "NonJunk", "billing", "paid"]
    );
    let read = call(&agent, "get_message", json!({"message_id": invoice.id})).await;
    assert_eq!(read["tags"], json!(["billing", "paid"]), "{read}");
}

#[tokio::test]
async fn update_messages_changes_flags_and_tags_in_the_core_and_on_the_server() {
    let m = McpFixture::start().await;
    let f = &m.f;
    let newsletters = newsletters(f).await;
    let organizer = work_grant(&newsletters, &[McpScope::Read, McpScope::Organize]);
    let agent = m.client("Organizer", organizer).await;
    let invoice = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE).await;
    assert!(!invoice.flags.seen && !invoice.flags.flagged);

    let args = json!({
        "message_ids": [invoice.id],
        "read": true,
        "flagged": true,
        "add_tags": ["billing"],
        "idempotency_key": "flag-invoice",
    });
    let done = call(&agent, "update_messages", args.clone()).await;
    assert_eq!(done["status"], "done", "{done}");
    assert!(!done["op_ids"].as_array().unwrap().is_empty(), "{done}");
    // A read right after shows the change, under the same id.
    let read = call(&agent, "get_message", json!({"message_id": invoice.id})).await;
    assert_eq!(read["flags"]["seen"], true, "{read}");
    assert_eq!(read["flags"]["flagged"], true, "{read}");
    assert_eq!(read["tags"], json!(["billing"]), "{read}");
    let found = call(
        &agent,
        "search_messages",
        json!({"query": "tag:billing is:flagged"}),
    )
    .await;
    assert_eq!(ids(&found["messages"]), [invoice.id.as_str()], "{found}");
    let summary = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE).await;
    assert_eq!(summary.id, invoice.id);
    assert!(summary.flags.seen && summary.flags.flagged);
    assert_eq!(summary.tags, ["billing"]);
    eventually("the server has the flags", || async {
        let flags = server_flags(f, "INBOX", INVOICE);
        ["\\Seen", "\\Flagged", "billing"]
            .iter()
            .all(|w| flags.iter().any(|f| f == w))
    })
    .await;

    // The same key repeats the first answer and does not act again: the
    // user's unflag in between stays.
    common::ok(
        &f.service,
        Request::UpdateFlags {
            message_ids: vec![invoice.id.clone()],
            change: nail_api::FlagChange {
                flagged: Some(false),
                ..nail_api::FlagChange::default()
            },
        },
    )
    .await;
    let again = call(&agent, "update_messages", args).await;
    assert_eq!(again, done);
    let summary = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE).await;
    assert!(!summary.flags.flagged, "the repeat changed nothing");

    // Removing the tag and marking unread.
    let done = call(
        &agent,
        "update_messages",
        json!({"message_ids": [invoice.id], "read": false, "remove_tags": ["billing"]}),
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    let read = call(&agent, "get_message", json!({"message_id": invoice.id})).await;
    assert_eq!(read["flags"]["seen"], false, "{read}");
    assert_eq!(read["tags"], json!([]), "{read}");

    // A conversation as listed: read state and tags reach every message
    // of the thread, the user's replies in Sent too.
    let (nightingale, inbox) = nightingale_in_inbox(f).await;
    let done = call(
        &agent,
        "update_messages",
        json!({
            "conversations": [{"thread_id": nightingale.thread_id, "folder_id": inbox.id}],
            "read": true,
            "add_tags": ["project"],
        }),
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    let thread = call(
        &agent,
        "get_thread",
        json!({"thread_id": nightingale.thread_id}),
    )
    .await;
    let messages = thread["messages"].as_array().unwrap();
    assert!(messages.len() > 4, "inbox and Sent: {thread}");
    for message in messages {
        assert_eq!(message["flags"]["seen"], true, "{message}");
        assert_eq!(message["tags"], json!(["project"]), "{message}");
    }
    eventually("the server has the conversation's tags", || async {
        server_flags(f, "Sent", "Re: Project Nightingale")
            .iter()
            .any(|f| f == "project")
    })
    .await;

    // Refused: another account's message, an excluded folder's, a client
    // without the organize grant; nothing changes.
    let home = until_some("a home message", || async {
        messages_in(&f.service, MULTI_HOME_ID, FolderRole::Inbox)
            .await
            .into_iter()
            .next()
    })
    .await;
    let newsletter = the_newsletter(f).await;
    for id in [&home.id, &newsletter.id] {
        let refused = call(
            &agent,
            "update_messages",
            json!({"message_ids": [id], "flagged": true}),
        )
        .await;
        assert_eq!(refused["error"], "denied", "{refused}");
    }
    let reader = m
        .client("Reader", grant(&[McpScope::Read], &[MULTI_WORK_ID]))
        .await;
    let refused = call(
        &reader,
        "update_messages",
        json!({"message_ids": [invoice.id], "flagged": true}),
    )
    .await;
    assert_eq!(refused["error"], "denied", "{refused}");
    assert!(
        !find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE)
            .await
            .flags
            .flagged
    );
    let newsletter_now = the_newsletter(f).await;
    assert!(!newsletter_now.flags.flagged);

    m.stop([reader, agent]).await;
}

#[tokio::test]
async fn update_messages_moves_archives_and_snoozes_with_ids_that_work_afterwards() {
    let m = McpFixture::start().await;
    let f = &m.f;
    let newsletters = newsletters(f).await;
    let agent = organizer(&m).await;

    // Move to another folder of the account.
    let invoice = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE).await;
    let done = call(
        &agent,
        "update_messages",
        json!({"message_ids": [invoice.id], "move_to_folder_id": newsletters.id}),
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    assert!(
        !lists(f, FolderRole::Inbox, INVOICE).await,
        "gone from the inbox at once"
    );
    let moved = until_some("the invoice in Newsletters", || async {
        common::messages(&f.service, &newsletters.id)
            .await
            .into_iter()
            .find(|m| m.subject == INVOICE)
    })
    .await;
    // A moved message keeps its id: the id the agent had works right
    // after the move and once the server has it.
    assert_eq!(moved.id, invoice.id);
    let read = call(&agent, "get_message", json!({"message_id": invoice.id})).await;
    assert_eq!(read["folder_id"], newsletters.id.as_str(), "{read}");
    eventually("the server moved it", || async {
        let there = f.server_subjects(MULTI_WORK_ID, MULTI_HEADERS_ONLY_FOLDER);
        let inbox = f.server_subjects(MULTI_WORK_ID, "INBOX");
        there.iter().any(|s| s == INVOICE) && !inbox.iter().any(|s| s == INVOICE)
    })
    .await;
    let flagged = call(
        &agent,
        "update_messages",
        json!({"message_ids": [invoice.id], "flagged": true}),
    )
    .await;
    assert_eq!(flagged["status"], "done", "{flagged}");
    let read = call(&agent, "get_message", json!({"message_id": invoice.id})).await;
    assert_eq!(read["folder_id"], newsletters.id.as_str(), "{read}");
    assert_eq!(read["flags"]["flagged"], true, "{read}");
    eventually("the server flagged it there", || async {
        server_flags(f, MULTI_HEADERS_ONLY_FOLDER, INVOICE)
            .iter()
            .any(|f| f == "\\Flagged")
    })
    .await;

    // Archive.
    let archived = archive_welcome(f, &agent).await;
    let read = call(&agent, "get_message", json!({"message_id": archived.id})).await;
    assert_eq!(read["id"], archived.id.as_str(), "{read}");

    // Snooze: out of the inbox until the time.
    let photo = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Inbox,
        "Photo of the new lab bench",
    )
    .await;
    let until = (chrono::Utc::now() + chrono::Duration::days(2)).to_rfc3339();
    let done = call(
        &agent,
        "update_messages",
        json!({"message_ids": [photo.id], "snooze_until": until}),
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    assert!(!lists(f, FolderRole::Inbox, "Photo of the new lab bench").await);
    let nightingale = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Inbox,
        common::NIGHTINGALE,
    )
    .await;
    let past = call(
        &agent,
        "update_messages",
        json!({"message_ids": [nightingale.id], "snooze_until": "2020-01-01T00:00:00Z"}),
    )
    .await;
    assert_eq!(past["error"], "invalid_request", "{past}");

    // Refused: two destinations, another account's folder.
    let both = call(
        &agent,
        "update_messages",
        json!({"message_ids": [nightingale.id], "archive": true, "move_to_folder_id": newsletters.id}),
    )
    .await;
    assert_eq!(both["error"], "invalid_request", "{both}");
    let home_inbox = until_some("the home inbox", || async {
        folder(&f.service, MULTI_HOME_ID, FolderRole::Inbox).await
    })
    .await;
    let elsewhere = call(
        &agent,
        "update_messages",
        json!({"message_ids": [nightingale.id], "move_to_folder_id": home_inbox.id}),
    )
    .await;
    assert_eq!(elsewhere["error"], "denied", "{elsewhere}");
    assert!(lists(f, FolderRole::Inbox, common::NIGHTINGALE).await);

    m.stop([agent]).await;
}

#[tokio::test]
async fn delete_messages_waits_for_the_user_and_reaches_the_server() {
    let m = McpFixture::start().await;
    let f = &m.f;
    let agent = cleaner(&m).await;
    let delete = |args: Value, approve: bool| {
        confirmed_call(&f.service, &agent, "delete_messages", args, approve)
    };

    // Trash, denied by the user: nothing changes.
    let hostile = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, HOSTILE).await;
    let (denied, asked) = delete(json!({"message_ids": [hostile.id]}), false).await;
    assert_eq!(asked.kind, ActionKind::Trash);
    assert_eq!(denied["status"], "denied", "{denied}");
    assert_eq!(denied["confirmation_id"], asked.id.as_str());
    assert!(lists(f, FolderRole::Inbox, HOSTILE).await);

    // Trash, approved: in Trash in the core and on the server.
    let args = json!({"message_ids": [hostile.id], "idempotency_key": "trash-hostile"});
    let (done, asked) = delete(args.clone(), true).await;
    assert_eq!(done["status"], "done", "{done}");
    assert_eq!(done["confirmation_id"], asked.id.as_str());
    assert!(!lists(f, FolderRole::Inbox, HOSTILE).await);
    let trashed = trashed_hostile(f).await;
    // The same key answers the first result without asking again.
    let again = call(&agent, "delete_messages", args).await;
    assert_eq!(again, done);
    assert_nothing_pending(&f.service).await;

    // A conversation to Trash: the whole thread, the user's replies too.
    let (nightingale, inbox) = nightingale_in_inbox(f).await;
    let conversation =
        json!({"conversations": [{"thread_id": nightingale.thread_id, "folder_id": inbox.id}]});
    let (done, asked) = delete(conversation, true).await;
    assert_eq!(asked.kind, ActionKind::Trash);
    assert_eq!(done["status"], "done", "{done}");
    assert!(!lists(f, FolderRole::Inbox, common::NIGHTINGALE).await);
    assert!(!lists(f, FolderRole::Sent, common::NIGHTINGALE).await);
    eventually("the server trashed the thread", || async {
        let trash = f.server_subjects(MULTI_WORK_ID, "Trash");
        trash
            .iter()
            .filter(|s| s.contains(common::NIGHTINGALE))
            .count()
            > 4
    })
    .await;

    // Trashing what is in Trash needs `permanent`.
    let refused = call(
        &agent,
        "delete_messages",
        json!({"message_ids": [trashed.id]}),
    )
    .await;
    assert_eq!(refused["error"], "invalid_request", "{refused}");

    // Permanent delete needs its own grant …
    let organizer = m
        .client(
            "Organizer",
            grant(&[McpScope::Read, McpScope::Organize], &[MULTI_WORK_ID]),
        )
        .await;
    let refused = call(
        &organizer,
        "delete_messages",
        json!({"message_ids": [trashed.id], "permanent": true}),
    )
    .await;
    assert_eq!(refused["error"], "denied", "{refused}");
    assert_nothing_pending(&f.service).await;
    drop(organizer.cancel().await);

    // … and the user's approval; then it is gone everywhere.
    let (done, asked) = delete(
        json!({"message_ids": [trashed.id], "permanent": true}),
        true,
    )
    .await;
    assert_eq!(asked.kind, ActionKind::PermanentDelete);
    assert_eq!(done["status"], "done", "{done}");
    assert!(!lists(f, FolderRole::Trash, HOSTILE).await);
    eventually("the server deleted it", || async {
        !f.server_subjects(MULTI_WORK_ID, "Trash")
            .iter()
            .any(|s| s.contains(HOSTILE))
    })
    .await;
    let gone = call(&agent, "get_message", json!({"message_id": trashed.id})).await;
    assert_eq!(gone["error"], "not_found", "{gone}");

    m.stop([agent]).await;
}

/// The undo of client `name`'s newest write in the MCP activity log, as
/// the user sees it there.
async fn last_undo(f: &Multi, name: &str) -> ChangeUndo {
    let id = common::mcp::client_id(&f.service, name).await;
    let response = request(
        &f.service,
        Request::ListMcpAudit {
            client_id: Some(id),
            plugin_id: None,
            before: None,
            limit: 50,
        },
    )
    .await;
    let Response::McpAudit { entries } = response else {
        panic!("no activity log: {response:?}")
    };
    entries
        .into_iter()
        .find_map(|e| e.undo)
        .unwrap_or_else(|| panic!("no write of {name} with an undo"))
}

/// The mail batch an undoable activity entry names.
fn undoable_batch(undo: &ChangeUndo) -> MailBatchId {
    match undo {
        ChangeUndo::Undoable {
            handle: UndoHandle::Mail { batch_id },
            ..
        } => batch_id.clone(),
        other => panic!("not an undoable mail batch: {other:?}"),
    }
}

/// The user undoes client `name`'s newest write from the activity log
/// (the UI's `UndoMailAction`); answers the batch.
async fn user_undoes(f: &Multi, name: &str) -> MailBatchId {
    let batch = undoable_batch(&last_undo(f, name).await);
    common::ok(
        &f.service,
        Request::UndoMailAction {
            batch_id: batch.clone(),
        },
    )
    .await;
    assert_eq!(
        last_undo(f, name).await,
        ChangeUndo::Done {
            handle: UndoHandle::Mail {
                batch_id: batch.clone()
            }
        }
    );
    batch
}

/// The next mail window notice of an agent's mail change.
async fn agent_notice(events: &mut broadcast::Receiver<Event>) -> AgentMailChange {
    let wait = async {
        loop {
            match events.recv().await {
                Ok(Event::AgentChangedMail { change }) => return *change,
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => panic!("the service stopped"),
            }
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(30), wait)
        .await
        .expect("an agent mail notice")
}

/// The sorted ids of the work messages whose subject contains
/// `subject`, in `role`'s folder.
async fn ids_in(f: &Multi, role: FolderRole, subject: &str) -> Vec<String> {
    let mut ids: Vec<String> = messages_in(&f.service, MULTI_WORK_ID, role)
        .await
        .into_iter()
        .filter(|m| m.subject.contains(subject))
        .map(|m| m.id.as_str().to_owned())
        .collect();
    ids.sort();
    ids
}

#[tokio::test]
async fn the_user_undoes_an_agents_flags_archive_and_moves() {
    let m = McpFixture::start().await;
    let f = &m.f;
    let newsletters = newsletters(f).await;
    let agent = organizer(&m).await;
    let mut events = f.service.subscribe();

    // Read and flagged by id: one batch, named after its last change; the
    // result keeps its shape (no undo for the agent).
    let invoice = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE).await;
    let done = call(
        &agent,
        "update_messages",
        json!({"message_ids": [invoice.id], "read": true, "flagged": true}),
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    assert!(
        done.get("undo").is_none() && done.get("batch_id").is_none(),
        "{done}"
    );
    let notice = agent_notice(&mut events).await;
    assert_eq!(notice.actor_name, "Organizer");
    assert_eq!(notice.kind, MailActionKind::Flag);
    assert_eq!((notice.messages, notice.conversations), (1, 0));
    assert_eq!(
        notice.summary,
        nail_api::undo::agent_mail_summary("Organizer", MailActionKind::Flag, 1)
    );
    assert_eq!(
        undoable_batch(&last_undo(f, "Organizer").await),
        notice.batch_id,
        "the activity log and the notice name the same batch"
    );
    eventually("the server has the flags", || async {
        let flags = server_flags(f, "INBOX", INVOICE);
        flags.iter().any(|f| f == "\\Flagged") && flags.iter().any(|f| f == "\\Seen")
    })
    .await;
    user_undoes(f, "Organizer").await;
    let restored = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE).await;
    assert!(!restored.flags.seen && !restored.flags.flagged);
    eventually("the server lost the flags again", || async {
        let flags = server_flags(f, "INBOX", INVOICE);
        !flags.iter().any(|f| f == "\\Flagged" || f == "\\Seen")
    })
    .await;

    // Archive by id: another agent cannot undo it, the user can.
    archive_welcome(f, &agent).await;
    assert_eq!(
        agent_notice(&mut events).await.kind,
        MailActionKind::Archive
    );
    let batch = undoable_batch(&last_undo(f, "Organizer").await);
    let other = ActionAttribution::new(ActionActor::mcp_client("someone-else"), "Other");
    let refused = McpCore(f.service.clone())
        .handle_write(
            &other,
            None,
            Request::UndoMailAction {
                batch_id: batch.clone(),
            },
        )
        .await;
    assert!(
        matches!(
            &refused,
            Response::Error {
                code: ErrorCode::NotFound,
                ..
            }
        ),
        "{refused:?}"
    );
    assert!(lists(f, FolderRole::Archive, "Welcome to Nail").await);
    assert_eq!(user_undoes(f, "Organizer").await, batch);
    assert!(lists(f, FolderRole::Inbox, "Welcome to Nail").await);
    eventually("the server has it in the inbox again", || async {
        f.server_subjects(MULTI_WORK_ID, "INBOX")
            .iter()
            .any(|s| s == "Welcome to Nail")
            && !f
                .server_subjects(MULTI_WORK_ID, "Archive")
                .iter()
                .any(|s| s == "Welcome to Nail")
    })
    .await;

    // A conversation moved and tagged: one batch for both.
    let (nightingale, inbox) = nightingale_in_inbox(f).await;
    let before = ids_in(f, FolderRole::Inbox, common::NIGHTINGALE).await;
    let done = call(
        &agent,
        "update_messages",
        json!({
            "conversations": [{"thread_id": nightingale.thread_id, "folder_id": inbox.id}],
            "add_tags": ["project"],
            "move_to_folder_id": newsletters.id,
        }),
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    let notice = agent_notice(&mut events).await;
    assert_eq!(
        (notice.kind, notice.conversations),
        (MailActionKind::Move, 1)
    );
    assert!(!lists(f, FolderRole::Inbox, common::NIGHTINGALE).await);
    eventually("the server moved the conversation", || async {
        !f.server_subjects(MULTI_WORK_ID, "INBOX")
            .iter()
            .any(|s| s.contains(common::NIGHTINGALE))
    })
    .await;
    user_undoes(f, "Organizer").await;
    assert_eq!(
        ids_in(f, FolderRole::Inbox, common::NIGHTINGALE).await,
        before
    );
    for m in messages_in(&f.service, MULTI_WORK_ID, FolderRole::Inbox).await {
        assert!(!m.tags.iter().any(|t| t == "project"), "{m:?}");
    }
    eventually(
        "the server has the conversation in the inbox again",
        || async {
            f.server_subjects(MULTI_WORK_ID, "INBOX")
                .iter()
                .filter(|s| s.contains(common::NIGHTINGALE))
                .count()
                == before.len()
        },
    )
    .await;

    // Once the hour has passed, the undo is refused and nothing changes.
    let photo = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Inbox,
        "Photo of the new lab bench",
    )
    .await;
    let done = call(
        &agent,
        "update_messages",
        json!({"message_ids": [photo.id], "flagged": true}),
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    let batch = undoable_batch(&last_undo(f, "Organizer").await);
    let late = MAIL_UNDO_SECS + 1;
    f.control("clock-advance", &json!({ "seconds": late }));
    f.service.clock_moved();
    let expired = request(&f.service, Request::UndoMailAction { batch_id: batch }).await;
    let Response::Error {
        code, localized, ..
    } = &expired
    else {
        panic!("{expired:?}")
    };
    assert_eq!(*code, ErrorCode::NotFound);
    assert_eq!(
        localized.as_ref().map(|l| l.id.clone()),
        Some(MailActionIssue::UndoExpired.message_id())
    );
    assert!(
        find(
            &f.service,
            MULTI_WORK_ID,
            FolderRole::Inbox,
            "Photo of the new lab bench"
        )
        .await
        .flags
        .flagged
    );

    m.stop([agent]).await;
}

#[tokio::test]
async fn the_user_undoes_an_agents_trash_but_not_a_permanent_delete() {
    let m = McpFixture::start().await;
    let f = &m.f;
    let agent = cleaner(&m).await;
    // Trash always asks; the user approves each.
    let trash = |args: Value| confirmed_call(&f.service, &agent, "delete_messages", args, true);

    // By id: in Trash, then back in the inbox, in the core and on the server.
    let hostile = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, HOSTILE).await;
    let (done, _) = trash(json!({"message_ids": [hostile.id]})).await;
    assert_eq!(done["status"], "done", "{done}");
    trashed_hostile(f).await;
    user_undoes(f, "Cleaner").await;
    let back = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, HOSTILE).await;
    assert_eq!(back.id, hostile.id, "the message keeps its id");
    eventually("the server has it in the inbox again", || async {
        f.server_subjects(MULTI_WORK_ID, "INBOX")
            .iter()
            .any(|s| s.contains(HOSTILE))
            && !f
                .server_subjects(MULTI_WORK_ID, "Trash")
                .iter()
                .any(|s| s.contains(HOSTILE))
    })
    .await;

    // A conversation: the whole thread, the user's replies from Sent too,
    // comes back where it was.
    let (nightingale, inbox) = nightingale_in_inbox(f).await;
    let (in_inbox, in_sent) = (
        ids_in(f, FolderRole::Inbox, common::NIGHTINGALE).await,
        ids_in(f, FolderRole::Sent, common::NIGHTINGALE).await,
    );
    assert_ne!(in_sent.len(), 0);
    let (done, _) = trash(
        json!({"conversations": [{"thread_id": nightingale.thread_id, "folder_id": inbox.id}]}),
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    assert!(!lists(f, FolderRole::Sent, common::NIGHTINGALE).await);
    user_undoes(f, "Cleaner").await;
    assert_eq!(
        ids_in(f, FolderRole::Inbox, common::NIGHTINGALE).await,
        in_inbox
    );
    assert_eq!(
        ids_in(f, FolderRole::Sent, common::NIGHTINGALE).await,
        in_sent
    );
    eventually("the server has the thread back", || async {
        !f.server_subjects(MULTI_WORK_ID, "Trash")
            .iter()
            .any(|s| s.contains(common::NIGHTINGALE))
    })
    .await;

    // A permanent delete has no undo: the activity log says why.
    let (done, _) = trash(json!({"message_ids": [hostile.id]})).await;
    assert_eq!(done["status"], "done", "{done}");
    let trashed = arrived(f, FolderRole::Trash, HOSTILE).await;
    let (done, _) = confirmed_call(
        &f.service,
        &agent,
        "delete_messages",
        json!({"message_ids": [trashed.id], "permanent": true}),
        true,
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    assert_eq!(
        last_undo(f, "Cleaner").await,
        ChangeUndo::NotUndoable {
            reason: NotUndoableReason::DeletePermanently
        }
    );

    m.stop([agent]).await;
}

/// `text` in base64.
fn base64(text: &str) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(text)
}

/// The draft as the composer opens it.
async fn composer_draft(f: &Multi, id: &str) -> nail_api::Draft {
    match request(
        &f.service,
        Request::GetDraft {
            draft_id: id.into(),
        },
    )
    .await
    {
        Response::Draft { draft } => *draft,
        other => panic!("no draft {id}: {other:?}"),
    }
}

/// The file names of a draft read (`get_message` with a draft id).
fn attachment_names(read: &Value) -> Vec<&str> {
    read["attachments"]
        .as_array()
        .unwrap_or_else(|| panic!("attachments: {read}"))
        .iter()
        .map(|a| a["filename"].as_str().unwrap())
        .collect()
}

/// A done write's `draft_id`.
fn draft_id(done: &Value) -> String {
    assert_eq!(done["status"], "done", "{done}");
    done["draft_id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn create_draft_writes_new_drafts_replies_forwards_and_attachments() {
    let m = McpFixture::start().await;
    let f = &m.f;
    let agent = m
        .client(
            "Writer",
            grant(
                &[McpScope::Read, McpScope::Draft, McpScope::Attachments],
                &[MULTI_WORK_ID],
            ),
        )
        .await;
    let invoice = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE).await;

    // A new draft with an attachment from data.
    let args = json!({
        "to": ["Bob <bob@example.org>"],
        "subject": "Lab plan",
        "body": "**Hello** Bob",
        "format": "markdown",
        "attachments": [{"filename": "notes.txt", "data_base64": base64("first notes")}],
        "idempotency_key": "new-lab-plan",
    });
    let done = call(&agent, "create_draft", args.clone()).await;
    let new_id = draft_id(&done);
    assert_eq!(done["created"], json!([new_id]));
    let read = call(&agent, "get_message", json!({"message_id": new_id})).await;
    assert_eq!(read["to"], json!(["Bob <bob@example.org>"]), "{read}");
    assert_eq!(read["subject"], "Lab plan");
    assert_eq!(read["format"], "markdown");
    assert!(
        read["body"].as_str().unwrap().starts_with("**Hello** Bob"),
        "{read}"
    );
    assert_eq!(attachment_names(&read), ["notes.txt"]);
    assert_eq!(read["identity_id"], MULTI_WORK_EMAIL);
    let draft = composer_draft(f, &new_id).await;
    assert_eq!(draft.subject, "Lab plan");
    assert_eq!(draft.attachments[0].size, "first notes".len() as u64);
    // The same key answers the first draft and writes no second one; the
    // key with another request is refused.
    let again = call(&agent, "create_draft", args.clone()).await;
    assert_eq!(again, done);
    let mut other = args;
    other["subject"] = json!("Another plan");
    let refused = call(&agent, "create_draft", other).await;
    assert_eq!(refused["error"], "conflict", "{refused}");
    eventually("the server copy in Drafts", || async {
        f.server_subjects(MULTI_WORK_ID, "Drafts")
            .iter()
            .any(|s| s == "Lab plan")
    })
    .await;
    assert_eq!(
        f.server_subjects(MULTI_WORK_ID, "Drafts")
            .iter()
            .filter(|s| *s == "Lab plan")
            .count(),
        1
    );

    // A reply quotes the original and answers its sender.
    let reply = call(
        &agent,
        "create_draft",
        json!({"reply_to_message_id": invoice.id, "body": "Paid.", "format": "text"}),
    )
    .await;
    let reply = call(
        &agent,
        "get_message",
        json!({"message_id": draft_id(&reply)}),
    )
    .await;
    assert_eq!(reply["subject"], format!("Re: {INVOICE}"), "{reply}");
    let sender = invoice.from.as_ref().unwrap().email.clone();
    assert!(
        reply["to"][0].as_str().unwrap().contains(&sender),
        "{reply}"
    );
    let body = reply["body"].as_str().unwrap();
    assert!(
        body.starts_with("Paid.") && body.len() > "Paid.".len(),
        "{body:?}"
    );
    assert_eq!(reply["context"]["mode"], "reply", "{reply}");

    // Reply all keeps the other recipients, never the user.
    let discussed = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Inbox,
        "Re: Project Nightingale",
    )
    .await;
    let one = call(
        &agent,
        "create_draft",
        json!({"reply_to_message_id": discussed.id, "body": "Me too."}),
    )
    .await;
    let all = call(
        &agent,
        "create_draft",
        json!({"reply_to_message_id": discussed.id, "reply_all": true, "body": "All of us."}),
    )
    .await;
    let one = call(&agent, "get_message", json!({"message_id": draft_id(&one)})).await;
    let all = call(&agent, "get_message", json!({"message_id": draft_id(&all)})).await;
    let recipients = |read: &Value| -> Vec<String> {
        ["to", "cc"]
            .iter()
            .flat_map(|k| read[k].as_array().unwrap().clone())
            .map(|a| a.as_str().unwrap().to_owned())
            .collect()
    };
    assert!(recipients(&all).len() > recipients(&one).len(), "{all}");
    assert!(
        !recipients(&all)
            .iter()
            .any(|r| r.contains(MULTI_WORK_EMAIL)),
        "{all}"
    );

    // A forward carries the original's attachments.
    let forward = call(
        &agent,
        "create_draft",
        json!({"forward_message_id": invoice.id, "to": ["carol@example.net"], "body": "FYI"}),
    )
    .await;
    let forward = call(
        &agent,
        "get_message",
        json!({"message_id": draft_id(&forward)}),
    )
    .await;
    assert_eq!(forward["subject"], format!("Fwd: {INVOICE}"), "{forward}");
    let original = call(&agent, "get_message", json!({"message_id": invoice.id})).await;
    assert_eq!(
        attachment_names(&forward),
        attachment_names(&original),
        "{forward}"
    );

    // An attachment copied from a message.
    let copied = call(
        &agent,
        "create_draft",
        json!({
            "to": ["carol@example.net"],
            "subject": "The invoice",
            "attachments": [{"filename": "invoice.pdf", "from_message_id": invoice.id, "from_attachment_index": 0}],
        }),
    )
    .await;
    let copied = composer_draft(f, &draft_id(&copied)).await;
    assert_eq!(copied.attachments[0].filename, "invoice.pdf");
    assert_eq!(
        copied.attachments[0].size,
        original["attachments"][0]["size"].as_u64().unwrap()
    );

    // Refused: attachment bytes or a forward with attachments without the
    // attachments grant, another account's message or identity.
    let plain = m
        .client(
            "Plain",
            grant(&[McpScope::Read, McpScope::Draft], &[MULTI_WORK_ID]),
        )
        .await;
    let home = until_some("a home message", || async {
        messages_in(&f.service, MULTI_HOME_ID, FolderRole::Inbox)
            .await
            .into_iter()
            .next()
    })
    .await;
    for args in [
        json!({"attachments": [{"filename": "x.pdf", "from_message_id": invoice.id, "from_attachment_index": 0}]}),
        json!({"forward_message_id": invoice.id}),
        json!({"reply_to_message_id": home.id}),
        json!({"identity_id": MULTI_HOME_EMAIL, "to": ["bob@example.org"]}),
    ] {
        let refused = call(&plain, "create_draft", args.clone()).await;
        assert_eq!(refused["error"], "denied", "{args}: {refused}");
    }

    m.stop([plain, agent]).await;
}

#[tokio::test]
async fn update_draft_changes_what_the_composer_and_the_server_copy_show() {
    let m = McpFixture::start().await;
    let f = &m.f;
    let agent = m
        .client(
            "Writer",
            grant(&[McpScope::Read, McpScope::Draft], &[MULTI_WORK_ID]),
        )
        .await;
    let created = call(
        &agent,
        "create_draft",
        json!({
            "to": ["bob@example.org"],
            "subject": "Draft one",
            "body": "Text",
            "format": "text",
            "attachments": [
                {"filename": "a.txt", "data_base64": base64("a")},
                {"filename": "b.txt", "data_base64": base64("b")},
            ],
        }),
    )
    .await;
    let id = draft_id(&created);
    let copy = arrived(f, FolderRole::Drafts, "Draft one").await;

    // Changed through the message id of its server copy: the answer names
    // the draft, and a read of the draft right after shows every change.
    let args = json!({
        "draft_id": copy.id,
        "to": ["Carol <carol@example.net>"],
        "cc": ["dave@example.com"],
        "subject": "Draft two",
        "add_attachments": [{"filename": "c.txt", "data_base64": base64("c")}],
        "remove_attachments": [0],
        "idempotency_key": "draft-two",
    });
    let updated = call(&agent, "update_draft", args.clone()).await;
    assert_eq!(draft_id(&updated), id);
    let read = call(&agent, "get_message", json!({"message_id": id})).await;
    assert_eq!(read["to"], json!(["Carol <carol@example.net>"]), "{read}");
    assert_eq!(read["cc"], json!(["dave@example.com"]), "{read}");
    assert_eq!(read["subject"], "Draft two");
    assert_eq!(attachment_names(&read), ["b.txt", "c.txt"]);
    let draft = composer_draft(f, &id).await;
    assert_eq!(draft.subject, "Draft two");
    assert_eq!(draft.attachments.len(), 2);
    // The server copy follows, once, and points back to the draft.
    eventually("the server copy updated", || async {
        let drafts = f.server_subjects(MULTI_WORK_ID, "Drafts");
        drafts == ["Draft two"]
    })
    .await;
    let copy = arrived(f, FolderRole::Drafts, "Draft two").await;
    let read_copy = call(&agent, "get_message", json!({"message_id": copy.id})).await;
    assert_eq!(read_copy["draft_id"], id.as_str(), "{read_copy}");

    // The same key repeats the answer without a second change.
    let again = call(&agent, "update_draft", args).await;
    assert_eq!(again, updated);
    assert_eq!(composer_draft(f, &id).await.attachments.len(), 2);

    // A new body replaces the text; a format change needs the body.
    let body = call(
        &agent,
        "update_draft",
        json!({"draft_id": id, "body": "<p>New</p>", "format": "html"}),
    )
    .await;
    draft_id(&body);
    let read = call(&agent, "get_message", json!({"message_id": id})).await;
    assert_eq!(read["format"], "html");
    assert_eq!(read["body"], "<p>New</p>");
    let refused = call(
        &agent,
        "update_draft",
        json!({"draft_id": id, "format": "text"}),
    )
    .await;
    assert_eq!(refused["error"], "invalid_request", "{refused}");
    let nothing = call(&agent, "update_draft", json!({"draft_id": id})).await;
    assert_eq!(nothing["error"], "invalid_request", "{nothing}");

    // Another client without the work account cannot touch it.
    let other = m
        .client(
            "Other",
            grant(&[McpScope::Read, McpScope::Draft], &[MULTI_HOME_ID]),
        )
        .await;
    let refused = call(
        &other,
        "update_draft",
        json!({"draft_id": id, "subject": "Taken"}),
    )
    .await;
    assert_eq!(refused["error"], "denied", "{refused}");
    let refused = call(&other, "get_message", json!({"message_id": id})).await;
    assert_eq!(refused["error"], "denied", "{refused}");

    m.stop([other, agent]).await;
}

/// How often the mock SMTP server received a message with `subject`.
fn sent_count(f: &Multi, subject: &str) -> usize {
    f.smtp_subjects().iter().filter(|s| *s == subject).count()
}

#[tokio::test]
async fn send_message_sends_allowed_and_confirmed_drafts_and_can_be_undone() {
    let m = McpFixture::start().await;
    let f = &m.f;
    let scopes = [McpScope::Read, McpScope::Draft, McpScope::Send];
    let sender = m.client("Sender", grant(&scopes, &[MULTI_WORK_ID])).await;
    allow(&f.service, "Sender", ActionKind::Send).await;

    // Allowed: sent without asking, after the undo-send delay; the user
    // can still stop it in Nail.
    let created = call(
        &sender,
        "create_draft",
        json!({"to": ["bob@example.org"], "subject": "Allowed send", "body": "Hi"}),
    )
    .await;
    let id = draft_id(&created);
    let sent = call(&sender, "send_message", json!({"draft_id": id})).await;
    assert_eq!(sent["status"], "done", "{sent}");
    assert_eq!(sent["confirmation_id"], Value::Null, "{sent}");
    assert_nothing_pending(&f.service).await;
    let outbox_id = sent["created"][0].as_str().unwrap().to_owned();
    let Response::SendCancelled { draft_id: restored } = common::ok(
        &f.service,
        Request::CancelSend {
            outbox_id: outbox_id.as_str().into(),
        },
    )
    .await
    else {
        panic!("not cancelled")
    };
    // The draft the agent knows is the draft that came back.
    assert_eq!(restored.as_str(), id);
    let read = call(&sender, "get_message", json!({"message_id": id})).await;
    assert_eq!(read["subject"], "Allowed send", "{read}");

    let sent = call(&sender, "send_message", json!({"draft_id": id})).await;
    assert_eq!(sent["status"], "done", "{sent}");
    eventually("the allowed message sent", || async {
        sent_count(f, "Allowed send") == 1
    })
    .await;
    let gone = call(&sender, "get_message", json!({"message_id": id})).await;
    assert_eq!(gone["error"], "not_found", "a sent draft is gone: {gone}");
    let resend = call(&sender, "send_message", json!({"draft_id": id})).await;
    assert_eq!(resend["error"], "not_found", "{resend}");

    // Asking (the default): runs once the user approves; the same key
    // repeats the answer without sending twice.
    let cautious = m.client("Asker", grant(&scopes, &[MULTI_WORK_ID])).await;
    let created = call(
        &cautious,
        "create_draft",
        json!({"to": ["carol@example.net"], "subject": "Confirmed send", "body": "Hi"}),
    )
    .await;
    let id = draft_id(&created);
    let args = json!({"draft_id": id, "idempotency_key": "send-confirmed"});
    let (sent, asked) =
        confirmed_call(&f.service, &cautious, "send_message", args.clone(), true).await;
    assert_eq!(asked.kind, ActionKind::Send);
    assert_eq!(sent["status"], "done", "{sent}");
    assert_eq!(sent["confirmation_id"], asked.id.as_str());
    let again = call(&cautious, "send_message", args).await;
    assert_eq!(again, sent);
    eventually("the confirmed message sent", || async {
        sent_count(f, "Confirmed send") == 1
    })
    .await;
    eventually("both in Sent", || async {
        lists(f, FolderRole::Sent, "Allowed send").await
            && lists(f, FolderRole::Sent, "Confirmed send").await
    })
    .await;
    assert_eq!(sent_count(f, "Confirmed send"), 1);

    // Refused: no recipients, no send grant.
    let empty = call(&cautious, "create_draft", json!({"subject": "Nobody"})).await;
    let refused = call(
        &cautious,
        "send_message",
        json!({"draft_id": draft_id(&empty)}),
    )
    .await;
    assert_eq!(refused["error"], "invalid_request", "{refused}");
    let writer = m
        .client(
            "Writer",
            grant(&[McpScope::Read, McpScope::Draft], &[MULTI_WORK_ID]),
        )
        .await;
    let refused = call(
        &writer,
        "send_message",
        json!({"draft_id": draft_id(&empty)}),
    )
    .await;
    assert_eq!(refused["error"], "denied", "{refused}");
    assert_nothing_pending(&f.service).await;

    m.stop([writer, cautious, sender]).await;
}

#[tokio::test]
async fn edit_open_draft_reaches_the_composer_showing_the_draft() {
    let m = McpFixture::start().await;
    let f = &m.f;
    let agent = m
        .client(
            "Editor",
            grant(
                &[McpScope::Read, McpScope::Draft, McpScope::Context],
                &[MULTI_WORK_ID],
            ),
        )
        .await;
    let created = call(
        &agent,
        "create_draft",
        json!({"to": ["bob@example.org"], "subject": "Open one", "body": "Start"}),
    )
    .await;
    let id = draft_id(&created);

    // Nothing open yet.
    let refused = call(
        &agent,
        "edit_open_draft",
        json!({"op": "insert", "text": "x"}),
    )
    .await;
    assert_eq!(refused["error"], "not_found", "{refused}");

    request(
        &f.service,
        Request::ReportUiContext {
            context: UiContext {
                draft_id: Some(id.as_str().into()),
                draft_cursor: Some(5),
                ..UiContext::default()
            },
        },
    )
    .await;
    let screen = call(&agent, "get_ui_context", json!({})).await;
    assert_eq!(screen["draft"]["draft"]["id"], id.as_str(), "{screen}");
    assert_eq!(screen["draft"]["cursor"], 5, "{screen}");

    let mut events = f.service.subscribe();
    let done = call(
        &agent,
        "edit_open_draft",
        json!({"op": "insert", "text": " and more", "format": "text", "draft_id": id}),
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    let (edited, text) = common::next_matching(&mut events, "the composer edit", |e| match e {
        Event::ComposerEditRequested { draft_id, edit, .. } => Some((draft_id, edit.text)),
        _ => None,
    })
    .await;
    assert_eq!(edited.as_str(), id);
    assert_eq!(text, " and more");

    // Only the open draft; the context and draft grants are both needed.
    let refused = call(
        &agent,
        "edit_open_draft",
        json!({"op": "replace-all", "text": "x", "draft_id": "draft-999"}),
    )
    .await;
    assert_eq!(refused["error"], "conflict", "{refused}");
    let writer = m
        .client(
            "Writer",
            grant(&[McpScope::Read, McpScope::Draft], &[MULTI_WORK_ID]),
        )
        .await;
    let refused = call(
        &writer,
        "edit_open_draft",
        json!({"op": "insert", "text": "x"}),
    )
    .await;
    assert_eq!(refused["error"], "denied", "{refused}");

    m.stop([writer, agent]).await;
}

#[tokio::test]
async fn rules_are_tested_created_run_and_undone_through_mcp() {
    let m = McpFixture::start().await;
    let f = &m.f;
    let agent = m
        .client(
            "Rules",
            grant_all(&[McpScope::Read, McpScope::Rules, McpScope::Organize]),
        )
        .await;
    let invoice = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE).await;
    let inbox = folder(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
        .await
        .unwrap();
    let text = r#"rule "Invoices" trigger="manual" {
    when {
        subject contains="invoice"
    }
    then {
        tag "billing"
    }
}"#;

    // A dry run names the matching messages and changes nothing.
    let tested = call(
        &agent,
        "test_rule",
        json!({"text": text, "folder_id": inbox.id}),
    )
    .await;
    let matched: Vec<&str> = tested["matches"]
        .as_array()
        .unwrap_or_else(|| panic!("{tested}"))
        .iter()
        .map(|m| m["message"]["id"].as_str().unwrap())
        .collect();
    assert_eq!(matched, [invoice.id.as_str()], "{tested}");
    let untouched = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE).await;
    assert_eq!(untouched.tags.len(), 0, "{untouched:?}");

    // Creating asks by default; once approved the rule is saved.
    let (created, asked) = confirmed_call(
        &f.service,
        &agent,
        "create_rule",
        json!({"text": text}),
        true,
    )
    .await;
    assert_eq!(asked.kind, ActionKind::Rule);
    assert_eq!(created["status"], "done", "{created}");
    let rule_id = created["created"][0].as_str().unwrap().to_owned();
    let Response::Rules { rules } = request(&f.service, Request::ListRules).await else {
        panic!("no rules")
    };
    assert!(
        rules
            .iter()
            .any(|r| r.id.as_str() == rule_id && r.name == "Invoices")
    );
    assert!(read_text(&agent, "nail://rules").await.contains("Invoices"));

    // Running it tags the invoice; the run is undone in Nail.
    let args =
        json!({"rules": [rule_id], "folder_id": inbox.id, "idempotency_key": "run-invoices"});
    let ran = call(&agent, "run_rules", args.clone()).await;
    assert_eq!(ran["status"], "done", "{ran}");
    let run_id = ran["created"][0].as_str().unwrap().to_owned();
    eventually("the invoice tagged", || async {
        find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE)
            .await
            .tags
            == ["billing"]
    })
    .await;
    let read = call(&agent, "get_message", json!({"message_id": invoice.id})).await;
    assert_eq!(read["tags"], json!(["billing"]), "{read}");
    let again = call(&agent, "run_rules", args).await;
    assert_eq!(again, ran);
    common::ok(
        &f.service,
        Request::UndoRuleRun {
            run_id: run_id.as_str().into(),
        },
    )
    .await;
    eventually("the tag undone", || async {
        find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE)
            .await
            .tags
            .is_empty()
    })
    .await;

    // Rules see every account: a client of one account may not touch them.
    let narrow = m
        .client(
            "Narrow",
            grant(
                &[McpScope::Read, McpScope::Rules, McpScope::Organize],
                &[MULTI_WORK_ID],
            ),
        )
        .await;
    for (tool, args) in [
        ("test_rule", json!({"text": text})),
        ("create_rule", json!({"text": text})),
        (
            "run_rules",
            json!({"rules": [rule_id], "folder_id": inbox.id}),
        ),
    ] {
        let refused = call(&narrow, tool, args).await;
        assert_eq!(refused["error"], "denied", "{tool}: {refused}");
    }
    assert!(
        read_refused(&narrow, "nail://rules")
            .await
            .contains("access denied")
    );

    m.stop([narrow, agent]).await;
}

#[tokio::test]
async fn mail_prompts_carry_the_cores_data_within_the_grant() {
    let m = McpFixture::start().await;
    let f = &m.f;
    let agent = m
        .client("Prompts", grant(&[McpScope::Read], &[MULTI_WORK_ID]))
        .await;
    let names: Vec<String> = agent
        .list_all_prompts()
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.name)
        .collect();
    for name in [
        "summarize_thread",
        "triage_folder",
        "draft_reply",
        "prepare_meeting",
    ] {
        assert!(names.iter().any(|n| n == name), "{name}: {names:?}");
    }
    // The data of a prompt: the embedded resource's JSON.
    let data = |result: &rmcp::model::GetPromptResult| -> Value {
        let last = result.messages.last().unwrap();
        let rmcp::model::ContentBlock::Resource(embedded) = &last.content else {
            panic!("embedded resource expected: {last:?}")
        };
        let rmcp::model::ResourceContents::TextResourceContents { text, .. } = &embedded.resource
        else {
            panic!("text expected")
        };
        serde_json::from_str::<Value>(text).unwrap()["data"].clone()
    };

    let nightingale = find(
        &f.service,
        MULTI_WORK_ID,
        FolderRole::Inbox,
        common::NIGHTINGALE,
    )
    .await;
    let thread_id = nightingale.thread_id.clone().unwrap();
    let summary = get_prompt(&agent, "summarize_thread", json!({"thread_id": thread_id}))
        .await
        .unwrap();
    let thread = data(&summary);
    assert!(
        ids(&thread["messages"]).contains(&nightingale.id.as_str()),
        "{thread}"
    );

    let inbox = folder(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
        .await
        .unwrap();
    let triage = get_prompt(
        &agent,
        "triage_folder",
        json!({"folder_id": inbox.id, "limit": 3}),
    )
    .await
    .unwrap();
    let unread: Vec<String> = messages_in(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
        .await
        .into_iter()
        .filter(|m| !m.flags.seen)
        .map(|m| m.id.as_str().to_owned())
        .collect();
    let triaged = data(&triage);
    let listed = ids(&triaged["unread"]);
    assert_eq!(listed.len(), 3, "{triaged}");
    assert!(
        listed.iter().all(|id| unread.iter().any(|u| u == id)),
        "{triaged}"
    );

    let invoice = find(&f.service, MULTI_WORK_ID, FolderRole::Inbox, INVOICE).await;
    let reply = get_prompt(
        &agent,
        "draft_reply",
        json!({"message_id": invoice.id, "instructions": "Say thanks", "reply_all": true}),
    )
    .await
    .unwrap();
    let texts: Vec<String> = reply
        .messages
        .iter()
        .filter_map(|m| match &m.content {
            rmcp::model::ContentBlock::Text(t) => Some(t.text.clone()),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|t| t.contains("Say thanks")), "{texts:?}");
    assert!(data(&reply).to_string().contains(invoice.id.as_str()));

    // Mail of other accounts stays out.
    let home = until_some("a home message", || async {
        messages_in(&f.service, MULTI_HOME_ID, FolderRole::Inbox)
            .await
            .into_iter()
            .next()
    })
    .await;
    let refused = get_prompt(&agent, "draft_reply", json!({"message_id": home.id}))
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("access denied"), "{refused}");

    m.stop([agent]).await;
}

/// The file attached to the encrypted test mail.
const SECRET_FILE: &str = "berth,crate\n7,tangerine archipelago\n";

/// Sends `SECRET_FILE` encrypted from `from` to the home account and
/// returns the message as the SMTP server got it.
async fn encrypted_mail(
    f: &Multi,
    from: &str,
    technology: CryptoTechnology,
    subject: &str,
) -> String {
    let Response::AttachmentUploaded { attachment } = request(
        &f.service,
        Request::UploadAttachment {
            filename: "berths.csv".into(),
            mime: "text/csv".into(),
            data: base64(SECRET_FILE),
            content_id: None,
        },
    )
    .await
    else {
        panic!("not uploaded")
    };
    let mut draft = nail_api::Draft::new(from);
    draft.to = vec![nail_api::Address {
        name: None,
        email: MULTI_HOME_EMAIL.into(),
    }];
    draft.subject = subject.into();
    draft.text = "The berths are attached.".into();
    draft.attachments = vec![attachment];
    draft.crypto = Some(SendCrypto {
        encrypt: true,
        technology: Some(technology),
        protect_headers: Some(false),
        ..SendCrypto::none()
    });
    common::send_now(&f.service, draft).await;
    until_some("the encrypted mail at the server", || async {
        f.smtp_data().into_iter().find(|d| d.contains(subject))
    })
    .await
}

/// Mail with the armored text of the PGP/MIME message `pgp` (inline PGP)
/// next to `SECRET_FILE`, which itself is not encrypted. Its headers do not
/// tell that it is encrypted.
fn inline_pgp_mail(pgp: &str, subject: &str) -> String {
    let start = pgp.find("-----BEGIN PGP MESSAGE-----").unwrap();
    let end = pgp.find("-----END PGP MESSAGE-----").unwrap();
    format!(
        "From: <{MULTI_WORK_EMAIL}>\r\nTo: <{MULTI_HOME_EMAIL}>\r\nSubject: {subject}\r\n\
         Date: Tue, 29 Sep 2026 10:00:00 +0000\r\nMessage-ID: <{}@example.org>\r\n\
         MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=mix\r\n\r\n\
         --mix\r\nContent-Type: text/plain\r\n\r\n{}-----END PGP MESSAGE-----\r\n\
         --mix\r\nContent-Type: text/csv; name=berths.csv\r\n\
         Content-Disposition: attachment; filename=berths.csv\r\n\
         Content-Transfer-Encoding: base64\r\n\r\n{}\r\n--mix--\r\n",
        subject.replace(' ', "-"),
        &pgp[start..end],
        base64(SECRET_FILE)
    )
}

/// Delivers `raw` to `mailbox` of the work account; the message once the
/// core lists it.
async fn delivered(f: &Multi, mailbox: &str, raw: &str, subject: &str) -> MessageSummary {
    f.control("imap-deliver", &json!({ "raw": raw, "mailbox": mailbox }));
    request(
        &f.service,
        Request::SyncNow {
            account_id: Some(nail_api::AccountId::new(MULTI_WORK_ID)),
        },
    )
    .await;
    let folder = common::folder_at(&f.service, MULTI_WORK_ID, mailbox)
        .await
        .unwrap();
    until_some(&format!("{subject:?} in {mailbox}"), || async {
        common::messages(&f.service, &folder.id)
            .await
            .into_iter()
            .find(|m| m.subject == subject)
    })
    .await
}

/// `create_draft` with attachment `index` of the message copied into it.
async fn copy_attachment(agent: &McpTestClient, id: &MessageId, index: u32) -> Value {
    let args = json!({
        "to": ["bob@example.org"],
        "subject": "Copied",
        "attachments": [{
            "filename": "copy.csv",
            "from_message_id": id,
            "from_attachment_index": index,
        }],
    });
    call(agent, "create_draft", args).await
}

fn attachment_uri(id: &MessageId, index: u32) -> String {
    nail_mcp::uri::ResourceRef::Attachment(id.clone(), index).uri()
}

const ATTACHMENT_READER: [McpScope; 4] = [
    McpScope::Read,
    McpScope::RawSource,
    McpScope::Attachments,
    McpScope::Draft,
];

/// [`ATTACHMENT_READER`] with the encrypted grant.
fn decrypting() -> Vec<McpScope> {
    let mut scopes = ATTACHMENT_READER.to_vec();
    scopes.push(McpScope::Encrypted);
    scopes
}

#[tokio::test]
async fn attachments_of_encrypted_mail_need_the_encrypted_grant_and_are_decrypted() {
    let m = McpFixture::start().await;
    let f = &m.f;
    f.demo.seed_security(&f.service).await.unwrap();
    let smime = encrypted_mail(f, MULTI_WORK_EMAIL, CryptoTechnology::Smime, "SMIME berths").await;
    let pgp = encrypted_mail(f, MULTI_WORK_EMAIL, CryptoTechnology::OpenPgp, "PGP berths").await;
    let inline = inline_pgp_mail(&pgp, "Inline berths");

    let full = m
        .client("Full", grant(&decrypting(), &[MULTI_WORK_ID]))
        .await;
    let plain_only = m
        .client("Plain only", grant(&ATTACHMENT_READER, &[MULTI_WORK_ID]))
        .await;
    let no_files = m
        .client(
            "No files",
            grant(
                &[McpScope::Read, McpScope::Encrypted, McpScope::Draft],
                &[MULTI_WORK_ID],
            ),
        )
        .await;
    let home_only = m
        .client("Home only", grant(&decrypting(), &[MULTI_HOME_ID]))
        .await;

    for (raw, subject) in [
        (&smime, "SMIME berths"),
        (&pgp, "PGP berths"),
        (&inline, "Inline berths"),
    ] {
        let id = delivered(f, "INBOX", raw, subject).await.id;
        let read = call(&full, "get_message", json!({"message_id": id})).await;
        assert_eq!(attachment_names(&read), ["berths.csv"], "{subject}");
        let listed = &read["attachments"][0];
        let uri = listed["uri"].as_str().unwrap();
        let index = u32::try_from(listed["index"].as_u64().unwrap()).unwrap();

        // The resource and a copy into a draft hold the decrypted file.
        let (bytes, mime) = read_blob(&full, uri).await;
        assert_eq!(String::from_utf8(bytes).unwrap(), SECRET_FILE, "{subject}");
        assert_eq!(mime, "text/csv");
        let copied = draft_id(&copy_attachment(&full, &id, index).await);
        let draft = composer_draft(f, &copied).await;
        assert_eq!(draft.attachments[0].size, SECRET_FILE.len() as u64);

        // The raw source stays as received.
        let (source, _) = read_blob(&full, &format!("nail://messages/{id}/raw")).await;
        let source = String::from_utf8(source).unwrap();
        assert!(!source.contains("tangerine"), "{subject}");
        assert!(
            source.contains("BEGIN PGP MESSAGE") || source.contains("application/pkcs7-mime"),
            "{subject}"
        );

        for client in [&plain_only, &no_files, &home_only] {
            let refused = read_refused(client, uri).await;
            assert!(refused.contains("access denied"), "{subject}: {refused}");
            let refused = copy_attachment(client, &id, index).await;
            assert_eq!(refused["error"], "denied", "{subject}: {refused}");
            // A forward would carry the decrypted file too.
            let forward = json!({"forward_message_id": id, "to": ["bob@example.org"]});
            let refused = call(client, "create_draft", forward).await;
            assert_eq!(refused["error"], "denied", "{subject}: {refused}");
        }
    }
    m.stop([full, plain_only, no_files, home_only]).await;
}

/// Headers do not tell that a message is encrypted: without the grant the
/// body is downloaded and checked before anything of it is served.
#[tokio::test]
async fn encrypted_mail_synced_headers_only_is_gated_before_it_is_served() {
    let m = McpFixture::start().await;
    let f = &m.f;
    f.demo.seed_security(&f.service).await.unwrap();
    let pgp = encrypted_mail(f, MULTI_WORK_EMAIL, CryptoTechnology::OpenPgp, "Source").await;
    let full = m
        .client("Full", grant(&decrypting(), &[MULTI_WORK_ID]))
        .await;
    let plain_only = m
        .client("Plain only", grant(&ATTACHMENT_READER, &[MULTI_WORK_ID]))
        .await;
    // Every check starts with a message of its own, not downloaded yet.
    let unopened = async |name: &str| {
        let raw = inline_pgp_mail(&pgp, name);
        let message = delivered(f, MULTI_HEADERS_ONLY_FOLDER, &raw, name).await;
        assert!(message.headers_only, "{name}");
        message.id
    };

    let id = unopened("Unopened file").await;
    let refused = read_refused(&plain_only, &attachment_uri(&id, 0)).await;
    assert!(refused.contains("access denied"), "{refused}");
    let id = unopened("Unopened text").await;
    let refused = call(&plain_only, "get_message", json!({"message_id": id})).await;
    assert_eq!(refused["error"], "denied", "{refused}");
    let id = unopened("Unopened copy").await;
    let refused = copy_attachment(&plain_only, &id, 0).await;
    assert_eq!(refused["error"], "denied", "{refused}");
    let id = unopened("Unopened source").await;
    let refused = read_refused(&plain_only, &format!("nail://messages/{id}/raw")).await;
    assert!(refused.contains("access denied"), "{refused}");
    let id = unopened("Unopened reply").await;
    let args = json!({"reply_to_message_id": id, "body": "Thanks"});
    let refused = call(&plain_only, "create_draft", args).await;
    assert_eq!(refused["error"], "denied", "{refused}");

    // The headers do not tell that a forward would carry files.
    let no_files = m
        .client(
            "No files",
            grant(
                &[McpScope::Read, McpScope::Draft, McpScope::Encrypted],
                &[MULTI_WORK_ID],
            ),
        )
        .await;
    let id = unopened("Unopened forward").await;
    let args = json!({"forward_message_id": id, "to": ["bob@example.org"]});
    let refused = call(&no_files, "create_draft", args).await;
    assert_eq!(refused["error"], "denied", "{refused}");

    // With the grant the first read serves the file, decrypted.
    let source = delivered(f, MULTI_HEADERS_ONLY_FOLDER, &pgp, "Source").await;
    assert!(source.headers_only);
    let (bytes, _) = read_blob(&full, &attachment_uri(&source.id, 0)).await;
    assert_eq!(String::from_utf8(bytes).unwrap(), SECRET_FILE);
    let id = unopened("Unopened granted").await;
    let (bytes, _) = read_blob(&full, &attachment_uri(&id, 0)).await;
    assert_eq!(String::from_utf8(bytes).unwrap(), SECRET_FILE);

    // The raw source is the whole message, not just the known headers.
    let id = unopened("Unopened granted source").await;
    let (source, _) = read_blob(&full, &format!("nail://messages/{id}/raw")).await;
    assert!(String::from_utf8(source).unwrap().ends_with("--mix--\r\n"));

    // A caller that checked before the download (as plug-ins do) gets
    // nothing decrypted.
    let id = unopened("Unopened plugin").await;
    let data = nail_mcp::CoreData(McpCore(f.service.clone()));
    assert!(!data.is_encrypted(&id).await.unwrap());
    let refused = data.attachment(&id, 0).await.unwrap_err();
    assert_eq!(refused.code, ErrorCode::Forbidden);
    assert!(data.is_encrypted(&id).await.unwrap());

    m.stop([full, plain_only, no_files]).await;
}

#[tokio::test]
async fn a_locked_key_is_an_error_and_never_serves_the_encrypted_part() {
    let m = McpFixture::start().await;
    let f = &m.f;
    // The home account's only key has a passphrase.
    let Response::KeyGenerated { key } = request(
        &f.service,
        Request::GenerateKey {
            identity_id: MULTI_HOME_EMAIL.into(),
            algorithm: KeyAlgorithm::default(),
            expires_days: None,
            protection: SecretProtection::Passphrase {
                passphrase: "correct horse".into(),
            },
        },
    )
    .await
    else {
        panic!("no key")
    };
    let subject = "Locked berths";
    let raw = encrypted_mail(f, MULTI_HOME_EMAIL, CryptoTechnology::OpenPgp, subject).await;
    let id = delivered(f, "INBOX", &raw, subject).await.id;
    let shown = common::body(&f.service, &id).await;
    let state = shown.security.unwrap().encryption.unwrap().state;
    assert_eq!(state, DecryptionState::Locked);

    let full = m
        .client("Full", grant(&decrypting(), &[MULTI_WORK_ID]))
        .await;
    // Whatever parts of the encrypted message the reader lists.
    assert!(!shown.attachments.is_empty(), "the encrypted parts");
    for part in &shown.attachments {
        let refused = read_refused(&full, &attachment_uri(&id, part.index)).await;
        assert!(refused.contains("key is locked"), "{refused}");
        let refused = copy_attachment(&full, &id, part.index).await;
        assert!(!refused["error"].is_null(), "{refused}");
        assert!(refused.to_string().contains("key is locked"), "{refused}");
    }

    let unlocked = Request::UnlockKey {
        key_id: key.id,
        passphrase: "correct horse".into(),
        remember_minutes: None,
    };
    assert_eq!(request(&f.service, unlocked).await, Response::Done);
    let (bytes, _) = read_blob(&full, &attachment_uri(&id, 0)).await;
    assert_eq!(String::from_utf8(bytes).unwrap(), SECRET_FILE);
    m.stop([full]).await;
}
