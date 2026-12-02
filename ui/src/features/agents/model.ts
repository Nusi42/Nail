/**
 * The contract's rules for writes by agents and plug-ins (`nail_api::agents`,
 * ADR 0079) for the mock core and the confirmation center: the per-kind
 * rules come generated (`ACTION_KIND_RULES`), the policy table is a port
 * pinned by `crates/nail-api/tests/integration/ts_vectors.rs` (vectors run in
 * `model.test.ts`).
 */
import {
  ACTION_KIND_MESSAGE_IDS,
  ACTION_KIND_RULES,
  ACTION_KIND_VALUES,
  ACTION_TARGET_KIND_VALUES,
  type ActionActor,
  type ActionAttribution,
  type ActionKind,
  type ActionPolicy,
  type ActionPolicyMode,
  type ActionTargetKind,
  CONFIRMATION_SOURCE_VALUES,
  CONFIRMATION_STATE_MESSAGE_IDS,
  type Confirmation,
  type ConfirmationSource,
  type ConfirmationState,
  type McpAuditEntry,
} from "../../api/generated";
import { auditName } from "../mcp/auditNames";

export {
  ACTION_KIND_VALUES as ACTION_KINDS,
  CONFIRMATION_STATE_VALUES as CONFIRMATION_STATES,
} from "../../api/generated";

/** Kinds that remove data: they always ask (`ActionKind::is_destructive`). */
export function isDestructive(kind: ActionKind): boolean {
  return ACTION_KIND_RULES[kind].destructive;
}

/** Kinds that send mail (`ActionKind::is_outgoing`). */
export function isOutgoing(kind: ActionKind): boolean {
  return ACTION_KIND_RULES[kind].outgoing;
}

/** Whether "always allow" may be set (`ActionKind::can_always_allow`). */
export function canAlwaysAllow(kind: ActionKind): boolean {
  return ACTION_KIND_RULES[kind].can_always_allow;
}

/** The policy until the user changes it (`ActionKind::default_mode`). */
export function defaultMode(kind: ActionKind): ActionPolicyMode {
  return ACTION_KIND_RULES[kind].default_mode;
}

/** The full table of an actor from its stored modes (`ActionPolicy::table`). */
export function policyTable(stored: Partial<Record<ActionKind, ActionPolicyMode>>): ActionPolicy[] {
  return ACTION_KIND_VALUES.map((kind) => {
    const raw = stored[kind];
    const honoured = raw === "ask" || (raw === "allow" && canAlwaysAllow(kind)) ? raw : undefined;
    return {
      kind,
      mode: honoured ?? defaultMode(kind),
      customized: honoured !== undefined,
      can_allow: canAlwaysAllow(kind),
    };
  });
}

/** A stable key of an actor (for maps). */
export function actorKey(actor: ActionActor): string {
  return actor.kind === "plugin" ? `plugin:${actor.plugin_id}` : `${actor.kind}:${actor.client_id}`;
}

/** Fluent id of a kind's name (in `core-agents.ftl`). */
export function kindMessageId(kind: ActionKind): string {
  return ACTION_KIND_MESSAGE_IDS[kind];
}

/** Fluent id of a state's name (in `core-agents.ftl`). */
export function stateMessageId(state: ConfirmationState): string {
  return CONFIRMATION_STATE_MESSAGE_IDS[state];
}

/** Every kind of affected item (`ActionTargetKind`). */
export const ACTION_TARGET_KINDS: readonly ActionTargetKind[] = ACTION_TARGET_KIND_VALUES;

/** Where a decision can come from (`ConfirmationSource`). */
export const CONFIRMATION_SOURCES: readonly ConfirmationSource[] = CONFIRMATION_SOURCE_VALUES;

/** Fluent id of an affected item's kind (in `agents.ftl`). */
export function targetMessageId(kind: ActionTargetKind): string {
  return `agents-target-${kind}`;
}

/** Fluent id of where a decision came from (in `agents.ftl`). */
export function sourceMessageId(source: ConfirmationSource): string {
  return `agents-via-${source}`;
}

/**
 * Who asks, as the confirmation center names it: always the kind of actor
 * (AI agent or plug-in) next to its name, so a plug-in cannot pass itself
 * off as Nail or as an agent.
 */
export function attributionMessage(by: ActionAttribution): { id: string; args: { name: string } } {
  return by.actor.kind === "plugin"
    ? { id: "agents-actor-plugin", args: { name: by.name } }
    : { id: "agents-actor-mcp-client", args: { name: by.name } };
}

/** How long after its approval an approved write's log entry may be written (ms). */
export const APPROVED_WRITE_LOG_MS = 10 * 60_000;

/**
 * The activity-log entry of an approved write (R11): the confirmation
 * center offers its Undo. The core runs the write when it is approved and
 * then logs the call under the actor's audit name (`auditName`), so the
 * entry is the first one of that name with an undo logged at or after the
 * approval (the log counts whole seconds), within
 * {@link APPROVED_WRITE_LOG_MS}. `null` for other states, or while the
 * entry is not (or no longer) in `entries`.
 */
export function approvedWriteEntry(
  confirmation: Confirmation,
  entries: readonly McpAuditEntry[],
): McpAuditEntry | null {
  if (confirmation.state !== "approved" || confirmation.decided_at === null) return null;
  const decided = Math.floor(Date.parse(confirmation.decided_at) / 1000) * 1000;
  const name = auditName(confirmation.requested_by.actor, confirmation.operation);
  let found: { entry: McpAuditEntry; at: number } | null = null;
  for (const entry of entries) {
    const at = Date.parse(entry.at);
    if (entry.name !== name || entry.undo === undefined) continue;
    if (!(at >= decided && at <= decided + APPROVED_WRITE_LOG_MS)) continue;
    if (found === null || at < found.at || (at === found.at && entry.id < found.entry.id)) {
      found = { entry, at };
    }
  }
  return found?.entry ?? null;
}
