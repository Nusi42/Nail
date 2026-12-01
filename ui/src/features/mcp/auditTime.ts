/** The times of the MCP activity log. */
import { SHORT_DATE_TIME_SECONDS, formatDateTime } from "../../i18n/format";

/** A date-time for the log (the raw string when it does not parse). */
export function formatAuditTime(iso: string, locale: string): string {
  return formatDateTime(iso, locale, SHORT_DATE_TIME_SECONDS);
}
