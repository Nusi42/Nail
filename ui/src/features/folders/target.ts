/**
 * The folder a folder action is about (R10, ADR 0264): the folder of the
 * folder pane's menu, else the folder the list shows. One rule for Mark
 * all as read, Empty, Run junk filter on this folder and Properties.
 */
import type { AccountId, FolderId } from "../../api/generated";
import type { ActionContext } from "../../actions/registry";
import { cachedFolder } from "../../state/mailOps";
import { contextTarget } from "../menus";

/** A folder and its account (`null` when unknown). */
export interface FolderTarget {
  id: FolderId;
  accountId: AccountId | null;
}

/** The menu's folder (`folder-tree.folder`), else the active folder; `null` without one. */
export function folderOf(ctx: Pick<ActionContext, "store" | "queryClient">): FolderTarget | null {
  const target = contextTarget(ctx.store);
  const state = ctx.store.getState();
  const id = target?.part === "folder-tree.folder" ? target.folderId : state.activeFolderId;
  if (id === null) return null;
  const accountId =
    (target?.part === "folder-tree.folder" ? target.accountId : null) ??
    cachedFolder(ctx.queryClient, id)?.account_id ??
    state.activeAccountId;
  return { id, accountId };
}
