//! MCP (M1b WP23, ADR 0025): the client settings requests (`ListMcpClients`,
//! `CreateMcpClient`, `UpdateMcpGrants`, `RevokeMcpClient`, `ListMcpAudit`,
//! `GetMcpServerInfo`) and the running server with the core as its data
//! provider.
//!
//! The server itself lives in `nail-mcp`. [`Service::start_mcp_server`]
//! starts it on loopback with [`nail_mcp::CoreData`] over the service,
//! forwards the core's events (new mail, mail and account changes) and UI
//! context reports to its subscriptions, and makes its address available
//! to `GetMcpServerInfo`. The returned [`McpRunning`] owns the server; the
//! transports (`nail serve`, the desktop shell) keep it for their lifetime.
//!
//! Writes of agents and plug-ins run as the client's or plug-in's actor
//! ([`crate::mail_actions::agent_actor`]). Their mail changes are one
//! undoable batch per write (R9, ADR 0259): the user undoes it from the
//! activity log or the mail window's notice ([`Event::AgentChangedMail`]).

use std::path::PathBuf;
use std::sync::Arc;

use nail_api::undo::{AgentMailChange, agent_mail_summary};
use nail_api::{ApiError, Event, LocalizedMessage, McpSettings, MessageId, Request, Response};
use nail_mcp::{CoreAccess, CoreData, McpServer, ServerOptions};
use nail_store::{BlobStore, MCP_SETTINGS_KEY, Store};

use crate::error::Result;
use crate::service::{Service, lock};

/// Where the running server's address is written for `nail mcp --client`
/// (`<data-dir>/mcp-endpoint.json`).
pub fn mcp_endpoint_path(data_dir: &std::path::Path) -> PathBuf {
    nail_mcp::endpoint::endpoint_path(data_dir)
}

/// Handles one of this module's requests.
pub(crate) async fn handle(service: &Service, request: Request) -> Result<Response> {
    let info = lock(&service.inner.mcp_info).clone();
    // M2c (ADR 0043): the settings are the core's; the server picks the
    // port up when it (re)starts (wired by WP53 / WP55).
    let running = || {
        info.clone().unwrap_or(nail_api::mcp::McpServerInfo {
            running: false,
            url: None,
        })
    };
    match request {
        Request::GetMcpSettings => {
            let settings: McpSettings = service
                .store()
                .call(|s| s.setting(MCP_SETTINGS_KEY))
                .await?
                .unwrap_or_default();
            return Ok(Response::McpSettings {
                settings,
                info: running(),
            });
        }
        // M4a: a revoked client's pending confirmations are
        // cancelled (its waiting calls answer `expired`), its policies go.
        Request::RevokeMcpClient { ref client_id } => {
            let actor = nail_api::agents::ActionActor::mcp_client(client_id.clone());
            let response = admin(service, info, request).await?;
            service.forget_actor(&actor).await;
            return Ok(response);
        }
        // Review M4a: pending writes were checked under the old grant.
        Request::UpdateMcpGrants { ref client_id, .. } => {
            let actor = nail_api::agents::ActionActor::mcp_client(client_id.clone());
            let response = admin(service, info, request).await?;
            service.cancel_confirmations_of(&actor).await;
            return Ok(response);
        }
        Request::UpdateMcpSettings { settings } => {
            if let Some(issue) = settings.issues().first() {
                return Err(ApiError::invalid_localized(
                    format!("invalid MCP settings ({})", issue.message_id()),
                    issue.message_id(),
                )
                .into());
            }
            let saved = settings.clone();
            service
                .store()
                .call(move |s| s.set_setting(MCP_SETTINGS_KEY, &saved))
                .await?;
            service.broadcast(Event::McpSettingsChanged);
            return Ok(Response::McpSettings {
                settings,
                info: running(),
            });
        }
        _ => {}
    }
    admin(service, info, request).await
}

/// An MCP administration request answered by `nail-mcp`, its events
/// broadcast.
async fn admin(
    service: &Service,
    info: Option<nail_api::mcp::McpServerInfo>,
    request: Request,
) -> Result<Response> {
    let events = service.clone();
    Ok(
        nail_mcp::admin::handle(service.store(), info, request, move |event| {
            events.broadcast(event);
        })
        .await?,
    )
}

/// The service as the MCP server's data provider.
#[derive(Clone, Debug)]
pub struct McpCore(pub Service);

impl CoreAccess for McpCore {
    fn local_zone(&self) -> String {
        crate::pim::local_zone_name()
    }

    async fn search_local(&self, query: nail_api::SearchQuery) -> Response {
        match self
            .0
            .search_with(query, crate::search::ServerSearchMode::Off)
            .await
        {
            Ok(mut response) => {
                // R11 (ADR 0269): like every answer of `Service::handle`.
                crate::user_tags::strip_response(&mut response);
                response
            }
            Err(err) => ApiError::from(err).into(),
        }
    }

    fn handle(&self, request: Request) -> impl Future<Output = Response> + Send {
        let service = self.0.clone();
        // Boxed: `Service::handle`'s future is large, and the MCP server
        // polls it below its own deep stack of futures (a debug build
        // overflowed a 2 MB thread stack in `update_draft`).
        async move { Box::pin(service.handle(request)).await }
    }

    fn store(&self) -> &Store {
        self.0.store()
    }

    fn blobs(&self) -> &BlobStore {
        self.0.blobs()
    }

    fn emit(&self, event: Event) {
        self.0.broadcast(event);
    }

    fn handle_write(
        &self,
        by: &nail_api::agents::ActionAttribution,
        joins: Option<&nail_api::PimChangeId>,
        request: Request,
    ) -> impl Future<Output = Response> + Send {
        let joins = joins.cloned();
        // Writes of agents and plug-ins run as the UI's own requests:
        // through the operation queue, undoable. Who asked is recorded in
        // the confirmation and the audit log.
        tracing::debug!(actor = %by.name, "agent write");
        let service = self.0.clone();
        // A mail action's batch and a PIM change are the agent's (it can
        // undo only its own; the user any, R9).
        let actor = crate::mail_actions::agent_actor(&by.actor);
        let by = by.clone();
        async move {
            match request {
                Request::ApplyMailAction { targets, action } => {
                    let steps = [nail_mcp::MailStep::new(targets, action)];
                    mail_write(&service, &by, &steps).await
                }
                Request::UndoMailAction { batch_id } => {
                    match service.undo_mail_action(&batch_id, &actor).await {
                        Ok(op_ids) => Response::Queued { op_ids },
                        Err(err) => ApiError::from(err).into(),
                    }
                }
                // Calendar, contact and task writes are recorded as the
                // agent's changes, which the user can undo (R9); a call's
                // later requests join its change (ADR 0261).
                request if crate::pim::acts_as_actor(&request) => {
                    let pim = crate::pim::handle_as(&service, request, &actor, joins.as_ref());
                    match Box::pin(pim).await {
                        Ok(response) => response,
                        Err(err) => ApiError::from(err).into(),
                    }
                }
                other => Box::pin(service.handle(other)).await,
            }
        }
    }

    fn handle_mail_write(
        &self,
        by: &nail_api::agents::ActionAttribution,
        steps: Vec<nail_mcp::MailStep>,
    ) -> impl Future<Output = Response> + Send {
        let (service, by) = (self.0.clone(), by.clone());
        async move { mail_write(&service, &by, &steps).await }
    }

    fn confirmations(&self) -> Option<Arc<dyn nail_mcp::broker::ConfirmationBroker>> {
        Some(self.0.confirmation_broker())
    }

    fn rate_limiter(&self) -> Option<Arc<nail_mcp::limits::RateLimiter>> {
        Some(self.0.mcp_rate_limiter())
    }

    fn render(&self, message: &LocalizedMessage) -> String {
        crate::strings::render(self.0.inner.locale.as_deref(), message)
    }

    fn plugin_tools(&self) -> Vec<nail_mcp::PluginTool> {
        self.0
            .inner
            .plugins
            .existing_host()
            .map(|host| {
                host.mcp_tools()
                    .into_iter()
                    .map(|t| nail_mcp::PluginTool {
                        name: t.name,
                        plugin_name: t.plugin_name,
                        description: t.description,
                        input_schema: t.input_schema,
                        scopes: t.scopes,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn call_plugin_tool(
        &self,
        name: &str,
        arguments: serde_json::Value,
        client: nail_api::agents::McpClientRef,
    ) -> impl Future<Output = std::result::Result<serde_json::Value, ApiError>> + Send {
        let host = self.0.inner.plugins.existing_host().cloned();
        let name = name.to_owned();
        let store = self.0.store().clone();
        async move {
            let Some(host) = host else {
                return Err(ApiError::not_found(format!("no plug-in tool {name}")));
            };
            // The plug-in serves the client within the client's grant too
            // (review M4a): read fresh, so a narrowed or revoked grant
            // applies at once.
            let id = client.client_id.clone();
            let grant = store
                .call(move |s| s.get_mcp_client(&id))
                .await
                .map(|c| c.grant)
                .map_err(ApiError::from)?;
            let limit = nail_plugins::ClientLimit::from_grant(&grant);
            host.call_mcp_tool(&name, arguments, client, limit).await
        }
    }

    fn is_encrypted(
        &self,
        id: &MessageId,
    ) -> impl Future<Output = std::result::Result<bool, ApiError>> + Send {
        let service = self.0.clone();
        let id = id.clone();
        async move {
            service
                .blocking(move |s| s.message_is_encrypted(&id))
                .await
                .map_err(ApiError::from)
        }
    }
}

/// Runs the mail actions of one agent or plug-in write as one batch of its
/// actor and tells the mail window ([`agent_mail_change`]).
async fn mail_write(
    service: &Service,
    by: &nail_api::agents::ActionAttribution,
    steps: &[nail_mcp::MailStep],
) -> Response {
    let actor = crate::mail_actions::agent_actor(&by.actor);
    match service.apply_mail_steps(steps, &actor).await {
        Ok(result) => {
            if let Some(change) = agent_mail_change(by, &result) {
                service.broadcast(Event::AgentChangedMail {
                    change: Box::new(change),
                });
            }
            Response::MailActionQueued { result }
        }
        Err(err) => ApiError::from(err).into(),
    }
}

/// The mail window's notice of an agent's or plug-in's mail change (R9,
/// ADR 0259): only for a batch that can be undone.
fn agent_mail_change(
    by: &nail_api::agents::ActionAttribution,
    result: &nail_api::mail_actions::MailActionResult,
) -> Option<AgentMailChange> {
    let (batch_id, undo_until) = (result.batch_id.clone()?, result.undo_until.clone()?);
    let messages = u32::try_from(result.message_ids.len()).unwrap_or(u32::MAX);
    Some(AgentMailChange {
        actor: by.actor.clone(),
        actor_name: by.name.clone(),
        kind: result.kind,
        messages,
        conversations: result.conversations,
        batch_id,
        undo_until,
        summary: agent_mail_summary(&by.name, result.kind, messages),
    })
}

type Server = McpServer<CoreData<McpCore>>;

/// A running MCP server. Dropping it stops the server and the event
/// forwarding, and `GetMcpServerInfo` reports it as stopped again.
pub struct McpRunning {
    server: Option<Arc<Server>>,
    forward: tokio::task::JoinHandle<()>,
    service: Service,
}

impl McpRunning {
    /// The Streamable HTTP URL (`http://127.0.0.1:<port>/mcp`).
    pub fn url(&self) -> String {
        self.server
            .as_ref()
            .map(|s| s.url().to_owned())
            .unwrap_or_default()
    }

    /// Stops the server and waits until it is down.
    pub async fn shutdown(mut self) {
        self.forward.abort();
        *lock(&self.service.inner.mcp_info) = None;
        if let Some(server) = self.server.take() {
            match Arc::try_unwrap(server) {
                Ok(server) => server.shutdown().await,
                Err(shared) => drop(shared),
            }
        }
    }
}

impl Drop for McpRunning {
    fn drop(&mut self) {
        self.forward.abort();
        *lock(&self.service.inner.mcp_info) = None;
    }
}

impl std::fmt::Debug for McpRunning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpRunning")
            .field("url", &self.url())
            .finish_non_exhaustive()
    }
}

impl Service {
    /// Starts the MCP server on `127.0.0.1:<port>` (0 = a free port),
    /// writing the endpoint file (for `nail mcp --client`) when given.
    /// Must be called within a tokio runtime.
    pub async fn start_mcp_server(
        &self,
        port: u16,
        endpoint_file: Option<PathBuf>,
    ) -> Result<McpRunning> {
        let data = Arc::new(CoreData(McpCore(self.clone())));
        let server = Arc::new(
            McpServer::start(
                self.store().clone(),
                data,
                ServerOptions {
                    port,
                    endpoint_file,
                },
            )
            .await?,
        );
        *lock(&self.inner.mcp_info) = Some(server.info());
        let forward = tokio::spawn(forward_events(
            self.subscribe(),
            self.inner.ui_context_changed.subscribe(),
            Arc::downgrade(&server),
        ));
        Ok(McpRunning {
            server: Some(server),
            forward,
            service: self.clone(),
        })
    }
}

/// Feeds core events and UI context reports to the server's subscriptions.
async fn forward_events(
    mut events: tokio::sync::broadcast::Receiver<Event>,
    mut context: tokio::sync::watch::Receiver<u64>,
    server: std::sync::Weak<Server>,
) {
    use tokio::sync::broadcast::error::RecvError;
    loop {
        tokio::select! {
            event = events.recv() => match event {
                Ok(event) => {
                    let Some(server) = server.upgrade() else { return };
                    server.on_event(&event).await;
                }
                // Missed events: tell subscribers that everything may have
                // changed.
                Err(RecvError::Lagged(_)) => {
                    let Some(server) = server.upgrade() else { return };
                    server.on_event(&Event::AccountsChanged).await;
                }
                Err(RecvError::Closed) => return,
            },
            changed = context.changed() => {
                if changed.is_err() {
                    return;
                }
                let Some(server) = server.upgrade() else { return };
                server.ui_context_changed().await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nail_api::agents::{ActionActor, ActionAttribution};
    use nail_api::mail_actions::{MailActionKind, MailActionResult};

    fn result(batch: Option<&str>) -> MailActionResult {
        MailActionResult {
            batch_id: batch.map(Into::into),
            op_ids: vec![],
            kind: MailActionKind::Archive,
            message_ids: vec!["m1".into(), "m2".into()],
            conversations: 1,
            undo_until: batch.map(|_| "2026-12-01T11:00:00Z".to_owned()),
            left_out: 0,
        }
    }

    #[test]
    fn the_notice_names_the_actor_and_the_batch() {
        let by = ActionAttribution::new(ActionActor::mcp_client("c1"), "Claude");
        let change = agent_mail_change(&by, &result(Some("batch-7"))).unwrap();
        assert_eq!(change.actor, ActionActor::mcp_client("c1"));
        assert_eq!(change.actor_name, "Claude");
        assert_eq!((change.messages, change.conversations), (2, 1));
        assert_eq!(change.batch_id.as_str(), "batch-7");
        assert_eq!(change.undo_until, "2026-12-01T11:00:00Z");
        assert_eq!(
            change.summary,
            agent_mail_summary("Claude", MailActionKind::Archive, 2)
        );
        // No batch (nothing to undo): no notice.
        assert_eq!(agent_mail_change(&by, &result(None)), None);
    }
}
