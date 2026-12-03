/**
 * Feature slot of R12 (contract ADR 0272): partial sends — the notice that
 * a message reached only some of its recipients (`OutboxEntry.copies` /
 * `SendStatus.copies`, `OutboxEntry` copies not `sent`), with "Send the
 * rest" (`RetrySend`, only the copies that did not go out) and "Don't send
 * to them" (`DismissSend`). An entry with a copy out never becomes a draft
 * again (`CancelSend` answers `conflict`), so the outbox's "Send now" uses
 * `RetrySend` for it.
 *
 * Texts: `locales/{en,de}/sending.ftl` (the core's in `core.ftl`). The
 * central registry (`../registry.ts`) merges these exports into the app;
 * see `../README.md`.
 */
import type { Feature } from "../types";

export { PartialSendNotice, PartialSendStatus } from "./PartialSendNotice";
export { dismissSend, missingNames, missingRecipients, partlySent, retrySend } from "./copies";

/** Layout widget kinds → components. */
export const widgets: Feature["widgets"] = {};

/** Action ids → handlers. */
export const actions: Feature["actions"] = {};
