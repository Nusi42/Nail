/** The unnamed-attachment and clash-suffix rules' ports over the vectors generated from `nail_api::domain` (`attachments.json`). */
import attachmentVectors from "../../../crates/nail-api/fixtures/ts-vectors/attachments.json";
import { describeVectors } from "../test/vectors";
import { attachmentFileName, numberedFileName } from "./mockAttachments";

describeVectors("attachments", attachmentVectors, { attachmentFileName, numberedFileName });
