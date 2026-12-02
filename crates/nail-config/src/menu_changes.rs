//! Sparse menu changes (R10, ADR 0264): `menu "<name>" extends="default" {
//! hide …; move … }` in a layout file that extends the defaults.
//!
//! [`apply`] turns the base menu and the changes into the merged menu (the
//! input of [`nail_api::menus::resolve_menu`]): the moves are applied in
//! order, and each `hide` becomes a [`MenuItem::Hide`] entry at the end, so
//! the hidden items stay in the merged menu (the menu editor shows them
//! unchecked) while the resolved menu leaves them out.
//!
//! The menu editor's write-back ([`customize_menu`], [`reset_menu`]) is the
//! core package's (R10 P1): it compares the wished order and hidden items
//! with the default menu and writes only the differences.

use nail_api::editing::EditIssue;
use nail_api::{MenuAnchor, MenuChanges, MenuItem, MenuItemRef};

use crate::l10n::msg;
use crate::write_back::{EditError, LayoutEditor};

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

/// `LayoutPatch::CustomizeMenu`: R10 P1 writes the sparse override; until
/// then the editor's request is refused.
pub(crate) fn customize_menu(
    _editor: &mut LayoutEditor,
    menu: &str,
    _order: &[MenuItemRef],
    _hide: &[MenuItemRef],
) -> Result<(), EditError> {
    Err(EditError::Invalid(
        msg(&EditIssue::UnknownMenu.message_id()).arg("menu", menu),
    ))
}

/// `LayoutPatch::ResetMenu`: R10 P1 removes the file's definition or
/// override of the menu; until then the request is refused.
pub(crate) fn reset_menu(_editor: &mut LayoutEditor, menu: &str) -> Result<(), EditError> {
    Err(EditError::Invalid(
        msg(&EditIssue::UnknownMenu.message_id()).arg("menu", menu),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nail_api::{ActionItem, MenuMove};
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
}
