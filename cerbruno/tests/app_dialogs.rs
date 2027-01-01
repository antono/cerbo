//! The windows of different features over each other, and the shortcuts below
//! them.

mod common;

use cerbruno::PLUGINS;
use cerbruno_testkit::{TestHome, Ui, covers};
use common::settle;

const SEARCH: &str = "Search";
const VAULTS: &str = "Switch Vault";

/// Which of the two windows are open.
fn windows(ui: &mut Ui) -> [bool; 2] {
    settle(ui);
    [SEARCH, VAULTS].map(|name| ui.has("dialog", name))
}

#[test]
fn a_window_takes_the_place_of_the_one_before() {
    covers!("shell-06");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = Ui::open(&home, &vault, PLUGINS);
    ui.keys("ctrl+p");
    assert_eq!(windows(&mut ui), [true, false]);
    ui.keys("ctrl+o");
    assert_eq!(windows(&mut ui), [false, true]);
    ui.keys("ctrl+shift+p");
    assert_eq!(windows(&mut ui), [true, false]);
    // Nothing is left below it.
    ui.keys("escape");
    assert_eq!(windows(&mut ui), [false, false]);
    assert!(!ui.shell().dialog_open());
}

#[test]
fn shortcuts_do_nothing_while_a_vault_waits_for_a_decision() {
    covers!("shell-04");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let asking = [
        (home.unsuffixed_vault("diary"), "Rename the vault folder"),
        (home.old_layout_vault("archive"), "Update the vault layout"),
        (home.unfetched_vault("photos"), "Vault data not fetched"),
    ];
    let mut ui = Ui::open(&home, &vault, PLUGINS);
    for (other, question) in &asking {
        ui.keys("ctrl+o");
        ui.until_shown("option", &other.entry().name);
        settle(&mut ui);
        ui.click("option", &other.entry().name);
        ui.until_shown("dialog", question);
        let dark = ui.shell().is_dark();
        for keys in ["ctrl+o", "ctrl+p", "ctrl+shift+p", "ctrl+t"] {
            ui.keys(keys);
            assert_eq!(windows(&mut ui), [false, false], "{keys} over {question}");
        }
        assert_eq!(ui.shell().is_dark(), dark, "{question}");
        assert!(ui.has("dialog", question));
        ui.click_key("vaults-gate-cancel");
        ui.until("the question is gone", |s| !s.dialog_open());
        settle(&mut ui);
    }
    // They work again.
    ui.keys("ctrl+o");
    assert_eq!(windows(&mut ui), [false, true]);
}
