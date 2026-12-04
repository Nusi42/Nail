import { QueryClient } from "@tanstack/react-query";
import { DEFAULT_CALENDAR_PREFERENCES, WEEKDAY_VALUES } from "../../api/generated";
import type { CalendarPreferences } from "../../api/generated";
import type { ActionContext } from "../../actions/registry";
import { createUiStore } from "../../state/uiStore";
import { must } from "../../test/must";
import { actions } from "./index";
import { prefsKeys } from "./prefs";
import { pimStoreFor } from "./store";

/** Runs the paging action `id` on a free-time view of 5 days from Friday 4 December 2026. */
function page(id: "calendar.next" | "calendar.previous", prefs: CalendarPreferences | null) {
  const store = createUiStore();
  const queryClient = new QueryClient();
  if (prefs) queryClient.setQueryData(prefsKeys.preferences, prefs);
  const pim = pimStoreFor(store);
  pim.getState().setAnchor("2026-12-04");
  pim.getState().setShown({ view: "free-time", days: 5 });
  const ctx = { store, queryClient } as unknown as ActionContext;
  void must(actions[id]).run(ctx, []);
  return pim.getState().anchor;
}

describe("calendar paging actions (R13 review)", () => {
  it("page the free-time view by the range it shows with the preferences' work days", () => {
    const all = { ...DEFAULT_CALENDAR_PREFERENCES, work_days: [...WEEKDAY_VALUES] };
    // Friday 4 December, 5 days of 7 work days: Fri 4 – Tue 8, then Wed 9.
    expect(page("calendar.next", all)).toBe("2026-12-09");
    expect(page("calendar.previous", all)).toBe("2026-11-29");
  });

  it("use the default work days until the preferences are loaded", () => {
    // Monday to Friday: Fri 4 – Thu 10, then Fri 11.
    expect(page("calendar.next", null)).toBe("2026-12-11");
    expect(page("calendar.previous", null)).toBe("2026-11-27");
  });
});
