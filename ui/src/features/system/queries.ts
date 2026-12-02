/**
 * Server data of the desktop settings (TanStack Query through
 * `NailClient`). Everything lives under `["system"]`; the core's events
 * keep it fresh (`handleSystemEvent` in `index.ts`).
 */
import { useQuery, type QueryClient } from "@tanstack/react-query";
import type { AboutFacts, AboutHost } from "../../api/generated";
import type { NailClient } from "../../api/client";
import { retryUnlessUnsupported } from "./QueryProblem";
import { useClient } from "../../state/queries";

/** Query keys of this feature. */
export const systemKeys = {
  all: ["system"] as const,
  installation: ["system", "installation"] as const,
  about: ["system", "about"] as const,
  licences: ["system", "licences"] as const,
  updates: ["system", "updates"] as const,
  desktop: ["system", "desktop"] as const,
  defaultApps: ["system", "default-apps"] as const,
  firstRun: ["system", "first-run"] as const,
};

/** Installation facts (desktop only; `unsupported` elsewhere). */
export function useInstallation(enabled = true) {
  const client = useClient();
  return useQuery({
    queryKey: systemKeys.installation,
    enabled,
    staleTime: Number.POSITIVE_INFINITY,
    // `unsupported` outside the desktop app is final.
    retry: false,
    queryFn: async () => (await client.request({ type: "GetInstallation" }, "Installation")).info,
  });
}

/** The About facts' query (R9; desktop app and web mode alike): the build and the machine do not change while Nail runs. */
function aboutQuery(client: NailClient) {
  return {
    queryKey: systemKeys.about,
    staleTime: "static" as const,
    queryFn: async (): Promise<AboutFacts> =>
      (await client.request({ type: "GetAbout" }, "About")).facts,
  };
}

/** What "About Nail" shows: the build, the system, the desktop facts. */
export function useAbout() {
  return useQuery(aboutQuery(useClient()));
}

/**
 * The build's third-party packages and their licences (R11, ADR 0269;
 * every mode): `null` when the build carries no list. Fixed for a build.
 */
export function useThirdPartyLicences() {
  const client = useClient();
  return useQuery({
    queryKey: systemKeys.licences,
    staleTime: "static" as const,
    queryFn: async () =>
      (await client.request({ type: "GetThirdPartyLicences" }, "ThirdPartyLicences")).licences,
  });
}

/** The About facts, loading them once (for actions, outside React). */
export function loadAbout(queryClient: QueryClient, client: NailClient): Promise<AboutFacts> {
  return queryClient.query(aboutQuery(client));
}

/** What serves the UI, once the About facts are loaded (`undefined` before). */
export function loadedAboutHost(queryClient: QueryClient): AboutHost | undefined {
  return queryClient.getQueryData<AboutFacts>(systemKeys.about)?.host;
}

/** Update settings and state (`UpdateStatusChanged` replaces it). */
export function useUpdateStatus() {
  const client = useClient();
  return useQuery({
    retry: retryUnlessUnsupported,
    queryKey: systemKeys.updates,
    queryFn: async () => (await client.request({ type: "GetUpdateStatus" }, "UpdateStatus")).status,
  });
}

/** Tray / startup settings and the dev endpoint's URL. */
export function useDesktopSettings() {
  const client = useClient();
  return useQuery({
    retry: retryUnlessUnsupported,
    queryKey: systemKeys.desktop,
    queryFn: async () => {
      const answer = await client.request({ type: "GetDesktopSettings" }, "DesktopSettings");
      return {
        settings: answer.settings,
        devEndpointUrl: answer.dev_endpoint_url,
        startWithWindowsManaged: answer.start_with_windows_managed,
      };
    },
  });
}

/**
 * Default-app state. Windows does not announce changes made in Settings,
 * so it is read again whenever the window gets the focus back.
 */
export function useDefaultApps() {
  const client = useClient();
  return useQuery({
    retry: retryUnlessUnsupported,
    queryKey: systemKeys.defaultApps,
    refetchOnWindowFocus: "always",
    queryFn: async () => {
      const answer = await client.request({ type: "GetDefaultApps" }, "DefaultApps");
      return { status: answer.status, settingsUri: answer.settings_uri };
    },
  });
}

/** Whether the first-run screen was completed (served in every mode). */
export function useFirstRun(enabled = true) {
  const client = useClient();
  return useQuery({
    queryKey: systemKeys.firstRun,
    enabled,
    queryFn: async () => (await client.request({ type: "GetFirstRun" }, "FirstRun")).state,
  });
}
