/**
 * The M5b look of the navigation rail, its badges and the view host (WP161,
 * ADR 0109), on the token schema only (`var(--nail-…)`), like
 * `../../theme/skin.ts`. The compiler emits it right after the shared skin
 * and before the theme's part rules, so any `theme.kdl` still overrides it.
 *
 * Parts:
 * - `nav-rail` (`data-labels` = `shown` / `hidden`), `nav-rail.logo`,
 *   `nav-rail.item` (`aria-current="page"` / `data-state="active"` on the
 *   active view, `data-view` / `data-action`), `nav-rail.icon`,
 *   `nav-rail.label`, `nav-rail.badge` (`data-badge` = `unread` /
 *   `confirmations`), `nav-rail.spacer`, `nav-rail.separator`,
 *   `nav-rail.account` (a button that opens the menu of accounts and Nail, R8 / R9; the other items' box and
 *   states, the shared `avatar` part inside: `data-kind="virtual"` a group icon on a disk, else the account's
 *   initials in its folder-pane colour), `nav-rail.tooltip` / `nav-rail.tooltip.text` /
 *   `nav-rail.tooltip.shortcut` (the app's tooltip beside the rail, R9), `nav-rail.keys` (the hidden shortcut
 *   description)
 * - States (R9): hover `rail-hover`, pressed `rail-pressed` (both tokens of `defaults/theme.kdl`), the selected
 *   view `accent-soft` with a 3 × 16 px accent pill on the rail's left edge; High contrast adds a 1 px `fg`
 *   border on hover; `forced-colors` keeps the pill (`Highlight`) and a hover outline. The pointer is the theme's
 *   `cursor.action` (the hand); disabled controls keep the arrow.
 * - `view-host` (`data-view`), `view-host.view` (`data-view`,
 *   `data-window`), `view-host.missing`
 *
 * Sizes follow the approved proposal: a 42 px button (control + 10 px) on a
 * rail about 60 px wide, a 34 px app mark (`size.avatar`), a 16 px badge.
 */
import { HC, p } from "../../theme/selectors";
import { FOCUS_RING, initialsAvatar, TINY_TEXT, VISUALLY_HIDDEN } from "../../theme/declarations";
import { T } from "../../theme/tokens";

/** The rail button: control + 10 px (42 px in Comfortable). */
const ITEM = `calc(${T.control} + ${T.sm} + ${T.xxs})`;
/** The badge's height (16 px). */
const BADGE = `calc(${T.md} + ${T.xs})`;

/**
 * R9 tokens (`defaults/theme.kdl`): the rail button under the pointer and
 * pressed, and the pointer over clickable controls. A theme that does not
 * extend the default falls back to the raised surface and the hand.
 */
const RAIL_HOVER = "var(--nail-color-rail-hover, var(--nail-color-bg-raised))";
const RAIL_PRESSED = "var(--nail-color-rail-pressed, var(--nail-color-bg-subtle))";
export const CURSOR_ACTION = "var(--nail-cursor-action, pointer)";
/** The selected view's pill on the rail's left edge: 3 × 16 px. */
const PILL_WIDTH = "3px";
const PILL_HEIGHT = `calc(${T.md} + ${T.xs})`;
/** The account's avatar inside its button. */
const ACCOUNT_AVATAR = `calc(${T.control} - ${T.xs})`;

const ITEMS = ["nav-rail.item", "nav-rail.account"] as const;
const items = (state = "") => ITEMS.map((part) => `${p(part)}${state}`).join(", ");

const RAIL = `${p("nav-rail")} {
  display: flex; flex-direction: column; align-items: center; gap: ${T.xs};
  box-sizing: border-box; width: calc(${ITEM} + 2 * ${T.sm}); min-width: calc(${ITEM} + 2 * ${T.sm});
  min-height: 0; padding: ${T.md} 0; overflow-x: hidden; overflow-y: auto;
  font-family: ${T.fontUi}; color: ${T.muted};
  background-color: ${T.rail}; border-right: 1px solid ${T.border};
}
${p("nav-rail")}[data-labels="shown"] { width: calc(${ITEM} * 1.75); min-width: calc(${ITEM} * 1.75); }
${p("nav-rail.logo")} {
  display: grid; place-items: center; flex: 0 0 auto;
  width: ${T.avatar}; height: ${T.avatar}; margin-bottom: ${T.sm};
  border-radius: ${T.rMd}; user-select: none;
  font-family: ${T.fontDisplay}; font-size: ${T.heading}; font-weight: ${T.semibold}; line-height: 1;
  color: ${T.accentFg}; background-color: ${T.accent};
}
${items()} {
  position: relative; display: grid; place-items: center; flex: 0 0 auto;
  width: ${ITEM}; height: ${ITEM}; padding: 0;
  border: none; border-radius: ${T.rLg};
  font: inherit; color: ${T.muted}; background-color: transparent; cursor: ${CURSOR_ACTION};
  transition: background-color ${T.fast} ${T.ease}, color ${T.fast} ${T.ease};
}
${p("nav-rail.account")} { margin-top: ${T.sm}; }
${items(":hover")}, ${p("nav-rail.account")}[data-state="expanded"] { color: ${T.fg}; background-color: ${RAIL_HOVER}; }
${items(":active")} { color: ${T.muted}; background-color: ${RAIL_PRESSED}; }
${items(":focus-visible")} { ${FOCUS_RING} }
${p("nav-rail.item")}:disabled { opacity: ${T.disabled}; background-color: transparent; }
${p("nav-rail.item")}[aria-current="page"], ${p("nav-rail.item")}[data-state~="active"] {
  color: ${T.accent}; background-color: ${T.accentSoft};
}
${p("nav-rail.item")}[aria-current="page"]::before {
  content: ""; position: absolute; top: 50%; left: calc(-1 * ${T.sm});
  width: ${PILL_WIDTH}; height: ${PILL_HEIGHT}; transform: translateY(-50%);
  border-radius: ${T.pill}; background-color: ${T.accent};
}
${p("nav-rail.icon")} { width: calc(${T.icon} + ${T.xs}); height: calc(${T.icon} + ${T.xs}); }
${p("nav-rail.label")} { ${VISUALLY_HIDDEN} }
${p("nav-rail")}[data-labels="shown"] ${p("nav-rail.item")} {
  width: calc(${ITEM} * 1.5); height: auto; min-height: ${ITEM};
  grid-auto-flow: row; gap: ${T.xxs}; padding: ${T.xs} ${T.xxs};
}
${p("nav-rail")}[data-labels="shown"] ${p("nav-rail.item")}[aria-current="page"]::before { left: calc(${ITEM} * -0.125); }
${p("nav-rail")}[data-labels="shown"] ${p("nav-rail.label")} {
  position: static; width: auto; height: auto; overflow: hidden; clip-path: none;
  max-width: 100%; text-overflow: ellipsis;
  font-size: ${T.label}; font-weight: ${T.medium}; line-height: ${T.tight};
}
${p("nav-rail.badge")} {
  position: absolute; top: calc(${T.xs} + 1px); right: calc(${T.xs} + 1px);
  box-sizing: border-box; min-width: ${BADGE}; height: ${BADGE}; padding: 0 ${T.xs};
  border-radius: ${T.pill};
  font-size: ${TINY_TEXT}; font-weight: ${T.semibold}; line-height: ${BADGE};
  text-align: center; font-variant-numeric: tabular-nums;
  color: ${T.bg}; background-color: ${T.danger};
  box-shadow: 0 0 0 2px ${T.rail};
}
${p("nav-rail.spacer")} { flex: 1 1 auto; min-height: ${T.sm}; }
${p("nav-rail.separator")} {
  flex: 0 0 auto; width: calc(${ITEM} - 2 * ${T.sm}); height: 1px; margin: ${T.xs} 0;
  background-color: ${T.border};
}
${p("nav-rail.account")} > ${p("avatar")} { ${initialsAvatar(ACCOUNT_AVATAR, T.small)} }
${p("nav-rail.account")} > ${p("avatar")}[data-kind="virtual"] {
  color: ${T.fg}; background-color: ${T.raised}; box-shadow: inset 0 0 0 1px ${T.border};
}
${p("nav-rail.account.icon")} { width: ${T.icon}; height: ${T.icon}; }
${p("nav-rail.tooltip")} {
  position: fixed; z-index: 60; box-sizing: border-box; display: flex; align-items: center; gap: ${T.sm};
  max-width: calc(20 * ${T.lg}); padding: ${T.xs} ${T.sm}; pointer-events: none;
  border: 1px solid ${T.border}; border-radius: ${T.rSm}; box-shadow: ${T.overlay};
  font-family: ${T.fontUi}; font-size: ${T.small}; line-height: ${T.tight}; white-space: nowrap;
  color: ${T.fg}; background-color: ${T.bg};
}
${p("nav-rail.tooltip")}[hidden] { display: none; }
${p("nav-rail.tooltip.shortcut")} { font: inherit; color: ${T.muted}; }
${HC} ${items(":hover")}, ${HC} ${p("nav-rail.account")}[data-state="expanded"] { box-shadow: inset 0 0 0 1px ${T.fg}; }
${HC} ${p("nav-rail.account")} > ${p("avatar")}[data-kind="virtual"] { box-shadow: 0 0 0 1px ${T.fg}; }
@media (forced-colors: active) {
  ${items(":hover")} { outline: 1px solid CanvasText; outline-offset: -1px; }
  ${p("nav-rail.item")}[aria-current="page"]::before { forced-color-adjust: none; background-color: Highlight; }
  ${p("nav-rail.account")} > ${p("avatar")} { forced-color-adjust: none; color: Canvas; background-color: CanvasText; }
}`;

/**
 * Disabled controls keep the arrow (R9: the hand is for what you can
 * click), whatever cursor their part's rule names.
 */
const DISABLED_CURSOR = `[data-part]:disabled, [data-part][aria-disabled="true"] { cursor: default; }`;

/** A grid that hands its one cell's whole room to its child. */
const FILL =
  "display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); min-width: 0; min-height: 0; overflow: hidden;";

const HOST = `${p("view-host")} {
  ${FILL} background-color: ${T.canvas};
}
${p("view-host.view")} {
  ${FILL} outline: none; background-color: ${T.bg};
}
${p("view-host.view")}[hidden] { display: none; }
${p("view-host.missing")} { padding: ${T.md}; font-size: ${T.small}; color: ${T.muted}; }`;

export const SHELL_SKIN_CSS = `${RAIL}\n${HOST}\n${DISABLED_CURSOR}`;
