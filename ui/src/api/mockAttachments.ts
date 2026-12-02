/**
 * The mock core's attachments of received mail (M5a WP155):
 * `GetMessageAttachment` (the web UI's download), `SaveAttachment` (the
 * desktop's save after `PickPath`) and `OpenAttachment` (ADR 0211; only
 * when the mock plays the desktop app, else `unsupported` like
 * `nail serve`). The mock has no message bytes, so the content is a short
 * made-up text naming the attachment.
 *
 * `SaveAttachments` (R11, ADR 0269) saves several into one folder: a name
 * taken in the folder (by an earlier save of the mock or this call) gets a
 * suffix like the core's (`numberedFileName`).
 */
import type { AttachmentInfo, Request, Response, SavedAttachment } from "./generated";
import type { MockCore } from "./mockMail";

/** What the mock recorded (tests read it). */
export interface AttachmentsMockState {
  /** `message_id#index → path` of every saved attachment, in order. */
  saved: string[];
  /** `message_id#index` of every downloaded attachment, in order. */
  downloaded: string[];
  /** `message_id#index` of every attachment the desktop app opened, in order. */
  opened: string[];
}

export function createAttachmentsMockState(): AttachmentsMockState {
  return { saved: [], downloaded: [], opened: [] };
}

export const ATTACHMENT_REQUESTS = [
  "GetMessageAttachment",
  "SaveAttachment",
  "SaveAttachments",
  "OpenAttachment",
] as const satisfies readonly Request["type"][];

export type AttachmentRequest = Extract<Request, { type: (typeof ATTACHMENT_REQUESTS)[number] }>;

export function isAttachmentRequest(request: Request): request is AttachmentRequest {
  return (ATTACHMENT_REQUESTS as readonly string[]).includes(request.type);
}

/** The made-up content of an attachment (base64 of a short text). */
export function mockAttachmentContent(name: string): string {
  return btoa(`Mock content of ${name}`);
}

/**
 * The name an attachment is saved under: its own, or `attachment` without
 * one (`nail_api::domain::attachment_file_name`, pinned by the ts-vectors
 * file `attachments.json`).
 */
export function attachmentFileName(filename: string | null): string {
  return filename && filename.trim() !== "" ? filename : "attachment";
}

/**
 * The `n`th name for a file called `name` whose name is taken
 * (`nail_api::domain::numbered_file_name`, pinned by the ts-vectors file
 * `attachments.json`).
 */
export function numberedFileName(name: string, n: number): string {
  if (n <= 1) return name;
  const dot = name.lastIndexOf(".");
  return dot > 0
    ? `${name.slice(0, dot)} (${String(n)})${name.slice(dot)}`
    : `${name} (${String(n)})`;
}

/** `folder` joined with `name` with the folder's own separator. */
function joinPath(folder: string, name: string): string {
  const separator = folder.includes("\\") ? "\\" : "/";
  return folder.endsWith(separator) ? `${folder}${name}` : `${folder}${separator}${name}`;
}

/** `SaveAttachments`: every chosen attachment into one folder, never overwriting. */
function saveAll(
  core: MockCore,
  messageId: string,
  attachments: readonly AttachmentInfo[],
  indexes: readonly number[] | undefined,
  folder: string,
): Response {
  const chosen: AttachmentInfo[] = [];
  for (const index of indexes ?? attachments.map((a) => a.index)) {
    const attachment = attachments.find((a) => a.index === index);
    if (!attachment) {
      return { type: "Error", code: "not_found", message: `attachment ${String(index)}` };
    }
    chosen.push(attachment);
  }
  const state = core.data.features.attachments;
  const taken = new Set(state.saved.map((entry) => entry.split(" → ")[1]));
  const files: SavedAttachment[] = chosen.map((attachment) => {
    const name = attachmentFileName(attachment.filename);
    let n = 1;
    while (taken.has(joinPath(folder, numberedFileName(name, n)))) n++;
    const path = joinPath(folder, numberedFileName(name, n));
    taken.add(path);
    state.saved.push(`${messageId}#${String(attachment.index)} → ${path}`);
    return { index: attachment.index, path };
  });
  return { type: "AttachmentsSaved", files };
}

export function answerAttachment(core: MockCore, request: AttachmentRequest): Response {
  const body = core.data.bodies.get(request.message_id);
  if (!body) {
    return { type: "Error", code: "not_found", message: `message ${request.message_id}` };
  }
  if (request.type === "SaveAttachments") {
    return saveAll(core, request.message_id, body.attachments, request.indexes, request.folder);
  }
  const attachment = body.attachments.find((a) => a.index === request.index);
  if (!attachment) {
    return { type: "Error", code: "not_found", message: `attachment ${String(request.index)}` };
  }
  const state = core.data.features.attachments;
  const key = `${request.message_id}#${String(request.index)}`;
  switch (request.type) {
    case "GetMessageAttachment":
      state.downloaded.push(key);
      return {
        type: "AttachmentData",
        mime: attachment.mime,
        data: mockAttachmentContent(attachment.filename ?? key),
      };
    case "SaveAttachment":
      state.saved.push(`${key} → ${request.path}`);
      return { type: "Done" };
    case "OpenAttachment":
      if (!core.data.features.portability.desktop) {
        return {
          type: "Error",
          code: "unsupported",
          message: "attachments are opened by the desktop app only",
        };
      }
      state.opened.push(key);
      return { type: "Done" };
  }
}
