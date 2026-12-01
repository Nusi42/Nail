/**
 * Feature slot of R9 (contract ADR 0259): undo of what agents, plug-ins and
 * calendar edits changed — the shared pieces the MCP activity log
 * (`../mcp`), the plug-in activity view (`../plugins`), the mail window's
 * notice of an agent's mail change (`AgentChangedMail`) and the Undo
 * notices of calendar, contact and task changes (`UndoPimChange`) build on.
 *
 * Contributions: none yet (the slot is registered so its package adds
 * widgets, actions, events and effects here without touching the central
 * registry). Texts: `locales/{en,de}/undo.ftl` (the core's in
 * `core-undo.ftl`). The central registry (`../registry.ts`) merges these
 * exports into the app; see `../README.md`.
 */
import type { Feature } from "../types";

/** Layout widget kinds → components. */
export const widgets: Feature["widgets"] = {};

/** Action ids → handlers. */
export const actions: Feature["actions"] = {};
