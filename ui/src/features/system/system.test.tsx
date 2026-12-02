/**
 * The desktop settings and screens against the mock core with its
 * simulated desktop host (`mock.ts`): updates and "About", tray and
 * startup, default apps, the first-run screen and the composer notice for
 * drafts from other programs.
 */
import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ActionsProvider } from "../../actions/ActionsProvider";
import { NodeView } from "../../layout/LayoutRenderer";
import { useComposeContext } from "../../state/hooks";
import { createEnv, onPlatform, renderWithProviders, widget, type Env } from "../../test/harness";
import { discardSettings, renderSettings, saveBar, saveSettingsDone } from "../settings/testing";
import { richStoreFor } from "../composer/store";
import { appRegistry } from "../registry";
import { remoteStore } from "../remote";
import { NAIL_LICENCE, NAIL_SOURCE_URL } from "../../api/generated";
import {
  ABOUT_DIALOG,
  LICENCES_DIALOG,
  ABOUT_WIDGET,
  DEFAULT_APPS_ACTION,
  FIRST_RUN_DIALOG,
  IMPORT_WIZARD_ACTION,
  handleSystemEvent,
  openProgramDraft,
  programDraftMessage,
} from ".";
import {
  MOCK_BUILD_COMMIT,
  MOCK_OS,
  setDefaultApps,
  setUpdateState,
  simulateMapiSendMail,
} from "./mock";
import { AboutNail, AboutNailDialog } from "./AboutNail";
import { LicencesDialog } from "./ThirdPartyLicences";
import { violations } from "../../test/axe";
import { FirstRun, FirstRunGate } from "./FirstRun";
import { ProgramDraftNotice } from "./ProgramDraft";
import { activeComposer } from "../composer/sessions";
import { actionContext } from "../../test/env";
import { must } from "../../test/must";
import { queryKeys } from "../../state/queries";

afterEach(() => {
  // Unmount before resetting module-level stores.
  cleanup();
  remoteStore.getState().clear();
});

/** Forwards the core's events to the feature's handler, like the app. */
function listen(env: Env): () => void {
  return env.client.subscribe((event) => {
    handleSystemEvent(event, {
      client: env.client,
      queryClient: env.queryClient,
      store: env.store,
    });
  });
}

function sent(env: Env, type: string) {
  return env.transport.requests.filter((r) => r.type === type);
}

const release = {
  version: "1.1.0",
  published_at: null,
  notes: "## New\n\n- Faster search\n- <script>alert(1)</script>",
  size_bytes: 48_000_000,
} as const;

/** The update settings with "Check now" pressed. */
async function checkForUpdates(env: Env) {
  const stop = listen(env);
  const user = userEvent.setup();
  renderWithProviders(<NodeView node={widget("update-settings")} path="t/0" />, env);
  await user.click(await screen.findByRole("button", { name: "Check now" }));
  return { stop, user };
}

/** The first-run screen without the desktop app's steps: only the import. */
async function expectOnlyImportOnFirstRun(env: Env): Promise<void> {
  renderWithProviders(<FirstRun close={vi.fn()} />, env);
  expect(await screen.findByRole("button", { name: "Import…" })).toBeVisible();
  expect(screen.queryByRole("button", { name: "Choose in Default apps" })).toBeNull();
  expect(screen.queryByRole("checkbox", { name: /Start Nail with Windows/ })).toBeNull();
}

describe("update-settings widget", () => {
  it("keeps a newer status from the events over an older answer", async () => {
    // Regression (WP115 desktop smoke): a fast check is ready before the
    // CheckForUpdates answer ("checking") arrives; the answer must not
    // overwrite it.
    const env = createEnv();
    const stop = listen(env);
    const user = userEvent.setup();
    env.transport.data.features.system.autoProgress = false;
    const send = env.transport.send.bind(env.transport);
    env.transport.send = async (request) => {
      const answer = await send(request);
      if (request.type === "CheckForUpdates") {
        setUpdateState(env.transport, { state: "ready-to-install", update: release });
      }
      return answer;
    };
    renderWithProviders(<NodeView node={widget("update-settings")} path="t/0" />, env);
    await user.click(await screen.findByRole("button", { name: "Check now" }));
    expect(await screen.findByRole("button", { name: "Restart to install" })).toBeVisible();
    await waitFor(() => {
      expect(sent(env, "GetUpdateStatus").length).toBeGreaterThan(1);
    });
    expect(screen.getByRole("button", { name: "Restart to install" })).toBeVisible();
    expect(screen.queryByText("Checking for updates…")).toBeNull();
    stop();
  });

  it("checks, downloads with progress and restarts to install", async () => {
    const env = createEnv();
    const stop = listen(env);
    const user = userEvent.setup();
    renderWithProviders(<NodeView node={widget("update-settings")} path="t/0" />, env);
    expect(await screen.findByText("Nail 1.0.0 · Installed with Nail-setup.exe")).toBeVisible();
    expect(screen.getByText("Nail checks for updates automatically.")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Check now" }));
    expect(sent(env, "CheckForUpdates")).toHaveLength(1);
    // auto download: the release is found, downloaded in steps, then ready.
    expect(await screen.findByRole("progressbar", { name: "Download progress" })).toBeVisible();
    expect(await screen.findByRole("button", { name: "Restart to install" })).toBeVisible();
    expect(screen.getByText("Version 1.1.0 is ready. Restart Nail to install it.")).toBeVisible();
    const notes = screen.getByRole("region", { name: "What’s new in 1.1.0" });
    expect(within(notes).getByText("Faster search in large folders")).toBeVisible();
    expect(screen.getByText(/Last checked:/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Restart to install" }));
    expect(env.transport.data.features.system.calls).toContain("install");
    expect(
      await screen.findByText("Installing version 1.1.0. Nail restarts in a moment."),
    ).toBeVisible();
    stop();
  });

  it("offers Download when updates are not downloaded automatically", async () => {
    const env = createEnv();
    env.transport.data.features.system.updateSettings.auto_download = false;
    const { stop, user } = await checkForUpdates(env);
    await user.click(await screen.findByRole("button", { name: "Download" }));
    expect(env.transport.data.features.system.calls).toEqual(["check", "download"]);
    expect(await screen.findByRole("button", { name: "Restart to install" })).toBeVisible();
    stop();
  });

  it("shows release notes as text only", async () => {
    const env = createEnv();
    setUpdateState(env.transport, { state: "available", update: release });
    const { container } = renderWithProviders(
      <NodeView node={widget("update-settings")} path="t/0" />,
      env,
    );
    expect(await screen.findByText("Version 1.1.0 is available (48 MB).")).toBeVisible();
    expect(screen.getByText("<script>alert(1)</script>")).toBeVisible();
    expect(container.querySelector("script")).toBeNull();
  });

  it("saves the automatic options with the page's Save; there is no channel to choose", async () => {
    const env = createEnv();
    const user = userEvent.setup();
    renderSettings(env, "update-settings");
    await user.click(await screen.findByRole("checkbox", { name: /Check for updates/ }));
    await user.click(screen.getByRole("checkbox", { name: /Download updates/ }));
    // R6: nothing is written before Save; one write for both.
    expect(sent(env, "SetUpdateSettings")).toEqual([]);
    await saveSettingsDone(user);
    expect(env.transport.data.features.system.updateSettings.auto_check).toBe(false);
    expect(env.transport.data.features.system.updateSettings.auto_download).toBe(false);
    expect(sent(env, "SetUpdateSettings")).toHaveLength(1);
    expect(sent(env, "SetUpdateSettings").at(-1)).toEqual({
      type: "SetUpdateSettings",
      settings: { auto_check: false, auto_download: false },
    });
    expect(screen.queryByRole("combobox")).toBeNull();
  });

  it("explains why updates are off and offers no update buttons (MSI policy)", async () => {
    const env = createEnv();
    Object.assign(env.transport.data.features.system.installation, {
      kind: "msi",
      scope: "per-machine",
      updates_disabled: "msi-managed",
    });
    renderWithProviders(<NodeView node={widget("update-settings")} path="t/0" />, env);
    expect(await screen.findByText("Your organization installs updates for Nail.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Check now" })).toBeNull();
    expect(screen.getByRole("checkbox", { name: /Check for updates/ })).toBeDisabled();
  });

  it("reports a failed check and offers to try again", async () => {
    const env = createEnv();
    env.transport.data.features.system.failNext = "signature";
    const { stop, user } = await checkForUpdates(env);
    expect(
      await screen.findByText("The update’s signature is not valid. Nothing was installed."),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(sent(env, "CheckForUpdates")).toHaveLength(2);
    stop();
  });

  it("shows the core's reason when a request is refused", async () => {
    const env = createEnv();
    env.transport.data.features.system.autoProgress = false;
    const user = userEvent.setup();
    renderWithProviders(<NodeView node={widget("update-settings")} path="t/0" />, env);
    const check = await screen.findByRole("button", { name: "Check now" });
    // The policy changed after the view loaded.
    env.transport.data.features.system.installation.updates_disabled = "policy";
    await user.click(check);
    expect(
      await screen.findByText("Updates are turned off by your organization’s policy."),
    ).toBeVisible();
  });
});

describe("About Nail", () => {
  const facts = () => must(document.querySelector('[data-part="about-nail.facts"]'));
  const fact = (key: string) =>
    must(document.querySelector(`[data-part="about-nail.fact"][data-fact="${key}"]`));
  const value = (key: string) =>
    fact(key).querySelector('[data-part="about-nail.fact.value"]')?.textContent;

  it("names the build, the system and the installation, and the update state", async () => {
    const env = createEnv();
    renderWithProviders(<AboutNail />, env);
    expect(await screen.findByText("Version 1.0.0 (Development build)")).toBeVisible();
    expect(facts()).toHaveAccessibleName("About this copy of Nail");
    expect(value("version")).toBe("1.0.0");
    // The build: the commit's first 12 characters and its date.
    expect(value("build")).toMatch(/^0123456789ab · /);
    expect(fact("build").querySelector("dd")).toHaveAttribute("data-kind", "code");
    expect(value("channel")).toBe("Development build");
    expect(value("host")).toBe("Desktop app");
    expect(value("os")).toBe(MOCK_OS);
    expect(value("scope")).toBe("For you only");
    expect(value("architecture")).toBe("x64");
    expect(value("webview")).toBe("131.0.2903.70");
    // R11 (ADR 0269): "Send to" says what Settings → Default apps says.
    expect(value("mapi")).toBe("Another app is the default");
    expect(value("data-folder")).toContain("Nail");
    expect(value("component:Nail Client API")).toBe("1");
    expect(value("licence")).toBe(NAIL_LICENCE);
    expect(document.querySelector('[data-state="desktop-only"]')).toBeNull();
    expect(await screen.findByRole("button", { name: "Check now" })).toBeVisible();
    // No options in "About": they live in the settings.
    expect(screen.queryByRole("checkbox", { name: /Check for updates/ })).toBeNull();
  });

  it("shows the server's facts in web mode and marks the desktop-only ones", async () => {
    const env = createEnv();
    env.transport.data.features.system.desktop = false;
    renderWithProviders(<AboutNail />, env);
    expect(await screen.findByText("Version 1.0.0 (Development build)")).toBeVisible();
    expect(value("host")).toBe("Web");
    expect(value("os")).toBe(MOCK_OS);
    for (const key of ["installer", "scope", "architecture", "webview", "install-folder"]) {
      expect(fact(key)).toHaveAttribute("data-state", "desktop-only");
      expect(value(key)).toBe("Desktop app only");
    }
    // R11 (ADR 0269): no "Send to" row without the desktop's facts, no Open buttons.
    expect(document.querySelector('[data-fact="mapi"]')).toBeNull();
    expect(screen.queryByRole("button", { name: /^Open / })).toBeNull();
    // No updater in web mode, but the links and Copy details are there.
    expect(screen.queryByRole("button", { name: "Check now" })).toBeNull();
    expect(screen.getByRole("link", { name: "What’s new" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Copy details" })).toBeVisible();
  });

  it("links to the release, the source and the licences, opened through the core", async () => {
    const env = createEnv();
    const user = userEvent.setup({ delay: null });
    renderWithProviders(<AboutNail />, env);
    const links = await screen.findByRole("list", { name: "Links" });
    const href = (name: string) => within(links).getByRole("link", { name }).getAttribute("href");
    expect(href("What’s new")).toBe(`${NAIL_SOURCE_URL}/releases/tag/v1.0.0`);
    expect(href("Source code")).toBe(NAIL_SOURCE_URL);
    expect(href(`Licence (${NAIL_LICENCE})`)).toBe(
      `${NAIL_SOURCE_URL}/blob/${MOCK_BUILD_COMMIT}/LICENSE`,
    );
    // R11: the build lists its packages, so the licences open in Nail.
    expect(
      await within(links).findByRole("button", { name: "Third-party licences" }),
    ).toBeVisible();
    expect(within(links).queryByRole("link", { name: "Third-party licences" })).toBeNull();
    const open = vi.spyOn(window, "open").mockReturnValue(null);
    await user.click(within(links).getByRole("link", { name: "Source code" }));
    await waitFor(() => {
      expect(sent(env, "OpenLink")).toContainEqual({ type: "OpenLink", url: NAIL_SOURCE_URL });
    });
    open.mockRestore();
  });

  it("opens the install and data folders in the desktop app (R11)", async () => {
    const env = createEnv();
    const user = userEvent.setup({ delay: null });
    renderWithProviders(<AboutNail />, env);
    await user.click(await screen.findByRole("button", { name: "Open Install folder" }));
    await user.click(screen.getByRole("button", { name: "Open Data folder" }));
    await waitFor(() => {
      expect(env.transport.data.features.system.calls).toEqual([
        "open-folder:install",
        "open-folder:data",
      ]);
    });
    expect(document.querySelector('[data-part="about-nail.problem"]')).toBeNull();
    // A folder that is gone: the core's reason, below the facts.
    env.transport.data.features.system.installation.install_dir = null;
    await user.click(screen.getByRole("button", { name: "Open Install folder" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "This folder is not known or no longer exists.",
    );
  });

  it("lists the third-party licences in a window and finds them (R11)", async () => {
    const env = createEnv();
    const user = userEvent.setup({ delay: null });
    renderWithProviders(<AboutNail />, env);
    await user.click(await screen.findByRole("button", { name: "Third-party licences" }));
    expect(env.store.getState().windows).toContain(LICENCES_DIALOG);
    const close = vi.fn();
    const { container } = renderWithProviders(
      <LicencesDialog name={LICENCES_DIALOG} close={close} />,
      env,
    );
    const table = await screen.findByRole("table", { name: "Third-party licences" });
    expect(await violations(container)).toEqual([]);
    const names = () =>
      within(table)
        .getAllByRole("rowheader")
        .map((cell) => cell.querySelector("a")?.textContent);
    expect(names()).toEqual(["serde", "tokio", "react"]);
    expect(within(table).getAllByText("Rust crate")).toHaveLength(2);
    expect(within(table).getByText("npm package")).toBeVisible();
    await user.type(screen.getByRole("searchbox", { name: "Search packages" }), "apache");
    expect(names()).toEqual(["serde"]);
    await user.clear(screen.getByRole("searchbox", { name: "Search packages" }));
    await user.type(screen.getByRole("searchbox", { name: "Search packages" }), "gpl");
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.getByText("No package matches.")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Close" }));
    expect(close).toHaveBeenCalled();
  });

  it("links the release page when the build lists no packages (R11)", async () => {
    const env = createEnv();
    env.transport.data.features.system.thirdPartyLicences = null;
    renderWithProviders(<AboutNail />, env);
    const links = await screen.findByRole("list", { name: "Links" });
    const link = await within(links).findByRole("link", { name: "Third-party licences" });
    // A development build too: its version's release page.
    expect(link).toHaveAttribute("href", `${NAIL_SOURCE_URL}/releases/tag/v1.0.0`);
    renderWithProviders(<LicencesDialog name={LICENCES_DIALOG} close={vi.fn()} />, env);
    expect(await screen.findByText(/This build does not list its packages/)).toBeVisible();
  });

  it("copies the details as plain text and says so", async () => {
    const env = createEnv();
    const user = userEvent.setup({ delay: null });
    renderWithProviders(<AboutNail />, env);
    await user.click(await screen.findByRole("button", { name: "Copy details" }));
    await waitFor(() => {
      expect(document.querySelector('[data-part="about-nail.copy-status"]')).toHaveTextContent(
        "Copied",
      );
    });
    const text = await navigator.clipboard.readText();
    expect(text.split("\n")[0]).toBe("Nail Version 1.0.0 (Development build)");
    expect(text).toContain(`Build: 0123456789ab · `);
    expect(text).toContain(`Operating system: ${MOCK_OS}`);
    expect(text).toContain(`Licence: ${NAIL_LICENCE}`);
    expect(text).toContain(`Source code: ${NAIL_SOURCE_URL}`);
  });

  it("is a window with Copy details and Close by the dialog roles", async () => {
    const env = createEnv();
    const close = vi.fn();
    const user = userEvent.setup({ delay: null });
    renderWithProviders(<AboutNailDialog name={ABOUT_DIALOG} close={close} />, env);
    expect(await screen.findByText("Version 1.0.0 (Development build)")).toBeVisible();
    const footer = must(document.querySelector('[data-part="dialog.footer"]'));
    const roles = [...footer.querySelectorAll("button")].map((b) => b.dataset.role);
    expect(roles).toEqual(["secondary", "cancel"]);
    await user.click(within(footer as HTMLElement).getByRole("button", { name: "Close" }));
    expect(close).toHaveBeenCalled();
  });

  it("is the settings page's About section (widget about-nail)", async () => {
    const env = createEnv();
    renderWithProviders(<NodeView node={widget(ABOUT_WIDGET)} path="0" />, env);
    const page = await screen.findByRole("region", { name: "About Nail" });
    expect(await within(page).findByText("Version 1.0.0 (Development build)")).toBeVisible();
    expect(within(page).getByRole("button", { name: "Copy details" })).toBeVisible();
  });

  it("opens with the action; check-updates opens it when refused", async () => {
    const env = createEnv();
    const ctx = actionContext(env);
    await appRegistry.actions["system.about"]?.run(ctx, []);
    expect(env.store.getState().windows).toContain(ABOUT_DIALOG);
    env.store.getState().closeWindow(ABOUT_DIALOG);
    env.transport.data.features.system.autoProgress = false;
    await appRegistry.actions["system.check-updates"]?.run(ctx, []);
    expect(env.store.getState().windows).not.toContain(ABOUT_DIALOG);
    expect(env.transport.data.features.system.updateState.state).toBe("checking");
    await appRegistry.actions["system.check-updates"]?.run(ctx, []);
    expect(env.store.getState().windows).toContain(ABOUT_DIALOG);
    await appRegistry.actions["system.default-apps"]?.run(ctx, []);
    expect(env.transport.data.features.system.calls).toContain("open-settings");
    await appRegistry.actions["system.first-run"]?.run(ctx, []);
    expect(env.store.getState().windows).toContain(FIRST_RUN_DIALOG);
    await expectOnlyImportOnFirstRun(env);
  });

  it("opens What's new in the browser and offers updates only in the desktop app", async () => {
    const open = vi.spyOn(window, "open").mockReturnValue(null);
    const env = createEnv();
    const ctx = actionContext(env);
    const check = must(appRegistry.actions["system.check-updates"]);
    // Before the facts are known nothing is hidden.
    expect(check.enabled?.(ctx, [])).toBe(true);
    await appRegistry.actions["system.whats-new"]?.run(ctx, []);
    expect(sent(env, "OpenLink")).toContainEqual({
      type: "OpenLink",
      url: `${NAIL_SOURCE_URL}/releases/tag/v1.0.0`,
    });
    expect(check.enabled?.(ctx, [])).toBe(true);
    const web = createEnv();
    web.transport.data.features.system.desktop = false;
    const webCtx = actionContext(web);
    await appRegistry.actions["system.whats-new"]?.run(webCtx, []);
    expect(check.enabled?.(webCtx, [])).toBe(false);
    open.mockRestore();
  });
});

describe("desktop-settings widget", () => {
  it("explains a start with Windows the administrator manages", async () => {
    const env = createEnv();
    env.transport.data.features.system.startWithWindowsManaged = true;
    renderWithProviders(<NodeView node={widget("desktop-settings")} path="t/0" />, env);
    const start = await screen.findByRole("checkbox", { name: "Start Nail with Windows" });
    expect(start).toBeChecked();
    expect(start).toBeDisabled();
    expect(start).toHaveAccessibleDescription(
      "Your administrator set Nail to start with Windows for everyone on this computer. Only an administrator can turn this off.",
    );
    // "Start hidden" still applies to the machine's start.
    expect(screen.getByRole("checkbox", { name: /without a window/ })).toBeEnabled();
  });

  it("explains it on the first-run screen too", async () => {
    const env = createEnv();
    env.transport.data.features.system.startWithWindowsManaged = true;
    renderWithProviders(<FirstRun close={vi.fn()} />, env);
    const start = await screen.findByRole("checkbox", { name: /Start Nail with Windows/ });
    expect(start).toBeChecked();
    expect(start).toBeDisabled();
    expect(screen.getByText(/Only an administrator can turn this off/)).toBeVisible();
  });

  it("saves tray and startup settings and shows the dev endpoint", async () => {
    const env = createEnv();
    const user = userEvent.setup();
    renderSettings(env, "desktop-settings");
    const tray = await screen.findByRole("checkbox", { name: /notification area$/ });
    expect(tray).toBeChecked();
    const hidden = await screen.findByRole("checkbox", { name: /without a window/ });
    expect(hidden).toBeDisabled();
    await user.click(screen.getByRole("checkbox", { name: "Start Nail with Windows" }));
    // The draft follows at once; the core only on Save.
    expect(hidden).toBeEnabled();
    await user.click(tray);
    await user.click(screen.getByRole("checkbox", { name: /nail plugin dev/ }));
    expect(sent(env, "SetDesktopSettings")).toEqual([]);
    await saveSettingsDone(user);
    expect(env.transport.data.features.system.desktopSettings.start_with_windows).toBe(true);
    expect(env.transport.data.features.system.desktopSettings.close_to_tray).toBe(false);
    expect(await screen.findByText("Listening on http://127.0.0.1:47811/")).toBeVisible();
    expect(sent(env, "SetDesktopSettings")).toHaveLength(1);
  });

  it("discards unsaved desktop settings", async () => {
    const env = createEnv();
    const user = userEvent.setup();
    renderSettings(env, "desktop-settings");
    const tray = await screen.findByRole("checkbox", { name: /notification area$/ });
    await user.click(tray);
    expect(tray).not.toBeChecked();
    await discardSettings(user);
    expect(tray).toBeChecked();
    expect(saveBar()).toBeNull();
    expect(sent(env, "SetDesktopSettings")).toEqual([]);
  });

  it("hides the developer switch with show-dev-endpoint=#false", async () => {
    const env = createEnv();
    renderWithProviders(
      <NodeView
        node={widget("desktop-settings", { options: { "show-dev-endpoint": false } })}
        path="t/0"
      />,
      env,
    );
    await screen.findByRole("checkbox", { name: "Start Nail with Windows" });
    expect(screen.queryByRole("checkbox", { name: /nail plugin dev/ })).toBeNull();
  });
});

describe("default-apps widget", () => {
  it("lists the state, opens Settings → Default apps and follows changes", async () => {
    const env = createEnv();
    const stop = listen(env);
    const user = userEvent.setup();
    renderWithProviders(<NodeView node={widget("default-apps")} path="t/0" />, env);
    const list = await screen.findByRole("list", { name: "Links and files" });
    const mailto = within(list).getByText("E-mail links (mailto:)").closest("li");
    expect(mailto).toHaveTextContent("Another app is the default");
    expect(within(list).getByText(/Send to → Mail recipient/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Choose in Default apps" }));
    expect(env.transport.data.features.system.calls).toEqual(["open-settings"]);
    expect(screen.getByText("Choose Nail in Windows Settings, then come back here.")).toBeVisible();
    act(() => {
      setDefaultApps(env.transport, (status) => {
        const entry = status.associations.find((a) => a.target === "mailto");
        if (entry) entry.state = "default";
      });
    });
    await waitFor(() => expect(mailto).toHaveTextContent("Nail is the default"));
    stop();
  });

  it("says when Nail or the Send to component is not registered", async () => {
    const env = createEnv();
    env.transport.data.features.system.defaultApps.mapi.registered = false;
    env.transport.data.features.system.defaultApps.registered = false;
    renderWithProviders(<NodeView node={widget("default-apps")} path="t/0" />, env);
    expect(await screen.findByText(/Nail is not listed in Windows Settings/)).toBeVisible();
    expect(await screen.findByText(/component for “Send to/)).toBeVisible();
  });
});

describe("desktop-only cards outside the desktop app", () => {
  it.each(["update-settings", "desktop-settings", "default-apps"])(
    "%s says where the setting lives instead of an error",
    async (kind) => {
      const env = createEnv();
      env.transport.data.features.system.desktop = false;
      renderWithProviders(<NodeView node={widget(kind)} path="t/0" />, env);
      expect(
        await screen.findByText("This setting is available in the Nail desktop app."),
      ).toBeVisible();
      expect(screen.queryByRole("alert")).toBeNull();
    },
  );
});

describe.each(["macos", "linux"] as const)("the desktop app on %s (ADR 0202)", (os) => {
  it("keeps the tray but offers no start with the system", async () => {
    const env = createEnv();
    onPlatform(env, os);
    renderWithProviders(<NodeView node={widget("desktop-settings")} path="t/0" />, env);
    expect(await screen.findByRole("checkbox", { name: /notification area$/ })).toBeVisible();
    await waitFor(() => {
      expect(screen.queryByRole("checkbox", { name: "Start Nail with Windows" })).toBeNull();
    });
    expect(screen.queryByRole("checkbox", { name: /without a window/ })).toBeNull();
  });

  it("offers only the import on the first-run screen", async () => {
    const env = createEnv();
    onPlatform(env, os);
    await expectOnlyImportOnFirstRun(env);
  });

  it("leaves Simple MAPI out of About and default apps out of the actions", async () => {
    const env = createEnv();
    onPlatform(env, os);
    renderWithProviders(<AboutNail />, env);
    expect(await screen.findByText("Version 1.0.0 (Development build)")).toBeVisible();
    await waitFor(() => {
      expect(env.queryClient.getQueryData(queryKeys.config)).toBeDefined();
    });
    expect(document.querySelector('[data-fact="mapi"]')).toBeNull();
    const action = must(appRegistry.actions[DEFAULT_APPS_ACTION]);
    expect(action.enabled?.(actionContext(env), [])).toBe(false);
  });
});

describe("first-run screen", () => {
  it("is offered once in the desktop app until completed", async () => {
    const env = createEnv();
    env.transport.data.features.system.firstRun.completed = false;
    renderWithProviders(<FirstRunGate />, env);
    await waitFor(() => {
      expect(env.store.getState().windows).toContain(FIRST_RUN_DIALOG);
    });
  });

  it("is not offered when completed, without a desktop host or in a remote session", async () => {
    for (const setup of ["completed", "serve", "remote"] as const) {
      const env = createEnv();
      const system = env.transport.data.features.system;
      system.firstRun.completed = setup === "completed";
      if (setup === "serve") system.desktop = false;
      if (setup === "remote") {
        remoteStore.getState().setSession({ id: "rsess-1" } as never);
      }
      const { unmount } = renderWithProviders(<FirstRunGate />, env);
      await waitFor(() => {
        expect(env.queryClient.isFetching()).toBe(0);
      });
      await act(async () => {
        await new Promise((resolve) => setTimeout(resolve, 20));
      });
      expect(env.store.getState().windows).not.toContain(FIRST_RUN_DIALOG);
      unmount();
      remoteStore.getState().clear();
    }
  });

  it("offers default apps, start with Windows and the import offer", async () => {
    const env = createEnv();
    env.transport.data.features.system.firstRun.completed = false;
    env.store.getState().openWindow(FIRST_RUN_DIALOG);
    const close = vi.fn(() => {
      env.store.getState().closeWindow(FIRST_RUN_DIALOG);
    });
    const user = userEvent.setup();
    renderWithProviders(<FirstRun close={close} />, env);
    expect(await screen.findByText("E-mail links now: Another app is the default")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Choose in Default apps" }));
    expect(env.transport.data.features.system.calls).toEqual(["open-settings"]);
    await user.click(screen.getByRole("checkbox", { name: /Start Nail with Windows/ }));
    await waitFor(() => {
      expect(env.transport.data.features.system.desktopSettings).toMatchObject({
        start_with_windows: true,
        start_hidden: true,
      });
    });
    expect(screen.getByRole("button", { name: "Import…" })).toBeVisible();
    expect(
      screen.queryByText("The import assistant comes with a later version of Nail."),
    ).toBeNull();
    await user.click(screen.getByRole("button", { name: "Get started" }));
    await waitFor(() => {
      expect(close).toHaveBeenCalled();
    });
    expect(env.transport.data.features.system.firstRun.completed).toBe(true);
    expect(env.store.getState().windows).not.toContain(FIRST_RUN_DIALOG);
  });

  it("starts the import assistant once it exists (M4c)", async () => {
    const env = createEnv();
    const run = vi.fn();
    const close = vi.fn();
    const user = userEvent.setup();
    renderWithProviders(
      <ActionsProvider
        layout={env.transport.data.layout}
        handlers={{ ...appRegistry.actions, [IMPORT_WIZARD_ACTION]: { run } }}
      >
        <FirstRun close={close} />
      </ActionsProvider>,
      env,
    );
    await user.click(await screen.findByRole("button", { name: "Import…" }));
    await waitFor(() => {
      expect(run).toHaveBeenCalled();
    });
    expect(close).toHaveBeenCalled();
    expect(sent(env, "CompleteFirstRun")).toHaveLength(1);
  });

  it("× skips: closing completes it too; outside the desktop only the import step shows", async () => {
    const env = createEnv();
    env.transport.data.features.system.desktop = false;
    env.transport.data.features.system.firstRun.completed = false;
    const view = renderWithProviders(<FirstRun close={vi.fn()} />, env);
    await waitFor(() => {
      expect(env.queryClient.isFetching()).toBe(0);
    });
    expect(screen.queryByRole("button", { name: "Choose in Default apps" })).toBeNull();
    expect(screen.getByText("Bring your mail along")).toBeVisible();
    // One button (R6): Get started; no Skip.
    const footer = must(document.querySelector<HTMLElement>('[data-part="dialog.footer"]'));
    expect(
      within(footer)
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual(["Get started"]);
    // The window closes (×, Esc): the first run counts as done.
    view.unmount();
    await waitFor(() => {
      expect(env.transport.data.features.system.firstRun.completed).toBe(true);
    });
    expect(sent(env, "CompleteFirstRun")).toHaveLength(1);
  });

  it("does not complete it again when the window only re-mounts", async () => {
    const env = createEnv();
    env.store.getState().openWindow(FIRST_RUN_DIALOG);
    const view = renderWithProviders(<FirstRun close={vi.fn()} />, env);
    view.unmount();
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 5));
    });
    expect(sent(env, "CompleteFirstRun")).toHaveLength(0);
  });
});

describe("mail from other programs (Simple MAPI)", () => {
  function Opener({ draftId, program }: { draftId: string; program: string | null }) {
    const ctx = useComposeContext();
    return (
      <button
        type="button"
        onClick={() =>
          void openProgramDraft(ctx, { type: "ComposeDraft", draft_id: draftId, program })
        }
      >
        open
      </button>
    );
  }

  it("opens the prepared draft with recipients and files and names the program", async () => {
    const env = createEnv();
    const result = simulateMapiSendMail(env.transport, {
      subject: "Quarterly report",
      body: "See attached.",
      recipients: [{ class: "to", name: "Ada", address: "SMTP:ada@example.org" }],
      attachments: [
        { path: "C:\\Temp\\Q3.xlsx", file_name: "Q3.xlsx", mime: "application/x", data: "AAEC" },
      ],
      ui: "none",
      program: "EXCEL.EXE",
    });
    expect(result).toBe("success");
    const launch = env.transport.data.launches.pop();
    if (launch?.type !== "ComposeDraft") throw new Error("no launch");
    const user = userEvent.setup();
    renderWithProviders(
      <>
        <Opener draftId={launch.draft_id} program={launch.program} />
        <ProgramDraftNotice />
      </>,
      env,
    );
    await user.click(screen.getByRole("button", { name: "open" }));
    await waitFor(() => {
      expect(env.store.getState().composer?.subject).toBe("Quarterly report");
    });
    const composer = env.store.getState().composer;
    expect(composer?.to).toContain("ada@example.org");
    expect(composer?.text.startsWith("See attached.")).toBe(true);
    expect(
      richStoreFor(env.store, activeComposer(env.store.getState().windows))
        .getState()
        .attachments.map((a) => a.filename),
    ).toEqual(["Q3.xlsx"]);
    expect(env.store.getState().windows.some((w) => w.startsWith("composer:"))).toBe(true);
    const notice = await screen.findByRole("note", { name: "Message from another program" });
    expect(notice).toHaveTextContent("EXCEL.EXE prepared this message. Check it, then press Send.");
    expect(sent(env, "SendDraft")).toHaveLength(0);
    await user.click(within(notice).getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByRole("note")).toBeNull();
  });

  it("has a text for an unknown program and nothing for other drafts", () => {
    expect(programDraftMessage(null)).toEqual({ id: "system-program-draft-unknown" });
    expect(programDraftMessage(" WINWORD.EXE ")).toEqual({
      id: "mapi-draft-from-program",
      args: { program: "WINWORD.EXE" },
    });
    const env = createEnv();
    const { container } = renderWithProviders(<ProgramDraftNotice draftId="draft-x" />, env);
    expect(container).toBeEmptyDOMElement();
  });
});
