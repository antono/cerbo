//! The whole app on its pages (spec `native-desktop-ui`).

mod common;

use std::sync::mpsc::{Sender, channel};

use cerbruno::PLUGINS;
use cerbruno_shell::{DocState, Lane, Mode, Start, VaultChoice};
use cerbruno_testkit::{TestHome, Ui, covers};
use common::{FIELD, ctrl_click, is, settle, text, type_on, until_closed, write_mode};

#[test]
fn clicking_a_page_opens_it() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("First", "one");
    let second = vault.page("Second", "two");
    let mut ui = Ui::open(&home, &vault, PLUGINS);
    ui.click("treeitem", "Second");
    ui.until_at_once("the page opens", |s| text(s) == Some("two"));
    assert!(ui.shows(&format!("read-page-{second}")), "for reading");
    write_mode(&mut ui);
    assert!(ui.shows(&format!("write-page-{second}")));
}

#[test]
fn typing_is_saved_after_a_pause() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    write_mode(&mut ui);
    ui.type_text(FIELD, "X");
    assert!(is(ui.shell(), DocState::Edited));
    assert_eq!(vault.read(&id), "one", "not before the pause");
    ui.until("the page is saved", |s| is(s, DocState::Clean));
    let saved = vault.read(&id);
    assert_eq!(saved.replace('X', ""), "one");
    assert_eq!(saved.len(), 4);
}

#[test]
fn leaving_a_page_saves_it() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("First", "one");
    vault.page("Second", "two");
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    write_mode(&mut ui);
    ui.type_text(FIELD, "X");
    ui.click("treeitem", "Second");
    // The clock stands still, so only leaving can have saved it.
    ui.until_at_once("the other page opens", |s| text(s) == Some("two"));
    assert!(vault.read(&id).contains('X'));
}

#[test]
fn a_page_changed_elsewhere_stays_open_until_the_person_decides() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("First", "one");
    vault.page("Second", "two");
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    write_mode(&mut ui);
    ui.type_text(FIELD, "X");
    vault.write(&id, "theirs");
    ui.click("treeitem", "Second");
    ui.until_at_once("the conflict shows", |s| is(s, DocState::ChangedOutside));
    assert_eq!(vault.read(&id), "theirs");
    assert!(
        ui.shows(&format!("write-page-{id}")),
        "the person's text stays on screen"
    );
    assert!(text(ui.shell()).unwrap().contains('X'));
    assert!(ui.says("External changes detected"));
    settle(&mut ui);
    ui.click_key("read-changes-load");
    ui.until_at_once("the other version opens", |s| text(s) == Some("theirs"));
    settle(&mut ui);

    ui.type_text(FIELD, "Y");
    vault.write(&id, "theirs again");
    ui.until("the conflict shows again", |s| {
        is(s, DocState::ChangedOutside)
    });
    settle(&mut ui);
    // Without an answer the buttons beside the page stay.
    ui.keys("escape");
    settle(&mut ui);
    assert!(!ui.shell().dialog_open());
    assert_eq!(vault.read(&id), "theirs again");
    ui.click_key("write-keep-mine");
    ui.until_at_once("mine is saved", |s| is(s, DocState::Clean));
    assert!(vault.read(&id).contains('Y') && !vault.read(&id).contains("again"));
}

#[test]
fn the_other_version_can_be_loaded_from_the_bar_and_undone() {
    covers!("editor-59");
    let home = TestHome::new();
    let vault = home.vault("notes");
    for (from_bar, load) in [(false, "read-changes-load"), (true, "write-load-theirs")] {
        let id = vault.page("Plans", "one");
        let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
        write_mode(&mut ui);
        ui.type_text(FIELD, "X");
        let mine = text(ui.shell()).unwrap().to_owned();
        vault.write(&id, "theirs");
        ui.until_said("External changes detected");
        settle(&mut ui);
        assert!(!ui.shows("write-notice"), "one question at a time");
        if from_bar {
            ui.keys("escape");
            settle(&mut ui);
            assert!(ui.says("This page changed elsewhere. Your text is not saved."));
        }
        ui.click_key(load);
        ui.until_at_once("the other version", |s| text(s) == Some("theirs"));
        settle(&mut ui);
        assert!(!ui.shows("write-notice") && !ui.shell().dialog_open());
        assert_eq!(vault.read(&id), "theirs");

        ui.click_key(FIELD);
        ui.keys("ctrl+z");
        assert_eq!(text(ui.shell()), Some(mine.as_str()), "{load}");
        ui.until("mine is saved", |s| is(s, DocState::Clean));
        settle(&mut ui);
        assert_eq!(vault.read(&id), mine);
        assert!(!ui.shows("write-notice") && !ui.shell().dialog_open());
    }
}

#[test]
fn a_link_is_followed_with_ctrl_while_writing() {
    covers!("editor-25", "tree-57");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let town = vault.page("Town", "Of the town.");
    let web = "https://example.com/137";
    let before = format!("Words.\n\n[Harbour](cerbo:///{town})\n\n[Web]({web})\n");
    let id = vault.page("Start", &before);
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    write_mode(&mut ui);
    settle(&mut ui);
    ui.click_key(FIELD);
    ui.keys("ctrl+home");
    settle(&mut ui);
    ctrl_click(&mut ui, "Web");
    ui.until_outside("the browser", |o| o.addresses == [web]);
    settle(&mut ui);

    ui.click_key(FIELD);
    ui.keys("ctrl+home");
    type_on(&mut ui, "137 ");
    ui.frame(0.0);
    assert_eq!(vault.read(&id), before, "not saved yet");
    ctrl_click(&mut ui, "Harbour");
    ui.until_at_once("the page opens", |s| text(s) == Some("Of the town."));
    assert_eq!(vault.read(&id), format!("137 {before}"));
    assert_eq!(ui.shell().target().uuid(), Some(town.as_str()));
    // Alt+Left belongs to the text, which has the focus.
    ui.click("button", "Go back");
    ui.until_at_once("back", |s| s.target().uuid() == Some(id.as_str()));
}

#[test]
fn closing_saves_first() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    write_mode(&mut ui);
    ui.type_text(FIELD, "X");
    assert!(!ui.close(), "not before the page is saved");
    ui.until_at_once("the page is saved", |s| is(s, DocState::Clean));
    assert!(vault.read(&id).contains('X'));
    until_closed(&mut ui);
}

#[test]
fn an_unedited_page_closes_at_once() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    assert!(ui.close());
}

#[test]
fn an_error_is_not_in_the_way_of_writing() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    write_mode(&mut ui);
    ui.type_text(FIELD, "X");
    ui.rt.update(|s, _| s.fail("Could not sync", "137 times"));
    settle(&mut ui);
    let [_, y, _, h] = ui.look("toast-1").rect;
    assert!(y + h <= ui.look("write-mode").rect[1], "above the button");

    ui.click("button", "Close");
    settle(&mut ui);
    assert!(!ui.says("Could not sync"));
    assert!(ui.look(FIELD).focused);
    type_on(&mut ui, "Y");
    assert!(text(ui.shell()).unwrap().contains("XY"), "typing goes on");
}

#[test]
fn a_canvas_opens_for_looking_and_can_be_edited() {
    covers!("tree-59");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    vault.board();
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    ui.click("treeitem", "Board, Canvas");
    ui.until_shown("list", "Board");
    settle(&mut ui);
    assert_eq!(ui.shell().mode(), Mode::Read);
    assert!(ui.shows("data-card-t1") && !ui.has("button", "Add text"));

    ui.keys("ctrl+e");
    settle(&mut ui);
    assert_eq!(ui.shell().mode(), Mode::Write);
    assert!(ui.has("button", "Add text"));
    // The round button does the same.
    ui.click_key("write-mode");
    settle(&mut ui);
    assert_eq!(ui.shell().mode(), Mode::Read);
    assert!(ui.shows("data-card-t1") && !ui.has("button", "Add text"));
}

#[test]
fn enter_in_the_title_of_a_new_canvas_leaves_no_button_with_the_keys() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    let new = ui.shell().actions().find(|a| a.id == "object.new.canvas");
    let new = new.unwrap();
    ui.rt.update(move |s, tx| s.run(new, tx));
    ui.until_shown("textbox", "Title");
    settle(&mut ui);
    assert!(ui.look("object-title-field").focused);
    type_on(&mut ui, "Plan 137");
    ui.keys("enter");
    settle(&mut ui);
    let focused = ui.rt.elements().into_iter().find(|e| e.focused);
    let focused = focused.map(|e| (e.role, e.label));
    assert!(focused.is_none(), "the next key goes to {focused:?}");
    ui.until_shown("treeitem", "Plan 137, Canvas");
}

#[test]
fn the_open_page_is_found_in_a_hidden_tree() {
    covers!("tree-110");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let pages: Vec<_> = (100..=160)
        .map(|n| vault.page(&format!("Page {n}"), "one"))
        .collect();
    let mut ui = Ui::open_page(&home, &vault, &pages[37], PLUGINS);
    ui.click_key("toggle-tree");
    settle(&mut ui);
    assert!(!ui.shows("sidebar"));
    ui.click("button", "More actions");
    ui.until_shown("menuitem", "Reveal in tree");
    settle(&mut ui);
    ui.click("menuitem", "Reveal in tree");
    settle(&mut ui);
    assert!(ui.shows("sidebar"));
    let row = ui.rt.find_all_by_role("treeitem", "Page 137");
    let row = row.first().expect("its row is drawn");
    assert_eq!(row.visible[3], row.rect[3], "it is not scrolled away");
}

#[test]
fn the_sidebar_names_no_vault() {
    covers!("shell-45");
    let home = TestHome::new();
    let vault = home.vault("kitchen");
    home.vault("garden");
    vault.page("Bread", "137 loaves");
    let ui = Ui::open(&home, &vault, PLUGINS);
    assert!(ui.has("button", "Switch vault: kitchen"), "in the toolbar");
    let all = ui.rt.elements().into_iter();
    let inside = all.filter(|e| e.path.split('/').any(|part| part == "sidebar"));
    let words = inside.flat_map(|e| [e.text, e.label]).flatten();
    let words: Vec<String> = words.map(|w| w.to_lowercase()).collect();
    assert!(words.iter().any(|w| w.contains("bread")), "{words:?}");
    for name in ["kitchen", "garden"] {
        assert!(!words.iter().any(|w| w.contains(name)), "{name}: {words:?}");
    }
}

#[test]
fn a_folder_that_is_not_a_vault_says_so() {
    let home = TestHome::new();
    let start = Start {
        vault: VaultChoice::Folder(home.path().into()),
        ..Start::default()
    };
    let ui = Ui::start(&home, PLUGINS, start);
    assert!(ui.shows("vaults-welcome"));
    assert!(ui.says("Could not open the vault"));
    assert!(ui.shell().vault().is_none());
    assert!(ui.rt.elements().iter().all(|e| e.role != "treeitem"));
}

#[test]
fn no_two_actions_share_keys() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let ui = Ui::open(&home, &vault, PLUGINS);
    let actions: Vec<_> = ui.shell().actions().collect();
    for (i, a) in actions.iter().enumerate() {
        for b in &actions[i + 1..] {
            assert_ne!(a.id, b.id, "two actions with one id");
            let shared = a.keys.iter().any(|k| b.keys.iter().any(|l| k.same_keys(l)));
            assert!(!shared, "{} and {} share keys", a.id, b.id);
        }
    }
}

/// A disk that does nothing until the sender is dropped.
fn slow_disk(ui: &mut Ui) -> Sender<()> {
    let (release, wait) = channel();
    let job = move |_: &_| {
        wait.recv().ok();
    };
    ui.rt.state.spawn(Lane::Files, job, |_, (), _| {});
    release
}

/// Ask for a new page with `ask`, type on without a pause, and look where the
/// words are.
fn type_after(slow: bool, prepare: fn(&mut Ui), ask: &str) {
    const OLD: &str = "# Old\n\nold text\n";
    let home = TestHome::new();
    let vault = home.vault("notes");
    let old = vault.page("Old", OLD);
    let mut ui = Ui::open_page(&home, &vault, &old, PLUGINS);
    write_mode(&mut ui);
    ui.click_key(FIELD);
    prepare(&mut ui);
    let release = slow.then(|| slow_disk(&mut ui));
    ui.keys(ask);
    for letter in ["p", "l", "a", "n", "s"] {
        ui.keys(letter);
    }
    drop(release);
    ui.until("the new page has the words", |s| {
        let new = s.doc().is_some_and(|d| d.uuid() != old);
        new && text(s).is_some_and(|t| t.contains("plans"))
    });
    ui.until("it is saved", |s| is(s, DocState::Clean));
    let new = ui.shell().doc().unwrap().uuid().to_owned();
    assert!(vault.read(&new).contains("plans"));
    assert_eq!(vault.read(&old), OLD);
}

#[test]
fn what_is_typed_right_after_ctrl_n_goes_into_the_new_page() {
    type_after(false, |_| {}, "ctrl+n");
}

#[test]
fn what_is_typed_after_ctrl_n_waits_for_a_slow_disk() {
    type_after(true, |_| {}, "ctrl+n");
}

#[test]
fn ctrl_n_twice_in_a_row_makes_one_page_with_all_the_words() {
    const OLD: &str = "# Old\n\nold text\n";
    let home = TestHome::new();
    let vault = home.vault("notes");
    let old = vault.page("Old", OLD);
    let mut ui = Ui::open_page(&home, &vault, &old, PLUGINS);
    write_mode(&mut ui);
    ui.click_key(FIELD);
    let before = ui.shell().objects().iter().count();
    let release = slow_disk(&mut ui);
    for key in ["ctrl+n", "o", "n", "ctrl+n", "e"] {
        ui.keys(key);
    }
    drop(release);
    ui.until("the new page has the words", |s| {
        let new = s.doc().is_some_and(|d| d.uuid() != old);
        new && text(s).is_some_and(|t| t.contains("one"))
    });
    settle(&mut ui);
    assert_eq!(ui.shell().objects().iter().count(), before + 1);
    assert_eq!(vault.read(&old), OLD);
}

/// Search for a page that is not there, up to the offer to make it.
fn search_quill(ui: &mut Ui) {
    ui.keys("ctrl+p");
    settle(ui);
    type_on(ui, "Quill");
    settle(ui);
    assert!(ui.has("button", "Create page \"Quill\""));
}

#[test]
fn what_is_typed_after_making_a_page_from_search_goes_into_it() {
    type_after(false, search_quill, "enter");
}

#[test]
fn what_is_typed_after_search_waits_for_a_slow_disk() {
    type_after(true, search_quill, "enter");
}

#[test]
fn letters_are_commands_again_right_after_writing() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    write_mode(&mut ui);
    ui.click_key(FIELD);
    ui.keys("ctrl+e");
    settle(&mut ui);
    // The text is gone, and no button got the focus instead.
    ui.keys("r");
    assert!(ui.says("Rename Page"));
}

#[test]
fn letters_typed_in_a_page_are_no_commands() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    write_mode(&mut ui);
    ui.click_key(FIELD);
    for key in ["r", "m", "j", "k", "x", "backspace"] {
        ui.keys(key);
    }
    settle(&mut ui);
    assert!(!ui.shell().dialog_open());
    assert!(text(ui.shell()).unwrap().contains("rmjk"));
    assert!(vault.object(&id).exists(), "Backspace deletes a letter");
}

#[test]
fn a_vault_with_a_damaged_file_does_not_look_empty() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Bread", "137 loaves");
    #[allow(clippy::disallowed_methods)] // As another program would.
    std::fs::write(vault.path().join("cerbo.toml"), "[prefixes\n").unwrap();
    let ui = Ui::start(&home, PLUGINS, Start::default());
    assert!(ui.shell().vault().is_none());
    assert!(ui.says("Could not open the vault"));
    assert!(ui.says("cerbo.toml"), "the reason");
    assert!(!ui.says("No pages yet."));
}

#[test]
fn a_page_without_a_heading_is_saved_as_it_is() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "# Page\n\none\n");
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    write_mode(&mut ui);
    ui.click_key(FIELD);
    ui.keys("ctrl+a");
    type_on(&mut ui, "137 loaves");
    ui.until("the page is saved", |s| is(s, DocState::Clean));
    assert_eq!(vault.read(&id), "137 loaves");
}

#[test]
fn typing_in_a_page_that_is_read_changes_nothing() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    for key in ["x", "y", "1"] {
        ui.keys(key);
    }
    settle(&mut ui);
    assert_eq!(ui.shell().mode(), Mode::Read);
    assert_eq!(text(ui.shell()), Some("one"));
    assert_eq!(vault.read(&id), "one");
}

#[test]
fn a_page_deleted_here_is_no_news() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("First", "one");
    vault.page("Second", "two");
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    let delete = ui.shell().actions().find(|a| a.id == "page.delete");
    let delete = delete.unwrap();
    ui.rt.update(move |s, tx| s.run(delete, tx));
    settle(&mut ui);
    ui.click_key("confirm-yes");
    ui.until("the page is gone", |s| s.objects().entry(&id).is_none());
    settle(&mut ui);
    assert!(!ui.says("is not in the vault any more"));
    assert!(ui.shell().doc().is_some_and(|d| d.uuid() != id));
}
