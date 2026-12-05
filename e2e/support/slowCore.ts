import type { Page } from "@playwright/test";
import type { Request, RpcRequest, ServerMessage } from "../../ui/src/api/generated";

/**
 * Holds the core's answers to the page's requests of `type` back for
 * `delayMs`, as a busy machine does (R15); events and other answers pass at
 * once. A test that reads the screen before the answer arrived then sees
 * the state in between on every run, and a change the core announces while
 * the answer is on its way arrives first. Call before the page opens the app.
 */
export async function slowAnswers(
  page: Page,
  type: Request["type"],
  delayMs: number,
): Promise<void> {
  await page.routeWebSocket(/\/api\/ws$/, (ws) => {
    const upstream = ws.connectToServer();
    const held = new Set<number>();
    ws.onMessage((message) => {
      if (typeof message === "string") {
        const frame = JSON.parse(message) as Partial<RpcRequest>;
        if (frame.request?.type === type && frame.id !== undefined) held.add(frame.id);
      }
      upstream.send(message);
    });
    upstream.onMessage((message) => {
      const frame = typeof message === "string" ? (JSON.parse(message) as ServerMessage) : null;
      if (frame?.kind === "response" && held.delete(frame.id)) {
        setTimeout(() => {
          ws.send(message);
        }, delayMs);
      } else {
        ws.send(message);
      }
    });
  });
}
