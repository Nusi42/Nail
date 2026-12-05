/**
 * The navigation rail (layout widget `nav-rail`, M5b WP161, ADR 0109): the
 * app mark, one button per entry of the layout's `rail` section (views,
 * actions, spacers, separators) and the account button at the bottom.
 *
 * - A navigation landmark (`nav-rail-label`); the active view's button has
 *   `aria-current="page"`.
 * - Buttons show their icon; the label is visible with `show-labels=#true`
 *   and always the accessible name, with the badge's number when there is
 *   one ("Mail, 3 unread messages").
 * - Keyboard (R9): one Tab stop — the selected view's button (roving
 *   tabindex; the first button when no view of the rail is shown); Up /
 *   Down / Home / End move between the buttons. Its own keyboard context
 *   (`global`): keys pressed on the rail never reach the hidden mail list.
 * - Tooltip (R9): the app's own `nav-rail.tooltip` right of the rail, on
 *   hover and on focus (Escape hides it), naming the button and its
 *   shortcut; screen readers get the shortcut as the button's description
 *   (`aria-describedby`) and `aria-keyshortcuts`. No `title`.
 * - The account button (R9) has the other buttons' box, states and
 *   cursor, its avatar inside: "All accounts" as a group icon on a disk,
 *   a real account as its initials in the account's colour (the folder
 *   pane's). Its menu is "you and Nail" (`accountMenu.ts`), opened by a
 *   click, Enter / Space / Right or a right-click.
 *
 * Options: `show-labels` (default `#false`), `show-logo` (default `#true`).
 */
import { useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import type { BadgeSource, JsonValue, ViewDef } from "../../api/generated";
import { useActionEnabled, useActions } from "../../actions/ActionsProvider";
import { useLabel, useT } from "../../i18n/I18nProvider";
import { useLayoutConfig } from "../../layout/LayoutContext";
import { VIEW_SHOW_ACTION, currentView, viewLabel } from "../../layout/views";
import { optionBool, type WidgetProps } from "../../layout/widgetRegistry";
import { useAccounts } from "../../state/queries";
import { useUi } from "../../state/uiStore";
import { Icon } from "../../widgets/Icon";
import { accountTags } from "../../widgets/MessageList";
import { anchorOf, usePopoverPosition, type AnchorRect } from "../../widgets/Popover";
import { initialsOf } from "../../widgets/primitives";
import { ariaShortcut, useKeyLabel } from "../menus/keyLabels";
import { useMenuButton } from "../menus/MenuButton";
import { useAbout } from "../system/queries";
import { ACCOUNT_BUTTON_PART, accountMenuItems, accountName } from "./accountMenu";
import { useBadgeCounts, type BadgeCounts } from "./badges";
import {
  actionShortcuts,
  badgeLabelId,
  badgeSources,
  badgeText,
  railEntries,
  viewShortcuts,
  type RailEntry,
} from "./model";
import { VERTICAL, moveRovingFocus } from "../../widgets/rovingFocus";

const ITEM_SELECTOR = `[data-part="nav-rail.item"]:not(:disabled), [data-part="${ACCOUNT_BUTTON_PART}"]`;

/** Up / Down / Home / End move focus between the rail's enabled buttons. */
export function onRailKeyDown(event: KeyboardEvent<HTMLElement>): void {
  moveRovingFocus(event, ITEM_SELECTOR, VERTICAL);
}

/** What the tooltip shows, and next to which button. */
interface Tip {
  /** The button it belongs to. */
  owner: HTMLElement;
  anchor: AnchorRect;
  text: string;
  shortcut: string | null;
}

/** Shows and hides the rail's tooltip. */
interface TipControl {
  show: (element: HTMLElement, text: string, shortcut: string | null) => void;
  /** Hides it: any tooltip, or (`element` given) only that button's. */
  hide: (element?: HTMLElement) => void;
}

/** The handlers that show a button's tooltip on hover and focus. */
function tipHandlers(tip: TipControl, text: string, shortcut: string | null) {
  const show = (event: { currentTarget: HTMLElement }) => {
    tip.show(event.currentTarget, text, shortcut);
  };
  // Leaving a button hides only its own tooltip: the pointer leaving one
  // button must not hide the tooltip of the one the keyboard moved to.
  const hide = (event: { currentTarget: HTMLElement }) => {
    tip.hide(event.currentTarget);
  };
  return { onPointerEnter: show, onFocus: show, onPointerLeave: hide, onBlur: hide };
}

/**
 * The rail's own tooltip: what it shows, every button also carries as its
 * name and description (`aria-describedby` names the hidden keys, not this
 * element, so nothing is read twice).
 */
function RailTooltip({ tip }: { tip: Tip | null }) {
  const ref = useRef<HTMLDivElement>(null);
  const geom = usePopoverPosition(tip?.anchor ?? null, ref, "beside");
  return (
    <div
      ref={ref}
      data-part="nav-rail.tooltip"
      data-geom={geom}
      data-state={tip === null ? undefined : "open"}
      role="tooltip"
      hidden={tip === null}
    >
      {tip !== null && (
        <>
          <span data-part="nav-rail.tooltip.text">{tip.text}</span>
          {tip.shortcut !== null && <kbd data-part="nav-rail.tooltip.shortcut">{tip.shortcut}</kbd>}
        </>
      )}
    </div>
  );
}

interface ItemText {
  /** Accessible name (label + badge). */
  name: string;
  /** The first shortcut as people read it (`null`: none). */
  shortcutText: string | null;
  shortcut: string | undefined;
}

/** Name and shortcut of a rail button. */
function useItemText(
  text: string,
  shortcuts: readonly string[],
  badge: BadgeSource | null,
  counts: BadgeCounts,
): ItemText {
  const t = useT();
  const keyLabel = useKeyLabel();
  const count = badge === null ? 0 : counts[badge];
  const name = badge !== null && count > 0 ? t(badgeLabelId(badge), { label: text, count }) : text;
  const shortcut = shortcuts[0];
  return { name, shortcut, shortcutText: shortcut === undefined ? null : keyLabel(shortcut) };
}

function Badge({ source, counts }: { source: BadgeSource | null; counts: BadgeCounts }) {
  const t = useT();
  if (source === null) return null;
  const count = counts[source];
  if (count <= 0) return null;
  const { id, args } = badgeText(count);
  return (
    <span data-part="nav-rail.badge" data-badge={source} aria-hidden="true">
      {t(id, args)}
    </span>
  );
}

/** What every rail button gets from the rail. */
interface ItemContext {
  counts: BadgeCounts;
  tip: TipControl;
  /** Whether this button is the rail's Tab stop. */
  tabStop: boolean;
  /** The id of the button's description element. */
  describedBy: string;
}

/** A rail button: its look, tooltip, Tab stop and shortcut description. */
function RailButton({
  ctx,
  text,
  icon,
  badge,
  attributes,
  onClick,
  disabled = false,
  extra,
}: {
  ctx: ItemContext;
  text: ItemText & { label: string };
  icon: string | null;
  badge: BadgeSource | null;
  attributes: Record<string, string | undefined>;
  onClick: () => void;
  disabled?: boolean;
  extra?: ReactNode;
}) {
  return (
    <>
      <button
        type="button"
        data-part="nav-rail.item"
        {...attributes}
        disabled={disabled}
        tabIndex={ctx.tabStop ? 0 : -1}
        aria-label={text.name}
        aria-keyshortcuts={text.shortcut === undefined ? undefined : ariaShortcut(text.shortcut)}
        aria-describedby={text.shortcutText === null ? undefined : ctx.describedBy}
        {...tipHandlers(ctx.tip, text.name, text.shortcutText)}
        onClick={onClick}
      >
        <Icon name={icon} part="nav-rail.icon" />
        <span data-part="nav-rail.label">{text.label}</span>
        <Badge source={badge} counts={ctx.counts} />
        {extra}
      </button>
      {text.shortcutText !== null && (
        <span id={ctx.describedBy} data-part="nav-rail.keys" hidden>
          {text.shortcutText}
        </span>
      )}
    </>
  );
}

function ViewItem({
  id,
  def,
  active,
  ctx,
}: {
  id: string;
  def: ViewDef;
  active: boolean;
  ctx: ItemContext;
}) {
  const label = useLabel();
  const layout = useLayoutConfig();
  const { dispatch } = useActions();
  const text = label(viewLabel(layout, id));
  const itemText = useItemText(text, viewShortcuts(layout, id), def.badge, ctx.counts);
  return (
    <RailButton
      ctx={ctx}
      text={{ ...itemText, label: text }}
      icon={def.icon}
      badge={def.badge}
      attributes={{
        "data-view": id,
        "data-state": active ? "active" : undefined,
        "aria-current": active ? "page" : undefined,
      }}
      onClick={() => void dispatch(VIEW_SHOW_ACTION, [id])}
    />
  );
}

function ActionItem({
  action,
  args,
  labelOverride,
  iconOverride,
  badge,
  ctx,
}: {
  action: string;
  args: JsonValue[];
  labelOverride: string | null;
  iconOverride: string | null;
  badge: BadgeSource | null;
  ctx: ItemContext;
}) {
  const label = useLabel();
  const layout = useLayoutConfig();
  const { dispatch } = useActions();
  const enabled = useActionEnabled(action, args);
  const def = Object.hasOwn(layout.actions, action) ? layout.actions[action] : undefined;
  const text = label(labelOverride ?? def?.label ?? action);
  const itemText = useItemText(text, actionShortcuts(layout, action, args), badge, ctx.counts);
  return (
    <RailButton
      ctx={ctx}
      text={{ ...itemText, label: text }}
      icon={iconOverride ?? def?.icon ?? null}
      badge={badge}
      attributes={{ "data-action": action, "data-state": enabled ? undefined : "disabled" }}
      disabled={!enabled}
      onClick={() => void dispatch(action, args)}
    />
  );
}

/**
 * The account at the bottom of the rail: the account the mail view shows —
 * "All accounts" (or another virtual account) by its name and a group
 * icon, the same account the menu marks — or the first real one while
 * none is chosen. A button with the other items' box (R9): it opens the
 * menu of accounts and Nail (`accountMenuItems`) beside it.
 */
function RailAccount({ tip, tabStop }: { tip: TipControl; tabStop: boolean }) {
  const t = useT();
  const accounts = useAccounts();
  const activeId = useUi((s) => s.activeAccountId);
  const layout = useLayoutConfig();
  const { dispatch, isEnabled } = useActions();
  // The menu's "Check for updates" needs to know whether this is the desktop app.
  useAbout();
  // Beside the rail, its top at the button's (the menu moves up to fit).
  const { open, buttonProps, menu } = useMenuButton((button) => {
    const rect = button.getBoundingClientRect();
    return { x: rect.right, y: rect.top };
  }, "ArrowRight");
  const all = accounts.data ?? [];
  const real = all.filter((a) => a.kind !== "virtual");
  const account = all.find((a) => a.id === activeId) ?? real[0];
  if (account === undefined) return null;
  const allAccounts = t("shell-account-menu-all");
  const shown = accountName(account, allAccounts);
  const name = t("shell-rail-account", { name: shown });
  const host = {
    allAccounts,
    run: (action: string, args: JsonValue[]) => void dispatch(action, args),
    isEnabled,
  };
  const slot = accountTags(all).get(account.id)?.slot;
  return (
    <>
      <button
        {...buttonProps}
        type="button"
        data-part={ACCOUNT_BUTTON_PART}
        tabIndex={tabStop ? 0 : -1}
        aria-label={name}
        {...tipHandlers(tip, name, null)}
        // The menu opens where the tooltip would be: it hides the tooltip.
        onClick={(event) => {
          tip.hide();
          buttonProps.onClick(event);
        }}
        onKeyDown={(event) => {
          tip.hide();
          buttonProps.onKeyDown(event);
        }}
        onContextMenu={(event) => {
          // Its own menu, not the rail's.
          event.preventDefault();
          tip.hide();
          if (!open) buttonProps.onClick(event);
        }}
      >
        {account.kind === "virtual" ? (
          <span data-part="avatar" data-kind="virtual" aria-hidden="true">
            <Icon name="users" part="nav-rail.account.icon" />
          </span>
        ) : (
          <span data-part="avatar" data-kind="account" data-color={slot} aria-hidden="true">
            {initialsOf(account.name, account.email)}
          </span>
        )}
      </button>
      {menu(accountMenuItems(layout, all, account.id, host), t("shell-account-menu"))}
    </>
  );
}

/** The key of a rail entry (React key and Tab-stop id). */
function entryKey(entry: RailEntry, index: number): string {
  return entry.type === "view" ? `view:${entry.id}` : `${entry.type}:${String(index)}`;
}

/** The Tab stop: the shown view's button, else the first button (`null`: the account button). */
function tabStopOf(entries: readonly RailEntry[], active: string | null): string | null {
  let first: string | null = null;
  for (const [index, entry] of entries.entries()) {
    if (entry.type === "view" && entry.id === active) return entryKey(entry, index);
    if (first === null && (entry.type === "view" || entry.type === "action")) {
      first = entryKey(entry, index);
    }
  }
  return first;
}

/** Widget `nav-rail`. */
export function NavRail({ node }: WidgetProps) {
  const t = useT();
  const layout = useLayoutConfig();
  const active = useUi((s) => currentView(layout, s.activeView));
  const entries = railEntries(layout);
  const counts = useBadgeCounts(badgeSources(entries));
  const showLabels = optionBool(node, "show-labels", false);
  const base = useId();
  const [tip, setTip] = useState<Tip | null>(null);
  const tipControl: TipControl = {
    show: (element, text, shortcut) => {
      setTip({ owner: element, anchor: anchorOf(element), text, shortcut });
    },
    hide: (element) => {
      setTip((shown) => (element === undefined || shown?.owner === element ? null : shown));
    },
  };
  const tabStop = tabStopOf(entries, active);
  const ctxOf = (key: string): ItemContext => ({
    counts,
    tip: tipControl,
    tabStop: key === tabStop,
    describedBy: `${base}-keys-${key}`,
  });
  return (
    // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- arrow keys move between the rail's buttons (roving focus); Escape hides the tooltip.
    <nav
      data-part="nav-rail"
      data-node-id={node.id ?? undefined}
      data-labels={showLabels ? "shown" : "hidden"}
      data-key-context="global"
      aria-label={t("nav-rail-label")}
      onKeyDown={(event) => {
        if (event.key === "Escape" && tip !== null) setTip(null);
        onRailKeyDown(event);
      }}
    >
      {optionBool(node, "show-logo", true) && (
        <span data-part="nav-rail.logo" aria-hidden="true">
          {t("shell-rail-logo")}
        </span>
      )}
      {entries.map((entry, i) => {
        const key = entryKey(entry, i);
        switch (entry.type) {
          case "view":
            return (
              <ViewItem
                key={key}
                id={entry.id}
                def={entry.def}
                active={entry.id === active}
                ctx={ctxOf(key)}
              />
            );
          case "action":
            return (
              <ActionItem
                key={key}
                action={entry.action}
                args={entry.args}
                labelOverride={entry.label}
                iconOverride={entry.icon}
                badge={entry.badge}
                ctx={ctxOf(key)}
              />
            );
          case "spacer":
            return <span key={key} data-part="nav-rail.spacer" aria-hidden="true" />;
          case "separator":
            return <span key={key} data-part="nav-rail.separator" role="separator" />;
        }
      })}
      <RailAccount tip={tipControl} tabStop={tabStop === null} />
      <RailTooltip tip={tip} />
    </nav>
  );
}
