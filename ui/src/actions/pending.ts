/**
 * Actions the layout names before their feature implements them (R10, ADR
 * 0264): the contract registers each id once, disabled (menus and toolbars
 * leave them out, keys do nothing), so the layout, the palette and the
 * tests know the ids while the packages build them. A package replaces its
 * ids' entries with real handlers.
 */
import type { ActionHandler } from "./registry";

/** A disabled handler for every id. */
export function pendingActions(ids: readonly string[]): Record<string, ActionHandler> {
  const handler: ActionHandler = {
    run: () => undefined,
    enabled: () => false,
  };
  return Object.fromEntries(ids.map((id) => [id, handler]));
}
