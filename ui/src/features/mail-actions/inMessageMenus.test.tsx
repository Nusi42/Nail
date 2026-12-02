/**
 * R10 (ADR 0264): the menus of what a message holds open on the right
 * thing — a link the mail frame reported (or a `mailto:` address), a link
 * of a plain-text mail, an address of the reader's header, an attachment's
 * card — and their actions act on it. The layout's menus are set here, so
 * the test does not depend on the default layout's wording.
 */
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { createEnv, renderWithProviders, widget, type Env } from "../../test/harness";
import { FIRST, INBOX } from "../../test/mockIds";
import { must } from "../../test/must";
import { FRAME_MENU_EVENT, type FrameMenu } from "../../theme/frameHeight";
import { MessageView } from "../../widgets/MessageView";
import { ContextMenuHost } from "../menus/ContextMenuHost";
import { contextTarget } from "../menus";
import { withMenu } from "./testing";

/** The frame's title (data, not a text of the app). */
const FRAME_TITLE = "frame";
const LINK_MENU = ["link.open", "link.copy"];
const ADDRESS_MENU = ["address.compose", "address.copy", "address.add-contact"];
const ATTACHMENT_MENU = ["attachment.open", "attachment.save", "attachment.save-all"];

function setup(): Env {
  const env = createEnv({ state: { activeFolderId: INBOX, selectedMessageId: FIRST } });
  const { layout } = env.transport.data;
  withMenu(layout, "context:message-view.link", LINK_MENU);
  withMenu(layout, "context:message-view.address", ADDRESS_MENU);
  withMenu(layout, "context:message-view.attachment", ATTACHMENT_MENU);
  return env;
}

const items = (menu: HTMLElement) =>
  within(menu)
    .getAllByRole("menuitem")
    .map((item) => item.getAttribute("data-action"));

function frameMenu(frame: HTMLIFrameElement, menu: Partial<FrameMenu>): void {
  const detail: FrameMenu = { x: 4, y: 6, button: 2, text: "", link: null, address: null, ...menu };
  act(() => {
    frame.dispatchEvent(new CustomEvent(FRAME_MENU_EVENT, { bubbles: true, detail }));
  });
}

function rightClick(target: Element): void {
  act(() => {
    target.dispatchEvent(
      new MouseEvent("contextmenu", {
        bubbles: true,
        cancelable: true,
        button: 2,
        clientX: 3,
        clientY: 4,
      }),
    );
  });
}

describe("menus of a mail frame's links", () => {
  function renderFrame(env: Env) {
    const view = renderWithProviders(
      <>
        <article data-part="message-view" data-message={FIRST}>
          <iframe data-part="message-view.body" title={FRAME_TITLE} />
        </article>
        <ContextMenuHost />
      </>,
      env,
    );
    return must(view.container.querySelector("iframe"));
  }

  it("opens the link's menu on a link, the address's on a mailto: link", async () => {
    const env = setup();
    const frame = renderFrame(env);
    const link = { href: "https://example.com/a", index: 1, text: "A page" };
    frameMenu(frame, { link });
    let menu = await screen.findByRole("menu", { name: "Link actions" });
    expect(items(menu)).toEqual(LINK_MENU);
    expect(contextTarget(env.store)).toMatchObject({
      part: "message-view.link",
      messageId: FIRST,
      link,
      address: null,
    });
    fireEvent.keyDown(menu, { key: "Escape" });

    const mailto = { href: "mailto:ann%40example.com?subject=Hi", index: 2, text: "Ann" };
    frameMenu(frame, { link: mailto });
    menu = await screen.findByRole("menu", { name: "Address actions" });
    expect(items(menu)).toEqual(ADDRESS_MENU);
    expect(contextTarget(env.store)).toMatchObject({
      part: "message-view.address",
      address: { address: "ann@example.com", name: "Ann" },
      link: mailto,
    });
  });

  it("keeps the text menu when text is selected", async () => {
    const env = setup();
    const frame = renderFrame(env);
    frameMenu(frame, { text: "chosen", link: { href: "https://example.com", index: 0, text: "" } });
    expect(await screen.findByRole("menu", { name: "Edit" })).toBeInTheDocument();
  });
});

describe("menus of the reader's own parts", () => {
  /** The reader with the selected message, and the menu host. */
  const renderReader = (env: Env) =>
    renderWithProviders(
      <>
        <MessageView node={widget("message-view")} nodeKey="reader" />
        <ContextMenuHost />
      </>,
      env,
    );

  it("opens the address menu on a header address and the link menu on a plain-text link", async () => {
    const env = setup();
    const view = renderReader(env);
    const from = await waitFor(() =>
      must(
        view.container.querySelector<HTMLElement>(
          '[data-field="from"] [data-part="message-view.address"]',
        ),
      ),
    );
    const address = must(from.getAttribute("data-address"));
    rightClick(from);
    const menu = await screen.findByRole("menu", { name: "Address actions" });
    expect(items(menu)).toEqual(ADDRESS_MENU);
    expect(contextTarget(env.store)?.address).toEqual({
      address,
      name: from.getAttribute("data-name"),
    });
    fireEvent.keyDown(menu, { key: "Escape" });

    // A link of a plain-text mail.
    const text = document.createElement("a");
    text.setAttribute("data-part", "message-view.text-link");
    text.setAttribute("href", "https://example.org/x");
    text.textContent = "https://example.org/x";
    must(view.container.querySelector('[data-part="message-view"]')).append(text);
    rightClick(text);
    expect(items(await screen.findByRole("menu", { name: "Link actions" }))).toEqual(LINK_MENU);
    expect(contextTarget(env.store)?.link).toEqual({
      href: "https://example.org/x",
      index: -1,
      text: "https://example.org/x",
    });
  });

  it("opens the attachment menu on an attachment's card", async () => {
    const env = setup();
    const view = renderReader(env);
    const name = await waitFor(() =>
      must(view.container.querySelector<HTMLElement>('[data-part="attachment-card.name"]')),
    );
    rightClick(name);
    const menu = await screen.findByRole("menu", { name: "Attachment actions" });
    expect(items(menu)).toEqual(ATTACHMENT_MENU);
    expect(contextTarget(env.store)).toMatchObject({
      part: "message-view.attachment",
      messageId: FIRST,
      attachment: 0,
    });
  });
});
