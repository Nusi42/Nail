/**
 * R14 (ADR 0278): the Meta key's text selects on `$os`, the system of the
 * keyboard that types it, and the label window's tag-state failure text
 * names labels or categories.
 */
import { describe, expect, it } from "vitest";
import { shippedCatalogs } from "../../i18n/catalogs";
import { createLocalizer } from "../../i18n/localizer";

describe("R14 Fluent texts", () => {
  const { t } = createLocalizer(shippedCatalogs, ["en"], false, null, "windows");

  it("names the Meta key for the system given, over the core's", () => {
    expect(t("context-menu-key-meta")).toBe("Win");
    expect(t("context-menu-key-meta", { os: "macos" })).toBe("Cmd");
    expect(t("context-menu-key-meta", { os: "linux" })).toBe("Super");
    expect(t("context-menu-key-meta", { os: "other" })).toBe("Win");
  });

  it("says which tags could not be read", () => {
    expect(t("tag-states-failed", { noun: "label" })).toMatch(/labels/);
    expect(t("tag-states-failed", { noun: "category" })).toMatch(/categories/);
  });
});
