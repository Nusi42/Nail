//! MCP draft tools against the real core (`demo-multi` mock servers):
//! sending identities in `nail://accounts`, changing a draft's identity,
//! reading a draft by its stable id right after `update_draft`, and the
//! server copy of a draft pointing back to it.

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
use common::{Multi, eventually, messages_in, request, update_account};

use common::mcp::{call_tool as call, grant, mcp_client, read_json as resource};
use nail_api::mcp::McpScope;
use nail_api::{FolderRole, Request, Response};
use nail_core::demo::{MULTI_HOME_EMAIL, MULTI_WORK_EMAIL, MULTI_WORK_ID};
use serde_json::json;

const ALT_EMAIL: &str = "ada.alt@example.com";

#[tokio::test]
async fn draft_identities_and_reads_after_updates_go_through_the_core() {
    let f = Multi::start().await;
    eventually("the work inbox synced", || async {
        messages_in(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .len()
            == 15
    })
    .await;
    // A second identity of the work account.
    update_account(&f.service, MULTI_WORK_ID, |config| {
        let mut alt = config.identities[0].clone();
        alt.id = ALT_EMAIL.into();
        alt.email = ALT_EMAIL.into();
        alt.name = Some("Ada Alt".into());
        config.identities.push(alt);
    })
    .await;
    let running = f.service.start_mcp_server(0, None).await.unwrap();

    // A client with only `read` sees the identities of its accounts, with
    // the default marked.
    let reader = mcp_client(
        &f.service,
        &running.url(),
        "Reader",
        grant(&[McpScope::Read], &[MULTI_WORK_ID]),
    )
    .await;
    let accounts = resource(&reader, "nail://accounts").await;
    let accounts = accounts["accounts"].as_array().unwrap();
    assert_eq!(accounts.len(), 1, "work only: {accounts:?}");
    let identities: Vec<(&str, bool)> = accounts[0]["identities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["email"].as_str().unwrap(),
                i["default"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(identities, [(MULTI_WORK_EMAIL, true), (ALT_EMAIL, false)]);
    drop(reader.cancel().await);

    let agent = mcp_client(
        &f.service,
        &running.url(),
        "Agent",
        grant(&[McpScope::Read, McpScope::Draft], &[MULTI_WORK_ID]),
    )
    .await;
    let original = messages_in(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
        .await
        .remove(0);
    let created = call(
        &agent,
        "create_draft",
        json!({"reply_to_message_id": original.id, "body": "First text", "format": "text"}),
    )
    .await;
    assert_eq!(created["status"], "done", "{created}");
    let draft_id = created["draft_id"].as_str().unwrap().to_owned();
    assert_eq!(created["created"][0], draft_id.as_str());
    let read = call(&agent, "get_message", json!({"message_id": draft_id})).await;
    let body = read["body"].as_str().unwrap();
    let quote = body.strip_prefix("First text").unwrap().trim();
    assert!(!quote.is_empty(), "the reply quotes the original: {body:?}");
    assert_eq!(read["identity_id"], MULTI_WORK_EMAIL);

    // Changing the identity and the body: a read right after shows both.
    let updated = call(
        &agent,
        "update_draft",
        json!({"draft_id": draft_id, "identity_id": ALT_EMAIL, "body": format!("Second text\n\n{quote}")}),
    )
    .await;
    assert_eq!(updated["status"], "done", "{updated}");
    assert_eq!(updated["draft_id"], draft_id.as_str());
    let read = call(&agent, "get_message", json!({"message_id": draft_id})).await;
    assert_eq!(read["body"], format!("Second text\n\n{quote}"));
    assert_eq!(read["identity_id"], ALT_EMAIL);
    assert!(read["from"].as_str().unwrap().contains(ALT_EMAIL), "{read}");
    // The composer opens the draft with the new identity.
    let Response::Draft { draft } = request(
        &f.service,
        Request::GetDraft {
            draft_id: draft_id.as_str().into(),
        },
    )
    .await
    else {
        panic!("no draft")
    };
    assert_eq!(draft.identity_id.as_str(), ALT_EMAIL);
    // An identity of an account the client may not use is refused.
    let refused = call(
        &agent,
        "update_draft",
        json!({"draft_id": draft_id, "identity_id": MULTI_HOME_EMAIL}),
    )
    .await;
    assert_eq!(refused["error"], "denied", "{refused}");

    // One server copy in Drafts, which names the draft it belongs to.
    eventually("the updated copy in Drafts", || async {
        messages_in(&f.service, MULTI_WORK_ID, FolderRole::Drafts)
            .await
            .iter()
            .any(|m| m.from.as_ref().is_some_and(|a| a.email == ALT_EMAIL))
    })
    .await;
    let copies = messages_in(&f.service, MULTI_WORK_ID, FolderRole::Drafts).await;
    assert_eq!(copies.len(), 1, "no duplicate drafts: {copies:?}");
    let copy = call(&agent, "get_message", json!({"message_id": copies[0].id})).await;
    assert_eq!(copy["draft_id"], draft_id.as_str(), "{copy}");
    assert!(copy["note"].is_string());

    drop(agent.cancel().await);
    running.shutdown().await;
    f.service.shutdown().await;
}
