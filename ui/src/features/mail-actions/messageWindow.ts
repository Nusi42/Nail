/**
 * A message in its own window (R10, ADR 0264: `mail.open-window`, the
 * reader's pop-out generalised). The layout's window `message`
 * (`instances="multiple"`) shows the reader's `message-view` for the
 * message its instance key names, one window per message: in the desktop
 * app it pops out into an OS window at once, in the browser it is a window
 * of the page. Inside it the reader's widgets read that message
 * ({@link useWindowMessage}); its menus act on it like a card's.
 */
import type { MessageBody, MessageId } from "../../api/generated";
import type { ActionContext, ActionHandler } from "../../actions/registry";
import { findSummary } from "../../state/mailOps";
import { queryKeys } from "../../state/queries";
import {
  resolveWindowSpec,
  useWindowInstance,
  windowId,
  isWindowInstance,
} from "../../state/windows";
import { contextTarget } from "../menus";
import { MESSAGE_WINDOW_READER } from "../menus/targets";
import { popOutWindow } from "../popout/model";
import { popOutsAvailableKey } from "../popout/hooks";

/** The layout window kind of a message window. */
export const MESSAGE_WINDOW = "message";

/** Action: opens the selected (or the menu's) message in its own window. */
export const OPEN_WINDOW_ACTION = "mail.open-window";

/** base64url of the UTF-8 bytes, without padding (window instance keys). */
function toKey(text: string): string {
  const bytes = new TextEncoder().encode(text);
  return btoa(String.fromCharCode(...bytes))
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");
}

function fromKey(key: string): string | null {
  try {
    const binary = atob(key.replace(/-/g, "+").replace(/_/g, "/"));
    return new TextDecoder("utf-8", { fatal: true }).decode(
      Uint8Array.from(binary, (c) => c.charCodeAt(0)),
    );
  } catch {
    return null;
  }
}

/**
 * The window id of a message's window (`message:<key>`, the key the
 * message id in base64url), `null` when the id is too long for a key.
 */
export function messageWindowId(messageId: MessageId): string | null {
  const key = toKey(messageId);
  return isWindowInstance(key) ? windowId(MESSAGE_WINDOW, key) : null;
}

/** The message a window id shows, `null` for other windows. */
export function messageOfWindow(kind: string, instance: string | null): MessageId | null {
  return kind === MESSAGE_WINDOW && instance !== null ? fromKey(instance) : null;
}

/** The message of the message window the caller is rendered in, else `null`. */
export function useWindowMessage(): MessageId | null {
  const window = useWindowInstance();
  return window === null ? null : messageOfWindow(window.kind, window.instance);
}

/** The message the action opens: the menu's, else the selected one. */
function messageToOpen(ctx: ActionContext): MessageId | null {
  return contextTarget(ctx.store)?.messageId ?? ctx.store.getState().selectedMessageId;
}

/** The title of a message's pop-out: its subject, else the window's name. */
function titleOf(ctx: ActionContext, id: MessageId): string {
  const subject =
    findSummary(ctx.queryClient, id)?.subject ??
    ctx.queryClient.getQueryData<MessageBody>(queryKeys.message(id))?.headers.subject ??
    "";
  return subject.trim() === "" ? ctx.t(`window-${MESSAGE_WINDOW}`) : subject;
}

/** `mail.open-window`. */
export const openWindowAction: ActionHandler = {
  run: async (ctx) => {
    const id = messageToOpen(ctx);
    const window = id === null ? null : messageWindowId(id);
    if (id === null || window === null) return;
    ctx.store.getState().openWindow(window);
    // The desktop app: an OS window of its own.
    if (ctx.queryClient.getQueryData<boolean>(popOutsAvailableKey) !== true) return;
    const spec = resolveWindowSpec(window, ctx.layout, {});
    if (!spec.pop_out) return;
    await popOutWindow(ctx, window, titleOf(ctx, id), spec).catch(() => undefined);
  },
  // Not inside a message window: its message is open there already.
  enabled: (ctx) => {
    const id = messageToOpen(ctx);
    return (
      id !== null &&
      (contextTarget(ctx.store)?.element.closest(MESSAGE_WINDOW_READER) ?? null) === null &&
      messageWindowId(id) !== null &&
      Object.hasOwn(ctx.layout.windows, MESSAGE_WINDOW)
    );
  },
};
