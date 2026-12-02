/**
 * R10 (ADR 0264): the mail menus' actions against the mock core — the junk
 * filter on demand (hidden until trained, counts in the toast, Undo), a
 * message in its own window, finding related mail, and the actions of
 * attachments, links and addresses in a message.
 */
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { JunkRunResult, MessageBody } from "../../api/generated";
import {
  DEFAULT_JUNK_SETTINGS,
  JUNK_KEYWORD,
  JUNK_RUN_SKIPPED_ROLES,
} from "../../api/generated/constants";
import { listSelectionFor } from "../../actions/mailTargets";
import { folderList, wholeList } from "../folders/folderActions";
import { queryKeys } from "../../state/queries";
import { WindowInstanceContext } from "../../state/windows";
import { createEnv, renderWithProviders, widget, type Env } from "../../test/harness";
import { FIRST, INBOX } from "../../test/mockIds";
import { must } from "../../test/must";
import { MessageView } from "../../widgets/MessageView";
import { pimStoreFor } from "../pim";
import { CONTACT_DIALOG } from "../pim/names";
import { appRegistry } from "../registry";
import { fieldQuery, FROM_SENDER_ACTION, SAME_SUBJECT_ACTION } from "./findRelated";
import {
  ADDRESS_ADD_CONTACT_ACTION,
  ADDRESS_COMPOSE_ACTION,
  ADDRESS_COPY_ACTION,
  ATTACHMENT_OPEN_ACTION,
  ATTACHMENT_SAVE_ACTION,
  ATTACHMENT_SAVE_ALL_ACTION,
  LINK_COPY_ACTION,
  LINK_OPEN_ACTION,
} from "./inMessage";
import {
  isUncheckedRole,
  JUNK_RUN_ACTION,
  JUNK_RUN_FOLDER_ACTION,
  junkReadyFor,
  junkRunNote,
} from "./junkRun";
import {
  MESSAGE_WINDOW,
  messageOfWindow,
  messageWindowId,
  OPEN_WINDOW_ACTION,
} from "./messageWindow";
import { MENU_ONLY_ACTIONS, R10_MAIL_ACTIONS } from "./r10";
import {
  ctxOf,
  isEnabled,
  loadFolders,
  menuOn,
  PERSONAL,
  PERSONAL_JUNK,
  requestsOf,
  runAction,
} from "./testing";
import { MailActionToast } from "./Toast";

/** The app's caches as the list and the reader load them. */
async function loaded(env: Env): Promise<void> {
  loadFolders(env);
  const { message } = await env.client.request({ type: "GetMessage", id: FIRST }, "Message");
  env.queryClient.setQueryData(queryKeys.message(FIRST), message);
}

async function setup(): Promise<Env> {
  const env = createEnv({
    state: { activeAccountId: PERSONAL, activeFolderId: INBOX, selectedMessageId: FIRST },
  });
  await loaded(env);
  return env;
}

/** Trains the personal account's classifier (one verdict of each kind is enough). */
async function trained(env: Env, [ham, junk]: readonly [string, string]): Promise<void> {
  const settings = { ...DEFAULT_JUNK_SETTINGS, min_training: 1, move_to_junk: true };
  await env.client.request(
    { type: "UpdateJunkSettings", account_id: PERSONAL, settings },
    "JunkStatus",
  );
  for (const [id, junkFlag] of [
    [ham, false],
    [junk, true],
  ] as const) {
    await env.client.request({ type: "MarkJunk", message_ids: [id], junk: junkFlag }, "Queued");
  }
  const { status } = await env.client.request(
    { type: "GetJunkStatus", account_id: PERSONAL },
    "JunkStatus",
  );
  env.queryClient.setQueryData(["triage", "junk", PERSONAL], status);
}

const inbox = (env: Env) => env.transport.data.messages.filter((m) => m.folder_id === INBOX);

describe("the R10 mail actions", () => {
  it("are all registered, the menu-only ones out of the palette", () => {
    for (const id of R10_MAIL_ACTIONS)
      expect(Object.hasOwn(appRegistry.actions, id), id).toBe(true);
    for (const id of MENU_ONLY_ACTIONS) expect(appRegistry.actionInfo[id]?.hidden, id).toBe(true);
    expect(appRegistry.actionInfo[JUNK_RUN_ACTION]?.hidden).toBeUndefined();
  });
});

describe("the junk filter on demand", () => {
  it("is hidden until a classifier is trained", async () => {
    const env = await setup();
    expect(junkReadyFor(env.queryClient, PERSONAL)).toBe(false);
    expect(isEnabled(env, JUNK_RUN_ACTION)).toBe(false);
    expect(isEnabled(env, JUNK_RUN_FOLDER_ACTION)).toBe(false);
    const [a, b] = inbox(env)
      .slice(1, 3)
      .map((m) => m.id);
    await trained(env, [must(a), must(b)]);
    expect(junkReadyFor(env.queryClient, PERSONAL)).toBe(true);
    // A virtual or unified view: any account's classifier.
    expect(junkReadyFor(env.queryClient, null)).toBe(true);
    expect(isEnabled(env, JUNK_RUN_ACTION)).toBe(true);
    expect(isEnabled(env, JUNK_RUN_FOLDER_ACTION)).toBe(true);
    // Never on Junk itself.
    menuOn(env, { part: "folder-tree.folder", folderId: PERSONAL_JUNK, accountId: PERSONAL });
    expect(isEnabled(env, JUNK_RUN_FOLDER_ACTION)).toBe(false);
  });

  /** Trains the classifier, runs the junk filter on the Inbox's menu; its request. */
  async function runOnInbox(env: Env, before: () => void = () => undefined) {
    const [ham, spam] = inbox(env).slice(1, 3);
    await trained(env, [must(ham).id, must(spam).id]);
    before();
    menuOn(env, { part: "folder-tree.folder", folderId: INBOX, accountId: PERSONAL });
    await runAction(env, JUNK_RUN_FOLDER_ACTION);
    return must(requestsOf(env, "RunJunkFilter")[0]);
  }

  it("runs on a folder's whole list, moves the junk, says what it found and undoes", async () => {
    const env = await setup();
    renderWithProviders(<MailActionToast />, env);
    const lottery = inbox(env)[3];
    const request = await runOnInbox(env, () => {
      must(lottery).subject = "You are our lottery winner";
    });
    expect(request.targets).toEqual([
      { kind: "list", list: { source: "messages", folder_id: INBOX }, except: [], as_of: null },
    ]);
    expect(must(lottery).folder_id).toBe(PERSONAL_JUNK);
    expect(must(lottery).tags).toContain(JUNK_KEYWORD);
    const toast = await screen.findByRole("status");
    expect(toast).toHaveTextContent(
      /^Found 1 junk message in \d+ checked messages; moved to Junk\./,
    );
    await userEvent.click(within(toast).getByRole("button", { name: "Undo" }));
    await waitFor(() => {
      expect(must(lottery).folder_id).toBe(INBOX);
    });
  });

  it("runs on the list the message list shows for the folder, as the other folder actions do", async () => {
    const env = await setup();
    const shown = { source: "conversations", folder_id: INBOX } as const;
    const request = await runOnInbox(env, () => {
      listSelectionFor(env.store).getState().setList(shown);
    });
    expect(request.targets).toEqual([wholeList(folderList(ctxOf(env), INBOX))]);
    expect(request.targets).toEqual([{ kind: "list", list: shown, except: [], as_of: null }]);
  });

  it("never offers the folder run where the core skips every message", () => {
    for (const role of JUNK_RUN_SKIPPED_ROLES) expect(isUncheckedRole(role)).toBe(true);
    expect(isUncheckedRole("inbox")).toBe(false);
    expect(isUncheckedRole("archive")).toBe(false);
  });

  it("runs on the selection and says so when it finds nothing", async () => {
    const env = await setup();
    renderWithProviders(<MailActionToast />, env);
    const [ham, spam] = inbox(env).slice(1, 3);
    await trained(env, [must(ham).id, must(spam).id]);
    await runAction(env, JUNK_RUN_ACTION);
    expect(must(requestsOf(env, "RunJunkFilter")[0]).targets).toEqual([
      { kind: "message", message_id: FIRST },
    ]);
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Checked 1 message: no junk found.",
    );
  });

  it("words its counts", () => {
    const result = (counts: Partial<JunkRunResult>): JunkRunResult => ({
      checked: 0,
      found: 0,
      moved: 0,
      marked: 0,
      skipped: 0,
      not_ready: 0,
      batch_id: null,
      undo_until: null,
      op_ids: [],
      message_ids: [],
      ...counts,
    });
    expect(junkRunNote(result({ not_ready: 3 }))).toEqual({
      id: "mail-menus-junk-run-none",
      args: { checked: 0, found: 0, moved: 0, marked: 0, notReady: 3 },
    });
    expect(junkRunNote(result({ checked: 9, found: 2, marked: 2 })).id).toBe(
      "mail-menus-junk-run-found",
    );
  });
});

describe("a message in its own window", () => {
  it("has a window id per message that names it again", () => {
    for (const id of [FIRST, "m-0123abcd", "acc-x/Ordner ä#7"]) {
      const window = must(messageWindowId(id));
      const [kind, key] = window.split(":");
      expect(kind).toBe(MESSAGE_WINDOW);
      expect(messageOfWindow(must(kind), must(key))).toBe(id);
    }
    expect(messageWindowId("x".repeat(60))).toBe(null);
    expect(messageOfWindow("composer", "abc")).toBe(null);
  });

  it("opens the menu's (or the selected) message in its window, if the layout has one", async () => {
    const env = await setup();
    const { windows } = env.transport.data.layout;
    Reflect.deleteProperty(windows, MESSAGE_WINDOW);
    expect(isEnabled(env, OPEN_WINDOW_ACTION)).toBe(false);
    // A layout with the window (the default layout's is a reader).
    windows[MESSAGE_WINDOW] = must(windows.outbox);
    expect(isEnabled(env, OPEN_WINDOW_ACTION)).toBe(true);
    await runAction(env, OPEN_WINDOW_ACTION);
    expect(env.store.getState().windows).toEqual([messageWindowId(FIRST)]);
    act(() => {
      env.store.getState().selectMessage(null);
    });
    expect(isEnabled(env, OPEN_WINDOW_ACTION)).toBe(false);
    // Not offered inside a message window: its message is open there.
    const reader = document.createElement("div");
    reader.setAttribute("data-part", "message-view");
    reader.setAttribute("data-state", "window");
    const subject = reader.appendChild(document.createElement("span"));
    menuOn(env, { part: "message-view", element: subject, messageId: FIRST, card: true });
    expect(isEnabled(env, OPEN_WINDOW_ACTION)).toBe(false);
    menuOn(env, { part: "message-view", messageId: FIRST });
    expect(isEnabled(env, OPEN_WINDOW_ACTION)).toBe(true);
  });

  it("shows its own message, which becomes the selection when used", async () => {
    const env = await setup();
    act(() => {
      env.store.getState().selectMessage(null);
    });
    const window = must(messageWindowId(FIRST));
    renderWithProviders(
      <WindowInstanceContext.Provider value={window}>
        <MessageView node={widget("message-view")} nodeKey="reader" />
      </WindowInstanceContext.Provider>,
      env,
    );
    const view = await screen.findByRole("article");
    expect(view).toHaveAttribute("data-message", FIRST);
    expect(view).toHaveAttribute("data-state", "window");
    await userEvent.click(view);
    expect(env.store.getState().selectedMessageId).toBe(FIRST);
    expect(env.store.getState().selectedThreadId).toBe(null);
  });
});

describe("finding related mail", () => {
  it("searches every account for the sender or the subject", async () => {
    const env = await setup();
    const first = must(env.transport.data.messages.find((m) => m.id === FIRST));
    first.subject = "Re: Fwd: Lunch plans";
    env.queryClient.setQueryData<MessageBody>(queryKeys.message(FIRST), (body) =>
      body ? { ...body, headers: { ...body.headers, subject: first.subject } } : body,
    );
    await runAction(env, FROM_SENDER_ACTION);
    const sender = must(first.from).email;
    expect(env.store.getState().search).toMatchObject({
      text: `from:${sender}`,
      accountId: null,
      folderId: null,
    });
    expect(env.store.getState().searchInput).toBe(`from:${sender}`);
    // A new search starts without a selection: select the message again.
    act(() => {
      env.store.getState().selectMessage(FIRST);
    });
    await runAction(env, SAME_SUBJECT_ACTION);
    expect(env.store.getState().search?.text).toBe('subject:"Lunch plans"');
    // The address a menu was opened on wins over the sender.
    menuOn(env, {
      part: "message-view.address",
      messageId: FIRST,
      address: { address: "ann@example.com", name: "Ann" },
    });
    await runAction(env, FROM_SENDER_ACTION);
    expect(env.store.getState().search?.text).toBe("from:ann@example.com");
    expect(fieldQuery("from", "a b@example.com")).toBe('from:"a b@example.com"');
  });
});

describe("attachments, links and addresses", () => {
  it("open and save through the attachment card's own buttons", async () => {
    const env = await setup();
    const card = document.createElement("li");
    card.setAttribute("data-part", "attachment-card");
    const clicked: string[] = [];
    for (const action of ["open", "save"]) {
      const button = document.createElement("button");
      button.setAttribute("data-part", "form.button");
      button.setAttribute("data-action", action);
      button.addEventListener("click", () => clicked.push(action));
      card.append(button);
    }
    const name = document.createElement("span");
    card.append(name);
    menuOn(env, {
      part: "message-view.attachment",
      element: name,
      messageId: FIRST,
      attachment: 0,
    });
    expect(isEnabled(env, ATTACHMENT_OPEN_ACTION)).toBe(true);
    await runAction(env, ATTACHMENT_OPEN_ACTION);
    await runAction(env, ATTACHMENT_SAVE_ACTION);
    expect(clicked).toEqual(["open", "save"]);
    must(card.querySelector<HTMLButtonElement>('[data-action="save"]')).disabled = true;
    expect(isEnabled(env, ATTACHMENT_SAVE_ACTION)).toBe(false);
    // Elsewhere (no card) they are left out.
    menuOn(env, { part: "message-view", messageId: FIRST });
    expect(isEnabled(env, ATTACHMENT_OPEN_ACTION)).toBe(false);
  });

  /** The first message with a second attachment, in the reader's cache and the mock. */
  async function withTwoAttachments() {
    const env = await setup();
    renderWithProviders(<MailActionToast />, env);
    const stored = must(env.transport.data.bodies.get(FIRST));
    const second = { ...must(stored.attachments[0]), index: 1, filename: "notes.txt" };
    env.queryClient.setQueryData(queryKeys.message(FIRST), {
      ...stored,
      attachments: [...stored.attachments, second],
    });
    stored.attachments = [...stored.attachments, second];
    return env;
  }

  it("save all attachments into one chosen folder (R11)", async () => {
    const env = await withTwoAttachments();
    env.transport.data.features.portability.desktop = true;
    env.transport.data.features.portability.pickAnswers.push("/home/ada/Saved");
    expect(isEnabled(env, ATTACHMENT_SAVE_ALL_ACTION)).toBe(true);
    await runAction(env, ATTACHMENT_SAVE_ALL_ACTION);
    expect(requestsOf(env, "PickPath").map((r) => r.pick.kind)).toEqual(["open-folder"]);
    expect(
      requestsOf(env, "SaveAttachments").map((r) => ({ indexes: r.indexes, folder: r.folder })),
    ).toEqual([{ indexes: [0, 1], folder: "/home/ada/Saved" }]);
    expect(requestsOf(env, "SaveAttachment")).toEqual([]);
    expect(await screen.findByRole("status")).toHaveTextContent(
      "2 attachments saved in /home/ada/Saved.",
    );
    // Cancelling the folder pick saves nothing.
    env.transport.data.features.portability.pickAnswers.push(null);
    await runAction(env, ATTACHMENT_SAVE_ALL_ACTION);
    expect(requestsOf(env, "SaveAttachments")).toHaveLength(1);
  });

  it("save all attachments as downloads without the desktop app", async () => {
    const env = await withTwoAttachments();
    env.transport.data.features.portability.desktop = false;
    const created = vi.fn(() => "blob:x");
    Object.defineProperty(URL, "createObjectURL", { configurable: true, value: created });
    Object.defineProperty(URL, "revokeObjectURL", { configurable: true, value: vi.fn() });
    try {
      await runAction(env, ATTACHMENT_SAVE_ALL_ACTION);
      expect(requestsOf(env, "SaveAttachments")).toEqual([]);
      expect(requestsOf(env, "GetMessageAttachment").map((r) => r.index)).toEqual([0, 1]);
      expect(await screen.findByRole("status")).toHaveTextContent("2 attachments saved.");
    } finally {
      Reflect.deleteProperty(URL, "createObjectURL");
      Reflect.deleteProperty(URL, "revokeObjectURL");
    }
  });

  it("save all attachments is off without attachments", async () => {
    const env = await withTwoAttachments();
    // A message without attachments has nothing to save.
    act(() => {
      env.store.getState().selectMessage(must(inbox(env)[1]).id);
    });
    expect(isEnabled(env, ATTACHMENT_SAVE_ALL_ACTION)).toBe(false);
  });

  it("open a link through the core and copy its address", async () => {
    const env = await setup();
    renderWithProviders(<MailActionToast />, env);
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    const open = vi.spyOn(window, "open").mockImplementation(() => null);
    try {
      const link = { href: "https://example.com/news", index: 2, text: "News" };
      expect(isEnabled(env, LINK_OPEN_ACTION)).toBe(false);
      menuOn(env, { part: "message-view.link", messageId: FIRST, link });
      await runAction(env, LINK_OPEN_ACTION);
      expect(requestsOf(env, "OpenLink")).toEqual([{ type: "OpenLink", url: link.href }]);
      await runAction(env, LINK_COPY_ACTION);
      expect(writeText).toHaveBeenCalledWith(link.href);
      expect(await screen.findByRole("status")).toHaveTextContent("Link address copied.");
    } finally {
      open.mockRestore();
      Reflect.deleteProperty(navigator, "clipboard");
    }
  });

  it("write to, copy and add an address to the contacts", async () => {
    const env = await setup();
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    try {
      const address = { address: "ann@example.com", name: "Ann Example" };
      menuOn(env, { part: "message-view.address", messageId: FIRST, address });
      await runAction(env, ADDRESS_COPY_ACTION);
      expect(writeText).toHaveBeenCalledWith("ann@example.com");

      await runAction(env, ADDRESS_ADD_CONTACT_ACTION);
      const editor = pimStoreFor(env.store).getState().contactEditor;
      expect(editor).toMatchObject({
        mode: "new",
        fields: {
          display_name: "Ann Example",
          emails: [{ value: "ann@example.com", preferred: true }],
        },
      });
      expect(env.store.getState().windows).toContain(CONTACT_DIALOG);

      await runAction(env, ADDRESS_COMPOSE_ACTION);
      await waitFor(() => {
        expect(requestsOf(env, "NewDraft")).toHaveLength(1);
      });
      const composers = Object.values(env.store.getState().composers);
      expect(composers.map((c) => c.to)).toContain("ann@example.com");

      // A `mailto:` link goes through the core (its subject and body too).
      menuOn(env, {
        part: "message-view.address",
        messageId: FIRST,
        address: { address: "bob@example.com", name: null },
        link: { href: "mailto:bob@example.com?subject=Hi", index: 0, text: "" },
      });
      await runAction(env, ADDRESS_COMPOSE_ACTION);
      expect(requestsOf(env, "OpenLink").at(-1)?.url).toBe("mailto:bob@example.com?subject=Hi");
    } finally {
      Reflect.deleteProperty(navigator, "clipboard");
    }
    expect(ctxOf(env).locale).toBe("en");
  });
});
