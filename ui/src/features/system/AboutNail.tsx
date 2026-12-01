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
 * Web mode (`nail serve`, remote UI) shows the same window with the facts
 * the server knows; the desktop-only rows are marked as such.
 *
 * The same content is the settings page's About section (widget
 * `about-nail`, `AboutNailWidget`), where Copy details is a plain button.
 * Opened by the action `system.about` (F1, the account menu, the rail's
 * right-click menu, the palette).
 */
import { useState, type MouseEvent } from "react";
import type { AboutFacts } from "../../api/generated";
import { errorMessageIdOf, errorMessageOf } from "../../api/client";
import { useLabel, useLocale, useT } from "../../i18n/I18nProvider";
import { DATE_TIME, formatDateTime } from "../../i18n/format";
import type { DialogProps } from "../../layout/dialogRegistry";
import type { WidgetProps } from "../../layout/widgetRegistry";
import { useComposeContext } from "../../state/hooks";
import { usePlatformFeature } from "../../state/platform";
import { DialogFooter } from "../../widgets/dialog";
import { openMailLink } from "../../widgets/ReaderLinks";
import {
  aboutDetailsText,
  aboutLinks,
  aboutRows,
  versionLine,
  type AboutLinks,
  type AboutRow,
} from "./about";
import { useAbout } from "./queries";
import { UpdateSection } from "./UpdateSettings";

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

function Facts({ rows }: { rows: readonly AboutRow[] }) {
  const t = useT();
  return (
    <dl data-part="about-nail.facts" aria-label={t("system-about-facts")}>
      {rows.map((row) => (
        <div
          key={row.key}
          data-part="about-nail.fact"
          data-fact={row.key}
          data-state={row.desktopOnly === true ? "desktop-only" : undefined}
        >
          <dt data-part="about-nail.fact.label">{row.label}</dt>
          <dd data-part="about-nail.fact.value" data-kind={row.code === true ? "code" : undefined}>
            {row.value}
          </dd>
        </div>
      ))}
    </dl>
  );
}

/** One web link, opened in the browser through the core. */
function Link({ name, href, label }: { name: string; href: string; label: string }) {
  const ctx = useComposeContext();
  const open = (event: MouseEvent<HTMLAnchorElement>) => {
    event.preventDefault();
    void openMailLink(ctx, href);
  };
  return (
    <li data-part="about-nail.links.item">
      <a data-part="about-nail.link" data-link={name} href={href} onClick={open}>
        {label}
      </a>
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
      {links.thirdParty !== null && (
        <Link name="third-party" href={links.thirdParty} label={t("system-about-third-party")} />
      )}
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
