/**
 * The texts naming the undo window say it from the core's constant
 * (`MAIL_UNDO_SECS`), never by hand.
 */
import { shippedCatalogs } from "../../i18n/catalogs";
import { createLocalizer } from "../../i18n/localizer";
import { UNDO_WINDOW_ARGS } from "./window";

describe("the undo window in texts", () => {
  const l = createLocalizer(shippedCatalogs, ["en"]);

  it("comes from the core's window", () => {
    expect(UNDO_WINDOW_ARGS.minutes).toBe(60);
    expect(l.t("undo-window", UNDO_WINDOW_ARGS)).toBe("for an hour");
    expect(l.t("undo-window", { minutes: 30 })).toBe("for 30 minutes");
  });

  it("is what the MCP grants and the plug-in activity say", () => {
    for (const id of ["mcp-grant-write-intro", "plugin-activity-changes-hint"]) {
      expect(l.t(id, { minutes: 30 })).toContain("for 30 minutes");
      expect(l.t(id, UNDO_WINDOW_ARGS)).toContain("for an hour");
    }
  });
});
