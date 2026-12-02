/** axe in the end-to-end tests (`@axe-core/playwright`). */
import AxeBuilder from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import { SWEEP_STEP_DEADLINE, withOwnBudget } from "./budget";

/**
 * Every axe violation on the page (or in the part `include` selects),
 * whatever its impact. The composer's preview frame is left out: it shows
 * the outgoing mail in a sandbox without scripts that axe cannot enter. A
 * scan has its own budget (`withOwnBudget`): the window sweeps run a
 * hundred and more of them.
 */
export async function axeViolations(page: Page, include?: string) {
  const builder = new AxeBuilder({ page }).exclude('[data-part="composer.preview.frame"]');
  const scoped = include === undefined ? builder : builder.include(include);
  const results = await withOwnBudget(
    { what: "an axe scan", deadlineMs: SWEEP_STEP_DEADLINE },
    () => scoped.analyze(),
  );
  return results.violations.map((v) => ({
    id: v.id,
    impact: v.impact,
    help: v.help,
    targets: v.nodes.map((n) => n.target.join(" ")),
  }));
}
