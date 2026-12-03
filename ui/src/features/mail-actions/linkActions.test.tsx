/**
 * R12 (ADR 0272): the plug-ins' link actions reach links inside the mail
 * frame. The frame reports the link (R10's menu report), the link's menu
 * lists the matching link actions in its plug-in slot under the plug-in's
 * name, and picking one runs it with the link (`RunPluginAction`, a `link`
 * target); a header address's menu offers the actions for `mailto:` links.
 */
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import type { MenuItem } from "../../api/generated";
import { createEnv, renderWithProviders, settleQueries, type Env } from "../../test/harness";
import { FIRST, INBOX } from "../../test/mockIds";
import { must } from "../../test/must";
import { ContextMenuHost } from "../menus/ContextMenuHost";
import { LINK_PLUGIN_ACTION } from "../plugins";
import { installDemoExtensions } from "../plugins/extensionsSeed";
import { FRAME_TITLE, frameMenu, requestsOf } from "./testing";

const action = (name: string): MenuItem => ({
  type: "action",
  action: name,
  args: [],
  label: null,
  icon: null,
});

function setup(): Env {
  const env = createEnv({ state: { activeFolderId: INBOX, selectedMessageId: FIRST } });
  env.transport.data.behaviour.workMs = 0;
  // The demo's "Link guard" offers "Check link reputation" for every link.
  installDemoExtensions(env.transport);
  const { layout } = env.transport.data;
  const slot: MenuItem = { type: "slot", name: "plugins" };
  layout.menus["context:message-view.link"] = [action("link.open"), { type: "separator" }, slot];
  layout.menus["context:message-view.address"] = [
    action("address.copy"),
    { type: "separator" },
    slot,
  ];
  return env;
}

function renderFrame(env: Env): HTMLIFrameElement {
  const view = renderWithProviders(
    <>
      <article data-part="message-view" data-message={FIRST}>
        <iframe data-part="message-view.body" title={FRAME_TITLE} />
      </article>
      <span data-part="message-view.address" data-address="ann@example.com" data-name="Ann">
        Ann
      </span>
      <ContextMenuHost />
    </>,
    env,
  );
  return must(view.container.querySelector("iframe"));
}

describe("plug-in link actions in the reader", () => {
  it("lists the link actions in a frame link's menu and runs one with the link", async () => {
    const env = setup();
    const frame = renderFrame(env);
    await settleQueries(env, 20);
    const link = { href: "https://docs.example.org/a", index: 3, text: "the docs" };
    frameMenu(frame, { link });
    const menu = await screen.findByRole("menu", { name: "Link actions" });
    // Attributed: the plug-in's name heads its entries.
    expect(within(menu).getByText("Link guard")).toBeInTheDocument();
    const item = within(menu).getByRole("menuitem", { name: /Check link reputation/ });
    expect(item).toHaveAttribute("data-action", LINK_PLUGIN_ACTION);
    // The keyboard reaches it like any menu entry.
    fireEvent.keyDown(item, { key: "Enter" });
    await waitFor(() => {
      expect(requestsOf(env, "RunPluginAction")).toHaveLength(1);
    });
    expect(requestsOf(env, "RunPluginAction")[0]).toMatchObject({
      action: "link-guard.check",
      target: { kind: "link", url: link.href, text: link.text, message_id: FIRST },
    });
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("offers the actions for every link on a header address as a mailto: link", async () => {
    const env = setup();
    renderFrame(env);
    await settleQueries(env, 20);
    act(() => {
      screen.getByText("Ann").dispatchEvent(
        new MouseEvent("contextmenu", {
          bubbles: true,
          cancelable: true,
          button: 2,
          clientX: 3,
          clientY: 4,
        }),
      );
    });
    const menu = await screen.findByRole("menu", { name: "Address actions" });
    fireEvent.click(within(menu).getByRole("menuitem", { name: /Check link reputation/ }));
    await waitFor(() => {
      expect(requestsOf(env, "RunPluginAction")).toHaveLength(1);
    });
    expect(requestsOf(env, "RunPluginAction")[0]?.target).toEqual({
      kind: "link",
      url: "mailto:ann@example.com",
      text: null,
      message_id: null,
    });
  });
});
