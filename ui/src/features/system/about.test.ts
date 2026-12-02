/**
 * What "About Nail" shows as data (R9): the rows in web mode and in a
 * remote session, unknown builds, the links and the copied text.
 */
import { describe, expect, it } from "vitest";
import { NAIL_LICENCE, NAIL_SOURCE_URL, type AboutFacts } from "../../api/generated";
import { releasePage } from "../../../../scripts/lib/release-links.mjs";
import {
  aboutDetailsText,
  aboutLinks,
  aboutRows,
  versionLine,
  type AboutRowContext,
} from "./about";
import { defaultAppStatusMessageId } from "./model";

/** Message ids with their arguments, so the rows can be read without a catalog. */
const ctx: AboutRowContext = {
  t: (id, args) => (args === undefined ? id : `${id}(${JSON.stringify(args)})`),
  formatDate: (iso) => `date:${iso}`,
  mapi: true,
};

function facts(over: Partial<AboutFacts> = {}): AboutFacts {
  return {
    build: { version: "0.8.14", commit: null, date: null, channel: "stable" },
    host: "server",
    os: null,
    data_dir: null,
    installation: null,
    components: [],
    licence: NAIL_LICENCE,
    source_url: NAIL_SOURCE_URL,
    ...over,
  };
}

const keys = (f: AboutFacts) => aboutRows(f, ctx).map((r) => r.key);
const row = (f: AboutFacts, key: string) => aboutRows(f, ctx).find((r) => r.key === key);

describe("about rows", () => {
  it("marks the desktop facts in web mode and leaves out what a remote session does not get", () => {
    const web = facts();
    expect(keys(web)).toEqual([
      "version",
      "build",
      "channel",
      "host",
      "os",
      "installer",
      "scope",
      "architecture",
      "webview",
      "install-folder",
      "licence",
    ]);
    // R11 (ADR 0269): no "Send to" row without the desktop's facts.
    const desktopOnly = aboutRows(web, ctx).filter((r) => r.desktopOnly === true);
    expect(desktopOnly.map((r) => r.value)).toEqual(
      Array.from({ length: 5 }, () => "system-about-desktop-only"),
    );
    // No data folder (a remote session), an unknown system and build.
    expect(row(web, "data-folder")).toBeUndefined();
    expect(row(web, "os")?.value).toBe("system-about-unknown");
    expect(row(web, "build")).toMatchObject({ value: "system-about-unknown", code: false });
  });

  it("shows the commit, its date and the components", () => {
    const f = facts({
      build: {
        version: "0.8.14",
        commit: "0123456789abcdef0123",
        date: "2026-12-01T09:00:00Z",
        channel: "prerelease",
      },
      data_dir: "/home/ada/.local/share/nail",
      components: [{ name: "Nail database", version: "28" }],
    });
    expect(row(f, "build")).toMatchObject({
      value:
        'system-about-build-value({"commit":"0123456789ab","date":"date:2026-12-01T09:00:00Z"})',
      code: true,
    });
    expect(row(f, "data-folder")).toMatchObject({
      value: "/home/ada/.local/share/nail",
      code: true,
    });
    expect(row(f, "component:Nail database")).toMatchObject({
      label: "Nail database",
      value: "28",
    });
    expect(row(f, "channel")?.value).toBe("about-channel-prerelease");
    // A commit without its date shows the commit alone.
    const noDate = facts({ build: { ...f.build, date: null } });
    expect(row(noDate, "build")?.value).toBe("0123456789ab");
  });

  it("leaves out desktop facts the desktop app does not have", () => {
    const f = facts({
      host: "desktop",
      installation: {
        version: "0.8.14",
        kind: "portable",
        scope: null,
        architecture: "arm64",
        install_dir: null,
        webview_version: null,
        updates_disabled: null,
        mapi: null,
      },
    });
    expect(keys(f)).not.toContain("scope");
    expect(keys(f)).not.toContain("webview");
    expect(keys(f)).not.toContain("install-folder");
    expect(row(f, "architecture")).toMatchObject({ value: "arm64" });
    // R11 (ADR 0269): unknown registration = no row.
    expect(keys(f)).not.toContain("mapi");
  });

  it("says what Settings → Default apps says of Simple MAPI, only where it exists", () => {
    const desktop = (mapi: NonNullable<AboutFacts["installation"]>["mapi"]) =>
      facts({
        host: "desktop",
        installation: {
          version: "0.8.16",
          kind: "nsis",
          scope: "per-user",
          architecture: "x64",
          install_dir: null,
          webview_version: null,
          updates_disabled: null,
          mapi,
        },
      });
    const chosen = desktop({ registered: true, state: "default" });
    expect(row(chosen, "mapi")?.value).toBe(defaultAppStatusMessageId(true, "default"));
    const other = desktop({ registered: true, state: "other" });
    expect(row(other, "mapi")?.value).toBe(defaultAppStatusMessageId(true, "other"));
    const missing = desktop({ registered: false, state: "other" });
    expect(row(missing, "mapi")?.value).toBe("system-default-apps-unregistered");
    // Not on a platform without the simple-mapi feature.
    expect(aboutRows(chosen, { ...ctx, mapi: false }).map((r) => r.key)).not.toContain("mapi");
  });
});

describe("about links and details", () => {
  it("links the release of the version and the licence of the build's source", () => {
    const tagged = aboutLinks(facts({ source_url: "https://example.org/nail/" }));
    expect(tagged).toEqual({
      source: "https://example.org/nail",
      releaseNotes: "https://example.org/nail/releases/tag/v0.8.14",
      licence: "https://example.org/nail/blob/v0.8.14/LICENSE",
      thirdParty: "https://example.org/nail/releases/tag/v0.8.14",
    });
    const built = aboutLinks(
      facts({
        build: { version: "0.8.14", commit: "abc1234", date: null, channel: "development" },
      }),
    );
    expect(built.licence).toBe(`${NAIL_SOURCE_URL}/blob/abc1234/LICENSE`);
    // A development build has no release and no bill of materials.
    expect(built.thirdParty).toBeNull();
    // The release page is the one the release scripts create.
    expect(tagged.releaseNotes).toBe(releasePage("https://example.org/nail", "0.8.14"));
  });

  it("copies the heading, every row and the source", () => {
    const f = facts();
    const rows = aboutRows(f, ctx);
    const lines = aboutDetailsText(f, rows, ctx.t).split("\n");
    expect(lines[0]).toBe(`common-nail ${versionLine(f, ctx.t)}`);
    expect(lines).toHaveLength(rows.length + 2);
    expect(lines.at(-1)).toBe(`system-about-source: ${NAIL_SOURCE_URL}`);
    expect(lines).toContain("system-about-licence: AGPL-3.0-or-later");
  });
});
