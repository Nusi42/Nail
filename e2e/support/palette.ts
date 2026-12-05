/**
 * The command palette in end-to-end tests (R13, R14): the key chips of
 * one of its rows.
 */
import type { Locator, Page } from "@playwright/test";
import { openPalette } from "./views";

/**
 * Opens the palette (Ctrl+K), searches `query` and returns the shortcut
 * chips of the row whose text starts with `name`.
 */
export async function paletteShortcuts(page: Page, query: string, name: string): Promise<Locator> {
  const palette = await openPalette(page, query);
  const row = palette.getByRole("option").filter({ hasText: new RegExp(`^${name}`) });
  return row.locator('[data-part="palette.shortcut"]');
}
