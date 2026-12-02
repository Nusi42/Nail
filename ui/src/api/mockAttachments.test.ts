/**
 * The mock core's `SaveAttachments` (R11, ADR 0269): every chosen
 * attachment into one folder, names that are taken get a suffix, unknown
 * indexes are `not_found`.
 */
import { describe, expect, it } from "vitest";
import { FIRST } from "../test/mockIds";
import { must } from "../test/must";
import { MockTransport } from "./mock";
import { numberedFileName } from "./mockAttachments";

describe("SaveAttachments in the mock core", () => {
  it("saves into one folder and never overwrites", async () => {
    const t = new MockTransport();
    const messageId = FIRST;
    const body = must(t.data.bodies.get(messageId));
    body.attachments = [
      ...body.attachments,
      { ...must(body.attachments[0]), index: body.attachments.length, filename: "notes.txt" },
    ];
    const folder = "C:\\Users\\ada\\Downloads";
    const first = await t.send({ type: "SaveAttachments", message_id: messageId, folder });
    expect(first.type).toBe("AttachmentsSaved");
    const files = first.type === "AttachmentsSaved" ? first.files : [];
    expect(files.map((f) => f.index)).toEqual(body.attachments.map((a) => a.index));
    for (const file of files) expect(file.path.startsWith(`${folder}\\`)).toBe(true);
    // Saving one again: its name is taken now.
    const attachment = must(body.attachments[0]);
    const again = await t.send({
      type: "SaveAttachments",
      message_id: messageId,
      indexes: [attachment.index],
      folder,
    });
    const name = attachment.filename ?? `attachment-${String(attachment.index)}`;
    expect(again).toEqual({
      type: "AttachmentsSaved",
      files: [{ index: attachment.index, path: `${folder}\\${numberedFileName(name, 2)}` }],
    });
    expect(
      await t.send({ type: "SaveAttachments", message_id: messageId, indexes: [999], folder }),
    ).toMatchObject({ type: "Error", code: "not_found" });
  });
});
