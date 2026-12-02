import { describe, expect, it } from "vitest";
import type { JsonValue, MenuItem, ResolvedLayout, ResolvedMenuEntry } from "../../api/generated";
import menusVectors from "../../../../crates/nail-api/fixtures/ts-vectors/menus.json";
import { defaultLayout, describeVectors } from "../../test/vectors";
import { normalizeLayout } from "../../api/normalize";
import { menuFixedBefore } from "./editorModel";
import {
  contextMenuName,
  expandSlots,
  keyContextOf,
  menuItemRefMatches,
  resolveMenu,
  shortcut,
  withoutConversationShortcuts,
  withoutDisabled,
  withStateLabels,
} from "./resolve";

const item = (action: string): MenuItem => ({
  type: "action",
  action,
  args: [],
  label: null,
  icon: null,
});

function layout(menu: MenuItem[]): ResolvedLayout {
  return {
    name: "t",
    windows: {},
    actions: {
      "mail.archive": {
        label: "@mail.action.archive",
        icon: "archive",
        alias_of: null,
        args: [],
      },
    },
    keys: [
      { context: "global", key: "ctrl+r", action: "mail.reply", args: [] },
      { context: "list", key: "e", action: "mail.archive", args: [] },
      { context: "list", key: "a", action: "mail.archive", args: [] },
      { context: "reader", key: "r", action: "mail.reply", args: [] },
    ],
    toolbars: {},
    menus: { [contextMenuName("message-list.row")]: menu },
    toolbar_settings: {},
    views: {},
    default_view: null,
    rail: [],
    settings: [],
    window_frames: {},
    presets: [],
  };
}

const header = (label: string): MenuItem => ({ type: "header", label });

// The UI's own cases; the Rust rules' answers are the vectors at the end.
describe("menu headings (M5b)", () => {
  it("keeps headings only above entries", () => {
    const l = layout([
      header("@a"),
      { type: "separator" },
      header("@b"),
      item("mail.reply"),
      { type: "separator" },
      header("@c"),
      header("@d"),
      item("mail.archive"),
      header("@e"),
    ]);
    const menu = resolveMenu(l, "context:message-list.row", "list");
    expect(
      menu?.items.map((e) =>
        e.type === "action"
          ? e.action
          : e.type === "separator"
            ? "-"
            : e.type === "slot"
              ? e.name
              : e.label,
      ),
    ).toEqual(["@b", "mail.reply", "-", "@d", "mail.archive"]);
    expect(
      resolveMenu(
        layout([header("@a"), { type: "separator" }, header("@b")]),
        "context:message-list.row",
        "list",
      ),
    ).toBeNull();
  });
});

describe("context menus", () => {
  it("resolves labels, icons and shortcuts and normalizes separators", () => {
    const l = layout([
      { type: "separator" },
      item("mail.reply"),
      { type: "separator" },
      { type: "separator" },
      item("mail.archive"),
      { type: "action", action: "view.toggle", args: ["reader"], label: "Reader", icon: null },
      { type: "submenu", label: "@menu.empty", items: [{ type: "separator" }] },
      { type: "separator" },
    ]);
    const name = contextMenuName("message-list.row");
    expect(name).toBe("context:message-list.row");
    const menu = resolveMenu(l, name, keyContextOf("message-list.row"));
    expect(menu?.items).toEqual([
      {
        type: "action",
        action: "mail.reply",
        args: [],
        label: null,
        icon: null,
        shortcut: "ctrl+r",
      },
      { type: "separator" },
      {
        type: "action",
        action: "mail.archive",
        args: [],
        label: "@mail.action.archive",
        icon: "archive",
        shortcut: "a",
      },
      {
        type: "action",
        action: "view.toggle",
        args: ["reader"],
        label: "Reader",
        icon: null,
        shortcut: null,
      },
    ]);
  });

  it("resolves empty and missing menus to null", () => {
    const l = layout([{ type: "separator" }]);
    expect(resolveMenu(l, "context:message-list.row", "list")).toBeNull();
    expect(resolveMenu(l, "context:nothing", "list")).toBeNull();
    expect(keyContextOf("composer")).toBe("composer");
    expect(keyContextOf("unknown.part")).toBe("global");
  });
});

describe("withoutDisabled (M5b review)", () => {
  const entry = (action: string) => ({
    type: "action" as const,
    action,
    args: [],
    label: null,
    icon: null,
    shortcut: null,
  });
  const off = new Set(["junk.not-junk", "gmail.apply-labels", "sync.download-message"]);
  const enabled = (action: string) => !off.has(action);

  it("drops what does not apply and normalizes headings and separators", () => {
    const items = withoutDisabled(
      [
        entry("mail.reply"),
        { type: "separator" },
        { type: "header", label: "@g.message" },
        entry("junk.mark"),
        entry("junk.not-junk"),
        entry("sync.download-message"),
        { type: "separator" },
        { type: "header", label: "@g.labels" },
        entry("gmail.apply-labels"),
        { type: "separator" },
        { type: "submenu", label: "@more", items: [entry("gmail.apply-labels")] },
      ],
      enabled,
    );
    expect(items.map((e) => (e.type === "action" ? e.action : e.type))).toEqual([
      "mail.reply",
      "separator",
      "header",
      "junk.mark",
    ]);
  });

  it("is empty when nothing applies", () => {
    expect(withoutDisabled([entry("junk.not-junk"), { type: "separator" }], enabled)).toEqual([]);
  });
});

describe("card menus (P3, ADR 0169)", () => {
  it("drop the keys of conversation-wide actions, keep reply keys", () => {
    const items = withoutConversationShortcuts([
      { type: "action", action: "mail.reply", args: [], label: null, icon: null, shortcut: "r" },
      { type: "separator" },
      { type: "action", action: "mail.archive", args: [], label: null, icon: null, shortcut: "e" },
      {
        type: "submenu",
        label: "More",
        items: [
          {
            type: "action",
            action: "mail.delete",
            args: [],
            label: null,
            icon: null,
            shortcut: "#",
          },
        ],
      },
    ]);
    expect(items).toEqual([
      { type: "action", action: "mail.reply", args: [], label: null, icon: null, shortcut: "r" },
      { type: "separator" },
      { type: "action", action: "mail.archive", args: [], label: null, icon: null, shortcut: null },
      {
        type: "submenu",
        label: "More",
        items: [
          {
            type: "action",
            action: "mail.delete",
            args: [],
            label: null,
            icon: null,
            shortcut: null,
          },
        ],
      },
    ]);
  });
});

describe("slots and hide (R10, ADR 0264)", () => {
  const action = (name: string, args: JsonValue[] = []): ResolvedMenuEntry => ({
    type: "action",
    action: name,
    args,
    label: null,
    icon: null,
    shortcut: null,
  });
  const names = (items: readonly ResolvedMenuEntry[]): string[] =>
    items.map((e) =>
      e.type === "action"
        ? e.action
        : e.type === "separator"
          ? "-"
          : e.type === "slot"
            ? `slot:${e.name}`
            : e.type === "submenu"
              ? `${e.label}[${names(e.items).join(" ")}]`
              : e.label,
    );
  const menu: ResolvedMenuEntry[] = [
    action("mail.reply"),
    { type: "separator" },
    { type: "slot", name: "plugins" },
    { type: "separator" },
    action("list.select-all"),
  ];

  it("fills a slot in place and tidies the separators", () => {
    const fill = (name: string) =>
      name === "plugins" ? [action("plugin.a.one"), action("plugin.b.two")] : [];
    expect(names(expandSlots(menu, fill, []))).toEqual([
      "mail.reply",
      "-",
      "plugin.a.one",
      "plugin.b.two",
      "-",
      "list.select-all",
    ]);
    // An empty slot leaves one separator.
    expect(names(expandSlots(menu, () => [], []))).toEqual(["mail.reply", "-", "list.select-all"]);
  });

  it("leaves out hidden slot entries and fills slots in submenus", () => {
    const fill = () => [action("plugin.a.one"), action("plugin.a.two", ["x"])];
    const hidden = [
      { action: "plugin.a.one", args: [] },
      { action: "plugin.a.two", args: ["y"] },
    ];
    const nested: ResolvedMenuEntry[] = [
      action("mail.reply"),
      { type: "submenu", label: "@menu.more", items: [{ type: "slot", name: "plugins" }] },
    ];
    expect(names(expandSlots(nested, fill, hidden))).toEqual([
      "mail.reply",
      "@menu.more[plugin.a.two]",
    ]);
    // A submenu whose slot stays empty goes.
    expect(names(expandSlots(nested, () => [], hidden))).toEqual(["mail.reply"]);
  });

  it("matches hide references like the core", () => {
    expect(menuItemRefMatches({ action: "a.b", args: [] }, "a.b", ["x"])).toBe(true);
    expect(menuItemRefMatches({ action: "a.b", args: ["x"] }, "a.b", ["x"])).toBe(true);
    expect(menuItemRefMatches({ action: "a.b", args: ["x"] }, "a.b", ["y"])).toBe(false);
    expect(menuItemRefMatches({ action: "a.b", args: [] }, "a.c", [])).toBe(false);
  });

  it("keeps slots and hides when the layout is normalized", () => {
    const l = normalizeLayout({
      ...defaultLayout(),
      menus: {
        "context:x": [
          { type: "slot", name: "plugins" },
          { type: "hide", action: "a.b" },
        ],
      },
    });
    expect(l.menus["context:x"]).toEqual([
      { type: "slot", name: "plugins" },
      { type: "hide", action: "a.b", args: [] },
    ]);
  });

  it("shows nothing for a slot that was not expanded", () => {
    expect(names(withoutDisabled(menu, () => true))).toEqual([
      "mail.reply",
      "-",
      "list.select-all",
    ]);
  });
});

describe("state-aware labels", () => {
  it("replace the action's usual label, never a label the item gives", () => {
    const l = defaultLayout();
    l.actions["x.toggle"] = { label: "@x.usual", icon: null, alias_of: null, args: [] };
    const entry = (action: string, label: string | null): ResolvedMenuEntry => ({
      type: "action",
      action,
      args: [],
      label,
      icon: null,
      shortcut: null,
    });
    const labelOf = (action: string) => (action === "x.other" ? null : "Remove “@x” now");
    expect(
      withStateLabels(
        [entry("x.toggle", "@x.usual"), entry("x.toggle", "Mine"), entry("x.other", null)],
        l,
        labelOf,
      ).map((e) => (e.type === "action" ? e.label : e.type)),
    ).toEqual(["Remove “@x” now", "Mine", null]);
    expect(withStateLabels([entry("x.toggle", null)], l, () => "@literal")).toMatchObject([
      { label: "\\@literal" },
    ]);
  });
});

describeVectors("context menus", menusVectors, {
  keyContextOf,
  contextMenuName,
  resolveMenu: (_layout: string, name: string, context: string) =>
    resolveMenu(defaultLayout(), name, context),
  resolveMenuItems: (items: MenuItem[], context: string) =>
    resolveMenu(
      { ...defaultLayout(), menus: { "context:vector": items } },
      "context:vector",
      context,
    ),
  shortcut: (_layout: string, action: string, args: JsonValue[], context: string) =>
    shortcut(defaultLayout(), action, args, context),
  menuFixedBefore: (_layout: string, name: string) =>
    menuFixedBefore(defaultLayout().menus[name] ?? []),
  menuFixedBeforeItems: (items: MenuItem[]) => menuFixedBefore(items),
});
