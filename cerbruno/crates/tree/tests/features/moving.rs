//! Moving rows by drag, by key and from the menu, and what is stored then.

use cerbo_core::object::ObjectType;
use cerbruno_testkit::covers;
use rune::QuitReason;

use super::*;

/// A folder with two pages, an empty folder and three pages at the root.
fn shelf(vault: &TestVault) -> [String; 5] {
    let one = make(vault, ObjectType::Note, "One", Some("box"));
    let two = make(vault, ObjectType::Note, "Two", Some("box"));
    cerbo_core::tree::folder_create(vault.ctx(), "bin").unwrap();
    let [a, b, c] = ["Ash", "Birch", "Cedar"].map(|t| vault.page(t, "text"));
    [one, two, a, b, c]
}

const SHELF: [&str; 7] = ["bin", "box", "One", "Two", "Ash", "Birch", "Cedar"];

fn app() -> (App, [String; 5]) {
    let mut made = None;
    let mut app = App::new(|vault| {
        let all = shelf(vault);
        made = Some(all.clone());
        all[2].clone()
    });
    app.until_rows(&SHELF);
    (app, made.unwrap())
}

#[test]
fn alt_with_an_arrow_swaps_with_the_neighbour_and_keeps_the_focus() {
    covers!("tree-13");
    let (mut app, [one, two, a, b, c]) = app();
    app.ui.click("treeitem", "Birch");
    app.ui.keys("alt+up");
    app.until_rows(&["bin", "box", "One", "Two", "Birch", "Ash", "Cedar"]);
    assert_eq!(app.focused().as_deref(), Some("Birch"));
    assert_eq!(app.order(""), ["bin/", "box/", &b, &a, &c]);
    app.ui.keys("alt+j");
    app.until_rows(&SHELF);
    app.ui.keys("alt+down");
    let last = ["bin", "box", "One", "Two", "Ash", "Cedar", "Birch"];
    app.until_rows(&last);
    let stored = ["bin/", "box/", &a, &c, &b];
    assert_eq!(app.order(""), stored);
    // Nothing at the end.
    app.ui.keys("alt+down");
    app.settle();
    assert_eq!(app.rows(), last);
    assert_eq!(app.order(""), stored);
    assert_eq!(app.focused().as_deref(), Some("Birch"));

    // A folder goes with what is in it, and a page stays in its folder.
    app.ui.click("treeitem", "Two");
    app.ui.keys("alt+k");
    app.until_rows(&["bin", "box", "Two", "One", "Ash", "Cedar", "Birch"]);
    assert_eq!(app.order("box"), [two.as_str(), &one]);
    app.ui.keys("alt+up");
    app.settle();
    assert_eq!(app.rows()[1..4], ["box", "Two", "One"]);
    app.ui.keys("h");
    app.ui.keys("alt+up");
    app.until_rows(&["box", "Two", "One", "bin", "Ash", "Cedar", "Birch"]);
    assert_eq!(app.order("")[..2], ["box/", "bin/"]);
}

#[test]
fn a_dragged_page_lands_before_after_or_inside() {
    covers!("tree-15");
    let (mut app, [one, two, a, b, c]) = app();
    // The top half of a page is before it.
    app.drag("Cedar", "Ash", 0.2);
    app.until_rows(&["bin", "box", "One", "Two", "Cedar", "Ash", "Birch"]);
    assert_eq!(app.order(""), ["bin/", "box/", &c, &a, &b]);
    // The bottom half is after it, here in another folder.
    app.drag("Birch", "One", 0.8);
    app.until_rows(&["bin", "box", "One", "Birch", "Two", "Cedar", "Ash"]);
    assert_eq!(app.path(&b).as_deref(), Some("box"));
    assert_eq!(app.order("box"), [one.as_str(), &b, &two]);
    // The middle of a folder is inside it, last.
    app.drag("Ash", "box", 0.5);
    app.until_rows(&["bin", "box", "One", "Birch", "Two", "Ash", "Cedar"]);
    assert_eq!(app.path(&a).as_deref(), Some("box"));
    // The end of an open folder is inside it, first.
    app.drag("Cedar", "box", 0.95);
    app.until_rows(&["bin", "box", "Cedar", "One", "Birch", "Two", "Ash"]);
    assert_eq!(app.order("box"), [c.as_str(), &one, &b, &two, &a]);
    // The end of a folder without rows is after it.
    app.drag("Two", "bin", 0.95);
    app.until_rows(&["bin", "Two", "box", "Cedar", "One", "Birch", "Ash"]);
    assert_eq!(app.path(&two), None);
    // Its top is before it.
    app.drag("Ash", "bin", 0.05);
    app.until_rows(&["Ash", "bin", "Two", "box", "Cedar", "One", "Birch"]);
    assert_eq!(app.path(&a), None);
}

#[test]
fn a_drop_inside_a_closed_folder_opens_it() {
    covers!("tree-15");
    let (mut app, [.., b, _]) = app();
    app.ui.click("treeitem", "box");
    app.until_rows(&["bin", "box", "Ash", "Birch", "Cedar"]);
    app.drag("Birch", "box", 0.5);
    app.until_rows(&["bin", "box", "One", "Two", "Birch", "Ash", "Cedar"]);
    assert_eq!(app.path(&b).as_deref(), Some("box"));
}

#[test]
fn a_dragged_folder_takes_its_pages_along_but_not_into_itself() {
    covers!("tree-15");
    let (mut app, [one, two, ..]) = app();
    // No line and no effect over itself and over its own pages.
    let to = app.place("One", 0.2);
    app.hold("box", to);
    assert!(app.ui.shows("tree-end"));
    assert!(!app.ui.shows("drop-line"));
    app.ui.rt.pointer_up(to.0, to.1);
    app.settle();
    assert_eq!(app.rows(), SHELF);

    app.drag("box", "bin", 0.5);
    app.until_rows(&["bin", "box", "One", "Two", "Ash", "Birch", "Cedar"]);
    app.until("it is stored", |ui| {
        let entry = ui.shell().objects().entry(&one).unwrap();
        entry.virtual_path.as_deref() == Some("bin/box")
    });
    assert_eq!(app.path(&one).as_deref(), Some("bin/box"));
    assert_eq!(app.path(&two).as_deref(), Some("bin/box"));
    // It can be closed with the folder around it.
    app.ui.click("treeitem", "bin");
    app.until_rows(&["bin", "Ash", "Birch", "Cedar"]);
}

#[test]
fn while_dragging_the_target_is_shown_and_escape_cancels() {
    covers!("tree-15");
    let (mut app, [_, _, ash, birch, cedar]) = app();
    let place = app.place("Ash", 0.2);
    app.hold("Cedar", place);
    app.ui.frame(1.0);
    assert_eq!(app.ui.look(&cedar).opacity, 0.5);
    let line = app.ui.look("drop-line").rect;
    let row = app.ui.look(&ash).rect;
    assert_eq!(line[3], 2.0);
    assert!(
        (line[1] - row[1]).abs() < 2.0,
        "{line:?} at the top of {row:?}"
    );
    assert!(app.ui.says("Drop here to move to the end"));
    // Over a folder it is marked as a whole.
    let place = app.place("box", 0.5);
    app.ui.rt.pointer_move(place.0, place.1);
    app.ui.frame(0.1);
    assert!(!app.ui.shows("drop-line"));
    let fill = |app: &App, row: &str| app.ui.rt.find_all_by_role("treeitem", row)[0].fill;
    assert_ne!(fill(&app, "box"), fill(&app, "bin"));
    app.ui.keys("escape");
    app.ui.frame(0.1);
    assert!(!app.ui.shows("tree-end"));
    app.ui.rt.pointer_up(place.0, place.1);
    app.settle();
    assert_eq!(app.rows(), SHELF);
    assert_eq!(app.path(&cedar), None);

    // Less than 4 px is a click.
    let (x, y) = app.place("Birch", 0.5);
    app.ui.drag_at((x, y), (x + 3.0, y));
    app.ui
        .until_at_once("it opens", |s| s.target().uuid() == Some(&birch));
    // A drag opens nothing.
    app.drag("Cedar", "Ash", 0.2);
    app.until_rows(&["bin", "box", "One", "Two", "Cedar", "Ash", "Birch"]);
    app.settle();
    assert_eq!(app.open(), Some(birch));
}

#[test]
fn a_drop_below_the_rows_is_the_end_of_the_root() {
    covers!("tree-15");
    let (mut app, [one, ..]) = app();
    let below = app.place("Cedar", 2.0);
    app.hold("One", below);
    assert!(app.ui.says("Drop here to move to the root"));
    app.ui.rt.pointer_up(below.0, below.1);
    app.until_rows(&["bin", "box", "Two", "Ash", "Birch", "Cedar", "One"]);
    assert_eq!(app.path(&one), None);
    assert_eq!(app.order("").last(), Some(&one));
}

#[test]
fn the_order_keeps_the_place_of_hidden_objects() {
    covers!("tree-13");
    let mut made = Vec::new();
    let mut app = App::new(|vault| {
        made = ["Ash", "Birch", "Cedar"]
            .map(|t| vault.page(t, "text"))
            .to_vec();
        made.push(attach(vault, "scan.png", ""));
        vault.store_order(&[&made[0], &made[3], &made[1], &made[2]]);
        made[0].clone()
    });
    app.until_rows(&["Ash", "Birch", "Cedar"]);
    app.ui.click("treeitem", "Cedar");
    app.ui.keys("alt+up");
    app.until_rows(&["Ash", "Cedar", "Birch"]);
    let order = app.order("");
    assert!(order.contains(&made[3]), "{order:?}");
    app.ui.click("button", "Show types");
    app.ui.until_shown("menuitemcheckbox", "Attachments");
    app.ui.click("menuitemcheckbox", "Attachments");
    app.until_rows(&["Ash", "scan.png, Image", "Cedar", "Birch"]);
}

#[test]
fn the_dialog_moves_any_object_to_a_folder_old_or_new() {
    covers!("tree-21", "tree-11");
    let (mut app, [_, _, ash, ..]) = app();
    // From the button on the row.
    app.ui.hover("treeitem", "Ash");
    app.ui.until_shown("button", "Move to…");
    app.ui.click("button", "Move to…");
    for words in ["Move Page", "Page:", "Now in:", "(root)", "esc to close"] {
        assert!(app.ui.says(words), "{words}");
    }
    // While typing it lists folders that start so.
    app.ui.rt.ime(rune::Ime::Commit("B".into()));
    app.ui.frame(0.0);
    let options = |app: &App| -> Vec<String> {
        let elements = app.ui.rt.elements().into_iter();
        elements
            .filter(|e| e.role == "option" && !e.exiting)
            .filter_map(|e| e.label.or(e.accessible_name))
            .collect()
    };
    assert_eq!(options(&app), ["bin", "box"]);
    app.ui.keys("down");
    app.ui.keys("down");
    app.ui.keys("tab");
    assert_eq!(options(&app), Vec::<String>::new());
    // A broken rule shows and nothing can be moved.
    app.ui.rt.ime(rune::Ime::Commit("//new".into()));
    app.ui.frame(0.0);
    assert!(app.ui.says("empty segment (double slash)"));
    app.ui.keys("enter");
    app.settle();
    assert!(app.ui.shows("tree-dialog-field"));
    app.fill("box/new");
    app.ui.click_key("tree-dialog-yes");
    app.until_rows(&["bin", "box", "new", "Ash", "One", "Two", "Birch", "Cedar"]);
    assert_eq!(app.path(&ash).as_deref(), Some("box/new"));
    assert_eq!(app.open(), Some(ash.clone()), "it is still open");
    assert!(!app.ui.shows("tree-dialog-field"));

    // To the root again, from the menu. The folder goes, as nobody made it.
    app.choose("Ash", "Move to…");
    assert!(app.ui.says("box/new"));
    app.fill("");
    app.ui.keys("enter");
    app.until_rows(&SHELF);
    assert_eq!(app.path(&ash), None);

    // An unchanged path only closes it, and so does a click beside it.
    let before = std::fs::read(app.vault.object(&ash).join("meta.ttl")).unwrap();
    app.choose("Ash", "Move to…");
    app.ui.keys("enter");
    assert!(!app.ui.shows("tree-dialog-field"));
    app.choose("Ash", "Move to…");
    app.ui.click_at(1000.0, 700.0);
    app.settle();
    assert!(!app.ui.shows("tree-dialog-field"));
    let after = std::fs::read(app.vault.object(&ash).join("meta.ttl")).unwrap();
    assert_eq!(before, after);
}

#[test]
fn the_command_moves_the_open_object_of_any_kind() {
    covers!("tree-21", "shell-23");
    let mut library = String::new();
    let mut app = App::new(|vault| {
        library = vault.library().database.to_owned();
        library.clone()
    });
    app.until_rows(&["Library, Database", "Reading"]);
    app.ui.click("button", "More actions");
    app.ui.until_shown("menuitem", "Move database");
    app.ui.click("menuitem", "Move database");
    app.fill("data");
    app.ui.keys("enter");
    app.until_rows(&["data", "Library, Database", "Reading"]);
    assert_eq!(app.path(&library).as_deref(), Some("data"));
    // The key, with the focus nowhere. It is on the button of the menu still.
    app.ui.rt.update(|_, tx| tx.blur());
    app.ui.frame(0.0);
    app.ui.keys("m");
    assert!(app.ui.says("Move Page"));
}

#[test]
fn the_menu_moves_a_row_and_knows_the_ends() {
    covers!("tree-19", "tree-17");
    let (mut app, [_, _, ash, birch, cedar]) = app();
    app.choose("Ash", "Move down");
    app.until_rows(&["bin", "box", "One", "Two", "Birch", "Ash", "Cedar"]);
    assert_eq!(app.order("")[2..], [birch, ash, cedar]);
    app.choose("box", "Move up");
    app.until_rows(&["box", "One", "Two", "bin", "Birch", "Ash", "Cedar"]);
    // At the ends the entry is there and does nothing.
    let stored = app.order("");
    app.choose("Cedar", "Move down");
    app.settle();
    app.ui.keys("escape");
    app.settle();
    app.choose("box", "Move up");
    app.settle();
    assert_eq!(app.order(""), stored);
}

#[test]
fn nothing_is_written_while_git_works() {
    let (mut app, [one, _, _, birch, cedar]) = app();
    let git = app.git_works();
    let before = app.order("");
    app.choose("Cedar", "Rename");
    app.fill("Cherry");
    app.ui.keys("enter");
    app.settle();
    assert!(app.ui.says("Renaming…"));
    // The person need not wait for the dialog.
    app.ui.keys("escape");
    app.ui.frame(1.0);
    app.choose("Birch", "Move up");
    app.choose("One", "Delete");
    app.yes();
    let new = Event::NewObject {
        kind: ObjectType::Note,
        folder: Some("box".into()),
    };
    app.ui.rt.update(move |s, tx| s.emit(new, tx));
    app.settle();
    assert_eq!(app.rows(), SHELF);
    assert_eq!(app.meta(&cedar).title, "Cedar");
    assert_eq!(app.order(""), before);
    assert!(app.vault.object(&one).exists());
    assert_eq!(app.writes(), 0);

    drop(git);
    app.until("all is done", |ui| {
        let rows = rows(ui);
        let new = ["Cherry", "Untitled"]
            .iter()
            .all(|t| rows.contains(&t.to_string()));
        new && !rows.contains(&"One".to_owned())
    });
    app.until("the order is new", |ui| {
        let rows = rows(ui);
        let at = |title: &str| rows.iter().position(|r| r == title);
        at("Birch") < at("Ash")
    });
    assert_eq!(app.meta(&cedar).title, "Cherry");
    assert_eq!(app.in_trash(&one), 1);
    assert_eq!(app.order("")[2], birch);
    assert!(app.writes() >= 4);
}

#[test]
fn what_waits_for_git_is_still_done_when_the_session_ends() {
    let (mut app, [_, _, _, birch, _]) = app();
    let git = app.git_works();
    app.choose("Birch", "Move up");
    app.ui.rt.request_quit(QuitReason::SessionEnd);
    assert_eq!(app.order("")[2], birch);
    drop(git);
}

#[test]
fn a_move_keeps_the_order_that_another_program_stored_meanwhile() {
    covers!("tree-13");
    let (mut app, [_, _, a, b, c]) = app();
    app.ui.click("treeitem", "Ash");
    app.settle();
    let files = app.block(Lane::Files, 1);
    app.vault.store_order(&[&c, &b, &a, "bin/", "box/"]);
    app.ui.keys("alt+down");
    app.ui.frame(0.0);
    drop(files);
    // Only the moved page has a new place: after the one it went below.
    app.until_rows(&["Cedar", "Birch", "Ash", "bin", "box", "One", "Two"]);
    app.settle();
    assert_eq!(app.order(""), [c.as_str(), &b, &a, "bin/", "box/"]);
}
