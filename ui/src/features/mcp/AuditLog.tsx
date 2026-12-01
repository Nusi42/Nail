/**
 * The MCP audit log: every call an agent made, newest first, with its
 * outcome and, for a write, its Undo (R9, `./AuditUndo.tsx`). Pages with
 * "load more"; refreshes on demand. The plug-in activity view shows the
 * same log for one plug-in's writes (`pluginId`, ADR 0259): without the
 * client column, each call named by its operation.
 */
import { errorMessageIdOf } from "../../api/client";
import {
  PLUGIN_AUDIT_NAME_PREFIX,
  type McpAuditEntry,
  type McpClientId,
  type PluginId,
} from "../../api/generated";
import { useLocale, useT } from "../../i18n/I18nProvider";
import { useMcpAudit } from "./queries";
import { RefreshButton } from "../../widgets/RefreshButton";
import { AuditUndo } from "./AuditUndo";
import { formatAuditTime } from "./auditTime";

/** The call's name as the log shows it: a plug-in's without its `plugin:<id> ` prefix. */
export function callName(entry: McpAuditEntry, pluginId: PluginId | null): string {
  const prefix = pluginId === null ? null : `${PLUGIN_AUDIT_NAME_PREFIX}${pluginId} `;
  return prefix !== null && entry.name.startsWith(prefix)
    ? entry.name.slice(prefix.length)
    : entry.name;
}

function Row({ entry, pluginId }: { entry: McpAuditEntry; pluginId: PluginId | null }) {
  const t = useT();
  const locale = useLocale();
  const call = callName(entry, pluginId);
  return (
    <tr data-part="mcp-audit.row" data-outcome={entry.outcome} data-kind={entry.kind}>
      <td data-part="mcp-audit.time">{formatAuditTime(entry.at, locale)}</td>
      {pluginId === null && (
        <td data-part="mcp-audit.client">
          {entry.client_name === "" ? t("mcp-audit-unknown-client") : entry.client_name}
        </td>
      )}
      <td data-part="mcp-audit.call">
        <span data-part="mcp-audit.kind">{t(`mcp-audit-kind-${entry.kind}`)}</span>
        <span data-part="mcp-audit.name">{call}</span>
      </td>
      <td data-part="mcp-audit.outcome" data-outcome={entry.outcome}>
        {t(`mcp-audit-outcome-${entry.outcome}`)}
      </td>
      <td data-part="mcp-audit.detail">
        {entry.localized ? t(entry.localized.id, entry.localized.args) : (entry.detail ?? "")}
      </td>
      <td data-part="mcp-audit.undo-cell">
        <AuditUndo entry={entry} call={call} />
      </td>
    </tr>
  );
}

/**
 * The log of one client, of all clients when `clientId` is `null`, or of
 * one plug-in's writes (`plugin`: its id and name).
 */
export function AuditLog({
  clientId,
  plugin,
}: {
  clientId: McpClientId | null;
  plugin?: { id: PluginId; name: string };
}) {
  const t = useT();
  const pluginId = plugin?.id ?? null;
  const audit = useMcpAudit(clientId, pluginId);
  const entries = audit.data?.pages.flat() ?? [];
  return (
    <section
      data-part="mcp-audit"
      data-client={clientId ?? undefined}
      data-plugin={pluginId ?? undefined}
      aria-label={
        plugin === undefined
          ? t("mcp-audit-label")
          : t("mcp-audit-plugin-label", { plugin: plugin.name })
      }
      aria-busy={audit.isFetching}
    >
      <div data-part="mcp-audit.toolbar">
        <RefreshButton action="refresh-audit" refetch={audit.refetch} />
      </div>
      {audit.isError && (
        <div data-part="mcp-audit.error" role="alert">
          {t(errorMessageIdOf(audit.error))}
        </div>
      )}
      {audit.isSuccess && entries.length === 0 && (
        <div data-part="mcp-audit.empty">
          {t(pluginId === null ? "mcp-audit-empty" : "mcp-audit-plugin-empty")}
        </div>
      )}
      {entries.length > 0 && (
        <table data-part="mcp-audit.table">
          <thead data-part="mcp-audit.head">
            <tr>
              <th scope="col">{t("common-time")}</th>
              {pluginId === null && <th scope="col">{t("mcp-audit-client")}</th>}
              <th scope="col">{t("mcp-audit-call")}</th>
              <th scope="col">{t("common-result")}</th>
              <th scope="col">{t("mcp-audit-detail")}</th>
              <th scope="col">{t("common-undo")}</th>
            </tr>
          </thead>
          <tbody data-part="mcp-audit.body">
            {entries.map((entry) => (
              <Row key={entry.id} entry={entry} pluginId={pluginId} />
            ))}
          </tbody>
        </table>
      )}
      {audit.hasNextPage && (
        <button
          type="button"
          data-part="form.button"
          data-action="more-audit"
          disabled={audit.isFetchingNextPage}
          onClick={() => void audit.fetchNextPage()}
        >
          {t("mcp-audit-more")}
        </button>
      )}
    </section>
  );
}
