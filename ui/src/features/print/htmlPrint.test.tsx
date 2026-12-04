/**
 * Printing HTML mail (R12, ADR 0272) against the mock core: the print view
 * renders the core's print body (`GetPrintMessage`) in a shadow root of its
 * own document, waits for its images before reporting `PrintViewReady`,
 * says how many images were left out, and prints the text where there is
 * no print body.
 */
import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { MessageBody, PrintOptions } from "../../api/generated";
import { createEnv, renderWithProviders, type Env } from "../../test/harness";
import { stubPrintEachTest } from "../../test/env";
import { PrintHost, closePrintView } from ".";
import { PRINT_BASE_CSS } from "./parts";

stubPrintEachTest();
afterEach(() => {
  act(() => {
    closePrintView();
  });
  delete document.documentElement.dataset.nailMode;
  vi.restoreAllMocks();
});

const OPTIONS: PrintOptions = {
  page_size: "a4",
  orientation: "portrait",
  headers: "basic",
  quoted_text: true,
  attachment_list: true,
  remote_images: false,
  backgrounds: false,
};

/** A mock message with an HTML body, its body changed by `patch`. */
function htmlMessage(env: Env, patch: Partial<MessageBody>): string {
  const body = [...env.transport.data.bodies.values()].find((b) => b.sanitized_html !== null);
  if (!body) throw new Error("the mock has no HTML mail");
  delete body.reader_html;
  Object.assign(body, patch);
  return body.id;
}

/** Opens the print view of a job for `messageId`; returns the view. */
async function openView(env: Env, messageId: string): Promise<HTMLElement> {
  const created = await env.transport.send({
    type: "CreatePrintJob",
    target: { type: "message", message_id: messageId },
    options: OPTIONS,
  });
  if (created.type !== "PrintJob") throw new Error(created.type);
  renderWithProviders(<PrintHost />, env);
  act(() => {
    window.location.hash = created.job.view.slice(1);
    window.dispatchEvent(new HashChangeEvent("hashchange"));
  });
  return screen.findByRole("document", { name: "Print preview" });
}

function shadowOf(view: HTMLElement): ShadowRoot {
  const host = view.querySelector('[data-part="print.html"]');
  if (!host?.shadowRoot) throw new Error("no print body");
  return host.shadowRoot;
}

const PIXEL = "data:image/gif;base64,R0lGODlhAQABAAAAACw=";

describe("printing HTML mail", () => {
  it("renders the print body in a shadow root, links inert", async () => {
    const env = createEnv();
    const id = htmlMessage(env, {
      sanitized_html: `<style>body { color: rgb(1, 2, 3); }</style><p>Hello <b>Ada</b> <a href="https://example.com/">site</a></p><img alt="Pixel" src="${PIXEL}">`,
    });
    const view = await openView(env, id);
    await waitFor(() => {
      expect(view).toHaveAttribute("data-state", "ready");
    });
    expect(env.transport.requests).toContainEqual(
      expect.objectContaining({ type: "GetPrintMessage", message_id: id }),
    );
    const root = shadowOf(view);
    // The mail's own `body` rules apply to the shadow tree's body.
    const page = root.querySelector("body");
    expect(page?.querySelector("b")?.textContent).toBe("Ada");
    expect(root.querySelector("img")?.getAttribute("src")).toBe(PIXEL);
    expect(root.querySelector("style")?.textContent).toContain("rgb(1, 2, 3)");
    // Nothing leaks into the app's document; the text is not printed twice.
    expect(document.body.querySelector("b")).toBeNull();
    expect(view.querySelector('[data-part="print.text"]')).toBeNull();
    expect(within(view).queryByText(/not printed/)).toBeNull();
    const link = root.querySelector("a");
    const click = new MouseEvent("click", { bubbles: true, cancelable: true, composed: true });
    link?.dispatchEvent(click);
    expect(click.defaultPrevented).toBe(true);
  });

  it("is ready only once the images decoded", async () => {
    let decoded: () => void = () => undefined;
    const decode = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          decoded = resolve;
        }),
    );
    Object.defineProperty(HTMLImageElement.prototype, "decode", {
      configurable: true,
      value: decode,
    });
    try {
      const env = createEnv();
      const id = htmlMessage(env, { sanitized_html: `<img alt="Pixel" src="${PIXEL}">` });
      const view = await openView(env, id);
      await waitFor(() => {
        expect(decode).toHaveBeenCalled();
      });
      await new Promise((resolve) => setTimeout(resolve, 50));
      expect(view).toHaveAttribute("data-state", "loading");
      expect(env.transport.requests.some((r) => r.type === "PrintViewReady")).toBe(false);
      act(() => {
        decoded();
      });
      await waitFor(() => {
        expect(view).toHaveAttribute("data-state", "ready");
      });
      expect(env.transport.requests.some((r) => r.type === "PrintViewReady")).toBe(true);
    } finally {
      Reflect.deleteProperty(HTMLImageElement.prototype, "decode");
    }
  });

  it("says how many images were left out", async () => {
    const env = createEnv();
    const id = htmlMessage(env, {
      remote_content: { resources: 3, fonts: 0, allowed_by: null, sender: null, domain: null },
    });
    const view = await openView(env, id);
    expect(
      await within(view).findByText("3 images or remote resources were not printed."),
    ).toBeVisible();
  });

  it("prints the text where the core has no print body", async () => {
    const env = createEnv();
    const id = htmlMessage(env, {});
    const send = env.transport.send.bind(env.transport);
    vi.spyOn(env.transport, "send").mockImplementation(async (request) =>
      request.type === "GetPrintMessage"
        ? { type: "Error", code: "unsupported", message: "older core" }
        : send(request),
    );
    const view = await openView(env, id);
    await waitFor(() => {
      expect(view).toHaveAttribute("data-state", "ready");
    });
    expect(view.querySelector('[data-part="print.html"]')).toBeNull();
    expect(view.querySelector('[data-part="print.text"]')).not.toBeNull();
  });

  it("lays HTML out as a document, not as text", () => {
    expect(PRINT_BASE_CSS).toContain(
      '[data-part="print.html"] { display: block; white-space: normal;',
    );
  });
});
