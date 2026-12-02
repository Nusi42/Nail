/**
 * Test helpers of the PIM right-click menus (R10, ADR 0264): a PIM widget
 * rendered with the app's context menu host, whose layout has the PIM
 * menus of `defaults/layout.kdl`.
 *
 * The Vitest layout is the contract fixture `default-layout.json`, which
 * the integration regenerates from `defaults/layout.kdl`. Until it holds
 * the PIM menus, {@link withPimMenus} adds them as `defaults/layout.kdl`
 * writes them (only where the fixture has none, so the tests run against
 * the real defaults once it does; the e2e scenarios `r10-p3-*` check the
 * shipped menus against the core).
 */
import type { LayoutNode, MenuItem, ResolvedLayout } from "../../api/generated";
import { NodeView } from "../../layout/LayoutRenderer";
import { renderWithProviders, type Env, type ProvidersProps } from "../../test/harness";
import { ContextMenuHost } from "../menus/ContextMenuHost";
import { MenuSourcesContext } from "../menus/sources";
import { appRegistry } from "../registry";

const item = (action: string): MenuItem => ({
  type: "action",
  action,
  args: [],
  label: null,
  icon: null,
});
const separator: MenuItem = { type: "separator" };
const plugins: MenuItem = { type: "slot", name: "plugins" };

/** The PIM menus of `defaults/layout.kdl`. */
const PIM_MENUS: Readonly<Record<string, MenuItem[]>> = {
  "context:calendar.event": [
    item("event.open"),
    item("event.edit"),
    separator,
    item("event.accept"),
    item("event.tentative"),
    item("event.decline"),
    separator,
    item("event.duplicate"),
    item("print.event"),
    separator,
    item("event.delete"),
    separator,
    plugins,
  ],
  "context:contacts.row": [
    item("contact.open"),
    item("contact.edit"),
    item("contact.compose"),
    item("contacts.merge"),
    separator,
    item("contact.export"),
    separator,
    item("contact.delete"),
    separator,
    plugins,
  ],
  "context:tasks.row": [
    item("task.edit"),
    item("task.complete"),
    item("task.due-today"),
    separator,
    item("task.delete"),
    separator,
    plugins,
  ],
  "context:calendar-list.calendar": [
    item("calendars.settings"),
    item("calendars.show"),
    item("calendars.hide"),
    item("calendars.color"),
    separator,
    item("calendars.remove"),
    item("calendars.unsubscribe"),
    separator,
    plugins,
  ],
};

/** The labels and icons of the PIM menus' actions that `defaults/layout.kdl` adds in R10. */
const PIM_MENU_ACTIONS: Readonly<Record<string, [label: string, icon: string]>> = {
  "event.accept": ["@pim-menus.action.event-accept", "check"],
  "event.tentative": ["@pim-menus.action.event-tentative", "circle-question-mark"],
  "event.decline": ["@pim-menus.action.event-decline", "x"],
  "calendars.settings": ["@pim-menus.action.calendars-settings", "settings"],
  "calendars.show": ["@pim-menus.action.calendars-show", "eye"],
  "calendars.hide": ["@pim-menus.action.calendars-hide", "eye-off"],
  "calendars.color": ["@pim-menus.action.calendars-color", "palette"],
  "calendars.set-color": ["@pim-menus.action.calendars-set-color", "palette"],
  "calendars.remove": ["@pim-menus.action.calendars-remove", "trash"],
  "calendars.unsubscribe": ["@pim-menus.action.calendars-unsubscribe", "trash"],
};

/** `layout` with the PIM menus and their actions where it has none. */
export function withPimMenus(layout: ResolvedLayout): ResolvedLayout {
  const actions = { ...layout.actions };
  for (const [id, [label, icon]] of Object.entries(PIM_MENU_ACTIONS)) {
    actions[id] ??= { label, icon, alias_of: null, args: [] };
  }
  const menus = { ...layout.menus };
  for (const [name, items] of Object.entries(PIM_MENUS)) menus[name] ??= items;
  return { ...layout, actions, menus };
}

/**
 * Renders `nodes` with the app's context menu host, its menu sources and
 * the PIM menus (`props`: a theme, …).
 */
export function renderWithMenus(
  nodes: LayoutNode | readonly LayoutNode[],
  env: Env,
  props: Omit<ProvidersProps, "env" | "children" | "layout"> = {},
) {
  const list: LayoutNode[] = [nodes].flat();
  return renderWithProviders(
    <MenuSourcesContext.Provider value={appRegistry.menuSources}>
      {list.map((node, index) => (
        <NodeView key={index} node={node} path={`test/${String(index)}`} />
      ))}
      <ContextMenuHost />
    </MenuSourcesContext.Provider>,
    env,
    { ...props, layout: withPimMenus(env.transport.data.layout) },
  );
}
