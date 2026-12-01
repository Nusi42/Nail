//! A real MCP client of the core's MCP server: create a client with a
//! grant, call tools, read resources, decide its confirmations.

use nail_api::agents::{
    ActionActor, ActionKind, ActionPolicyMode, Confirmation, ConfirmationDecision,
    ConfirmationFilter, ConfirmationState,
};
use nail_api::mcp::{McpGrant, McpScope};
use nail_api::{AccountId, FolderRole, McpClientId, Request, Response};
use nail_core::Service;
use nail_core::demo::MULTI_WORK_ID;
use rmcp::ServiceExt as _;
use rmcp::model::{
    CallToolRequestParams, ClientConfig, GetPromptRequestParams, GetPromptResult,
    ReadResourceRequestParams, ResourceContents,
};
use rmcp::service::{Peer, RoleClient, RunningService, ServiceError};
use serde_json::Value;

use super::{Multi, eventually, messages_in, request, until_some};

/// A connected MCP client.
pub(crate) type McpTestClient = RunningService<RoleClient, ClientConfig>;

/// Messages in the work inbox of `demo-multi` once it has synced.
pub(crate) const WORK_INBOX_MESSAGES: usize = 15;

/// The `demo-multi` service once the work inbox has synced.
pub(crate) async fn synced_multi() -> Multi {
    let f = Multi::start().await;
    eventually("the work inbox synced", || async {
        messages_in(&f.service, MULTI_WORK_ID, FolderRole::Inbox)
            .await
            .len()
            == WORK_INBOX_MESSAGES
    })
    .await;
    f
}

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
        all_accounts: true,
        ..grant(scopes, &[])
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

/// The id of the MCP client `name`.
pub(crate) async fn client_id(service: &Service, name: &str) -> McpClientId {
    let Response::McpClients { clients } = request(service, Request::ListMcpClients).await else {
        panic!("no clients")
    };
    clients
        .into_iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no client {name}"))
        .id
}

/// Lets the MCP client `name` run writes of `kind` without asking.
pub(crate) async fn allow(service: &Service, name: &str, kind: ActionKind) {
    let actor = ActionActor::mcp_client(client_id(service, name).await);
    let response = request(
        service,
        Request::SetActionPolicy {
            actor,
            kind,
            mode: Some(ActionPolicyMode::Allow),
        },
    )
    .await;
    assert!(
        matches!(response, Response::ActionPolicies { .. }),
        "{response:?}"
    );
}

/// The pending confirmations, oldest first.
pub(crate) async fn pending(service: &Service) -> Vec<Confirmation> {
    let response = request(
        service,
        Request::ListConfirmations {
            filter: ConfirmationFilter::Pending,
            actor: None,
            before: None,
            limit: 50,
        },
    )
    .await;
    let Response::Confirmations { confirmations } = response else {
        panic!("no confirmations: {response:?}")
    };
    confirmations
}

/// Checks that no confirmation waits for the user.
pub(crate) async fn assert_nothing_pending(service: &Service) {
    let waiting = pending(service).await;
    assert_eq!(waiting.len(), 0, "{waiting:?}");
}

/// The confirmation waiting for the user, once there is one.
pub(crate) async fn pending_confirmation(service: &Service) -> Confirmation {
    until_some("a pending confirmation", || async {
        pending(service).await.into_iter().next()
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
    let response = request(
        service,
        Request::DecideConfirmation {
            confirmation_id: confirmation.id.clone(),
            decision,
            always_allow: false,
        },
    )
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

/// Calls a tool in its own task (a write that waits for the user's
/// decision); the handle answers what [`call_tool`] answers.
pub(crate) fn call_tool_in_background(
    client: &Peer<RoleClient>,
    name: &str,
    args: Value,
) -> tokio::task::JoinHandle<Value> {
    let (peer, name) = (client.clone(), name.to_owned());
    tokio::spawn(async move { call_tool(&peer, &name, args).await })
}

/// Calls a write tool that asks the user, approves or denies the
/// confirmation in Nail, and returns the tool's answer and the
/// confirmation.
pub(crate) async fn confirmed_call(
    service: &Service,
    client: &Peer<RoleClient>,
    name: &str,
    args: Value,
    approve: bool,
) -> (Value, Confirmation) {
    let waiting = call_tool_in_background(client, name, args);
    let confirmation = pending_confirmation(service).await;
    decide(service, &confirmation, approve).await;
    (waiting.await.unwrap(), confirmation)
}

/// The data of a result in the untrusted-data envelope; other values as
/// they are.
fn without_envelope(value: Value) -> Value {
    match value.get("data") {
        Some(data) if value.get(nail_mcp::content::UNTRUSTED_KEY).is_some() => data.clone(),
        _ => value,
    }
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
    without_envelope(value)
}

/// A resource's contents, or the protocol error reading it.
pub(crate) async fn read_resource(
    client: &Peer<RoleClient>,
    uri: &str,
) -> Result<ResourceContents, ServiceError> {
    let mut result = client
        .read_resource(ReadResourceRequestParams::new(uri))
        .await?;
    Ok(result.contents.remove(0))
}

/// A resource's text.
pub(crate) async fn read_text(client: &Peer<RoleClient>, uri: &str) -> String {
    match read_resource(client, uri).await {
        Ok(ResourceContents::TextResourceContents { text, .. }) => text,
        other => panic!("{uri}: text expected: {other:?}"),
    }
}

/// A resource's JSON text, without the untrusted envelope.
pub(crate) async fn read_json(client: &Peer<RoleClient>, uri: &str) -> Value {
    without_envelope(serde_json::from_str(&read_text(client, uri).await).unwrap())
}

/// A blob resource's bytes and MIME type.
pub(crate) async fn read_blob(client: &Peer<RoleClient>, uri: &str) -> (Vec<u8>, String) {
    use base64::Engine as _;
    match read_resource(client, uri).await {
        Ok(ResourceContents::BlobResourceContents {
            blob, mime_type, ..
        }) => (
            base64::engine::general_purpose::STANDARD
                .decode(blob)
                .unwrap(),
            mime_type.unwrap_or_default(),
        ),
        other => panic!("{uri}: blob expected: {other:?}"),
    }
}

/// The error message of a resource read the server refuses.
pub(crate) async fn read_refused(client: &Peer<RoleClient>, uri: &str) -> String {
    match read_resource(client, uri).await {
        Err(err) => err.to_string(),
        Ok(contents) => panic!("{uri}: refusal expected, got {contents:?}"),
    }
}

/// A prompt with string arguments, or the protocol error.
pub(crate) async fn get_prompt(
    client: &Peer<RoleClient>,
    name: &str,
    args: Value,
) -> Result<GetPromptResult, ServiceError> {
    client
        .get_prompt(
            GetPromptRequestParams::new(name).with_arguments(serde_json::from_value(args).unwrap()),
        )
        .await
}

/// The synced `demo-multi` service with the core's MCP server running.
pub(crate) struct McpFixture {
    pub(crate) f: Multi,
    pub(crate) running: nail_core::McpRunning,
    pub(crate) url: String,
}

impl McpFixture {
    /// Starts the service, waits for the work inbox, starts the server.
    pub(crate) async fn start() -> Self {
        let f = synced_multi().await;
        let running = f.service.start_mcp_server(0, None).await.unwrap();
        let url = running.url();
        Self { f, running, url }
    }

    /// A new client `name` with `grant`, connected.
    pub(crate) async fn client(&self, name: &str, grant: McpGrant) -> McpTestClient {
        mcp_client(&self.f.service, &self.url, name, grant).await
    }

    /// Disconnects `clients`, stops the server and the service.
    pub(crate) async fn stop(self, clients: impl IntoIterator<Item = McpTestClient>) {
        for client in clients {
            drop(client.cancel().await);
        }
        self.running.shutdown().await;
        self.f.service.shutdown().await;
    }
}
