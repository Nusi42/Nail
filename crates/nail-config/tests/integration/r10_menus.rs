//! R10 (ADR 0264): `slot` and `hide` in menus and sparse menu changes
//! (`menu "<name>" extends="default" { hide …; move … }`).

use nail_api::menus::{PLUGIN_MENU_SLOT, resolve_menu};
use nail_api::{MenuItem, MenuItemRef};
use pretty_assertions::assert_eq;
use serde_json::json;

use crate::layout::{error, layout};

fn sparse(body: &str) -> String {
    format!("layout \"mine\" extends=\"default\" {{\n{body}\n}}\n")
}

/// The top-level action ids of a merged menu, without separators.
fn actions(items: &[MenuItem]) -> Vec<&str> {
    items
        .iter()
        .filter_map(|i| match i {
            MenuItem::Action(a) => Some(a.action.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn every_default_context_menu_has_the_plugin_slot() {
    let l = layout(&sparse(""));
    let slot = MenuItem::Slot {
        name: PLUGIN_MENU_SLOT.into(),
    };
    for (name, items) in &l.menus {
        if name.starts_with("context:") {
            assert!(items.contains(&slot), "{name} has no slot \"plugins\"");
        }
    }
}

#[test]
fn slots_and_hides_parse_in_menus_and_submenus() {
    let l = layout(&sparse(
        r#"menu "context:composer" {
    item "composer.send"
    submenu "@menu.more" {
        item "composer.set-mode" "plain"
        hide "composer.set-mode html"
    }
    slot "plugins"
    hide "plugin.example.translate"
}"#,
    ));
    let items = &l.menus["context:composer"];
    assert_eq!(
        items[2],
        MenuItem::Slot {
            name: "plugins".into()
        }
    );
    assert_eq!(
        items[3],
        MenuItem::Hide(MenuItemRef::new("plugin.example.translate"))
    );
    let MenuItem::Submenu { items: more, .. } = &items[1] else {
        panic!("submenu expected");
    };
    assert_eq!(
        more[1],
        MenuItem::Hide(MenuItemRef {
            action: "composer.set-mode".into(),
            args: vec![json!("html")],
        })
    );
    // Hidden actions need no definition in `actions`.
    assert!(!l.actions.contains_key("plugin.example.translate"));
}

#[test]
fn slot_and_hide_errors() {
    let err = error(&sparse(r#"menu "context:composer" { slot "widgets"; }"#));
    assert!(err.message.contains("unknown menu slot `widgets`"), "{err}");
    assert_eq!((err.line, err.column), (2, 32));
    let err = error(&sparse(
        r#"menu "context:composer" { hide "Not An Action"; }"#,
    ));
    assert!(err.message.contains("invalid action id"), "{err}");
    // A toolbar's "More" menu has no slots or hides.
    let err = error(&sparse(r#"toolbar "reader" { more { slot "plugins"; }; }"#));
    assert!(err.message.contains("unexpected `slot` in menu"), "{err}");
    let err = error(&sparse(
        r#"toolbar "reader" { more { hide "mail.reply"; }; }"#,
    ));
    assert!(err.message.contains("unexpected `hide` in menu"), "{err}");
}

#[test]
fn sparse_menu_changes_apply_to_the_default_menu() {
    let base = layout(&sparse(""));
    let default_row = &base.menus["context:message-list.row"];
    let l = layout(&sparse(
        r#"menu "context:message-list.row" extends="default" {
    hide "mail.forward"
    hide "plugin.example.translate"
    move "mail.archive" before="mail.reply"
}"#,
    ));
    let row = &l.menus["context:message-list.row"];
    let mut expected: Vec<&str> = actions(default_row)
        .into_iter()
        .filter(|a| *a != "mail.archive")
        .collect();
    expected.insert(0, "mail.archive");
    assert_eq!(actions(row), expected);
    // The hidden items stay in the merged menu (the editor shows them) and
    // the resolved menu leaves them out.
    assert!(actions(row).contains(&"mail.forward"));
    assert!(row.ends_with(&[
        MenuItem::Hide(MenuItemRef::new("mail.forward")),
        MenuItem::Hide(MenuItemRef::new("plugin.example.translate")),
    ]));
    let resolved = resolve_menu(&l, "context:message-list.row", "list").unwrap();
    let json = serde_json::to_string(&resolved.items).unwrap();
    assert!(!json.contains("\"mail.forward\""));
    assert_eq!(resolved.hidden.len(), 2);
    // Other menus are the defaults'.
    assert_eq!(
        l.menus["context:folder-tree"],
        base.menus["context:folder-tree"]
    );
}

#[test]
fn a_whole_menu_and_changes_of_it_replace_each_other() {
    // The later node of the same file wins.
    let l = layout(&sparse(
        r#"menu "context:folder-tree" extends="default" { hide "sync.now"; }
menu "context:folder-tree" { item "mail.compose"; }"#,
    ));
    assert_eq!(actions(&l.menus["context:folder-tree"]), ["mail.compose"]);
    let l = layout(&sparse(
        r#"menu "context:folder-tree" { item "mail.compose"; }
menu "context:folder-tree" extends="default" { hide "sync.now"; }"#,
    ));
    assert!(l.menus["context:folder-tree"].contains(&MenuItem::Hide(MenuItemRef::new("sync.now"))));
    assert!(actions(&l.menus["context:folder-tree"]).contains(&"account.add"));
    // Changes of a menu the base lacks change nothing.
    let l = layout(&sparse(
        r#"menu "context:no-such-part" extends="default" { hide "a.b"; }"#,
    ));
    assert!(!l.menus.contains_key("context:no-such-part"));
}

#[test]
fn sparse_menu_change_errors() {
    let check = |body: &str, needle: &str| {
        let err = error(&sparse(body));
        assert!(err.message.contains(needle), "{needle}: {err}");
    };
    check(
        r#"menu "context:composer" extends="default" { item "composer.send"; }"#,
        "unexpected `item` in menu changes",
    );
    check(
        r#"menu "context:composer" extends="default" { move "composer.send"; }"#,
        "exactly one of before= and after=",
    );
    check(
        r#"menu "context:composer" extends="default" { move "a.b" before="c.d" after="e.f"; }"#,
        "exactly one of before= and after=",
    );
    check(
        r#"menu "context:composer" extends="default" { move "a.b" before="Bad"; }"#,
        "invalid action id",
    );
    check(
        r#"menu "context:composer" extends="other" { }"#,
        "unknown base",
    );
    // Only a file that extends the defaults has a base menu.
    let full = "layout \"full\" {\n    window \"main\" { message-list; }\n    menu \"context:composer\" extends=\"default\" { hide \"a.b\"; }\n}\n";
    let err = error(full);
    assert!(err.message.contains("extends=\"default\""), "{err}");
}
