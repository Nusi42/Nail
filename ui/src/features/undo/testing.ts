/**
 * Test helpers of R9's undo (only tests import this file): agents' and
 * plug-ins' writes on the mock core, and the event data they write.
 */
import type {
  Attendee,
  ConfirmationId,
  EventFields,
  MessageSummary,
  Response,
} from "../../api/generated";
import type { Env } from "../../test/harness";
import { simulateAgentWrite, type SimulatedWrite, type SimulatedWriter } from "../mcp/mock";
import { emptyEventFields } from "../pim/defaults";

/** The mock's demo MCP client ("Claude Desktop"). */
export const DEMO_AGENT: SimulatedWriter = { kind: "mcp-client", clientId: "mcp-1" };

/** A plug-in writing on the mock. */
export const DEMO_PLUGIN: SimulatedWriter = {
  kind: "plugin",
  pluginId: "org.example.sorter",
  name: "Sorter",
};

/** The first `count` Inbox messages of the mock. */
export function inboxMessages(env: Env, count: number): MessageSummary[] {
  const data = env.transport.data;
  const inbox = new Set(data.folders.filter((f) => f.role === "inbox").map((f) => f.id));
  return data.messages.filter((m) => inbox.has(m.folder_id)).slice(0, count);
}

/**
 * A write of `writer` on the mock core (audit entry, notice event); its
 * answer. `confirmationId`: the approved confirmation that ran it.
 */
export function agentWrites(
  env: Env,
  request: SimulatedWrite,
  writer: SimulatedWriter = DEMO_AGENT,
  operation = request.type === "ApplyMailAction" ? "update_messages" : "save_event",
  confirmationId?: ConfirmationId,
): Response {
  return simulateAgentWrite(env.transport, writer, operation, request, confirmationId);
}

/**
 * `writer` archives the first `count` Inbox messages (run by the approved
 * `confirmationId`, if any); their ids.
 */
export function agentArchives(
  env: Env,
  count: number,
  writer: SimulatedWriter = DEMO_AGENT,
  confirmationId?: ConfirmationId,
): string[] {
  const ids = inboxMessages(env, count).map((m) => m.id);
  const answer = agentWrites(
    env,
    {
      type: "ApplyMailAction",
      targets: ids.map((message_id) => ({ kind: "message", message_id })),
      action: { type: "archive" },
    },
    writer,
    undefined,
    confirmationId,
  );
  if (answer.type !== "MailActionQueued") throw new Error(`archive failed: ${answer.type}`);
  return ids;
}

/** An attendee: an event with one sends invitations. */
export const ATTENDEE: Attendee = {
  email: "bob@example.org",
  name: "Bob",
  role: "required",
  status: "needs-action",
  kind: "individual",
  rsvp: true,
  delegated_to: [],
  delegated_from: [],
};

/** An hour-long event tomorrow at nine (UTC), with `attendees`. */
export function eventFields(title: string, attendees: Attendee[] = []): EventFields {
  const day = new Date(Date.now() + 86_400_000).toISOString().slice(0, 10);
  return {
    ...emptyEventFields(
      { type: "zoned", local: `${day}T09:00:00`, tz: "UTC" },
      { type: "zoned", local: `${day}T10:00:00`, tz: "UTC" },
    ),
    title,
    attendees,
  };
}
