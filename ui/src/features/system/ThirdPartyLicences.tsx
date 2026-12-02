/**
 * The build's third-party licences (R11, ADR 0269): the dialog
 * `third-party-licences` (title `window-third-party-licences`), opened
 * from About's "Third-party licences". It lists every package the build
 * ships (`GetThirdPartyLicences`, generated at build time) — name with its
 * ecosystem, version, licence — and filters them as the user types
 * (`matchingPackages`). A package's name links its repository or home
 * page, opened in the browser through the core.
 *
 * A build without the list (`null`, development builds) says so and links
 * the release page instead; About itself links there directly then.
 *
 * Parts: `licences`, `.intro`, `.missing`, `.empty`, `.table`, `.head`,
 * `.column`, `.row`, `.name`, `.ecosystem`, `.version`, `.licence` (`data-state="none"`
 * without a licence), `.link`; the search field is a `form.field`.
 */
import { useId, useState } from "react";
import { errorMessageOf } from "../../api/client";
import { PACKAGE_ECOSYSTEM_MESSAGE_IDS, type ThirdPartyPackage } from "../../api/generated";
import { useT } from "../../i18n/I18nProvider";
import type { DialogProps } from "../../layout/dialogRegistry";
import { DialogFooter } from "../../widgets/dialog";
import { aboutLinks, matchingPackages } from "./about";
import { useAbout, useThirdPartyLicences } from "./queries";
import { WebLink } from "./WebLink";

function PackageRow({ pkg }: { pkg: ThirdPartyPackage }) {
  const t = useT();
  return (
    <tr data-part="licences.row" data-ecosystem={pkg.ecosystem}>
      <th scope="row" data-part="licences.name">
        {pkg.url === null ? (
          pkg.name
        ) : (
          <WebLink part="licences.link" href={pkg.url}>
            {pkg.name}
          </WebLink>
        )}
        <span data-part="licences.ecosystem">
          {t(PACKAGE_ECOSYSTEM_MESSAGE_IDS[pkg.ecosystem])}
        </span>
      </th>
      <td data-part="licences.version">{pkg.version}</td>
      <td data-part="licences.licence" data-state={pkg.licence === null ? "none" : undefined}>
        {pkg.licence ?? t("system-about-licences-none")}
      </td>
    </tr>
  );
}

function PackageTable({ packages }: { packages: readonly ThirdPartyPackage[] }) {
  const t = useT();
  const searchId = useId();
  const [search, setSearch] = useState("");
  const shown = matchingPackages(packages, search);
  return (
    <>
      <p data-part="licences.intro">{t("system-about-licences-intro")}</p>
      <div data-part="form.field" data-field="licence-search">
        <label data-part="form.label" htmlFor={searchId}>
          {t("system-about-licences-search")}
        </label>
        <input
          id={searchId}
          type="search"
          data-part="form.input"
          value={search}
          onChange={(event) => {
            setSearch(event.target.value);
          }}
        />
      </div>
      {shown.length === 0 ? (
        <p data-part="licences.empty" role="status">
          {t("system-about-licences-no-match")}
        </p>
      ) : (
        <table data-part="licences.table" aria-label={t("system-about-third-party")}>
          <thead>
            <tr data-part="licences.head">
              <th scope="col" data-part="licences.column">
                {t("system-about-licences-package")}
              </th>
              <th scope="col" data-part="licences.column">
                {t("system-about-licences-version")}
              </th>
              <th scope="col" data-part="licences.column">
                {t("system-about-licences-licence")}
              </th>
            </tr>
          </thead>
          <tbody>
            {shown.map((pkg) => (
              <PackageRow key={`${pkg.ecosystem}:${pkg.name}:${pkg.version}`} pkg={pkg} />
            ))}
          </tbody>
        </table>
      )}
    </>
  );
}

/** A build without its own list: the release page has it. */
function Missing() {
  const t = useT();
  const facts = useAbout().data;
  return (
    <p data-part="licences.missing">
      {t("system-about-licences-missing")}{" "}
      {facts !== undefined && (
        <WebLink part="licences.link" href={aboutLinks(facts).thirdParty}>
          {t("system-about-third-party")}
        </WebLink>
      )}
    </p>
  );
}

/** The list, the note of a build without one, or why it cannot be read. */
export function LicencesContent() {
  const t = useT();
  const query = useThirdPartyLicences();
  if (query.isError) {
    const problem = errorMessageOf(query.error);
    return (
      <p data-part="licences.missing" role="alert">
        {t(problem.id, problem.args)}
      </p>
    );
  }
  if (query.data === undefined) return null;
  return query.data === null ? <Missing /> : <PackageTable packages={query.data.packages} />;
}

/** Dialog `third-party-licences`: the list, then Close. */
export function LicencesDialog({ close }: DialogProps) {
  const t = useT();
  return (
    <>
      <div data-part="licences" data-window="dialog">
        <LicencesContent />
      </div>
      <DialogFooter cancel={{ label: t("common-close"), onClick: close, action: "close" }} />
    </>
  );
}
