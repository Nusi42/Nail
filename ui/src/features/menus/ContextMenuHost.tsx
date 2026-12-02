/**
 * Mounted once in the app shell: opens the layout's context menu for the
 * part under a right-click (and for keyboard `contextmenu` events), renders
 * the open menu without the actions that do not apply to its target (M5b)
 * and runs its actions with the menu's target as context.
 *
 * ADR 0184: the one `contextmenu` handler of the app. It cancels every
 * right-click — the browser's (WebView2's) menu never shows — and opens
 * Nail's menu for the place, or nothing. A mail frame's document (opaque
 * origin, ADR 0212) cancels its own right-click in its script and asks for
 * the menu; its `<iframe>` then dispatches `FRAME_MENU_EVENT` with the
 * point and the selected text, and this host opens the text menu — or,
 * on a link without selected text (R10, ADR 0264), the link's menu
 * (`message-view.link`) or a `mailto:` address's (`message-view.address`).
 *
 * Shift+F10 and the menu key are ordinary key bindings of the action
 * `menu.context` (default layout), so they can be rebound.
 *
 * Dynamic submenus (R2, ADR 0222): the features' menu sources
 * (`appRegistry.menuSources`, provided by the app as
 * `MenuSourcesContext`) load their entries
 * with the actions' context while the menu is open, so they read its
 * target; entries that do not apply are dropped like the layout's.
 */
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useContext, useEffect, useMemo } from "react";
import type { JsonValue } from "../../api/generated";
import type { ActionContext } from "../../actions/registry";
import { useActions } from "../../actions/ActionsProvider";
import { useLocale, useT } from "../../i18n/I18nProvider";
import { useLayoutConfig } from "../../layout/LayoutContext";
import { useClient } from "../../state/queries";
import { useUiStoreApi } from "../../state/uiStore";
import { ContextMenu } from "./ContextMenu";
import { withEditShortcuts } from "./editing";
import { expandSlots, withoutConversationShortcuts, withoutDisabled } from "./resolve";
import { menuSourceFor, MenuSourcesContext, type MenuSourceLoader } from "./sources";
import { menuStoreFor, openContextMenu, openTargetMenu, openTextMenu, useMenu } from "./store";
import { frameLinkTarget, TEXT_PART } from "./targets";
import { FRAME_MENU_EVENT, type FrameMenu } from "../../theme/frameHeight";

/** Whether a `contextmenu` event came from the keyboard (no pointer position). */
const fromKeyboard = (event: Pick<MouseEvent, "clientX" | "clientY" | "button">) =>
  event.clientX === 0 && event.clientY === 0 && event.button !== 2;

export function ContextMenuHost() {
  const t = useT();
  const locale = useLocale();
  const ui = useUiStoreApi();
  const client = useClient();
  const queryClient = useQueryClient();
  const layout = useLayoutConfig();
  const { dispatch, isEnabled } = useActions();
  const open = useMenu((s) => s.open);
  const sourceRegistry = useContext(MenuSourcesContext);

  const sources = useMemo((): MenuSourceLoader => {
    const ctx: ActionContext = { client, store: ui, queryClient, layout, t, locale };
    return {
      has: (action) => menuSourceFor(sourceRegistry, action) !== null,
      load: async (action) => {
        const entries = (await menuSourceFor(sourceRegistry, action)?.load(ctx)) ?? [];
        return withoutDisabled(entries, isEnabled);
      },
      runsWhenEmpty: (action) => menuSourceFor(sourceRegistry, action)?.runsWhenEmpty === true,
    };
  }, [sourceRegistry, client, ui, queryClient, layout, t, locale, isEnabled]);

  useEffect(() => {
    const onContextMenu = (event: MouseEvent) => {
      // A menu of a part's own (a toolbar's) opened already.
      if (event.defaultPrevented) return;
      event.preventDefault();
      const element = event.target instanceof Element ? event.target : null;
      const point = fromKeyboard(event) ? null : { x: event.clientX, y: event.clientY };
      openContextMenu(ui, layout, element, { point });
    };
    // Mail frames: the text menu, placed in the page's coordinates.
    const onFrameMenu = (event: Event) => {
      const frame = event.target;
      if (!(frame instanceof HTMLIFrameElement) || !(event instanceof CustomEvent)) return;
      const menu = event.detail as FrameMenu;
      const keyboard = fromKeyboard({ clientX: menu.x, clientY: menu.y, button: menu.button });
      const rect = frame.getBoundingClientRect();
      const inside = keyboard ? { x: 0, y: 0 } : { x: menu.x, y: menu.y };
      const options = { point: { x: rect.left + inside.x, y: rect.top + inside.y }, keyboard };
      // R10 (ADR 0264): on a link without selected text, the link's (or a
      // `mailto:` address's) menu.
      if (
        menu.text === "" &&
        menu.link !== null &&
        openTargetMenu(ui, layout, frameLinkTarget(frame, menu.link), options)
      ) {
        return;
      }
      openTextMenu(ui, layout, frame, options, {
        range: null,
        field: null,
        frame: { text: menu.text, window: frame.contentWindow },
      });
    };
    const listening = new AbortController();
    const { signal } = listening;
    document.addEventListener("contextmenu", onContextMenu, { signal });
    document.addEventListener(FRAME_MENU_EVENT, onFrameMenu, { signal });
    return () => {
      listening.abort();
    };
  }, [ui, layout]);

  const close = useCallback(
    (restoreFocus: boolean) => {
      menuStoreFor(ui).getState().close(restoreFocus);
    },
    [ui],
  );

  const run = useCallback(
    (action: string, args: readonly JsonValue[]) => {
      // The handler reads the menu's target synchronously, before the close.
      const done = dispatch(action, args);
      close(true);
      void done;
    },
    [dispatch, close],
  );

  // Actions that do not apply to the target are hidden, not greyed out.
  // R10 (ADR 0264): slots are filled first (`slot "plugins"`: nothing yet).
  const enabled = open
    ? withoutDisabled(
        expandSlots(open.menu.items, () => [], open.menu.hidden),
        isEnabled,
      )
    : [];
  // The text menu shows the editing keys; a card's actions act on its
  // message, not on the conversation the keys reach.
  const items =
    open?.target.part === TEXT_PART
      ? withEditShortcuts(enabled)
      : open?.target.card
        ? withoutConversationShortcuts(enabled)
        : enabled;
  useEffect(() => {
    if (open && items.length === 0) close(true);
  }, [open, items.length, close]);

  if (!open || items.length === 0) return null;
  return (
    <ContextMenu
      key={`${open.menu.name}-${String(open.x)}-${String(open.y)}`}
      items={items}
      label={t(`context-menu-label-${open.target.part.replaceAll(".", "-")}`)}
      x={open.x}
      y={open.y}
      focusOnOpen
      onRun={run}
      onClose={close}
      sources={sources}
    />
  );
}
