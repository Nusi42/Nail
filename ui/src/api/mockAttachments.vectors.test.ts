/** The clash-suffix rule's port over the vectors generated from `nail_api::domain` (`attachments.json`). */
import attachmentVectors from "../../../crates/nail-api/fixtures/ts-vectors/attachments.json";
import { describeVectors } from "../test/vectors";
import { numberedFileName } from "./mockAttachments";

describeVectors("attachments", attachmentVectors, { numberedFileName });
