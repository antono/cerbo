//! Views of the person's own in the sidebar: choosing, reading, editing,
//! making, naming and deleting them.
mod tree_support;

use cerbo_core::view::{ViewNode, view_nodes};
use cerbo_gtk_e2e::*;
use serde_json::json;
use tree_support::*;

/// The rows of a view are named by their place.
fn place(at: &str) -> String {
    format!("tree-node-~{at}")
}

fn folder_at(at: &str) -> String {
    format!("tree-folder-~{at}")
}

struct Shelf {
    small: Small,
    view: String,
}

/// The view Shelf: the folder Cities with Beta and Alpha, then Beta again,
/// a page that is gone, a query for Own, and Index.
fn shelf() -> Shelf {
    shelf_with(true)
}

fn shelf_with(gone_too: bool) -> Shelf {
    let mut made = String::new();
    let small = small_with(Setup::new().vault(), |setup| {
        let all = cerbo_core::object::object_list(&vault_ctx(setup.root(), &setup.vault_path())).unwrap();
        let of = |title: &str| node(&all.iter().find(|o| o.title == title).unwrap().uuid);
        let gone = add_page(setup.root(), &setup.vault_path(), "Gone", None, "# Gone\n");
        let query = "SELECT ?page WHERE { ?page schema:name \"Own\" }";
        let mut nodes = vec![
            ViewNode::Folder { name: "Cities".into(), children: vec![of("Beta"), of("Alpha")] },
            of("Beta"),
            ViewNode::Query { name: "Found".into(), sparql: query.into() },
            node(TEST_PAGE),
        ];
        if gone_too {
            nodes.insert(2, node(&gone));
        }
        made = view(setup, "Shelf", &nodes);
        view(setup, "Attic", &[]);
        std::fs::remove_dir_all(setup.vault_path().join("vault").join(gone)).unwrap();
    });
    Shelf { small, view: made }
}

const ROWS: [&str; 8] = ["Cities", "Beta", "Alpha", "Beta", "Missing page", "Found", "Own", "Index"];

fn stored(app: &App, view: &str) -> Vec<ViewNode> {
    view_nodes(&ctx(app), view).unwrap()
}

#[test]
fn a_view_shows_its_own_structure_and_is_remembered() {
    let Shelf { small: Small { mut app, beta, .. }, view } = shelf();
    app.click("view-switcher-select");
    assert_eq!(labels(&entries(&app, "view-switcher-menu")), ["All Notes", "Attic", "Shelf"]);
    app.key("Escape");
    app.gone("view-switcher-menu");
    app.get("tree-filter");
    assert!(app.find("view-menu").is_none(), "All Notes cannot be renamed or deleted");
    show_view(&app, "Shelf");
    expect_rows(&app, &ROWS);
    app.wait_state("activeView", &json!(view));
    app.gone("tree-filter");
    app.get("view-menu");
    // The same object in two places is marked in both.
    app.click(&place("1"));
    expect_open(&app, &beta);
    let marked = || {
        let tree = app.tree();
        tree.windows(2).filter(|w| w[0].0["selected"] == true && w[1].name().starts_with("tree-node-")).count()
    };
    app.wait("both rows of Beta", || (marked() == 2).then_some(()));
    app.screenshot("tree-view.png");
    // A page that is gone does not open.
    app.click(&place("2"));
    app.settle();
    assert_eq!(app.state("open"), json!(beta));
    // Folders open again with the next start: their state is not kept.
    app.click(&folder_at("0"));
    expect_rows(&app, &["Cities", "Beta", "Missing page", "Found", "Own", "Index"]);
    expect_settings(&app, &view);
    app.key("ctrl+q");
    assert!(app.wait_exit());
    app.reopen(&[]);
    ready(&app);
    expect_rows(&app, &ROWS);
    show_view(&app, "All Notes");
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
    show_view(&app, "Attic");
    app.get_text("Nothing in This View");
}

#[test]
fn a_remembered_view_that_is_gone_gives_way_to_all_notes() {
    let gone = "00000000-0000-4000-8000-000000000138";
    let Small { app, .. } = small_with(Setup::new().vault(), |setup| {
        setup.config(
            "ui.toml",
            &format!("[windowBounds]\nwidth = 1200.0\nheight = 760.0\n\n[activeViews]\n\"{VAULT_ID}\" = \"{gone}\"\n"),
        );
    });
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
    app.wait_state("activeView", &json!(null));
    app.wait("the entry to go", || (!saved(&app).contains(gone)).then_some(()));
}

#[test]
fn a_query_shows_a_part_of_many_and_says_what_is_wrong() {
    let Small { app, .. } = small_with(Setup::new().vault(), |setup| {
        let ctx = vault_ctx(setup.root(), &setup.vault_path());
        for i in 1..=140 {
            cerbo_core::page::page_create_with_metadata(&ctx, format!("Item {i:03}"), None, Some("items".into()))
                .unwrap();
        }
        let query = |name: &str, sparql: &str| ViewNode::Query { name: name.into(), sparql: sparql.into() };
        let many = "SELECT ?page WHERE { ?page schema:name ?name . FILTER(STRSTARTS(STR(?name), \"Item \")) }";
        view(setup, "Queries", &[query("Broken", "SELECT ?page WHERE { nonsense"), query("Many", many)]);
    });
    show_view(&app, "Queries");
    app.get_text("137 of 140");
    let note = app.wait("the error", || app.tree().into_iter().find(|n| n.visible() && n.text() == "Query failed"));
    assert!(note.has_class("error"));
    assert!(note.0["tooltip"].as_str().is_some_and(|t| !t.is_empty() && !t.starts_with("error")));
    let height = |at: &str| app.get(&folder_at(at)).bounds()[3];
    assert_eq!(height("0"), height("1"), "a reason of many lines takes one");
    app.screenshot("tree-view-query.png");
    // What a query found has no place of its own to change.
    app.right_click(&place("1/q0"));
    let found = entries(&app, "tree-menu");
    assert!(!labels(&found).iter().any(|l| l.starts_with("Move Up") || *l == "Remove From View"), "{found:?}");
    app.key("Escape");
    app.gone("tree-menu");
    app.right_click(&folder_at("1"));
    assert_eq!(labels(&entries(&app, "tree-menu")), ["Move Up", "Move Down", "Remove From View"]);
}

#[test]
fn rows_of_a_view_have_their_own_menus() {
    let Shelf { small: Small { app, beta, .. }, .. } = shelf();
    show_view(&app, "Shelf");
    expect_rows(&app, &ROWS);
    app.right_click(&place("1"));
    let all = entries(&app, "tree-menu");
    let expected = [
        "Open",
        "Add to Chat",
        "Move to…",
        "Rename…",
        "Copy Link",
        "Move Up",
        "Move Down",
        "Remove From View",
        "Add to View",
        "Move to Trash",
    ];
    assert_eq!(labels(&all), expected);
    app.click_text("Add to View");
    // The view that is shown is not offered.
    app.get_text("Attic");
    app.key("Escape");
    app.gone("tree-menu");
    app.right_click(&place("2"));
    assert_eq!(labels(&entries(&app, "tree-menu")), ["Move Up", "Move Down", "Remove From View"]);
    app.key("Escape");
    app.gone("tree-menu");
    app.right_click(&folder_at("0"));
    let of_folder = entries(&app, "tree-menu");
    assert_eq!(labels(&of_folder), ["Move Up", "Move Down", "Remove From View"]);
    assert!(!can(&of_folder, "Move Up") && can(&of_folder, "Move Down"));
    app.key("Escape");
    app.gone("tree-menu");
    // No hover buttons, and no menu below the rows: a view has no folders.
    let (x, y) = app.get(&place("1")).center();
    app.move_to(x, y);
    app.settle();
    assert!(app.find("tree-hover-delete").is_none());
    let [x, y, _, h] = app.get(&place("4")).bounds();
    app.press_at(3, (x + 40.0, y + h + 90.0));
    app.settle();
    assert!(app.find("tree-menu").is_none());
    choose(&app, &place("2"), "Remove From View");
    expect_rows(&app, &["Cities", "Beta", "Alpha", "Beta", "Found", "Own", "Index"]);
    // The trash takes the object itself, wherever it stands.
    choose(&app, &place("1"), "Move to Trash");
    says(&app, "Moved “Beta” to the trash");
    expect_rows(&app, &["Cities", "Missing page", "Alpha", "Missing page", "Found", "Own", "Index"]);
    assert!(object(&app, &beta).is_none());
}

#[test]
fn a_view_is_edited_by_keys_menu_and_drags_and_nothing_else_changes() {
    let Shelf { small: Small { app, alpha, beta, .. }, view } = shelf_with(false);
    show_view(&app, "Shelf");
    expect_rows(&app, &["Cities", "Beta", "Alpha", "Beta", "Found", "Own", "Index"]);
    app.click(&place("3"));
    expect_open(&app, TEST_PAGE);
    app.key("alt+Up");
    expect_rows(&app, &["Cities", "Beta", "Alpha", "Beta", "Index", "Found", "Own"]);
    // The keyboard goes where the row went.
    expect_focus(&app, &place("2"));
    app.key("Delete");
    expect_rows(&app, &["Cities", "Beta", "Alpha", "Beta", "Found", "Own"]);
    assert!(object(&app, TEST_PAGE).is_some(), "it only left the view");
    choose(&app, &folder_at("2"), "Move Up");
    expect_rows(&app, &["Cities", "Beta", "Alpha", "Found", "Own", "Beta"]);
    // Onto the folder: last in it. Before a row: there.
    app.drag(at(&app, &place("2"), 0.5), at(&app, &folder_at("0"), 0.5));
    expect_rows(&app, &["Cities", "Beta", "Alpha", "Beta", "Found", "Own"]);
    app.drag(at(&app, &place("0/1"), 0.5), at(&app, &place("0/0"), 0.12));
    expect_rows(&app, &["Cities", "Alpha", "Beta", "Beta", "Found", "Own"]);
    // A query takes nothing in: its middle is before or after it.
    app.drag(at(&app, &place("0/0"), 0.5), at(&app, &folder_at("1"), 0.4));
    expect_rows(&app, &["Cities", "Beta", "Beta", "Alpha", "Found", "Own"]);
    // What it found stays where it is.
    app.drag(at(&app, &place("2/q0"), 0.5), at(&app, &folder_at("0"), 0.12));
    app.settle();
    expect_rows(&app, &["Cities", "Beta", "Beta", "Alpha", "Found", "Own"]);
    let nodes = stored(&app, &view);
    assert_eq!(nodes[0], ViewNode::Folder { name: "Cities".into(), children: vec![node(&beta), node(&beta)] });
    assert_eq!(nodes[1], node(&alpha));
    // The folders of the vault are as they were.
    for uuid in [&alpha, &beta] {
        assert_eq!(object(&app, uuid).unwrap().virtual_path, None);
    }
    show_view(&app, "All Notes");
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
}

#[test]
fn objects_join_a_view_from_the_menu_and_when_made_in_it() {
    let Shelf { small: Small { app, alpha, .. }, view } = shelf_with(false);
    for _ in 0..2 {
        app.right_click(&row(&alpha));
        app.click_text("Add to View");
        app.click_text("Shelf");
        says(&app, "Added to “Shelf”");
        app.gone("tree-menu");
    }
    app.wait("Alpha twice", || (stored(&app, &view).iter().filter(|n| **n == node(&alpha)).count() == 2).then_some(()));
    show_view(&app, "Shelf");
    app.wait("the rows", || (rows(&app).len() == 9).then_some(()));
    app.key("ctrl+n");
    app.wait_state("mode", &json!("Write"));
    app.wait("the new note in the view", || (rows(&app).last().map(String::as_str) == Some("Untitled")).then_some(()));
    let made = app.state("open").as_str().unwrap().to_owned();
    assert_eq!(stored(&app, &view).last(), Some(&node(&made)));
    assert_eq!(object(&app, &made).unwrap().virtual_path, None);
}

#[test]
fn shift_j_steps_through_the_rows_of_the_view() {
    let Shelf { small: Small { app, beta, own, .. }, .. } = shelf();
    show_view(&app, "Shelf");
    expect_rows(&app, &ROWS);
    app.click(&place("4"));
    expect_open(&app, TEST_PAGE);
    app.click("area-preview-preview");
    // Backwards: past the query to what it found, then over the missing page.
    app.key("shift+K");
    expect_open(&app, &own);
    app.key("shift+K");
    expect_open(&app, &beta);
}

#[test]
fn a_new_view_is_named_at_once_renamed_and_deleted_with_a_way_back() {
    let Small { app, .. } = small();
    let [x, y, _, h] = app.get(&row(TEST_PAGE)).bounds();
    app.press_at(3, (x + 40.0, y + h + 90.0));
    app.click_text("New View");
    app.get("rename-view-dialog");
    assert_eq!(app.get("rename-view-title").text(), "Untitled view");
    in_field(&app, "rename-view-title");
    // Escape keeps the name it has.
    app.key("Escape");
    app.gone("rename-view-dialog");
    assert_eq!(app.get("view-switcher-title").text(), "Untitled view");
    app.get_text("Nothing in This View");
    let made = app.state("activeView").as_str().unwrap().to_owned();
    app.click("view-menu");
    assert_eq!(labels(&entries(&app, "view-menu-menu")), ["Rename View…", "Move View to Trash"]);
    app.click_text("Rename View…");
    // All of the old name is selected.
    type_in(&app, "rename-view-title", "Reading_list 137");
    app.screenshot("tree-rename-view.png");
    app.key("Return");
    app.gone("rename-view-dialog");
    app.wait("the new name", || (app.get("view-switcher-title").text() == "Reading_list 137").then_some(()));
    app.click("view-switcher-select");
    assert_eq!(labels(&entries(&app, "view-switcher-menu")), ["All Notes", "Reading_list 137"]);
    app.key("Escape");
    app.gone("view-switcher-menu");

    app.click("view-menu");
    app.click_text("Move View to Trash");
    says(&app, "Moved the view “Reading_list 137” to the trash");
    app.wait("All Notes", || (app.get("view-switcher-title").text() == "All Notes").then_some(()));
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
    app.wait("the setting to go", || (!saved(&app).contains(&made)).then_some(()));
    app.click_text("Undo");
    app.wait("the view to be back", || view_nodes(&ctx(&app), &made).ok());
    app.wait("the view in the list", || {
        app.click("view-switcher-select");
        let offered = entries(&app, "view-switcher-menu").iter().any(|(label, _)| label == "Reading_list 137");
        app.key("Escape");
        app.gone("view-switcher-menu");
        offered.then_some(())
    });
}

#[test]
fn a_view_that_cannot_be_read_says_why() {
    let Shelf { small: Small { app, .. }, view } = shelf();
    std::fs::write(app.vault().join("vault").join(&view).join("view.toml"), "137 = [").unwrap();
    show_view(&app, "Shelf");
    app.get("view-error");
    app.get_text("This View Could Not Be Loaded");
    app.get_text("Its file has a mistake. Correct it in a text editor.");
    assert!(app.find("view-error-reason").is_none(), "the reason of the parser waits");
    app.click_text("Details");
    app.wait("the reason", || app.find("view-error-reason").filter(|n| n.text().contains("view.toml")));
    app.screenshot("tree-view-error.png");
    show_view(&app, "All Notes");
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
}

#[test]
fn a_view_among_the_backlinks_opens_in_the_sidebar() {
    let Shelf { small: Small { app, alpha, .. }, view } = shelf();
    app.click(&row(&alpha));
    expect_open(&app, &alpha);
    app.key("ctrl+alt+2");
    app.click(&format!("backlink-{view}"));
    app.wait_state("activeView", &json!(view));
    expect_rows(&app, &ROWS);
    assert_eq!(app.state("open"), json!(alpha), "the page stays");
}

#[test]
fn an_old_tree_file_becomes_the_layout_of_the_default_view() {
    let Small { app, .. } = small_with(Setup::new().vault(), |setup| {
        std::fs::write(setup.vault_path().join("tree.toml"), "pinned = [\"archive/2025\"]\n").unwrap();
    });
    expect_rows(&app, &["archive/", "archive/2025/", "notes/", "Own", "Alpha", "Beta", "Index"]);
    assert!(!app.vault().join("tree.toml").exists());
    assert_eq!(cerbo_core::tree::tree_layout(&ctx(&app)).unwrap().pinned, ["archive/2025"]);
}

#[test]
fn a_broken_layout_is_said_and_the_tree_still_shows() {
    let Small { app, .. } = small_with(Setup::new().vault(), |setup| {
        let ctx = vault_ctx(setup.root(), &setup.vault_path());
        cerbo_core::tree::folder_create(&ctx, "pinned").unwrap();
        std::fs::write(cerbo_core::tree::layout_path(&ctx).unwrap().unwrap(), "137 = [").unwrap();
    });
    says(&app, "Could not read the order of the sidebar");
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
}

#[test]
fn views_on_a_phone_and_in_the_dark() {
    let setup = Setup::new().vault().env("ADW_DEBUG_COLOR_SCHEME", "prefer-dark");
    let Small { app, alpha, .. } = small_with(setup, |setup| {
        view(setup, "Shelf", &[node(TEST_PAGE)]);
    });
    app.as_phone();
    app.wait_state("treeShown", &json!(false));
    app.key("ctrl+\\");
    app.wait_state("treeShown", &json!(true));
    app.right_click(&row(&alpha));
    app.expect_on_screen("tree-menu");
    app.key("Escape");
    app.gone("tree-menu");
    show_view(&app, "Shelf");
    for name in ["view-switcher-select", "view-menu", &place("0")] {
        app.expect_on_screen(name);
    }
    app.screenshot("tree-view-phone-dark.png");
    app.click("view-menu");
    app.click_text("Rename View…");
    for name in ["rename-view-title", "rename-view-submit", "rename-view-cancel"] {
        app.expect_on_screen(name);
    }
    app.screenshot("tree-rename-view-phone.png");
}
