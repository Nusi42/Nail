import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { expectWindowsInBackground, desktopTests, desktopPerTest } from "../support/desktop";
import { tempDir } from "../support/nail";
import { READER_SUBJECT, messageRows } from "../support/views";

/**
 * M4c WP125 on the real desktop app (ADR 0099): "Save as PDF" of a message
 * writes a PDF file through the shell — a hidden window loads the print
 * view (`#/print/<job>`), waits for its ready signal and prints it with
 * WebView2's PrintToPdf.
 *
 * R12 (ADR 0272): HTML mail prints as the reader shows it. The hidden
 * window renders the core's self-contained print body in a shadow root and
 * reports ready only once its images decoded, so the PDF holds the inline
 * image (an image XObject), which a text-only mail's PDF does not.
 *
 * Needs Windows with the WebView2 runtime and `npm run build:desktop`. In
 * CI it runs only with `NAIL_E2E_DESKTOP=1`; locally it always runs.
 */

desktopTests();

const launch = desktopPerTest();

/**
 * Opens the message `subject`, saves it as the PDF file `name` and waits
 * until it is written; returns the print dialog, the target and its bytes.
 */
async function savePdf(
  page: Page,
  subject: string,
  name: string,
): Promise<{ dialog: Locator; target: string; pdf: Buffer }> {
  await messageRows(page).filter({ hasText: subject }).click();
  await expect(page.locator(READER_SUBJECT)).toContainText(subject);
  await page.keyboard.press("Control+p");
  const dialog = page.getByRole("dialog", { name: "Print" });
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: "Save as PDF…" }).click();
  const target = path.join(tempDir("pdf"), name);
  await dialog.getByLabel("PDF file").fill(target);
  await dialog.getByRole("button", { name: "Save PDF" }).click();
  await expect(dialog.getByText(/^Saved to /)).toBeVisible({ timeout: 120_000 });
  expect(existsSync(target)).toBe(true);
  const pdf = readFileSync(target);
  expect(pdf.subarray(0, 5).toString("latin1")).toBe("%PDF-");
  return { dialog, target, pdf };
}

/** Whether a PDF holds an image (an image XObject). */
function hasImage(pdf: Buffer): boolean {
  return /\/Subtype\s*\/Image/.test(pdf.toString("latin1"));
}

test("print to PDF writes a PDF file of the message", async () => {
  const { browser, page } = await launch();
  const { dialog, target, pdf } = await savePdf(page, "Welcome to Nail", "welcome.pdf");
  expect(pdf.length).toBeGreaterThan(1000);
  expect(hasImage(pdf)).toBe(false);
  // The hidden print window is gone again.
  await expect.poll(() => browser.contexts().flatMap((c) => c.pages()).length).toBe(1);
  await expectWindowsInBackground(page);
  // The PDF went through a temporary file next to the target.
  expect(existsSync(`${target}.nail-part`)).toBe(false);

  // Post-M4c: a typed path never replaces an existing file — only the
  // Save dialog's confirmation (`overwrite`) would.
  // R6: a saved PDF shows one Done in the footer.
  await dialog.getByRole("button", { name: "Done" }).click();
  await expect(dialog).toBeHidden();
  await page.keyboard.press("Control+p");
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: "Save as PDF…" }).click();
  await dialog.getByLabel("PDF file").fill(target);
  await dialog.getByRole("button", { name: "Save PDF" }).click();
  await expect(dialog.getByRole("alert")).toHaveText(
    "The target exists. Choose another name or allow replacing it.",
  );
  expect(readFileSync(target).equals(pdf)).toBe(true);
});

test("print to PDF writes HTML mail with its inline image", async () => {
  const { page } = await launch();
  const { pdf } = await savePdf(page, "Photo of the new lab bench", "bench.pdf");
  expect(hasImage(pdf)).toBe(true);
});
