/** The menu editor's model (R10, ADR 0264). */
import type { MenuItem } from "../../api/generated";
import { defaultLayout } from "../../test/vectors";
import { dropIndex } from "./MenuEditor";
import {
  customizePatch,
  editorRows,
  itemOrder,
  moveRef,
  refKey,
  resetPatch,
  toggledHide,
} from "./editorModel";
import { applyMenuEditPatch, isMenuEditPatch } from "./mock";
import { menuTitleId } from "./menuTitles";

const item = (action: string, args: string[] = []): MenuItem => ({
  type: "action",
  action,
  args,
  label: null,
  icon: null,
});
const ref = (action: string, args: string[] = []) => ({ action, args });

const MENU: MenuItem[] = [
  item("a.one"),
  item("a.two"),
  { type: "separator" },
  { type: "header", label: "@x.heading" },
  { type: "submenu", label: "@x.more", items: [item("b.one"), item("b.two", ["arg"])] },
  { type: "slot", name: "plugins" },
  { type: "hide", action: "a.two", args: [] },
  { type: "hide", action: "plugin.p.c", args: [] },
];

describe("the menu editor's rows", () => {
  it("lists the merged menu depth first, hidden items unchecked, without the hide entries", () => {
    const rows = editorRows(MENU);
    expect(
      rows.map((r) =>
        r.kind === "item"
          ? `${String(r.index)}:${r.ref.action}${r.hidden ? " (hidden)" : ""}@${String(r.depth)}`
          : `${r.kind}@${String(r.depth)}`,
      ),
    ).toEqual([
      "0:a.one@0",
      "1:a.two (hidden)@0",
      "separator@0",
      "header@0",
      "submenu@0",
      "2:b.one@1",
      "3:b.two@1",
      "slot@0",
    ]);
    expect(itemOrder(rows)).toEqual([
      ref("a.one"),
      ref("a.two"),
      ref("b.one"),
      ref("b.two", ["arg"]),
    ]);
  });

  it("moves an item and keeps the others in order", () => {
    const order = itemOrder(editorRows(MENU));
    expect(moveRef(order, 3, 0).map((r) => r.action)).toEqual(["b.two", "a.one", "a.two", "b.one"]);
    expect(moveRef(order, 0, 9).map((r) => r.action)).toEqual(["a.two", "b.one", "b.two", "a.one"]);
    expect(moveRef(order, 7, 0)).toEqual(order);
    // A drop before / after another item, counted after the item left its place.
    expect(dropIndex(0, 2, true)).toBe(1);
    expect(dropIndex(0, 2, false)).toBe(2);
    expect(dropIndex(3, 1, true)).toBe(1);
    expect(dropIndex(3, 1, false)).toBe(2);
  });

  it("shows an entry by dropping every reference that hides it, hides it by its own", () => {
    const hidden = [ref("a.two"), ref("b.two", ["arg"])];
    expect(toggledHide(hidden, ref("a.two"), true)).toEqual([ref("b.two", ["arg"])]);
    expect(toggledHide(hidden, ref("b.two", ["arg"]), true)).toEqual([ref("a.two")]);
    expect(toggledHide(hidden, ref("plugin.p.c"), false)).toEqual([...hidden, ref("plugin.p.c")]);
    expect(toggledHide(hidden, ref("a.two"), false)).toEqual(hidden);
    expect(refKey(ref("a.two"))).not.toBe(refKey(ref("a.two", ["x"])));
  });

  it("writes the whole wish, which the mock core merges like the core", () => {
    const defaults = defaultLayout();
    const layout = structuredClone(defaults);
    const name = "context:folder-tree";
    const order = itemOrder(editorRows(defaults.menus[name] ?? []));
    // Move the last item to the front and hide the first one.
    const last = order.length - 1;
    const wish = moveRef(order, last, 0);
    const patch = customizePatch(name, wish, [ref("sync.now")]);
    if (!isMenuEditPatch(patch)) throw new Error("a menu patch expected");
    expect(applyMenuEditPatch(layout, patch, defaults)).toBe(null);
    const rows = editorRows(layout.menus[name] ?? []);
    expect(itemOrder(rows)).toEqual(wish);
    expect(rows.find((r) => r.kind === "item" && r.ref.action === "sync.now")).toMatchObject({
      hidden: true,
    });
    const reset = resetPatch(name);
    if (!isMenuEditPatch(reset)) throw new Error("a menu patch expected");
    expect(applyMenuEditPatch(layout, reset, defaults)).toBe(null);
    expect(layout.menus[name]).toEqual(defaults.menus[name]);
  });

  it("names the menus of Nail's parts in the picker", () => {
    expect(menuTitleId("context:message-list.row")).toBe("menus-editor-menu-message-list-row");
    expect(menuTitleId("context:toolbar")).toBe("menus-editor-menu-toolbar");
    expect(menuTitleId("context:unknown")).toBe(null);
    expect(menuTitleId("app")).toBe(null);
  });
});
