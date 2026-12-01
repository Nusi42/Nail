/**
 * The navigation rail (M5b WP161, R9): landmark, aria-current, switching,
 * badges, the app's tooltip with shortcuts, roving tabindex, arrow keys,
 * options, the account button and its menu of accounts and Nail.
 */
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import type { ResolvedLayout } from "../../api/generated";
import { createEnv, renderNode, settleQueries, widget, type Env } from "../../test/harness";
import { seedAgentsDemo } from "../agents/mockSeed";
import { ACCOUNT_MENU } from "./accountMenu";
import { hostLayout } from "./testing";
import { must } from "../../test/must";

function renderRail(env: Env, layout: ResolvedLayout, options: Record<string, unknown> = {}) {
  return renderNode(widget("nav-rail", { options }), env, { layout });
}

const rail = () => screen.getByRole("navigation", { name: "Sections" });
const item = (name: RegExp) => within(rail()).getByRole("button", { name });
const ACCOUNT = /accounts and Nail$/;
const tooltip = () => must(rail().querySelector<HTMLElement>('[data-part="nav-rail.tooltip"]'));

/** The default layout with a menu of its own after the accounts (the test's, not the default's). */
function withAccountMenu(): ResolvedLayout {
  const layout = hostLayout();
  const action = (name: string) => ({
    type: "action" as const,
    action: name,
    args: [],
    label: null,
    icon: null,
  });
  return {
    ...layout,
    menus: {
      ...layout.menus,
      [ACCOUNT_MENU]: [action("account.add"), { type: "separator" }, action("system.about")],
    },
  };
}

describe("nav-rail", () => {
  it("is a navigation landmark with the rail's views, the action and the account", async () => {
    const env = createEnv({ state: { activeAccountId: "acc-personal" } });
    renderRail(env, hostLayout());
    await settleQueries(env);
    const buttons = within(rail()).getAllByRole("button");
    expect(
      buttons.map(
        (b) => b.getAttribute("data-view") ?? b.getAttribute("data-action") ?? b.dataset.part,
      ),
    ).toEqual([
      "mail",
      "calendar",
      "contacts",
      "tasks",
      "palette.open",
      "agents.open-center",
      "settings",
      "nav-rail.account",
    ]);
    // The command palette has a visible entry point, its key as the
    // description (M5b review; R9: no native title).
    expect(item(/^Command palette/)).toHaveAccessibleDescription("Ctrl+K");
    expect(item(/^Command palette/)).not.toHaveAttribute("title");
    // The start view is current.
    expect(item(/^Mail/)).toHaveAttribute("aria-current", "page");
    expect(item(/^Calendar/)).not.toHaveAttribute("aria-current");
    // Logo (decorative), spacer, account avatar.
    const nav = rail();
    expect(nav.querySelector('[data-part="nav-rail.logo"]')).toHaveAttribute("aria-hidden", "true");
    expect(nav.querySelector('[data-part="nav-rail.spacer"]')).not.toBeNull();
    expect(within(nav).getByRole("button", { name: ACCOUNT })).toHaveAttribute(
      "aria-haspopup",
      "menu",
    );
    expect(nav).toHaveAttribute("data-labels", "hidden");
    expect(nav).toHaveAttribute("data-key-context", "global");
  });

  it("switches views through view.show and marks the new one current", async () => {
    const env = createEnv();
    renderRail(env, hostLayout());
    await settleQueries(env);
    fireEvent.click(item(/^Tasks/));
    expect(env.store.getState().activeView).toBe("tasks");
    await waitFor(() => expect(item(/^Tasks/)).toHaveAttribute("aria-current", "page"));
    expect(item(/^Mail/)).not.toHaveAttribute("aria-current");
    expect(item(/^Tasks/)).toHaveAttribute("data-state", "active");
    // With a view host nothing opens as a window.
    expect(env.store.getState().windows).toEqual([]);
  });

  it("runs action items (the confirmation center)", async () => {
    const env = createEnv();
    renderRail(env, hostLayout());
    await settleQueries(env);
    fireEvent.click(item(/^Show confirmations/));
    expect(env.store.getState().windows).toContain("confirmation-center");
  });

  it("shows the unread badge on Mail and the confirmations badge, with accessible names", async () => {
    const env = createEnv();
    const pending = seedAgentsDemo(env.transport);
    renderRail(env, hostLayout());
    await settleQueries(env);
    const mail = item(/^Mail, \d+ unread messages$/);
    const badge = mail.querySelector('[data-part="nav-rail.badge"]');
    expect(badge).toHaveAttribute("data-badge", "unread");
    expect(badge).toHaveAttribute("aria-hidden", "true");
    expect(Number(badge?.textContent)).toBeGreaterThan(0);
    const center = within(rail())
      .getAllByRole("button")
      .find((b) => b.getAttribute("data-action") === "agents.open-center");
    expect(center?.getAttribute("aria-label")).toMatch(
      new RegExp(`, ${String(pending.length)} changes waiting for your approval$`),
    );
    expect(center?.querySelector('[data-part="nav-rail.badge"]')?.textContent).toBe(
      String(pending.length),
    );
    // No badge where the layout names none.
    expect(item(/^Calendar$/).querySelector('[data-part="nav-rail.badge"]')).toBeNull();
  });

  it("shows no confirmations badge while nothing waits", async () => {
    const env = createEnv();
    renderRail(env, hostLayout());
    await settleQueries(env);
    const center = within(rail())
      .getAllByRole("button")
      .find((b) => b.getAttribute("data-action") === "agents.open-center");
    expect(center?.querySelector('[data-part="nav-rail.badge"]')).toBeNull();
    expect(center?.getAttribute("aria-label")).not.toMatch(/waiting/);
  });

  it("names the shortcut as the description and in aria-keyshortcuts", async () => {
    const env = createEnv();
    renderRail(env, hostLayout());
    await settleQueries(env);
    const calendar = item(/^Calendar/);
    expect(calendar).toHaveAccessibleDescription("Ctrl+2");
    expect(calendar).toHaveAttribute("aria-keyshortcuts", "Control+2");
    // Settings shows through `settings.open` (Ctrl+,), an alias of view.show.
    expect(item(/^Settings/)).toHaveAccessibleDescription("Ctrl+,");
    for (const button of within(rail()).getAllByRole("button")) {
      expect(button).not.toHaveAttribute("title");
    }
  });

  it("shows the app's tooltip on hover and on focus; Escape hides it (R9)", async () => {
    const env = createEnv();
    renderRail(env, hostLayout());
    await settleQueries(env);
    expect(tooltip()).not.toBeVisible();
    expect(tooltip()).toHaveAttribute("role", "tooltip");
    fireEvent.pointerEnter(item(/^Calendar/));
    expect(tooltip()).toBeVisible();
    expect(tooltip()).toHaveAttribute("data-state", "open");
    expect(tooltip().querySelector('[data-part="nav-rail.tooltip.text"]')).toHaveTextContent(
      "Calendar",
    );
    expect(tooltip().querySelector('[data-part="nav-rail.tooltip.shortcut"]')).toHaveTextContent(
      "Ctrl+2",
    );
    fireEvent.pointerLeave(item(/^Calendar/));
    expect(tooltip()).not.toBeVisible();
    // Keyboard focus shows it too, Escape dismisses it.
    act(() => {
      item(/^Tasks/).focus();
    });
    expect(tooltip()).toHaveTextContent("Tasks");
    // The pointer leaving another button keeps the focused button's tooltip.
    fireEvent.pointerLeave(item(/^Calendar/));
    expect(tooltip()).toHaveTextContent("Tasks");
    fireEvent.keyDown(item(/^Tasks/), { key: "Escape" });
    expect(tooltip()).not.toBeVisible();
    // The account button names itself; no shortcut.
    fireEvent.pointerEnter(item(ACCOUNT));
    expect(tooltip().querySelector('[data-part="nav-rail.tooltip.shortcut"]')).toBeNull();
    expect(tooltip()).toHaveTextContent(ACCOUNT);
  });

  it("has one Tab stop: the shown view's button (roving tabindex, R9)", async () => {
    const env = createEnv({ state: { activeView: "contacts" } });
    renderRail(env, hostLayout());
    await settleQueries(env);
    const stops = within(rail())
      .getAllByRole("button")
      .filter((b) => b.tabIndex === 0);
    expect(stops).toEqual([item(/^Contacts/)]);
    expect(item(ACCOUNT).tabIndex).toBe(-1);
    fireEvent.click(item(/^Tasks/));
    await waitFor(() => {
      expect(item(/^Tasks/).tabIndex).toBe(0);
    });
    expect(item(/^Contacts/).tabIndex).toBe(-1);
  });

  it("moves focus with Up / Down / Home / End", async () => {
    const env = createEnv();
    renderRail(env, hostLayout());
    await settleQueries(env);
    const mail = item(/^Mail/);
    act(() => {
      mail.focus();
    });
    fireEvent.keyDown(mail, { key: "ArrowDown" });
    expect(document.activeElement).toBe(item(/^Calendar/));
    // The account button is the last stop (R8).
    fireEvent.keyDown(must(document.activeElement), { key: "End" });
    expect(document.activeElement).toBe(item(ACCOUNT));
    fireEvent.keyDown(must(document.activeElement), { key: "ArrowUp" });
    expect(document.activeElement).toBe(item(/^Settings/));
    fireEvent.keyDown(must(document.activeElement), { key: "End" });
    fireEvent.keyDown(must(document.activeElement), { key: "ArrowDown" });
    expect(document.activeElement).toBe(mail);
    fireEvent.keyDown(mail, { key: "ArrowUp" });
    expect(document.activeElement).toBe(item(ACCOUNT));
    fireEvent.keyDown(must(document.activeElement), { key: "Home" });
    expect(document.activeElement).toBe(mail);
    // Other keys are left alone.
    fireEvent.keyDown(mail, { key: "ArrowRight" });
    expect(document.activeElement).toBe(mail);
  });

  it("follows show-labels and show-logo", async () => {
    const env = createEnv();
    renderRail(env, hostLayout(), { "show-labels": true, "show-logo": false });
    await settleQueries(env);
    const nav = rail();
    expect(nav).toHaveAttribute("data-labels", "shown");
    expect(nav.querySelector('[data-part="nav-rail.logo"]')).toBeNull();
    expect(within(item(/^Contacts/)).getByText("Contacts")).toHaveAttribute(
      "data-part",
      "nav-rail.label",
    );
  });

  it("shows the account the mail view shows, else the first real one (R8 review)", async () => {
    const env = createEnv({ state: { activeAccountId: null } });
    renderRail(env, hostLayout());
    await settleQueries(env);
    const accounts = env.transport.data.accounts.filter((a) => a.kind !== "virtual");
    const first = accounts[0];
    const second = accounts[1];
    if (!first || !second) throw new Error("the mock needs two accounts");
    expect(item(ACCOUNT)).toHaveAccessibleName(`${first.name || first.email} — accounts and Nail`);
    // A real account: its initials in the folder pane's colour of the first account.
    const initials = must(item(ACCOUNT).querySelector('[data-part="avatar"]'));
    expect(initials).toHaveAttribute("data-kind", "account");
    expect(initials).toHaveAttribute("data-color", "0");
    // "All accounts": the avatar names it, as the menu marks it.
    act(() => {
      env.store.getState().selectAccount("all");
    });
    const avatar = item(ACCOUNT);
    expect(avatar).toHaveAccessibleName("All accounts — accounts and Nail");
    expect(avatar.querySelector('[data-part="avatar"]')).toHaveAttribute("data-kind", "virtual");
    fireEvent.click(avatar);
    const menu = await screen.findByRole("menu", { name: "Accounts and Nail" });
    expect(within(menu).getByRole("menuitemradio", { name: "All accounts" })).toHaveAttribute(
      "aria-checked",
      "true",
    );
    expect(
      within(menu).getByRole("menuitemradio", { name: first.name || first.email }),
    ).toHaveAttribute("aria-checked", "false");
    fireEvent.keyDown(within(menu).getByRole("menuitemradio", { name: "All accounts" }), {
      key: "Escape",
    });
    act(() => {
      env.store.getState().selectAccount(second.id);
    });
    expect(item(ACCOUNT)).toHaveAccessibleName(
      `${second.name || second.email} — accounts and Nail`,
    );
    expect(item(ACCOUNT).querySelector('[data-part="avatar"]')).toHaveAttribute("data-color", "1");
  });

  it("opens the account menu from the avatar and shows the chosen account in Mail (R8)", async () => {
    const env = createEnv({ state: { activeAccountId: "acc-personal", activeView: "tasks" } });
    renderRail(env, withAccountMenu());
    await settleQueries(env);
    const avatar = item(ACCOUNT);
    fireEvent.click(avatar);
    const menu = await screen.findByRole("menu", { name: "Accounts and Nail" });
    expect(avatar).toHaveAttribute("aria-expanded", "true");
    const labels = within(menu)
      .getAllByRole("menuitemradio")
      .map((i) => i.textContent);
    expect(labels).toContain("All accounts");
    expect(within(menu).getByRole("menuitemradio", { name: "Personal" })).toHaveAttribute(
      "aria-checked",
      "true",
    );
    // Then the layout's own items (R9: the menu after the accounts).
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((i) => i.textContent),
    ).toEqual([expect.stringMatching(/^Add account/), expect.stringMatching(/^About Nail/)]);
    expect(within(menu).getAllByRole("separator")).toHaveLength(2);
    const work = env.transport.data.accounts.find((a) => a.id === "acc-work");
    fireEvent.click(within(menu).getByRole("menuitemradio", { name: must(work).name }));
    await waitFor(() => {
      expect(env.store.getState().activeAccountId).toBe("acc-work");
    });
    expect(env.store.getState().activeView).toBe("mail");
    expect(screen.queryByRole("menu", { name: "Accounts and Nail" })).toBeNull();
  });

  it("runs the layout's items of the account menu and opens it on right-click (R9)", async () => {
    const env = createEnv();
    renderRail(env, withAccountMenu());
    await settleQueries(env);
    fireEvent.contextMenu(item(ACCOUNT));
    const menu = await screen.findByRole("menu", { name: "Accounts and Nail" });
    fireEvent.click(within(menu).getByRole("menuitem", { name: /^About Nail/ }));
    await waitFor(() => {
      expect(env.store.getState().windows).toContain("about-nail");
    });
  });

  it("leaves Check for updates out of the account menu in web mode (R9)", async () => {
    const layout = withAccountMenu();
    const updates = {
      type: "action" as const,
      action: "system.check-updates",
      args: [],
      label: null,
      icon: null,
    };
    const withUpdates: ResolvedLayout = {
      ...layout,
      menus: { ...layout.menus, [ACCOUNT_MENU]: [...(layout.menus[ACCOUNT_MENU] ?? []), updates] },
    };
    for (const desktop of [true, false]) {
      const env = createEnv();
      env.transport.data.features.system.desktop = desktop;
      const { unmount } = renderRail(env, withUpdates);
      await settleQueries(env);
      fireEvent.click(item(ACCOUNT));
      const menu = await screen.findByRole("menu", { name: "Accounts and Nail" });
      expect(within(menu).queryByRole("menuitem", { name: /^Check for updates/ }) !== null).toBe(
        desktop,
      );
      unmount();
    }
  });

  it("drops separators that separate nothing and renders the rest", async () => {
    const env = createEnv();
    const layout: ResolvedLayout = {
      ...hostLayout(),
      rail: [
        { type: "view", view: "mail" },
        { type: "separator" },
        { type: "view", view: "calendar" },
        { type: "separator" },
      ],
    };
    renderRail(env, layout);
    await settleQueries(env);
    expect(within(rail()).getAllByRole("separator")).toHaveLength(1);
    // The two views and the account.
    expect(within(rail()).getAllByRole("button")).toHaveLength(3);
  });
});
