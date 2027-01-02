//! What the tests of this crate share.
#![allow(dead_code)] // Each test program uses a part of it.

use cerbruno_git::PLUGIN;
use cerbruno_shell::DocState;
use cerbruno_testkit::{GitRemote, TestHome, TestVault, Ui};

/// The vault "notes" in git, with the page "Berlin" and a remote that has it.
pub struct Synced {
    pub vault: TestVault,
    pub remote: GitRemote,
    pub berlin: String,
}

pub fn synced(home: &TestHome) -> Synced {
    synced_with(home, |remote| remote)
}

pub fn synced_with(home: &TestHome, serve: impl FnOnce(GitRemote) -> GitRemote) -> Synced {
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "day one\n");
    let remote = serve(home.git_remote(&vault));
    Synced {
        vault,
        remote,
        berlin,
    }
}

/// The app with this vault, linked to a daemon, once git has answered.
pub fn open(home: &TestHome, vault: &TestVault) -> Ui {
    home.install_daemon();
    let mut ui = Ui::open(home, vault, &[&PLUGIN]);
    ui.until("the git status", |s| s.facts().git.is_some());
    ui
}

/// The app with this page, once git has answered.
pub fn open_page(home: &TestHome, vault: &TestVault, page: &str) -> Ui {
    home.install_daemon();
    let mut ui = Ui::open_page(home, vault, page, &[&PLUGIN]);
    ui.until("the git status", |s| s.facts().git.is_some());
    ui
}

/// Type at the end of the open page, without waiting for the save.
pub fn type_on(ui: &mut Ui, text: &str) {
    let text = text.to_owned();
    ui.rt.update(move |s, tx| {
        let end = s.doc().expect("an open page").text().len();
        s.doc_replace(end..end, &text, tx);
    });
    assert_ne!(ui.shell().doc().unwrap().state(), &DocState::Clean);
}

/// How many files and objects git sees changed.
pub fn changes(ui: &Ui) -> usize {
    ui.shell().facts().git.as_ref().map_or(0, |git| git.changes)
}

/// Open something from its command.
pub fn run(ui: &mut Ui, id: &str) {
    let id = id.to_owned();
    ui.rt.update(move |s, tx| {
        let action = s.actions().find(|a| a.id == id);
        let action = action.unwrap_or_else(|| panic!("no action {id}"));
        s.run(action, tx);
    });
    ui.frame(0.0);
}

/// Type into a field that hides its text: it takes keys, but no words of an
/// input method.
pub fn type_secret(ui: &mut Ui, field: &str, secret: &str) {
    ui.click_key(field);
    for key in secret.chars() {
        ui.keys(&key.to_string());
    }
}

/// Type instead of what is in the field.
pub fn retype(ui: &mut Ui, field: &str, text: &str) {
    ui.click_key(field);
    ui.keys("ctrl+a");
    ui.rt.ime(rune::Ime::Commit(text.into()));
    ui.frame(0.0);
}

/// The text in a field.
pub fn typed(ui: &Ui, field: &str) -> String {
    let around = ui.look(field).path;
    let elements = ui.rt.elements().into_iter();
    let mut inside = elements.filter(|e| e.role == "textbox" && e.path.starts_with(&around));
    inside.find_map(|e| e.text).unwrap_or_default()
}

/// Whether what is typed goes into the field.
pub fn has_caret(ui: &Ui, field: &str) -> bool {
    let around = ui.look(field).path;
    let elements = ui.rt.elements();
    let mut focused = elements.iter().filter(|e| e.focused);
    focused.any(|e| e.path.starts_with(&around))
}

/// Let what opens or closes come to its end: until then it takes the clicks.
pub fn settle(ui: &mut Ui) {
    for _ in 0..5 {
        ui.frame(0.2);
    }
}

/// Wait for something the window shows.
pub fn until(ui: &mut Ui, what: &str, done: impl Fn(&Ui) -> bool) {
    for _ in 0..2000 {
        if done(ui) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        ui.frame(0.02);
    }
    let texts = ui.rt.elements().into_iter().filter_map(|e| e.text);
    let texts: Vec<String> = texts.filter(|t| !t.is_empty()).collect();
    panic!("never happened: {what}; the window says {texts:#?}");
}

pub fn until_said(ui: &mut Ui, words: &str) {
    until(ui, words, |ui| ui.says(words));
}

/// What is read aloud as an error.
pub fn alert(ui: &Ui) -> Option<String> {
    let elements = ui.rt.elements();
    let alert = elements.iter().find(|e| e.role == "alert" && !e.exiting)?;
    let inside = |e: &&rune::ElementInfo| e.path.starts_with(&alert.path);
    elements.iter().filter(inside).find_map(|e| e.text.clone())
}

/// Wait until the app closed its window.
pub fn until_closed(ui: &mut Ui) {
    for _ in 0..2000 {
        if ui.rt.take_shell_request() == Some(rune::Shell::Close) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        ui.frame(0.02);
    }
    panic!("the window stays open");
}

/// Type into a field with a finger and the keyboard of the phone.
pub fn tap_and_type(ui: &mut Ui, field: &str, text: &str) {
    ui.tap_key(field);
    ui.rt.ime(rune::Ime::Commit(text.into()));
    ui.frame(0.0);
}

/// Scroll something on screen without a pointer.
pub fn bring(ui: &mut Ui, key: &str) {
    let key = key.to_owned();
    ui.rt.update(move |_, tx| tx.scroll_into_view(key));
    settle(ui);
}

/// A button can be seen whole above `bottom`.
#[track_caller]
pub fn in_reach(ui: &Ui, key: &str, bottom: f32) {
    let [_, y, _, height] = ui.look(key).visible;
    assert!(height > 40.0 && y + height <= bottom, "{key} {y} {height}");
}
