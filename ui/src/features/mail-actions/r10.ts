/**
 * The mail menus' new actions of R10 (ADR 0264), registered disabled until
 * the mail menus package implements them (`../../actions/pending.ts`):
 * folder actions, the junk filter on demand, a message in its own window,
 * finding related mail, and the actions of attachments, links and
 * addresses in a message. Labels and icons: `defaults/layout.kdl`
 * (`@mail-menus.action.…`, `locales/en/mail-menus.ftl`).
 */
import { pendingActions } from "../../actions/pending";

/** The action ids (`defaults/layout.kdl` `actions`). */
export const R10_MAIL_ACTIONS = [
  "folder.mark-all-read",
  "folder.empty",
  "folder.toggle-favorite",
  "folder.properties",
  "junk.run",
  "junk.run-folder",
  "mail.open-window",
  "search.from-sender",
  "search.same-subject",
  "attachment.open",
  "attachment.save",
  "attachment.save-all",
  "link.open",
  "link.copy",
  "address.compose",
  "address.copy",
  "address.add-contact",
] as const;

/** Disabled handlers of {@link R10_MAIL_ACTIONS}. */
export const r10MailActions = pendingActions(R10_MAIL_ACTIONS);
