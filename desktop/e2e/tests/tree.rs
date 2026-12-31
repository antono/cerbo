//! The rows of the sidebar: what they show, keys, collapsing, and changes made
//! elsewhere. Order and drags are in `tree_order.rs`.
mod tree_support;

use cerbo_gtk_e2e::*;
use serde_json::json;
use std::time::Instant;
use tree_support::*;

#[test]
fn the_vault_is_a_tree_and_a_click_opens() {
    let Small { app, alpha, own, .. } = small();
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
    app.click(&row(&alpha));
    expect_open(&app, &alpha);
    app.screenshot("tree-light.png");
    app.click(&folder("notes"));
    expect_rows(&app, &["notes/", "Alpha", "Beta", "Index"]);
    app.click(&folder("notes"));
    app.click(&row(&own));
    expect_open(&app, &own);
}

#[test]
fn names_sort_as_people_count_and_a_stored_order_wins() {
    let Small { app, .. } = small_with(Setup::new().vault(), |setup| {
        for title in ["Part 10", "part 2"] {
            add_page(setup.root(), &setup.vault_path(), title, Some("book/deep"), "# x\n");
        }
        let ctx = vault_ctx(setup.root(), &setup.vault_path());
        cerbo_core::tree::folder_create(&ctx, "zoo/empty").unwrap();
        cerbo_core::tree::folder_set_order(
            &ctx,
            "",
            vec!["zoo/".into(), "00000000-0000-4000-8000-000000000138".into()],
        )
        .unwrap();
    });
    expect_rows(
        &app,
        &["zoo/", "zoo/empty/", "book/", "book/deep/", "part 2", "Part 10", "notes/", "Own", "Alpha", "Beta", "Index"],
    );
}

#[test]
fn keys_walk_the_rows_without_opening_them() {
    let Small { app, alpha, beta, own } = small();
    app.click(&row(&alpha));
    expect_open(&app, &alpha);
    app.wait_state("mode", &json!("Preview"));
    for (key, expected) in [
        ("j", row(&beta)),
        ("k", row(&alpha)),
        ("Up", row(&own)),
        ("h", folder("notes")),
        ("Right", row(&own)),
        ("Left", folder("notes")),
        ("shift+Tab", row(TEST_PAGE)),
        ("Tab", folder("notes")),
        ("shift+J", row(&own)),
        ("shift+K", folder("notes")),
    ] {
        app.key(key);
        expect_focus(&app, &expected);
    }
    assert_eq!(app.state("open"), json!(alpha), "only the focus moved");
    app.key("Left");
    expect_rows(&app, &["notes/", "Alpha", "Beta", "Index"]);
    app.key("l");
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
    app.key(" ");
    expect_rows(&app, &["notes/", "Alpha", "Beta", "Index"]);
    expect_focus(&app, &folder("notes"));
    app.key("Return");
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
    app.key("j");
    app.key(" ");
    app.settle();
    assert_eq!(app.state("open"), json!(alpha), "space does nothing on a note");
    app.key("Return");
    expect_open(&app, &own);
}

#[test]
fn next_and_previous_note_go_round_the_visible_rows() {
    let Small { app, alpha, beta, .. } = small();
    app.click(&folder("notes"));
    expect_rows(&app, &["notes/", "Alpha", "Beta", "Index"]);
    app.click(&row(&beta));
    expect_open(&app, &beta);
    // Not a row but the page has the focus: then J is the page's key.
    app.click("area-preview-preview");
    app.key("shift+J");
    expect_open(&app, TEST_PAGE);
    app.key("shift+J");
    expect_open(&app, &alpha);
    app.key("shift+K");
    expect_open(&app, TEST_PAGE);
}

#[test]
fn collapsed_folders_stay_so_and_opening_a_note_shows_it() {
    let Small { mut app, alpha, own, .. } = small();
    app.click(&row(&alpha));
    expect_open(&app, &alpha);
    app.click(&folder("notes"));
    expect_settings(&app, "\"notes\"");
    let kept = saved(&app);
    let again = small_with(Setup::new().vault(), |setup| setup.config("ui.toml", &kept)).app;
    expect_rows(&again, &["notes/", "Alpha", "Beta", "Index"]);
    drop(again);
    // Opened from elsewhere, its folder opens and it is marked.
    let link = format!("cerbo:///{own}");
    let second = app.start_again(&[&link]);
    assert!(app.wait_exit_of(second).success());
    expect_open(&app, &own);
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
}

#[test]
fn what_other_programs_change_appears_and_a_text_does_not_disturb() {
    let Small { app, alpha, .. } = small();
    let vault = app.vault();
    let made = add_page(app.root(), &vault, "Made outside", Some("from/afar"), "# Made outside\n");
    app.get(&row(&made));
    expect_rows(&app, &["from/", "from/afar/", "Made outside", "notes/", "Own", "Alpha", "Beta", "Index"]);
    let ctx = vault_ctx(app.root(), &vault);
    cerbo_core::object::object_rename(&ctx, &alpha, "Zeta").unwrap();
    expect_rows(&app, &["from/", "from/afar/", "Made outside", "notes/", "Own", "Beta", "Index", "Zeta"]);
    cerbo_core::object::object_delete(&ctx, &made).unwrap();
    expect_rows(&app, &["notes/", "Own", "Beta", "Index", "Zeta"]);
}

/// A database, a canvas, an ontology, a memory, and an attachment in the
/// folder `img`.
fn some_of_each(setup: &Setup) {
    let ctx = vault_ctx(setup.root(), &setup.vault_path());
    let no_query = |_: &str| Ok(Vec::new());
    for (kind, title) in [("Database", "Data"), ("Canvas", "Drawing")] {
        let kind = kind.parse_type();
        cerbo_core::object::object_create_typed(&ctx, kind, title, None, &no_query).unwrap();
    }
    cerbo_core::object::attachment_add_bytes_in(&ctx, "map.png", Some("img".into()), PNG).unwrap();
    cerbo_core::ontology::create(&ctx, "trip", Some("Words")).unwrap();
    let rule = cerbo_core::memory::MemoryInput {
        uuid: None,
        title: "Rule".into(),
        description: "How to write".into(),
        kind: "feedback".into(),
        body: "Short.".into(),
    };
    cerbo_core::memory::memory_write(&ctx, &rule).unwrap();
}

#[test]
fn every_type_has_a_row_and_the_filter_hides_types() {
    let Small { app, .. } = small_with(Setup::new().vault(), some_of_each);
    // Attachments and memories are hidden at first, and a folder with nothing
    // else too.
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Data", "Drawing", "Index", "Words"]);
    assert!(app.get("tree-filter").has_class("accent"));
    app.click("tree-filter");
    app.click_text("Attachments");
    expect_rows(&app, &["img/", "map.png", "notes/", "Own", "Alpha", "Beta", "Data", "Drawing", "Index", "Words"]);
    // The list stays open for the next one.
    app.click_text("Notes");
    expect_rows(&app, &["img/", "map.png", "Data", "Drawing", "Words"]);
    app.click_text("Notes");
    expect_rows(&app, &["img/", "map.png", "notes/", "Own", "Alpha", "Beta", "Data", "Drawing", "Index", "Words"]);
    app.click_text("Databases");
    expect_rows(&app, &["img/", "map.png", "notes/", "Own", "Alpha", "Beta", "Drawing", "Index", "Words"]);
    app.click_text("Agent memories");
    app.wait("the memory", || rows(&app).contains(&"Rule".to_owned()).then_some(()));
    app.screenshot("tree-filter.png");
    app.click_text("Agent memories");
    app.wait("the memory to go", || (!rows(&app).contains(&"Rule".to_owned())).then_some(()));
    app.key("Escape");
    app.gone("tree-filter-menu");
    expect_settings(&app, "Database");
    let kept = saved(&app);
    let again = small_with(Setup::new().vault(), |setup| {
        some_of_each(setup);
        setup.config("ui.toml", &kept);
    });
    expect_rows(&again.app, &["img/", "map.png", "notes/", "Own", "Alpha", "Beta", "Drawing", "Index", "Words"]);
}

trait ParseType {
    fn parse_type(self) -> cerbo_core::object::ObjectType;
}

impl ParseType for &str {
    fn parse_type(self) -> cerbo_core::object::ObjectType {
        cerbo_core::object::ObjectType::ALL.into_iter().find(|t| format!("{t:?}") == self).unwrap()
    }
}

/// One black point.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8,
    4, 0, 0, 0, 0xb5, 0x1c, 0x0c, 0x02, 0, 0, 0, 0x0b, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x64, 0x60, 0, 0, 0,
    6, 0, 2, 0x30, 0x81, 0xd0, 0x2f, 0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

#[test]
fn a_window_without_a_vault_offers_to_add_one() {
    let app = App::start();
    app.get_text("Add a vault to get started.");
    app.get("tree-add-vault");
}

/// The folder and the file name of note `i` of the large vault.
fn place(i: usize) -> (String, String) {
    (format!("area {}/part {}", i / 137, i % 7), format!("Note {i:04}"))
}

#[test]
fn a_vault_of_1370_notes_is_quick() {
    let Small { app, alpha, beta, .. } = small_with(Setup::new().vault(), |setup| {
        let ctx = vault_ctx(setup.root(), &setup.vault_path());
        for i in 0..1366 {
            let (folder, title) = place(i);
            cerbo_core::page::page_create_with_metadata(&ctx, title, None, Some(folder)).unwrap();
        }
    });
    app.wait_state("objects", &json!(1370));
    // Only what is on screen has widgets.
    let made =
        app.tree().iter().filter(|n| n.name().starts_with("tree-row-") || n.name().starts_with("tree-folder-")).count();
    assert!(made < 300, "{made} rows were made");

    app.click(&row(TEST_PAGE));
    expect_open(&app, TEST_PAGE);
    app.key("Home");
    app.wait("the first folder", || app.find(&folder("area 0")).filter(Node::visible));
    app.click(&folder("area 0"));
    app.click(&folder("area 1"));
    let start = Instant::now();
    for _ in 0..30 {
        app.key("j");
    }
    app.settle();
    let keys = start.elapsed();
    let start = Instant::now();
    app.key("End");
    app.wait("the last rows", || app.find(&row(&beta)).filter(Node::visible));
    let end = start.elapsed();
    let start = Instant::now();
    app.click(&row(&beta));
    app.key("alt+Up");
    app.wait("the new order", || {
        let (a, b) = (app.find(&row(&alpha))?, app.find(&row(&beta))?);
        (b.bounds()[1] < a.bounds()[1]).then_some(())
    });
    let moved = start.elapsed();
    assert!(
        [keys, end, moved].iter().all(|t| t.as_secs() < 5),
        "30 keys {keys:?}, to the end {end:?}, move a row {moved:?}"
    );
    app.screenshot("tree-large.png");
}

#[test]
fn on_a_phone_the_tree_covers_the_page_and_a_choice_closes_it() {
    let Small { app, alpha, .. } = small();
    app.as_phone();
    app.wait_state("treeShown", &json!(false));
    app.key("ctrl+\\");
    app.wait_state("treeShown", &json!(true));
    for name in ["view-switcher-select", "tree-filter", "trash-button", &row(&alpha)] {
        app.expect_on_screen(name);
    }
    app.screenshot("tree-phone.png");
    app.click(&row(&alpha));
    expect_open(&app, &alpha);
    app.wait_state("treeShown", &json!(false));
}

#[test]
fn looks_right_in_the_dark() {
    let Small { app, alpha, .. } =
        small_with(Setup::new().vault().env("ADW_DEBUG_COLOR_SCHEME", "prefer-dark"), |_| {});
    app.click(&row(&alpha));
    expect_open(&app, &alpha);
    app.right_click(&folder("notes"));
    app.get_text("New Note Here");
    app.screenshot("tree-dark.png");
}

#[test]
fn a_filter_that_hides_all_says_so() {
    let Small { app, .. } = small();
    assert!(!app.get("tree-filter").has_class("accent"));
    app.click("tree-filter");
    app.click_text("Notes");
    app.key("Escape");
    app.gone("tree-filter-menu");
    app.get_text("Everything Is Hidden");
    app.wait("the setting", || saved(&app).contains("\"Note\"").then_some(()));
    app.screenshot("tree-all-hidden.png");
    app.click("tree-show-all");
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
    app.wait("the filter to be off", || (!app.get("tree-filter").has_class("accent")).then_some(()));
    app.wait("the setting", || (!saved(&app).contains("\"Note\"")).then_some(()));
}

/// The list's own widget around the row of this name, which has its role.
fn item_of(app: &App, name: &str) -> Node {
    let tree = app.tree();
    let at = tree.iter().position(|n| n.name() == name && n.visible()).expect(name);
    tree.into_iter().nth(at - 1).unwrap()
}

#[test]
fn assistive_technology_finds_a_tree() {
    let Small { app, alpha, own, .. } = small_with(Setup::new().vault().accessible(), |_| {});
    assert_eq!(app.get("tree-list").0["role"], "Tree");
    for name in [row(&alpha), row(&own), folder("notes")] {
        assert_eq!(item_of(&app, &name).0["role"], "TreeItem", "{name}");
    }
    app.click(&row(&alpha));
    app.wait("the open row", || (item_of(&app, &row(&alpha)).0["selected"] == true).then_some(()));
    assert_eq!(item_of(&app, &row(&own)).0["selected"], false);
    assert_eq!(app.get(&folder("notes")).0["tooltip"], "notes");
}

#[test]
fn an_object_opens_by_what_can_show_it() {
    let (mut memory, mut zip, mut canvas) = (String::new(), String::new(), String::new());
    let setup = Setup::new().vault();
    let (bin, opened) = (setup.root().join("bin"), setup.root().join("opened"));
    std::fs::create_dir(&bin).unwrap();
    let opener = bin.join("xdg-open");
    std::fs::write(&opener, format!("#!/bin/sh\necho \"$1\" >> '{}'\n", opened.display())).unwrap();
    std::fs::set_permissions(&opener, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    let setup = setup.env("PATH", format!("{}:{path}", bin.display()));
    let Small { app, .. } = small_with(setup, |setup| {
        some_of_each(setup);
        let ctx = vault_ctx(setup.root(), &setup.vault_path());
        zip = cerbo_core::object::attachment_add_bytes_in(&ctx, "list.zip", None, b"137").unwrap();
        let all = cerbo_core::object::object_list(&ctx).unwrap();
        let of = |title: &str| all.iter().find(|o| o.title == title).unwrap().uuid.clone();
        (memory, canvas) = (of("Rule"), of("Drawing"));
    });
    app.click("tree-filter");
    app.click_text("Agent memories");
    app.click_text("Attachments");
    app.key("Escape");
    app.gone("tree-filter-menu");
    app.click(&row(&memory));
    expect_open(&app, &memory);
    app.wait_state("mainView", &json!("preview"));
    app.click(&row(&canvas));
    app.wait_state("mainView", &json!("canvas"));
    // What the app cannot show opens in another one, and the page stays.
    app.click(&row(&zip));
    app.wait("the other program", || {
        std::fs::read_to_string(&opened).ok().filter(|t| t.lines().any(|l| l.ends_with("list.zip")))
    });
    assert_eq!(app.state("open"), json!(canvas));
}
