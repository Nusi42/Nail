/**
 * Test helpers of the menus feature (R10): plug-ins whose manifests place
 * commands in a menu, as `ListPlugins` lists them.
 */
import type { PluginInfo } from "../../api/generated";

/** The menu the helpers place commands in by default. */
export const MENU = "context:message-list.row";

/** A plug-in placing `commands` in `menu` (in that order). */
export function pluginWith(
  id: string,
  name: string,
  commands: readonly string[],
  options: {
    enabled?: boolean;
    menu?: string;
    unplaced?: readonly string[];
    /** Link actions (`contributes.linkActions`, R12): name → host patterns. */
    links?: Readonly<Record<string, readonly string[]>>;
  } = {},
): PluginInfo {
  const menu = options.menu ?? MENU;
  return {
    id,
    manifest: {
      id,
      name,
      version: "1.0.0",
      apiVersion: "1",
      main: "index.js",
      contributes: {
        commands: [...commands, ...(options.unplaced ?? [])].map((c) => ({
          id: c,
          title: `${name} ${c}`,
        })),
        placements: [
          ...commands.map((command) => ({ menu, command })),
          { toolbar: "reader", command: commands[0] ?? "x" },
        ],
        linkActions: Object.entries(options.links ?? {}).map(([link, hosts]) => ({
          id: link,
          title: `${name} ${link}`,
          hosts: [...hosts],
        })),
      },
    },
    enabled: options.enabled ?? true,
    state: options.enabled === false ? "disabled" : "running",
  } as PluginInfo;
}
