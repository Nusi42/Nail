/**
 * How long a change can be undone, for the texts that say it ("You can
 * undo a change for an hour"): the Fluent message `undo-window` takes the
 * window in minutes from the core's `MAIL_UNDO_SECS` (the calendar,
 * contact and task window is the same).
 */
import { MAIL_UNDO_SECS } from "../../api/generated/constants";

/** The arguments of a text naming the undo window (`{ undo-window }`). */
export const UNDO_WINDOW_ARGS: Readonly<{ minutes: number }> = { minutes: MAIL_UNDO_SECS / 60 };
