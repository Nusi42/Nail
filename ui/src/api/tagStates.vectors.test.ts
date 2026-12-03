/** The tag-state count's port over the vectors generated from `nail_api::mail_actions` (`tag-states.json`). */
import tagStateVectors from "../../../crates/nail-api/fixtures/ts-vectors/tag-states.json";
import { describeVectors } from "../test/vectors";
import { countTagStates, tagMarkOf } from "./tagStates";

describeVectors("tag-states", tagStateVectors, { countTagStates, tagMarkOf });
