import { expectInsertable } from "../../test/css";
import { PIM_BASE_CSS } from "./parts";

describe("PIM base CSS", () => {
  it("is safe and every rule parses", () => {
    // Nothing that loads content (the theme compiler refuses the same).
    expect(PIM_BASE_CSS).not.toMatch(/url\s*\(|@import|expression\s*\(|javascript:/i);
    expectInsertable(PIM_BASE_CSS.split("\n").filter((line) => line.trim() !== ""));
    // The time grid's layers are positioned by the base CSS, not by a theme.
    expect(PIM_BASE_CSS).toMatch(/\[data-part="calendar.event"\] \{ position: absolute;/);
    expect(PIM_BASE_CSS).toMatch(
      /\[data-part="calendar.columns"\] \{ position: absolute; inset: 0;/,
    );
  });
});

describe("the compact event editor's date line (R13, ADR 0277)", () => {
  it("lets the time zone fill what its line leaves, so no date leaves a gap beside it", () => {
    const chip =
      '[data-part="pim.compact.when"] > [data-part="pim.compact.chip"][data-field="time-zone"]';
    expect(PIM_BASE_CSS).toContain(`${chip} { flex: 1 1 16em; }`);
    expect(PIM_BASE_CSS).toContain(
      `${chip} > [data-part="pim.compact.select"] { flex: 1 1 auto; max-width: none; }`,
    );
  });
});

describe("the calendar sidebar (R15 review)", () => {
  it("scrolls a long calendar list in its own row instead of drawing it over the due tasks", () => {
    expect(PIM_BASE_CSS).toContain('[data-part="calendar-list"] { overflow-y: auto; }');
  });
});
