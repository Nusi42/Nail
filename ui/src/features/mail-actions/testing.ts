/**
 * Test helpers of the R10 mail menu actions (only tests import this file):
 * an action context on the mock core, a menu "open" on a target (its
 * actions read the target like the menu host's), running and asking an
 * action of the app registry, and a layout menu built from action ids.
 */
import { act } from "@testing-library/react";
import type { MenuItem, Request, ResolvedLayout } from "../../api/generated";
import { FRAME_MENU_EVENT, type FrameMenu } from "../../theme/frameHeight";
import type { ActionContext } from "../../actions/registry";
import { queryKeys } from "../../state/queries";
import type { Env } from "../../test/harness";
import { must } from "../../test/must";
import { menuStoreFor, type ContextTarget } from "../menus";
import { appRegistry } from "../registry";

/** The context the app's actions get, on `env`'s mock core. */
export function ctxOf(env: Env): ActionContext {
  return {
    store: env.store,
    queryClient: env.queryClient,
    client: env.client,
    layout: env.transport.data.layout,
    t: (id: string) => id,
    locale: "en",
  };
}

/** Shows a context menu on `target` (nothing rendered): the actions' `contextTarget`. */
export function menuOn(env: Env, target: Partial<ContextTarget> & Pick<ContextTarget, "part">) {
  const full: ContextTarget = {
    element: document.createElement("div"),
    messageId: null,
    threadId: null,
    folderId: null,
    accountId: null,
    attachment: null,
    child: false,
    card: false,
    ...target,
  };
  act(() => {
    menuStoreFor(env.store)
      .getState()
      .show({
        menu: { name: `context:${target.part}`, items: [], hidden: [] },
        target: full,
        x: 0,
        y: 0,
        returnFocus: null,
        keyboard: false,
      });
  });
}

/** A mail frame's title in the tests (data, not a text of the app). */
export const FRAME_TITLE = "frame";

/** A mail frame's script reports a right-click (ADR 0212; R10: on a link, its link). */
export function frameMenu(frame: HTMLIFrameElement, menu: Partial<FrameMenu>): void {
  const detail: FrameMenu = { x: 4, y: 6, button: 2, text: "", link: null, address: null, ...menu };
  act(() => {
    frame.dispatchEvent(new CustomEvent(FRAME_MENU_EVENT, { bubbles: true, detail }));
  });
}

/** Whether the app's action `id` can run now. */
export function isEnabled(env: Env, id: string): boolean {
  return must(appRegistry.actions[id]).enabled?.(ctxOf(env), []) ?? true;
}

/** Runs the app's action `id` and waits for it. */
export async function runAction(env: Env, id: string): Promise<void> {
  await act(async () => {
    await must(appRegistry.actions[id]).run(ctxOf(env), []);
  });
}

/** The requests of one type the mock core received. */
export function requestsOf<T extends Request["type"]>(
  env: Env,
  type: T,
): Extract<Request, { type: T }>[] {
  return env.transport.requests.filter((r): r is Extract<Request, { type: T }> => r.type === type);
}

/** `layout` with the menu `name` holding these actions (whatever the default layout has). */
export function withMenu(layout: ResolvedLayout, name: string, actions: readonly string[]): void {
  layout.menus[name] = actions.map((action): MenuItem => ({
    type: "action",
    action,
    args: [],
    label: null,
    icon: null,
  }));
}

/** The mock's personal account and its Junk folder. */
export const PERSONAL = "acc-personal";
export const PERSONAL_JUNK = `${PERSONAL}/Junk`;

/** The mock's accounts and the personal account's folders in the cache, as the app loads them. */
export function loadFolders(env: Env): void {
  const { accounts, folders } = env.transport.data;
  env.queryClient.setQueryData(queryKeys.accounts, accounts);
  env.queryClient.setQueryData(
    queryKeys.folders(PERSONAL),
    folders.filter((f) => f.account_id === PERSONAL),
  );
}
