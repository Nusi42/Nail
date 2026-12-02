//! Sparse menu changes (R10, ADR 0264): `menu "<name>" extends="default" {
//! hide …; move … }` in a layout file that extends the defaults.
//!
//! [`apply`] turns the base menu and the changes into the merged menu (the
//! input of [`nail_api::menus::resolve_menu`]): the moves are applied in
//! order, and each `hide` becomes a [`MenuItem::Hide`] entry at the end, so
//! the hidden items stay in the merged menu (the menu editor shows them
//! unchecked) while the resolved menu leaves them out.
//!
//! The menu editor's write-back ([`customize_menu`], [`reset_menu`])
//! compares the wished order and hidden items with the default menu and
//! writes only the differences ([`changes_for`]): the items outside the
//! longest run that kept its default order become `move`s, then the
//! `hide`s. Separators, headings and slots never move.

use nail_api::editing::EditIssue;
use nail_api::{ActionItem, MenuAnchor, MenuChanges, MenuItem, MenuItemRef, MenuMove};

use crate::l10n::msg;
use crate::render;
use crate::write_back::{EditError, LayoutEditor};
use crate::{LAYOUT_FILE, LayoutFile, default_layout};

/// The base menu with `changes` applied (see the module documentation). A
/// move whose item or anchor the menu lacks is skipped; so is a move onto
/// the item itself.
pub(crate) fn apply(base: &[MenuItem], changes: &MenuChanges) -> Vec<MenuItem> {
    let mut items = base.to_vec();
    for change in &changes.moves {
        let anchor = match &change.to {
            MenuAnchor::Before(anchor) | MenuAnchor::After(anchor) => anchor,
        };
        if anchor == &change.item || find(&items, anchor).is_none() {
            continue;
        }
        let Some(moved) = take(&mut items, &change.item) else {
            continue;
        };
        let after = matches!(change.to, MenuAnchor::After(_));
        // The anchor is still there: only the moved item was taken out.
        if !insert(&mut items, anchor, after, &mut Some(moved)) {
            debug_assert!(false, "the anchor vanished");
        }
    }
    for hide in &changes.hide {
        let entry = MenuItem::Hide(hide.clone());
        if !items.contains(&entry) {
            items.push(entry);
        }
    }
    items
}

fn is_item(item: &MenuItem, reference: &MenuItemRef) -> bool {
    matches!(item, MenuItem::Action(a) if reference.matches(&a.action, &a.args))
}

/// The path of the first item `reference` matches, depth first.
fn find(items: &[MenuItem], reference: &MenuItemRef) -> Option<Vec<usize>> {
    for (i, item) in items.iter().enumerate() {
        if is_item(item, reference) {
            return Some(vec![i]);
        }
        if let MenuItem::Submenu { items, .. } = item
            && let Some(mut path) = find(items, reference)
        {
            path.insert(0, i);
            return Some(path);
        }
    }
    None
}

/// Takes the first item `reference` matches out of the menu.
fn take(items: &mut Vec<MenuItem>, reference: &MenuItemRef) -> Option<MenuItem> {
    if let Some(i) = items.iter().position(|item| is_item(item, reference)) {
        return Some(items.remove(i));
    }
    items.iter_mut().find_map(|item| match item {
        MenuItem::Submenu { items, .. } => take(items, reference),
        _ => None,
    })
}

/// Puts `moved` directly before or after the first item `anchor` matches;
/// `false` when there is none.
fn insert(
    items: &mut Vec<MenuItem>,
    anchor: &MenuItemRef,
    after: bool,
    moved: &mut Option<MenuItem>,
) -> bool {
    if let Some(i) = items.iter().position(|item| is_item(item, anchor)) {
        if let Some(item) = moved.take() {
            items.insert(if after { i + 1 } else { i }, item);
        }
        return true;
    }
    items.iter_mut().any(|item| match item {
        MenuItem::Submenu { items, .. } => insert(items, anchor, after, moved),
        _ => false,
    })
}

/// The action items of a menu, depth first.
fn action_items(items: &[MenuItem]) -> Vec<&ActionItem> {
    let mut out = Vec::new();
    for item in items {
        match item {
            MenuItem::Action(a) => out.push(a),
            MenuItem::Submenu { items, .. } => out.extend(action_items(items)),
            MenuItem::Separator
            | MenuItem::Header { .. }
            | MenuItem::Slot { .. }
            | MenuItem::Hide(_) => {}
        }
    }
    out
}

/// The reference that names exactly `item` (its action and arguments).
fn reference(item: &ActionItem) -> MenuItemRef {
    MenuItemRef {
        action: item.action.clone(),
        args: item.args.clone(),
    }
}

/// A menu without its `hide` entries.
fn without_hides(items: &[MenuItem]) -> Vec<MenuItem> {
    items
        .iter()
        .filter(|item| !matches!(item, MenuItem::Hide(_)))
        .map(|item| match item {
            MenuItem::Submenu { label, items } => MenuItem::Submenu {
                label: label.clone(),
                items: without_hides(items),
            },
            other => other.clone(),
        })
        .collect()
}

/// The places (depth first) of the action items `order` names, in its
/// order: a reference names the first unclaimed item with exactly its
/// action and arguments, else the first unclaimed item it matches;
/// references to items the menu lacks (plug-in entries) are ignored.
fn wished_places(flat: &[&ActionItem], order: &[MenuItemRef]) -> Vec<usize> {
    let mut claimed = vec![false; flat.len()];
    let mut wished = Vec::new();
    for wanted in order {
        let found = (0..flat.len())
            .find(|&i| !claimed[i] && reference(flat[i]) == *wanted)
            .or_else(|| {
                (0..flat.len())
                    .find(|&i| !claimed[i] && wanted.matches(&flat[i].action, &flat[i].args))
            });
        if let Some(i) = found {
            claimed[i] = true;
            wished.push(i);
        }
    }
    wished
}

/// Flags of a longest increasing run of `values` (the first one found).
fn longest_increasing(values: &[usize]) -> Vec<bool> {
    let n = values.len();
    let mut length = vec![1_usize; n];
    let mut from: Vec<Option<usize>> = vec![None; n];
    for t in 0..n {
        for before in 0..t {
            if values[before] < values[t] && length[before] + 1 > length[t] {
                length[t] = length[before] + 1;
                from[t] = Some(before);
            }
        }
    }
    let mut kept = vec![false; n];
    let mut at = (0..n).rev().max_by_key(|&t| length[t]);
    while let Some(t) = at {
        kept[t] = true;
        at = from[t];
    }
    kept
}

/// The `move`s that put the items `order` names into its order (see
/// `LayoutPatch::CustomizeMenu`): the items of the longest run that kept
/// its default order stay, so do separators, headings, slots and the
/// items `order` leaves out; every other item is moved, in the wished
/// order, directly after the item wished before it, or — first in the
/// wish — before the first item that stays.
pub(crate) fn moves_for(base: &[MenuItem], order: &[MenuItemRef]) -> Vec<MenuMove> {
    let flat = action_items(base);
    let wished = wished_places(&flat, order);
    let kept = longest_increasing(&wished);
    let mut moves = Vec::new();
    for (n, &place) in wished.iter().enumerate() {
        if kept[n] {
            continue;
        }
        let to = if let Some(before) = n.checked_sub(1) {
            MenuAnchor::After(reference(flat[wished[before]]))
        } else {
            // The run is never empty, and the first wished item is outside
            // it: an item that stays follows.
            let Some(next) = (1..wished.len()).find(|&m| kept[m]) else {
                continue;
            };
            MenuAnchor::Before(reference(flat[wished[next]]))
        };
        moves.push(MenuMove {
            item: reference(flat[place]),
            to,
        });
    }
    moves
}

/// The references of `refs` without repeats, in order.
fn unique(refs: &[MenuItemRef]) -> Vec<MenuItemRef> {
    let mut out: Vec<MenuItemRef> = Vec::new();
    for r in refs {
        if !out.contains(r) {
            out.push(r.clone());
        }
    }
    out
}

/// The sparse changes that turn `default` into the wished menu (`order`
/// and `hide` as in `LayoutPatch::CustomizeMenu`).
pub(crate) fn changes_for(
    default: &[MenuItem],
    order: &[MenuItemRef],
    hide: &[MenuItemRef],
) -> MenuChanges {
    MenuChanges {
        hide: unique(hide),
        moves: moves_for(&without_hides(default), order),
    }
}

/// `menu` refused: the default layout has no such menu.
fn unknown_menu(menu: &str) -> EditError {
    EditError::Invalid(msg(&EditIssue::UnknownMenu.message_id()).arg("menu", menu))
}

/// `LayoutPatch::CustomizeMenu` (ADR 0264). In a file that extends the
/// defaults and does not define the menu whole, only the differences from
/// the default menu are written (`menu "<name>" extends="default" { hide
/// …; move … }`, replacing an earlier one; nothing different removes it),
/// so later changes of the default menu still arrive. A file without
/// `extends`, or one that defines the menu whole, gets the menu written
/// whole (its own menu, else the default's, with the changes applied and
/// the `hide` entries in it).
pub(crate) fn customize_menu(
    editor: &mut LayoutEditor,
    menu: &str,
    order: &[MenuItemRef],
    hide: &[MenuItemRef],
) -> Result<(), EditError> {
    let defaults = default_layout();
    let Some(default) = defaults.menus.get(menu) else {
        return Err(unknown_menu(menu));
    };
    let file = LayoutFile::parse_all(&editor.text(), LAYOUT_FILE).map_err(EditError::Config)?;
    let whole = file.menus.get(menu);
    if editor.sparse && whole.is_none() {
        let changes = changes_for(default, order, hide);
        editor.remove_named("menu", menu);
        if !changes.is_empty() {
            let style = editor.style.clone();
            let text = render::menu_changes(menu, &changes, 1, &style)
                .ok_or_else(|| EditError::Invalid(msg("config-edit-plain-values")))?;
            editor.append(&text);
        }
        return Ok(());
    }
    let base = without_hides(whole.unwrap_or(default));
    let items = apply(&base, &changes_for(&base, order, hide));
    editor.remove_named("menu", menu);
    editor.set_menu(menu, &items)
}

/// `LayoutPatch::ResetMenu` (ADR 0264): the file's definition and changes
/// of the menu are removed; a file without `extends` gets the default menu
/// written whole.
pub(crate) fn reset_menu(editor: &mut LayoutEditor, menu: &str) -> Result<(), EditError> {
    let defaults = default_layout();
    let Some(default) = defaults.menus.get(menu) else {
        return Err(unknown_menu(menu));
    };
    editor.remove_named("menu", menu);
    if !editor.sparse {
        editor.set_menu(menu, default)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DEFAULT_LAYOUT_KDL;
    use serde_json::json;

    fn item(action: &str) -> MenuItem {
        MenuItem::Action(ActionItem::new(action))
    }

    fn names(items: &[MenuItem]) -> Vec<String> {
        items
            .iter()
            .map(|i| match i {
                MenuItem::Action(a) => a.action.clone(),
                MenuItem::Separator => "-".into(),
                MenuItem::Submenu { label, items } => {
                    format!("{label}[{}]", names(items).join(" "))
                }
                MenuItem::Header { label } => label.clone(),
                MenuItem::Slot { name } => format!("slot:{name}"),
                MenuItem::Hide(h) => format!("hide:{}", h.action),
            })
            .collect()
    }

    fn base() -> Vec<MenuItem> {
        vec![
            item("mail.reply"),
            item("mail.forward"),
            MenuItem::Separator,
            item("mail.archive"),
            MenuItem::Submenu {
                label: "@menu.more".into(),
                items: vec![item("print.message"), item("source.message")],
            },
            MenuItem::Slot {
                name: "plugins".into(),
            },
        ]
    }

    fn mv(action: &str, to: MenuAnchor) -> MenuMove {
        MenuMove {
            item: MenuItemRef::new(action),
            to,
        }
    }

    #[test]
    fn nothing_changed_is_the_base() {
        assert_eq!(apply(&base(), &MenuChanges::default()), base());
    }

    #[test]
    fn moves_apply_in_order_also_into_and_out_of_submenus() {
        let changes = MenuChanges {
            hide: vec![],
            moves: vec![
                mv(
                    "mail.archive",
                    MenuAnchor::Before(MenuItemRef::new("mail.reply")),
                ),
                mv(
                    "mail.forward",
                    MenuAnchor::After(MenuItemRef::new("source.message")),
                ),
                mv(
                    "print.message",
                    MenuAnchor::After(MenuItemRef::new("mail.reply")),
                ),
            ],
        };
        assert_eq!(
            names(&apply(&base(), &changes)),
            [
                "mail.archive",
                "mail.reply",
                "print.message",
                "-",
                "@menu.more[source.message mail.forward]",
                "slot:plugins"
            ]
        );
    }

    #[test]
    fn moves_of_missing_items_or_anchors_are_skipped() {
        let changes = MenuChanges {
            hide: vec![],
            moves: vec![
                mv(
                    "gone.item",
                    MenuAnchor::Before(MenuItemRef::new("mail.reply")),
                ),
                mv(
                    "mail.reply",
                    MenuAnchor::After(MenuItemRef::new("gone.anchor")),
                ),
                mv(
                    "mail.reply",
                    MenuAnchor::After(MenuItemRef::new("mail.reply")),
                ),
            ],
        };
        assert_eq!(apply(&base(), &changes), base());
    }

    #[test]
    fn hides_are_appended_once_and_items_stay() {
        let changes = MenuChanges {
            hide: vec![
                MenuItemRef::new("mail.forward"),
                MenuItemRef {
                    action: "composer.set-mode".into(),
                    args: vec![json!("html")],
                },
                MenuItemRef::new("mail.forward"),
            ],
            moves: vec![],
        };
        let merged = apply(&base(), &changes);
        assert_eq!(merged.len(), base().len() + 2);
        assert_eq!(
            names(&merged[base().len()..]),
            ["hide:mail.forward", "hide:composer.set-mode"]
        );
        // A second application changes nothing more.
        assert_eq!(apply(&merged, &changes), merged);
    }

    // --- The menu editor's write-back -------------------------------------

    fn r(action: &str) -> MenuItemRef {
        MenuItemRef::new(action)
    }

    fn refs(actions: &[&str]) -> Vec<MenuItemRef> {
        actions.iter().map(|a| r(a)).collect()
    }

    /// The default row menu the tests customize.
    const ROW: &str = "context:message-list.row";

    fn default_row() -> Vec<MenuItem> {
        default_layout().menus[ROW].clone()
    }

    /// The action items of a menu as references, depth first.
    fn item_refs(items: &[MenuItem]) -> Vec<MenuItemRef> {
        action_items(items).into_iter().map(reference).collect()
    }

    fn patch(current: Option<&str>, patches: &[nail_api::LayoutPatch]) -> String {
        crate::apply_layout_patches(current, patches, LAYOUT_FILE).unwrap()
    }

    fn customize(
        menu: &str,
        order: Vec<MenuItemRef>,
        hide: Vec<MenuItemRef>,
    ) -> nail_api::LayoutPatch {
        nail_api::LayoutPatch::CustomizeMenu {
            menu: menu.into(),
            order,
            hide,
        }
    }

    #[test]
    fn the_changes_give_every_wished_order() {
        let actions = item_refs(&base());
        let mut orders: Vec<Vec<MenuItemRef>> = Vec::new();
        for k in 0..actions.len() {
            let mut rotated = actions.clone();
            rotated.rotate_left(k);
            orders.push(rotated.clone());
            rotated.reverse();
            orders.push(rotated);
            for j in 0..actions.len() {
                let mut swapped = actions.clone();
                swapped.swap(k, j);
                orders.push(swapped);
            }
        }
        for order in &orders {
            let changes = changes_for(&base(), order, &[]);
            let menu = apply(&base(), &changes);
            assert_eq!(&item_refs(&menu), order, "{changes:?}");
            // The separator and the slot stay.
            assert!(menu.contains(&MenuItem::Separator));
            assert!(menu.contains(&MenuItem::Slot {
                name: "plugins".into()
            }));
        }
    }

    #[test]
    fn only_the_items_out_of_order_move() {
        // The default order: nothing to write.
        assert_eq!(
            changes_for(&base(), &item_refs(&base()), &[]),
            MenuChanges::default()
        );
        // Archive to the top: one move, before the first item that stays;
        // the separator stays after Forward.
        let order = refs(&[
            "mail.archive",
            "mail.reply",
            "mail.forward",
            "print.message",
            "source.message",
        ]);
        let changes = changes_for(&base(), &order, &[]);
        assert_eq!(
            changes.moves,
            [mv("mail.archive", MenuAnchor::Before(r("mail.reply")))]
        );
        assert_eq!(
            names(&apply(&base(), &changes)),
            [
                "mail.archive",
                "mail.reply",
                "mail.forward",
                "-",
                "@menu.more[print.message source.message]",
                "slot:plugins"
            ]
        );
        // Out of the submenu: after the item wished before it. Hides are
        // kept once.
        let order = refs(&[
            "mail.reply",
            "print.message",
            "mail.forward",
            "mail.archive",
            "source.message",
        ]);
        let changes = changes_for(&base(), &order, &[r("mail.forward"), r("mail.forward")]);
        assert_eq!(
            changes.moves,
            [mv("print.message", MenuAnchor::After(r("mail.reply")))]
        );
        assert_eq!(changes.hide, [r("mail.forward")]);
    }

    #[test]
    fn items_the_order_leaves_out_keep_their_place() {
        // Only two items named, swapped; the rest stays where it is, and
        // references to plug-in entries (not in the menu) are ignored.
        let order = refs(&["source.message", "plugin.x.y", "mail.forward"]);
        let menu = apply(&base(), &changes_for(&base(), &order, &[]));
        assert_eq!(
            names(&menu),
            [
                "mail.reply",
                "-",
                "mail.archive",
                "@menu.more[print.message source.message mail.forward]",
                "slot:plugins"
            ]
        );
    }

    #[test]
    fn customizing_writes_only_the_differences_and_a_later_default_change_arrives() {
        let default = default_row();
        let mut order = item_refs(&default);
        let last = order.pop().unwrap();
        order.insert(0, last.clone());
        let hidden = order[2].clone();
        let hide = vec![hidden.clone(), r("plugin.example.translate")];
        let text = patch(None, &[customize(ROW, order.clone(), hide.clone())]);
        assert!(
            text.contains(&format!("menu \"{ROW}\" extends=\"default\"")),
            "{text}"
        );
        assert!(!text.contains("item "), "only differences: {text}");
        let file = LayoutFile::parse(&text, LAYOUT_FILE).unwrap();
        let changes = file.menu_changes[ROW].clone();
        assert_eq!(changes.hide, hide);
        assert_eq!(changes.moves.len(), 1, "{changes:?}");

        let layout = crate::parse_layout(&text, LAYOUT_FILE).unwrap();
        assert_eq!(layout.menus[ROW], apply(&default, &changes));
        assert_eq!(item_refs(&layout.menus[ROW]), order);
        let resolved = nail_api::menus::resolve_menu(&layout, ROW, "list").unwrap();
        assert_eq!(resolved.hidden, hide);

        // A later version of the defaults adds an item: it arrives, and
        // the user's changes still apply.
        let anchor = format!("menu \"{ROW}\" {{\n");
        assert!(DEFAULT_LAYOUT_KDL.contains(&anchor));
        let later = DEFAULT_LAYOUT_KDL.replacen(
            &anchor,
            &format!("{anchor}        item \"mail.later-default\"\n"),
            1,
        );
        let merged = LayoutFile::parse(&later, crate::DEFAULT_LAYOUT_SOURCE)
            .unwrap()
            .merge(file)
            .resolve()
            .unwrap();
        let menu = &merged.menus[ROW];
        let actions: Vec<&str> = action_items(menu)
            .iter()
            .map(|a| a.action.as_str())
            .collect();
        // The new item heads the default menu; the moved item still goes
        // before the item it was moved before.
        assert_eq!(actions[0], "mail.later-default", "{actions:?}");
        assert_eq!(actions[1], last.action);
        assert!(menu.contains(&MenuItem::Hide(hidden)));

        // Back to the default order without hides: the override goes.
        let back = patch(Some(&text), &[customize(ROW, item_refs(&default), vec![])]);
        assert!(!back.contains("menu "), "{back}");
        // Reset removes it too.
        let reset = patch(
            Some(&text),
            &[nail_api::LayoutPatch::ResetMenu { menu: ROW.into() }],
        );
        assert!(!reset.contains("menu "), "{reset}");
        assert_eq!(
            crate::parse_layout(&reset, LAYOUT_FILE).unwrap().menus[ROW],
            default
        );
    }

    #[test]
    fn a_file_without_extends_or_with_the_menu_whole_gets_it_whole() {
        let full = "layout \"mine\" {\n    window \"main\" {\n        message-list\n    }\n}\n";
        let default = default_row();
        let mut order = item_refs(&default);
        order.swap(0, 1);
        let text = patch(
            Some(full),
            &[customize(ROW, order.clone(), vec![r("mail.forward")])],
        );
        assert!(text.contains(&format!("menu \"{ROW}\" {{")), "{text}");
        assert!(text.contains("hide \"mail.forward\""), "{text}");
        let layout = crate::parse_layout(&text, LAYOUT_FILE).unwrap();
        assert_eq!(item_refs(&layout.menus[ROW]), order);
        assert_eq!(
            layout.menus[ROW].last(),
            Some(&MenuItem::Hide(r("mail.forward")))
        );
        // Customizing again replaces the hides instead of adding to them.
        let again = patch(Some(&text), &[customize(ROW, order.clone(), vec![])]);
        assert!(!again.contains("hide "), "{again}");
        // Reset writes the default menu back whole.
        let reset = patch(
            Some(&text),
            &[nail_api::LayoutPatch::ResetMenu { menu: ROW.into() }],
        );
        assert_eq!(
            crate::parse_layout(&reset, LAYOUT_FILE).unwrap().menus[ROW],
            default
        );

        // A sparse file that defines the menu whole keeps it whole.
        let mine = format!(
            "layout \"mine\" extends=\"default\" {{\n    menu \"{ROW}\" {{\n        item \"mail.reply\"\n        item \"mail.archive\"\n    }}\n}}\n"
        );
        let text = patch(
            Some(&mine),
            &[customize(
                ROW,
                refs(&["mail.archive", "mail.reply"]),
                vec![],
            )],
        );
        assert!(!text.contains(&format!("menu \"{ROW}\" extends")), "{text}");
        assert_eq!(
            names(&crate::parse_layout(&text, LAYOUT_FILE).unwrap().menus[ROW]),
            ["mail.archive", "mail.reply"]
        );
    }

    #[test]
    fn a_menu_the_defaults_lack_is_refused() {
        for patch in [
            customize("context:no-such.part", vec![], vec![]),
            nail_api::LayoutPatch::ResetMenu {
                menu: "context:no-such.part".into(),
            },
        ] {
            let err = crate::apply_layout_patches(None, &[patch], LAYOUT_FILE).unwrap_err();
            assert!(
                matches!(&err, EditError::Invalid(m) if m.id == EditIssue::UnknownMenu.message_id()),
                "{err:?}"
            );
        }
    }

    #[test]
    fn unknown_actions_in_hide_and_move_are_config_errors() {
        let text = format!(
            "layout \"mine\" extends=\"default\" {{\n    menu \"{ROW}\" extends=\"default\" {{\n        hide \"mail.no-such\"\n        hide \"plugin.example.translate\"\n        hide \"mail.forward\"\n        move \"mail.typo\" after=\"mail.reply\"\n        move \"mail.archive\" before=\"mail.wrong\"\n    }}\n}}\n"
        );
        let errors = crate::parse_layout_all(&text, LAYOUT_FILE).unwrap_err();
        let unknown: Vec<String> = errors
            .iter()
            .filter(|e| e.localized.id == "config-menu-action-unknown")
            .map(|e| format!("{:?}", e.localized.args["action"]))
            .collect();
        assert_eq!(unknown.len(), 3, "{errors:?}");
        for action in ["mail.no-such", "mail.typo", "mail.wrong"] {
            assert!(unknown.iter().any(|a| a.contains(action)), "{unknown:?}");
        }
        // A hide in a whole menu is checked too; plug-in commands never are.
        let whole = "layout \"mine\" extends=\"default\" {\n    menu \"context:message-list.row\" {\n        item \"mail.reply\"\n        hide \"mail.nope\"\n        hide \"plugin.gone.cmd\"\n    }\n}\n";
        let errors = crate::parse_layout_all(whole, LAYOUT_FILE).unwrap_err();
        assert_eq!(errors.len(), 1, "{errors:?}");
        // Known actions and plug-in commands are fine.
        let fine = format!(
            "layout \"mine\" extends=\"default\" {{\n    menu \"{ROW}\" extends=\"default\" {{\n        hide \"plugin.example.translate\"\n        move \"mail.archive\" before=\"mail.reply\"\n    }}\n}}\n"
        );
        assert!(crate::parse_layout_all(&fine, LAYOUT_FILE).is_ok());
    }
}
