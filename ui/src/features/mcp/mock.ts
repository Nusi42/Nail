/**
 * The mock core's answers to the MCP requests (WP23), used by
 * `MockTransport` (`../../api/mock.ts` routes exactly these requests here).
 * State lives in `data.features.mcp` ([`createMcpMockState`]). Behaves
 * like `nail-mcp`'s `admin` module: tokens are shown once (only a hint is
 * kept), names are unique among active clients, revoked clients keep their
 * audit entries, every change emits `McpClientsChanged`.
 */
import {
  type ActionActor,
  type ChangeUndo,
  type ConfirmationId,
  type McpAuditEntry,
  type McpClient,
  type McpGrant,
  type McpServerInfo,
  type McpSettings,
  type Request,
  type Response,
} from "../../api/generated";
import { errorResponse, type MockCore } from "../../api/mockMail";
import { answerMailAction, mailBatchUndo } from "../../api/mockMailActions";
import { answerPim, type PimRequest } from "../pim/mock";
import { pimChangeUndo } from "../pim/mockChanges";

/** The requests this feature answers. */
export const MCP_REQUESTS = [
  "ListMcpClients",
  "CreateMcpClient",
  "UpdateMcpGrants",
  "RevokeMcpClient",
  "ListMcpAudit",
  "GetMcpServerInfo",
  "GetMcpSettings",
  "UpdateMcpSettings",
  "UpdateMcpRateLimits",
] as const satisfies readonly Request["type"][];

export type McpRequest = Extract<Request, { type: (typeof MCP_REQUESTS)[number] }>;

export function isMcpRequest(request: Request): request is McpRequest {
  return (MCP_REQUESTS as readonly string[]).includes(request.type);
}

/** Mock-core state of this feature. */
export interface McpMockState {
  clients: McpClient[];
  audit: McpAuditEntry[];
  server: McpServerInfo;
  /** MCP settings (M2c: a fixed port). */
  settings: McpSettings;
  nextClient: number;
  nextAudit: number;
}

const DEMO_TIME = "2026-09-28T09:00:00Z";

import { auditName, pluginAuditPrefix } from "./auditNames";
import { DEFAULT_RATE_LIMITS, rateLimitIssues } from "./queries";

/** The rate limit defaults and checks (moved to `./queries` for the editor). */
export { DEFAULT_RATE_LIMITS, rateLimitIssues };

/** One demo client with a read grant and a few audit entries. */
export function createMcpMockState(): McpMockState {
  const demo: McpClient = {
    id: "mcp-1",
    name: "Claude Desktop",
    created_at: DEMO_TIME,
    last_used_at: "2026-09-29T07:45:00Z",
    token_hint: "x7Qa",
    grant: {
      scopes: ["read", "context"],
      all_accounts: false,
      accounts: ["acc-work"],
      excluded_folders: [],
      skip_draft_confirmation: false,
    },
    revoked_at: null,
    rate_limits: { ...DEFAULT_RATE_LIMITS },
  };
  const entry = (id: number, name: string, outcome: McpAuditEntry["outcome"]): McpAuditEntry => ({
    id,
    client_id: demo.id,
    client_name: demo.name,
    at: `2026-09-29T07:4${String(id)}:00Z`,
    kind: name.startsWith("nail://") ? "resource" : "tool",
    name,
    outcome,
    detail: outcome === "denied" ? "account `acc-personal` not granted" : null,
    // The core's Fluent id for the detail (ADR 0046).
    ...(outcome === "denied"
      ? {
          localized: {
            id: "mcp-core-denied-account",
            args: { account: "acc-personal" },
          },
        }
      : {}),
  });
  return {
    clients: [demo],
    audit: [
      entry(1, "search_messages", "allowed"),
      entry(2, "nail://messages/m1", "allowed"),
      entry(3, "nail://accounts/acc-personal/folders", "denied"),
    ],
    server: { running: true, url: "http://127.0.0.1:4781/mcp" },
    settings: { port: null },
    nextClient: 2,
    nextAudit: 4,
  };
}

function state(core: MockCore): McpMockState {
  return core.data.features.mcp;
}

function randomToken(): string {
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
  let token = "nail_mcp_";
  for (let i = 0; i < 43; i++)
    token += alphabet.charAt(Math.floor(Math.random() * alphabet.length));
  return token;
}

function unique<T>(items: readonly T[]): T[] {
  return [...new Set(items)];
}

function normalized(grant: McpGrant): McpGrant {
  return {
    ...grant,
    scopes: unique(grant.scopes),
    accounts: unique(grant.accounts),
    excluded_folders: unique(grant.excluded_folders),
  };
}

/**
 * Simulates an agent reading `nail://ui/context` (for demos and tests):
 * writes an audit entry and emits `McpContextAccess` when the client holds
 * the `context` grant.
 */
export function simulateContextRead(core: MockCore, clientId: string, edit = false): boolean {
  const s = state(core);
  const client = s.clients.find((c) => c.id === clientId && c.revoked_at === null);
  if (!client) return false;
  const allowed = client.grant.scopes.includes("context");
  s.audit.push({
    id: s.nextAudit++,
    client_id: client.id,
    client_name: client.name,
    at: new Date().toISOString(),
    kind: "resource",
    name: "nail://ui/context",
    outcome: allowed ? "allowed" : "denied",
    detail: allowed ? null : "scope `context` not granted",
  });
  if (allowed) {
    core.emit({ type: "McpContextAccess", client_id: client.id, client_name: client.name, edit });
  }
  return allowed;
}

/**
 * An entry with its undo's state of now (R9, ADR 0259), worked out from the
 * recorded mail batch or PIM change like the core's `mcp_audit_page`.
 */
function withUndoState(core: MockCore, entry: McpAuditEntry): McpAuditEntry {
  const undo = entry.undo;
  if (undo === undefined || undo.state === "not-undoable") return entry;
  const { handle } = undo;
  const now =
    handle.kind === "mail"
      ? mailBatchUndo(core, handle.batch_id)
      : pimChangeUndo(core.data.features.pim, handle.change_id);
  const state: ChangeUndo =
    now.state === "undoable"
      ? { state: "undoable", handle, until: now.until }
      : { state: now.state, handle };
  return { ...entry, undo: state };
}

/** Who writes in {@link simulateAgentWrite}: an MCP client or a plug-in. */
export type SimulatedWriter =
  { kind: "mcp-client"; clientId: string } | { kind: "plugin"; pluginId: string; name: string };

/** The write requests {@link simulateAgentWrite} runs: a mail action or an event, contact or task write. */
export type SimulatedWrite = Extract<Request, { type: "ApplyMailAction" }> | PimRequest;

/** The undo of a write's answer: its mail batch or PIM change, or why it has none. */
function undoOfAnswer(response: Response): ChangeUndo {
  if (response.type === "MailActionQueued") {
    const { batch_id, undo_until } = response.result;
    return batch_id === null || undo_until === null
      ? { state: "not-undoable", reason: "delete-permanently" }
      : { state: "undoable", handle: { kind: "mail", batch_id }, until: undo_until };
  }
  const undo = "undo" in response ? response.undo : undefined;
  return undo === undefined
    ? { state: "not-undoable", reason: "unsupported" }
    : { state: "undoable", handle: { kind: "pim", change_id: undo.change_id }, until: undo.until };
}

/**
 * Simulates a write of an agent or plug-in (demos and tests) like the core's
 * MCP write path (R9, ADR 0259): runs `request`, writes the audit entry
 * (`operation`; a plug-in's is `plugin:<id> <operation>`) with the batch or
 * change it recorded (or why there is none), and for a mail batch emits
 * `AgentChangedMail` for the mail window's notice. `confirmationId` names
 * the approved confirmation that ran the write (R11), as the core records
 * it. Answers the write's answer.
 */
export function simulateAgentWrite(
  core: MockCore,
  writer: SimulatedWriter,
  operation: string,
  request: SimulatedWrite,
  confirmationId?: ConfirmationId,
): Response {
  const s = state(core);
  const client =
    writer.kind === "mcp-client"
      ? s.clients.find((c) => c.id === writer.clientId && c.revoked_at === null)
      : undefined;
  if (writer.kind === "mcp-client" && client === undefined) {
    return errorResponse("not_found", `MCP client ${writer.clientId}`);
  }
  const actor: ActionActor =
    writer.kind === "plugin"
      ? { kind: "plugin", plugin_id: writer.pluginId }
      : { kind: "mcp-client", client_id: writer.clientId };
  const actorName = writer.kind === "plugin" ? writer.name : (client?.name ?? "");
  const response =
    request.type === "ApplyMailAction" ? answerMailAction(core, request) : answerPim(core, request);
  if (response.type === "Error") return response;
  const undo = undoOfAnswer(response);
  if (
    response.type === "MailActionQueued" &&
    undo.state === "undoable" &&
    undo.handle.kind === "mail"
  ) {
    const result = response.result;
    const messages = result.message_ids.length;
    core.emit({
      type: "AgentChangedMail",
      change: {
        actor,
        actor_name: actorName,
        kind: result.kind,
        messages,
        conversations: result.conversations,
        batch_id: undo.handle.batch_id,
        undo_until: undo.until,
        summary: {
          id: `undo-agent-mail-${result.kind}`,
          args: { actor: actorName, count: messages },
        },
      },
    });
  }
  s.audit.push({
    id: s.nextAudit++,
    client_id: writer.kind === "mcp-client" ? writer.clientId : null,
    client_name: actorName,
    at: new Date().toISOString(),
    kind: "tool",
    name: auditName(
      writer.kind === "plugin"
        ? { kind: "plugin", plugin_id: writer.pluginId }
        : { kind: "mcp-client", client_id: writer.clientId },
      operation,
    ),
    outcome: "allowed",
    detail: null,
    undo,
    ...(confirmationId === undefined ? {} : { confirmation_id: confirmationId }),
  });
  core.emit({ type: "McpClientsChanged" });
  return response;
}

export function answerMcp(core: MockCore, request: McpRequest): Response {
  const s = state(core);
  switch (request.type) {
    case "ListMcpClients":
      return { type: "McpClients", clients: structuredClone(s.clients) };
    case "CreateMcpClient": {
      const name = request.name.trim();
      if (name === "" || name.length > 64) {
        return errorResponse("invalid_request", "an MCP client name has 1 to 64 characters");
      }
      if (s.clients.some((c) => c.name === name && c.revoked_at === null)) {
        return errorResponse("conflict", `an MCP client named "${name}" exists`);
      }
      const token = randomToken();
      const client: McpClient = {
        id: `mcp-${String(s.nextClient++)}`,
        name,
        created_at: new Date().toISOString(),
        last_used_at: null,
        token_hint: token.slice(-4),
        grant: normalized(request.grant),
        revoked_at: null,
        rate_limits: { ...DEFAULT_RATE_LIMITS },
      };
      s.clients.push(client);
      core.emit({ type: "McpClientsChanged" });
      return { type: "McpClientCreated", client: structuredClone(client), token };
    }
    case "UpdateMcpGrants": {
      const client = s.clients.find((c) => c.id === request.client_id);
      if (!client) return errorResponse("not_found", `MCP client ${request.client_id}`);
      if (client.revoked_at !== null) {
        return errorResponse("conflict", `MCP client ${request.client_id} is revoked`);
      }
      client.grant = normalized(request.grant);
      core.emit({ type: "McpClientsChanged" });
      return { type: "McpClientSaved", client: structuredClone(client) };
    }
    case "RevokeMcpClient": {
      const client = s.clients.find((c) => c.id === request.client_id);
      if (!client) return errorResponse("not_found", `MCP client ${request.client_id}`);
      if (client.revoked_at === null) {
        client.revoked_at = new Date().toISOString();
        client.grant = {
          scopes: [],
          all_accounts: false,
          accounts: [],
          excluded_folders: [],
          skip_draft_confirmation: false,
        };
      }
      core.emit({ type: "McpClientsChanged" });
      return { type: "Done" };
    }
    case "ListMcpAudit": {
      const limit = Math.min(Math.max(request.limit, 1), 500);
      const before = request.before;
      // R9: a plug-in's writes (`plugin:<id> <operation>`).
      const plugin = request.plugin_id;
      const entries = s.audit
        .filter((e) => request.client_id === null || e.client_id === request.client_id)
        .filter((e) => plugin === null || e.name.startsWith(pluginAuditPrefix(plugin)))
        .filter((e) => before === null || e.id < before)
        .sort((a, b) => b.id - a.id)
        .slice(0, limit)
        .map((e) => withUndoState(core, e));
      return { type: "McpAudit", entries: structuredClone(entries) };
    }
    case "GetMcpServerInfo":
      return { type: "McpServer", info: structuredClone(s.server) };
    case "GetMcpSettings":
      return {
        type: "McpSettings",
        settings: structuredClone(s.settings),
        info: structuredClone(s.server),
      };
    case "UpdateMcpRateLimits": {
      const issue = rateLimitIssues(request.limits)[0];
      if (issue !== undefined) {
        return {
          type: "Error",
          code: "invalid_request",
          message: `invalid rate limits (mcp-rate-limit-issue-${issue})`,
          localized: { id: `mcp-rate-limit-issue-${issue}` },
        };
      }
      const client = s.clients.find((c) => c.id === request.client_id);
      if (!client) return errorResponse("not_found", `MCP client ${request.client_id} not found`);
      if (client.revoked_at !== null) {
        return errorResponse("conflict", `MCP client ${client.id} is revoked`);
      }
      client.rate_limits = structuredClone(request.limits);
      core.emit({ type: "McpClientsChanged" });
      return { type: "McpClientSaved", client: structuredClone(client) };
    }
    case "UpdateMcpSettings": {
      const port = request.settings.port;
      if (port !== null && port < 1024) {
        return {
          type: "Error",
          code: "invalid_request",
          message: "invalid MCP settings (mcp-settings-issue-port)",
          localized: { id: "mcp-settings-issue-port" },
        };
      }
      s.settings = structuredClone(request.settings);
      core.emit({ type: "McpSettingsChanged" });
      return {
        type: "McpSettings",
        settings: structuredClone(s.settings),
        info: structuredClone(s.server),
      };
    }
  }
}
