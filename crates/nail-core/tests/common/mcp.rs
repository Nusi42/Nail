//! A real MCP client of the core's MCP server: create a client with a
//! grant, call tools, read resources.

use nail_api::mcp::{McpGrant, McpScope};
use nail_api::{AccountId, Request, Response};
use nail_core::Service;
use rmcp::ServiceExt as _;
use rmcp::model::{
    CallToolRequestParams, ClientConfig, ReadResourceRequestParams, ResourceContents,
};
use rmcp::service::{RoleClient, RunningService};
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
pub(crate) async fn call_tool(client: &McpTestClient, name: &str, args: Value) -> Value {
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
