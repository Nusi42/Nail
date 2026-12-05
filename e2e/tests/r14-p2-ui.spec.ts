import { expect, test } from "@playwright/test";
import { enableContoso, FIXTURE_NOW } from "../support/exchange";
import { control, nailPerTest } from "../support/nail";
import { paletteShortcuts } from "../support/palette";
import {
  accountSectionNamed,
  DEMO_MULTI_CONVERSATIONS,
  openMail,
  sectionInbox,
} from "../support/views";
import { openMailAs } from "../support/windowTour";

/**
 * Wave R14 (ADR 0278), the UI follow-ups against `nail serve --seed
 * demo-multi`:
 *
 * - a key name is read for the viewer's keyboard: the palette shows the
 *   Meta chord as "Cmd" on macOS, in web mode too;
 * - the Focused Inbox switch of an Exchange account is kept across
 *   sessions (the UI state), not only for the page that switched it.
 */

const server = nailPerTest({ seed: "demo-multi" }, async (s) => {
  await control(s, "clock-set", { at: FIXTURE_NOW });
});

test("the palette names the Meta key Cmd for a Mac viewer", async ({ page }) => {
  await openMailAs(page, server.url, "macos");
  const keys = await paletteShortcuts(page, "select all in list", "Select all in list");
  await expect(keys).toHaveText(["Cmd+A", "Ctrl+A"]);
});

test("the Focused Inbox switch stays off after a reload", async ({ page }) => {
  await openMail(page, server.url, { rows: DEMO_MULTI_CONVERSATIONS });
  await enableContoso(page);
  const tabs = page.locator('[data-part="focused-tabs"]');
  const toggle = tabs.getByRole("switch", { name: "Focused Inbox" });
  await expect(toggle).toHaveAttribute("aria-checked", "true");
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-checked", "false");
  await expect(tabs.getByRole("button", { name: "Other", exact: true })).toHaveCount(0);

  // A new session of the same profile: the core kept the switch.
  await page.reload();
  await sectionInbox(accountSectionNamed(page, "Contoso")).click();
  await expect(toggle).toHaveAttribute("aria-checked", "false", { timeout: 15_000 });
  await expect(tabs.getByRole("button", { name: "Other", exact: true })).toHaveCount(0);
  await toggle.click();
  await expect(tabs.getByRole("button", { name: "Other", exact: true })).toBeVisible();
});
