/**
 * Names this feature registers (ADR 0196): the actions of the folder pane's
 * menus and the folder windows (titles `window-<name>` in `folders.ftl`).
 */

/** Action: a new folder below the menu's folder (on an account heading: at its top). */
export const FOLDER_NEW_ACTION = "folder.new";
/** Action: renames the menu's folder. */
export const FOLDER_RENAME_ACTION = "folder.rename";
/** Action: moves the menu's folder below another one. */
export const FOLDER_MOVE_ACTION = "folder.move";
/** Action: deletes the menu's folder (into Trash, or for good after asking). */
export const FOLDER_DELETE_ACTION = "folder.delete";

/** Window: the name of a new or renamed folder. */
export const FOLDER_NAME_DIALOG = "folder-name";
/** Window: where to move a folder. */
export const FOLDER_MOVE_DIALOG = "folder-move";
/** Confirmation: delete a folder for good. */
export const FOLDER_DELETE_DIALOG = "folder-delete";

/** Root part of the folder windows. */
export const FOLDER_DIALOG_PART = "folder-dialog";

// R10 (ADR 0264): the folder pane menu's new actions.

/** Action: marks every unread message of the folder as read (one batch, Undo). */
export const FOLDER_MARK_ALL_READ_ACTION = "folder.mark-all-read";
/** Action: deletes everything in a Trash or Junk folder for good (asks first). */
export const FOLDER_EMPTY_ACTION = "folder.empty";
/** Action: shows the folder's unified view in Favorites, or takes it out. */
export const FOLDER_TOGGLE_FAVORITE_ACTION = "folder.toggle-favorite";
/** Action: the folder's Properties window. */
export const FOLDER_PROPERTIES_ACTION = "folder.properties";

/** Window: a folder's counts, path, role and sync policy. */
export const FOLDER_PROPERTIES_DIALOG = "folder-properties";
