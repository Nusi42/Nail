/**
 * A block of a plain-text mail in the reader (R12, ADR 0272): the text as
 * sent, or — while one of its hard-wrapped lines would wrap once more in
 * the reader's width (High contrast's larger text in a narrow pane) — with
 * those breaks rejoined, so each paragraph wraps once (`plainReflow.ts`).
 * A change of width or theme measures again from the text as sent.
 */
import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { useElementWidth } from "../features/pim/viewHooks";
import { useTheme, useThemeMode } from "../theme/ThemeProvider";
import { LinkedText } from "./LinkedText";
import type { MailLinkReport } from "./mailLinks";
import { hardLineWraps, plainLines, reflowPlainText } from "./plainReflow";

export function ReflowedText({
  part,
  text,
  onLink,
}: {
  /** `data-part` of the block. */
  part: string;
  text: string;
  onLink: (report: MailLinkReport) => void;
}) {
  const ref = useRef<HTMLPreElement>(null);
  const width = useElementWidth(ref);
  const theme = useTheme();
  const mode = useThemeMode();
  const sent = useMemo(() => plainLines(text), [text]);
  const reflowed = useMemo(() => reflowPlainText(text), [text]);
  // What the last measurement saw: the text as sent wrapped again at this
  // width and theme. Another width, theme or text measures again.
  const shape = useMemo(() => ({ width, theme, mode, sent }), [width, theme, mode, sent]);
  const [wrappedAt, setWrappedAt] = useState<typeof shape | null>(null);
  const shown = reflowed !== sent && wrappedAt === shape;
  useLayoutEffect(() => {
    const element = ref.current;
    if (reflowed === sent || wrappedAt === shape || element === null) return;
    if (hardLineWraps(element)) setWrappedAt(shape);
  }, [reflowed, sent, shape, wrappedAt]);
  return (
    <pre ref={ref} data-part={part} data-reflowed={shown ? "true" : undefined}>
      <LinkedText text={shown ? reflowed : sent} onLink={onLink} />
    </pre>
  );
}
