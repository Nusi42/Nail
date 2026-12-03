/** The send-copies reading over the vectors generated from `nail_api::compose::OutboxEntry` (`send-copies.json`). */
import sendCopyVectors from "../../../../crates/nail-api/fixtures/ts-vectors/send-copies.json";
import { describeVectors } from "../../test/vectors";
import { missingRecipients, partlySent, sendCopyRecipients } from "./copies";

describeVectors("send-copies", sendCopyVectors, {
  partlySent,
  missingRecipients,
  sendCopyRecipients,
});
