//! The resolved layout: the output of `nail-config` for `layout.kdl`, and the
//! input of the UI's layout engine.
//!
//! # Labels
//!
//! Every `label` in the layout is either literal text or a Fluent message
//! reference written `@<id>`, e.g. `"@mail.action.reply"`. The UI looks the id
//! up in the Fluent catalogs with dots replaced by hyphens
//! (`mail-action-reply`), because Fluent identifiers cannot contain dots.
//! See [`label_message_id`].
//!
//! # Actions
//!
//! Toolbars, menus and key bindings all refer to actions by id
//! (`mail.reply`, `view.toggle`, `plugin.<id>.<name>`), optionally with
//! arguments (`view.toggle "reader"` → `action: "view.toggle", args: ["reader"]`).
//! The layout's [`ResolvedLayout::actions`] table carries display metadata
//! (label, icon) for every action the layout uses, and may define aliases.
//!
//! # Breakpoints
//!
//! Each window has an ordered list of [`Breakpoint`]s. The renderer uses the
//! first breakpoint whose (inclusive) width range contains the current window
//! width; a breakpoint without bounds always matches.
//!
//! # Views, the rail and the settings page (M5b, ADR 0109)
//!
//! [`ResolvedLayout::views`] names the top-level views (Mail, Calendar,
//! Contacts, Tasks, Settings): each shows one window tree
//! ([`ViewDef::window`]) inside the `view-host` widget, and
//! [`ResolvedLayout::rail`] arranges them (plus action buttons such as the
//! confirmations) on the `nav-rail` widget. Without a `view-host` in the
//! layout, switching to a view opens its window instead.
//! [`ResolvedLayout::settings`] is the grouped settings page the
//! `settings-page` widget renders: groups → sections → a node tree each.
//!
//! # Toolbar overflow (M5b)
//!
//! Toolbar action items carry an optional `rank` and `display`
//! ([`ToolbarItem::Action`]); a toolbar may hold one [`ToolbarItem::More`]
//! menu, and [`ResolvedLayout::toolbar_settings`] says per toolbar whether
//! actions that cannot run are hidden and whether items that do not fit
//! move into "More" (in [`crate::views::overflow_order`]).

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use super::SourceLocation;

/// Returns the Fluent message id for a label written as `@id`, or `None` for
/// literal text. Dots become hyphens: `"@mail.action.reply"` →
/// `Some("mail-action-reply")`.
pub fn label_message_id(label: &str) -> Option<String> {
    label.strip_prefix('@').map(|id| id.replace('.', "-"))
}

/// Direction in which a [`LayoutNode::Split`] arranges its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Orientation {
    /// Children side by side, left to right (dividers are vertical lines).
    #[default]
    Horizontal,
    /// Children top to bottom (dividers are horizontal lines).
    Vertical,
}

wire_names!(Orientation {
    Horizontal = "horizontal",
    Vertical = "vertical",
});

/// A node of a window tree: a container or a widget.
///
/// Serialized with a `type` tag: `"split"`, `"stack"`, `"tabs"` or `"widget"`.
/// Further containers from the design (`grid`, `dock`, `scroll`, `overlay`)
/// will be added as new variants. Every node carries an optional `id` (stable
/// handle for write-back, `view.toggle` and the inspector) and an optional
/// `label` (tab title and accessible name).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum LayoutNode {
    /// Resizable panes in one direction.
    Split {
        /// Optional stable node id.
        #[serde(default)]
        id: Option<String>,
        /// Optional label (see the module docs for `@id` labels).
        #[serde(default)]
        label: Option<String>,
        /// Arrangement direction.
        #[serde(default)]
        orientation: Orientation,
        /// Initial size of each child as a CSS track size (`"240px"`, `"1fr"`,
        /// `"30%"`). Empty means equal sizes; otherwise one entry per child.
        #[serde(default)]
        sizes: Vec<String>,
        /// Minimum size per child (`null` = none). Empty or one entry per child.
        #[serde(default)]
        min_sizes: Vec<Option<String>>,
        /// Maximum size per child (`null` = none). Empty or one entry per child.
        #[serde(default)]
        max_sizes: Vec<Option<String>>,
        /// Whether each child can be collapsed. Empty or one entry per child.
        #[serde(default)]
        collapsible: Vec<bool>,
        /// Whether the user can drag the dividers.
        #[serde(default = "default_true")]
        resizable: bool,
        /// Hidden (M5d, `hidden=#true`): the renderer skips the node and
        /// its subtree; the layout editor shows it with a "show" eye.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[ts(as = "Option<bool>", optional)]
        hidden: bool,
        /// Child nodes, in order.
        children: Vec<LayoutNode>,
    },
    /// Children stacked top to bottom, without dividers.
    Stack {
        /// Optional stable node id.
        #[serde(default)]
        id: Option<String>,
        /// Optional label.
        #[serde(default)]
        label: Option<String>,
        /// Height of each child as a CSS track size (`"auto"` = natural
        /// height, `"1fr"` = share of the remaining space). Empty means the
        /// renderer's default per child: `"auto"` for bar-like widgets
        /// (`toolbar`, `status-bar`, `account-switcher`, `text`), `"1fr"` for
        /// everything else. Otherwise one entry per child.
        #[serde(default)]
        sizes: Vec<String>,
        /// Hidden (M5d, `hidden=#true`): the renderer skips the node and
        /// its subtree; the layout editor shows it with a "show" eye.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[ts(as = "Option<bool>", optional)]
        hidden: bool,
        /// Child nodes, top to bottom.
        children: Vec<LayoutNode>,
    },
    /// One child visible at a time, with a tab strip. Tab titles come from the
    /// children's `label`s (falling back to the widget kind's default label).
    Tabs {
        /// Optional stable node id.
        #[serde(default)]
        id: Option<String>,
        /// Optional label.
        #[serde(default)]
        label: Option<String>,
        /// Index of the initially active child.
        #[serde(default)]
        active: u32,
        /// Hidden (M5d, `hidden=#true`): the renderer skips the node and
        /// its subtree; the layout editor shows it with a "show" eye.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[ts(as = "Option<bool>", optional)]
        hidden: bool,
        /// Child nodes, one per tab.
        children: Vec<LayoutNode>,
    },
    /// A leaf widget from the widget registry.
    Widget {
        /// Optional stable node id.
        #[serde(default)]
        id: Option<String>,
        /// Optional label.
        #[serde(default)]
        label: Option<String>,
        /// Widget kind, e.g. `"folder-tree"`, `"message-list"`,
        /// `"message-view"`, `"account-switcher"`, `"toolbar"`, `"status-bar"`,
        /// `"text"`, `"spacer"`, or a plug-in widget `plugin.<id>.<name>`.
        kind: String,
        /// Typed options of the widget kind, as given in the file (e.g.
        /// `{"show-unread": true}` for `folder-tree`, `{"toolbar": "reader"}`
        /// for `toolbar`, `{"headers": "from to cc date"}` for
        /// `message-view`). Keys are kebab-case as in KDL. Validated by
        /// `nail-config` against the widget's option schema.
        #[serde(default)]
        options: serde_json::Map<String, Value>,
        /// Row templates (message-list rows, header lines), in the template
        /// language: `{from.name}`, `{date | relative}`, `{tags | chips}`, …
        #[serde(default)]
        rows: Vec<String>,
        /// Where the widget was placed, for the inspector.
        #[serde(default)]
        source: Option<SourceLocation>,
        /// Hidden (M5d, `hidden=#true`): the renderer skips the node and
        /// its subtree; the layout editor shows it with a "show" eye.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        #[ts(as = "Option<bool>", optional)]
        hidden: bool,
    },
}

fn default_true() -> bool {
    true
}

impl LayoutNode {
    /// The node's children (empty for widgets).
    pub fn children(&self) -> &[LayoutNode] {
        match self {
            Self::Split { children, .. }
            | Self::Stack { children, .. }
            | Self::Tabs { children, .. } => children,
            Self::Widget { .. } => &[],
        }
    }

    /// Whether the node is hidden (`hidden=#true`, M5d).
    pub fn is_hidden(&self) -> bool {
        match self {
            Self::Split { hidden, .. }
            | Self::Stack { hidden, .. }
            | Self::Tabs { hidden, .. }
            | Self::Widget { hidden, .. } => *hidden,
        }
    }

    /// The node at `path` (child indexes) below this one; `None` when a
    /// step does not exist.
    pub fn at_path(&self, path: &[u32]) -> Option<&LayoutNode> {
        path.iter().try_fold(self, |node, &index| {
            node.children().get(usize::try_from(index).ok()?)
        })
    }

    /// The node's optional id.
    pub fn id(&self) -> Option<&str> {
        match self {
            Self::Split { id, .. }
            | Self::Stack { id, .. }
            | Self::Tabs { id, .. }
            | Self::Widget { id, .. } => id.as_deref(),
        }
    }

    /// Visits this node and all descendants depth-first, parents first.
    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a LayoutNode)) {
        f(self);
        for child in self.children() {
            child.walk(f);
        }
    }
}

/// One alternative window tree for a range of window widths.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Breakpoint {
    /// Minimum window width in CSS pixels (inclusive), `null` = no minimum.
    #[serde(default)]
    pub min_width: Option<u32>,
    /// Maximum window width in CSS pixels (inclusive), `null` = no maximum.
    #[serde(default)]
    pub max_width: Option<u32>,
    /// The window tree for this range.
    pub root: LayoutNode,
}

impl Breakpoint {
    /// Whether the breakpoint applies to a window of the given width.
    pub fn matches(&self, width: u32) -> bool {
        self.min_width.is_none_or(|min| width >= min)
            && self.max_width.is_none_or(|max| width <= max)
    }
}

/// Display metadata for an action, and optionally an alias definition.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct ActionDef {
    /// Label (literal or `@message.id`), `null` = the built-in default label.
    pub label: Option<String>,
    /// Icon name: a Lucide name (`"reply-all"`) or one of the theme's
    /// `icons` (see [`crate::icons`]); `null` = no icon.
    pub icon: Option<String>,
    /// For user-defined aliases: the action this one invokes, e.g.
    /// `"nav.goto-folder"`. `null` for built-in and plug-in actions.
    pub alias_of: Option<String>,
    /// Arguments passed to [`Self::alias_of`].
    pub args: Vec<Value>,
}

/// A key binding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct KeyBinding {
    /// Context in which the binding is active: `"global"`, `"list"`,
    /// `"reader"`, `"composer"`, `"calendar"`, …
    #[serde(default = "default_context")]
    pub context: String,
    /// Key sequence. Chords join keys with `+` (`"ctrl+shift+m"`); sequences
    /// separate steps with a space (`"g i"`). Key names follow
    /// `KeyboardEvent.key`, lowercased (`"j"`, `"enter"`, `"arrowdown"`).
    pub key: String,
    /// Action id.
    pub action: String,
    /// Action arguments.
    #[serde(default)]
    pub args: Vec<Value>,
}

fn default_context() -> String {
    "global".to_owned()
}

/// How a toolbar button shows its action (M5b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum ItemDisplay {
    /// Only the icon (the label is the tooltip and accessible name).
    Icon,
    /// Only the label.
    Label,
    /// Icon and label.
    IconLabel,
}

impl ItemDisplay {
    /// Every variant.
    pub const ALL: &'static [ItemDisplay] = &[Self::Icon, Self::Label, Self::IconLabel];

    /// The wire / KDL name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Icon => "icon",
            Self::Label => "label",
            Self::IconLabel => "icon-label",
        }
    }

    /// The variant with this name.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|d| d.as_str() == text)
    }
}

/// What a toolbar button or menu item runs and how it shows
/// ([`ToolbarItem::Action`], [`MenuItem::Action`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ActionItem {
    /// Action id.
    pub action: String,
    /// Action arguments.
    #[serde(default)]
    pub args: Vec<Value>,
    /// Label override, `null` = the action's label.
    #[serde(default)]
    pub label: Option<String>,
    /// Icon override (a Lucide name or a theme icon, [`crate::icons`]),
    /// `null` = the action's icon.
    #[serde(default)]
    pub icon: Option<String>,
}

impl ActionItem {
    /// The action without arguments or overrides.
    pub fn new(action: impl Into<String>) -> Self {
        Self {
            action: action.into(),
            args: Vec::new(),
            label: None,
            icon: None,
        }
    }
}

/// An entry of a toolbar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ToolbarItem {
    /// A button invoking an action.
    Action {
        /// The action and its overrides (on the wire beside `rank` /
        /// `display`).
        #[serde(flatten)]
        item: ActionItem,
        /// Overflow rank (M5b): when the bar is too narrow, items move into
        /// "More" highest rank first (`rank=1` stays longest); unranked
        /// items go before every ranked one, from the end of the bar
        /// ([`crate::views::overflow_order`]). Absent = unranked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        rank: Option<u32>,
        /// Icon, label or both (M5b). Absent = the renderer's default (icon
        /// and label).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        display: Option<ItemDisplay>,
    },
    /// The "More" menu button (M5b): its own entries, followed by the
    /// items that do not fit the bar. A toolbar has at most one; an
    /// overflowing toolbar ([`ToolbarOverflow::More`]) without one gets one
    /// at the end.
    More {
        /// Label override, `null` = `@toolbar.more` ("More").
        #[serde(default)]
        label: Option<String>,
        /// Icon override, `null` = `ellipsis`.
        #[serde(default)]
        icon: Option<String>,
        /// The menu's own entries (headers, actions, separators, submenus).
        #[serde(default)]
        items: Vec<MenuItem>,
    },
    /// Flexible space pushing the following items to the end.
    Spacer,
    /// A visual separator.
    Separator,
}

/// Every action id that key bindings, toolbars (with their "More" menus),
/// menus (with submenus) and rail items name, in that order, repeats kept:
/// the actions a layout must define.
pub fn used_actions<'a>(
    keys: &'a [KeyBinding],
    toolbars: impl IntoIterator<Item = &'a Vec<ToolbarItem>>,
    menus: impl IntoIterator<Item = &'a Vec<MenuItem>>,
    rail: &'a [RailItem],
) -> Vec<&'a str> {
    fn menu_actions<'a>(items: &'a [MenuItem], out: &mut Vec<&'a str>) {
        for item in items {
            match item {
                MenuItem::Action(item) => out.push(&item.action),
                MenuItem::Submenu { items, .. } => menu_actions(items, out),
                // A slot is filled at run time and a hidden action need not
                // be defined (R10): neither names an action of the layout.
                MenuItem::Separator
                | MenuItem::Header { .. }
                | MenuItem::Slot { .. }
                | MenuItem::Hide(_) => {}
            }
        }
    }
    let mut used: Vec<&str> = keys.iter().map(|k| k.action.as_str()).collect();
    for items in toolbars {
        for item in items {
            match item {
                ToolbarItem::Action { item, .. } => used.push(&item.action),
                ToolbarItem::More { items, .. } => menu_actions(items, &mut used),
                ToolbarItem::Spacer | ToolbarItem::Separator => {}
            }
        }
    }
    for items in menus {
        menu_actions(items, &mut used);
    }
    for item in rail {
        if let RailItem::Action { action, .. } = item {
            used.push(action);
        }
    }
    used
}

impl ToolbarItem {
    /// A plain action item (no overrides, rank or display).
    pub fn action(action: impl Into<String>) -> Self {
        Self::Action {
            item: ActionItem::new(action),
            rank: None,
            display: None,
        }
    }
}

/// What a toolbar does when its items do not fit (M5b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum ToolbarOverflow {
    /// Items that do not fit move into the "More" menu, by rank.
    #[default]
    More,
    /// Items wrap onto further lines (the pre-M5b behaviour).
    Wrap,
}

impl ToolbarOverflow {
    /// Every variant.
    pub const ALL: &'static [ToolbarOverflow] = &[Self::More, Self::Wrap];

    /// The wire / KDL name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::More => "more",
            Self::Wrap => "wrap",
        }
    }

    /// The variant with this name.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|o| o.as_str() == text)
    }
}

/// Per-toolbar settings (M5b): `toolbar "<name>" hide-disabled=#true
/// overflow="more"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct ToolbarSettings {
    /// Actions that cannot run now are hidden (not shown disabled), in the
    /// "More" menu too.
    pub hide_disabled: bool,
    /// Overflow behaviour.
    pub overflow: ToolbarOverflow,
}

/// An entry of a menu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum MenuItem {
    /// An item invoking an action.
    Action(ActionItem),
    /// A separator line.
    Separator,
    /// A nested menu.
    Submenu {
        /// Submenu label.
        label: String,
        /// Submenu entries.
        items: Vec<MenuItem>,
    },
    /// A group heading (M5b; not selectable), e.g. "Message" or "Turn into"
    /// in the reader's "More" menu.
    Header {
        /// Heading label (literal or `@message.id`).
        label: String,
    },
    /// A place the UI fills at run time (R10, ADR 0264): `slot "plugins"`
    /// holds the commands of the enabled plug-ins whose manifest names this
    /// menu ([`crate::menus::MENU_SLOTS`]). Only in `menu` nodes, never in a
    /// toolbar's "More" menu.
    Slot {
        /// The slot's name ([`crate::menus::MENU_SLOTS`]).
        name: String,
    },
    /// `hide "<action> <args>…"` (R10, ADR 0264): the menu leaves out every
    /// entry this reference matches ([`MenuItemRef::matches`]), plug-in
    /// entries of its slots included. Its position does not matter. Only in
    /// `menu` nodes.
    Hide(MenuItemRef),
}

/// An action item named by its action and arguments (R10, ADR 0264): what
/// `hide` and `move` in a menu refer to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MenuItemRef {
    /// Action id, e.g. `"mail.forward"` or `"plugin.example.translate"`.
    pub action: String,
    /// Action arguments; empty matches the action with any arguments.
    #[serde(default)]
    pub args: Vec<Value>,
}

impl MenuItemRef {
    /// The action with any arguments.
    pub fn new(action: impl Into<String>) -> Self {
        Self {
            action: action.into(),
            args: Vec::new(),
        }
    }

    /// Whether an item of `action` with `args` is meant: the same action,
    /// and the same arguments unless this reference names none.
    pub fn matches(&self, action: &str, args: &[Value]) -> bool {
        self.action == action && (self.args.is_empty() || self.args == args)
    }
}

/// A sparse change of a default menu (R10, ADR 0264): `menu "<name>"
/// extends="default" { hide …; move … }` in a layout file that extends the
/// default layout. The menu stays the default's, so later changes of the
/// default still arrive; only these differences are applied to it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
pub struct MenuChanges {
    /// Entries to leave out (`hide "<action> <args>…"`).
    #[serde(default)]
    pub hide: Vec<MenuItemRef>,
    /// Entries moved, applied in order (`move "<action>" before="<action>"`
    /// or `after="<action>"`).
    #[serde(default)]
    pub moves: Vec<MenuMove>,
}

impl MenuChanges {
    /// Whether nothing differs from the default menu.
    pub fn is_empty(&self) -> bool {
        self.hide.is_empty() && self.moves.is_empty()
    }
}

/// One `move` of [`MenuChanges`]: the first item `item` matches is taken
/// out and put directly before or after the first item the anchor matches,
/// wherever that is (inside a submenu too). A move whose item or anchor the
/// menu does not have is skipped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MenuMove {
    /// The item moved.
    pub item: MenuItemRef,
    /// Where it goes.
    pub to: MenuAnchor,
}

/// Where a [`MenuMove`] puts its item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum MenuAnchor {
    /// Directly before this item (`before="…"`).
    Before(MenuItemRef),
    /// Directly after this item (`after="…"`).
    After(MenuItemRef),
}

/// Where a badge on the rail takes its number from (M5b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum BadgeSource {
    /// Unread messages in the inboxes of every account (the unified inbox).
    Unread,
    /// Changes by agents / plug-ins waiting for a confirmation.
    Confirmations,
}

impl BadgeSource {
    /// Every variant.
    pub const ALL: &'static [BadgeSource] = &[Self::Unread, Self::Confirmations];

    /// The wire / KDL name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unread => "unread",
            Self::Confirmations => "confirmations",
        }
    }

    /// The variant with this name.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|b| b.as_str() == text)
    }
}

/// A top-level view (M5b): `views { view "calendar" label=… icon=…
/// window="calendar" badge=… }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ViewDef {
    /// Label (literal or `@message.id`), `null` = `@view.<id>`.
    #[serde(default)]
    pub label: Option<String>,
    /// Lucide icon name, `null` = none.
    #[serde(default)]
    pub icon: Option<String>,
    /// The window (`window "<name>"`) whose tree the view shows.
    pub window: String,
    /// Badge on the view's rail button, `null` = none.
    #[serde(default)]
    pub badge: Option<BadgeSource>,
}

/// An entry of the navigation rail (M5b): `rail { view "mail"; spacer;
/// item "agents.open-center" badge="confirmations"; view "settings" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum RailItem {
    /// A button switching to a view ([`ResolvedLayout::views`]).
    View {
        /// The view id.
        view: String,
    },
    /// A button invoking an action.
    Action {
        /// Action id.
        action: String,
        /// Action arguments.
        #[serde(default)]
        args: Vec<Value>,
        /// Label override, `null` = the action's label.
        #[serde(default)]
        label: Option<String>,
        /// Icon override, `null` = the action's icon.
        #[serde(default)]
        icon: Option<String>,
        /// Badge, `null` = none.
        #[serde(default)]
        badge: Option<BadgeSource>,
    },
    /// Flexible space pushing the following items to the bottom.
    Spacer,
    /// A visual separator.
    Separator,
}

/// One section of the settings page (M5b): a navigation entry and the node
/// tree shown when it is selected.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SettingsSection {
    /// Stable id (kebab-case, unique on the page), e.g. `"accounts"`.
    pub id: String,
    /// Label (literal or `@message.id`), `null` = `@settings.section.<id>`.
    #[serde(default)]
    pub label: Option<String>,
    /// Lucide icon name, `null` = none.
    #[serde(default)]
    pub icon: Option<String>,
    /// Extra search words (literal or `@message.id`), `null` = none.
    #[serde(default)]
    pub keywords: Option<String>,
    /// The content: the section's node, or a `stack` (every child `auto`)
    /// of its nodes when it has several.
    pub root: LayoutNode,
}

/// A group of the settings page (M5b): General, Look & feel, Security,
/// Extensions in the default layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SettingsGroup {
    /// Stable id (kebab-case, unique on the page), e.g. `"look-and-feel"`.
    pub id: String,
    /// Label (literal or `@message.id`), `null` = `@settings.group.<id>`.
    #[serde(default)]
    pub label: Option<String>,
    /// The group's sections, in navigation order.
    pub sections: Vec<SettingsSection>,
}

/// A node of a layout preset's arrangement (M5d, ADR 0131): containers
/// and references to panes of the window by node id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PresetNode {
    /// A split (`split "horizontal|vertical" sizes="…" { … }`).
    Split {
        /// Arrangement direction.
        #[serde(default)]
        orientation: Orientation,
        /// One CSS track size per child; empty = equal sizes.
        #[serde(default)]
        sizes: Vec<String>,
        /// Children.
        children: Vec<PresetNode>,
    },
    /// A stack (`stack sizes="…" { … }`).
    Stack {
        /// One CSS track size per child; empty = the renderer's defaults.
        #[serde(default)]
        sizes: Vec<String>,
        /// Children.
        children: Vec<PresetNode>,
    },
    /// Tabs (`tabs { … }`), the first child active.
    Tabs {
        /// Children.
        children: Vec<PresetNode>,
    },
    /// A pane of the window, by node id (`pane "<id>"`).
    Pane {
        /// The node id, e.g. `reader`.
        id: String,
    },
}

impl PresetNode {
    /// The pane ids in this arrangement, depth-first.
    pub fn pane_ids(&self) -> Vec<&str> {
        let mut ids = Vec::new();
        self.collect_panes(&mut ids);
        ids
    }

    fn collect_panes<'a>(&'a self, ids: &mut Vec<&'a str>) {
        match self {
            Self::Split { children, .. }
            | Self::Stack { children, .. }
            | Self::Tabs { children } => {
                for child in children {
                    child.collect_panes(ids);
                }
            }
            Self::Pane { id } => ids.push(id),
        }
    }
}

/// A layout preset (M5d, ADR 0131): `presets { preset "<id>" window="mail"
/// label=… icon=… { <arrangement> } }`, applied with
/// [`crate::LayoutPatch::ApplyPreset`] (the layout editor's "Three panes",
/// "Reader below", "Wide reader", "Focus").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LayoutPreset {
    /// Kebab-case id, unique in the layout.
    pub id: String,
    /// The window it arranges.
    pub window: String,
    /// Label (`@id` labels as elsewhere), `null` = `layout-preset-<id>`.
    #[serde(default)]
    pub label: Option<String>,
    /// Icon (a Lucide name), `null` = none.
    #[serde(default)]
    pub icon: Option<String>,
    /// The arrangement: one root node.
    pub root: PresetNode,
}

/// A fully resolved layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ResolvedLayout {
    /// Layout name from `layout "<name>"`.
    pub name: String,
    /// Window trees by window type (`"main"`, `"composer"`, `"message"`,
    /// `"mobile"`, …): an ordered list of breakpoints, first match wins.
    pub windows: IndexMap<String, Vec<Breakpoint>>,
    /// Action metadata and aliases by action id.
    #[serde(default)]
    pub actions: IndexMap<String, ActionDef>,
    /// Key bindings in source order (later bindings win on conflicts).
    #[serde(default)]
    pub keys: Vec<KeyBinding>,
    /// Toolbars by name (referenced by `toolbar` widgets via their
    /// `toolbar` option), e.g. `"reader"`.
    #[serde(default)]
    pub toolbars: IndexMap<String, Vec<ToolbarItem>>,
    /// Menus by name: `"app"` for the application menu, `"context:<part>"`
    /// for the context menu of a part (e.g. `"context:message-list.row"`).
    #[serde(default)]
    pub menus: IndexMap<String, Vec<MenuItem>>,
    /// Settings of every toolbar in [`Self::toolbars`] (M5b; defaults for
    /// toolbars that set nothing).
    #[serde(default)]
    pub toolbar_settings: IndexMap<String, ToolbarSettings>,
    /// The top-level views by id, in definition order (M5b).
    #[serde(default)]
    pub views: IndexMap<String, ViewDef>,
    /// The view shown at start (`views default="mail"`), `null` = the first
    /// view.
    #[serde(default)]
    pub default_view: Option<String>,
    /// The navigation rail's entries (M5b), top to bottom.
    #[serde(default)]
    pub rail: Vec<RailItem>,
    /// The settings page (M5b): groups of sections.
    #[serde(default)]
    pub settings: Vec<SettingsGroup>,
    /// The window-model properties of `window` nodes (M5c, ADR 0116:
    /// `size=`, `min-size=`, `modal=`, `resizable=`, `pop-out=`,
    /// `instances=`) by window name; only windows that set one.
    #[serde(default)]
    pub window_frames: IndexMap<String, crate::windows::WindowFrame>,
    /// The layout presets (M5d, ADR 0131), in definition order.
    #[serde(default)]
    pub presets: Vec<LayoutPreset>,
}

impl ResolvedLayout {
    /// The view shown at start: [`Self::default_view`], else the first
    /// view; `None` without views.
    pub fn start_view(&self) -> Option<&str> {
        self.default_view
            .as_deref()
            .filter(|id| self.views.contains_key(*id))
            .or_else(|| self.views.keys().next().map(String::as_str))
    }

    /// The window model of a window kind: `base` (the defaults or the
    /// feature's registration) with the layout's `window` properties over
    /// it (M5c).
    pub fn window_spec(
        &self,
        kind: &str,
        base: crate::windows::WindowSpec,
    ) -> crate::windows::WindowSpec {
        match self.window_frames.get(kind) {
            Some(frame) => base.with_frame(frame),
            None => base.normalized(),
        }
    }

    /// The settings section with this id.
    pub fn settings_section(&self, id: &str) -> Option<&SettingsSection> {
        self.settings
            .iter()
            .flat_map(|g| g.sections.iter())
            .find(|s| s.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn label_ids() {
        assert_eq!(
            label_message_id("@mail.action.reply").as_deref(),
            Some("mail-action-reply")
        );
        assert_eq!(label_message_id("Reply"), None);
    }

    #[test]
    fn breakpoint_ranges_are_inclusive() {
        let widget = LayoutNode::Widget {
            id: None,
            label: None,
            kind: "spacer".into(),
            options: serde_json::Map::new(),
            rows: vec![],
            source: None,
            hidden: false,
        };
        let bp = Breakpoint {
            min_width: Some(900),
            max_width: None,
            root: widget.clone(),
        };
        assert!(bp.matches(900) && bp.matches(5000) && !bp.matches(899));
        let bp = Breakpoint {
            min_width: None,
            max_width: Some(899),
            root: widget,
        };
        assert!(bp.matches(0) && bp.matches(899) && !bp.matches(900));
    }

    #[test]
    fn layout_node_is_tagged_and_defaults_apply() {
        let node: LayoutNode = serde_json::from_value(json!({
            "type": "split",
            "children": [
                {"type": "widget", "kind": "folder-tree", "options": {"show-unread": true}},
                {"type": "tabs", "children": [{"type": "widget", "kind": "message-list"}]}
            ]
        }))
        .unwrap();
        let LayoutNode::Split {
            orientation,
            resizable,
            children,
            ..
        } = &node
        else {
            panic!("expected split");
        };
        assert_eq!(*orientation, Orientation::Horizontal);
        assert!(*resizable);
        assert_eq!(children.len(), 2);
        let mut kinds = Vec::new();
        node.walk(&mut |n| {
            if let LayoutNode::Widget { kind, .. } = n {
                kinds.push(kind.as_str());
            }
        });
        assert_eq!(kinds, ["folder-tree", "message-list"]);
    }

    #[test]
    fn hidden_nodes_and_paths_m5d() {
        let node: LayoutNode = serde_json::from_value(json!({
            "type": "split",
            "children": [
                {"type": "widget", "kind": "folder-tree", "hidden": true},
                {"type": "stack", "children": [{"type": "widget", "kind": "message-list"}]}
            ]
        }))
        .unwrap();
        assert!(!node.is_hidden());
        let first = node.at_path(&[0]).unwrap();
        assert!(first.is_hidden());
        assert!(
            matches!(node.at_path(&[1, 0]), Some(LayoutNode::Widget { kind, .. }) if kind == "message-list")
        );
        assert!(node.at_path(&[1, 1]).is_none());
        assert!(
            node.at_path(&[])
                .is_some_and(|n| std::ptr::eq(n, &raw const node))
        );
        // `hidden` is left out when false.
        let json = serde_json::to_value(&node).unwrap();
        assert!(json.get("hidden").is_none());
        assert_eq!(json["children"][0]["hidden"], json!(true));
    }

    #[test]
    fn presets_list_their_panes_m5d() {
        let preset: LayoutPreset = serde_json::from_value(json!({
            "id": "reader-below",
            "window": "mail",
            "root": {"type": "split", "sizes": ["260px", "1fr"], "children": [
                {"type": "pane", "id": "sidebar"},
                {"type": "split", "orientation": "vertical", "children": [
                    {"type": "pane", "id": "list-pane"},
                    {"type": "pane", "id": "reader"}
                ]}
            ]}
        }))
        .unwrap();
        assert_eq!(preset.root.pane_ids(), ["sidebar", "list-pane", "reader"]);
        assert_eq!(preset.label, None);
        let layout: ResolvedLayout =
            serde_json::from_value(json!({"name": "x", "windows": {}})).unwrap();
        assert!(layout.presets.is_empty(), "{:?}", layout.presets);
    }

    #[test]
    fn key_binding_context_defaults_to_global() {
        let key: KeyBinding =
            serde_json::from_value(json!({"key": "j", "action": "mail.next"})).unwrap();
        assert_eq!(key.context, "global");
        assert!(key.args.is_empty(), "{:?}", key.args);
    }

    #[test]
    fn m5b_items_serialize_compactly_and_parse_with_defaults() {
        // rank / display are left out when absent, so pre-M5b JSON and the
        // UI's hand-written items stay valid.
        assert_eq!(
            serde_json::to_value(ToolbarItem::action("mail.reply")).unwrap(),
            json!({"type": "action", "action": "mail.reply", "args": [], "label": null, "icon": null})
        );
        let items: Vec<ToolbarItem> = serde_json::from_value(json!([
            {"type": "action", "action": "mail.archive", "rank": 4, "display": "icon"},
            {"type": "more", "items": [
                {"type": "header", "label": "@toolbar.group.message"},
                {"type": "action", "action": "mail.toggle-read"}
            ]}
        ]))
        .unwrap();
        assert!(matches!(
            &items[0],
            ToolbarItem::Action {
                rank: Some(4),
                display: Some(ItemDisplay::Icon),
                ..
            }
        ));
        let ToolbarItem::More { label, icon, items } = &items[1] else {
            panic!("expected more");
        };
        assert!(label.is_none() && icon.is_none());
        assert!(
            matches!(&items[0], MenuItem::Header { label } if label == "@toolbar.group.message")
        );
        let settings: ToolbarSettings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(settings, ToolbarSettings::default());
        assert_eq!(settings.overflow, ToolbarOverflow::More);
        for d in ItemDisplay::ALL {
            assert_eq!(ItemDisplay::parse(d.as_str()), Some(*d));
            assert_eq!(serde_json::to_value(d).unwrap(), json!(d.as_str()));
        }
        for b in BadgeSource::ALL {
            assert_eq!(BadgeSource::parse(b.as_str()), Some(*b));
            assert_eq!(serde_json::to_value(b).unwrap(), json!(b.as_str()));
        }
        for o in ToolbarOverflow::ALL {
            assert_eq!(ToolbarOverflow::parse(o.as_str()), Some(*o));
            assert_eq!(serde_json::to_value(o).unwrap(), json!(o.as_str()));
        }
    }

    #[test]
    fn start_view_and_settings_sections() {
        let mut layout: ResolvedLayout = serde_json::from_value(json!({
            "name": "x",
            "windows": {},
            "views": {
                "mail": {"window": "mail", "badge": "unread"},
                "tasks": {"window": "tasks"}
            },
            "rail": [{"type": "view", "view": "mail"}, {"type": "spacer"}],
            "settings": [{"id": "general", "sections": [
                {"id": "accounts", "root": {"type": "widget", "kind": "account-settings"}}
            ]}]
        }))
        .unwrap();
        assert_eq!(layout.start_view(), Some("mail"));
        layout.default_view = Some("tasks".into());
        assert_eq!(layout.start_view(), Some("tasks"));
        layout.default_view = Some("nope".into());
        assert_eq!(layout.start_view(), Some("mail"));
        assert_eq!(layout.views["mail"].badge, Some(BadgeSource::Unread));
        assert!(layout.settings_section("accounts").is_some());
        assert!(layout.settings_section("nope").is_none());
        assert!(layout.toolbar_settings.is_empty());
    }

    #[test]
    fn toolbar_items_are_tagged() {
        let items: Vec<ToolbarItem> = serde_json::from_value(json!([
            {"type": "action", "action": "mail.reply"},
            {"type": "spacer"}
        ]))
        .unwrap();
        assert!(matches!(items[1], ToolbarItem::Spacer));
    }
}
