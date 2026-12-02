/**
 * "About Nail" (R9, ADR 0259; UX review 2026-12-01): a compact window —
 * the app mark, "Nail" and "Version X (channel)"; the facts as a
 * description list (`./about.ts`: version, build commit and date, channel,
 * where Nail runs, the system, the desktop shell's facts, the data folder,
 * components, licence); in the desktop app the updater's line (Check now,
 * release notes, download, restart to install); the links (What's new,
 * source, licence, third-party licences); and the footer by the ADR 0239
 * roles: Copy details (plain text, "Copied" in a live region) and Close.
 *
 * R11 (ADR 0269): in the desktop app the install and data folders' rows
 * have Open (`OpenKnownFolder`: the core opens only Nail's own folders;
 * a refusal shows below the facts). "Third-party licences" opens the
 * licences window when the build lists its packages
 * (`GetThirdPartyLicences`), else it links the release page.
 *
 * Web mode (`nail serve`, remote UI) shows the same window with the facts
 * the server knows; the desktop-only rows are marked as such.
 *
 * The same content is the settings page's About section (widget
 * `about-nail`, `AboutNailWidget`), where Copy details is a plain button.
 * Opened by the action `system.about` (F1, the account menu, the rail's
 * right-click menu, the palette).
 */
import { useState } from "react";
import {
  KNOWN_FOLDER_MESSAGE_IDS,
  type AboutFacts,
  type KnownFolder,
  type LocalizedMessage,
} from "../../api/generated";
import { errorMessageIdOf, errorMessageOf } from "../../api/client";
import { useLabel, useLocale, useT } from "../../i18n/I18nProvider";
import { DATE_TIME, formatDateTime } from "../../i18n/format";
import type { DialogProps } from "../../layout/dialogRegistry";
import type { WidgetProps } from "../../layout/widgetRegistry";
import { usePlatformFeature } from "../../state/platform";
import { useClient } from "../../state/queries";
import { useUiStoreApi } from "../../state/uiStore";
import { DialogFooter } from "../../widgets/dialog";
import {
  aboutDetailsText,
  aboutLinks,
  aboutRows,
  versionLine,
  type AboutLinks,
  type AboutRow,
} from "./about";
import { LICENCES_DIALOG } from "./names";
import { useAbout, useThirdPartyLicences } from "./queries";
import { UpdateSection } from "./UpdateSettings";
import { WebLink } from "./WebLink";

/** The loaded facts with their rows and details text, and "Copy details" with its status. */
function useAboutState() {
  const t = useT();
  const locale = useLocale();
  const mapi = usePlatformFeature("simple-mapi");
  const facts = useAbout().data;
  const [status, setStatus] = useState<string | null>(null);
  const rows =
    facts === undefined
      ? null
      : aboutRows(facts, { t, mapi, formatDate: (iso) => formatDateTime(iso, locale, DATE_TIME) });
  const content = facts === undefined || rows === null ? null : { facts, rows };
  const copy = () => {
    if (content === null) return;
    navigator.clipboard
      .writeText(aboutDetailsText(content.facts, content.rows, t))
      .then(() => {
        setStatus("common-copied");
      })
      .catch((error: unknown) => {
        setStatus(errorMessageIdOf(error));
      });
  };
  return { content, status, copy };
}

/** Open for a known folder (desktop app); `onProblem` gets the core's refusal, `null` on success. */
function OpenFolder({
  folder,
  onProblem,
}: {
  folder: KnownFolder;
  onProblem: (problem: LocalizedMessage | null) => void;
}) {
  const t = useT();
  const client = useClient();
  const open = async () => {
    try {
      await client.request({ type: "OpenKnownFolder", folder }, "Done");
      onProblem(null);
    } catch (error) {
      onProblem(errorMessageOf(error));
    }
  };
  return (
    <button
      type="button"
      data-part="about-nail.fact.open"
      data-folder={folder}
      aria-label={t("system-about-open-folder", { folder: t(KNOWN_FOLDER_MESSAGE_IDS[folder]) })}
      onClick={() => void open()}
    >
      {t("common-open")}
    </button>
  );
}

function Facts({ rows }: { rows: readonly AboutRow[] }) {
  const t = useT();
  const [problem, setProblem] = useState<LocalizedMessage | null>(null);
  return (
    <>
      <dl data-part="about-nail.facts" aria-label={t("system-about-facts")}>
        {rows.map((row) => (
          <div
            key={row.key}
            data-part="about-nail.fact"
            data-fact={row.key}
            data-state={row.desktopOnly === true ? "desktop-only" : undefined}
          >
            <dt data-part="about-nail.fact.label">{row.label}</dt>
            <dd
              data-part="about-nail.fact.value"
              data-kind={row.code === true ? "code" : undefined}
            >
              {row.value}
              {row.folder !== undefined && (
                <OpenFolder folder={row.folder} onProblem={setProblem} />
              )}
            </dd>
          </div>
        ))}
      </dl>
      {problem !== null && (
        <p data-part="about-nail.problem" role="alert">
          {t(problem.id, problem.args)}
        </p>
      )}
    </>
  );
}

/** One web link, opened in the browser through the core. */
function Link({ name, href, label }: { name: string; href: string; label: string }) {
  return (
    <li data-part="about-nail.links.item">
      <WebLink part="about-nail.link" name={name} href={href}>
        {label}
      </WebLink>
    </li>
  );
}

/**
 * "Third-party licences": the licences window when the build lists its
 * packages, else the release page (also when the list cannot be read);
 * nothing while it loads.
 */
function ThirdPartyLink({ href }: { href: string }) {
  const t = useT();
  const store = useUiStoreApi();
  const licences = useThirdPartyLicences();
  if (licences.isPending) return null;
  if (licences.data === null || licences.data === undefined) {
    return <Link name="third-party" href={href} label={t("system-about-third-party")} />;
  }
  return (
    <li data-part="about-nail.links.item">
      <button
        type="button"
        data-part="about-nail.link"
        data-link="third-party"
        data-kind="button"
        aria-haspopup="dialog"
        onClick={() => {
          store.getState().openWindow(LICENCES_DIALOG);
        }}
      >
        {t("system-about-third-party")}
      </button>
    </li>
  );
}

function Links({ links, licence }: { links: AboutLinks; licence: string }) {
  const t = useT();
  return (
    <ul data-part="about-nail.links" aria-label={t("system-about-links")}>
      <Link name="release-notes" href={links.releaseNotes} label={t("system-about-whats-new")} />
      <Link name="source" href={links.source} label={t("system-about-source")} />
      <Link
        name="licence"
        href={links.licence}
        label={t("system-about-licence-link", { licence })}
      />
      <ThirdPartyLink href={links.thirdParty} />
    </ul>
  );
}

/** The loaded facts and their rows. */
interface AboutContentData {
  facts: AboutFacts;
  rows: readonly AboutRow[];
}

/** The window's content without its footer. */
function AboutBody({ facts, rows }: AboutContentData) {
  const t = useT();
  return (
    <>
      <header data-part="about-nail.header">
        <span data-part="about-nail.mark" aria-hidden="true">
          {t("system-about-mark")}
        </span>
        <div data-part="about-nail.heading">
          <h3 data-part="about-nail.title">{t("common-nail")}</h3>
          <p data-part="about-nail.version">{versionLine(facts, t)}</p>
          <p data-part="about-nail.tagline">{t("system-about-tagline")}</p>
        </div>
      </header>
      <Facts rows={rows} />
      {facts.host === "desktop" && (
        <section data-part="about-nail.updates" aria-label={t("system-updates-title")}>
          <h4 data-part="about-nail.section.title">{t("system-updates-title")}</h4>
          <UpdateSection showInstallation={false} showOptions={false} />
        </section>
      )}
      <Links links={aboutLinks(facts)} licence={facts.licence} />
    </>
  );
}

/** What shows while the facts load (nothing) or when they cannot be read. */
function AboutPending() {
  const t = useT();
  const about = useAbout();
  if (!about.isError) return null;
  const problem = errorMessageOf(about.error);
  return (
    <p data-part="about-nail.unavailable" role="alert">
      {t(problem.id, problem.args)}
    </p>
  );
}

/** The live region that says "Copied". */
function CopyStatus({ status }: { status: string | null }) {
  const t = useT();
  return (
    <p data-part="about-nail.copy-status" role="status">
      {status === null ? "" : t(status)}
    </p>
  );
}

/** The facts once loaded, else why they are not (nothing while loading). */
function AboutContent({ content }: { content: AboutContentData | null }) {
  return content === null ? <AboutPending /> : <AboutBody {...content} />;
}

/** The content of "About Nail" with its own Copy details button (the settings page). */
export function AboutNail() {
  const t = useT();
  const { content, status, copy } = useAboutState();
  return (
    <div data-part="about-nail" data-host={content?.facts.host}>
      <AboutContent content={content} />
      {content !== null && (
        <div data-part="about-nail.actions">
          <button type="button" data-part="form.button" data-action="copy" onClick={copy}>
            {t("system-about-copy")}
          </button>
        </div>
      )}
      <CopyStatus status={status} />
    </div>
  );
}

/**
 * Dialog `about-nail` (title `window-about-nail`): the content, then the
 * footer as the window body's last child (it stays at the bottom while the
 * facts scroll).
 */
export function AboutNailDialog({ close }: DialogProps) {
  const t = useT();
  const { content, status, copy } = useAboutState();
  return (
    <>
      <div data-part="about-nail" data-host={content?.facts.host} data-window="dialog">
        <AboutContent content={content} />
        <CopyStatus status={status} />
      </div>
      <DialogFooter
        secondary={{
          label: t("system-about-copy"),
          onClick: copy,
          disabled: content === null,
          action: "copy",
        }}
        cancel={{ label: t("common-close"), onClick: close, action: "close" }}
      />
    </>
  );
}

/** Widget `about-nail`: Settings → General → About. */
export function AboutNailWidget({ node }: WidgetProps) {
  const t = useT();
  const label = useLabel();
  return (
    <section
      data-part="about-nail.page"
      data-node-id={node.id ?? undefined}
      aria-label={node.label ? label(node.label) : t("system-action-about")}
    >
      <AboutNail />
    </section>
  );
}
