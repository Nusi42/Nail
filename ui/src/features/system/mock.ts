/**
 * The mock core's answers to the M4b desktop requests (ADR 0087), used by
 * `MockTransport` (`../../api/mock.ts` routes exactly these requests here).
 *
 * Like the core with a desktop host: settings are stored in
 * `data.features.system`; the host's side (installation facts, updater,
 * update server, Run key, default apps) is simulated there too. The policy
 * wins (a disabled updater reports `disabled` and refuses checks with
 * `forbidden`), checks / downloads /
 * installs follow the state machine (`conflict` otherwise).
 *
 * The simulated updater moves on by itself like the shell's: a check finds
 * the newest release on the simulated update server (`release`, GitHub's
 * latest release; ADR 0210), downloads it in steps (automatically with `auto_download`)
 * and becomes "ready to install"; `failNext` makes the next check or
 * download fail. Tests and demos also move it by hand with
 * `setUpdateState`, which cancels the steps under way. With
 * `desktop: false` everything but the first run answers `unsupported` like
 * `nail serve`.
 *
 * R11 (ADR 0269): the installation's Simple MAPI facts are the default-app
 * status's (`installationOf`, one source like the shell's check);
 * `OpenKnownFolder` records `open-folder:<folder>` in `calls`;
 * `GetThirdPartyLicences` answers `thirdPartyLicences` in every mode.
 *
 * `simulateMapiSendMail` plays the Simple MAPI path (`Service::submit_mapi`):
 * a program's "Send to" becomes a saved draft plus a `ComposeDraft` launch
 * request — never a sent message.
 */
import {
  NAIL_LICENCE,
  NAIL_SOURCE_URL,
  UPDATE_DISABLED_REASON_MESSAGE_IDS,
  type AboutFacts,
  type Address,
  type DefaultAppsStatus,
  type DesktopSettings,
  type Draft,
  type FirstRunState,
  type InstallationInfo,
  type MapiResult,
  type ThirdPartyLicences,
  type ThirdPartyPackage,
  type Request,
  type Response,
  type UpdateFailure,
  type UpdateInfo,
  type UpdateSettings,
  type UpdateState,
  type UpdateStatus,
} from "../../api/generated";
import type { MockCore } from "../../api/mockMail";
import { answerComposer, saveRichDraft } from "../composer/mock";
import { DEFAULT_APP_TARGETS, canCheck, canDownload, canInstall, compareVersions } from "./model";

/** The requests this feature answers. */
export const SYSTEM_REQUESTS = [
  // R9 (ADR 0259): About Nail, answered in web mode too.
  "GetAbout",
  // R11 (ADR 0269): third-party licences (every mode) and known folders.
  "GetThirdPartyLicences",
  "OpenKnownFolder",
  "GetInstallation",
  "GetUpdateStatus",
  "SetUpdateSettings",
  "CheckForUpdates",
  "DownloadUpdate",
  "InstallUpdate",
  "GetDesktopSettings",
  "SetDesktopSettings",
  "GetDefaultApps",
  "OpenDefaultAppsSettings",
  "GetFirstRun",
  "CompleteFirstRun",
] as const satisfies readonly Request["type"][];

export type SystemRequest = Extract<Request, { type: (typeof SYSTEM_REQUESTS)[number] }>;

export function isSystemRequest(request: Request): request is SystemRequest {
  return (SYSTEM_REQUESTS as readonly string[]).includes(request.type);
}

/** Mock-core state of this feature (core store + simulated desktop host). */
export interface SystemMockState {
  /** Whether a desktop host exists (false = `nail serve`). */
  desktop: boolean;
  installation: InstallationInfo;
  updateSettings: UpdateSettings;
  updateState: UpdateState;
  lastCheckedAt: string | null;
  desktopSettings: DesktopSettings;
  /** The machine-wide Run key (MSI `AUTOSTART=1`) starts Nail for everyone. */
  startWithWindowsManaged: boolean;
  defaultApps: DefaultAppsStatus;
  /** The build's third-party licences (`null` = a build without the list). */
  thirdPartyLicences: ThirdPartyLicences | null;
  firstRun: FirstRunState;
  /**
   * Host calls, in order (`check`, `download`, `install`, `open-settings`,
   * `open-folder:<folder>`).
   */
  calls: string[];
  /** The newest release on the simulated update server (`null` = none). */
  release: UpdateInfo | null;
  /** The next check / download fails this way (then it is cleared). */
  failNext: UpdateFailure | null;
  /** Whether checks and downloads move on by themselves (off = by hand). */
  autoProgress: boolean;
  /** Download steps until "ready to install". */
  downloadSteps: number;
  /** Bumped by every state change; pending steps of an older one stop. */
  generation: number;
}

const RELEASE_NOTES = `## What's new

- Faster search in large folders
- **Calendar:** week numbers in the month view
- Fixes for [Exchange](https://example.org/notes) shared mailboxes`;

export function createSystemMockState(): SystemMockState {
  return {
    desktop: true,
    installation: {
      version: "1.0.0",
      kind: "nsis",
      scope: "per-user",
      architecture: "x64",
      install_dir: "C:\\Users\\ada\\AppData\\Local\\Programs\\Nail",
      updates_disabled: null,
      // `installationOf` fills it from `defaultApps.mapi`.
      mapi: null,
      webview_version: "131.0.2903.70",
    },
    updateSettings: { auto_check: true, auto_download: true },
    updateState: { state: "idle" },
    lastCheckedAt: null,
    desktopSettings: {
      close_to_tray: true,
      start_hidden: true,
      start_with_windows: false,
      plugin_dev_endpoint: false,
    },
    startWithWindowsManaged: false,
    defaultApps: {
      registered: true,
      associations: DEFAULT_APP_TARGETS.map((target) => ({
        target,
        registered: true,
        state: target === "mailto" ? "other" : "unknown",
      })),
      mapi: { registered: true, state: "other" },
    },
    thirdPartyLicences: { packages: structuredClone(MOCK_THIRD_PARTY_PACKAGES) },
    // A returning user: the first-run screen would cover every mock view.
    // Demos and tests set `completed: false` to see it.
    firstRun: {
      completed: true,
      completed_at: "2026-09-01T08:00:00Z",
      completed_version: "1.0.0",
    },
    calls: [],
    release: {
      version: "1.1.0",
      published_at: "2026-09-30T09:00:00Z",
      notes: RELEASE_NOTES,
      size_bytes: 48_000_000,
    },
    failNext: null,
    autoProgress: true,
    downloadSteps: 4,
    generation: 0,
  };
}

/** The composed status (`UpdateStatus::compose`): the policy wins. */
export function updateStatusOf(state: SystemMockState): UpdateStatus {
  const { installation } = state;
  return {
    current_version: installation.version,
    settings: structuredClone(state.updateSettings),
    state:
      installation.updates_disabled === null
        ? structuredClone(state.updateState)
        : { state: "disabled", reason: installation.updates_disabled },
    last_checked_at: state.lastCheckedAt,
  };
}

/** Sets the updater state and emits `UpdateStatusChanged` (no generation bump). */
function move(core: MockCore, update: UpdateState): void {
  const state = core.data.features.system;
  state.updateState = update;
  if (update.state === "up-to-date" || update.state === "available") {
    state.lastCheckedAt = new Date().toISOString();
  }
  core.emit({ type: "UpdateStatusChanged", status: updateStatusOf(state) });
}

/** Moves the simulated updater by hand and emits `UpdateStatusChanged`. */
export function setUpdateState(core: MockCore, update: UpdateState): void {
  core.data.features.system.generation++;
  move(core, update);
}

/** Runs `step` later unless the updater changed meanwhile. */
function later(core: MockCore, step: () => void): void {
  const state = core.data.features.system;
  if (!state.autoProgress) return;
  const generation = state.generation;
  core.later(() => {
    if (state.generation === generation) step();
  });
}

/** The newest release on the update server, when newer than this one. */
function newerRelease(state: SystemMockState): UpdateInfo | null {
  const { release } = state;
  if (release === null || compareVersions(release.version, state.installation.version) <= 0) {
    return null;
  }
  return structuredClone(release);
}

function takeFailure(state: SystemMockState): UpdateFailure | null {
  const failure = state.failNext;
  state.failNext = null;
  return failure;
}

function runCheck(core: MockCore): void {
  later(core, () => {
    const state = core.data.features.system;
    const failure = takeFailure(state);
    if (failure !== null) {
      move(core, { state: "failed", failure, detail: "mock: check failed", update: null });
      return;
    }
    const update = newerRelease(state);
    if (update === null) {
      move(core, { state: "up-to-date" });
      return;
    }
    move(core, { state: "available", update });
    if (state.updateSettings.auto_download) startDownload(core, update);
  });
}

function startDownload(core: MockCore, update: UpdateInfo): void {
  const state = core.data.features.system;
  state.generation++;
  const total = update.size_bytes;
  move(core, { state: "downloading", update, downloaded_bytes: 0, total_bytes: total });
  const steps = Math.max(1, state.downloadSteps);
  const step = (n: number) => {
    later(core, () => {
      if (n === 1) {
        const failure = takeFailure(state);
        if (failure !== null) {
          move(core, { state: "failed", failure, detail: "mock: download failed", update });
          return;
        }
      }
      if (n >= steps) {
        move(core, { state: "ready-to-install", update });
        return;
      }
      const done = total === null ? n * 1_000_000 : Math.round((total * n) / steps);
      move(core, { state: "downloading", update, downloaded_bytes: done, total_bytes: total });
      step(n + 1);
    });
  };
  step(1);
}

function error(
  code: "unsupported" | "forbidden" | "conflict" | "not_found",
  message: string,
  id?: string,
): Response {
  return {
    type: "Error",
    code,
    message,
    ...(id === undefined ? {} : { localized: { id, args: {} } }),
  };
}

function settingsUri(installation: InstallationInfo): string {
  switch (installation.scope) {
    case "per-user":
      return "ms-settings:defaultapps?registeredAppUser=Nail";
    case "per-machine":
      return "ms-settings:defaultapps?registeredAppMachine=Nail";
    default:
      return "ms-settings:defaultapps";
  }
}

/** The mock machine's system, as the core names it (`desktop/about.rs`). */
export const MOCK_OS = "Windows 11 Pro 25H2 (10.0.26100.4652)";
/** The core's own components, as the core lists them (sample versions). */
export const MOCK_COMPONENTS: AboutFacts["components"] = [
  { name: "Nail Client API", version: "1" },
  { name: "Nail database", version: "28" },
];

/** A sample of the packages a build lists (`GetThirdPartyLicences`). */
export const MOCK_THIRD_PARTY_PACKAGES: ThirdPartyPackage[] = [
  {
    name: "serde",
    version: "1.0.219",
    licence: "MIT OR Apache-2.0",
    url: "https://github.com/serde-rs/serde",
    ecosystem: "cargo",
  },
  {
    name: "tokio",
    version: "1.45.0",
    licence: "MIT",
    url: "https://github.com/tokio-rs/tokio",
    ecosystem: "cargo",
  },
  {
    name: "react",
    version: "19.1.0",
    licence: "MIT",
    url: "https://github.com/facebook/react",
    ecosystem: "npm",
  },
];

/**
 * The installation facts as the shell reports them: the Simple MAPI
 * registration is the default-app status's (R11, ADR 0269).
 */
export function installationOf(state: SystemMockState): InstallationInfo {
  return { ...structuredClone(state.installation), mapi: structuredClone(state.defaultApps.mapi) };
}

/** The mock build: a development build of the installation's version. */
export const MOCK_BUILD_COMMIT = "0123456789abcdef0123456789abcdef01234567";

/** "About Nail" as the core answers it: the desktop facts only with a host. */
export function aboutFactsOf(state: SystemMockState): AboutFacts {
  return {
    build: {
      version: state.installation.version,
      commit: MOCK_BUILD_COMMIT,
      date: "2026-12-01T09:00:00Z",
      channel: "development",
    },
    host: state.desktop ? "desktop" : "server",
    os: MOCK_OS,
    data_dir: "C:\\Users\\ada\\AppData\\Roaming\\Nail",
    installation: state.desktop ? installationOf(state) : null,
    components: structuredClone(MOCK_COMPONENTS),
    licence: NAIL_LICENCE,
    source_url: NAIL_SOURCE_URL,
  };
}

export function answerSystem(core: MockCore, request: SystemRequest): Response {
  const state = core.data.features.system;
  if (request.type === "GetAbout") {
    return { type: "About", facts: aboutFactsOf(state) };
  }
  if (request.type === "GetThirdPartyLicences") {
    return { type: "ThirdPartyLicences", licences: structuredClone(state.thirdPartyLicences) };
  }
  if (request.type === "GetFirstRun") {
    return { type: "FirstRun", state: structuredClone(state.firstRun) };
  }
  if (request.type === "CompleteFirstRun") {
    state.firstRun = {
      completed: true,
      completed_at: new Date().toISOString(),
      completed_version: state.installation.version,
    };
    return { type: "FirstRun", state: structuredClone(state.firstRun) };
  }
  if (!state.desktop) {
    return error("unsupported", "only the desktop app has this", "desktop-unavailable");
  }
  const status = (): Response => ({ type: "UpdateStatus", status: updateStatusOf(state) });
  const desktop = (): Response => ({
    type: "DesktopSettings",
    settings: {
      ...structuredClone(state.desktopSettings),
      // As the shell: the machine's Run key keeps it on.
      start_with_windows: state.desktopSettings.start_with_windows || state.startWithWindowsManaged,
    },
    dev_endpoint_url: state.desktopSettings.plugin_dev_endpoint ? "http://127.0.0.1:47811/" : null,
    start_with_windows_managed: state.startWithWindowsManaged,
  });
  switch (request.type) {
    case "GetInstallation":
      return { type: "Installation", info: installationOf(state) };
    case "GetUpdateStatus":
      return status();
    case "SetUpdateSettings": {
      state.updateSettings = structuredClone(request.settings);
      core.emit({ type: "UpdateStatusChanged", status: updateStatusOf(state) });
      return status();
    }
    case "CheckForUpdates":
    case "DownloadUpdate":
    case "InstallUpdate": {
      const reason = state.installation.updates_disabled;
      if (reason !== null) {
        return error(
          "forbidden",
          "updates are disabled",
          UPDATE_DISABLED_REASON_MESSAGE_IDS[reason],
        );
      }
      const allowed =
        request.type === "CheckForUpdates"
          ? canCheck(state.updateState)
          : request.type === "DownloadUpdate"
            ? canDownload(state.updateState)
            : canInstall(state.updateState);
      if (!allowed) return error("conflict", `${request.type} does not apply now`);
      if (request.type === "CheckForUpdates") {
        state.calls.push("check");
        state.generation++;
        move(core, { state: "checking" });
        runCheck(core);
        return status();
      }
      if (request.type === "DownloadUpdate") {
        state.calls.push("download");
        if (state.updateState.state === "available") startDownload(core, state.updateState.update);
        return status();
      }
      state.calls.push("install");
      if (state.updateState.state === "ready-to-install") {
        state.generation++;
        move(core, { state: "installing", update: state.updateState.update });
      }
      return { type: "Done" };
    }
    case "GetDesktopSettings":
      return desktop();
    case "SetDesktopSettings":
      state.desktopSettings = structuredClone(request.settings);
      core.emit({ type: "DesktopSettingsChanged" });
      return desktop();
    case "GetDefaultApps":
      return {
        type: "DefaultApps",
        status: structuredClone(state.defaultApps),
        settings_uri: settingsUri(state.installation),
      };
    case "OpenDefaultAppsSettings":
      state.calls.push("open-settings");
      return { type: "Done" };
    case "OpenKnownFolder":
      if (request.folder === "install" && state.installation.install_dir === null) {
        return error("not_found", "the install folder is not known", "known-folder-missing");
      }
      state.calls.push(`open-folder:${request.folder}`);
      return { type: "Done" };
  }
}

/** Like the user choosing Nail in Settings → Default apps (emits `DefaultAppsChanged`). */
export function setDefaultApps(core: MockCore, change: (status: DefaultAppsStatus) => void): void {
  change(core.data.features.system.defaultApps);
  core.emit({ type: "DefaultAppsChanged" });
}

// ---- Simple MAPI ("Send to" from another program) ----

/** A recipient as `MAPISendMail` passes it (`nail_api::mapi::MapiRecipient`). */
export interface MockMapiRecipient {
  class: "to" | "cc" | "bcc";
  name: string | null;
  address: string | null;
}

/**
 * A file the program attaches; `data` (base64) and `mime` stand in for the
 * file on disk — no `data` = the file was not found.
 */
export interface MockMapiAttachment {
  path: string;
  file_name: string | null;
  mime?: string;
  data?: string;
}

/** One `MAPISendMail(W)` call (`nail_api::mapi::MapiMessage`). */
export interface MockMapiMessage {
  subject: string | null;
  body: string | null;
  recipients: readonly MockMapiRecipient[];
  attachments: readonly MockMapiAttachment[];
  ui: "dialog" | "modeless" | "none";
  program: string | null;
}

const MAPI_ADDRESS = /^[^\s@<>]+@[^\s@<>]+$/;

/** `MapiRecipient::email`: the address without `SMTP:` / `<>`, else a name that is one. */
export function mapiRecipientEmail(recipient: MockMapiRecipient): string | null {
  const strip = (text: string | null) => {
    if (text === null) return null;
    const value = text
      .trim()
      .replace(/^smtp:/i, "")
      .replace(/^<(.*)>$/, "$1")
      .trim();
    return MAPI_ADDRESS.test(value) ? value : null;
  };
  return strip(recipient.address) ?? strip(recipient.name);
}

function mapiFileName(attachment: MockMapiAttachment): string {
  const last = (text: string | null) => {
    const name = text?.split(/[\\/]/).pop()?.trim() ?? "";
    return name === "" ? null : name;
  };
  return last(attachment.file_name) ?? last(attachment.path) ?? "attachment";
}

/**
 * Plays `Service::submit_mapi`: checks the message like `MapiMessage::check`,
 * reads the files, saves a plain-text draft from the default identity (the
 * body above the signature) and queues `LaunchRequest::ComposeDraft`.
 * Answers the MAPI result the DLL would return; nothing is ever sent, even
 * for `ui: "none"`.
 */
export function simulateMapiSendMail(core: MockCore, message: MockMapiMessage): MapiResult {
  if (message.recipients.length > 500) return "too-many-recipients";
  if (message.attachments.length > 100) return "too-many-files";
  if ((message.subject?.length ?? 0) + (message.body?.length ?? 0) > 8 * 1024 * 1024) {
    return "text-too-large";
  }
  const emails = message.recipients.map(mapiRecipientEmail);
  if (emails.some((e) => e === null)) return "invalid-recips";
  if (message.attachments.some((a) => !/^(?:[A-Za-z]:\\|\\\\)/.test(a.path))) {
    return "attachment-not-found";
  }
  if (message.attachments.some((a) => a.data === undefined)) return "attachment-not-found";

  const created = answerComposer(core, {
    type: "NewDraft",
    identity_id: null,
    account_id: null,
    mode: "plain",
    context: null,
  });
  if (created.type !== "Draft") return "login-failure";
  const draft: Draft = created.draft;
  const byClass = (cls: MockMapiRecipient["class"]): Address[] =>
    message.recipients.flatMap((r, i) =>
      r.class === cls
        ? [{ name: r.name !== emails[i] ? r.name : null, email: emails[i] ?? "" }]
        : [],
    );
  draft.to = byClass("to");
  draft.cc = byClass("cc");
  draft.bcc = byClass("bcc");
  draft.subject = message.subject ?? "";
  // The program's text above the signature the new draft carries.
  draft.text = `${message.body ?? ""}${draft.text}`;
  for (const attachment of message.attachments) {
    const answer = answerComposer(core, {
      type: "UploadAttachment",
      filename: mapiFileName(attachment),
      mime: attachment.mime ?? "application/octet-stream",
      data: attachment.data ?? "",
      content_id: null,
    });
    if (answer.type !== "AttachmentUploaded") {
      return answer.type === "Error" && answer.code === "too_large"
        ? "attachment-too-large"
        : "attachment-open-failure";
    }
    draft.attachments.push(answer.attachment);
  }
  const saved = saveRichDraft(core, draft);
  if (saved.type !== "DraftSaved") return "failure";
  core.data.launches.push({
    type: "ComposeDraft",
    draft_id: saved.draft_id,
    program: message.program,
  });
  core.emit({ type: "LaunchRequested" });
  return "success";
}
