/**
 * What "About Nail" shows (R9, ADR 0259), as data: the facts in display
 * order (`aboutRows`), the same facts as plain text for "Copy details"
 * (`aboutDetailsText`) and the links (`aboutLinks`). The dialog, the
 * settings page and the copied text all come from these, so they never
 * disagree.
 *
 * Web mode (`host: "server"`): the desktop shell's facts are unknown there;
 * their rows stay, marked desktop-only, so the window looks the same in
 * both and says what only the desktop app knows. A remote session gets no
 * folders (`data_dir: null`): that row is left out.
 *
 * The "Send to → Mail recipient" row (R11, ADR 0269) appears only with the
 * `simple-mapi` platform feature and the shell's registration facts, and
 * says what Settings → Default apps says (`defaultAppStatusMessageId`).
 *
 * In the desktop app the install and data folders' rows name the folder
 * About can open (`folder`, `OpenKnownFolder`, R11); the build's
 * third-party packages are filtered for the licences window by
 * `matchingPackages`.
 */
import {
  ABOUT_HOST_MESSAGE_IDS,
  BUILD_CHANNEL_MESSAGE_IDS,
  SHORT_COMMIT_LEN,
  type AboutFacts,
  type InstallationInfo,
  type KnownFolder,
  type ThirdPartyPackage,
} from "../../api/generated";
import { defaultAppStatusMessageId, installKindMessageId, installScopeMessageId } from "./model";
import { releasePage, releaseTag } from "../../../../scripts/lib/release-links.mjs";

/** Translates a message id with arguments. */
type Translate = (id: string, args?: Record<string, string | number>) => string;

/** One fact: a label and its value. */
export interface AboutRow {
  /** Stable id (`data-fact`). */
  key: string;
  label: string;
  value: string;
  /** Known only in the desktop app (web mode shows the row marked). */
  desktopOnly?: boolean;
  /** A path or hash: shown in monospace, wraps anywhere. */
  code?: boolean;
  /** The folder its Open button opens (desktop app only, R11). */
  folder?: KnownFolder;
}

/** How the rows are built: texts, dates, what the platform offers. */
export interface AboutRowContext {
  t: Translate;
  /** Formats the build's date (RFC 3339) in the UI locale. */
  formatDate: (iso: string) => string;
  /** Whether the "Send to → Mail recipient" row applies (`simple-mapi`). */
  mapi: boolean;
}

/** The commit and date of the build, or "unknown". */
function buildValue(facts: AboutFacts, ctx: AboutRowContext): string {
  const { commit, date } = facts.build;
  if (commit === null && date === null) return ctx.t("system-about-unknown");
  const short = commit === null ? ctx.t("system-about-unknown") : commit.slice(0, SHORT_COMMIT_LEN);
  if (date === null) return short;
  return ctx.t("system-about-build-value", { commit: short, date: ctx.formatDate(date) });
}

/** The rows of the desktop shell's facts (`null` in web mode: marked desktop-only). */
function desktopRows(info: InstallationInfo | null, ctx: AboutRowContext): AboutRow[] {
  const { t } = ctx;
  const only = t("system-about-desktop-only");
  const row = (key: string, labelId: string, value: string | null, code = false): AboutRow =>
    info === null
      ? { key, label: t(labelId), value: only, desktopOnly: true }
      : { key, label: t(labelId), value: value ?? t("system-about-unknown"), code };
  const rows: (AboutRow | null)[] = [
    row("installer", "system-about-installer", info && t(installKindMessageId(info.kind))),
    info !== null && info.scope === null
      ? null
      : row(
          "scope",
          "system-about-scope",
          info?.scope ? t(installScopeMessageId(info.scope)) : null,
        ),
    row("architecture", "system-about-architecture", info?.architecture ?? null),
    info !== null && info.webview_version === null
      ? null
      : row("webview", "system-about-webview", info?.webview_version ?? null),
    info !== null && info.install_dir === null
      ? null
      : row("install-folder", "system-about-install-folder", info?.install_dir ?? null, true),
    // R11 (ADR 0269): only where Simple MAPI exists and the shell knows
    // the registration (the same check as Settings → Default apps).
    ctx.mapi && info?.mapi
      ? row(
          "mapi",
          "system-about-mapi",
          t(defaultAppStatusMessageId(info.mapi.registered, info.mapi.state)),
        )
      : null,
  ];
  return rows.filter((r): r is AboutRow => r !== null);
}

/** The folder About can open for row `key`: only in the desktop app. */
const OPENABLE: Readonly<Record<string, KnownFolder>> = {
  "install-folder": "install",
  "data-folder": "data",
};

/** Every fact of `facts`, in display order. */
export function aboutRows(facts: AboutFacts, ctx: AboutRowContext): AboutRow[] {
  const rows = factRows(facts, ctx);
  if (facts.host !== "desktop") return rows;
  return rows.map((row) => {
    const folder = OPENABLE[row.key];
    return folder === undefined || row.desktopOnly === true ? row : { ...row, folder };
  });
}

/** The facts' rows without their Open buttons. */
function factRows(facts: AboutFacts, ctx: AboutRowContext): AboutRow[] {
  const { t } = ctx;
  const rows: (AboutRow | null)[] = [
    { key: "version", label: t("system-about-version"), value: facts.build.version },
    {
      key: "build",
      label: t("system-about-build"),
      value: buildValue(facts, ctx),
      code: facts.build.commit !== null,
    },
    {
      key: "channel",
      label: t("system-about-channel"),
      value: t(BUILD_CHANNEL_MESSAGE_IDS[facts.build.channel]),
    },
    { key: "host", label: t("system-about-host"), value: t(ABOUT_HOST_MESSAGE_IDS[facts.host]) },
    {
      key: "os",
      label: t("system-about-os"),
      value: facts.os ?? t("system-about-unknown"),
    },
    ...desktopRows(facts.installation, ctx),
    facts.data_dir === null
      ? null
      : {
          key: "data-folder",
          label: t("system-about-data-folder"),
          value: facts.data_dir,
          code: true,
        },
    ...facts.components.map((c): AboutRow => ({
      key: `component:${c.name}`,
      label: c.name,
      value: c.version,
    })),
    { key: "licence", label: t("system-about-licence"), value: facts.licence },
  ];
  return rows.filter((r): r is AboutRow => r !== null);
}

/** The heading line: "Version 0.8.14 (Release)". */
export function versionLine(facts: AboutFacts, t: Translate): string {
  return t("system-about-version-line", {
    version: facts.build.version,
    channel: t(BUILD_CHANNEL_MESSAGE_IDS[facts.build.channel]),
  });
}

/**
 * "Copy details": the heading, every row as `Label: value` and the source
 * address, one per line (plain text for a bug report).
 */
export function aboutDetailsText(
  facts: AboutFacts,
  rows: readonly AboutRow[],
  t: Translate,
): string {
  return [
    `${t("common-nail")} ${versionLine(facts, t)}`,
    ...rows.map((row) => `${row.label}: ${row.value}`),
    `${t("system-about-source")}: ${facts.source_url}`,
  ].join("\n");
}

/** Where About's links go. */
export interface AboutLinks {
  /** The source code. */
  source: string;
  /** The release of this version (its notes; "What's new"). */
  releaseNotes: string;
  /** The licence text of this version. */
  licence: string;
  /**
   * The third-party licences when the build lists none itself
   * (`GetThirdPartyLicences` answers `null`): the release page with its
   * software bill of materials — for development builds too (R11), whose
   * nearest list is the release of their version.
   */
  thirdParty: string;
}

/**
 * The links of `facts`: the release of the running version and the
 * licence of its source (the build's commit when known, else its tag).
 */
export function aboutLinks(facts: AboutFacts): AboutLinks {
  const source = facts.source_url.replace(/\/+$/, "");
  const tag = releaseTag(facts.build.version);
  const release = releasePage(source, facts.build.version);
  const tree = facts.build.commit ?? tag;
  return {
    source,
    releaseNotes: release,
    licence: `${source}/blob/${tree}/LICENSE`,
    thirdParty: release,
  };
}

/**
 * The packages whose name, version or licence contains every word of
 * `query` (case-insensitive), in the build's order; all for an empty query.
 */
export function matchingPackages(
  packages: readonly ThirdPartyPackage[],
  query: string,
): ThirdPartyPackage[] {
  const words = query
    .toLowerCase()
    .split(/\s+/)
    .filter((w) => w !== "");
  if (words.length === 0) return [...packages];
  return packages.filter((p) => {
    const text = [p.name, p.version, p.licence ?? ""].join(" ").toLowerCase();
    return words.every((word) => text.includes(word));
  });
}
