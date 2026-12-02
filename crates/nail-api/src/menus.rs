//! Context menus (right-click) resolved from `layout.kdl` (M2c, ADR 0043).
//!
//! The layout's `menu "context:<part>" { … }` nodes
//! ([`crate::ResolvedLayout::menus`]) define which actions a part's context
//! menu offers and in which order. [`resolve_menu`] turns such a menu into
//! what the UI renders: every entry with its label and icon (item override,
//! else the layout's action metadata, else `null` = the action's built-in
//! label) and the key binding shown as its shortcut; separators are
//! normalized (no leading, trailing or doubled ones) and empty submenus are
//! dropped. The UI implements the same function over the same types and is
//! tested against this one's behaviour.
//!
//! Which parts have a context menu, and which key context supplies their
//! shortcuts, is [`CONTEXT_MENU_PARTS`]. Actions receive the right-clicked
//! item through the UI's normal action context (the selection).
//!
//! R10 (ADR 0264): a menu may hold a slot ([`MenuItem::Slot`], kept as
//! [`ResolvedMenuEntry::Slot`] for the UI to fill: `slot "plugins"` holds
//! the plug-ins' commands, [`MENU_SLOTS`]) and `hide` entries
//! ([`MenuItem::Hide`]): the actions they match are left out, and
//! [`ResolvedMenu::hidden`] passes them on so the UI leaves out matching
//! slot entries too. A slot counts as an entry when separators and
//! headings are tidied; the UI tidies again after filling it
//! (`expandSlots` in `ui/src/features/menus/resolve.ts`).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::config::layout::{ActionItem, MenuItem, MenuItemRef, ResolvedLayout};

/// Prefix of context-menu names in the layout.
pub const CONTEXT_MENU_PREFIX: &str = "context:";

/// The layout menu name of a part's context menu, e.g.
/// `"context:message-list.row"`.
pub fn context_menu_name(part: &str) -> String {
    format!("{CONTEXT_MENU_PREFIX}{part}")
}

/// A part that has a context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextMenuPart {
    /// The part name (`data-part`), e.g. `"message-list.row"`.
    pub part: &'static str,
    /// The key-binding context whose bindings are shown as shortcuts
    /// (`global` bindings are shown too).
    pub key_context: &'static str,
}

/// The slot of plug-in commands (`slot "plugins"`, R10).
pub const PLUGIN_MENU_SLOT: &str = "plugins";

/// The names a menu's `slot` may have (R10, ADR 0264).
pub const MENU_SLOTS: &[&str] = &[PLUGIN_MENU_SLOT];

/// A plug-in with at most this many entries in one menu shows them inline in
/// the `plugins` slot, under a heading with the plug-in's name; with more,
/// in a submenu named after the plug-in (R10, ADR 0264).
pub const PLUGIN_SLOT_INLINE_MAX: usize = 2;

/// With more plug-in entries than this in one menu (all plug-ins together),
/// the `plugins` slot shows them all in one "Plug-ins" submenu (R10).
pub const PLUGIN_SLOT_FLAT_MAX: usize = 4;

/// Most entries one plug-in adds to one menu; further placements of its
/// manifest for that menu are ignored (R10).
pub const PLUGIN_SLOT_PER_PLUGIN_MAX: usize = 8;

/// Parts with context menus (M2c; R10 added the link, the address, the
/// calendar's events and the contact and task rows).
pub const CONTEXT_MENU_PARTS: &[ContextMenuPart] = &[
    ContextMenuPart {
        part: "message-list.row",
        key_context: "list",
    },
    ContextMenuPart {
        part: "thread-view.message",
        key_context: "reader",
    },
    ContextMenuPart {
        part: "message-view",
        key_context: "reader",
    },
    ContextMenuPart {
        part: "message-view.attachment",
        key_context: "reader",
    },
    // R10 (ADR 0264): a link and an e-mail address in the shown message
    // (the mail frame reports them, ADR 0212; the header's addresses).
    ContextMenuPart {
        part: "message-view.link",
        key_context: "reader",
    },
    ContextMenuPart {
        part: "message-view.address",
        key_context: "reader",
    },
    ContextMenuPart {
        part: "folder-tree.folder",
        key_context: "global",
    },
    ContextMenuPart {
        part: "folder-tree.account",
        key_context: "global",
    },
    ContextMenuPart {
        part: "composer",
        key_context: "composer",
    },
    // M5b (ADR 0109): the "…" menu of a calendar in the calendar list.
    ContextMenuPart {
        part: "calendar-list.calendar",
        key_context: "calendar",
    },
    // R10 (ADR 0264): an event in the calendar, a contact and a task row
    // (their menus move from the components into `layout.kdl`).
    ContextMenuPart {
        part: "calendar.event",
        key_context: "calendar",
    },
    ContextMenuPart {
        part: "contacts.row",
        key_context: "contacts",
    },
    ContextMenuPart {
        part: "tasks.row",
        key_context: "tasks",
    },
    // M5d (ADR 0137): the View menu on the navigation rail (Customize
    // layout, Edit theme).
    ContextMenuPart {
        part: "nav-rail",
        key_context: "global",
    },
    // ADR 0184: the folder pane around its folders and accounts (Check for
    // new mail, New message, Add account) and text — fields, editors and
    // selectable text (Cut, Copy, Paste, Select all).
    ContextMenuPart {
        part: "folder-tree",
        key_context: "global",
    },
    ContextMenuPart {
        part: "text",
        key_context: "global",
    },
];

/// The key context of a part's context menu (`"global"` for parts not in
/// [`CONTEXT_MENU_PARTS`]).
pub fn key_context_of(part: &str) -> &'static str {
    CONTEXT_MENU_PARTS
        .iter()
        .find(|p| p.part == part)
        .map_or("global", |p| p.key_context)
}

/// One entry of a resolved menu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ResolvedMenuEntry {
    /// An item invoking an action.
    Action {
        /// Action id.
        action: String,
        /// Action arguments.
        #[serde(default)]
        args: Vec<Value>,
        /// Label (literal or `@message.id`), `null` = the action's
        /// built-in label.
        label: Option<String>,
        /// Icon name, `null` = none.
        icon: Option<String>,
        /// The key sequence bound to the same action and arguments in the
        /// menu's key context (else `global`), `null` = none.
        shortcut: Option<String>,
    },
    /// A separator line.
    Separator,
    /// A nested menu (never empty).
    Submenu {
        /// Label (literal or `@message.id`).
        label: String,
        /// Entries.
        items: Vec<ResolvedMenuEntry>,
    },
    /// A group heading (M5b), kept only when an action or submenu follows
    /// it before the next heading or separator.
    Header {
        /// Label (literal or `@message.id`).
        label: String,
    },
    /// A slot the UI fills at run time (R10, [`MENU_SLOTS`]); it counts as
    /// an entry here, and the UI tidies separators again after filling it.
    Slot {
        /// The slot's name.
        name: String,
    },
}

/// A resolved menu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ResolvedMenu {
    /// The layout name, e.g. `"context:message-list.row"`.
    pub name: String,
    /// Entries (never empty; a menu without actions or slots resolves to
    /// `None`).
    pub items: Vec<ResolvedMenuEntry>,
    /// The menu's `hide` references (R10), in file order without repeats:
    /// matching layout items are already left out; the UI leaves out
    /// matching slot entries (plug-in commands) too.
    #[serde(default)]
    pub hidden: Vec<MenuItemRef>,
}

/// One entry of a menu as the menu editor orders it (R10, ADR 0264): an
/// action item, or a fixed entry that customizing never moves — a
/// separator, a heading, a slot, or the start or the end of a submenu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MenuToken<'a> {
    /// An action item.
    Item(&'a ActionItem),
    /// A fixed entry.
    Fixed,
}

/// The entries of `items` in order, depth first (see [`MenuToken`]);
/// `hide` entries are left out.
pub fn menu_tokens(items: &[MenuItem]) -> Vec<MenuToken<'_>> {
    fn walk<'a>(items: &'a [MenuItem], out: &mut Vec<MenuToken<'a>>) {
        for item in items {
            match item {
                MenuItem::Action(action) => out.push(MenuToken::Item(action)),
                MenuItem::Separator | MenuItem::Header { .. } | MenuItem::Slot { .. } => {
                    out.push(MenuToken::Fixed);
                }
                MenuItem::Submenu { items, .. } => {
                    out.push(MenuToken::Fixed);
                    walk(items, out);
                    out.push(MenuToken::Fixed);
                }
                MenuItem::Hide(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(items, &mut out);
    out
}

/// For each action item of `items`, depth first, how many fixed entries
/// ([`MenuToken::Fixed`]) stand before it: which group or submenu the item
/// is in (`LayoutPatch::CustomizeMenu`'s `fixed_before`).
pub fn menu_fixed_before(items: &[MenuItem]) -> Vec<u32> {
    let mut fixed = 0_u32;
    let mut out = Vec::new();
    for token in menu_tokens(items) {
        match token {
            MenuToken::Item(_) => out.push(fixed),
            MenuToken::Fixed => fixed = fixed.saturating_add(1),
        }
    }
    out
}

/// Resolves the layout menu `name`; `key_context` selects the shortcuts
/// (context menus: [`key_context_of`] of the part). `None` when the layout
/// has no such menu or it has no action.
pub fn resolve_menu(
    layout: &ResolvedLayout,
    name: &str,
    key_context: &str,
) -> Option<ResolvedMenu> {
    let items = layout.menus.get(name)?;
    let mut hidden = Vec::new();
    collect_hidden(items, &mut hidden);
    let items = resolve_items(layout, items, key_context, &hidden);
    (!items.is_empty()).then(|| ResolvedMenu {
        name: name.to_owned(),
        items,
        hidden,
    })
}

/// The `hide` references of a menu and its submenus, in file order without
/// repeats.
fn collect_hidden(items: &[MenuItem], out: &mut Vec<MenuItemRef>) {
    for item in items {
        match item {
            MenuItem::Hide(reference) => {
                if !out.contains(reference) {
                    out.push(reference.clone());
                }
            }
            MenuItem::Submenu { items, .. } => collect_hidden(items, out),
            MenuItem::Action(_)
            | MenuItem::Separator
            | MenuItem::Header { .. }
            | MenuItem::Slot { .. } => {}
        }
    }
}

fn resolve_items(
    layout: &ResolvedLayout,
    items: &[MenuItem],
    key_context: &str,
    hidden: &[MenuItemRef],
) -> Vec<ResolvedMenuEntry> {
    let mut out: Vec<ResolvedMenuEntry> = Vec::new();
    for item in items {
        match item {
            MenuItem::Action(ActionItem { action, args, .. })
                if hidden.iter().any(|h| h.matches(action, args)) => {}
            MenuItem::Action(ActionItem {
                action,
                args,
                label,
                icon,
            }) => {
                let def = layout.actions.get(action);
                out.push(ResolvedMenuEntry::Action {
                    action: action.clone(),
                    args: args.clone(),
                    label: label.clone().or_else(|| def.and_then(|d| d.label.clone())),
                    icon: icon.clone().or_else(|| def.and_then(|d| d.icon.clone())),
                    shortcut: shortcut(layout, action, args, key_context),
                });
            }
            MenuItem::Separator => {
                drop_orphan_header(&mut out);
                if out
                    .last()
                    .is_some_and(|e| !matches!(e, ResolvedMenuEntry::Separator))
                {
                    out.push(ResolvedMenuEntry::Separator);
                }
            }
            MenuItem::Submenu { label, items } => {
                let items = resolve_items(layout, items, key_context, hidden);
                if !items.is_empty() {
                    out.push(ResolvedMenuEntry::Submenu {
                        label: label.clone(),
                        items,
                    });
                }
            }
            MenuItem::Header { label } => {
                drop_orphan_header(&mut out);
                out.push(ResolvedMenuEntry::Header {
                    label: label.clone(),
                });
            }
            MenuItem::Slot { name } => out.push(ResolvedMenuEntry::Slot { name: name.clone() }),
            MenuItem::Hide(_) => {}
        }
    }
    drop_orphan_header(&mut out);
    if matches!(out.last(), Some(ResolvedMenuEntry::Separator)) {
        out.pop();
    }
    // A menu of headings and separators only has nothing to run.
    if !out.iter().any(|e| {
        matches!(
            e,
            ResolvedMenuEntry::Action { .. }
                | ResolvedMenuEntry::Submenu { .. }
                | ResolvedMenuEntry::Slot { .. }
        )
    }) {
        out.clear();
    }
    out
}

/// Removes a heading that nothing follows: called before a separator or
/// another heading is added, and at the end, so a heading is always the
/// last entry when it is an orphan.
fn drop_orphan_header(out: &mut Vec<ResolvedMenuEntry>) {
    if matches!(out.last(), Some(ResolvedMenuEntry::Header { .. })) {
        out.pop();
    }
}

/// The key bound to `action` + `args`: the last binding in `key_context`,
/// else the last `global` one (later bindings win, like the key handler).
pub fn shortcut(
    layout: &ResolvedLayout,
    action: &str,
    args: &[Value],
    key_context: &str,
) -> Option<String> {
    let find = |context: &str| {
        layout
            .keys
            .iter()
            .rev()
            .find(|k| k.context == context && k.action == action && k.args == args)
            .map(|k| k.key.clone())
    };
    find(key_context).or_else(|| find("global"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::layout::{ActionDef, KeyBinding};
    use indexmap::IndexMap;
    use serde_json::json;

    fn item(action: &str) -> MenuItem {
        MenuItem::Action(ActionItem::new(action))
    }

    fn layout(menu: Vec<MenuItem>) -> ResolvedLayout {
        let mut actions = IndexMap::new();
        actions.insert(
            "mail.archive".to_owned(),
            ActionDef {
                label: Some("@mail.action.archive".into()),
                icon: Some("archive".into()),
                ..ActionDef::default()
            },
        );
        let mut menus = IndexMap::new();
        menus.insert(context_menu_name("message-list.row"), menu);
        ResolvedLayout {
            name: "t".into(),
            windows: IndexMap::new(),
            actions,
            keys: vec![
                KeyBinding {
                    context: "global".into(),
                    key: "ctrl+r".into(),
                    action: "mail.reply".into(),
                    args: vec![],
                },
                KeyBinding {
                    context: "list".into(),
                    key: "e".into(),
                    action: "mail.archive".into(),
                    args: vec![],
                },
                KeyBinding {
                    context: "list".into(),
                    key: "a".into(),
                    action: "mail.archive".into(),
                    args: vec![],
                },
                KeyBinding {
                    context: "reader".into(),
                    key: "r".into(),
                    action: "mail.reply".into(),
                    args: vec![],
                },
            ],
            toolbars: IndexMap::new(),
            menus,
            toolbar_settings: IndexMap::new(),
            views: IndexMap::new(),
            default_view: None,
            rail: vec![],
            settings: vec![],
            window_frames: IndexMap::new(),
            presets: vec![],
        }
    }

    fn header(label: &str) -> MenuItem {
        MenuItem::Header {
            label: label.into(),
        }
    }

    #[test]
    fn headers_are_kept_only_above_entries() {
        let l = layout(vec![
            header("@a"),
            MenuItem::Separator,
            header("@b"),
            item("mail.reply"),
            MenuItem::Separator,
            header("@c"),
            header("@d"),
            item("mail.archive"),
            header("@e"),
        ]);
        let menu = resolve_menu(&l, "context:message-list.row", "list").unwrap();
        let kinds: Vec<String> =
            menu.items
                .iter()
                .map(|e| match e {
                    ResolvedMenuEntry::Header { label }
                    | ResolvedMenuEntry::Submenu { label, .. } => label.clone(),
                    ResolvedMenuEntry::Action { action, .. } => action.clone(),
                    ResolvedMenuEntry::Separator => "-".into(),
                    ResolvedMenuEntry::Slot { name } => name.clone(),
                })
                .collect();
        assert_eq!(kinds, ["@b", "mail.reply", "-", "@d", "mail.archive"]);
        // Headings alone make no menu.
        let l = layout(vec![header("@a"), MenuItem::Separator, header("@b")]);
        assert_eq!(resolve_menu(&l, "context:message-list.row", "list"), None);
    }

    #[test]
    fn resolves_labels_icons_and_shortcuts() {
        let l = layout(vec![
            MenuItem::Separator,
            item("mail.reply"),
            MenuItem::Separator,
            MenuItem::Separator,
            item("mail.archive"),
            MenuItem::Action(ActionItem {
                args: vec![json!("reader")],
                label: Some("Reader".into()),
                ..ActionItem::new("view.toggle")
            }),
            MenuItem::Submenu {
                label: "@menu.empty".into(),
                items: vec![MenuItem::Separator],
            },
            MenuItem::Separator,
        ]);
        let name = context_menu_name("message-list.row");
        assert_eq!(name, "context:message-list.row");
        let menu = resolve_menu(&l, &name, key_context_of("message-list.row")).unwrap();
        assert_eq!(
            menu.items,
            vec![
                ResolvedMenuEntry::Action {
                    action: "mail.reply".into(),
                    args: vec![],
                    label: None,
                    icon: None,
                    // Not bound in `list`: the global binding.
                    shortcut: Some("ctrl+r".into()),
                },
                ResolvedMenuEntry::Separator,
                ResolvedMenuEntry::Action {
                    action: "mail.archive".into(),
                    args: vec![],
                    label: Some("@mail.action.archive".into()),
                    icon: Some("archive".into()),
                    // The later binding wins.
                    shortcut: Some("a".into()),
                },
                ResolvedMenuEntry::Action {
                    action: "view.toggle".into(),
                    args: vec![json!("reader")],
                    label: Some("Reader".into()),
                    icon: None,
                    shortcut: None,
                },
            ]
        );
        assert_eq!(
            serde_json::to_value(&menu.items[1]).unwrap(),
            json!({"type": "separator"})
        );
    }

    #[test]
    fn empty_and_missing_menus_resolve_to_none() {
        let l = layout(vec![MenuItem::Separator]);
        assert!(resolve_menu(&l, "context:message-list.row", "list").is_none());
        assert!(resolve_menu(&l, "context:nothing", "list").is_none());
        assert_eq!(key_context_of("composer"), "composer");
        assert_eq!(key_context_of("unknown.part"), "global");
        let parts: std::collections::HashSet<_> =
            CONTEXT_MENU_PARTS.iter().map(|p| p.part).collect();
        assert_eq!(parts.len(), CONTEXT_MENU_PARTS.len());
    }
}

#[cfg(test)]
mod r10_tests {
    use super::*;
    use crate::config::layout::MenuItemRef;
    use serde_json::json;

    fn item(action: &str) -> MenuItem {
        MenuItem::Action(ActionItem::new(action))
    }

    fn with_menu(menu: Vec<MenuItem>) -> ResolvedLayout {
        let mut layout: ResolvedLayout = serde_json::from_value(json!({
            "name": "t", "windows": {}
        }))
        .unwrap();
        layout
            .menus
            .insert(context_menu_name("message-list.row"), menu);
        layout
    }

    fn kinds(menu: &ResolvedMenu) -> Vec<String> {
        menu.items
            .iter()
            .map(|e| match e {
                ResolvedMenuEntry::Action { action, args, .. } if args.is_empty() => action.clone(),
                ResolvedMenuEntry::Action { action, args, .. } => format!("{action} {args:?}"),
                ResolvedMenuEntry::Separator => "-".into(),
                ResolvedMenuEntry::Submenu { label, .. } | ResolvedMenuEntry::Header { label } => {
                    label.clone()
                }
                ResolvedMenuEntry::Slot { name } => format!("slot:{name}"),
            })
            .collect()
    }

    #[test]
    fn slots_are_kept_for_the_ui_and_count_as_entries() {
        let l = with_menu(vec![
            item("mail.reply"),
            MenuItem::Separator,
            MenuItem::Slot {
                name: PLUGIN_MENU_SLOT.into(),
            },
            MenuItem::Separator,
            item("list.select-all"),
        ]);
        let menu = resolve_menu(&l, "context:message-list.row", "list").unwrap();
        assert_eq!(
            kinds(&menu),
            ["mail.reply", "-", "slot:plugins", "-", "list.select-all"]
        );
        assert_eq!(menu.hidden, []);
        assert_eq!(
            serde_json::to_value(&menu.items[2]).unwrap(),
            json!({"type": "slot", "name": "plugins"})
        );
        // A menu of a slot alone is kept: the UI decides once it is filled.
        let l = with_menu(vec![MenuItem::Slot {
            name: PLUGIN_MENU_SLOT.into(),
        }]);
        assert!(resolve_menu(&l, "context:message-list.row", "list").is_some());
        assert_eq!(MENU_SLOTS, [PLUGIN_MENU_SLOT]);
    }

    #[test]
    fn hide_leaves_out_matching_items_anywhere_in_the_menu() {
        let set_mode = |mode: &str| {
            MenuItem::Action(ActionItem {
                args: vec![json!(mode)],
                ..ActionItem::new("composer.set-mode")
            })
        };
        let l = with_menu(vec![
            item("mail.reply"),
            item("mail.forward"),
            MenuItem::Separator,
            MenuItem::Submenu {
                label: "@menu.more".into(),
                items: vec![
                    set_mode("plain"),
                    set_mode("html"),
                    MenuItem::Hide(MenuItemRef {
                        action: "composer.set-mode".into(),
                        args: vec![json!("html")],
                    }),
                ],
            },
            MenuItem::Separator,
            item("print.message"),
            MenuItem::Hide(MenuItemRef::new("print.message")),
            MenuItem::Hide(MenuItemRef::new("mail.forward")),
            MenuItem::Hide(MenuItemRef::new("plugin.example.translate")),
            MenuItem::Hide(MenuItemRef::new("mail.forward")),
        ]);
        let menu = resolve_menu(&l, "context:message-list.row", "list").unwrap();
        // The trailing separator goes with the hidden last item.
        assert_eq!(kinds(&menu), ["mail.reply", "-", "@menu.more"]);
        let ResolvedMenuEntry::Submenu { items, .. } = &menu.items[2] else {
            panic!("submenu expected");
        };
        assert_eq!(items.len(), 1);
        // In file order, without repeats; submenus' hides too.
        assert_eq!(
            menu.hidden
                .iter()
                .map(|h| h.action.as_str())
                .collect::<Vec<_>>(),
            [
                "composer.set-mode",
                "print.message",
                "mail.forward",
                "plugin.example.translate"
            ]
        );
        // A reference without arguments matches every item of the action.
        assert!(MenuItemRef::new("composer.set-mode").matches("composer.set-mode", &[json!("x")]));
        assert!(!menu.hidden[0].matches("composer.set-mode", &[json!("plain")]));
        // Hiding everything leaves nothing to show.
        let l = with_menu(vec![item("a.b"), MenuItem::Hide(MenuItemRef::new("a.b"))]);
        assert!(resolve_menu(&l, "context:message-list.row", "list").is_none());
    }

    #[test]
    fn r10_parts_have_their_key_contexts() {
        for (part, context) in [
            ("message-view.link", "reader"),
            ("message-view.address", "reader"),
            ("calendar.event", "calendar"),
            ("contacts.row", "contacts"),
            ("tasks.row", "tasks"),
            ("message-view.attachment", "reader"),
            ("calendar-list.calendar", "calendar"),
        ] {
            assert_eq!(key_context_of(part), context, "{part}");
        }
        const {
            assert!(PLUGIN_SLOT_INLINE_MAX < PLUGIN_SLOT_FLAT_MAX);
            assert!(PLUGIN_SLOT_FLAT_MAX < PLUGIN_SLOT_PER_PLUGIN_MAX);
        }
    }
}
