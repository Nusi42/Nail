/**
 * The menu of the rail's account button, "you and Nail" (R8, R9): the
 * accounts to show in the mail view ("All accounts" first when there is
 * one, the shown account marked), then the layout's menu
 * `context:nav-rail.account` (`defaults/layout.kdl`: Accounts…, Add
 * account | What's new, Check for updates, About Nail), without the
 * actions that do not apply here (Check for updates outside the desktop
 * app).
 *
 * The accounts are the user's data, so they are built here at run time
 * (like the rules submenu), not in `layout.kdl`: choices (local items:
 * `menuitemradio`, the shown one `aria-checked`) that run
 * `SHOW_ACCOUNT_ACTION`. Everything else comes from the layout.
 */
import { ALL_ACCOUNTS } from "../../api/contract";
import type { Account, AccountId, JsonValue, ResolvedLayout } from "../../api/generated";
import { usesWidget } from "../../layout/views";
import { FOLDER_TREE_WIDGET } from "../../widgets/folderPane";
import type { MenuEntry } from "../menus/ContextMenu";
import { contextMenuName, resolveMenu, withoutDisabled } from "../menus/resolve";

/** Shows an account (argument: its id) in the mail view. */
export const SHOW_ACCOUNT_ACTION = "shell.show-account";

/** The part of the rail's account button; its menu is the layout's `context:<part>`. */
export const ACCOUNT_BUTTON_PART = "nav-rail.account";

/** The layout menu after the accounts (`context:nav-rail.account`). */
export const ACCOUNT_MENU = contextMenuName(ACCOUNT_BUTTON_PART);

/** The key context whose bindings the menu shows as shortcuts. */
const ACCOUNT_MENU_KEYS = "global";

/**
 * The view `SHOW_ACCOUNT_ACTION` shows: the first whose window lists folders
 * (has the folder pane, which lists the accounts' folders).
 */
export function accountView(layout: ResolvedLayout): string | null {
  for (const [id, def] of Object.entries(layout.views)) {
    const breakpoints = Object.hasOwn(layout.windows, def.window) ? layout.windows[def.window] : [];
    if ((breakpoints ?? []).some((bp) => usesWidget(bp.root, FOLDER_TREE_WIDGET))) return id;
  }
  return null;
}

/** What the account menu needs of the app: texts, running and checking actions. */
export interface AccountMenuHost {
  /** The localized name of "All accounts". */
  allAccounts: string;
  run: (action: string, args: JsonValue[]) => void;
  /** Whether a layout action applies now (others are left out). */
  isEnabled: (action: string, args: readonly JsonValue[]) => boolean;
}

/** The name the rail and the menu show for an account. */
export function accountName(account: Account, allAccounts: string): string {
  return account.id === ALL_ACCOUNTS ? allAccounts : account.name || account.email;
}

/** The menu's entries for `accounts` while `active` is shown. */
export function accountMenuItems(
  layout: ResolvedLayout,
  accounts: readonly Account[],
  active: AccountId | null,
  host: AccountMenuHost,
): MenuEntry[] {
  const entry = (account: Account): MenuEntry => ({
    type: "item",
    id: account.id,
    label: accountName(account, host.allAccounts),
    checked: account.id === active,
    onSelect: () => {
      host.run(SHOW_ACCOUNT_ACTION, [account.id]);
    },
  });
  const all = accounts.filter((a) => a.id === ALL_ACCOUNTS);
  const rest = accounts.filter((a) => a.id !== ALL_ACCOUNTS);
  const choices = [...all.map(entry), ...rest.map(entry)];
  const menu = resolveMenu(layout, ACCOUNT_MENU, ACCOUNT_MENU_KEYS);
  const items = menu === null ? [] : withoutDisabled(menu.items, host.isEnabled);
  if (items.length === 0) return choices;
  if (choices.length === 0) return items;
  return [...choices, { type: "separator" }, ...items];
}
