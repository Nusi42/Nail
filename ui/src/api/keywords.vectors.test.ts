/** The system-keyword rule's port over the vectors generated from `nail_api::keywords` (`keywords.json`). */
import keywordVectors from "../../../crates/nail-api/fixtures/ts-vectors/keywords.json";
import { describeVectors } from "../test/vectors";
import { isSystemKeyword, userTags } from "./keywords";

describeVectors("keywords", keywordVectors, { isSystemKeyword, userTags });
