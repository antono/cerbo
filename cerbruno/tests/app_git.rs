//! Git and what the person is writing: a sync during an edit, and the commit
//! before the app ends.

mod common;

use std::path::Path;

use cerbruno::PLUGINS;
use cerbruno_shell::{DocState, Mode, Shell};
use cerbruno_testkit::{GitRemote, TestHome, TestVault, Ui};
use common::{FIELD, is, settle, text, type_on, until_closed, write_mode};
use serde_json::Value;

/// The vault "notes" with the page "Berlin", in git and on a server.
fn synced(home: &TestHome) -> (TestVault, GitRemote, String) {
    home.git_identity();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "day one\n");
    let remote = home.git_remote(&vault).over_http();
    (vault, remote, berlin)
}

fn open(home: &TestHome, vault: &TestVault, page: &str) -> Ui {
    home.install_daemon();
    let mut ui = Ui::open_page(home, vault, page, PLUGINS);
    ui.until("the git status", |s| s.facts().git.is_some());
    ui
}

fn run(ui: &mut Ui, id: &str) {
    let action = ui.shell().actions().find(|a| a.id == id).unwrap();
    ui.rt.update(move |s, tx| s.run(action, tx));
    ui.frame(0.0);
}

/// Start a sync, and type into the page while it runs. The server answers only
/// after that.
fn type_during_a_sync(ui: &mut Ui, remote: &GitRemote, words: &str) {
    write_mode(ui);
    ui.click_key(FIELD);
    settle(ui);
    let busy = remote.busy();
    run(ui, "git.sync");
    ui.until("the sync", Shell::saves_held);
    type_on(ui, words);
    assert!(is(ui.shell(), DocState::Edited), "it is not saved now");
    assert!(text(ui.shell()).unwrap().contains(words));
    assert!(ui.shell().saves_held(), "the sync still runs");
    drop(busy);
}

#[test]
fn what_is_typed_during_a_sync_is_saved_after_it() {
    let home = TestHome::new();
    let (vault, remote, berlin) = synced(&home);
    let laptop = remote.laptop();
    let rome = laptop.page("Rome", "137\n");
    laptop.commit("Add Rome");
    laptop.push();
    let mut ui = open(&home, &vault, &berlin);
    type_during_a_sync(&mut ui, &remote, "137 apples");
    ui.until_said("Synced: 1 new commit pulled.");
    ui.until("the page is saved", |s| is(s, DocState::Clean));
    assert!(!ui.shell().saves_held());
    let saved = vault.read(&berlin);
    assert_eq!(saved.replace("137 apples", ""), "day one\n");
    assert!(saved.contains("137 apples"));
    assert_eq!(text(ui.shell()), Some(saved.as_str()));
    assert_eq!(vault.read(&rome), "137\n");
    ui.until_shown("treeitem", "Rome");
}

#[test]
fn a_sync_that_changes_the_open_page_asks_which_text_to_keep() {
    let home = TestHome::new();
    let (vault, remote, berlin) = synced(&home);
    let laptop = remote.laptop();
    laptop.write(&berlin, "day one\nday two\n");
    laptop.commit("Edit Berlin");
    laptop.push();
    let mut ui = open(&home, &vault, &berlin);
    type_during_a_sync(&mut ui, &remote, "137 apples");
    ui.until("the question", |s| is(s, DocState::ChangedOutside));
    ui.until_said("External changes detected");
    assert_eq!(
        vault.read(&berlin),
        "day one\nday two\n",
        "not written over"
    );
    let mine = text(ui.shell()).unwrap().to_owned();
    assert!(mine.contains("137 apples"), "{mine}");
    settle(&mut ui);
    ui.click_key("read-changes-overwrite");
    ui.until("mine is saved", |s| is(s, DocState::Clean));
    assert_eq!(vault.read(&berlin), mine);
}

/// How many changes are not committed, as far as the app knows.
fn changes(s: &Shell) -> Option<usize> {
    s.facts().git.as_ref().map(|git| git.changes)
}

#[test]
fn vault_info_tells_of_a_change_that_is_not_committed() {
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "day one\n");
    vault.git_init();
    let mut ui = open(&home, &vault, &berlin);
    ui.until("a clean status", |s| changes(s) == Some(0));
    run(&mut ui, "vault.info");
    ui.until_said("Uncommitted");
    assert!(ui.says("No changes"));
    settle(&mut ui);
    ui.keys("escape");
    settle(&mut ui);

    write_mode(&mut ui);
    ui.type_text(FIELD, "137 apples ");
    ui.until("git sees the change", |s| changes(s) == Some(1));
    run(&mut ui, "vault.info");
    ui.until_said("Uncommitted");
    assert!(ui.says("1 change") && !ui.says("No changes"));
}

#[test]
fn closing_the_window_commits_what_was_just_typed() {
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "day one\n");
    vault.git_init();
    let before = vault.head();
    let mut ui = open(&home, &vault, &berlin);
    ui.until("a clean status", |s| changes(s) == Some(0));
    write_mode(&mut ui);
    ui.type_text(FIELD, "137 apples ");
    // Git does not know of it yet, but it will be a change to commit.
    assert!(!ui.close(), "it asks first");
    ui.until_said("Quit Application?");
    ui.click_key("quit-yes");
    until_closed(&mut ui);
    assert_ne!(vault.head(), before);
    let page = vault.git(&["show", &format!("HEAD:vault/{berlin}/page.md")]);
    assert!(page.contains("137 apples"), "{page}");
}

#[test]
fn quitting_with_a_change_works_with_the_keyboard_alone() {
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "day one\n");
    vault.git_init();
    let mut ui = open(&home, &vault, &berlin);
    write_mode(&mut ui);
    ui.type_text(FIELD, "137 apples ");
    ui.until("git sees the change", |s| changes(s) == Some(1));
    ui.keys("ctrl+q");
    ui.until_said("Quit Application?");
    settle(&mut ui);
    assert!(ui.look("quit-no").focused, "one answer is marked");
    ui.keys("right");
    assert!(ui.look("quit-yes").focused);
    ui.keys("enter");
    until_closed(&mut ui);
    let page = vault.git(&["show", &format!("HEAD:vault/{berlin}/page.md")]);
    assert!(page.contains("137 apples"), "{page}");
}

#[test]
fn a_title_typed_just_before_the_end_is_committed() {
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    let library = vault.library().database;
    vault.git_init();
    let mut ui = open(&home, &vault, library);
    ui.until("a clean status", |s| changes(s) == Some(0));
    ui.click_key("object-title");
    type_on(&mut ui, "Shelf 137");
    // Nothing is known of a change, so nothing is asked.
    assert!(!ui.close(), "it is saved first");
    until_closed(&mut ui);
    let meta = vault.git(&["show", &format!("HEAD:vault/{library}/meta.ttl")]);
    assert!(meta.contains("Shelf 137"), "{meta}");
}

/// The first text card of a canvas file, from the left.
fn left_of_card(canvas: &str) -> f64 {
    let canvas: Value = serde_json::from_str(canvas).unwrap();
    let cards = canvas["nodes"].as_array().unwrap();
    let card = cards.iter().find(|card| card["id"] == "t1").unwrap();
    card["x"].as_f64().unwrap()
}

/// Move the first card of the open canvas a little, and save nothing.
fn nudge_card(ui: &mut Ui) {
    ui.until_shown("list", "Board");
    settle(ui);
    let [x, y, w, h] = ui.look("data-card-t1").rect;
    ui.click_at(x + w / 2.0, y + h / 2.0);
    // The next click is not a double one.
    ui.frame(0.6);
    ui.keys("right");
}

/// Type into the first cell of the open database, and leave it open.
fn type_in_cell(ui: &mut Ui) {
    ui.until_shown("grid", "Table books");
    settle(ui);
    ui.click_key("data-cell-0-0");
    ui.keys("enter");
    settle(ui);
    assert!(ui.shows("data-cell-input"));
    ui.keys("ctrl+a");
    ui.keys("backspace");
    type_on(ui, "Roadside Picnic");
}

/// What the last commit has in this file of an object.
fn committed(vault: &TestVault, uuid: &str, file: &str) -> String {
    let file = vault.object(uuid).join(file);
    let file: &Path = file.strip_prefix(vault.path()).unwrap();
    vault.git(&["show", &format!("HEAD:{}", file.display())])
}

/// Edit nothing but this object, and quit before it is saved.
fn quit_after(home: &TestHome, vault: &TestVault, uuid: &str, edit: fn(&mut Ui)) {
    let before = vault.head();
    let mut ui = open(home, vault, uuid);
    ui.until("a clean status", |s| changes(s) == Some(0));
    ui.rt.update(|s, tx| s.set_mode(Mode::Write, tx));
    ui.frame(0.0);
    edit(&mut ui);
    assert_eq!(vault.git(&["status", "--porcelain"]), "", "not saved yet");
    assert!(!ui.close(), "it is saved first");
    // Git may not know of a change yet, and then nothing is asked.
    ui.frame(0.0);
    if ui.shows("quit-yes") {
        ui.click_key("quit-yes");
    }
    until_closed(&mut ui);
    assert_ne!(vault.head(), before);
    assert_eq!(vault.git(&["status", "--porcelain"]), "");
}

#[test]
fn a_canvas_edited_just_before_the_end_is_committed() {
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    let board = vault.board().canvas;
    vault.git_init();
    let before = left_of_card(&committed(&vault, board, "canvas.json"));
    quit_after(&home, &vault, board, nudge_card);
    let after = left_of_card(&committed(&vault, board, "canvas.json"));
    assert_eq!(after, before + 5.0);
}

#[test]
fn a_cell_edited_just_before_the_end_is_committed() {
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    let library = vault.library().database;
    vault.git_init();
    quit_after(&home, &vault, library, type_in_cell);
    let books = committed(&vault, library, "tables/books.csv");
    assert!(books.contains("b1,Roadside Picnic,a1,137"), "{books}");
}

/// A page, a canvas and a database are edited one after the other, without a
/// pause for any of them to be saved in.
#[test]
fn quitting_with_everything_unsaved_loses_nothing() {
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    let page = vault.page("Plans", "one");
    let (board, library) = (vault.board().canvas, vault.library().database);
    vault.git_init();
    let before = vault.head();
    let canvas = committed(&vault, board, "canvas.json");

    let mut ui = open(&home, &vault, &page);
    write_mode(&mut ui);
    ui.type_text(FIELD, "137 apples ");
    ui.click("treeitem", "Board, Canvas");
    nudge_card(&mut ui);
    ui.click("treeitem", "Library, Database");
    type_in_cell(&mut ui);

    assert!(!ui.close(), "it asks first");
    ui.until_said("Quit Application?");
    ui.click_key("quit-yes");
    until_closed(&mut ui);
    assert_ne!(vault.head(), before);
    assert!(committed(&vault, &page, "page.md").contains("137 apples"));
    let moved = left_of_card(&committed(&vault, board, "canvas.json"));
    assert_eq!(moved, left_of_card(&canvas) + 5.0);
    let books = committed(&vault, library, "tables/books.csv");
    assert!(books.contains("b1,Roadside Picnic,a1,137"), "{books}");
    assert_eq!(vault.git(&["status", "--porcelain"]), "");
}
