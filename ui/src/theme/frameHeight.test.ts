/** What mail frames report (P3, ADR 0164; ADR 0212). */
import { FRAME_MENU_MESSAGE, MAX_FRAME_LINK_TEXT } from "../api/generated";
import frameVectors from "../../../crates/nail-api/fixtures/ts-vectors/frame.json";
import { describeVectors } from "../test/vectors";
import {
  clampFrameHeight,
  FrameHeightGuard,
  frameLinkAddress,
  frameMenuOf,
  mailtoAddress,
  OPAQUE_ORIGIN,
  FRAME_HEIGHT_MESSAGE,
  frameHeightOf,
  MAIL_FRAME_SANDBOX,
  MAX_FRAME_HEIGHT,
} from "./frameHeight";

const SANDBOX = "https://nail.local:4781";

describe("frame heights", () => {
  const frame = {} as Window;
  const event = (data: unknown, source: unknown = frame, origin = SANDBOX) =>
    ({ data, source, origin }) as Pick<MessageEvent, "data" | "origin" | "source">;

  it("accepts only its own frame's message from the sandbox origin", () => {
    expect(
      frameHeightOf(event({ type: FRAME_HEIGHT_MESSAGE, height: 812.4 }), frame, SANDBOX),
    ).toBe(813);
    expect(
      frameHeightOf(event({ type: FRAME_HEIGHT_MESSAGE, height: 10 }, {}), frame, SANDBOX),
    ).toBe(null);
    expect(
      frameHeightOf(
        event({ type: FRAME_HEIGHT_MESSAGE, height: 10 }, frame, "https://evil"),
        frame,
        SANDBOX,
      ),
    ).toBe(null);
    expect(frameHeightOf(event({ type: "other", height: 10 }), frame, SANDBOX)).toBe(null);
    expect(frameHeightOf(event({ type: FRAME_HEIGHT_MESSAGE, height: "9" }), frame, SANDBOX)).toBe(
      null,
    );
    expect(frameHeightOf(event("nail-frame-height"), frame, SANDBOX)).toBe(null);
    expect(frameHeightOf(event({ type: FRAME_HEIGHT_MESSAGE, height: 1 }), null, SANDBOX)).toBe(
      null,
    );
  });

  it("accepts its own frame's message from the opaque origin the sandbox gives it", () => {
    expect(
      frameHeightOf(
        event({ type: FRAME_HEIGHT_MESSAGE, height: 300 }, frame, OPAQUE_ORIGIN),
        frame,
        SANDBOX,
      ),
    ).toBe(300);
    // Another window with an opaque origin is still not the frame.
    expect(
      frameHeightOf(
        event({ type: FRAME_HEIGHT_MESSAGE, height: 300 }, {}, OPAQUE_ORIGIN),
        frame,
        SANDBOX,
      ),
    ).toBe(null);
  });

  it("clamps heights", () => {
    expect(clampFrameHeight(-5)).toBe(0);
    expect(clampFrameHeight(Number.NaN)).toBe(0);
    expect(clampFrameHeight(1e9)).toBe(MAX_FRAME_HEIGHT);
  });

  it("never combines scripts with the app's origin", () => {
    expect(MAIL_FRAME_SANDBOX.split(" ")).toEqual(["allow-scripts"]);
  });
});

describe("frame menus", () => {
  const frame = {} as Window;
  const event = (data: unknown, source: unknown = frame) =>
    ({ data, source, origin: OPAQUE_ORIGIN }) as Pick<MessageEvent, "data" | "origin" | "source">;
  const menu = { type: FRAME_MENU_MESSAGE, x: 12, y: 30, button: 2, text: "Hello" };

  it("accepts its own frame's menu with the contract's shape", () => {
    expect(frameMenuOf(event(menu), frame, OPAQUE_ORIGIN)).toEqual({
      x: 12,
      y: 30,
      button: 2,
      text: "Hello",
      link: null,
      address: null,
    });
    expect(frameMenuOf(event(menu, {}), frame, OPAQUE_ORIGIN)).toBe(null);
    expect(frameMenuOf(event({ ...menu, x: "12" }), frame, OPAQUE_ORIGIN)).toBe(null);
    expect(frameMenuOf(event({ ...menu, button: null }), frame, OPAQUE_ORIGIN)).toBe(null);
    expect(frameMenuOf(event({ ...menu, text: 3 }), frame, OPAQUE_ORIGIN)).toBe(null);
    expect(frameMenuOf(event({ ...menu, type: FRAME_HEIGHT_MESSAGE }), frame, OPAQUE_ORIGIN)).toBe(
      null,
    );
  });
});

describe("frame menus on links (R10, ADR 0264)", () => {
  const frame = {} as Window;
  const event = (data: unknown) =>
    ({ data, source: frame, origin: OPAQUE_ORIGIN }) as Pick<
      MessageEvent,
      "data" | "origin" | "source"
    >;
  const menu = { type: FRAME_MENU_MESSAGE, x: 1, y: 2, button: 2, text: "" };

  it("reports the link and the address of a mailto: link", () => {
    const link = { href: "https://example.com/a", index: 2, text: "Example" };
    expect(frameMenuOf(event({ ...menu, link }), frame, OPAQUE_ORIGIN)).toMatchObject({
      link,
      address: null,
    });
    const mailto = { href: "mailto:ann@example.com?subject=Hi", index: 0, text: " Ann Example " };
    expect(frameMenuOf(event({ ...menu, link: mailto }), frame, OPAQUE_ORIGIN)).toMatchObject({
      link: mailto,
      address: { address: "ann@example.com", name: "Ann Example" },
    });
    // The address itself as the link's text names no one.
    expect(
      frameLinkAddress({ href: "mailto:ann@example.com", index: 0, text: "ann@example.com" }),
    ).toEqual({ address: "ann@example.com", name: null });
  });

  it("ignores a malformed link and cuts a long text", () => {
    for (const link of [null, "x", { href: 1, index: 0, text: "" }, { href: "a", text: "" }]) {
      expect(frameMenuOf(event({ ...menu, link }), frame, OPAQUE_ORIGIN)?.link).toBe(null);
    }
    const long = {
      href: "https://example.com/",
      index: 0,
      text: "x".repeat(MAX_FRAME_LINK_TEXT + 9),
    };
    expect(
      frameMenuOf(event({ ...menu, link: long }), frame, OPAQUE_ORIGIN)?.link?.text,
    ).toHaveLength(MAX_FRAME_LINK_TEXT);
  });
});

describeVectors("mail frame links", frameVectors, { mailtoAddress });

describe("the frame height guard", () => {
  it("follows the content up and down", () => {
    const guard = new FrameHeightGuard();
    expect(guard.accept(100)).toBe(100);
    expect(guard.accept(100)).toBe(null);
    expect(guard.accept(400)).toBe(400);
    expect(guard.accept(250)).toBe(250);
  });

  it("settles a flip-flop at the larger height", () => {
    const guard = new FrameHeightGuard();
    expect(guard.accept(500)).toBe(500);
    expect(guard.accept(300)).toBe(300);
    expect(guard.accept(500)).toBe(500);
    // It would shrink again: it stays.
    expect(guard.accept(300)).toBe(null);
    expect(guard.accept(600)).toBe(600);
    // A new width or document starts over.
    guard.reset();
    expect(guard.accept(300)).toBe(300);
  });

  it("stops a runaway (content that grows with its frame)", () => {
    const guard = new FrameHeightGuard();
    let height = 200;
    expect(guard.accept(height)).toBe(height);
    let applied = height;
    for (let step = 0; step < 200; step += 1) {
      height += 24;
      applied = guard.accept(height) ?? applied;
    }
    expect(applied).toBeLessThan(200 + 24 * 45);
    // Different steps (images loading one after another) are no runaway.
    const images = new FrameHeightGuard();
    let last = 0;
    for (const h of [100, 180, 400, 460, 900, 1010]) last = images.accept(h) ?? last;
    expect(last).toBe(1010);
  });
});
