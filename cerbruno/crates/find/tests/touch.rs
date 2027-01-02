//! Search, the console, the help, About and the Links tab, with fingers on a
//! phone (spec `native-desktop-ui`).

mod common;

use cerbruno_shell::{Plugin, Viewer};
use cerbruno_testkit::{TestHome, TestVault, Ui};
use common::{hits, press, text_of, until_open, write};
use rune::{Ime, Key, PhysicalKeyCode, el};

/// Shows nothing of a page but the tab beside it: what stands around this
/// crate in its other tests is not made for fingers.
static PAGES: Plugin = Plugin {
    name: "pages",
    viewers: &[Viewer {
        id: "page",
        fits: |s, target| s.doc_for(target).map(|_| 2),
        view: |_, _, _| el(),
        header: None,
        tabs: &["links"],
    }],
    ..Plugin::EMPTY
};

fn phone(home: &TestHome, vault: &TestVault, page: &str) -> Ui {
    let mut ui = Ui::open_page(home, vault, page, &[&PAGES, &cerbruno_find::PLUGIN]);
    ui.phone();
    ui
}

/// Run a command from the list of commands.
fn run(ui: &mut Ui, command: &str) {
    ui.keys("ctrl+shift+p");
    write(ui, command);
    press(ui, Key::Enter);
    ui.frame(0.5);
}

#[test]
fn a_page_is_found_with_taps() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let start = vault.page("Start", "");
    let plans = vault.page("Plans", "The boiler was serviced in May.");
    let mut ui = phone(&home, &vault, &start);
    ui.tap("button", "Search pages");
    ui.frame(0.5);
    assert!(!ui.says("to navigate"), "no hints about keys");
    ui.fits_fingers("the search");
    ui.tap_key("find-search-field");
    write(&mut ui, "Plans");
    assert_eq!(hits(&ui), ["Plans"]);
    assert!(!ui.shows("find-create"), "there is one of that name");
    ui.tap("option", "Plans");
    until_open(&mut ui, &plans);

    // By its text.
    ui.frame(0.5);
    ui.tap("button", "Search pages");
    ui.tap_key("find-mode-text");
    write(&mut ui, "boiler");
    ui.frame(0.2);
    ui.until_shown("option", "Plans");
    ui.frame(0.5);
    ui.fits_fingers("the search in texts");
}

#[test]
fn a_page_is_made_beside_hits_that_fit_too() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let start = vault.page("Plans of the house", "");
    let mut ui = phone(&home, &vault, &start);
    ui.tap("button", "Search pages");
    // The keyboard leaves little room.
    ui.rt.set_keyboard_inset(300.0);
    write(&mut ui, "Plans");
    ui.frame(0.5);
    assert_eq!(hits(&ui), ["Plans of the house"]);
    ui.fits_fingers("the search above the keyboard");
    let [_, y, _, h] = ui.look("find-create").visible;
    assert!(h > 40.0 && y + h <= 340.0, "{y} {h}");
    ui.tap("button", "Create page \"Plans\"");
    ui.until("the new page is open", |s| {
        let open = s.target().uuid().map(|uuid| s.objects().label(uuid));
        open == Some("Plans")
    });
}

#[test]
fn a_long_title_stays_inside_the_window() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let start = vault.page("Start", "");
    let mut ui = phone(&home, &vault, &start);
    ui.tap("button", "Search pages");
    write(&mut ui, &"a long title ".repeat(10));
    ui.frame(0.5);
    assert!(ui.shows("find-create"));
    ui.fits_fingers("the search without hits");
}

#[test]
fn the_console_runs_and_closes_with_taps() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let start = vault.page("Plans", "");
    let other = vault.page("Another", "");
    let mut ui = phone(&home, &vault, &start);
    ui.tap("button", "Search pages");
    ui.tap_key("find-mode-commands");
    write(&mut ui, "sparql");
    ui.frame(0.5);
    ui.fits_fingers("the commands");
    ui.tap("option", "SPARQL console");
    ui.frame(0.5);
    assert!(!ui.says("Ctrl"), "no hints about keys");
    ui.fits_fingers("the console");
    ui.tap_key("find-run");
    ui.until_shown("link", "Another");
    ui.frame(0.5);
    assert_eq!(text_of(&ui, "find-count"), "2 rows");
    ui.fits_fingers("the answer");
    let [_, first, _, height] = ui.look("find-row-0").rect;
    assert_eq!(ui.look("find-row-1").rect[1], first + height);
    ui.tap("link", "Another");
    until_open(&mut ui, &other);

    run(&mut ui, "sparql");
    ui.tap_key("find-console-close");
    ui.frame(0.5);
    assert!(!ui.has("dialog", "SPARQL Console"));
}

#[test]
fn the_help_and_about_fit() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let start = vault.page("Start", "");
    let mut ui = phone(&home, &vault, &start);
    run(&mut ui, "hotkeys");
    assert!(ui.has("dialog", "Keyboard Shortcuts") && !ui.says("to close"));
    ui.fits_fingers("the help");
    let [_, before, ..] = ui.look("find-help-list").rect;
    ui.swipe((180.0, 400.0), (180.0, 250.0));
    ui.frame(1.0);
    let all = ui.rt.elements().into_iter();
    let mut groups = all.filter(|e| e.role == "region");
    let first = groups.find(|e| e.label.as_deref() == Some("App actions"));
    assert!(first.expect("the first group").rect[1] < before);
    ui.tap("button", "Close");
    ui.frame(0.5);
    assert!(!ui.has("dialog", "Keyboard Shortcuts"));

    run(&mut ui, "about cerbo");
    ui.until_said("LGPL-3.0-or-later");
    ui.frame(0.5);
    ui.fits_fingers("About");
    ui.tap_key("find-about-close");
    ui.frame(0.5);
    assert!(!ui.has("dialog", "About Cerbo"));
}

#[test]
fn the_links_take_taps() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let house = vault.page("House", "");
    let garden = vault.page("Garden", &format!("[House](cerbo:///{house})"));
    let mut ui = phone(&home, &vault, &garden);
    // All of the tab is on screen in a longer one.
    ui.resize(360.0, 860.0);
    ui.key_at("ctrl+alt", PhysicalKeyCode::Digit2, '2');
    ui.until_shown("button", "House");
    ui.until_shown("button", "Enable");
    ui.frame(0.5);
    ui.fits_fingers("the links");
    ui.tap("button", "House");
    until_open(&mut ui, &house);
}

#[test]
fn a_word_is_searched_before_the_keyboard_has_finished_it() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let start = vault.page("Start", "");
    vault.page("Plans", "The boiler was serviced in May.");
    let mut ui = phone(&home, &vault, &start);
    let unfinished = |ui: &mut Ui, word: &str| {
        let end = Some((word.len(), word.len()));
        ui.rt.ime(Ime::Preedit(word.into(), end, Vec::new()));
        ui.frame(0.0);
    };
    ui.keys("ctrl+p");
    unfinished(&mut ui, "Plan");
    assert_eq!(hits(&ui), ["Plans"], "by title");
    unfinished(&mut ui, "");
    write(&mut ui, "?");
    unfinished(&mut ui, "boiler");
    ui.frame(0.2);
    ui.until_shown("option", "Plans");
    assert_eq!(hits(&ui), ["Plans"], "by text");
}
