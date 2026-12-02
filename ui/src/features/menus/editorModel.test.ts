/** The menu editor's model (R10, ADR 0264). */
import type { MenuItem } from "../../api/generated";
import { defaultLayout } from "../../test/vectors";
import {
  customizePatch,
  droppedItem,
  editorRows,
  menuTokens,
  refKey,
  resetPatch,
  steppedItem,
  toggledHide,
  wishOf,
  type MenuToken,
} from "./editorModel";
import { applyMenuEditPatch, isMenuEditPatch } from "./mock";
import { ACCOUNT_MENU } from "../shell/accountMenu";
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
    expect(wishOf(menuTokens(MENU)).order).toEqual([
      ref("a.one"),
      ref("a.two"),
      ref("b.one"),
      ref("b.two", ["arg"]),
    ]);
  });

  /** The tokens as text: items by action, fixed entries as `|`. */
  const shape = (tokens: readonly MenuToken[] | null) =>
    tokens?.map((t) => (t.kind === "item" ? t.ref.action : "|")).join(" ") ?? null;

  it("knows each item's group: the fixed entries before it", () => {
    // separator, heading, submenu start | b.one b.two | submenu end, slot
    expect(shape(menuTokens(MENU))).toBe("a.one a.two | | | b.one b.two | |");
    expect(wishOf(menuTokens(MENU)).fixedBefore).toEqual([0, 0, 3, 3]);
  });

  it("moves an item one step: within its group, else past the fixed entry into the next", () => {
    const tokens = menuTokens(MENU);
    expect(shape(steppedItem(tokens, 1, -1))).toBe("a.two a.one | | | b.one b.two | |");
    // The last item of a group moves down into the next group …
    expect(shape(steppedItem(tokens, 1, 1))).toBe("a.one | a.two | | b.one b.two | |");
    // … and the first one of a group (here a submenu) up out of it.
    expect(shape(steppedItem(tokens, 2, -1))).toBe("a.one a.two | | b.one | b.two | |");
    expect(wishOf(steppedItem(tokens, 2, -1) ?? []).fixedBefore).toEqual([0, 0, 2, 3]);
    // Nothing before the first entry, nothing after the last.
    expect(steppedItem(tokens, 0, -1)).toBe(null);
    expect(steppedItem([...tokens.slice(0, 2)], 1, 1)).toBe(null);
    expect(steppedItem(tokens, 9, 1)).toBe(null);
  });

  it("drops an item before or after another, into that item's group", () => {
    const tokens = menuTokens(MENU);
    expect(shape(droppedItem(tokens, 0, 3, false))).toBe("a.two | | | b.one b.two a.one | |");
    expect(shape(droppedItem(tokens, 3, 0, true))).toBe("b.two a.one a.two | | | b.one | |");
    expect(shape(droppedItem(tokens, 1, 1, true))).toBe(shape(tokens));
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
    const tokens = menuTokens(defaults.menus[name] ?? []);
    // Move the last item to the front and hide the first one.
    const last = wishOf(tokens).order.length - 1;
    const wish = wishOf(droppedItem(tokens, last, 0, true));
    const patch = customizePatch(name, wish, [ref("sync.now")]);
    if (!isMenuEditPatch(patch)) throw new Error("a menu patch expected");
    expect(applyMenuEditPatch(layout, patch, defaults)).toBe(null);
    const rows = editorRows(layout.menus[name] ?? []);
    expect(wishOf(menuTokens(layout.menus[name] ?? []))).toEqual(wish);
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
    // The account button's menu, named after the part the rail renders.
    expect(menuTitleId(ACCOUNT_MENU)).toBe("menus-editor-menu-nav-rail-account");
    expect(menuTitleId("context:unknown")).toBe(null);
    expect(menuTitleId("app")).toBe(null);
  });
});
