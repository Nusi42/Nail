/** The mock core's menu editor patches (R10, ADR 0264). */
import type { LayoutPatch, MenuItem, ResolvedLayout } from "../../api/generated";
import { defaultLayout } from "../../test/vectors";
import { applyMenuEditPatch, customizedMenu, isMenuEditPatch } from "./mock";
import { resolveMenu } from "./resolve";

const item = (action: string): MenuItem => ({
  type: "action",
  action,
  args: [],
  label: null,
  icon: null,
});
const ref = (action: string) => ({ action, args: [] });
const names = (items: readonly MenuItem[]): string[] =>
  items.map((i) =>
    i.type === "action"
      ? i.action
      : i.type === "hide"
        ? `hide:${i.action}`
        : i.type === "submenu"
          ? `[${names(i.items).join(" ")}]`
          : i.type,
  );

describe("the menu editor in the mock core", () => {
  const base: MenuItem[] = [
    item("a.one"),
    item("a.two"),
    { type: "separator" },
    { type: "submenu", label: "@menu.more", items: [item("b.one"), item("b.two")] },
  ];

  it("orders the listed items and appends the hidden ones", () => {
    const menu = customizedMenu(
      base,
      [ref("a.two"), ref("a.one"), ref("b.two")],
      [],
      [ref("b.one")],
    );
    expect(names(menu)).toEqual(["a.two", "a.one", "b.two", "separator", "[b.one]", "hide:b.one"]);
    // Unknown items are skipped; the default stays untouched.
    expect(names(customizedMenu(base, [ref("x.y"), ref("a.one")], [0, 0], []))).toEqual(
      names(base),
    );
    expect(names(base)).toEqual(["a.one", "a.two", "separator", "[b.one b.two]"]);
  });

  it("puts each item into its group, past separators and into or out of submenus", () => {
    const order = [ref("a.one"), ref("a.two"), ref("b.one"), ref("b.two")];
    expect(names(customizedMenu(base, order, [0, 1, 2, 2], []))).toEqual([
      "a.one",
      "separator",
      "a.two",
      "[b.one b.two]",
    ]);
    expect(names(customizedMenu(base, order, [0, 2, 2, 3], []))).toEqual([
      "a.one",
      "separator",
      "[a.two b.one]",
      "b.two",
    ]);
  });

  it("customizes and resets a default menu of the layout", () => {
    const defaults = defaultLayout();
    const layout: ResolvedLayout = structuredClone(defaults);
    const name = "context:folder-tree";
    const patch: LayoutPatch = {
      op: "customize-menu",
      menu: name,
      order: [],
      fixed_before: [],
      hide: [ref("sync.now")],
    };
    if (!isMenuEditPatch(patch)) throw new Error("a menu patch expected");
    expect(applyMenuEditPatch(layout, patch, defaults)).toBe(null);
    const shown = resolveMenu(layout, name, "global");
    const actions = (shown?.items ?? []).flatMap((e) => (e.type === "action" ? [e.action] : []));
    expect(actions).not.toContain("sync.now");
    expect(actions).toContain("mail.compose");
    expect(shown?.hidden).toEqual([ref("sync.now")]);
    expect(applyMenuEditPatch(layout, { op: "reset-menu", menu: name }, defaults)).toBe(null);
    expect(layout.menus[name]).toEqual(defaults.menus[name]);
    expect(
      applyMenuEditPatch(layout, { op: "reset-menu", menu: "context:none" }, defaults),
    ).toMatch(/no menu/);
    expect(isMenuEditPatch({ op: "reset-toolbar", toolbar: "reader" })).toBe(false);
  });
});
