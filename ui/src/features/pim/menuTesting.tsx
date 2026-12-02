/**
 * Test helpers of the PIM right-click menus (R10, ADR 0267): a PIM widget
 * rendered with the app's context menu host. The Vitest layout is the
 * contract fixture `default-layout.json` (generated from
 * `defaults/layout.kdl`), so the tests run against the shipped menus.
 */
import type { LayoutNode } from "../../api/generated";
import { NodeView } from "../../layout/LayoutRenderer";
import { renderWithProviders, type Env, type ProvidersProps } from "../../test/harness";
import { ContextMenuHost } from "../menus/ContextMenuHost";
import { MenuSourcesContext } from "../menus/sources";
import { appRegistry } from "../registry";

/**
 * Renders `nodes` with the app's context menu host and its menu sources
 * (`props`: a theme, …).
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
    { ...props, layout: env.transport.data.layout },
  );
}
