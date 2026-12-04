/**
 * Plain text that wrapped twice (R12, ADR 0272): hard-wrapped paragraphs are
 * rejoined only where a line would wrap once more in the reader, and only
 * the breaks a sender's client made.
 */
import { screen } from "@testing-library/react";
import { createEnv, renderWithProviders } from "../test/harness";
import { afterEach, vi } from "vitest";
import { hardLineWraps, hardWrapColumn, reflowPlainText } from "./plainReflow";
import { ReflowedText } from "./ReflowedText";

/** Words wrapped at `column` like a mail client (greedy, never splitting a word). */
function wrapAt(column: number, text: string): string[] {
  const lines: string[] = [];
  let line = "";
  for (const word of text.split(" ")) {
    if (line !== "" && line.length + 1 + word.length > column) {
      lines.push(line);
      line = word;
    } else {
      line = line === "" ? word : `${line} ${word}`;
    }
  }
  if (line !== "") lines.push(line);
  return lines;
}

const PARAGRAPH =
  "Thanks for the notes from Tuesday. I went through the figures again and the totals for the " +
  "third quarter now match the ledger, so we can send the report on Friday as planned.";
const SECOND = "The slides follow tomorrow morning, after the review with the whole team.";

describe("rejoining hard-wrapped lines", () => {
  it("finds the column a client wrapped at", () => {
    expect(hardWrapColumn(wrapAt(72, PARAGRAPH))).toBeGreaterThanOrEqual(60);
    expect(hardWrapColumn(["short", "lines only"])).toBeNull();
    expect(hardWrapColumn(["x".repeat(120)])).toBeNull();
  });

  it("joins a paragraph's lines and keeps the breaks between paragraphs", () => {
    const text = [...wrapAt(72, PARAGRAPH), "", ...wrapAt(72, SECOND)].join("\r\n");
    expect(reflowPlainText(text)).toBe(`${PARAGRAPH}\n\n${SECOND}`);
  });

  it("joins a quoted paragraph within its quote level (R12 review)", () => {
    const text = [
      "Thanks, see below.",
      "",
      ...wrapAt(72, PARAGRAPH).map((l) => `> ${l}`),
      ">",
      ...wrapAt(70, SECOND).map((l) => `>> ${l}`),
      ...wrapAt(72, PARAGRAPH).map((l) => `> ${l}`),
    ].join("\n");
    expect(reflowPlainText(text).split("\n")).toEqual([
      "Thanks, see below.",
      "",
      `> ${PARAGRAPH}`,
      ">",
      `>> ${SECOND}`,
      `> ${PARAGRAPH}`,
    ]);
    // Quoted lines that were not wrapped at a mail column stay apart.
    expect(reflowPlainText("> one\n> two")).toBe("> one\n> two");
  });

  it("keeps short lines, list items, indented lines and the signature", () => {
    const quoted = wrapAt(70, PARAGRAPH).map((l) => `> ${l}`);
    const text = [
      ...wrapAt(72, PARAGRAPH),
      "Ann",
      ...quoted,
      "- first point of the list",
      "  indented code line",
      "-- ",
      "Ann Example",
    ].join("\n");
    const out = reflowPlainText(text).split("\n");
    expect(out[0]).toBe(PARAGRAPH);
    // A short line was not broken by the client: the next line stays apart.
    expect(out[1]).toBe("Ann");
    // The quote is rejoined at its own level.
    expect(out[2]).toBe(`> ${PARAGRAPH}`);
    expect(out.slice(-4)).toEqual([
      "- first point of the list",
      "  indented code line",
      "-- ",
      "Ann Example",
    ]);
  });

  it("leaves text that is not wrapped at a mail column alone", () => {
    expect(reflowPlainText("one\r\ntwo")).toBe("one\ntwo");
  });

  it("leaves decoded format=flowed text as the paragraphs it is (R13, ADR 0277)", () => {
    // The core joins flowed text at its soft breaks: each paragraph arrives
    // as one long line, quoted paragraphs with one `> ` run, while lines the
    // sender broke on purpose (a greeting, a list, the signature) stay.
    const lines = [
      "Hi Ann,",
      "",
      PARAGRAPH,
      "",
      `> ${PARAGRAPH}`,
      `>> ${SECOND} ${SECOND}`,
      "",
      "- first point",
      "- second point",
      "-- ",
      "Ann Example",
    ];
    expect(hardWrapColumn(lines)).toBeNull();
    expect(reflowPlainText(lines.join("\r\n"))).toBe(lines.join("\n"));
  });
});

/** Makes every measured range report `lines` line boxes. */
function stubLineBoxes(lines: number): void {
  const rects = Array.from({ length: lines }, (_, i) => ({ width: 100, top: i * 20 }));
  Object.defineProperty(Range.prototype, "getClientRects", {
    configurable: true,
    value: () => rects,
  });
}

describe("measuring a second wrap", () => {
  afterEach(() => {
    delete (Range.prototype as Partial<Range>).getClientRects;
    vi.restoreAllMocks();
  });

  it("sees nothing without layout", () => {
    const pre = document.createElement("pre");
    pre.textContent = "x".repeat(72);
    expect(hardLineWraps(pre)).toBe(false);
  });

  it("reports a long line that takes two line boxes", () => {
    const pre = document.createElement("pre");
    pre.textContent = `short\n${"x".repeat(72)}`;
    stubLineBoxes(1);
    expect(hardLineWraps(pre)).toBe(false);
    stubLineBoxes(2);
    expect(hardLineWraps(pre)).toBe(true);
  });

  it("shows the paragraphs rejoined only while a line wraps again", () => {
    const text = wrapAt(72, PARAGRAPH).join("\n");
    const onLink = vi.fn();
    const { container, unmount } = renderWithProviders(
      <ReflowedText part="message-view.text" text={text} onLink={onLink} />,
      createEnv(),
    );
    const pre = () => container.querySelector('[data-part="message-view.text"]');
    expect(pre()).not.toHaveAttribute("data-reflowed");
    expect(pre()?.textContent).toBe(text);
    unmount();

    stubLineBoxes(2);
    renderWithProviders(
      <ReflowedText part="message-view.text" text={text} onLink={onLink} />,
      createEnv(),
    );
    expect(screen.getByText(PARAGRAPH)).toHaveAttribute("data-reflowed", "true");
  });

  it("shows decoded flowed paragraphs as sent, even where a line wraps (R13)", () => {
    const text = `${PARAGRAPH}\n\n${SECOND}`;
    stubLineBoxes(3);
    const { container } = renderWithProviders(
      <ReflowedText part="message-view.text" text={text} onLink={vi.fn()} />,
      createEnv(),
    );
    const pre = container.querySelector('[data-part="message-view.text"]');
    // The browser wraps each paragraph once; nothing is rejoined.
    expect(pre).not.toHaveAttribute("data-reflowed");
    expect(pre?.textContent).toBe(text);
  });
});
