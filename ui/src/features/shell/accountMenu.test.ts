/**
 * The account button's menu (R9): the accounts first, then the layout's
 * `context:nav-rail.account` without the actions that do not apply.
 */
import { describe, expect, it, vi } from "vitest";
import type { Account, ResolvedLayout } from "../../api/generated";
import type { MenuEntry } from "../menus/ContextMenu";
import { ACCOUNT_MENU, SHOW_ACCOUNT_ACTION, accountMenuItems } from "./accountMenu";
import { hostLayout } from "./testing";

const accounts: Account[] = [
  { id: "acc-work", name: "Work", email: "ada@work.example", kind: "imap" },
  { id: "all", name: "", email: "", kind: "virtual" },
];

/** A layout menu item. */
type LayoutMenuItem = NonNullable<ResolvedLayout["menus"][string]>[number];

const action = (name: string): LayoutMenuItem => ({
  type: "action",
  action: name,
  args: [],
  label: null,
  icon: null,
});

function layoutWith(items: ResolvedLayout["menus"][string] | undefined): ResolvedLayout {
  const layout = hostLayout();
  const others = Object.entries(layout.menus).filter(([name]) => name !== ACCOUNT_MENU);
  const menus = Object.fromEntries(
    items === undefined ? others : [...others, [ACCOUNT_MENU, items]],
  );
  return { ...layout, menus };
}

/** The layout actions among the menu's entries. */
const actions = (items: readonly MenuEntry[]) =>
  items.flatMap((i) => (i.type === "action" ? [i.action] : []));

const host = (enabled: (action: string) => boolean = () => true) => ({
  allAccounts: "All accounts",
  run: vi.fn(),
  isEnabled: (name: string) => enabled(name),
});

describe("account menu", () => {
  it("names the account button's part menu", () => {
    expect(ACCOUNT_MENU).toBe("context:nav-rail.account");
  });

  it("lists All accounts first, then the accounts, then the layout's items", () => {
    const h = host();
    const items = accountMenuItems(
      layoutWith([action("account.add"), { type: "separator" }, action("system.about")]),
      accounts,
      "acc-work",
      h,
    );
    expect(items.map((i) => (i.type === "item" ? i.label : i.type))).toEqual([
      "All accounts",
      "Work",
      "separator",
      "action",
      "separator",
      "action",
    ]);
    const work = items[1];
    expect(work).toMatchObject({ type: "item", checked: true });
    if (work?.type === "item") work.onSelect();
    expect(h.run).toHaveBeenCalledWith(SHOW_ACCOUNT_ACTION, ["acc-work"]);
  });

  it("leaves out what does not apply and a menu with nothing left", () => {
    const items = accountMenuItems(
      layoutWith([action("system.check-updates"), action("system.about")]),
      accounts,
      "all",
      host((name) => name !== "system.check-updates"),
    );
    expect(actions(items)).toEqual(["system.about"]);
    // Nothing applies, or no menu in the layout: the accounts alone.
    for (const layout of [layoutWith([action("system.check-updates")]), layoutWith(undefined)]) {
      const only = accountMenuItems(
        layout,
        accounts,
        "all",
        host((name) => name !== "system.check-updates"),
      );
      expect(only.map((i) => i.type)).toEqual(["item", "item"]);
    }
    // No accounts (yet): the layout's items alone.
    const alone = accountMenuItems(layoutWith([action("system.about")]), [], null, host());
    expect(alone).toHaveLength(1);
    expect(actions(alone)).toEqual(["system.about"]);
  });
});
