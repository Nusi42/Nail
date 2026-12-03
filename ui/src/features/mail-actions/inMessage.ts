/**
 * Actions on what a message holds (R10, ADR 0264): its attachments, the
 * links and the e-mail addresses of its text and header. They act on the
 * open menu's target — an attachment's card (`message-view.attachment`), a
 * link the mail frame reported or a link of a plain-text mail
 * (`message-view.link`), a `mailto:` link or an address of the header
 * (`message-view.address`) — and are left out of the menus elsewhere. The
 * keyboard reaches them with Shift+F10 or the menu key on the focused
 * attachment, link or address.
 *
 * - `attachment.open` / `attachment.save`: the card's own Open and Save
 *   (the flagged-attachment question and the card's status included).
 * - `attachment.save-all`: every attachment of the message (the menu's,
 *   else the selected one) into one folder (R11, ADR 0269): one folder
 *   pick, then `SaveAttachments` (the core numbers names already taken,
 *   never overwrites); the toast says how many were saved and where.
 *   Without the desktop shell the browser downloads them one by one.
 * - `link.open`: like a click (`OpenLink`, a flagged link asks first);
 *   `link.copy`: its address to the clipboard.
 * - `address.compose`: a new message to it (a `mailto:` link with its
 *   subject and body); `address.copy`; `address.add-contact`: the contact
 *   editor with the name and address filled in.
 * - `link.plugin-action` (R12, ADR 0272): a plug-in's link action the
 *   menu's plug-in slot lists for the link or address (`RunPluginAction`
 *   with a `link` target).
 */
import type { MailtoLink, MessageBody, MessageId } from "../../api/generated";
import type { ActionContext, ActionHandler } from "../../actions/registry";
import { NailError } from "../../api/client";
import { UNSUPPORTED_CODES } from "../../api/contract";
import { queryKeys } from "../../state/queries";
import { listedAttachments } from "../../widgets/AttachmentList";
import { saveAttachment } from "../../widgets/attachmentSave";
import { followMailLink, openMailLink } from "../../widgets/ReaderLinks";
import { startMailtoCompose } from "../composer";
import { contextTarget, menuLinkUrl, type ContextTarget } from "../menus";
import { LINK_PLUGIN_ACTION, runPluginAction } from "../plugins";
import { pimStoreFor } from "../pim";
import { emptyContactFields } from "../pim/defaults";
import { CONTACT_DIALOG } from "../pim/names";
import { showError, showMailNote } from "./run";

/** Action ids. */
export const ATTACHMENT_OPEN_ACTION = "attachment.open";
export const ATTACHMENT_SAVE_ACTION = "attachment.save";
export const ATTACHMENT_SAVE_ALL_ACTION = "attachment.save-all";
export const LINK_OPEN_ACTION = "link.open";
export const LINK_COPY_ACTION = "link.copy";
export const ADDRESS_COMPOSE_ACTION = "address.compose";
export const ADDRESS_COPY_ACTION = "address.copy";
export const ADDRESS_ADD_CONTACT_ACTION = "address.add-contact";

const target = (ctx: ActionContext): ContextTarget | null => contextTarget(ctx.store);

/** The cached body of a message (the reader loaded it). */
function bodyOf(ctx: ActionContext, id: MessageId | null): MessageBody | undefined {
  return id === null ? undefined : ctx.queryClient.getQueryData<MessageBody>(queryKeys.message(id));
}

// ---- Attachments ----

/**
 * The button of the menu's attachment card that does `action` (`open` /
 * `save`), `null` when the menu is not on a card or the button is off.
 */
export function cardButton(ctx: ActionContext, action: "open" | "save"): HTMLButtonElement | null {
  const card = target(ctx)?.element.closest('[data-part="attachment-card"]');
  const button = card?.querySelector<HTMLButtonElement>(
    `[data-part="form.button"][data-action="${action}"]`,
  );
  return button && !button.disabled ? button : null;
}

function cardAction(action: "open" | "save"): ActionHandler {
  return {
    run: (ctx) => {
      cardButton(ctx, action)?.click();
    },
    enabled: (ctx) => cardButton(ctx, action) !== null,
  };
}

/** The message whose attachments "Save all" saves: the menu's, else the selected one. */
function attachmentsMessage(ctx: ActionContext): MessageBody | null {
  const id = target(ctx)?.messageId ?? ctx.store.getState().selectedMessageId;
  const body = bodyOf(ctx, id);
  return body !== undefined && listedAttachments(body, true).length > 0 ? body : null;
}

/**
 * Saves every attachment of `message` into one folder the user picks; a
 * cancelled pick saves nothing. Without the desktop shell (`PickPath`
 * unsupported) the browser downloads them ({@link downloadAllAttachments}).
 */
export async function saveAllAttachments(ctx: ActionContext, message: MessageBody): Promise<void> {
  const picked = await ctx.client.call({
    type: "PickPath",
    pick: {
      kind: "open-folder",
      title_id: "mail-menus-attachments-save-all-title",
      filters: [],
      default_path: null,
    },
  });
  if (picked.type === "Error") {
    if (UNSUPPORTED_CODES.has(picked.code)) await downloadAllAttachments(ctx, message);
    else showError(ctx, new NailError(picked.code, picked.message, picked.localized ?? null));
    return;
  }
  if (picked.type !== "PathPicked" || picked.path === null) return;
  const folder = picked.path;
  try {
    const { files } = await ctx.client.request(
      {
        type: "SaveAttachments",
        message_id: message.id,
        indexes: listedAttachments(message, true).map((a) => a.index),
        folder,
      },
      "AttachmentsSaved",
    );
    showMailNote(ctx, {
      id: "mail-menus-attachments-saved-folder",
      args: { saved: files.length, folder },
    });
  } catch (error) {
    showError(ctx, error);
  }
}

/** Saves every attachment of `message`, one after the other (downloads in the browser). */
async function downloadAllAttachments(ctx: ActionContext, message: MessageBody): Promise<void> {
  let saved = 0;
  let failed = 0;
  for (const attachment of listedAttachments(message, true)) {
    const name = attachment.filename ?? ctx.t("common-unnamed-attachment");
    try {
      const outcome = await saveAttachment(ctx.client, message.id, attachment, name);
      if (outcome === "cancelled") break;
      if (outcome === "unsupported") failed += 1;
      else saved += 1;
    } catch (error) {
      failed += 1;
      if (failed === 1) showError(ctx, error);
    }
  }
  if (saved > 0 || failed > 0) {
    showMailNote(ctx, { id: "mail-menus-attachments-saved", args: { saved, failed } });
  }
}

// ---- Links and addresses ----

const linkOf = (ctx: ActionContext) => target(ctx)?.link ?? null;
const addressOf = (ctx: ActionContext) => target(ctx)?.address ?? null;

/** Copies `text` to the clipboard and says so (`message`: the toast's id). */
async function copy(ctx: ActionContext, text: string, message: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    showMailNote(ctx, { id: message });
  } catch (error) {
    showError(ctx, error);
  }
}

/** A new message to `address`. */
function composeTo(ctx: ActionContext, address: string): Promise<void> {
  const link: MailtoLink = {
    to: [address],
    cc: [],
    bcc: [],
    subject: null,
    body: null,
    in_reply_to: null,
  };
  return startMailtoCompose(ctx, link);
}

/** The contact editor with a new contact of `address` (and its name). */
export function addContact(ctx: ActionContext, address: string, name: string | null): void {
  const fields = emptyContactFields(name ?? "");
  fields.emails = [{ value: address, kinds: [], label: null, preferred: true }];
  pimStoreFor(ctx.store).getState().editContact({ mode: "new", addressBookId: null, fields });
  ctx.store.getState().openWindow(CONTACT_DIALOG);
}

/** The handlers. */
export const inMessageActions: Readonly<Record<string, ActionHandler>> = {
  [ATTACHMENT_OPEN_ACTION]: cardAction("open"),
  [ATTACHMENT_SAVE_ACTION]: cardAction("save"),
  [ATTACHMENT_SAVE_ALL_ACTION]: {
    run: async (ctx) => {
      const message = attachmentsMessage(ctx);
      if (message !== null) await saveAllAttachments(ctx, message);
    },
    enabled: (ctx) => attachmentsMessage(ctx) !== null,
  },
  [LINK_OPEN_ACTION]: {
    run: async (ctx) => {
      const link = linkOf(ctx);
      if (link === null) return;
      const warnings = bodyOf(ctx, target(ctx)?.messageId ?? null)?.warnings;
      await followMailLink(ctx, { href: link.href, index: link.index }, warnings);
    },
    enabled: (ctx) => linkOf(ctx) !== null,
  },
  [LINK_COPY_ACTION]: {
    run: async (ctx) => {
      const link = linkOf(ctx);
      if (link !== null) await copy(ctx, link.href, "mail-menus-link-copied");
    },
    enabled: (ctx) => linkOf(ctx) !== null,
  },
  // R12 (ADR 0272): a plug-in's link action from the menu's plug-in slot.
  [LINK_PLUGIN_ACTION]: {
    run: async (ctx, args) => {
      const menu = target(ctx);
      const url = menu === null ? null : menuLinkUrl(menu);
      const [action] = args;
      if (menu === null || url === null || typeof action !== "string") return;
      try {
        await runPluginAction(ctx.client, ctx.store, action, {
          kind: "link",
          url,
          text: menu.link?.text ?? null,
          message_id: menu.messageId,
        });
      } catch (error) {
        showError(ctx, error);
      }
    },
    enabled: (ctx, args) => {
      const menu = target(ctx);
      return menu !== null && menuLinkUrl(menu) !== null && typeof args[0] === "string";
    },
  },
  [ADDRESS_COMPOSE_ACTION]: {
    run: async (ctx) => {
      const address = addressOf(ctx);
      if (address === null) return;
      // A `mailto:` link keeps its subject and body (the core reads it).
      const link = linkOf(ctx);
      if (link !== null) await openMailLink(ctx, link.href);
      else await composeTo(ctx, address.address);
    },
    enabled: (ctx) => addressOf(ctx) !== null,
  },
  [ADDRESS_COPY_ACTION]: {
    run: async (ctx) => {
      const address = addressOf(ctx);
      if (address !== null) await copy(ctx, address.address, "mail-menus-address-copied");
    },
    enabled: (ctx) => addressOf(ctx) !== null,
  },
  [ADDRESS_ADD_CONTACT_ACTION]: {
    run: (ctx) => {
      const address = addressOf(ctx);
      if (address !== null) addContact(ctx, address.address, address.name);
    },
    enabled: (ctx) => addressOf(ctx) !== null,
  },
};
