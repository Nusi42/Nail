/**
 * The tour of every window and dialog of `nail serve --seed demo-multi`,
 * shared by the window sweeps (wave Q2, DRY): the accessibility sweep
 * (`a11y-windows.spec.ts`, axe on each) and the responsive sweep
 * (`p1-windows.spec.ts`, every standard size). A sweep is a
 * {@link WindowTour}: it says what it does with each window (`visit`) and
 * with states that are no windows of their own (`state`); the steps below
 * open the windows the same way for both.
 *
 * R6 (ADR 0239): `emulateViewerOs` and `expectDialogFooter` check the
 * shared dialog footer of any dialog — its buttons in the order of the
 * viewer's system and the button that has the focus.
 */
import { readFileSync } from "node:fs";
import path from "node:path";
import { expect, type Locator, type Page } from "@playwright/test";
import { openCalendar } from "./calendar";
import { allowAllFolders, openWorkLog, otherMailbox, showRefusedFolderDetails } from "./connlog";
import { control, repoRoot, type NailServer } from "./nail";
import {
  messageRows,
  openMail,
  openSettings,
  READER_SUBJECT,
  runFromPalette,
  selectInTrash,
  settingsNav,
  showAllInboxes,
  toolbarAction,
} from "./views";
import { windowSelector } from "./views";
import type { Os } from "../../ui/src/api/generated";
import { footerOrder, type FooterRole } from "../../ui/src/widgets/dialog/order";

/**
 * Dialogs features register by name (`window.open "<name>"`) that are not
 * layout windows: with the layout's windows, every one a sweep must reach.
 */
export const FEATURE_DIALOGS = [
  "config-merge",
  "config-errors",
  "plugin-install",
  "remote-pair",
  "security-autocrypt-import",
  "snooze",
  "sync-folder",
  // M3a: calendars, contacts and tasks.
  "pim-event-editor",
  "pim-edit-scope",
  "pim-contact-editor",
  "pim-contact-groups",
  "pim-merge-contacts",
  "pim-task-editor",
  "pim-import",
  "pim-sources",
  // M3b: invitations / scheduling and Gmail labels.
  "scheduling-cancel-meeting",
  "scheduling-settings",
  "scheduling-find-time",
  "gmail-label-editor",
  "gmail-label-delete",
  "gmail-apply-labels",
  // M4a: the confirmation center of AI agents and plug-ins.
  "confirmation-center",
  // M4b: About Nail (says "desktop app only" in the browser).
  "about-nail",
  // M4c: the command palette, printing, the import / export / backup /
  // restore wizards and the diagnostics bundle. The recovery-key dialogs
  // are swept in vault-recovery.spec.ts (they need encrypted data); the
  // smartcard PIN dialog needs a token, which `nail serve` has none of
  // (Vitest axe covers it, ui/src/features/security).
  "command-palette",
  "print",
  "import-wizard",
  "export-wizard",
  "backup-wizard",
  "restore-wizard",
  "diagnostics-bundle",
  // M5c: modal confirmations of the mail view and the composer.
  "mail-delete-permanently",
  "composer-discard",
  // M5d: the toolbar customizer and the theme editor with its dialogs.
  "toolbar-customizer",
  "theme-editor",
  "theme-new",
  "theme-rename",
  "theme-delete",
  // ADR 0190: the connection log, an error's details and the application log.
  "connection-log",
  "error-details",
  "application-log",
  // R6 (ADR 0239): the shared unsaved-changes prompt (over the composer).
  "unsaved-changes",
] as const;

/** An Autocrypt Setup Message (the test corpus's). */
export function autocryptSetupMessage(): string {
  return readFileSync(
    path.join(
      repoRoot,
      "crates",
      "nail-testkit",
      "corpus",
      "crypto",
      "pgp",
      "autocrypt-setup-bob.eml",
    ),
    "utf8",
  );
}

/** A sweep over the tour's windows. */
export abstract class WindowTour {
  constructor(readonly page: Page) {}

  /**
   * A dialog window (also an instance `<name>:<key>`, M5c), or a view's
   * window in the view host (M5b).
   */
  window(name: string): Locator {
    return this.page
      .locator(
        `${windowSelector(name)}, [data-part="window"][data-window^="${name}:"], [data-part="view-host.view"][data-window="${name}"]`,
      )
      .last();
  }

  /** What the sweep does with window `name` (it waits for it first); `what` names the state. */
  abstract visit(name: string, what?: string): Promise<void>;

  /** What the sweep does with a state that is no window of its own (a menu, a mode), if anything. */
  state?(what: string): Promise<void>;

  /** Closes window `name` with its close button. */
  async close(name: string): Promise<void> {
    await this.window(name).locator('[data-part="window.close"]').click();
    await expect(this.window(name)).toBeHidden();
  }

  /** Visits window `name`, then closes it. */
  async visitAndClose(name: string, what = name): Promise<void> {
    await this.visit(name, what);
    await this.close(name);
  }
}

/** "Delete permanently?" of the conversation `subject` (moved to Trash first). */
export async function deletePermanentlyStep(tour: WindowTour, subject: string): Promise<void> {
  await selectInTrash(tour.page, subject);
  await tour.page.keyboard.press("Shift+Delete");
  await tour.visitAndClose("mail-delete-permanently");
  await showAllInboxes(tour.page);
}

/**
 * The open composer (with changes): closing it asks with the shared
 * unsaved-changes prompt (R6, cancelled here), then Discard asks in its
 * modal confirmation and discards.
 */
export async function discardComposerStep(tour: WindowTour): Promise<void> {
  await tour.window("composer").locator('[data-part="window.close"]').click();
  await tour.visitAndClose("unsaved-changes");
  await expect(tour.window("composer")).toBeVisible();
  await tour.window("composer").getByRole("button", { name: "Discard" }).click();
  await tour.visit("composer-discard");
  await tour.window("composer-discard").getByRole("button", { name: "Discard draft" }).click();
  await expect(tour.page.locator('[data-part="window"][data-window^="composer"]')).toHaveCount(0);
}

/** A window opened from the command palette (`query` → `option`). */
export async function paletteWindowStep(
  tour: WindowTour,
  query: string,
  option: string,
  name: string,
): Promise<void> {
  await runFromPalette(tour.page, query, option);
  await tour.visitAndClose(name);
}

/** The reader's action bar. */
const messageActions = (page: Page) => page.getByRole("toolbar", { name: "Message actions" });

/**
 * The dialogs of a selected message: Snooze, the Autocrypt import (only for
 * setup messages, M5b review: one is delivered) and printing (M4c).
 */
export async function messageDialogsStep(tour: WindowTour, server: NailServer): Promise<void> {
  const page = tour.page;
  const rows = messageRows(page);
  const actions = messageActions(page);
  await rows.filter({ hasText: "Welcome to Nail" }).click();
  await toolbarAction(page, actions, "Snooze…");
  await tour.visitAndClose("snooze");
  await control(server, "imap-deliver", { raw: autocryptSetupMessage() });
  const setup = rows.filter({ hasText: "Autocrypt Setup Message" }).first();
  await expect(setup).toBeVisible({ timeout: 20_000 });
  await setup.click();
  await toolbarAction(page, actions, "Import Autocrypt setup message");
  await tour.visitAndClose("security-autocrypt-import");
  await toolbarAction(page, actions, "Print the message…");
  await tour.visitAndClose("print");
}

/** The context menus of a message and a folder: the move window, the message window and the folder's sync dialog. */
export async function contextMenusStep(tour: WindowTour): Promise<void> {
  const page = tour.page;
  await messageRows(page).filter({ hasText: "Welcome to Nail" }).click({ button: "right" });
  const menu = page.getByRole("menu");
  await expect(menu).toBeVisible();
  await tour.state?.("message context menu");
  await menu.getByRole("menuitem", { name: "Move to…" }).click();
  await tour.visitAndClose("move");
  // R10: the message in a window of its own.
  await messageRows(page).filter({ hasText: "Welcome to Nail" }).click({ button: "right" });
  await page
    .getByRole("menu", { name: "Message actions" })
    .getByRole("menuitem", { name: "Open in new window" })
    .click();
  await tour.visitAndClose("message");
  await page
    .getByRole("treeitem", { name: /^Inbox/ })
    .first()
    .click({ button: "right" });
  await expect(page.getByRole("menu")).toBeVisible();
  await tour.state?.("folder context menu");
  await page.getByRole("menu").getByRole("menuitem", { name: "Synchronization…" }).click();
  await tour.visitAndClose("sync-folder");
}

/**
 * Windows opened by keys: the confirmation center (M4a, "g a"; empty here),
 * About Nail (M4b, F1) and the command palette (M4c, Ctrl+K toggles it).
 */
export async function keyWindowsStep(tour: WindowTour): Promise<void> {
  const page = tour.page;
  await page.keyboard.press("g");
  await page.keyboard.press("a");
  await tour.visitAndClose("confirmation-center");
  await page.keyboard.press("F1");
  await tour.visitAndClose("about-nail");
  await page.keyboard.press("Control+k");
  await tour.visit("command-palette");
  await page.keyboard.press("Escape");
  await expect(tour.window("command-palette")).toBeHidden();
}

/** The names of the settings page's sections, in navigation order (M5b). */
export async function settingsSectionNames(page: Page): Promise<string[]> {
  const view = await openSettings(page);
  const names = await settingsNav(view)
    .getByRole("button")
    .evaluateAll((items) => items.map((item) => item.textContent.trim()));
  expect(names.length, "settings sections").toBeGreaterThan(0);
  return names;
}

/**
 * Dialogs opened from settings sections: pairing a device (needs a remote
 * user), applying a theme or layout, the configuration errors, the M4c
 * wizards and the diagnostics bundle, the plug-in install dialog (M2d).
 */
export async function settingsDialogsStep(tour: WindowTour): Promise<void> {
  const page = tour.page;
  const settings = tour.window("settings");
  await openSettings(page, "Remote access");
  await settings.getByRole("button", { name: "Pair a device" }).first().click();
  await tour.visitAndClose("remote-pair");
  await openSettings(page, "Layout & toolbars");
  const customize = page.getByRole("toolbar", { name: "Customization" });
  await customize.getByRole("button", { name: "Apply a theme or layout…" }).click();
  await tour.visitAndClose("config-merge");
  await customize.getByRole("button", { name: "Configuration errors" }).click();
  await tour.visitAndClose("config-errors");
  await openSettings(page, "Data & backup");
  for (const [button, name] of [
    ["Import…", "import-wizard"],
    ["Export…", "export-wizard"],
    ["Back up…", "backup-wizard"],
    ["Restore…", "restore-wizard"],
    ["Create diagnostics bundle…", "diagnostics-bundle"],
  ] as const) {
    await settings.getByRole("button", { name: button }).click();
    await tour.visitAndClose(name);
  }
  await openSettings(page, "Plug-ins");
  await settings.getByRole("button", { name: "Install a plug-in…" }).click();
  await tour.visitAndClose("plugin-install");
}

/**
 * ADR 0190: the connection log of the account Work, the details of an
 * error (a folder the mock server refuses to open) and the application log.
 */
export async function connlogStep(tour: WindowTour, server: NailServer): Promise<void> {
  const page = tour.page;
  await openWorkLog(page);
  await tour.visitAndClose("connection-log");
  await showRefusedFolderDetails(page, server, await otherMailbox(server));
  await tour.visitAndClose("error-details");
  await allowAllFolders(page, server);
  const settings = await openSettings(page, "Data & backup");
  await settings.getByRole("button", { name: "Show recent lines" }).click();
  await tour.visitAndClose("application-log");
}

/**
 * M3b: a meeting the user organizes in the `calendar` view (agenda): the
 * event editor with its meeting panel (visited as `editor`, when given)
 * and, with `cancel`, the cancel dialog.
 */
export async function meetingStep(
  tour: WindowTour,
  calendar: Locator,
  options: { editor?: string; cancel: boolean },
): Promise<void> {
  await calendar
    .getByRole("button", { name: /^Project kickoff,/ })
    .first()
    .dblclick();
  const meeting = tour
    .window("pim-event-editor")
    .getByRole("region", { name: "Meeting: Project kickoff" });
  await expect(meeting).toBeVisible();
  if (options.editor !== undefined) await tour.visit("pim-event-editor", options.editor);
  if (options.cancel) {
    await meeting.getByRole("button", { name: "Cancel meeting…" }).click();
    await tour.visitAndClose("scheduling-cancel-meeting");
  }
  await tour.close("pim-event-editor");
}

/** Deleting a recurring event asks which occurrences (`teamSync`: an occurrence). */
export async function editScopeStep(tour: WindowTour, occurrence: Locator): Promise<void> {
  await occurrence.focus();
  await tour.page.keyboard.press("Delete");
  await tour.visitAndClose("pim-edit-scope");
}

/** The Gmail account's label dialogs (its inbox shown): new, edit, delete, apply. */
export async function gmailLabelsStep(
  tour: WindowTour,
  labels: { what: (state: "new" | "existing") => string },
): Promise<void> {
  const page = tour.page;
  const labelList = page.locator('[data-part="label-list"]');
  await expect(labelList.getByRole("button", { name: "Edit label Work/Projects" })).toBeVisible();
  await tour.state?.("Gmail account (labels, categories)");
  await labelList.getByRole("button", { name: "New label" }).click();
  await tour.visitAndClose("gmail-label-editor", labels.what("new"));
  await labelList.getByRole("button", { name: "Edit label Work/Projects" }).click();
  await tour.visitAndClose("gmail-label-editor", labels.what("existing"));
  await labelList.getByRole("button", { name: "Delete label Work/Projects" }).click();
  await tour.visitAndClose("gmail-label-delete");
  await messageRows(page).filter({ hasText: "Lunch on Friday?" }).click();
  await expect(page.locator(READER_SUBJECT)).toContainText("Lunch on Friday?");
  await tour.state?.("reader (Gmail message with labels)");
  await toolbarAction(page, messageActions(page), "Labels…");
  await tour.visitAndClose("gmail-apply-labels");
}

/** The calendar view's toolbar. */
export const calendarActions = (page: Page) =>
  page.getByRole("toolbar", { name: "Calendar actions" });

/** The PIM windows the calendar toolbar opens: [button, window]. */
export const PIM_ACTION_WINDOWS = [
  ["New task", "pim-task-editor"],
  ["New contact", "pim-contact-editor"],
  ["Import calendar or contacts", "pim-import"],
  ["Calendars and address books", "pim-sources"],
] as const;

/** The scheduling windows the calendar toolbar opens: [button, window]. */
export const SCHEDULING_ACTION_WINDOWS = [
  ["Find a time", "scheduling-find-time"],
  ["Invitation settings", "scheduling-settings"],
] as const;

/** Shows the calendar view's agenda; answers the view. */
export const showAgenda = (page: Page) => openCalendar(page, { agenda: true });

/** Visits (and closes) each window a toolbar button opens: [button, window]. */
export async function toolbarWindowsStep(
  tour: WindowTour,
  toolbar: Locator,
  windows: readonly (readonly [string, string])[],
): Promise<void> {
  for (const [button, name] of windows) {
    await toolbarAction(tour.page, toolbar, button);
    await tour.visitAndClose(name);
  }
}

/** The systems whose footer order a test can check (R6, ADR 0239). */
export type ViewerOs = Exclude<Os, "other">;

/** What each system's browser reports: its client hint and `navigator.platform`. */
const PLATFORM_OF: Readonly<Record<ViewerOs, readonly [string, string]>> = {
  windows: ["Windows", "Win32"],
  macos: ["macOS", "MacIntel"],
  linux: ["Linux", "Linux x86_64"],
};

/**
 * Makes every page of `page`'s context report `os` as the viewer's system
 * (client hint and `navigator.platform`), so dialogs order their footers
 * for it. Call it before the page loads.
 */
export async function emulateViewerOs(page: Page, os: ViewerOs): Promise<void> {
  await page.addInitScript(([hint, legacy]) => {
    Object.defineProperty(Navigator.prototype, "platform", {
      configurable: true,
      get: () => legacy,
    });
    Object.defineProperty(Navigator.prototype, "userAgentData", {
      configurable: true,
      get: () => ({ platform: hint, mobile: false, brands: [] }),
    });
  }, PLATFORM_OF[os]);
}

/** The page as a viewer on `os` (`emulateViewerOs`), with the mail view of `url` loaded. */
export async function openMailAs(page: Page, url: string, os: ViewerOs): Promise<void> {
  await emulateViewerOs(page, os);
  await openMail(page, url);
}

/** The shared unsaved-changes prompt (the window `unsaved-changes:<key>`, ADR 0239). */
export const unsavedPrompt = (page: Page): Locator =>
  page.locator('[data-part="window"][data-window^="unsaved-changes:"]');

/** What a dialog's shared footer must show. */
export interface FooterExpectation {
  /** The system the page reports (`emulateViewerOs`). */
  os: ViewerOs;
  /** The roles the footer's end group has, in any order; the helper orders them for `os`. */
  roles: readonly FooterRole[];
  /** The role of the button that must have the focus, if checked. */
  focused?: FooterRole | "start";
  /** Whether an editor's Delete… sits at the start (default: none). */
  start?: boolean;
}

/**
 * A destructive confirmation (R6, ADR 0239 rule 5): the verb and Cancel in
 * `os`'s order, the verb red, the focus on Cancel.
 */
export async function expectDestructiveConfirm(question: Locator, os: ViewerOs): Promise<void> {
  await expectDialogFooter(question, { os, roles: ["primary", "cancel"], focused: "cancel" });
  await expect(question.locator('button[data-role="primary"]')).toHaveAttribute(
    "data-variant",
    "danger",
  );
}

/**
 * Checks the shared footer of `dialog` (its last `dialog.footer`): the
 * system it follows, its end group's buttons in that system's order by
 * role, the start button and the focused button.
 */
export async function expectDialogFooter(
  dialog: Locator,
  expected: FooterExpectation,
): Promise<void> {
  const footer = dialog.locator('[data-part="dialog.footer"]').last();
  await expect(footer).toBeVisible();
  await expect(footer).toHaveAttribute("data-os", expected.os);
  const order: readonly FooterRole[] = expected.roles.includes("done")
    ? ["done"]
    : footerOrder(expected.os).filter((role) => expected.roles.includes(role));
  await expect
    .poll(() =>
      footer
        .locator('[data-part="dialog.footer.end"] > button')
        .evaluateAll((buttons) => buttons.map((b) => b.getAttribute("data-role"))),
    )
    .toEqual(order);
  await expect(footer.locator('[data-part="dialog.footer.start"] > button')).toHaveCount(
    expected.start === true ? 1 : 0,
  );
  if (expected.focused !== undefined) {
    await expect(footer.locator(`button[data-role="${expected.focused}"]`)).toBeFocused();
  }
}

/**
 * The footers of the tour's windows as they open (R6, ADR 0239): the roles
 * of the end group, the focused button (where the dialog sets it) and an
 * editor's start button. A window with a footer that is not listed is
 * still checked for the order of the viewer's system.
 */
export const TOUR_FOOTERS: Readonly<Record<string, Omit<FooterExpectation, "os">>> = {
  "mail-delete-permanently": { roles: ["primary", "cancel"], focused: "cancel" },
  "composer-discard": { roles: ["primary", "cancel"], focused: "cancel" },
  "unsaved-changes": { roles: ["primary", "secondary", "cancel"], focused: "primary" },
  "gmail-label-delete": { roles: ["primary", "cancel"], focused: "cancel" },
  "scheduling-cancel-meeting": { roles: ["primary", "cancel"], focused: "cancel" },
  "theme-delete": { roles: ["primary", "cancel"], focused: "cancel" },
  print: { roles: ["primary", "secondary", "cancel"] },
};

/**
 * The shared dialog pattern of window `name` (R6, ADR 0239), opened on a
 * page that reports `os`: a dialog window has its × (a view's window in
 * the view host has none); a shared footer follows `os` with its buttons in
 * that system's order by role (and {@link TOUR_FOOTERS}' roles and focus);
 * a destructive button never has the focus.
 */
export async function expectDialogPattern(
  window: Locator,
  name: string,
  os: ViewerOs,
): Promise<void> {
  const isDialog = await window.evaluate((el) => el.getAttribute("data-part") === "window");
  if (isDialog) {
    await expect(window.locator('[data-part="window.close"]').first(), `${name}: ×`).toBeVisible();
  }
  await expect(
    window.locator('button[data-variant="danger"]:focus'),
    `${name}: a destructive button has the focus`,
  ).toHaveCount(0);
  // Every confirmation is the shared one (no hand-written question body).
  await expect(
    window.locator('[data-confirm]:not([data-part="dialog.confirm"])'),
    `${name}: a confirmation outside the shared ConfirmDialog`,
  ).toHaveCount(0);
  const known = TOUR_FOOTERS[name];
  if (known !== undefined) {
    await expectDialogFooter(window, { os, ...known });
    return;
  }
  const footers = window.locator('[data-part="dialog.footer"]');
  if ((await footers.count()) === 0) {
    // A modal confirmation always ends with the shared footer.
    const modal = await window.evaluate((el) => el.hasAttribute("data-modal"));
    const buttons = await window
      .locator('[data-part="window.body"] button[data-part="form.button"]')
      .count();
    expect(modal && buttons > 0, `${name}: a modal window without the shared footer`).toBe(false);
    return;
  }
  const footer = footers.last();
  if (!(await footer.isVisible())) return;
  await expect(footer, `${name}: footer system`).toHaveAttribute("data-os", os);
  const roles = await footer
    .locator('[data-part="dialog.footer.end"] > button')
    .evaluateAll((buttons) => buttons.map((b) => b.getAttribute("data-role") as FooterRole));
  const expected = roles.includes("done")
    ? ["done"]
    : footerOrder(os).filter((role) => roles.includes(role));
  expect(roles, `${name}: footer order on ${os}`).toEqual(expected);
}
