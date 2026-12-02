/**
 * The junk filter on demand (R10, ADR 0264): `junk.run` checks the
 * selected messages (the menu's row or card, the picked rows, "select
 * all"), `junk.run-folder` the whole list of a folder (the folder pane's
 * menu, else the active folder). One `RunJunkFilter`: the core scores the
 * messages with each account's classifier without training it, skips what
 * the user already decided, moves (or marks) the junk as one batch; the
 * toast says what it checked and found, with Undo.
 *
 * Both actions are hidden until a classifier of the accounts concerned has
 * its minimum training (`JunkStatus.ready`): `JunkReadiness` keeps the
 * statuses of every account loaded, so the menus can ask synchronously.
 */
import { useQueries, type QueryClient } from "@tanstack/react-query";
import type {
  Account,
  AccountId,
  FolderId,
  JunkRunResult,
  JunkStatus,
  MessageTarget,
} from "../../api/generated";
import { ALL_ACCOUNTS } from "../../api/contract";
import { currentTargets, type ActionTargets } from "../../actions/mailTargets";
import type { ActionContext } from "../../actions/registry";
import { cachedFolder, findSummary, refreshAfterAction } from "../../state/mailOps";
import { queryKeys, useAccounts, useClient } from "../../state/queries";
import { invalidateJunk, junkStatusQuery, triageKeys } from "../triage/queries";
import { folderOf } from "../folders/target";
import type { Feature } from "../types";
import { showError, showMailNote } from "./run";

/** Action: the junk filter on the selected messages. */
export const JUNK_RUN_ACTION = "junk.run";
/** Action: the junk filter on a folder's whole list. */
export const JUNK_RUN_FOLDER_ACTION = "junk.run-folder";

/** Roles whose mail the filter never checks (the core skips it anyway). */
const UNCHECKED_ROLES = new Set(["junk", "trash"]);

/** The cached junk status of an account (`undefined` until loaded). */
function junkStatusOf(queryClient: QueryClient, accountId: AccountId): JunkStatus | undefined {
  return queryClient.getQueryData<JunkStatus>(triageKeys.junk(accountId));
}

/**
 * Whether the junk filter can run for `accountId`: its classifier is
 * ready, or (`null`: a virtual or unified view) any account's is.
 */
export function junkReadyFor(queryClient: QueryClient, accountId: AccountId | null): boolean {
  if (accountId !== null && accountId !== ALL_ACCOUNTS) {
    const status = junkStatusOf(queryClient, accountId);
    if (status !== undefined) return status.ready;
  }
  const accounts = queryClient.getQueryData<Account[]>(queryKeys.accounts) ?? [];
  return accounts.some((a) => junkStatusOf(queryClient, a.id)?.ready === true);
}

/** The account of the selected (or the menu's) message, `null` when unknown. */
function selectionAccount(ctx: ActionContext): AccountId | null {
  const id = ctx.store.getState().selectedMessageId;
  return id === null ? null : (findSummary(ctx.queryClient, id)?.account_id ?? null);
}

/** The folder `junk.run-folder` runs on (`null`: none, or Junk / Trash). */
function folderToRun(ctx: ActionContext): { id: FolderId; accountId: AccountId | null } | null {
  const folder = folderOf(ctx);
  if (folder === null) return null;
  const role = cachedFolder(ctx.queryClient, folder.id)?.role ?? null;
  return role !== null && UNCHECKED_ROLES.has(role) ? null : folder;
}

/** The whole list of a folder, as `RunJunkFilter` takes it. */
function folderTarget(folderId: FolderId): MessageTarget {
  return {
    kind: "list",
    list: { source: "messages", folder_id: folderId },
    except: [],
    as_of: null,
  };
}

/** The toast's text of a run. */
export function junkRunNote(result: JunkRunResult): { id: string; args: Record<string, number> } {
  const { checked, found, moved, marked, not_ready: notReady } = result;
  return {
    id: found === 0 ? "mail-menus-junk-run-none" : "mail-menus-junk-run-found",
    args: { checked, found, moved, marked, notReady },
  };
}

/** Runs the junk filter on `targets` and reports it in the toast. */
export async function runJunkFilter(ctx: ActionContext, targets: ActionTargets): Promise<void> {
  if (targets.targets.length === 0) return;
  let result: JunkRunResult;
  try {
    ({ result } = await ctx.client.request(
      { type: "RunJunkFilter", targets: [...targets.targets] },
      "JunkFilterRan",
    ));
  } catch (error) {
    showError(ctx, error);
    return;
  }
  if (result.op_ids.length > 0) ctx.store.getState().opQueued(result.op_ids);
  if (result.message_ids.length > 0) {
    refreshAfterAction(ctx.queryClient);
    invalidateJunk(ctx.queryClient);
  }
  showMailNote(ctx, junkRunNote(result), {
    batchId: result.batch_id,
    undoUntil: result.undo_until,
  });
}

/** The handlers. */
export const junkRunActions: Feature["actions"] = {
  [JUNK_RUN_ACTION]: {
    run: (ctx) => runJunkFilter(ctx, currentTargets(ctx.store)),
    enabled: (ctx) =>
      currentTargets(ctx.store).targets.length > 0 &&
      junkReadyFor(ctx.queryClient, selectionAccount(ctx)),
  },
  [JUNK_RUN_FOLDER_ACTION]: {
    run: async (ctx) => {
      const folder = folderToRun(ctx);
      if (folder === null) return;
      await runJunkFilter(ctx, { targets: [folderTarget(folder.id)], source: "none" });
    },
    enabled: (ctx) => {
      const folder = folderToRun(ctx);
      return folder !== null && junkReadyFor(ctx.queryClient, folder.accountId);
    },
  },
};

/** Keeps every account's junk status loaded (the actions above ask the cache). */
export function JunkReadiness() {
  const client = useClient();
  const accounts = useAccounts().data ?? [];
  useQueries({
    queries: accounts.filter((a) => a.kind !== "virtual").map((a) => junkStatusQuery(client, a.id)),
  });
  return null;
}
