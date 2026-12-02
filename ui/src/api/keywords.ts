/**
 * IMAP system and client keywords are never tags (R11, ADR 0269): the port
 * of `nail_api::keywords` for the mock core and the UI's own checks. The
 * list is generated (`SYSTEM_KEYWORDS`); the rule (ASCII case-insensitive)
 * is pinned by the ts-vectors file `keywords.json`.
 */
import { SYSTEM_KEYWORDS } from "./generated";

const SYSTEM = new Set(SYSTEM_KEYWORDS.map((keyword) => asciiLower(keyword)));

/** Lower-cases ASCII letters only (IMAP compares keywords this way). */
function asciiLower(text: string): string {
  return text.replace(/[A-Z]/g, (c) => c.toLowerCase());
}

/** Whether `keyword` is a system or client keyword (never a tag). */
export function isSystemKeyword(keyword: string): boolean {
  return SYSTEM.has(asciiLower(keyword));
}

/** The tags among `keywords`: everything but the system keywords, in order. */
export function userTags(keywords: readonly string[]): string[] {
  return keywords.filter((keyword) => !isSystemKeyword(keyword));
}
