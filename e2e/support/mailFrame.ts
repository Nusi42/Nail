import { expect, type FrameLocator, type Locator } from "@playwright/test";
import { FRAME_SCRIPT } from "../../ui/src/api/generated/constants";

/**
 * Asserts that the mail document in `frame` holds no script of the mail's
 * own: its one script is the reader's frame script (ADR 0212).
 */
export async function expectOnlyFrameScript(frame: FrameLocator): Promise<void> {
  const scripts = frame.locator("script");
  await expect(scripts).toHaveCount(1);
  expect(await scripts.textContent()).toBe(FRAME_SCRIPT);
}

/**
 * Waits until the reader's mail frame `frame` (`<iframe>`) is measured: its
 * document's frame script ran and the reader took a message from that very
 * window (ADR 0164). Hover and link reports reach the reader from then on;
 * a hover sent before (the frame still loading or growing to its height)
 * can be lost, and the pointer does not move again by itself (R11).
 */
export async function expectFrameMeasured(frame: Locator): Promise<void> {
  await expect(frame).toHaveAttribute("data-state", /(^|\s)measured(\s|$)/);
}
