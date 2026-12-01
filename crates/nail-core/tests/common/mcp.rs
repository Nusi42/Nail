//! A real MCP client of the core's MCP server: create a client with a
//! grant, call tools, read resources.

use nail_api::agents::{Confirmation, ConfirmationDecision, ConfirmationFilter, ConfirmationState};
use nail_api::mcp::{McpGrant, McpScope};
use nail_api::{AccountId, Request, Response};
use nail_core::Service;
use rmcp::ServiceExt as _;
use rmcp::model::{
    CallToolRequestParams, ClientConfig, ReadResourceRequestParams, ResourceContents,
};
use rmcp::service::{Peer, RoleClient, RunningService};
use serde_json::Value;

/// A connected MCP client.
pub(crate) type McpTestClient = RunningService<RoleClient, ClientConfig>;

/// A grant of `scopes` on the accounts `accounts`.
pub(crate) fn grant(scopes: &[McpScope], accounts: &[&str]) -> McpGrant {
    McpGrant {
        scopes: scopes.to_vec(),
        accounts: accounts.iter().map(|a| AccountId::new(*a)).collect(),
        ..McpGrant::default()
    }
}

/// A grant of `scopes` on every account (and so every PIM source:
/// local calendars, subscriptions, standalone DAV servers; ADR 0058).
pub(crate) fn grant_all(scopes: &[McpScope]) -> McpGrant {
    McpGrant {
        scopes: scopes.to_vec(),
        all_accounts: true,
        ..McpGrant::default()
    }
}

/// Creates the MCP client `name` with `grant` and connects it to the
/// server at `url`.
pub(crate) async fn mcp_client(
    service: &Service,
    url: &str,
    name: &str,
    grant: McpGrant,
) -> McpTestClient {
    let response = service
        .handle(Request::CreateMcpClient {
            name: name.into(),
            grant,
        })
        .await;
    let Response::McpClientCreated { token, .. } = response else {
        panic!("no client: {response:?}")
    };
    let transport = rmcp::transport::StreamableHttpClientTransport::with_client(
        nail_mcp::bridge::loopback_http_client().unwrap(),
        rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig::with_uri(url)
            .auth_header(token),
    );
    ClientConfig::default().serve(transport).await.unwrap()
}

/// A tool's structured result; for reads without the untrusted envelope.
/// Failures answer `{"error": <code>, "detail": …}`.
pub(crate) async fn call_tool(client: &Peer<RoleClient>, name: &str, args: Value) -> Value {
    let params = CallToolRequestParams::new(name.to_owned())
        .with_arguments(serde_json::from_value(args).unwrap());
    let value = client
        .call_tool(params)
        .await
        .unwrap()
        .structured_content
        .unwrap_or(Value::Null);
    match value.get("data") {
        Some(data) if value.get(nail_mcp::content::UNTRUSTED_KEY).is_some() => data.clone(),
        _ => value,
    }
}

/// A resource's JSON text.
pub(crate) async fn read_json(client: &McpTestClient, uri: &str) -> Value {
    let result = client
        .read_resource(ReadResourceRequestParams::new(uri))
        .await
        .unwrap_or_else(|e| panic!("{uri}: {e}"));
    match &result.contents[0] {
        ResourceContents::TextResourceContents { text, .. } => serde_json::from_str(text).unwrap(),
        other => panic!("{uri}: text expected: {other:?}"),
    }
}

/// Calls a tool in its own task (a write that waits for the user's
/// decision); the handle answers what [`call_tool`] answers.
pub(crate) fn call_tool_in_background(
    client: &McpTestClient,
    name: &str,
    args: Value,
) -> tokio::task::JoinHandle<Value> {
    let (peer, name) = (client.peer().clone(), name.to_owned());
    tokio::spawn(async move { call_tool(&peer, &name, args).await })
}

/// The confirmation waiting for the user, once there is one.
pub(crate) async fn pending_confirmation(service: &Service) -> Confirmation {
    super::until_some("a pending confirmation", || async {
        match service
            .handle(Request::ListConfirmations {
                filter: ConfirmationFilter::Pending,
                actor: None,
                before: None,
                limit: 50,
            })
            .await
        {
            Response::Confirmations { confirmations } => confirmations.into_iter().next(),
            other => panic!("unexpected {other:?}"),
        }
    })
    .await
}

/// Approves or denies `confirmation` in Nail (never "always allow").
pub(crate) async fn decide(service: &Service, confirmation: &Confirmation, approve: bool) {
    let decision = if approve {
        ConfirmationDecision::Approve
    } else {
        ConfirmationDecision::Deny
    };
    let response = service
        .handle(Request::DecideConfirmation {
            confirmation_id: confirmation.id.clone(),
            decision,
            always_allow: false,
        })
        .await;
    let Response::ConfirmationDecided { confirmation } = response else {
        panic!("not decided: {response:?}")
    };
    let expected = if approve {
        ConfirmationState::Approved
    } else {
        ConfirmationState::Denied
    };
    assert_eq!(confirmation.state, expected);
}

/// Calls a write tool that asks the user, approves or denies the
/// confirmation in Nail, and returns the tool's answer and the
/// confirmation.
pub(crate) async fn confirmed_call(
    service: &Service,
    client: &McpTestClient,
    name: &str,
    args: Value,
    approve: bool,
) -> (Value, Confirmation) {
    let waiting = call_tool_in_background(client, name, args);
    let confirmation = pending_confirmation(service).await;
    decide(service, &confirmation, approve).await;
    (waiting.await.unwrap(), confirmation)
}
