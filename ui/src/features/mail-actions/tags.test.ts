/**
 * The label / category windows' tag state over several messages and the
 * toast of a tag change (P3 review).
 */
import { countTagStates } from "../../api/tagStates";
import { tagToast } from "./run";
import { actsOnSelection, NO_TAGS, tagChange, tagMark, tagStatesFailed } from "./tags";
import { toastMessage } from "./Toast";

/** The core's tag states (the mock's port of its rule) over messages with `tags`. */
function countTags(...tags: string[][]) {
  return countTagStates(tags, null);
}

describe("tag state of several messages", () => {
  it("marks tags all, some or none, case-insensitively", () => {
    const counts = countTags(["Travel", "work"], ["travel"], ["Work"]);
    expect(tagMark(counts, "Travel")).toBe("some");
    expect(tagMark(counts, "WORK")).toBe("some");
    expect(tagMark(counts, "Receipts")).toBe("none");
    expect(tagMark(countTags(["a"], ["A"]), "a")).toBe("all");
    expect(tagMark(NO_TAGS, "a")).toBe("none");
  });

  it("adds a checked tag where it is missing and removes every spelling of a cleared one", () => {
    const counts = countTags(["Travel", "work"], ["travel"], ["Work"]);
    const decided = new Map([
      ["Travel", true],
      ["Work", false],
    ]);
    expect(tagChange(["Travel", "Work", "Receipts"], counts, decided)).toEqual({
      add: ["Travel"],
      remove: ["Work", "work"],
    });
    // Untouched mixed tags stay as they are.
    expect(tagChange(["Travel"], counts, new Map())).toEqual({ add: [], remove: [] });
  });

  it("treats unknown states (a failed count, R14) as mixed: a decision acts on every target", () => {
    expect(tagMark(null, "Travel")).toBe("some");
    const decided = new Map([
      ["Travel", true],
      ["Work", false],
    ]);
    expect(tagChange(["Travel", "Work", "Receipts"], null, decided)).toEqual({
      add: ["Travel"],
      remove: ["Work"],
    });
    expect(tagChange(["Travel"], null, new Map())).toEqual({ add: [], remove: [] });
    expect(tagStatesFailed("label")).toEqual({ id: "tag-states-failed", args: { noun: "label" } });
  });
});

describe("tag change toast", () => {
  it("says what happened and what the tags are called", () => {
    expect(tagToast(["a"], [], "label")).toEqual({ change: "added", noun: "label", count: 1 });
    expect(tagToast([], ["a", "b"], "category")).toEqual({
      change: "removed",
      noun: "category",
      count: 2,
    });
    expect(tagToast(["a"], ["b"])).toEqual({ change: "changed", noun: "tag", count: 2 });
    expect(
      toastMessage({
        kind: "done",
        seq: 1,
        action: "tags",
        conversations: 1,
        messages: 4,
        batchId: "b",
        tags: { change: "removed", noun: "label", count: 1 },
      }),
    ).toEqual({
      id: "mail-actions-done-tags-removed",
      args: { conversations: 1, messages: 4, noun: "label", tags: 1 },
    });
  });
});

describe("what a tag window names", () => {
  const message = (id: string) => ({ kind: "message" as const, message_id: id });
  it("names one conversation or message by its subject, anything more as a selection", () => {
    expect(actsOnSelection({ targets: [message("m1")], source: "card" })).toBe(false);
    expect(actsOnSelection({ targets: [message("m1"), message("m2")], source: "list" })).toBe(true);
    expect(
      actsOnSelection({
        targets: [
          {
            kind: "list",
            list: { source: "messages", folder_id: "f1" },
            except: [],
            as_of: null,
          },
        ],
        source: "list",
      }),
    ).toBe(true);
  });
});
