//! Order and folders by keys, menus and real drags with the mouse.
mod tree_support;

use cerbo_gtk_e2e::*;
use tree_support::*;

const TOP: f64 = 0.12;
const MIDDLE: f64 = 0.5;
const LOWER: f64 = 0.8;

fn drag(app: &App, from: &str, to: &str, part: f64) {
    app.drag(at(app, from, MIDDLE), at(app, to, part));
}

/// Press on the row and go to the point, without letting go.
fn hold_over(app: &App, from: &str, (x, y): (f64, f64)) {
    let start = at(app, from, MIDDLE);
    app.move_to(start.0, start.1);
    app.button(1, true);
    app.move_to(start.0 + 3.0, start.1 + 9.0);
    app.move_to(x, y - 1.0);
    app.move_to(x, y);
    app.settle();
}

#[test]
fn a_row_moves_with_alt_and_an_arrow_and_keeps_the_focus() {
    let Small { app, alpha, beta, .. } = small();
    app.click(&row(&beta));
    expect_open(&app, &beta);
    app.key("alt+Up");
    expect_rows(&app, &["notes/", "Own", "Beta", "Alpha", "Index"]);
    expect_focus(&app, &row(&beta));
    // Faster than the disk: each press counts.
    app.key("alt+j");
    app.key("alt+j");
    expect_rows(&app, &["notes/", "Own", "Alpha", "Index", "Beta"]);
    expect_focus(&app, &row(&beta));
    app.key("alt+Down");
    app.settle();
    expect_rows(&app, &["notes/", "Own", "Alpha", "Index", "Beta"]);
    choose(&app, &row(&alpha), "Move Down");
    expect_rows(&app, &["notes/", "Own", "Index", "Alpha", "Beta"]);
    // It is in the vault, not only on screen.
    let ctx = vault_ctx(app.root(), &app.vault());
    let layout = cerbo_core::tree::tree_layout(&ctx).unwrap();
    assert_eq!(layout.order[""], ["notes/", TEST_PAGE, &alpha, &beta]);
}

#[test]
fn drags_order_rows_and_move_them_into_folders() {
    let Small { app, alpha, beta, own } = small();
    drag(&app, &row(&beta), &row(&alpha), TOP);
    expect_rows(&app, &["notes/", "Own", "Beta", "Alpha", "Index"]);
    assert_ne!(app.state("open"), serde_json::json!(beta), "a drag is no click");
    drag(&app, &row(&alpha), &row(&own), LOWER);
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
    let ctx = vault_ctx(app.root(), &app.vault());
    let folder_of = |uuid: &str| {
        let all = cerbo_core::object::object_list(&ctx).unwrap();
        all.into_iter().find(|o| o.uuid == uuid).unwrap().virtual_path
    };
    assert_eq!(folder_of(&alpha).as_deref(), Some("notes"));
    // Onto a folder: last in it.
    drag(&app, &row(TEST_PAGE), &folder("notes"), MIDDLE);
    expect_rows(&app, &["notes/", "Own", "Alpha", "Index", "Beta"]);
    assert_eq!(folder_of(TEST_PAGE).as_deref(), Some("notes"));
    // The lower edge of an open folder: first in it.
    drag(&app, &row(&alpha), &folder("notes"), 0.9);
    expect_rows(&app, &["notes/", "Alpha", "Own", "Index", "Beta"]);
    // Below all rows: last at the root.
    let [x, y, _, h] = app.get(&row(&beta)).bounds();
    app.drag(at(&app, &row(&own), MIDDLE), (x + 40.0, y + h + 90.0));
    expect_rows(&app, &["notes/", "Alpha", "Index", "Beta", "Own"]);
    assert_eq!(folder_of(&own), None);
}

#[test]
fn a_folder_is_dragged_with_all_in_it() {
    let Small { app, .. } = small_with(Setup::new().vault(), |setup| {
        let ctx = vault_ctx(setup.root(), &setup.vault_path());
        cerbo_core::tree::folder_create(&ctx, "archive").unwrap();
    });
    expect_rows(&app, &["archive/", "notes/", "Own", "Alpha", "Beta", "Index"]);
    drag(&app, &folder("notes"), &folder("archive"), MIDDLE);
    expect_rows(&app, &["archive/", "archive/notes/", "Own", "Alpha", "Beta", "Index"]);
    // Not into itself: no mark while over its own folder, and nothing moves.
    hold_over(&app, &folder("archive"), at(&app, &folder("archive/notes"), MIDDLE));
    assert!(app.get("tree-ghost").visible());
    assert!(app.find("tree-drop-line").is_none_or(|n| !n.visible()));
    assert!(!app.tree().iter().any(|n| n.has_class("tree-drop-inside")));
    app.button(1, false);
    app.settle();
    expect_rows(&app, &["archive/", "archive/notes/", "Own", "Alpha", "Beta", "Index"]);
    app.gone("tree-ghost");
}

#[test]
fn a_drag_shows_where_and_escape_gives_it_up() {
    let Small { app, alpha, beta, .. } = small();
    hold_over(&app, &row(&beta), at(&app, &row(&alpha), TOP));
    let ghost = app.get("tree-ghost");
    assert_eq!(ghost.text(), "Beta");
    let (line, target) = (app.get("tree-drop-line").bounds(), app.get(&row(&alpha)).bounds());
    assert!((line[1] - target[1]).abs() < 12.0 && line[3] <= 3.0, "the line is at {line:?}, the row at {target:?}");
    assert_eq!(app.get("root-drop").text(), "Drop here to move to the root");
    app.screenshot("tree-drag-line.png");
    let (x, y) = at(&app, &folder("notes"), MIDDLE);
    app.move_to(x, y);
    app.settle();
    assert!(app.tree().iter().any(|n| n.has_class("tree-drop-inside")));
    app.screenshot("tree-drag-folder.png");
    app.key("Escape");
    app.gone("tree-ghost");
    app.gone("root-drop");
    app.button(1, false);
    app.settle();
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
    // A press that shakes a little is still a click.
    let (x, y) = at(&app, &row(&beta), MIDDLE);
    app.move_to(x, y);
    app.button(1, true);
    app.move_to(x + 2.0, y + 2.0);
    app.button(1, false);
    expect_open(&app, &beta);
}

#[test]
fn new_rename_and_delete_a_folder() {
    let Small { app, own, .. } = small();
    app.right_click(&folder("notes"));
    app.get_text("New Note Here");
    assert!(app.find_text("Delete Folder").is_none(), "it is not empty");
    app.click_text("New Folder Here…");
    assert_eq!(app.get("new-folder-path").text(), "notes/");
    assert!(!app.get("new-folder-submit").enabled(), "the name is missing");
    type_in(&app, "new-folder-path", "/x");
    app.get("new-folder-message");
    assert!(!app.get("new-folder-submit").enabled());
    app.key("BackSpace");
    app.key("BackSpace");
    app.type_text("inbox");
    app.screenshot("tree-new-folder.png");
    app.key("Return");
    app.gone("new-folder-dialog");
    expect_rows(&app, &["notes/", "notes/inbox/", "Own", "Alpha", "Beta", "Index"]);
    // The same again: core says no, and the dialog stays.
    choose(&app, &folder("notes"), "New Folder Here…");
    type_in(&app, "new-folder-path", "inbox");
    app.click("new-folder-submit");
    app.wait("the reason", || app.get("new-folder-message").text().contains("folder already exists").then_some(()));
    app.key("Escape");
    app.gone("new-folder-dialog");

    app.click(&folder("notes/inbox"));
    app.key("r");
    type_in(&app, "rename-folder-name", "later");
    app.get_text("Everything under “notes/inbox” moves to “notes/later”.");
    app.key("Return");
    app.gone("rename-folder-dialog");
    expect_rows(&app, &["notes/", "notes/later/", "Own", "Alpha", "Beta", "Index"]);
    choose(&app, &folder("notes/later"), "Delete Folder");
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);

    // A slash makes it deeper, and what is in it moves along.
    choose(&app, &folder("notes"), "Rename Folder…");
    type_in(&app, "rename-folder-name", "old/notes");
    app.key("Return");
    expect_rows(&app, &["old/", "old/notes/", "Own", "Alpha", "Beta", "Index"]);
    app.get(&row(&own));
}

#[test]
fn an_object_moves_by_the_dialog_with_suggestions() {
    let Small { app, alpha, beta, .. } = small();
    app.click(&row(&alpha));
    expect_open(&app, &alpha);
    app.key("m");
    app.get_text("“Alpha” is now in the root.");
    type_in(&app, "move-path", "no");
    app.get("move-path-suggestions-row-notes");
    app.key("Tab");
    app.wait("the suggestion", || (app.get("move-path").text() == "notes").then_some(()));
    app.key("Return");
    app.gone("move-dialog");
    expect_rows(&app, &["notes/", "Alpha", "Own", "Beta", "Index"]);
    // Back to the root: an empty path.
    choose(&app, &row(&alpha), "Move to…");
    app.wait("the path", || (app.get("move-path").text() == "notes").then_some(()));
    in_field(&app, "move-path");
    app.key("BackSpace");
    app.key("Return");
    app.gone("move-dialog");
    expect_rows(&app, &["notes/", "Own", "Alpha", "Beta", "Index"]);
    // A folder that does not exist yet is made; on a phone the dialog fits.
    app.as_phone();
    app.wait("the drawer", || (app.state("treeShown") == false).then_some(()));
    app.key("ctrl+\\");
    choose(&app, &row(&beta), "Move to…");
    app.expect_on_screen("move-path");
    app.expect_on_screen("move-submit");
    app.expect_on_screen("move-cancel");
    type_in(&app, "move-path", "new/place");
    app.screenshot("tree-move-phone.png");
    app.click("move-submit");
    app.gone("move-dialog");
    app.as_desktop();
    app.wait("the row", || rows(&app).contains(&"new/place/".to_owned()).then_some(()));
}
