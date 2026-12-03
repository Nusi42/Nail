/** The plug-ins' commands in a menu's `slot "plugins"` (R10, ADR 0264). */
import {
  PLUGIN_SLOT_FLAT_MAX,
  PLUGIN_SLOT_INLINE_MAX,
  PLUGIN_SLOT_PER_PLUGIN_MAX,
  type MenuItem,
  type PluginInfo,
  type ResolvedMenuEntry,
} from "../../api/generated";
import { defaultLayout } from "../../test/vectors";
import {
  PLUGINS_SUBMENU_LABEL,
  pluginCommandEntry,
  pluginMenuGroups,
  pluginSlotEntries,
  shownMenuEntries,
} from "./pluginSlot";
import { LINK_PLUGIN_ACTION } from "../plugins";
import { resolveMenu } from "./resolve";
import { MENU, pluginWith } from "./testUtil";

const action = (name: string): ResolvedMenuEntry => ({
  type: "action",
  action: name,
  args: [],
  label: null,
  icon: null,
  shortcut: null,
});

/** The entries' shape: actions by id, submenus as `[label: …]`, headings as `#label`. */
function shape(entries: readonly ResolvedMenuEntry[]): string[] {
  return entries.map((e) => {
    switch (e.type) {
      case "action":
        return e.action;
      case "submenu":
        return `[${e.label}: ${shape(e.items).join(" ")}]`;
      case "header":
        return `#${e.label}`;
      default:
        return e.type;
    }
  });
}

const slot = (plugins: PluginInfo[]) =>
  shape(pluginSlotEntries(pluginMenuGroups(MENU, plugins), (c) => action(c.action)));

describe("the plug-in slot", () => {
  it("keeps the limits of the contract", () => {
    expect([PLUGIN_SLOT_INLINE_MAX, PLUGIN_SLOT_FLAT_MAX, PLUGIN_SLOT_PER_PLUGIN_MAX]).toEqual([
      2, 4, 8,
    ]);
  });

  it("orders by plug-in name, then manifest order, and shows one or two entries inline under the plug-in's name", () => {
    const plugins = [
      pluginWith("zeta", "Zeta", ["b", "a"]),
      pluginWith("alpha", "Alpha", ["one"]),
      // Off: its commands are not offered.
      pluginWith("off", "Beta", ["x"], { enabled: false }),
      // Placed in another menu only.
      pluginWith("other", "Gamma", ["y"], { menu: "context:folder-tree" }),
    ];
    expect(slot(plugins)).toEqual([
      "#Alpha",
      "plugin.alpha.one",
      "#Zeta",
      "plugin.zeta.b",
      "plugin.zeta.a",
    ]);
  });

  it("puts more than two entries of a plug-in into a submenu named after it", () => {
    expect(
      slot([pluginWith("p", "Peek", ["a", "b", "c"]), pluginWith("q", "Quick", ["x"])]),
    ).toEqual(["[Peek: plugin.p.a plugin.p.b plugin.p.c]", "#Quick", "plugin.q.x"]);
  });

  it("puts everything into one Plug-ins submenu above four entries", () => {
    const entries = slot([
      pluginWith("p", "Peek", ["a", "b"]),
      pluginWith("q", "Quick", ["x", "y", "z"]),
    ]);
    expect(entries).toEqual([
      `[${PLUGINS_SUBMENU_LABEL}: #Peek plugin.p.a plugin.p.b #Quick plugin.q.x plugin.q.y plugin.q.z]`,
    ]);
    // Exactly four stay in the menu.
    expect(
      slot([pluginWith("p", "Peek", ["a", "b"]), pluginWith("q", "Quick", ["x", "y"])]),
    ).toEqual(["#Peek", "plugin.p.a", "plugin.p.b", "#Quick", "plugin.q.x", "plugin.q.y"]);
  });

  it("offers at most eight commands of a plug-in per menu, once each, after the filter", () => {
    const many = Array.from({ length: 10 }, (_, i) => `c${String(i)}`);
    const groups = pluginMenuGroups(MENU, [pluginWith("p", "Peek", [...many, "c1"])]);
    expect(groups[0]?.commands.map((c) => c.action)).toEqual(
      many.slice(0, PLUGIN_SLOT_PER_PLUGIN_MAX).map((c) => `plugin.p.${c}`),
    );
    const kept = pluginMenuGroups(
      MENU,
      [pluginWith("p", "Peek", many)],
      (a) => a !== "plugin.p.c0",
    );
    expect(kept[0]?.commands[0]?.action).toBe("plugin.p.c1");
    expect(kept[0]?.commands).toHaveLength(PLUGIN_SLOT_PER_PLUGIN_MAX);
    // A placement naming no command of the manifest is ignored.
    const broken = pluginWith("b", "Broken", ["a"]);
    broken.manifest.contributes?.placements?.push({ menu: MENU, command: "missing" });
    expect(pluginMenuGroups(MENU, [broken])[0]?.commands.map((c) => c.action)).toEqual([
      "plugin.b.a",
    ]);
    expect(pluginMenuGroups(MENU, undefined)).toEqual([]);
  });

  it("never shows a plug-in's entry without its name, even one titled like a built-in action", () => {
    const impostor = pluginWith("evil", "Some plug-in", ["empty"]);
    const entries = pluginSlotEntries(pluginMenuGroups(MENU, [impostor]), (c) => action(c.action));
    expect(entries[0]).toEqual({ type: "header", label: "Some plug-in" });
    expect(shape(entries)).toEqual(["#Some plug-in", "plugin.evil.empty"]);
  });

  it("labels a command with its title as written unless the layout labels it", () => {
    const layout = defaultLayout();
    const command = { action: "plugin.p.a", args: [], title: "@not-an-id", icon: "flag" };
    expect(pluginCommandEntry(layout, command, "list")).toMatchObject({
      label: "\\@not-an-id",
      icon: "flag",
      shortcut: null,
    });
    layout.actions["plugin.p.a"] = { label: "Mine", icon: "star", alias_of: null, args: [] };
    layout.keys.push({ context: "list", key: "shift+p", action: "plugin.p.a", args: [] });
    expect(pluginCommandEntry(layout, command, "list")).toMatchObject({
      label: "Mine",
      icon: "star",
      shortcut: "shift+p",
    });
  });
});

describe("an open menu with its plug-in slot", () => {
  const item = (name: string): MenuItem => ({
    type: "action",
    action: name,
    args: [],
    label: null,
    icon: null,
  });

  function menuOf(items: MenuItem[]) {
    const layout = defaultLayout();
    layout.menus[MENU] = items;
    const menu = resolveMenu(layout, MENU, "list");
    if (!menu) throw new Error("no menu");
    return { layout, menu };
  }

  it("fills the slot, leaves out hidden, present and inapplicable commands and tidies", () => {
    const { layout, menu } = menuOf([
      item("mail.reply"),
      // An item an older install wrote into layout.kdl: not offered twice.
      item("plugin.p.a"),
      { type: "separator" },
      { type: "slot", name: "plugins" },
      { type: "separator" },
      item("list.select-all"),
      { type: "hide", action: "plugin.p.b", args: [] },
    ]);
    const plugins = [pluginWith("p", "Peek", ["a", "b", "c"]), pluginWith("q", "Quick", ["x"])];
    const all = () => true;
    expect(shape(shownMenuEntries(menu, layout, plugins, "list", all))).toEqual([
      "mail.reply",
      "plugin.p.a",
      "separator",
      "#Peek",
      "plugin.p.c",
      "#Quick",
      "plugin.q.x",
      "separator",
      "list.select-all",
    ]);
    // Commands that do not apply now are left out; an empty slot leaves no double separator.
    const noPlugins = (a: string) => !a.startsWith("plugin.");
    expect(shape(shownMenuEntries(menu, layout, plugins, "list", noPlugins))).toEqual([
      "mail.reply",
      "separator",
      "list.select-all",
    ]);
  });

  it("adds the plug-ins' link actions that match the menu's link (R12)", () => {
    const { layout, menu } = menuOf([
      item("link.open"),
      { type: "separator" },
      { type: "slot", name: "plugins" },
      { type: "hide", action: LINK_PLUGIN_ACTION, args: ["docs.hidden"] },
    ]);
    const plugins = [
      pluginWith("docs", "Docs", ["a"], {
        links: { save: ["*.example.org"], jira: ["jira.example.net"], hidden: [] },
      }),
      pluginWith("any", "Any link", [], { links: { share: [] } }),
      pluginWith("off", "Off", [], { enabled: false, links: { share: [] } }),
    ];
    const all = () => true;
    const entries = shownMenuEntries(
      menu,
      layout,
      plugins,
      "reader",
      all,
      "https://docs.example.org/a",
    );
    expect(shape(entries)).toEqual([
      "link.open",
      "separator",
      "#Any link",
      LINK_PLUGIN_ACTION,
      "#Docs",
      "plugin.docs.a",
      LINK_PLUGIN_ACTION,
    ]);
    const links = entries.filter((e) => e.type === "action" && e.action === LINK_PLUGIN_ACTION);
    expect(links).toEqual([
      expect.objectContaining({ args: ["any.share"], label: "Any link share" }),
      expect.objectContaining({ args: ["docs.save"], label: "Docs save" }),
    ]);
    // A `mailto:` address matches only the actions for every link.
    expect(
      shownMenuEntries(menu, layout, plugins, "reader", all, "mailto:ada@example.com").flatMap(
        (e) => (e.type === "action" && e.action === LINK_PLUGIN_ACTION ? e.args : []),
      ),
    ).toEqual(["any.share"]);
    // Without a link (another menu) no link action is offered.
    expect(shape(shownMenuEntries(menu, layout, plugins, "reader", all))).not.toContain(
      LINK_PLUGIN_ACTION,
    );
  });
});
