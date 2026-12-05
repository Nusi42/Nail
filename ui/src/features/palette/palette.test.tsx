/**
 * The command palette: the fuzzy search, the descriptions of every
 * registered action, the contexts, and the palette itself against the
 * mock core (keyboard use, running actions, unavailable actions, recents,
 * plug-in commands, key bindings shown) plus axe.
 */
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it } from "vitest";
import { buildPalette, type PaletteEntry } from "../../actions/palette";
import type { Os, ResolvedLayout } from "../../api/generated";
import { DialogOsContext } from "../../widgets/dialog";
import { WindowLayer } from "../../layout/WindowLayer";
import { useActions } from "../../actions/ActionsProvider";
import { createEnv, renderWithProviders, type Env } from "../../test/harness";
import { installFollowUp } from "../plugins/testUtil";
import { appRegistry } from "../registry";
import { BUILTIN_INFO, HIDDEN_ACTIONS } from "./builtinInfo";
import { contextsOf } from "./contexts";
import { fold, matchToken, mergeRanges, searchPalette } from "./fuzzy";
import { PALETTE_DIALOG, PALETTE_OPEN_ACTION, loadPalette } from ".";
import { paletteStoreFor } from "./store";
import { must } from "../../test/must";
import { violations } from "../../test/axe";
import { shippedCatalogs } from "../../i18n/catalogs";
import { createLocalizer } from "../../i18n/localizer";
import { paletteInfos } from "./infos";

beforeAll(() => loadPalette());

function entry(id: string, title: string, extra: Partial<PaletteEntry> = {}): PaletteEntry {
  return {
    id,
    args: [],
    title,
    keywords: title.toLowerCase().split(" "),
    shortcuts: [],
    available: true,
    recentRank: null,
    source: "app",
    ...extra,
  };
}

describe("fuzzy search", () => {
  it("folds case and accents one character per character", () => {
    expect(fold("Éxport Réglages")).toBe("export reglages");
    expect(fold("Straße").length).toBe("Straße".length);
  });

  it("prefers word starts, then substrings, then letters in order", () => {
    const start = matchToken("rep", "reply to all");
    const inside = matchToken("ply", "reply to all");
    const letters = matchToken("rta", "reply to all");
    expect(start?.ranges).toEqual([[0, 3]]);
    expect(start && inside && start.score > inside.score).toBe(true);
    expect(letters?.ranges).toEqual([
      [0, 1],
      [6, 7],
      [9, 10],
    ]);
    expect(inside && letters && inside.score > letters.score).toBe(true);
    expect(matchToken("xyz", "reply to all")).toBeNull();
    expect(
      mergeRanges([
        [3, 5],
        [0, 2],
        [2, 3],
      ]),
    ).toEqual([[0, 5]]);
  });

  it("needs every word, searches keywords, puts unavailable ones last", () => {
    const entries = [
      entry("mail.reply", "Reply", { keywords: ["reply", "answer", "respond"] }),
      entry("mail.reply-all", "Reply all"),
      entry("mail.forward", "Forward", { available: false }),
      entry("mail.archive", "Archive", { recentRank: 0 }),
    ];
    expect(searchPalette(entries, "reply all").map((s) => s.entry.id)).toEqual(["mail.reply-all"]);
    expect(searchPalette(entries, "answer").map((s) => s.entry.id)).toEqual(["mail.reply"]);
    expect(searchPalette(entries, "").map((s) => s.entry.id)).toEqual([
      "mail.reply",
      "mail.reply-all",
      "mail.archive",
      "mail.forward",
    ]);
    expect(searchPalette(entries, "r").at(-1)?.entry.id).toBe("mail.forward");
  });
});

describe("action descriptions", () => {
  it("describe every registered action (or hide it)", () => {
    const layout = createEnv().transport.data.layout;
    const missing = Object.keys(appRegistry.actions).filter(
      (id) => !BUILTIN_INFO[id] && !appRegistry.actionInfo[id] && layout.actions[id]?.label == null,
    );
    expect(missing).toEqual([]);
    for (const id of HIDDEN_ACTIONS) expect(BUILTIN_INFO[id]?.hidden).toBe(true);
  });

  it("list each command of the default layout once, under a name of its own", () => {
    const { t } = createLocalizer(shippedCatalogs, ["en"]);
    const entries = buildPalette({
      actionIds: Object.keys(appRegistry.actions),
      infos: paletteInfos(),
      layout: createEnv().transport.data.layout,
      contexts: new Set(),
      recent: [],
      t,
    });
    const titles = entries.map((e) => e.title);
    expect(titles.filter((title, i) => titles.indexOf(title) !== i)).toEqual([]);
    // The list's and a text field's Select all are told apart (R13).
    const selectAll = ["list.select-all", "edit.select-all"].map(
      (id) => entries.find((e) => e.id === id)?.title,
    );
    expect(selectAll).toEqual([t("message-list-action-select-all"), t("edit-action-select-all")]);
    expect(new Set(selectAll).size).toBe(2);
    // The rail's view and its older `pim.*.open` alias are one row with
    // every key; so are the two ways to the sources window.
    const calendar = entries.filter((e) => e.title === t("common-calendar"));
    expect(calendar).toHaveLength(1);
    expect(calendar[0]?.shortcuts).toEqual(["ctrl+2", "g c"]);
    expect(entries.filter((e) => e.title === t("common-pim-sources"))).toHaveLength(1);
  });

  it("let features describe their own actions", () => {
    expect(appRegistry.actionInfo["import.open"]?.title).toBe("portability-action-import");
    expect(appRegistry.actionInfo["print.message"]?.availability).toEqual(["list", "reader"]);
  });
});

describe("contexts", () => {
  it("come from focus, selection, composer, windows and the desktop", () => {
    const base = {
      keyContext: "calendar",
      selectedMessageId: null,
      messageOrder: [],
      composer: null,
      windows: [],
    };
    expect([...contextsOf(base, false)].sort()).toEqual(["calendar", "global"]);
    expect(
      [
        ...contextsOf(
          {
            ...base,
            keyContext: "window",
            selectedMessageId: "m",
            messageOrder: ["m"],
            windows: ["contacts"],
          },
          true,
        ),
      ].sort(),
    ).toEqual(["contacts", "desktop", "global", "list", "reader"]);
  });
});

function OpenButton() {
  const actions = useActions();
  return (
    <button type="button" onClick={() => void actions.dispatch(PALETTE_OPEN_ACTION)}>
      open palette
    </button>
  );
}

function render(env: Env, layout?: ResolvedLayout, os: Os = "windows") {
  const resolved = layout ?? env.transport.data.layout;
  return renderWithProviders(
    <DialogOsContext.Provider value={os}>
      <OpenButton />
      <WindowLayer layout={resolved} />
    </DialogOsContext.Provider>,
    env,
    { layout: resolved },
  );
}

async function openPalette(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole("button", { name: "open palette" }));
  return screen.findByRole("combobox", { name: "Search actions" });
}

function withSelection(): Env {
  const env = createEnv({ state: { activeAccountId: "acc-personal" } });
  const first = env.transport.data.messages.find((m) => m.folder_id === "acc-personal/Inbox");
  act(() => {
    env.store.getState().setMessageOrder(first ? [first.id] : []);
    env.store.getState().selectMessage(first?.id ?? null);
    env.store.getState().setKeyContext("list");
  });
  return env;
}

describe("command palette", () => {
  it("finds an action by fuzzy words, shows its keys and runs it with Enter", async () => {
    const env = withSelection();
    const user = userEvent.setup({ delay: null });
    render(env);
    const input = await openPalette(user);
    expect(paletteStoreFor(env.store).getState().contexts).toEqual(
      expect.arrayContaining(["list", "reader", "global"]),
    );
    await user.type(input, "rep al");
    const list = await screen.findByRole("listbox", { name: "Actions" });
    const first = within(list).getAllByRole("option")[0];
    expect(first).toHaveAttribute("data-action", "mail.reply-all");
    expect(first).toHaveAttribute("aria-selected", "true");
    expect(input).toHaveAttribute("aria-activedescendant", first?.id);
    expect(within(must(first)).getByText("A")).toBeVisible();
    await user.keyboard("{Enter}");
    await waitFor(() => {
      expect(env.store.getState().windows).not.toContain(PALETTE_DIALOG);
    });
    await waitFor(() => {
      expect(env.store.getState().composer).not.toBeNull();
    });
    await waitFor(() => {
      expect(env.transport.requests).toContainEqual({
        type: "RecordActionUsed",
        action_id: "mail.reply-all",
      });
    });
  });

  it("moves with the arrow keys and lists recent actions first", async () => {
    const env = withSelection();
    await env.transport.send({ type: "RecordActionUsed", action_id: "sync.now" });
    const user = userEvent.setup({ delay: null });
    render(env);
    const input = await openPalette(user);
    const list = await screen.findByRole("listbox");
    const options = await within(list).findAllByRole("option");
    await waitFor(() =>
      expect(within(list).getAllByRole("option")[0]).toHaveAttribute("data-action", "sync.now"),
    );
    expect(within(list).getAllByRole("option")[0]).toHaveTextContent("Recent");
    await user.keyboard("{ArrowDown}");
    expect(input).toHaveAttribute(
      "aria-activedescendant",
      within(list).getAllByRole("option")[1]?.id,
    );
    await user.keyboard("{ArrowUp}{ArrowUp}");
    const all = within(list).getAllByRole("option");
    expect(input).toHaveAttribute("aria-activedescendant", all[all.length - 1]?.id);
    expect(options.length).toBeGreaterThan(20);
    await user.click(screen.getByRole("button", { name: "Forget recent actions" }));
    await waitFor(() =>
      expect(within(list).getAllByRole("option")[0]).not.toHaveTextContent("Recent"),
    );
  });

  it("shows Meta keys only where they reach Nail, as Cmd on macOS (R13 review, R14)", async () => {
    // The Meta key's text is the catalog's (`context-menu-key-meta`) for the viewer's keyboard.
    for (const [os, keys] of [
      ["windows", ["Ctrl+A"]],
      ["linux", ["Ctrl+A"]],
      ["macos", ["Cmd+A", "Ctrl+A"]],
    ] as const) {
      const env = createEnv();
      const user = userEvent.setup({ delay: null });
      const view = render(env, undefined, os);
      const input = await openPalette(user);
      await user.type(input, "select all in list");
      const option = await screen.findByRole("option", { name: /Select all in list/ });
      expect(option).toHaveAttribute("data-action", "list.select-all");
      const chips = option.querySelectorAll('[data-part="palette.shortcut"]');
      expect(
        [...chips].map((c) => c.textContent),
        os,
      ).toEqual(keys);
      expect(option).toHaveAttribute("aria-keyshortcuts", os === "macos" ? "Meta+A" : "Control+A");
      view.unmount();
    }
  });

  it("lists unavailable actions last and explains instead of running them", async () => {
    const env = createEnv();
    const user = userEvent.setup({ delay: null });
    render(env);
    const input = await openPalette(user);
    await user.type(input, "forward");
    const option = await screen.findByRole("option", { name: /Forward/ });
    expect(option).toHaveAttribute("aria-disabled", "true");
    expect(option).toHaveTextContent("Not available here");
    await user.keyboard("{Enter}");
    expect(await screen.findByText("This action works in: Message list, Reader.")).toBeVisible();
    expect(env.store.getState().windows).toContain(PALETTE_DIALOG);
    expect(env.transport.requests.some((r) => r.type === "RecordActionUsed")).toBe(false);
  });

  it("lists plug-in commands and layout aliases and says when nothing matches", async () => {
    const env = withSelection();
    await installFollowUp(env);
    const user = userEvent.setup({ delay: null });
    render(env);
    const input = await openPalette(user);
    await user.type(input, "follow");
    const plugin = await screen.findByRole("option", { name: /Follow up/ });
    expect(plugin).toHaveAttribute("data-source", "plugin");
    expect(plugin).toHaveTextContent("Plug-in");
    await user.clear(input);
    await user.type(input, "outbox");
    expect(await screen.findByRole("option", { name: /outbox/i })).toHaveAttribute(
      "data-source",
      "layout",
    );
    await user.clear(input);
    await user.type(input, "qqqqzz");
    expect(await screen.findByText("No action matches “qqqqzz”.")).toBeVisible();
  });

  it("closes again with the same action and with Escape", async () => {
    const env = createEnv();
    const user = userEvent.setup({ delay: null });
    render(env);
    await openPalette(user);
    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(env.store.getState().windows).not.toContain(PALETTE_DIALOG);
    });
    await user.click(screen.getByRole("button", { name: "open palette" }));
    await user.click(screen.getByRole("button", { name: "open palette" }));
    expect(env.store.getState().windows).not.toContain(PALETTE_DIALOG);
  });

  it("has no axe violations", async () => {
    const env = withSelection();
    await env.transport.send({ type: "RecordActionUsed", action_id: "mail.compose" });
    const user = userEvent.setup({ delay: null });
    const { container } = render(env);
    const input = await openPalette(user);
    await user.type(input, "re");
    await screen.findAllByRole("option");
    // Inside act (the shared helper): the palette's queries may still answer
    // while axe walks the tree.
    expect(await violations(container)).toEqual([]);
  });
});
