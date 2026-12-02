/**
 * R11 (ADR 0269): the mock core, like the core, keeps system keywords
 * stored but never shows or offers them as tags, and a client's tag change
 * never adds or removes them.
 */
import { MockTransport } from "./mock";
import { JUNK_KEYWORD } from "./generated/constants";
import { INBOX } from "../test/mockIds";
import { must } from "../test/must";

function setup() {
  const t = new MockTransport();
  const message = must(t.data.messages.find((m) => m.folder_id === INBOX));
  message.tags = [JUNK_KEYWORD, "$Forwarded", "work"];
  return { t, message };
}

describe("system keywords in the mock core", () => {
  it("shows only the user's tags in lists, threads, conversations and search hits", async () => {
    const { t, message } = setup();
    const listed = await t.send({ type: "ListMessages", folder_id: INBOX, offset: 0, limit: 500 });
    if (listed.type !== "Messages") throw new Error(listed.type);
    expect(must(listed.messages.find((m) => m.id === message.id)).tags).toEqual(["work"]);
    const thread = must(message.thread_id);
    for (const request of [
      { type: "GetThread", thread_id: thread },
      { type: "GetConversation", thread_id: thread, folder_id: null },
    ] as const) {
      const answer = await t.send(request);
      if (answer.type !== "Thread" && answer.type !== "Conversation") throw new Error(answer.type);
      expect(must(answer.messages.find((m) => m.id === message.id)).tags).toEqual(["work"]);
    }
    const found = await t.send({
      type: "Search",
      query: { text: "", account_id: null, folder_id: INBOX, offset: 0, limit: 500, sort: "date" },
    });
    if (found.type !== "SearchResults") throw new Error(found.type);
    expect(must(found.hits.find((h) => h.message.id === message.id)).message.tags).toEqual([
      "work",
    ]);
    // Stored as they arrived.
    expect(message.tags).toEqual([JUNK_KEYWORD, "$Forwarded", "work"]);
  });

  it("never offers them as tag suggestions", async () => {
    const { t } = setup();
    const answer = await t.send({ type: "SuggestValues", kind: "tag", prefix: "", limit: 50 });
    if (answer.type !== "ValueSuggestions") throw new Error(answer.type);
    const values = answer.values.map((v) => v.value);
    expect(values).toContain("work");
    expect(values).not.toContain(JUNK_KEYWORD);
    expect(values).not.toContain("$Forwarded");
  });

  it("drops them from a client's tag change, keeps them on replace", async () => {
    const { t, message } = setup();
    await t.send({
      type: "UpdateFlags",
      message_ids: [message.id],
      change: {
        seen: null,
        flagged: null,
        answered: null,
        draft: null,
        add_tags: ["$notjunk", "home"],
        remove_tags: [JUNK_KEYWORD, "work"],
      },
    });
    expect(message.tags).toEqual(["$Forwarded", JUNK_KEYWORD, "home"].sort());
    // The junk marks keep setting them on their own path.
    await t.send({ type: "MarkJunk", message_ids: [message.id], junk: false });
    expect(message.tags).not.toContain(JUNK_KEYWORD);
  });
});
