/**
 * The mail menus' actions of R10 (ADR 0264): folder actions
 * (`../folders/folderActions.ts`), the junk filter on demand
 * (`./junkRun.ts`), a message in its own window (`./messageWindow.ts`),
 * finding related mail (`./findRelated.ts`) and the actions of attachments,
 * links and addresses in a message (`./inMessage.ts`). Labels and icons:
 * `defaults/layout.kdl` (`@mail-menus.action.…`,
 * `locales/en/mail-menus.ftl`).
 */
import { MAIL_AVAILABILITY as MAIL, type ActionInfo } from "../../actions/palette";
import {
  FOLDER_EMPTY_ACTION,
  FOLDER_MARK_ALL_READ_ACTION,
  FOLDER_PROPERTIES_ACTION,
  FOLDER_TOGGLE_FAVORITE_ACTION,
} from "../folders/names";
import { FROM_SENDER_ACTION, SAME_SUBJECT_ACTION } from "./findRelated";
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
import { LINK_PLUGIN_ACTION } from "../plugins";
import { JUNK_RUN_ACTION, JUNK_RUN_FOLDER_ACTION } from "./junkRun";
import { OPEN_WINDOW_ACTION } from "./messageWindow";

/** The action ids (`defaults/layout.kdl` `actions`). */
export const R10_MAIL_ACTIONS = [
  FOLDER_MARK_ALL_READ_ACTION,
  FOLDER_EMPTY_ACTION,
  FOLDER_TOGGLE_FAVORITE_ACTION,
  FOLDER_PROPERTIES_ACTION,
  JUNK_RUN_ACTION,
  JUNK_RUN_FOLDER_ACTION,
  OPEN_WINDOW_ACTION,
  FROM_SENDER_ACTION,
  SAME_SUBJECT_ACTION,
  ATTACHMENT_OPEN_ACTION,
  ATTACHMENT_SAVE_ACTION,
  ATTACHMENT_SAVE_ALL_ACTION,
  LINK_OPEN_ACTION,
  LINK_COPY_ACTION,
  ADDRESS_COMPOSE_ACTION,
  ADDRESS_COPY_ACTION,
  ADDRESS_ADD_CONTACT_ACTION,
] as const;

/**
 * Actions that need the thing a menu was opened on (an attachment, a link,
 * an address): not in the palette — the keyboard opens the menu on the
 * focused thing (Shift+F10, the menu key).
 */
export const MENU_ONLY_ACTIONS: readonly string[] = [
  ATTACHMENT_OPEN_ACTION,
  ATTACHMENT_SAVE_ACTION,
  LINK_OPEN_ACTION,
  LINK_COPY_ACTION,
  ADDRESS_COMPOSE_ACTION,
  ADDRESS_COPY_ACTION,
  ADDRESS_ADD_CONTACT_ACTION,
  // R12 (ADR 0272): the plug-ins' link actions in the link / address menus.
  LINK_PLUGIN_ACTION,
];

/** The palette's description of an R10 mail action (`mail-menus-action-<name>`). */
const mail = (id: string): ActionInfo => ({
  title: `mail-menus-action-${id.replace(".", "-")}`,
  keywords: "mail-menus-mail-keywords",
  availability: MAIL,
});

/** Command-palette descriptions (the layout's labels give the titles). */
export const r10ActionInfo: Readonly<Record<string, ActionInfo>> = {
  [JUNK_RUN_ACTION]: mail(JUNK_RUN_ACTION),
  [JUNK_RUN_FOLDER_ACTION]: {
    title: "mail-menus-action-junk-run-folder",
    keywords: "mail-menus-folder-keywords",
  },
  [OPEN_WINDOW_ACTION]: { ...mail(OPEN_WINDOW_ACTION), title: "mail-menus-action-open-window" },
  [FROM_SENDER_ACTION]: mail(FROM_SENDER_ACTION),
  [SAME_SUBJECT_ACTION]: mail(SAME_SUBJECT_ACTION),
  [ATTACHMENT_SAVE_ALL_ACTION]: mail(ATTACHMENT_SAVE_ALL_ACTION),
  ...Object.fromEntries(MENU_ONLY_ACTIONS.map((id) => [id, { ...mail(id), hidden: true }])),
  // Not in the layout's actions: the menu entry shows the plug-in's own title and icon.
  [LINK_PLUGIN_ACTION]: { ...mail(LINK_PLUGIN_ACTION), hidden: true, icon: "puzzle" },
};
