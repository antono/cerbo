//! What can be done with a row: its menu, its buttons and its keys, with the
//! dialogs they open.
mod agent_kit;
mod tree_support;

use cerbo_core::object::{ObjectType, attachment_add_bytes_in};
use cerbo_gtk_e2e::*;
use serde_json::json;
use tree_support::*;

/// Right-click where no row is.
fn space_menu(app: &App, last: &str) {
    let [x, y, _, h] = app.get(last).bounds();
    app.press_at(3, (x + 40.0, y + h + 90.0));
    app.get("tree-menu");
}

fn close_menu(app: &App) {
    app.key("Escape");
    app.gone("tree-menu");
}

/// The uuid of the object that opened after `before`.
fn opened(app: &App, before: &str) -> String {
    app.wait("a new object", || app.state("open").as_str().filter(|u| *u != before).map(str::to_owned))
}

#[test]
fn the_menus_have_their_entries_in_order_and_the_ends_are_off() {
    let Small { app, alpha, .. } = small_with(Setup::new().vault(), |setup| {
        view(setup, "Shelf", &[]);
    });
    app.right_click(&row(&alpha));
    let all = entries(&app, "tree-menu");
    let expected = [
        "Open",
        "Add to Chat",
        "Move to…",
        "Rename…",
        "Copy Link",
        "Move Up",
        "Move Down",
        "Add to View",
        "Move to Trash",
    ];
    assert_eq!(labels(&all), expected);
    assert!(all.iter().all(|(_, on)| *on), "{all:?}");
    app.screenshot("tree-menu.png");
    close_menu(&app);

    app.right_click(&row(TEST_PAGE));
    let last = entries(&app, "tree-menu");
    assert!(can(&last, "Move Up") && !can(&last, "Move Down"));
    close_menu(&app);

    app.right_click(&folder("notes"));
    let of_folder = entries(&app, "tree-menu");
    let expected = [
        "New Note Here",
        "New Database Here",
        "New Canvas Here",
        "New Folder Here…",
        "Rename Folder…",
        "Move Up",
        "Move Down",
    ];
    assert_eq!(labels(&of_folder), expected);
    assert!(!can(&of_folder, "Move Up") && can(&of_folder, "Move Down"));
    close_menu(&app);

    space_menu(&app, &row(TEST_PAGE));
    let of_space = entries(&app, "tree-menu");
    assert_eq!(labels(&of_space), ["New Note", "New View", "New Database", "New Canvas", "New Folder…"]);
    app.click_text("New Folder…");
    app.get("new-folder-dialog");
    in_field(&app, "new-folder-path");
    assert_eq!(app.get("new-folder-path").text(), "");
}

#[test]
fn a_menu_works_from_the_keyboard() {
    let Small { app, alpha, own, .. } = small();
    app.click(&row(&alpha));
    expect_open(&app, &alpha);
    app.wait_state("mode", &json!("Preview"));
    app.key("shift+F10");
    app.get("tree-menu");
    expect_marked(&app, "Open");
    for (key, entry) in [
        ("j", "Add to Chat"),
        ("Down", "Move to…"),
        ("k", "Add to Chat"),
        ("Up", "Open"),
        ("k", "Move to Trash"),
        ("j", "Open"),
    ] {
        app.key(key);
        expect_marked(&app, entry);
    }
    close_menu(&app);
    expect_focus(&app, &row(&alpha));
    // What cannot be chosen is passed over: the first row does not move up.
    // The pointer would mark the entry that comes to lie under it.
    app.move_to(700.0, 500.0);
    app.key("Home");
    expect_focus(&app, &folder("notes"));
    app.key("Menu");
    app.get("tree-menu");
    for _ in 0..4 {
        app.key("j");
    }
    expect_marked(&app, "Rename Folder…");
    app.key("j");
    expect_marked(&app, "Move Down");
    close_menu(&app);
    // A letter is the access key of an entry, not a key of the page.
    app.click(&row(&own));
    expect_open(&app, &own);
    app.right_click(&row(&alpha));
    expect_marked(&app, "Open");
    app.key("r");
    app.get("rename-dialog");
    assert_eq!(app.get("rename-title").text(), "Alpha");
    in_field(&app, "rename-title");
    app.key("Escape");
    app.gone("rename-dialog");
    // A click elsewhere closes a menu and does nothing else.
    app.right_click(&row(&alpha));
    app.get("tree-menu");
    let (x, y) = app.get("area-preview-preview").center();
    app.press_at(1, (x, y));
    app.gone("tree-menu");
    assert_eq!(app.state("open"), json!(own));
}

#[test]
fn a_link_is_copied_and_an_object_goes_to_the_chat() {
    let setup = agent_kit::setup(&json!({ "turns": [[{ "do": "text", "text": "137" }]] }));
    let mut odd = String::new();
    let Small { app, .. } = small_with(setup, |setup| {
        odd = add_page(setup.root(), &setup.vault_path(), "Odd [137]", None, "# Odd\n");
    });
    choose(&app, &row(&odd), "Copy Link");
    app.get_text("Link copied");
    assert_eq!(app.copied(), format!("[Odd \\[137\\]](cerbo:///{odd})"));
    choose(&app, &row(&odd), "Add to Chat");
    app.wait_state("panel", &json!("agent"));
    app.wait("the chip", || app.find("agent-context-label").filter(|n| n.text() == "Odd [137]"));
}

#[test]
fn new_objects_are_made_in_the_folder_of_the_menu() {
    let Small { app, .. } = small();
    choose(&app, &folder("notes"), "New Note Here");
    let note = opened(&app, TEST_PAGE);
    app.wait_state("mode", &json!("Write"));
    // Its title is selected, so that typing names it.
    app.wait("the selected title", || {
        app.state("text").as_str().is_some_and(|t| t.starts_with("# Untitled")).then_some(())
    });
    app.settle();
    app.type_text("Trip 137");
    app.wait("the typed title", || {
        app.state("text").as_str().is_some_and(|t| t.starts_with("# Trip 137")).then_some(())
    });
    choose(&app, &folder("notes"), "New Database Here");
    let database = opened(&app, &note);
    app.wait_state("mainView", &json!("database"));
    choose(&app, &folder("notes"), "New Canvas Here");
    let canvas = opened(&app, &database);
    app.wait_state("mainView", &json!("canvas"));
    for (uuid, kind, title) in [
        (&note, ObjectType::Note, None),
        (&database, ObjectType::Database, Some("Untitled database")),
        (&canvas, ObjectType::Canvas, Some("Untitled canvas")),
    ] {
        let made = object(&app, uuid).unwrap();
        assert_eq!((made.object_type, made.virtual_path.as_deref()), (kind, Some("notes")));
        assert!(title.is_none_or(|t| t == made.title), "{made:?}");
        app.get(&row(uuid));
    }
    // Below the rows: at the root.
    space_menu(&app, &row(TEST_PAGE));
    app.click_text("New Note");
    let root = opened(&app, &canvas);
    assert_eq!(object(&app, &root).unwrap().virtual_path, None);
}

#[test]
fn the_buttons_of_a_row_show_under_the_pointer() {
    let Small { app, alpha, own, .. } = small();
    let over = |name: &str| {
        let (x, y) = app.get(name).center();
        app.move_to(x, y);
        app.settle();
    };
    over(&row(&alpha));
    for (button, tooltip) in
        [("tree-hover-move", "Move to…"), ("tree-hover-rename", "Rename…"), ("tree-hover-delete", "Move to Trash")]
    {
        assert_eq!(app.get(button).0["tooltip"], json!(tooltip));
    }
    assert!(app.find("tree-hover-new").is_none());
    app.screenshot("tree-hover.png");
    app.click("tree-hover-move");
    app.get("move-dialog");
    in_field(&app, "move-path");
    app.key("Escape");
    app.gone("move-dialog");
    over(&folder("notes"));
    assert_eq!(app.get("tree-hover-rename").0["tooltip"], json!("Rename Folder…"));
    assert!(app.find("tree-hover-delete").is_none());
    app.click("tree-hover-new");
    let made = opened(&app, TEST_PAGE);
    assert_eq!(object(&app, &made).unwrap().virtual_path.as_deref(), Some("notes"));
    over(&row(&own));
    app.click("tree-hover-delete");
    says(&app, "Moved “Own” to the trash");
}

#[test]
fn delete_moves_to_the_trash_with_a_way_back() {
    let Small { app, alpha, beta, .. } = small();
    // A folder is not deleted by a key.
    app.click(&folder("notes"));
    expect_rows(&app, &["notes/", "Alpha", "Beta", "Index"]);
    app.key("Delete");
    app.settle();
    expect_rows(&app, &["notes/", "Alpha", "Beta", "Index"]);
    app.key("Return");
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
    app.click(&row(&alpha));
    expect_open(&app, &alpha);
    app.key("Delete");
    says(&app, "Moved “Alpha” to the trash");
    expect_rows(&app, &["notes/", "Own", "Beta", "Index"]);
    // It was open: the first note of the list takes its place.
    expect_open(&app, &beta);
    assert_eq!(app.get("trash-count").text(), "1");
    app.screenshot("tree-deleted.png");
    app.click_text("Undo");
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
    app.gone("trash-count");
    // Another object than the open one leaves the page alone.
    choose(&app, &row(&alpha), "Move to Trash");
    expect_rows(&app, &["notes/", "Own", "Beta", "Index"]);
    assert_eq!(app.state("open"), json!(beta));
}

#[test]
fn a_note_and_a_file_are_renamed_in_the_dialog() {
    let mut file = String::new();
    let Small { app, alpha, .. } = small_with(Setup::new().vault(), |setup| {
        let ctx = vault_ctx(setup.root(), &setup.vault_path());
        file = attachment_add_bytes_in(&ctx, "list.zip", None, b"137").unwrap();
    });
    app.click(&row(&alpha));
    expect_open(&app, &alpha);
    app.key("r");
    app.get_text("Rename Note");
    in_field(&app, "rename-title");
    app.key("BackSpace");
    app.wait("the button to wait", || (!app.get("rename-submit").enabled()).then_some(()));
    app.type_text("Zeta");
    app.key("Return");
    app.gone("rename-dialog");
    expect_rows(&app, &["notes/", "Own", "Beta", "Index", "Zeta"]);
    app.wait("the new heading", || app.state("text").as_str().is_some_and(|t| t.starts_with("# Zeta")).then_some(()));

    app.click("tree-filter");
    app.click("tree-filter-attachments");
    app.key("Escape");
    app.gone("tree-filter-menu");
    choose(&app, &row(&file), "Rename…");
    app.get_text("Rename Attachment");
    type_in(&app, "rename-title", "Shopping");
    app.key("Return");
    app.gone("rename-dialog");
    app.wait("the new name", || rows(&app).contains(&"Shopping".to_owned()).then_some(()));
    let renamed = object(&app, &file).unwrap();
    assert_eq!((renamed.title.as_str(), renamed.file.as_deref()), ("Shopping", Some("list.zip")));
}

#[test]
fn r_and_m_without_a_row_are_about_the_page() {
    let Small { app, own, .. } = small();
    app.click(&row(&own));
    expect_open(&app, &own);
    app.wait_state("mode", &json!("Preview"));
    app.click("area-preview-preview");
    app.key("m");
    app.get_text("“Own” is now in “notes”.");
    in_field(&app, "move-path");
    // A path nobody can use is refused while it is typed.
    for wrong in ["/x", "a//b", "a/../b"] {
        app.key("ctrl+a");
        app.type_text(wrong);
        app.wait(wrong, || app.find("move-message").filter(|n| n.text().starts_with("The path has a problem")));
        assert!(!app.get("move-submit").enabled(), "{wrong}");
    }
    // The first Escape may only close the suggestions.
    app.key("Escape");
    app.settle();
    if app.find("move-dialog").is_some() {
        app.key("Escape");
    }
    app.gone("move-dialog");
    app.key("r");
    app.get("rename-dialog");
    assert_eq!(app.get("rename-title").text(), "Own");
    in_field(&app, "rename-title");
    app.key("Escape");
    app.gone("rename-dialog");
    // On a folder both keys rename it.
    for key in ["r", "m"] {
        app.click(&folder("notes"));
        app.key(key);
        app.get("rename-folder-dialog");
        in_field(&app, "rename-folder-name");
        app.key("Escape");
        app.gone("rename-folder-dialog");
    }
}

#[test]
fn a_renamed_folder_stays_collapsed_and_one_with_hidden_files_cannot_go() {
    let Small { app, own, .. } = small_with(Setup::new().vault(), |setup| {
        let ctx = vault_ctx(setup.root(), &setup.vault_path());
        cerbo_core::tree::folder_create(&ctx, "img").unwrap();
        attachment_add_bytes_in(&ctx, "list.zip", Some("img".into()), b"137").unwrap();
        cerbo_core::tree::folder_create(&ctx, "old").unwrap();
    });
    // The folder looks empty, but the filter hides what is in it.
    expect_rows(&app, &["img/", "notes/", "Own", "old/", "Alpha", "Beta", "Index"]);
    app.right_click(&folder("img"));
    assert!(!labels(&entries(&app, "tree-menu")).contains(&"Delete Folder"));
    close_menu(&app);
    choose(&app, &folder("old"), "Delete Folder");
    expect_rows(&app, &["img/", "notes/", "Own", "Alpha", "Beta", "Index"]);
    app.click(&folder("notes"));
    expect_rows(&app, &["img/", "notes/", "Alpha", "Beta", "Index"]);
    app.key("r");
    type_in(&app, "rename-folder-name", "texts");
    app.key("Return");
    app.gone("rename-folder-dialog");
    expect_rows(&app, &["img/", "texts/", "Alpha", "Beta", "Index"]);
    expect_settings(&app, "\"texts\"");
    assert_eq!(object(&app, &own).unwrap().virtual_path.as_deref(), Some("texts"));
}

#[test]
fn reveal_shows_the_row_of_the_open_page() {
    let Small { app, own, .. } = small();
    app.click(&row(&own));
    expect_open(&app, &own);
    app.click(&folder("notes"));
    expect_rows(&app, &["notes/", "Alpha", "Beta", "Index"]);
    app.key("ctrl+\\");
    app.wait_state("treeShown", &json!(false));
    app.click("page-menu");
    app.click_text("Reveal in Sidebar");
    app.wait_state("treeShown", &json!(true));
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
    expect_focus(&app, &row(&own));
}

#[test]
fn the_dialogs_fit_a_phone() {
    let Small { app, alpha, .. } = small();
    app.as_phone();
    app.wait_state("treeShown", &json!(false));
    app.key("ctrl+\\");
    app.wait_state("treeShown", &json!(true));
    for (at, entry, dialog, field) in [
        (row(&alpha), "Rename…", "rename", "rename-title"),
        (row(&alpha), "Move to…", "move", "move-path"),
        (folder("notes"), "New Folder Here…", "new-folder", "new-folder-path"),
        (folder("notes"), "Rename Folder…", "rename-folder", "rename-folder-name"),
    ] {
        app.right_click(&at);
        app.expect_on_screen("tree-menu");
        app.click_text(entry);
        in_field(&app, field);
        for name in [field.to_owned(), format!("{dialog}-submit"), format!("{dialog}-cancel")] {
            app.expect_on_screen(&name);
        }
        app.screenshot(&format!("tree-{dialog}-phone.png"));
        app.click(&format!("{dialog}-cancel"));
        app.gone(&format!("{dialog}-dialog"));
    }
}

#[test]
fn the_commands_make_objects_by_other_words_too() {
    let Small { app, .. } = small();
    for (words, action) in [
        ("create note", "page.new"),
        ("new page", "page.new"),
        ("new view", "object.new.view"),
        ("new database", "object.new.database"),
        ("new canvas", "object.new.canvas"),
        ("new folder", "folder.new"),
    ] {
        app.key("ctrl+shift+p");
        in_field(&app, "search-input");
        app.type_text(words);
        app.get(&format!("search-row-{action}"));
        app.key("Escape");
        app.gone("search-input");
    }
    app.key("ctrl+shift+p");
    in_field(&app, "search-input");
    app.type_text("create note");
    app.get("search-row-page.new");
    app.settle();
    app.key("Return");
    app.wait_state("mainView", &json!("editor"));
    let made = opened(&app, TEST_PAGE);
    assert_eq!(object(&app, &made).unwrap().title, "Untitled");
}
