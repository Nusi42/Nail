/**
 * IMAP system and client keywords are never tags (R11, ADR 0269): the port
 * of `nail_api::keywords` for the mock core and the UI's own checks. The
 * list and the prefixes (R12, ADR 0272: the snooze wake time) are generated
 * (`SYSTEM_KEYWORDS`, `SYSTEM_KEYWORD_PREFIXES`); the rule (ASCII
 * case-insensitive) is pinned by the ts-vectors file `keywords.json`.
 */
import { SYSTEM_KEYWORD_PREFIXES, SYSTEM_KEYWORDS } from "./generated";

const SYSTEM = new Set(SYSTEM_KEYWORDS.map((keyword) => asciiLower(keyword)));
const PREFIXES = SYSTEM_KEYWORD_PREFIXES.map((prefix) => asciiLower(prefix));

/** Lower-cases ASCII letters only (IMAP compares keywords this way). */
function asciiLower(text: string): string {
  return text.replace(/[A-Z]/g, (c) => c.toLowerCase());
}

/** Whether `keyword` is a system or client keyword (never a tag). */
export function isSystemKeyword(keyword: string): boolean {
  const lower = asciiLower(keyword);
  return SYSTEM.has(lower) || PREFIXES.some((prefix) => lower.startsWith(prefix));
}

/** The tags among `keywords`: everything but the system keywords, in order. */
export function userTags(keywords: readonly string[]): string[] {
  return keywords.filter((keyword) => !isSystemKeyword(keyword));
}
