/**
 * The folder pane menu's actions of R10 (ADR 0264), on the menu's folder
 * or the active one (`./target.ts`):
 *
 * - `folder.mark-all-read`: every unread message of the folder as one
 *   `ApplyMailAction` on its unread list (`is:unread` within the folder, so
 *   virtual folders work too and Undo restores exactly what changed); no
 *   question, the toast offers Undo.
 * - `folder.empty`: Trash and Junk only. The core counts the folder's list
 *   (`ResolveMailTargets`), the shared "Delete permanently" confirmation
 *   names the folder and says it cannot be undone, then `DeletePermanently`
 *   acts on exactly what was counted. Subfolders stay.
 * - `folder.properties`: a small window with the counts, path, role and
 *   sync policy (`./FolderProperties.tsx`).
 * - `folder.toggle-favorite`: the favorite a folder stands for
 *   ({@link favoriteOfRole}: All inboxes for every account's Inbox) added
 *   to (at its default place) or taken out of the Favorites of every
 *   folder tree of the layout, the menu naming it and which way it acts
 *   ({@link favoriteLabel}): one `UpdateLayout` with a
 *   `set-widget-option` patch per folder tree (its `favorites=`), so the
 *   layout history undoes it.
 */
import {
  DEFAULT_FAVORITES,
  FAVORITE_FOLDER_MESSAGE_IDS,
  FAVORITE_FOLDER_VALUES,
  LIST_FILTER_TERMS,
  PERMANENT_DELETE_ROLES,
  type FavoriteFolder,
  type FolderId,
  type FolderRole,
  type LayoutPatch,
  type MailAction,
  type MailList,
  type MessageTarget,
} from "../../api/generated";
import type { ActionContext } from "../../actions/registry";
import { listSelectionFor } from "../../actions/mailTargets";
import { cachedFolder } from "../../state/mailOps";
import { searchQueryOf } from "../../state/queries";
import { askDeletePermanently } from "../../widgets/DeletePermanently";
import { favoritesOption, FOLDER_TREE_WIDGET } from "../../widgets/folderPane";
import { FAVORITE_TARGETS } from "../../widgets/folderPaneState";
import { updateLayout, widgetsOfKind } from "../customization/writeBack";
import { runMailAction, runOptionsOf, showError, showMailNote } from "../mail-actions/run";
import type { Feature } from "../types";
import {
  FOLDER_EMPTY_ACTION,
  FOLDER_MARK_ALL_READ_ACTION,
  FOLDER_PROPERTIES_ACTION,
  FOLDER_PROPERTIES_DIALOG,
  FOLDER_TOGGLE_FAVORITE_ACTION,
} from "./names";
import { foldersStoreFor } from "./store";
import { folderOf } from "./target";

/** Roles `folder.empty` works on: those whose mail can be deleted for good. */
export const EMPTIED_ROLES: readonly FolderRole[] = PERMANENT_DELETE_ROLES;

/**
 * A folder's unread messages as a whole list. A list resolves all its rows,
 * whatever the query's page (`limit` only shapes the query).
 */
export function unreadList(folderId: FolderId): MailList {
  return {
    source: "search",
    query: searchQueryOf({ text: LIST_FILTER_TERMS.unread, accountId: null, folderId }, 0, 1),
    conversations: false,
    listed_folder_id: folderId,
  };
}

/**
 * A folder's whole list: the list the message list shows when it shows
 * this folder unfiltered (so its rows update at once), else its messages.
 */
export function folderList(ctx: Pick<ActionContext, "store">, folderId: FolderId): MailList {
  const shown = listSelectionFor(ctx.store).getState().list;
  if (shown !== null && shown.source !== "search" && shown.folder_id === folderId) return shown;
  return { source: "messages", folder_id: folderId };
}

/** `list` as a target that stands for all its rows. */
export const wholeList = (list: MailList): MessageTarget => ({
  kind: "list",
  list,
  except: [],
  as_of: null,
});

const MARK_READ: MailAction = { type: "mark-read", read: true };

/** Marks every unread message of the folder as read; `false` when nothing was unread. */
export async function markAllRead(ctx: ActionContext, folderId: FolderId): Promise<boolean> {
  const targets = [wholeList(unreadList(folderId))];
  try {
    const { resolution } = await ctx.client.request(
      { type: "ResolveMailTargets", targets, action: MARK_READ },
      "MailTargets",
    );
    if (resolution.messages === 0) {
      showMailNote(ctx, { id: "mail-menus-mark-all-read-none" });
      return false;
    }
    await runMailAction(ctx, { targets, source: "none" }, MARK_READ, runOptionsOf(resolution));
    return true;
  } catch (error) {
    showError(ctx, error);
    return false;
  }
}

/** The folder `folder.empty` would empty: a Trash or Junk folder. */
function emptiable(ctx: ActionContext) {
  const target = folderOf(ctx);
  const folder = target === null ? undefined : cachedFolder(ctx.queryClient, target.id);
  return folder !== undefined && EMPTIED_ROLES.includes(folder.role) ? folder : null;
}

/** The favorite that shows a folder of `role` (all accounts' folders of it), else `null`. */
export function favoriteOfRole(role: FolderRole): FavoriteFolder | null {
  const found = Object.entries(FAVORITE_TARGETS).find(
    ([, target]) => target.kind === "folder" && target.role === role,
  );
  return found ? (found[0] as FavoriteFolder) : null;
}

/**
 * Where a favorite goes when it is added back: the default Favorites in
 * their order, then the other favorites in theirs.
 */
const FAVORITE_RANKS: readonly FavoriteFolder[] = [
  ...DEFAULT_FAVORITES,
  ...FAVORITE_FOLDER_VALUES.filter((f) => !(DEFAULT_FAVORITES as readonly string[]).includes(f)),
];

/**
 * The favorites with `favorite` taken out when shown, else added at its
 * default place (before the first shown favorite that comes after it in
 * {@link FAVORITE_RANKS}), so taking one out and adding it back keeps the
 * order.
 */
export function toggledFavorites(
  current: readonly FavoriteFolder[],
  favorite: FavoriteFolder,
): FavoriteFolder[] {
  if (current.includes(favorite)) return current.filter((f) => f !== favorite);
  const rank = (f: FavoriteFolder) => FAVORITE_RANKS.indexOf(f);
  const at = current.findIndex((f) => rank(f) > rank(favorite));
  const next = [...current];
  next.splice(at < 0 ? next.length : at, 0, favorite);
  return next;
}

/** The favorite the menu's folder stands for, when the layout has a folder tree. */
function favoriteTarget(ctx: ActionContext): FavoriteFolder | null {
  const target = folderOf(ctx);
  const folder = target === null ? undefined : cachedFolder(ctx.queryClient, target.id);
  if (folder === undefined || widgetsOfKind(ctx.layout, FOLDER_TREE_WIDGET).length === 0)
    return null;
  return favoriteOfRole(folder.role);
}

/** Whether the layout's first folder tree shows `favorite` (`null`: it has none). */
function favoriteShown(layout: ActionContext["layout"], favorite: FavoriteFolder): boolean | null {
  const [first] = widgetsOfKind(layout, FOLDER_TREE_WIDGET);
  return first === undefined
    ? null
    : favoritesOption(first.node.options.favorites).includes(favorite);
}

/**
 * The menu's text for the favorite of the menu's folder: "Show “All
 * inboxes” in Favorites" or "Remove “All inboxes” from Favorites" (the
 * favorite stands for that folder of every account).
 */
function favoriteLabel(ctx: ActionContext): string | null {
  const favorite = favoriteTarget(ctx);
  const shown = favorite === null ? null : favoriteShown(ctx.layout, favorite);
  if (favorite === null || shown === null) return null;
  return ctx.t(shown ? "mail-menus-favorite-remove" : "mail-menus-favorite-add", {
    favorite: ctx.t(FAVORITE_FOLDER_MESSAGE_IDS[favorite]),
  });
}

/**
 * The patches that add `favorite` to (or take it out of) every folder
 * tree's favorites; whether it is added follows the first folder tree.
 */
export function favoritePatches(
  layout: ActionContext["layout"],
  favorite: FavoriteFolder,
): LayoutPatch[] {
  const shown = favoriteShown(layout, favorite);
  if (shown === null) return [];
  const add = !shown;
  return widgetsOfKind(layout, FOLDER_TREE_WIDGET).map(({ ref, node }) => {
    const current = favoritesOption(node.options.favorites);
    const next = current.includes(favorite) === add ? current : toggledFavorites(current, favorite);
    return { op: "set-widget-option", node: ref, option: "favorites", value: next.join(" ") };
  });
}

/** The handlers. */
export const folderMenuActions: Feature["actions"] = {
  [FOLDER_MARK_ALL_READ_ACTION]: {
    run: async (ctx) => {
      const folder = folderOf(ctx);
      if (folder !== null) await markAllRead(ctx, folder.id);
    },
    // Hidden when the folder is known to have nothing unread.
    enabled: (ctx) => {
      const folder = folderOf(ctx);
      return folder !== null && cachedFolder(ctx.queryClient, folder.id)?.unread !== 0;
    },
  },
  [FOLDER_EMPTY_ACTION]: {
    run: async (ctx) => {
      const folder = emptiable(ctx);
      if (folder === null) return;
      const targets = [wholeList(folderList(ctx, folder.id))];
      await askDeletePermanently(ctx, { targets, source: "none" }, folder);
    },
    enabled: (ctx) => {
      const folder = emptiable(ctx);
      return folder !== null && folder.total > 0;
    },
  },
  [FOLDER_PROPERTIES_ACTION]: {
    run: (ctx) => {
      const folder = folderOf(ctx);
      if (folder === null) return;
      foldersStoreFor(ctx.store).getState().showProperties(folder);
      ctx.store.getState().openWindow(FOLDER_PROPERTIES_DIALOG);
    },
    enabled: (ctx) => {
      const folder = folderOf(ctx);
      return folder !== null && cachedFolder(ctx.queryClient, folder.id) !== undefined;
    },
  },
  [FOLDER_TOGGLE_FAVORITE_ACTION]: {
    run: async (ctx) => {
      const favorite = favoriteTarget(ctx);
      if (favorite === null) return;
      try {
        await updateLayout(ctx.client, favoritePatches(ctx.layout, favorite));
      } catch (error) {
        showError(ctx, error);
      }
    },
    // Hidden for folders no favorite stands for (e.g. a user folder).
    enabled: (ctx) => favoriteTarget(ctx) !== null,
    label: favoriteLabel,
  },
};
