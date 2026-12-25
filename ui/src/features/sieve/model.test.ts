/**
 * The sieve settings checks' ports over the vectors generated from
 * `nail_api::sieve` (`sieve.json`), and the mock core's comparison with the
 * rules the server runs over those of `nail-core` (`sieve-active.json`).
 */
import activeVectors from "../../../../crates/nail-api/fixtures/ts-vectors/sieve-active.json";
import sieveVectors from "../../../../crates/nail-api/fixtures/ts-vectors/sieve.json";
import { describeVectors } from "../../test/vectors";
import { activePlacements, staleRules } from "./mock";
import { isIsoDate, manageSieveIssues, vacationIssues } from "./model";

describeVectors("sieve", sieveVectors, { isIsoDate, vacationIssues, manageSieveIssues });
describeVectors("sieve-active", activeVectors, { staleRules, activePlacements });
