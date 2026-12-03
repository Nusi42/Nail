import { expect, test, type Page } from "@playwright/test";
import { control, nailPerTest } from "../support/nail";
import { messageRows } from "../support/views";

/**
 * R12 (ADR 0272): HTML mail prints as the reader shows it, in web mode
 * through the browser's print of the print-only document. The print view
 * renders the core's self-contained print body in a shadow root: the
 * inline (`cid:`) image and, once the sender is allowed and the job asks
 * for remote images, the remote logo embedded as `data:` URLs (fetched by
 * the core's proxy), the private host's image left out, nothing active.
 */

const server = nailPerTest({ seed: "demo-multi" });

interface RemoteHosts {
  images: string;
  private: string;
  requests: string[];
}

/** What the page looked like when it asked the browser to print. */
interface PrintedPage {
  appHidden: boolean;
  text: string;
  images: { alt: string; src: string; width: number }[];
  scripts: number;
  leftOut: string | null;
}

const GIF_1X1 = "R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";

/** Records the page at `window.print()` instead of opening the browser's dialog. */
async function recordPrinting(page: Page): Promise<void> {
  await page.addInitScript(() => {
    window.print = () => {
      const view = document.querySelector<HTMLElement>('[data-part="print"]');
      const root = view?.querySelector('[data-part="print.html"]')?.shadowRoot ?? null;
      const printed = {
        appHidden: [...document.body.children]
          .filter((el) => el !== view)
          .every((el) => getComputedStyle(el).display === "none"),
        text: root?.textContent ?? "",
        images: [...(root?.querySelectorAll("img") ?? [])].map((img) => ({
          alt: img.alt,
          src: img.getAttribute("src") ?? "",
          width: img.naturalWidth,
        })),
        scripts: root?.querySelectorAll("script").length ?? -1,
        leftOut: view?.querySelector('[data-part="print.left-out"]')?.textContent ?? null,
      };
      Object.assign(window, { nailPrinted: printed });
    };
  });
}

test("HTML mail prints with its inline and allowed remote images in web mode", async ({ page }) => {
  const hosts = await control<RemoteHosts>(server, "remote-content");
  const raw = [
    "From: Garden Shop <news@shop.example>",
    "To: ada@work.example",
    "Subject: Bench in the catalogue",
    "Message-ID: <bench-print@shop.example>",
    "Date: Tue, 29 Sep 2026 09:00:00 +0000",
    "MIME-Version: 1.0",
    'Content-Type: multipart/related; boundary="rel"',
    "",
    "--rel",
    "Content-Type: text/html; charset=utf-8",
    "",
    `<p>Our new bench <img alt="Bench" src="cid:bench@shop.example"></p>` +
      `<p><img alt="logo" src="${hosts.images}/logo.png"><img alt="inside" src="${hosts.private}/pixel.png"></p>`,
    "--rel",
    "Content-Type: image/gif",
    "Content-ID: <bench@shop.example>",
    "Content-Transfer-Encoding: base64",
    "",
    GIF_1X1,
    "--rel--",
    "",
  ].join("\r\n");
  await control(server, "imap-deliver", { raw });
  await recordPrinting(page);
  await page.goto(server.url);
  const row = messageRows(page).filter({ hasText: "Bench in the catalogue" });
  await expect(row).toBeVisible({ timeout: 20_000 });
  await row.click();
  const bar = page.getByRole("region", { name: "Remote content" });
  await bar.getByRole("button", { name: "Always load from news@shop.example" }).click();
  await expect(bar).toContainText("because you allowed news@shop.example");

  await page.keyboard.press("Control+p");
  const dialog = page.getByRole("dialog", { name: "Print" });
  await expect(dialog).toBeVisible();
  await dialog.getByLabel("Load remote images").check();
  // As the browser prints: print media only, where the app (the dialog
  // too) is hidden, so the button is clicked by event.
  const print = await dialog.getByRole("button", { name: "Print" }).elementHandle();
  await page.emulateMedia({ media: "print" });
  await print.dispatchEvent("click");

  await page.waitForFunction(() => "nailPrinted" in window);
  const result = await page.evaluate(
    () => (window as unknown as { nailPrinted: PrintedPage }).nailPrinted,
  );
  expect(result.appHidden).toBe(true);
  expect(result.text).toContain("Our new bench");
  expect(result.scripts).toBe(0);
  const byAlt = Object.fromEntries(result.images.map((i) => [i.alt, i]));
  // Embedded and decoded before printing: the inline GIF and the proxied logo.
  expect(byAlt.Bench?.src).toMatch(/^data:image\/gif;base64,/);
  expect(byAlt.Bench?.width).toBe(1);
  expect(byAlt.logo?.src).toMatch(/^data:image\/png;base64,/);
  expect(byAlt.logo?.width).toBe(1);
  // The private host stays refused and is counted as left out.
  expect(byAlt.inside?.src ?? "").toBe("");
  expect(result.leftOut).toBe("One image or remote resource was not printed.");
  for (const image of result.images) {
    expect(image.src).not.toContain(hosts.images);
    expect(image.src).not.toContain("proxy");
  }
  const requested = await control<RemoteHosts>(server, "remote-content");
  expect(requested.requests).toContain("/logo.png");
  // After printing the view closes again.
  await expect(page.locator('[data-part="print"]')).toBeHidden();
});
