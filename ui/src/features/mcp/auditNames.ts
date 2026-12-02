/**
 * How the MCP audit log names a call (`nail_api::agents::ActionActor::audit_name`):
 * an MCP client's call by its tool, a plug-in's write by `plugin:<id> `
 * (the generated `PLUGIN_AUDIT_NAME_PREFIX`) and its operation.
 */
import { PLUGIN_AUDIT_NAME_PREFIX, type ActionActor, type PluginId } from "../../api/generated";

/** How the audit names of a plug-in's writes start (`plugin:<id> `). */
export function pluginAuditPrefix(pluginId: PluginId): string {
  return `${PLUGIN_AUDIT_NAME_PREFIX}${pluginId} `;
}

/** The audit name of `actor`'s `operation`. */
export function auditName(actor: ActionActor, operation: string): string {
  return actor.kind === "plugin" ? `${pluginAuditPrefix(actor.plugin_id)}${operation}` : operation;
}
