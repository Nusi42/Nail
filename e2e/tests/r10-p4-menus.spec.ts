import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { nailPerTest } from "../support/nail";
import { installPlugin, packFiles } from "../support/plugins";
import {
  closeWindow,
  messageRows,
  openMail,
  railButton,
  runFromPalette,
  showView,
} from "../support/views";

/**
 * R10 (ADR 0264) menu infrastructure against `nail serve --seed demo`: a
 * plug-in's menu command appears in the menu's plug-in group without a
 * layout write and can be hidden; the menu editor (from the rail's View
 * menu, the command palette and Shift+right-click) hides and reorders
 * entries and writes only the differences to the default menu, so later
 * changes of the default still arrive; Reset to default.
 */

const server = nailPerTest({ seed: "demo" });

const ROW_MENU = "context:message-list.row";
const editor = (page: Page) => page.getByRole("dialog", { name: "Customize menus" });
const menuList = (dialog: Locator) => dialog.getByRole("list", { name: "Message list: a message" });

/** The user's layout.kdl ("" while there is none). */
function layoutFile(): string {
  const file = path.join(server.configDir, "layout.kdl");
  return existsSync(file) ? readFileSync(file, "utf8") : "";
}

/** The right-click menu of the "Welcome to Nail" row (with Shift: plus "Customize this menu…"). */
async function rowMenu(page: Page, shift = false): Promise<Locator> {
  const row = messageRows(page).filter({ hasText: "Welcome to Nail" });
  await row.click({ button: "right", ...(shift ? { modifiers: ["Shift"] } : {}) });
  // By its name: the pointer may rest on a submenu's item.
  const menu = page.getByRole("menu", { name: "Message actions" });
  await expect(menu).toBeVisible();
  return menu;
}

/** The names of a menu's own entries, in order. */
async function entryNames(menu: Locator): Promise<string[]> {
  const items = menu.locator(':scope > [role="menuitem"], :scope > * > [role="menuitem"]');
  return (await items.allInnerTexts()).map((t) => t.split("\n")[0]?.trim() ?? "");
}

test("a plug-in's menu command shows in the plug-in group without a layout write and can be hidden", async ({
  page,
}) => {
  const file = packFiles({
    manifest: {
      id: "peek",
      name: "Peek",
      version: "1.0.0",
      apiVersion: "1",
      main: "index.js",
      permissions: [],
      contributes: {
        commands: [{ id: "glance", title: "Glance at it", contexts: ["list"] }],
        placements: [{ menu: ROW_MENU, command: "glance" }],
      },
    },
    main: `export default {
      activate(ctx) {
        ctx.commands.register("glance", () => undefined);
      },
    };`,
  });
  await openMail(page, server.url);
  const before = layoutFile();
  await installPlugin(page, file, /^Peek 1\.0\.0$/);
  await showView(page, "Mail");
  // Installing wrote nothing into layout.kdl…
  expect(layoutFile()).toBe(before);
  expect(layoutFile()).not.toContain("plugin.peek");

  // …and the command is in the row's menu.
  let menu = await rowMenu(page);
  await expect(menu.getByRole("menuitem", { name: "Glance at it" })).toBeVisible();
  await page.keyboard.press("Escape");

  // Shift+right-click → Customize this menu… → hide it.
  menu = await rowMenu(page, true);
  const last = menu.getByRole("menuitem").last();
  await expect(last).toHaveText("Customize this menu…");
  await last.click();
  const dialog = editor(page);
  await expect(dialog.getByRole("combobox", { name: "Menu to change" })).toHaveValue(ROW_MENU);
  const plugins = dialog.getByRole("list", { name: "Plug-in commands" });
  // The box follows the layout once the core wrote it (no `uncheck()`: it checks at once).
  await plugins.getByRole("checkbox", { name: "Glance at it" }).click();
  await expect(plugins.getByRole("checkbox", { name: "Glance at it" })).not.toBeChecked();
  await expect.poll(layoutFile).toContain('hide "plugin.peek.glance"');
  await closeWindow(dialog);

  menu = await rowMenu(page);
  await expect(menu.getByRole("menuitem", { name: "Reply", exact: true })).toBeVisible();
  await expect(menu.getByRole("menuitem", { name: "Glance at it" })).toHaveCount(0);
});

test("the menu editor hides and reorders entries and writes only the differences", async ({
  page,
}) => {
  await openMail(page, server.url);
  // From the rail's View menu (right-click on a view's button).
  await railButton(page, "Mail").click({ button: "right" });
  await page.getByRole("menu").getByRole("menuitem", { name: "Customize menus…" }).click();
  const dialog = editor(page);
  const picker = dialog.getByRole("combobox", { name: "Menu to change" });
  await expect(picker).toHaveValue("");
  await picker.selectOption({ label: "Message list: a message" });
  const list = menuList(dialog);

  // Hide Forward; move Archive above Reply (keyboard, then the arrows).
  await list.getByRole("checkbox", { name: "Forward" }).click();
  await expect(list.getByRole("checkbox", { name: "Forward" })).not.toBeChecked();
  const archive = list.getByRole("checkbox", { name: "Archive", exact: true });
  // Its row among all rows: a move passes an item or a separator (into the
  // group before), so the row moves up with every step.
  const archiveIndex = () =>
    list
      .locator('[data-part="menu-editor.row"]')
      .evaluateAll((rows) =>
        rows.findIndex(
          (r) => r.querySelector("input")?.getAttribute("data-key") === '["mail.archive",[]]',
        ),
      );
  await archive.focus();
  let at = await archiveIndex();
  await page.keyboard.press("Control+ArrowUp");
  await expect.poll(archiveIndex).toBeLessThan(at);
  await expect(archive).toBeFocused();
  // Then with the arrows, up to the top (each move is one write).
  while ((at = await archiveIndex()) > 0) {
    await list.getByRole("button", { name: "Move “Archive” up" }).click();
    await expect.poll(archiveIndex).toBeLessThan(at);
  }
  await expect(dialog.getByRole("status")).toHaveText("Moved.");

  // The menu follows at once.
  let menu = await rowMenu(page);
  const names = await entryNames(menu);
  expect(names.slice(0, 3)).toEqual(["Archive", "Reply", "Reply all"]);
  expect(names).not.toContain("Forward");
  await page.keyboard.press("Escape");

  // Only the differences are in layout.kdl: the default's other entries
  // (and so its later changes) still come from the defaults.
  const written = layoutFile();
  expect(written).toContain(`menu "${ROW_MENU}" extends="default"`);
  expect(written).toContain('hide "mail.forward"');
  expect(written).toMatch(/move "mail\.archive" (before|after)=/);
  expect(written).not.toContain('item "mail.reply-all"');
  expect(written).not.toContain('item "list.select-all"');

  // Reset to default brings everything back.
  await dialog.getByRole("button", { name: "Reset to default" }).click();
  await expect(list.getByRole("checkbox", { name: "Forward" })).toBeChecked();
  await expect.poll(layoutFile).not.toContain(`menu "${ROW_MENU}"`);
  menu = await rowMenu(page);
  expect((await entryNames(menu)).slice(0, 3)).toEqual(["Reply", "Reply all", "Forward"]);
});

test("Customize menus… is in the command palette and starts with a menu picker", async ({
  page,
}) => {
  await openMail(page, server.url);
  await runFromPalette(page, "customize menus", "Customize menus…");
  const dialog = editor(page);
  await expect(dialog.getByRole("combobox", { name: "Menu to change" })).toHaveValue("");
  await expect(dialog.getByRole("checkbox")).toHaveCount(0);
  await dialog
    .getByRole("combobox", { name: "Menu to change" })
    .selectOption({ label: "Folder pane" });
  await expect(dialog.getByRole("checkbox", { name: "Check for new mail" })).toBeChecked();
  await closeWindow(dialog);
});
