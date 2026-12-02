/**
 * R10 (ADR 0264) in the UI: the plug-ins' commands appear in a menu's
 * `slot "plugins"` without a layout write and can be hidden; Shift+right-
 * click appends "Customize this menu…", which opens the menu editor; the
 * editor hides, shows and moves entries (checkbox, arrows, Ctrl+arrow keys,
 * drag and drop), undoes and resets — each change one `UpdateLayout` patch
 * the mock core applies and announces (`ConfigChanged`), like the core.
 */
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useEffect, useState, type ReactNode } from "react";
import type { LayoutPatch, MenuItem, ResolvedLayout } from "../../api/generated";
import { normalizeLayout } from "../../api/normalize";
import { useLayoutConfig } from "../../layout/LayoutContext";
import { WindowLayer } from "../../layout/WindowLayer";
import { applyEditHistory } from "../../state/editHistory";
import { createEnv, Providers, stubElementSizesEachTest, type Env } from "../../test/harness";
import { must } from "../../test/must";
import { ContextMenuHost } from "./ContextMenuHost";
import { MENU_CUSTOMIZE_ACTION, MENU_EDITOR_KIND, menuEditorStoreFor } from "./customize";
import { menuTokens, wishOf } from "./editorModel";
import { actions } from "./index";
import { pluginWith } from "./testUtil";

stubElementSizesEachTest();

const MENU = "context:folder-tree";

/**
 * The providers on the layout the mock core announces (`ConfigChanged`),
 * the history it pushes and the window layer, like the app shell.
 */
function Shell({ env, children }: { env: Env; children: ReactNode }) {
  const [announced, announce] = useState<ResolvedLayout>(() => env.transport.data.layout);
  useEffect(() => {
    const stop = env.client.subscribe((event) => {
      switch (event.type) {
        case "ConfigChanged":
          announce(normalizeLayout(event.layout));
          break;
        case "EditHistoryChanged":
          applyEditHistory(env.queryClient, event.history);
          break;
        default:
          break;
      }
    });
    return stop;
  }, [env]);
  return (
    <Providers env={env} layout={announced}>
      {children}
      <LayerOfWindows />
    </Providers>
  );
}

function LayerOfWindows() {
  const layout = useLayoutConfig();
  return <WindowLayer layout={layout} />;
}

/** The folder pane's menu target, the menu host and the windows; plug-ins installed in the mock. */
function renderPane(plugins = [pluginWith("peek", "Peek", ["look"], { menu: MENU })]) {
  const env = createEnv({ state: { activeAccountId: "acc-personal" } });
  env.transport.data.features.plugins.plugins.push(...plugins);
  render(
    <Shell env={env}>
      <div data-part="folder-tree">pane</div>
      <ContextMenuHost />
    </Shell>,
  );
  return env;
}

const patches = (env: Env): LayoutPatch[] =>
  env.transport.data.features.customization.layoutPatches;
const pane = () => screen.getByText("pane");
const menuItems = (env: Env): MenuItem[] => env.transport.data.layout.menus[MENU] ?? [];
const order = (env: Env) => wishOf(menuTokens(menuItems(env))).order.map((r) => r.action);
/** The menu's items with its fixed entries (separators, slot) as `|`. */
const groups = (env: Env) =>
  menuTokens(menuItems(env))
    .map((t) => (t.kind === "item" ? t.ref.action : "|"))
    .join(" ");

async function rightClick(shiftKey = false): Promise<HTMLElement> {
  fireEvent.contextMenu(pane(), { clientX: 20, clientY: 30, button: 2, shiftKey });
  return screen.findByRole("menu");
}

async function editor(): Promise<HTMLElement> {
  return screen.findByRole("dialog", { name: "Customize menus" });
}

describe("plug-in commands in menus", () => {
  it("appear in the slot without a layout write, follow the enabled state and can be hidden", async () => {
    const env = renderPane();
    const menu = await rightClick();
    expect(await within(menu).findByRole("menuitem", { name: "Peek look" })).toBeTruthy();
    expect(patches(env)).toEqual([]);
    fireEvent.keyDown(menu, { key: "Escape" });

    // Turned off: gone.
    const plugin = must(env.transport.data.features.plugins.plugins[0]);
    plugin.enabled = false;
    plugin.state = "disabled";
    await act(async () => {
      await env.queryClient.invalidateQueries({ queryKey: ["plugins"] });
    });
    const again = await rightClick();
    await waitFor(() => {
      expect(within(again).queryByRole("menuitem", { name: "Peek look" })).toBeNull();
    });
  });

  it("are hidden from the editor and shown again", async () => {
    const env = renderPane();
    act(() => {
      menuEditorStoreFor(env.store).getState().choose(MENU);
      env.store.getState().openWindow(MENU_EDITOR_KIND);
    });
    const dialog = await editor();
    const plugins = await within(dialog).findByRole("list", { name: "Plug-in commands" });
    const box = within(plugins).getByRole("checkbox", { name: "Peek look" });
    expect(box).toBeChecked();
    await userEvent.click(box);
    await waitFor(() => {
      expect(within(plugins).getByRole("checkbox", { name: "Peek look" })).not.toBeChecked();
    });
    expect(patches(env).at(-1)).toEqual({
      op: "customize-menu",
      menu: MENU,
      order: ["sync.now", "mail.compose", "account.add"].map((action) => ({ action, args: [] })),
      fixed_before: [0, 0, 1],
      hide: [{ action: "plugin.peek.look", args: [] }],
    });
    const menu = await rightClick();
    await within(menu).findByRole("menuitem", { name: "Check for new mail" });
    expect(within(menu).queryByRole("menuitem", { name: "Peek look" })).toBeNull();
    fireEvent.keyDown(menu, { key: "Escape" });

    await userEvent.click(within(plugins).getByRole("checkbox", { name: "Peek look" }));
    await waitFor(() => {
      expect(within(plugins).getByRole("checkbox", { name: "Peek look" })).toBeChecked();
    });
    expect(patches(env).at(-1)).toMatchObject({ hide: [] });
  });
});

describe("the menu editor", () => {
  it("opens from Shift+right-click on the menu it was opened on", async () => {
    const env = renderPane([]);
    const plain = await rightClick();
    expect(within(plain).queryByRole("menuitem", { name: "Customize this menu…" })).toBeNull();
    fireEvent.keyDown(plain, { key: "Escape" });

    const menu = await rightClick(true);
    const entries = within(menu).getAllByRole("menuitem");
    expect(entries.at(-1)).toHaveAccessibleName("Customize this menu…");
    await userEvent.click(must(entries.at(-1)));
    const dialog = await editor();
    expect(within(dialog).getByRole("combobox", { name: "Menu to change" })).toHaveDisplayValue(
      "Folder pane",
    );
    expect(menuEditorStoreFor(env.store).getState().menu).toBe(MENU);
    expect(within(dialog).getByRole("list", { name: "Folder pane" })).toBeTruthy();
    expect(
      within(dialog).getByText("No plug-in adds commands to this menu.", { exact: false }),
    ).toBeTruthy();
  });

  it("starts with a menu picker without an argument", async () => {
    const env = renderPane([]);
    act(() => {
      void must(actions[MENU_CUSTOMIZE_ACTION]).run(
        { store: env.store } as Parameters<NonNullable<(typeof actions)[string]>["run"]>[0],
        [],
      );
    });
    const dialog = await editor();
    const picker = within(dialog).getByRole("combobox", { name: "Menu to change" });
    expect(picker).toHaveDisplayValue("Choose a menu…");
    expect(within(dialog).queryByRole("checkbox")).toBeNull();
    await userEvent.selectOptions(picker, MENU);
    expect(
      await within(dialog).findByRole("checkbox", { name: "Check for new mail" }),
    ).toBeChecked();
  });

  it("hides, moves by keyboard, arrows and drag, undoes and resets", async () => {
    const env = renderPane([]);
    act(() => {
      menuEditorStoreFor(env.store).getState().choose(MENU);
      env.store.getState().openWindow(MENU_EDITOR_KIND);
    });
    const dialog = await editor();
    const list = within(dialog).getByRole("list", { name: "Folder pane" });

    // Hide "Check for new mail": the menu leaves it out, the editor keeps it unchecked.
    await userEvent.click(within(list).getByRole("checkbox", { name: "Check for new mail" }));
    await waitFor(() => {
      expect(within(list).getByRole("checkbox", { name: "Check for new mail" })).not.toBeChecked();
    });
    const menu = await rightClick();
    await within(menu).findByRole("menuitem", { name: "New message" });
    expect(within(menu).queryByRole("menuitem", { name: "Check for new mail" })).toBeNull();
    fireEvent.keyDown(menu, { key: "Escape" });

    // Ctrl+Down on an item's checkbox moves it, and it keeps the focus:
    // the last item of a group moves past the separator into the next
    // group, then within it.
    expect(groups(env)).toBe("sync.now mail.compose | account.add | |");
    const compose = within(list).getByRole("checkbox", { name: "New message" });
    compose.focus();
    fireEvent.keyDown(compose, { key: "ArrowDown", ctrlKey: true });
    await waitFor(() => {
      expect(groups(env)).toBe("sync.now | mail.compose account.add | |");
    });
    await waitFor(() => {
      expect(within(list).getByRole("checkbox", { name: "New message" })).toHaveFocus();
    });
    fireEvent.keyDown(within(list).getByRole("checkbox", { name: "New message" }), {
      key: "ArrowDown",
      ctrlKey: true,
    });
    await waitFor(() => {
      expect(order(env)).toEqual(["sync.now", "account.add", "mail.compose"]);
    });
    // The real menu shows the same order (Check for new mail is hidden).
    const moved = await rightClick();
    const shown = within(moved)
      .getAllByRole("menuitem")
      .map((e) => e.textContent);
    expect(shown.findIndex((text) => text.includes("New message"))).toBeGreaterThan(0);
    fireEvent.keyDown(moved, { key: "Escape" });

    // The arrow buttons: up within the group, then up into the first group.
    await userEvent.click(within(list).getByRole("button", { name: "Move “New message” up" }));
    await waitFor(() => {
      expect(groups(env)).toBe("sync.now | mail.compose account.add | |");
    });
    await userEvent.click(within(list).getByRole("button", { name: "Move “New message” up" }));
    await waitFor(() => {
      expect(groups(env)).toBe("sync.now mail.compose | account.add | |");
    });
    expect(
      within(list).getByRole("button", { name: "Move “Check for new mail” up" }),
    ).toBeDisabled();

    // Drag "Check for new mail" onto "Add account" (jsdom has no pointer
    // position in drag events, so it lands after it).
    const rows = list.querySelectorAll<HTMLElement>(
      '[data-part="menu-editor.row"][data-kind="item"]',
    );
    const source = must(rows[0]);
    const target = must(rows[2]);
    fireEvent.dragStart(source, { dataTransfer: { setData: () => undefined } });
    fireEvent.dragOver(target, { dataTransfer: {} });
    expect(target).toHaveAttribute("data-drop", "after");
    fireEvent.drop(target, { dataTransfer: {} });
    await waitFor(() => {
      expect(order(env)).toEqual(["mail.compose", "account.add", "sync.now"]);
    });
    // Each change wrote the whole wish; "Check for new mail" stays hidden.
    expect(patches(env).at(-1)).toMatchObject({
      op: "customize-menu",
      hide: [{ action: "sync.now", args: [] }],
    });

    // Undo goes back one change.
    await userEvent.click(within(dialog).getByRole("button", { name: "Undo" }));
    await waitFor(() => {
      expect(order(env)).toEqual(["sync.now", "mail.compose", "account.add"]);
    });

    // Reset to default.
    await userEvent.click(within(dialog).getByRole("button", { name: "Reset to default" }));
    await waitFor(() => {
      expect(within(list).getByRole("checkbox", { name: "Check for new mail" })).toBeChecked();
    });
    expect(patches(env).at(-1)).toEqual({ op: "reset-menu", menu: MENU });
    expect(within(dialog).getByRole("status")).toHaveTextContent(
      "The menu is back to its default.",
    );
  });
});
