//! What the whole-app tests share.
#![allow(dead_code)] // Each test program uses a part of it.

use std::time::Duration;

use cerbo_core::ui_settings::{UiSettings, save_ui_settings};
use cerbruno_shell::{DocState, Mode, Shell};
use cerbruno_testkit::{TestHome, Ui};
use rune::{Ime, Mods, PhysicalInput};

/// The text of the page in Write mode.
pub const FIELD: &str = "write-field";

pub fn text(s: &Shell) -> Option<&str> {
    s.doc().map(|d| d.text())
}

pub fn is(s: &Shell, state: DocState) -> bool {
    s.doc().is_some_and(|d| *d.state() == state)
}

/// A page opens for reading. Go on to write in it.
pub fn write_mode(ui: &mut Ui) {
    assert_eq!(ui.shell().mode(), Mode::Read);
    ui.keys("ctrl+e");
    assert_eq!(ui.shell().mode(), Mode::Write);
    ui.frame(0.0);
    assert!(ui.shows(FIELD));
}

/// Type into what has the focus.
pub fn type_on(ui: &mut Ui, text: &str) {
    ui.rt.ime(Ime::Commit(text.to_owned()));
    ui.frame(0.0);
}

/// Click the second letter of `word` in the text of the page with Ctrl held.
pub fn ctrl_click(ui: &mut Ui, word: &str) {
    let at = text(ui.shell()).unwrap().find(word).unwrap() + 1;
    let rects = ui.rt.text_range_rects(FIELD, at..at + 1);
    let [x, y, w, h] = rects.first().copied().expect("a letter that is shown");
    let hold = |ui: &mut Ui, mods| ui.rt.physical_input(PhysicalInput::Modifiers(mods));
    hold(ui, Mods::CMD);
    ui.click_at(x + w / 2.0, y + h / 2.0);
    hold(ui, Mods::NONE);
    ui.frame(0.0);
}

/// Let what opens or closes come to its end: until then it takes the clicks.
pub fn settle(ui: &mut Ui) {
    for _ in 0..5 {
        ui.frame(0.2);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Wait until the app closed its window.
pub fn until_closed(ui: &mut Ui) {
    for _ in 0..2000 {
        if ui.rt.take_shell_request() == Some(rune::Shell::Close) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
        ui.frame(0.02);
    }
    panic!("the window stays open");
}

/// The next window of this home has the Agent tab open.
pub fn show_agent_tab(home: &TestHome) {
    let settings = UiSettings {
        right_sidebar_visible: Some(true),
        right_panel_tab: Some("agent".into()),
        ..UiSettings::default()
    };
    save_ui_settings(home.dirs(), &settings).expect("saved");
}
