/**
 * Hard-wrapped plain text in a narrow reader (R12, ADR 0272): mail clients
 * wrap plain text at about 72 characters; where the reader is narrower than
 * such a line (High contrast's larger text at 1280 px), each line wrapped a
 * second time and the text read as long and short lines in turn. Only then
 * does the reader rejoin the lines the sender's client broke
 * (`reflowPlainText`), so the browser wraps each paragraph once. Quoted
 * lines, indented lines, list items, blank lines and the signature
 * separator keep their breaks.
 */
import { charCount } from "../text/chars";

/** The narrowest and widest hard-wrap columns rejoined (clients use 72–78). */
export const REFLOW_MIN_COLUMN = 60;
export const REFLOW_MAX_COLUMN = 80;

/** The signature separator (RFC 3676 §4.3). */
const SIGNATURE = "-- ";

/** Length in characters, as a sender's client counts. */
const length = charCount;

/** A line that may run on into the next one. */
function runsOn(line: string): boolean {
  return line.trim() !== "" && !line.trimStart().startsWith(">") && line !== SIGNATURE;
}

/** A line that may continue the one before it (not a new block of its own). */
function continues(line: string): boolean {
  return runsOn(line) && !/^(\s|[-*+•]\s|\d+[.)]\s)/u.test(line);
}

/** The first word of a line (what did not fit on the line before). */
const firstWord = (line: string) => line.split(/\s/u)[0] ?? "";

/**
 * The column the text was hard-wrapped at: its longest line that may run
 * on, when that lies within the columns clients wrap at; else `null`.
 */
export function hardWrapColumn(lines: readonly string[]): number | null {
  let longest = 0;
  for (const line of lines) if (runsOn(line)) longest = Math.max(longest, length(line));
  return longest >= REFLOW_MIN_COLUMN && longest <= REFLOW_MAX_COLUMN ? longest : null;
}

/** The text with `\n` line ends (as the reader shows it). */
export const plainLines = (text: string) => text.replace(/\r\n?/gu, "\n");

/**
 * `text` with the breaks of its hard-wrapped paragraphs removed: a line
 * runs on into the next when the next one's first word would not have fit
 * on it at the wrap column (so the sender's client broke it there). Text
 * not wrapped at a mail column comes back unchanged.
 */
export function reflowPlainText(text: string): string {
  const lines = plainLines(text).split("\n");
  const column = hardWrapColumn(lines);
  if (column === null) return plainLines(text);
  const out: string[] = [];
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i] ?? "";
    const before = i > 0 ? (lines[i - 1] ?? "") : "";
    const joined =
      out.length > 0 &&
      runsOn(before) &&
      continues(line) &&
      length(before.trimEnd()) + 1 + length(firstWord(line)) > column;
    if (joined) {
      const last = out.pop() ?? "";
      out.push(`${last.trimEnd()} ${line}`);
    } else {
      out.push(line);
    }
  }
  return out.join("\n");
}

/** Lines shorter than this never wrap again in any reader (skipped when measuring). */
const MEASURED_MIN = 40;

/**
 * Whether a hard line of `element`'s text takes more than one line box (it
 * wrapped once more). Lines split by a link are not measured. Without
 * layout (no `Range.getClientRects`) nothing wraps.
 */
export function hardLineWraps(element: HTMLElement): boolean {
  const range = element.ownerDocument.createRange();
  if (typeof range.getClientRects !== "function") return false;
  const walker = element.ownerDocument.createTreeWalker(element, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    const text = node.textContent ?? "";
    let start = 0;
    for (const line of text.split("\n")) {
      if (line.trim().length >= MEASURED_MIN) {
        range.setStart(node, start);
        range.setEnd(node, start + line.length);
        const tops = new Set<number>();
        for (const rect of range.getClientRects()) {
          if (rect.width > 0) tops.add(Math.round(rect.top));
        }
        if (tops.size > 1) return true;
      }
      start += line.length + 1;
    }
  }
  return false;
}
