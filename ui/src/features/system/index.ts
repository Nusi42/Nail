/**
 * Feature slot of M4b WP114 (contract ADR 0087): the Windows desktop app's
 * own settings and screens — updates and "About" (version, check now, release notes, download / restart-to-install, policy-disabled
 * state), tray and startup settings, the `nail plugin dev` endpoint switch,
 * default apps (status and the button to Settings → Default apps), the
 * first-run screen and the composer notice for mail from other programs
 * (Simple MAPI "Send to", `LaunchRequest::ComposeDraft`).
 *
 * Contributions: widgets `update-settings` (option `show-installation`),
 * `desktop-settings` (option `show-dev-endpoint`), `default-apps` (option
 * `show-mapi`); dialogs `about-nail`, `third-party-licences`, `first-run`; actions `system.about`,
 * `system.check-updates`, `system.first-run`, `system.default-apps`,
 * `system.reload`; the
 * effect `FirstRunGate`; for other slots `openProgramDraft` (launch) and
 * `ProgramDraftNotice` (composer). Theme base CSS: `SYSTEM_BASE_CSS`.
 *
 * Only WP114 edits the files in this directory (plus
 * `locales/{en,de}/system.ftl`). The central registry (`../registry.ts`)
 * merges these exports into the app; see `../README.md`. The contract's
 * texts are in `locales/en/core-desktop.ftl`.
 */
import type { Event as NailEvent } from "../../api/generated";
import type { Feature, FeatureEventHandler } from "../types";
import { AboutNailDialog, AboutNailWidget } from "./AboutNail";
import { aboutLinks } from "./about";
import type { ActionInfo } from "../../actions/palette";
import { openMailLink } from "../../widgets/ReaderLinks";
import { DefaultAppsWidget } from "./DefaultApps";
import { DesktopSettingsWidget } from "./DesktopSettings";
import { FirstRunDialog, FirstRunGate } from "./FirstRun";
import { LicencesDialog } from "./ThirdPartyLicences";
import {
  ABOUT_ACTION,
  ABOUT_DIALOG,
  ABOUT_WIDGET,
  CHECK_UPDATES_ACTION,
  DEFAULT_APPS_ACTION,
  DEFAULT_APPS_WIDGET,
  DESKTOP_SETTINGS_WIDGET,
  FIRST_RUN_ACTION,
  FIRST_RUN_DIALOG,
  LICENCES_DIALOG,
  RELOAD_ACTION,
  UPDATE_SETTINGS_WIDGET,
  WHATS_NEW_ACTION,
} from "./names";
import { reloadPage } from "../../state/pageDiagnostics";
import { hasFeature, loadedPlatform } from "../../state/platform";
import { loadAbout, loadedAboutHost, systemKeys } from "./queries";
import { UpdateSettingsWidget } from "./UpdateSettings";

export * from "./model";
export * from "./names";
export { systemKeys, useAbout } from "./queries";
export { systemStoreFor } from "./store";
export { SYSTEM_BASE_CSS } from "./parts";
export { AboutNail, AboutNailWidget } from "./AboutNail";
export { aboutDetailsText, aboutLinks, aboutRows } from "./about";
export { ChooseDefaultAppsButton, DefaultAppsContent } from "./DefaultApps";
export { FirstRun, FirstRunGate } from "./FirstRun";
export { openProgramDraft, ProgramDraftNotice, programDraftMessage } from "./ProgramDraft";
export { UpdateSection } from "./UpdateSettings";
export { ReleaseNotes, UpdateStatusPanel } from "./UpdateStatus";

/** The core's events that change what this feature shows. */
export const SYSTEM_EVENTS = [
  "UpdateStatusChanged",
  "DesktopSettingsChanged",
  "DefaultAppsChanged",
] as const satisfies readonly NailEvent["type"][];

/** Layout widget kinds → components (kinds registered in nail-config `widgets/system.rs`). */
export const widgets: Feature["widgets"] = {
  [UPDATE_SETTINGS_WIDGET]: UpdateSettingsWidget,
  [DESKTOP_SETTINGS_WIDGET]: DesktopSettingsWidget,
  [DEFAULT_APPS_WIDGET]: DefaultAppsWidget,
  [ABOUT_WIDGET]: AboutNailWidget,
};

/** Action ids → handlers. */
export const actions: Feature["actions"] = {
  /** Opens "About Nail". */
  [ABOUT_ACTION]: {
    run: (ctx) => {
      ctx.store.getState().openWindow(ABOUT_DIALOG);
    },
  },
  /** Opens the first-run screen again. */
  [FIRST_RUN_ACTION]: {
    run: (ctx) => {
      ctx.store.getState().openWindow(FIRST_RUN_DIALOG);
    },
  },
  /**
   * Opens the running version's release notes in the browser (R9; the
   * account menu's "What's new").
   */
  [WHATS_NEW_ACTION]: {
    run: async (ctx) => {
      const facts = await loadAbout(ctx.queryClient, ctx.client);
      await openMailLink(ctx, aboutLinks(facts).releaseNotes);
    },
  },
  /**
   * Checks for updates now (the status arrives with `UpdateStatusChanged`).
   * Off once the About facts say a server serves the UI (web mode has no
   * updater; R9: the account menu hides it there).
   */
  [CHECK_UPDATES_ACTION]: {
    enabled: (ctx) => loadedAboutHost(ctx.queryClient) !== "server",
    run: async (ctx) => {
      const answer = await ctx.client.call({ type: "CheckForUpdates" });
      if (answer.type === "UpdateStatus") {
        // Refetched, not set: events may already be newer than the answer.
        await ctx.queryClient.invalidateQueries({ queryKey: systemKeys.updates });
      } else {
        // Disabled, busy or not the desktop app: "About" shows why.
        ctx.store.getState().openWindow(ABOUT_DIALOG);
      }
    },
  },
  /**
   * Reloads the window (ADR 0207): for a page that still runs but shows
   * nothing. F5 and Ctrl+R check for new mail (ADR 0183); a dead page is
   * reloaded by the desktop shell itself.
   */
  [RELOAD_ACTION]: {
    run: () => {
      reloadPage();
    },
  },
  /** Opens Windows Settings → Default apps on Nail's page. */
  [DEFAULT_APPS_ACTION]: {
    enabled: (ctx) => hasFeature(loadedPlatform(ctx.queryClient), "default-apps"),
    run: async (ctx) => {
      await ctx.client.call({ type: "OpenDefaultAppsSettings" });
    },
  },
};

/** Command-palette descriptions of the actions added after M4c (R9). */
export const actionInfo: Readonly<Record<string, ActionInfo>> = {
  [WHATS_NEW_ACTION]: {
    title: "system-action-whats-new",
    keywords: "system-keywords-whats-new",
    icon: "file-text",
  },
};

/** Dialog names → components. */
export const dialogs: NonNullable<Feature["dialogs"]> = {
  [ABOUT_DIALOG]: AboutNailDialog,
  [FIRST_RUN_DIALOG]: FirstRunDialog,
  // R11 (ADR 0269): the build's third-party licences, opened from About.
  [LICENCES_DIALOG]: LicencesDialog,
};

/**
 * The window model of this feature's windows (M5c, ADR 0116): tool windows
 * are non-modal with their default and minimum sizes; only confirmations
 * (`confirmation: true`) are modal. The layout's `window` properties win.
 */
export const windows: NonNullable<Feature["windows"]> = {
  // R9: a compact window; the facts scroll when they need more room. R11:
  // tall enough that web mode shows everything down to the links (Third-party
  // licences) in every theme, High contrast's larger text included.
  [ABOUT_DIALOG]: { size: { width: 500, height: 600 }, min_size: { width: 380, height: 360 } },
  [FIRST_RUN_DIALOG]: { size: { width: 760, height: 600 }, min_size: { width: 560, height: 440 } },
  // R11: room for name, version and licence; the list scrolls.
  [LICENCES_DIALOG]: { size: { width: 560, height: 560 }, min_size: { width: 400, height: 360 } },
};

/** Keeps the queries fresh: the update status arrives with its event. */
export const handleSystemEvent: FeatureEventHandler = (event, { queryClient }) => {
  switch (event.type) {
    case "UpdateStatusChanged":
      // A fetch still running (the refetch after "Check now") read an older
      // status: it must not land after this one and undo it.
      void queryClient.cancelQueries({ queryKey: systemKeys.updates });
      queryClient.setQueryData(systemKeys.updates, event.status);
      break;
    case "DesktopSettingsChanged":
      void queryClient.invalidateQueries({ queryKey: systemKeys.desktop });
      break;
    case "DefaultAppsChanged":
      void queryClient.invalidateQueries({ queryKey: systemKeys.defaultApps });
      break;
  }
};

/** Handlers for the core's events. */
export const events: NonNullable<Feature["events"]> = [handleSystemEvent];
/** Background components: offers the first-run screen once. */
export const effects: NonNullable<Feature["effects"]> = [FirstRunGate];

/**
 * Settings labels per widget kind, for the settings search (M5b WP163, ADR
 * 0109): Fluent ids of the setting labels each widget shows.
 */
export const settings: NonNullable<Feature["settings"]> = {
  [UPDATE_SETTINGS_WIDGET]: {
    labels: [
      "system-settings-tab-updates",
      "system-updates-title",
      "system-update-options",
      "system-update-auto-check",
      "system-update-auto-download",
    ],
    keywords: "settings-keywords-update-settings",
  },
  [DESKTOP_SETTINGS_WIDGET]: {
    labels: [
      "system-settings-tab-desktop",
      "system-desktop-title",
      "system-desktop-tray",
      "system-desktop-close-to-tray",
      "system-desktop-developer",
      "system-desktop-dev-endpoint",
    ],
    platformLabels: {
      "start-with-system": [
        "system-desktop-startup",
        "system-desktop-start-with-windows",
        "system-desktop-start-hidden",
      ],
    },
    keywords: "settings-keywords-desktop-settings",
  },
  [ABOUT_WIDGET]: {
    labels: [
      "system-action-about",
      "system-about-facts",
      "system-about-build",
      "system-about-channel",
      "system-about-licence",
      "system-about-third-party",
      "system-about-copy",
    ],
    keywords: "system-keywords-about",
  },
  [DEFAULT_APPS_WIDGET]: {
    labels: [
      "system-settings-tab-default-apps",
      "system-default-apps-title",
      "system-default-apps-list",
      "system-default-apps-choose",
    ],
    platformLabels: { "simple-mapi": ["system-default-apps-mapi"] },
    keywords: "settings-keywords-default-apps",
    requires: "default-apps",
  },
};
