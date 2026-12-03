/**
 * Partial sends (R12, ADR 0272) against the mock core: a message whose
 * visible copy went out while a Bcc copy was refused shows who did not get
 * it — in the outbox and in the status bar — and "Send the rest" sends
 * only the missing copy (`RetrySend`), "Don't send to them" gives it up
 * (`DismissSend`). The outbox's "Send now" of a failed entry retries it
 * instead of turning it back into a draft.
 */
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OutboxEntry, SendCopy } from "../../api/generated";
import { createEnv, renderNode, widget, type Env } from "../../test/harness";
import { plainDraft, queueLater, requestsOf } from "../../test/env";
import { missingNames, missingRecipients, nameList, partlySent } from "./copies";

const HIDDEN = "hidden@example.org";

const copy = (state: SendCopy["state"], ...recipients: string[]): SendCopy => ({
  kind: recipients.length > 1 ? "visible" : "bcc",
  recipients,
  state,
  error: state === "failed" ? "rejected" : null,
  message: null,
});

describe("what became of the copies", () => {
  it("reads partly sent and the missing recipients like the core", () => {
    expect(partlySent({})).toBe(false);
    expect(partlySent({ copies: [copy("sent", "a@x.example", "b@x.example")] })).toBe(false);
    expect(partlySent({ copies: [copy("pending", "a@x.example", "b@x.example")] })).toBe(false);
    const copies = [
      copy("sent", "a@x.example", "b@x.example"),
      copy("failed", "c@x.example"),
      copy("pending", "d@x.example"),
    ];
    expect(partlySent({ copies })).toBe(true);
    expect(missingRecipients({ copies })).toEqual(["c@x.example", "d@x.example"]);
  });

  it("names the missing recipients as written, else by their recorded address", () => {
    const entry = {
      copies: [copy("sent", "a@x.example", "b@x.example"), copy("failed", "c@x.example")],
      recipients: [{ name: "Cy", email: "C@X.example " }],
    };
    expect(missingNames(entry)).toEqual(["Cy"]);
    expect(missingNames({ ...entry, recipients: [] })).toEqual(["c@x.example"]);
    expect(nameList(["Ann", "Bob", "Cy"], "en")).toBe("Ann, Bob, and Cy");
  });
});

/** Sends a message to Grace with a Bcc copy the mock refuses; its failed entry. */
async function sendPartly(env: Env): Promise<OutboxEntry> {
  env.transport.data.behaviour.refusedBcc = [HIDDEN];
  const { draft_id } = await env.client.request(
    {
      type: "SaveDraft",
      draft: plainDraft({
        to: [{ name: "Grace", email: "grace@navy.example" }],
        bcc: [{ name: "Hidden Reader", email: HIDDEN }],
        subject: "Partly",
        text: "x",
      }),
    },
    "DraftSaved",
  );
  const { entry } = await env.client.request(
    { type: "SendDraft", draft_id, delay_secs: 0, send_at: null },
    "SendQueued",
  );
  await waitFor(() => {
    expect(env.transport.data.outbox[0]?.state).toBe("failed");
  });
  return entry;
}

/** Waits until `entry` left the outbox through `RetrySend` alone (never as a draft again). */
async function expectRetried(env: Env, entry: OutboxEntry): Promise<void> {
  await waitFor(() => {
    expect(env.transport.data.outbox).toHaveLength(0);
  });
  expect(requestsOf(env, "RetrySend")).toEqual([{ type: "RetrySend", outbox_id: entry.id }]);
  expect(requestsOf(env, "CancelSend")).toHaveLength(0);
}

/** How many Sent copies the mock filed for `entry` (one per visible copy sent). */
const sentCopies = (env: Env, entry: OutboxEntry) =>
  env.transport.data.messages.filter((m) => m.id.endsWith(`#${entry.id}`)).length;

describe("the partial-send notice in the outbox", () => {
  it("names who did not get it and sends only their copy", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    const entry = await sendPartly(env);
    renderNode(widget("outbox"), env);
    const notice = await screen.findByText(
      "Hidden Reader did not get this message. Everyone else did.",
    );
    const row = notice.closest('[data-part="outbox.item"]');
    expect(row).toHaveAttribute("data-partly-sent", "true");
    expect(within(row as HTMLElement).getByText("Partly sent")).toBeInTheDocument();
    // It cannot become a draft again, and "Send now" would say the same as the notice.
    expect(screen.queryByRole("button", { name: "Edit" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Send now" })).toBeNull();
    expect(sentCopies(env, entry)).toBe(1);

    env.transport.data.behaviour.refusedBcc = [];
    await user.click(screen.getByRole("button", { name: "Send the rest" }));
    await expectRetried(env, entry);
    // The visible copy went out once.
    expect(sentCopies(env, entry)).toBe(1);
  });

  it("gives the missing copy up and keeps a refusal visible", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    const entry = await sendPartly(env);
    renderNode(widget("outbox"), env);
    await user.click(await screen.findByRole("button", { name: "Don't send to them" }));
    await waitFor(() => {
      expect(env.transport.data.outbox).toHaveLength(0);
    });
    expect(requestsOf(env, "DismissSend")).toEqual([{ type: "DismissSend", outbox_id: entry.id }]);
    expect(sentCopies(env, entry)).toBe(1);
  });

  it("shows the core's refusal in the notice", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    await sendPartly(env);
    renderNode(widget("outbox"), env);
    const retry = await screen.findByRole("button", { name: "Send the rest" });
    const send = env.transport.send.bind(env.transport);
    env.transport.send = async (request) =>
      request.type === "RetrySend"
        ? {
            type: "Error",
            code: "conflict",
            message: "not failed",
            localized: { id: "outbox-not-failed" },
          }
        : send(request);
    await user.click(retry);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "This message has not failed, so there is nothing to send again.",
    );
  });

  it("only says so while the core retries on its own", () => {
    const env = createEnv();
    const waiting: OutboxEntry = {
      id: "out-1",
      draft_id: "d",
      account_id: "acc-personal",
      identity_id: "ada@example.org",
      subject: "Waiting",
      recipients: [{ name: null, email: HIDDEN }],
      send_at: new Date().toISOString(),
      state: "scheduled",
      attempts: 1,
      error: null,
      message: null,
      copies: [copy("sent", "a@x.example", "b@x.example"), copy("failed", HIDDEN)],
    };
    env.transport.data.outbox.push(waiting);
    renderNode(widget("outbox"), env);
    return waitFor(() => {
      expect(screen.getByText("Nail tries again for them shortly.")).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Send the rest" })).toBeNull();
      expect(screen.queryByRole("button", { name: "Edit" })).toBeNull();
    });
  });

  it("sends a failed message again with RetrySend, never as a new draft", async () => {
    const user = userEvent.setup();
    const env = createEnv();
    env.transport.data.behaviour.sendError = "rejected";
    const entry = await queueLater(env, 0, null);
    await waitFor(() => {
      expect(env.transport.data.outbox[0]?.state).toBe("failed");
    });
    env.transport.data.behaviour.sendError = null;
    renderNode(widget("outbox"), env);
    await user.click(await screen.findByRole("button", { name: "Send now" }));
    await expectRetried(env, entry);
    expect(requestsOf(env, "SendDraft")).toHaveLength(1);
  });
});

describe("the partial-send notice in the status bar", () => {
  it("says the last message missed someone and sends the rest", async () => {
    const env = createEnv();
    const entry = await sendPartly(env);
    const user = userEvent.setup();
    renderNode(widget("status-bar", { options: { items: "send-status" } }), env);
    const status = screen.getByRole("status", { name: "Status" });
    act(() => {
      env.store.getState().setLastSend({ ...entry, state: "failed", error: "rejected" });
    });
    expect(await within(status).findByText("Sent, but not to Hidden Reader")).toBeInTheDocument();
    env.transport.data.behaviour.refusedBcc = [];
    await user.click(within(status).getByRole("button", { name: "Send the rest" }));
    await waitFor(() => {
      expect(requestsOf(env, "RetrySend")).toHaveLength(1);
    });
    expect(env.store.getState().lastSend?.state).not.toBe("failed");
  });
});
