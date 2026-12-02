/**
 * R10 (ADR 0264): the folder pane menu's new actions against the mock core
 * — Mark all as read (one batch on the folder's unread list, no question,
 * Undo), Empty (Trash / Junk only, asks naming the folder, deletes exactly
 * what was counted), Properties (counts, path, role, sync) — and the
 * favorites toggle (one `set-widget-option` per folder tree).
 */
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { LIST_FILTER_TERMS, type Folder } from "../../api/generated";
import { listSelectionFor } from "../../actions/mailTargets";
import { WindowLayer } from "../../layout/WindowLayer";
import { createEnv, renderWithProviders, type Env } from "../../test/harness";
import { must } from "../../test/must";
import { INBOX } from "../../test/mockIds";
import { mailActionsStoreFor } from "../mail-actions/store";
import { MailActionToast } from "../mail-actions/Toast";
import {
  ctxOf,
  isEnabled,
  loadFolders,
  menuOn,
  PERSONAL,
  PERSONAL_JUNK,
  requestsOf,
  runAction,
} from "../mail-actions/testing";
import { favoriteOfRole, folderList, toggledFavorites, unreadList } from "./folderActions";
import { roleMessageId } from "./FolderProperties";
import {
  FOLDER_EMPTY_ACTION,
  FOLDER_MARK_ALL_READ_ACTION,
  FOLDER_PROPERTIES_ACTION,
  FOLDER_TOGGLE_FAVORITE_ACTION,
} from "./names";
import { folderOf } from "./target";
import { widgetsOfKind } from "../customization/writeBack";
import { appRegistry } from "../registry";
import { favoritesOption } from "../../widgets/folderPane";

const TRASH = `${PERSONAL}/Trash`;

/** Opens the folder pane's menu on `folderId`. */
const menuOnFolder = (env: Env, folderId: string) => {
  menuOn(env, { part: "folder-tree.folder", folderId, accountId: PERSONAL });
};
const enabled = isEnabled;
const run = runAction;
const requests = requestsOf;
const folderNamed = (env: Env, id: string): Folder =>
  must(env.transport.data.folders.find((f) => f.id === id));

function setup(state: Parameters<typeof createEnv>[0] = {}) {
  const env = createEnv({
    state: { activeAccountId: PERSONAL, activeFolderId: INBOX },
    ...state,
  });
  loadFolders(env);
  return env;
}

describe("the folder a folder action is about", () => {
  it("is the menu's folder, else the active one", () => {
    const env = setup();
    expect(folderOf(ctxOf(env))).toEqual({ id: INBOX, accountId: PERSONAL });
    menuOnFolder(env, PERSONAL_JUNK);
    expect(folderOf(ctxOf(env))).toEqual({ id: PERSONAL_JUNK, accountId: PERSONAL });
  });

  it("is the list the message list shows when it shows the folder unfiltered", () => {
    const env = setup();
    expect(folderList(ctxOf(env), PERSONAL_JUNK)).toEqual({
      source: "messages",
      folder_id: PERSONAL_JUNK,
    });
    listSelectionFor(env.store)
      .getState()
      .setList({ source: "conversations", folder_id: PERSONAL_JUNK });
    expect(folderList(ctxOf(env), PERSONAL_JUNK)).toEqual({
      source: "conversations",
      folder_id: PERSONAL_JUNK,
    });
    expect(unreadList(PERSONAL_JUNK)).toMatchObject({
      source: "search",
      query: { text: LIST_FILTER_TERMS.unread, folder_id: PERSONAL_JUNK, account_id: null },
      conversations: false,
      listed_folder_id: PERSONAL_JUNK,
    });
  });
});

describe("Mark all as read (folder.mark-all-read)", () => {
  it("marks the unread mail of the menu's folder in one batch, without asking, and undoes", async () => {
    const env = setup();
    renderWithProviders(<MailActionToast />, env);
    const unread = () =>
      env.transport.data.messages.filter((m) => m.folder_id === INBOX && !m.flags.seen);
    const before = unread().map((m) => m.id);
    expect(before.length).toBeGreaterThan(0);
    menuOnFolder(env, INBOX);
    expect(enabled(env, FOLDER_MARK_ALL_READ_ACTION)).toBe(true);
    await run(env, FOLDER_MARK_ALL_READ_ACTION);

    // Counted on the unread list, then one action on exactly that.
    const [resolve] = requests(env, "ResolveMailTargets");
    expect(must(resolve).targets).toEqual([
      { kind: "list", list: unreadList(INBOX), except: [], as_of: null },
    ]);
    const [apply] = requests(env, "ApplyMailAction");
    expect(must(apply).action).toEqual({ type: "mark-read", read: true });
    const [target] = must(apply).targets;
    expect(target?.kind === "list" && typeof target.as_of === "string").toBe(true);
    expect(unread()).toEqual([]);
    // No question window opened.
    expect(env.store.getState().windows).toEqual([]);

    const toast = await screen.findByRole("status");
    expect(toast).toHaveTextContent(`${String(before.length)} messages marked as read`);
    await userEvent.click(within(toast).getByRole("button", { name: "Undo" }));
    await waitFor(() => {
      expect(
        unread()
          .map((m) => m.id)
          .sort(),
      ).toEqual([...before].sort());
    });
  });

  it("says so when nothing is unread, and is hidden for a folder known to have none", async () => {
    const env = setup();
    renderWithProviders(<MailActionToast />, env);
    menuOnFolder(env, TRASH);
    expect(folderNamed(env, TRASH).unread).toBe(0);
    expect(enabled(env, FOLDER_MARK_ALL_READ_ACTION)).toBe(false);
    // From the palette (a stale count): the core counts nothing.
    await run(env, FOLDER_MARK_ALL_READ_ACTION);
    expect(requests(env, "ApplyMailAction")).toEqual([]);
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Nothing to mark: the folder has no unread messages.",
    );
  });
});

describe("Empty folder (folder.empty)", () => {
  it("is offered for Trash and Junk with mail only", () => {
    const env = setup();
    menuOnFolder(env, INBOX);
    expect(enabled(env, FOLDER_EMPTY_ACTION)).toBe(false);
    menuOnFolder(env, TRASH);
    expect(folderNamed(env, TRASH).total).toBe(0);
    expect(enabled(env, FOLDER_EMPTY_ACTION)).toBe(false);
    menuOnFolder(env, PERSONAL_JUNK);
    expect(enabled(env, FOLDER_EMPTY_ACTION)).toBe(true);
  });

  it("asks naming the folder and that it is permanent, then deletes what it counted", async () => {
    const env = setup();
    const user = userEvent.setup({ delay: null });
    renderWithProviders(<WindowLayer layout={env.transport.data.layout} />, env);
    const inJunk = () => env.transport.data.messages.filter((m) => m.folder_id === PERSONAL_JUNK);
    const count = inJunk().length;
    expect(count).toBeGreaterThan(0);
    // The list shows the Inbox: its rows stay (only the shown list's rows
    // change at once).
    const rows = env.transport.data.messages.filter((m) => m.folder_id === INBOX).map((m) => m.id);
    act(() => {
      env.store.getState().setMessageOrder(rows, {});
      listSelectionFor(env.store).getState().setList({ source: "messages", folder_id: INBOX });
    });
    menuOnFolder(env, PERSONAL_JUNK);
    await run(env, FOLDER_EMPTY_ACTION);
    const question = await screen.findByRole("dialog", { name: "Empty folder?" });
    expect(question).toHaveTextContent("Empty “Junk”?");
    expect(question).toHaveTextContent(
      count === 1
        ? "1 message is deleted permanently. Subfolders stay. This cannot be undone."
        : `${String(count)} messages are deleted permanently.`,
    );
    // Cancel deletes nothing.
    expect(requests(env, "ApplyMailAction")).toEqual([]);
    await user.click(within(question).getByRole("button", { name: "Empty folder" }));
    await waitFor(() => {
      expect(inJunk()).toEqual([]);
    });
    expect(env.store.getState().messageOrder).toEqual(rows);
    const [apply] = requests(env, "ApplyMailAction");
    expect(must(apply).action).toEqual({ type: "delete-permanently" });
    const [target] = must(apply).targets;
    expect(target).toMatchObject({
      kind: "list",
      list: { source: "messages", folder_id: PERSONAL_JUNK },
      except: [],
    });
    expect(target?.kind === "list" && typeof target.as_of === "string").toBe(true);
  });

  it("counts messages in the toast, as its question did, also from a conversation list", async () => {
    const env = setup();
    const user = userEvent.setup({ delay: null });
    renderWithProviders(<WindowLayer layout={env.transport.data.layout} />, env);
    const count = env.transport.data.messages.filter((m) => m.folder_id === PERSONAL_JUNK).length;
    act(() => {
      listSelectionFor(env.store)
        .getState()
        .setList({ source: "conversations", folder_id: PERSONAL_JUNK });
    });
    menuOnFolder(env, PERSONAL_JUNK);
    await run(env, FOLDER_EMPTY_ACTION);
    const question = await screen.findByRole("dialog", { name: "Empty folder?" });
    await user.click(within(question).getByRole("button", { name: "Empty folder" }));
    await waitFor(() => {
      expect(mailActionsStoreFor(env.store).getState().notice).toMatchObject({
        kind: "done",
        conversations: 0,
        messages: count,
      });
    });
  });
});

describe("Properties (folder.properties)", () => {
  it("shows the folder's path, account, kind, counts and synchronization", async () => {
    const env = setup();
    // A server's "INBOX" is headed with its role's name; the path stays raw.
    folderNamed(env, INBOX).name = "INBOX";
    renderWithProviders(<WindowLayer layout={env.transport.data.layout} />, env);
    menuOnFolder(env, INBOX);
    expect(enabled(env, FOLDER_PROPERTIES_ACTION)).toBe(true);
    await run(env, FOLDER_PROPERTIES_ACTION);
    const window = await screen.findByRole("dialog", { name: "Folder properties" });
    const inbox = folderNamed(env, INBOX);
    const fact = (key: string) =>
      must(window.querySelector(`[data-part="folder-dialog.fact"][data-fact="${key}"]`));
    expect(fact("path")).toHaveTextContent(`Path${inbox.path}`);
    expect(fact("account")).toHaveTextContent("AccountPersonal");
    expect(fact("role")).toHaveTextContent("KindInbox");
    expect(must(window.querySelector('[data-part="folder-dialog.intro"]'))).toHaveTextContent(
      /^Inbox$/,
    );
    expect(fact("total")).toHaveTextContent(`Messages${String(inbox.total)}`);
    expect(fact("unread")).toHaveTextContent(`Unread${String(inbox.unread)}`);
    await waitFor(() => {
      expect(fact("sync")).toHaveTextContent(/^SynchronizationNow: /);
    });
    expect(within(window).getByRole("button", { name: "Done" })).toBeInTheDocument();
  });

  it("names ordinary folders plainly", () => {
    expect(roleMessageId({ role: "other" })).toBe("mail-menus-role-other");
    expect(roleMessageId({ role: "junk" })).toBe("folder-role-junk");
  });
});

/** The favorites of every folder tree of the mock core's layout. */
const favoritesIn = (env: Env) =>
  widgetsOfKind(env.transport.data.layout, "folder-tree").map(({ node }) =>
    favoritesOption(node.options.favorites),
  );

describe("favorites", () => {
  it("map a folder's role to its unified favorite and toggle it", () => {
    expect(favoriteOfRole("inbox")).toBe("all-inboxes");
    expect(favoriteOfRole("sent")).toBe("sent");
    expect(favoriteOfRole("drafts")).toBe("drafts");
    expect(favoriteOfRole("other")).toBe(null);
    expect(toggledFavorites(["all-inboxes", "flagged"], "sent")).toEqual([
      "all-inboxes",
      "flagged",
      "sent",
    ]);
    expect(toggledFavorites(["all-inboxes", "sent"], "all-inboxes")).toEqual(["sent"]);
    // Added back at its default place, not at the end.
    expect(toggledFavorites(["flagged", "snoozed", "drafts"], "all-inboxes")).toEqual([
      "all-inboxes",
      "flagged",
      "snoozed",
      "drafts",
    ]);
    expect(toggledFavorites(["all-inboxes", "snoozed", "sent"], "flagged")).toEqual([
      "all-inboxes",
      "flagged",
      "snoozed",
      "sent",
    ]);
  });

  it("names the favorite and which way it acts, and keeps the order taking it out and back", async () => {
    const env = setup();
    const ctx = () => ({
      ...ctxOf(env),
      t: (id: string, args?: Record<string, unknown>) =>
        args === undefined ? id : `${id} ${JSON.stringify(args)}`,
    });
    const label = () => must(appRegistry.actions[FOLDER_TOGGLE_FAVORITE_ACTION]).label?.(ctx(), []);
    const favoritesOf = () => favoritesIn(env);
    const before = favoritesOf();
    expect(before.every((f) => f[0] === "all-inboxes")).toBe(true);
    // An account's Inbox stands for "All inboxes" (every account's).
    menuOnFolder(env, INBOX);
    expect(label()).toBe('mail-menus-favorite-remove {"favorite":"favorite-folder-all-inboxes"}');
    await run(env, FOLDER_TOGGLE_FAVORITE_ACTION);
    await waitFor(() => {
      expect(favoritesOf()).toEqual(before.map((f) => f.filter((x) => x !== "all-inboxes")));
    });
    menuOnFolder(env, INBOX);
    expect(label()).toBe('mail-menus-favorite-add {"favorite":"favorite-folder-all-inboxes"}');
    await run(env, FOLDER_TOGGLE_FAVORITE_ACTION);
    await waitFor(() => {
      expect(favoritesOf()).toEqual(before);
    });
    // No favorite: the usual label (the action is hidden anyway).
    menuOnFolder(env, must(env.transport.data.folders.find((f) => f.name === "Receipts")).id);
    expect(label()).toBe(null);
  });

  it("adds the folder's favorite to every folder tree and takes it out again", async () => {
    const env = setup();
    const favoritesOf = () => favoritesIn(env);
    const before = favoritesOf();
    expect(before.length).toBeGreaterThan(0);
    expect(before.every((f) => !f.includes("sent"))).toBe(true);
    menuOnFolder(env, `${PERSONAL}/Sent`);
    expect(enabled(env, FOLDER_TOGGLE_FAVORITE_ACTION)).toBe(true);
    await run(env, FOLDER_TOGGLE_FAVORITE_ACTION);
    const [update] = requests(env, "UpdateLayout");
    expect(must(update).patches).toHaveLength(before.length);
    expect(must(update).patches[0]).toMatchObject({ op: "set-widget-option", option: "favorites" });
    await waitFor(() => {
      expect(favoritesOf()).toEqual(before.map((f) => toggledFavorites(f, "sent")));
      expect(favoritesOf().every((f) => f.includes("sent"))).toBe(true);
    });
    // Again: taken out of every folder tree.
    menuOnFolder(env, `${PERSONAL}/Sent`);
    await run(env, FOLDER_TOGGLE_FAVORITE_ACTION);
    await waitFor(() => {
      expect(favoritesOf()).toEqual(before);
    });
  });

  it("is hidden for folders no favorite stands for", () => {
    const env = setup();
    const receipts = must(env.transport.data.folders.find((f) => f.name === "Receipts"));
    menuOnFolder(env, receipts.id);
    expect(enabled(env, FOLDER_TOGGLE_FAVORITE_ACTION)).toBe(false);
  });
});
