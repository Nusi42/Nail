/**
 * The mock core's junk filter on demand (R10, ADR 0264: `RunJunkFilter`):
 * like the core, it skips what the user decided, counts what it checked
 * and found, moves junk as one undoable batch and trains nothing.
 */
import { TransportClient } from "./client";
import { MockTransport } from "./mock";
import { createMockData } from "./mockData";
import type { MessageTarget } from "./generated";
import { DEFAULT_JUNK_SETTINGS, JUNK_KEYWORD, JUNK_RUN_NOT_READY } from "./generated/constants";
import { must } from "../test/must";
import { INBOX } from "../test/mockIds";

const ACCOUNT = "acc-personal";

function setup() {
  const transport = new MockTransport({ data: createMockData(8) });
  const client = new TransportClient(transport);
  const inbox = transport.data.messages.filter((m) => m.folder_id === INBOX);
  return { transport, client, inbox };
}

const target = (id: string): MessageTarget => ({ kind: "message", message_id: id });

/** Lets the classifier of the account classify after one verdict of each kind. */
async function trainedOnce(
  client: TransportClient,
  [ham, junk]: readonly string[],
  moveToJunk = true,
): Promise<void> {
  await client.request(
    {
      type: "UpdateJunkSettings",
      account_id: ACCOUNT,
      settings: { ...DEFAULT_JUNK_SETTINGS, min_training: 1, move_to_junk: moveToJunk },
    },
    "JunkStatus",
  );
  await client.request({ type: "MarkJunk", message_ids: [must(ham)], junk: false }, "Queued");
  await client.request({ type: "MarkJunk", message_ids: [must(junk)], junk: true }, "Queued");
}

describe("RunJunkFilter in the mock core", () => {
  it("refuses while no account's classifier is ready", async () => {
    const { client, inbox } = setup();
    expect(
      await client.call({ type: "RunJunkFilter", targets: [target(must(inbox[0]).id)] }),
    ).toMatchObject({ code: "invalid_request", localized: { id: JUNK_RUN_NOT_READY } });
  });

  it("moves found junk, skips the user's verdicts and undoes as one batch", async () => {
    const { client, transport, inbox } = setup();
    const [decided, other, junk, plain] = inbox.map((m) => m.id);
    await trainedOnce(client, [must(decided), must(other)]);
    const before = await client.request(
      { type: "GetJunkStatus", account_id: ACCOUNT },
      "JunkStatus",
    );
    const message = must(transport.data.messages.find((m) => m.id === junk));
    message.subject = "You are our lottery winner";
    const { result } = await client.request(
      { type: "RunJunkFilter", targets: [decided, junk, plain].map((id) => target(must(id))) },
      "JunkFilterRan",
    );
    expect(result).toMatchObject({
      checked: 2,
      found: 1,
      moved: 1,
      marked: 0,
      skipped: 1,
      not_ready: 0,
      message_ids: [junk],
    });
    expect(message.folder_id).not.toBe(INBOX);
    expect(message.tags).toContain(JUNK_KEYWORD);
    // A run trains nothing.
    expect(
      await client.request({ type: "GetJunkStatus", account_id: ACCOUNT }, "JunkStatus"),
    ).toEqual(before);

    await client.request({ type: "UndoMailAction", batch_id: must(result.batch_id) }, "Queued");
    expect(message.folder_id).toBe(INBOX);
    expect(message.tags).not.toContain(JUNK_KEYWORD);
  });

  it("only marks junk when the account does not move it, and finds nothing without a batch", async () => {
    const { client, transport, inbox } = setup();
    const [a, b, c, d] = inbox.map((m) => m.id);
    await trainedOnce(client, [must(a), must(b)], false);
    const { result } = await client.request(
      { type: "RunJunkFilter", targets: [target(must(c))] },
      "JunkFilterRan",
    );
    expect(result).toMatchObject({ checked: 1, found: 0, batch_id: null, op_ids: [] });
    const message = must(transport.data.messages.find((m) => m.id === d));
    message.subject = "Casino night";
    const { result: marked } = await client.request(
      { type: "RunJunkFilter", targets: [target(must(d))] },
      "JunkFilterRan",
    );
    expect(marked).toMatchObject({ found: 1, moved: 0, marked: 1 });
    expect(message.folder_id).toBe(INBOX);
    expect(message.tags).toContain(JUNK_KEYWORD);
  });
});
