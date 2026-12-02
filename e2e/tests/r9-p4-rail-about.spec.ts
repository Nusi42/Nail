import { expect, test, type Locator, type Page } from "@playwright/test";
import { HIGH_CONTRAST_THEME } from "../../ui/src/api/generated/constants";
import { nailPerTest } from "../support/nail";
import { rpcOk } from "../support/remote";
import { openMail, openSettings, rail, railButton, showView } from "../support/views";

/**
 * R9 (About window, account menu, rail) against `nail serve --seed demo`:
 * the rail's hover, pressed and selected states with the hand cursor, one
 * Tab stop, the app's tooltip, the fixed divider that is gone, the account
 * button and its menu of accounts and Nail, About Nail in web mode (from
 * the account menu, F1, the rail's right-click menu and Settings → General
 * → About Nail), High contrast and forced colours.
 */

const server = nailPerTest({ seed: "demo" });

const accountButton = (page: Page) =>
  rail(page).getByRole("button", { name: / — accounts and Nail$/ });
const accountMenu = (page: Page) => page.getByRole("menu", { name: "Accounts and Nail" });
const aboutDialog = (page: Page) => page.getByRole("dialog", { name: "About Nail" });

/** A computed style property of `locator` (optionally of its `::before`). */
async function style(locator: Locator, property: string, pseudo?: "::before"): Promise<string> {
  return locator.evaluate(
    (el, [name, before]) => getComputedStyle(el, before ?? null).getPropertyValue(name),
    [property, pseudo] as const,
  );
}

test("rail buttons show hover, pressed and selected states with the hand", async ({ page }) => {
  await openMail(page, server.url);
  const calendar = railButton(page, "Calendar");
  const mail = railButton(page, "Mail");
  // Away from the rail first, so no button is hovered.
  await page.mouse.move(800, 400);
  const resting = await style(calendar, "background-color");
  await calendar.hover();
  await expect.poll(() => style(calendar, "background-color")).not.toBe(resting);
  const hovered = await style(calendar, "background-color");
  expect(await style(calendar, "cursor")).toBe("pointer");
  expect(await style(accountButton(page), "cursor")).toBe("pointer");
  // Pressed: another fill while the button is down.
  await page.mouse.down();
  await expect.poll(() => style(calendar, "background-color")).not.toBe(hovered);
  await page.mouse.up();
  // The selected view: the soft accent and a 3 × 16 px pill on the rail's edge.
  await expect(calendar).toHaveAttribute("aria-current", "page");
  expect(await style(mail, "content", "::before")).toBe("none");
  expect(await style(calendar, "width", "::before")).toBe("3px");
  expect(await style(calendar, "height", "::before")).toBe("16px");
  const pill = await calendar.evaluate((el) => {
    const rail = el.closest('[data-part="nav-rail"]')?.getBoundingClientRect();
    const button = el.getBoundingClientRect();
    return {
      railLeft: rail?.left ?? -1,
      offset: Number.parseFloat(getComputedStyle(el, "::before").left) + button.left,
    };
  });
  // On the rail's edge (sub-pixel rounding aside).
  expect(Math.abs(pill.offset - pill.railLeft)).toBeLessThanOrEqual(1);
});

test("the rail is one Tab stop with the app's tooltip and no title", async ({ page }) => {
  await openMail(page, server.url);
  await showView(page, "Contacts");
  const buttons = rail(page).getByRole("button");
  const stops = await buttons.evaluateAll((els) =>
    els
      .filter((el) => (el as HTMLElement).tabIndex === 0)
      .map((el) => el.getAttribute("aria-label")),
  );
  expect(stops).toEqual(["Contacts"]);
  expect(
    await buttons.evaluateAll((els) => els.filter((el) => el.hasAttribute("title")).length),
  ).toBe(0);
  // The shortcut is the description; the tooltip shows on hover beside the rail.
  const calendar = railButton(page, "Calendar");
  await expect(calendar).toHaveAccessibleDescription("Ctrl+2");
  await calendar.hover();
  const tooltip = rail(page).locator('[data-part="nav-rail.tooltip"]');
  await expect(tooltip).toBeVisible();
  await expect(tooltip).toContainText("Calendar");
  await expect(tooltip.locator('[data-part="nav-rail.tooltip.shortcut"]')).toHaveText("Ctrl+2");
  const [tip, button] = await Promise.all([tooltip.boundingBox(), calendar.boundingBox()]);
  expect((tip?.x ?? 0) >= (button?.x ?? 0) + (button?.width ?? 0)).toBe(true);
  // And on keyboard focus; Escape hides it.
  await page.mouse.move(800, 400);
  await expect(tooltip).toBeHidden();
  await railButton(page, "Contacts").focus();
  await page.keyboard.press("ArrowDown");
  await expect(railButton(page, "Tasks")).toBeFocused();
  await expect(tooltip).toContainText("Tasks");
  await page.keyboard.press("Escape");
  await expect(tooltip).toBeHidden();
});

test("the fixed split between the rail and the views draws no divider", async ({ page }) => {
  await openMail(page, server.url);
  const shell = page.locator('[data-node-id="shell"]');
  await expect(shell.locator(':scope > [data-part="split.pane"]')).toHaveCount(2);
  await expect(shell.locator(':scope > [data-part="split.divider"]')).toHaveCount(0);
  // The mail panes still have theirs.
  await expect(page.locator('[data-node-id="panes"] > [data-part="split.divider"]')).toHaveCount(2);
});

test("the account menu holds the accounts and Nail; About shows the server's facts", async ({
  page,
  browserName,
}) => {
  if (browserName === "chromium") {
    await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
  }
  await openMail(page, server.url);
  const button = accountButton(page);
  // Same box as the other buttons.
  const [account, mail] = await Promise.all([
    button.boundingBox(),
    railButton(page, "Mail").boundingBox(),
  ]);
  expect(account?.width).toBe(mail?.width);
  expect(account?.height).toBe(mail?.height);
  await button.click();
  const menu = accountMenu(page);
  await expect(menu).toBeVisible();
  await expect(menu.getByRole("menuitemradio").first()).toBeVisible();
  const items = await menu.getByRole("menuitem").allTextContents();
  expect(items.map((t) => t.replace(/\s+/g, " ").trim())).toEqual([
    expect.stringMatching(/^Accounts…/),
    expect.stringMatching(/^Add account/),
    expect.stringMatching(/^What’s new/),
    expect.stringMatching(/^About Nail/),
  ]);
  // No updater in web mode.
  await expect(menu.getByRole("menuitem", { name: /Check for updates/ })).toHaveCount(0);
  await menu.getByRole("menuitem", { name: /^About Nail/ }).click();

  const about = aboutDialog(page);
  await expect(about).toBeVisible();
  await expect(about).toContainText(/Version \d+\.\d+\.\d+/);
  await expect(about.locator('[data-fact="host"] dd')).toHaveText("Web");
  await expect(about.locator('[data-fact="licence"] dd')).toHaveText("AGPL-3.0-or-later");
  await expect(about.locator('[data-fact="build"]')).toBeVisible();
  await expect(about.locator('[data-fact="os"] dd')).not.toHaveText("");
  await expect(about.locator('[data-fact="installer"]')).toHaveAttribute(
    "data-state",
    "desktop-only",
  );
  // Without a built-in licence list (nail serve in tests), every build links
  // the version's release page, development builds included (ADR 0269).
  await expect(about.getByRole("link", { name: "Third-party licences" })).toHaveAttribute(
    "href",
    /\/releases\/tag\/v/,
  );
  const footer = about.locator('[data-part="dialog.footer"]');
  await footer.getByRole("button", { name: "Copy details" }).click();
  await expect(about.locator('[data-part="about-nail.copy-status"]')).toHaveText("Copied");
  if (browserName === "chromium") {
    const text = await page.evaluate(() => navigator.clipboard.readText());
    expect(text).toMatch(/^Nail Version /);
    expect(text).toContain("Licence: AGPL-3.0-or-later");
  }
  await footer.getByRole("button", { name: "Close" }).click();
  await expect(about).toBeHidden();
});

test("About Nail opens from F1, the rail's right-click menu and the settings", async ({ page }) => {
  await openMail(page, server.url);
  await page.keyboard.press("F1");
  await expect(aboutDialog(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(aboutDialog(page)).toBeHidden();

  // Between the buttons (the spacer above the command palette).
  const box = await rail(page).boundingBox();
  await rail(page).click({
    button: "right",
    position: { x: 4, y: Math.round((box?.height ?? 600) / 2) },
  });
  const menu = page.getByRole("menu");
  await menu.getByRole("menuitem", { name: /^About Nail/ }).click();
  await expect(aboutDialog(page)).toBeVisible();
  await page.keyboard.press("Escape");

  // A right-click on the account button opens its own menu, not the rail's.
  await accountButton(page).click({ button: "right" });
  await expect(accountMenu(page)).toBeVisible();
  await page.keyboard.press("Escape");

  const view = await openSettings(page, "About Nail");
  const section = view.locator('[data-part="about-nail.page"]');
  await expect(section).toContainText(/Version \d+\.\d+\.\d+/);
  await expect(section.getByRole("button", { name: "Copy details" })).toBeVisible();
});

test("High contrast: the hover has a border and the All accounts avatar stands out", async ({
  page,
}) => {
  await rpcOk(server, { type: "SetTheme", theme_id: HIGH_CONTRAST_THEME }, "Themes");
  await page.goto(server.url);
  await expect(rail(page)).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("data-nail-mode", "high-contrast");
  const avatar = accountButton(page).locator('[data-part="avatar"]');
  await expect(avatar).toBeVisible();
  // A ring in High contrast, so the disk shows on the black rail.
  expect(await style(avatar, "box-shadow")).toMatch(/rgb\(255, 255, 255\)/);
  const calendar = railButton(page, "Calendar");
  await page.mouse.move(800, 400);
  await calendar.hover();
  await expect.poll(() => style(calendar, "box-shadow")).toMatch(/rgb\(255, 255, 255\)/);
});

test("High contrast: About Nail shows everything down to its links at its default size", async ({
  page,
}) => {
  await rpcOk(server, { type: "SetTheme", theme_id: HIGH_CONTRAST_THEME }, "Themes");
  await page.setViewportSize({ width: 1366, height: 800 });
  await openMail(page, server.url);
  await expect(page.locator("html")).toHaveAttribute("data-nail-mode", "high-contrast");
  await page.keyboard.press("F1");
  const about = aboutDialog(page);
  await expect(about.getByText(/Version \d+\.\d+\.\d+/).first()).toBeVisible();
  // Headless Chromium draws no scrollbars: content below the fold would look
  // like the end of the window.
  const body = about.locator('[data-part="about-nail"]');
  const fits = () => body.evaluate((el) => el.scrollHeight <= el.clientHeight);
  await expect.poll(fits).toBe(true);
  await expect(about.getByText("Third-party licences", { exact: true })).toBeInViewport({
    ratio: 1,
  });
});

test("forced colours keep the selected pill and a hover outline", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium", "forced-colors emulation is Chromium's");
  await page.emulateMedia({ forcedColors: "active" });
  await openMail(page, server.url);
  const mail = railButton(page, "Mail");
  await expect(mail).toHaveAttribute("aria-current", "page");
  expect(await style(mail, "forced-color-adjust", "::before")).toBe("none");
  expect(await style(mail, "background-color", "::before")).not.toBe("rgba(0, 0, 0, 0)");
  const calendar = railButton(page, "Calendar");
  await calendar.hover();
  await expect.poll(() => style(calendar, "outline-style")).toBe("solid");
});
