/**
 * The label window's tag states (R12, ADR 0272): the port of
 * `nail_api::mail_actions::TagStateCounts::count` for the mock core, pinned
 * by the ts-vectors file `tag-states.json`. The real core counts in Rust;
 * the UI shows its answer (`GetTagStates`).
 */
import type { TagMark, TagState, TagStateCounts } from "./generated";
import { isSystemKeyword } from "./keywords";

/** `TagMark::of`: all, some or none of `total` messages carry a tag `count` carry. */
export function tagMarkOf(count: number, total: number): TagMark {
  if (count === 0) return "none";
  return count >= total ? "all" : "some";
}

/** Code-point order, as Rust sorts strings (UTF-16 order differs above U+FFFF). */
function byCodePoint(a: string, b: string): number {
  const x = a[Symbol.iterator]();
  const y = b[Symbol.iterator]();
  for (;;) {
    const p = x.next();
    const q = y.next();
    if (p.done === true || q.done === true)
      return (p.done === true ? 0 : 1) - (q.done === true ? 0 : 1);
    const d = (p.value.codePointAt(0) ?? 0) - (q.value.codePointAt(0) ?? 0);
    if (d !== 0) return d;
  }
}

/** Counts each message's tags (system keywords left out), with `asOf` as given. */
export function countTagStates(
  messages: readonly (readonly string[])[],
  asOf: string | null,
): TagStateCounts {
  const counts = new Map<string, { messages: number; spellings: Set<string> }>();
  for (const tags of messages) {
    const seen = new Set<string>();
    for (const tag of tags) {
      if (isSystemKeyword(tag)) continue;
      const key = tag.toLowerCase();
      const entry = counts.get(key) ?? { messages: 0, spellings: new Set<string>() };
      entry.spellings.add(tag);
      if (!seen.has(key)) {
        seen.add(key);
        entry.messages++;
      }
      counts.set(key, entry);
    }
  }
  const tags: TagState[] = [...counts.keys()].sort(byCodePoint).map((tag) => {
    const entry = counts.get(tag) ?? { messages: 0, spellings: new Set<string>() };
    return {
      tag,
      spellings: [...entry.spellings].sort(byCodePoint),
      messages: entry.messages,
      mark: tagMarkOf(entry.messages, messages.length),
    };
  });
  return { messages: messages.length, tags, as_of: asOf };
}
