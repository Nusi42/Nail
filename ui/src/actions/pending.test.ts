/** Actions registered before their feature implements them (R10, ADR 0264). */
import { pendingActions } from "./pending";
import { R10_MAIL_ACTIONS } from "../features/mail-actions/r10";
import { R10_MENU_ACTIONS } from "../features/menus/r10";
import { R10_PIM_ACTIONS } from "../features/pim/r10";
import { appRegistry } from "../features/registry";
import { defaultLayout } from "../test/vectors";

describe("pending actions", () => {
  it("are disabled and do nothing", async () => {
    const actions = pendingActions(["a.b", "c.d"]);
    expect(Object.keys(actions)).toEqual(["a.b", "c.d"]);
    const handler = actions["a.b"];
    expect(handler?.enabled?.({} as never, [])).toBe(false);
    expect(await handler?.run({} as never, [])).toBeUndefined();
  });

  it("register every R10 action of the default layout once", () => {
    const layout = defaultLayout();
    for (const id of [...R10_MAIL_ACTIONS, ...R10_PIM_ACTIONS, ...R10_MENU_ACTIONS]) {
      expect(Object.hasOwn(appRegistry.actions, id), id).toBe(true);
      expect(layout.actions[id]?.label, id).toMatch(/^@/);
    }
  });
});
