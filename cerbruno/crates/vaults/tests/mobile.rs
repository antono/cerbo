//! The phone app: no folders to choose, and vaults in Cerbo's storage.

mod common;

use cerbruno_shell::Start;
use cerbruno_testkit::{TestHome, Ui};
use rune::Ime;

use common::*;

fn phone(home: &TestHome) -> Ui {
    let start = Start {
        mobile: true,
        ..Start::default()
    };
    let mut ui = Ui::start(home, &[&cerbruno_vaults::PLUGIN], start);
    ui.phone();
    ui
}

#[test]
fn the_first_vault_needs_only_a_name() {
    let home = TestHome::new();
    let mut ui = phone(&home);
    ui.until_shown("button", "New vault");
    ui.fits_fingers("the welcome page");
    assert!(ui.shows("vaults-welcome-clone"));
    assert!(!ui.shows("vaults-welcome-add"), "no folder to add");

    ui.tap_key("vaults-welcome-new");
    ui.frame(0.5);
    assert!(ui.shows("vaults-new-name"));
    assert!(!ui.shows("vaults-new-folder") && !ui.shows("vaults-new-choose"));
    ui.fits_fingers("the dialog");
    // Else the keyboard keeps each word to itself until it is finished, and
    // the button to go on stays off.
    assert_eq!(ui.rt.core().focused_editable_autocorrect(), Some(false));

    // A keyboard may keep the word to itself all the same.
    let word = Ime::Preedit("Plants".into(), Some((6, 6)), Vec::new());
    ui.rt.ime(word);
    ui.frame(0.0);
    ui.tap("button", "Create");
    ui.until("the vault", |s| s.vault().is_some());
    named(&home, "Plants");
}

#[test]
fn what_a_phone_lacks_is_not_offered() {
    let home = TestHome::new();
    let mut ui = phone(&home);
    let missing = ["vault.add", "vault.import", "vault.showFolder", "app.quit"];
    let shell = ui.shell();
    for action in shell.actions().filter(|a| missing.contains(&a.id)) {
        assert!(!(action.when)(shell), "{}", action.id);
    }
    assert!(!ui.shows("quit-button"));
    run(&mut ui, "vault.clone");
    ui.frame(0.5);
    assert!(ui.shows("vaults-clone-url"));
    assert!(!ui.shows("vaults-clone-folder") && !ui.shows("vaults-clone-choose"));
}

#[test]
fn the_name_follows_an_address_that_is_not_finished() {
    let home = TestHome::new();
    let mut ui = phone(&home);
    run(&mut ui, "vault.clone");
    ui.frame(0.5);
    ui.type_text("vaults-clone-url", "https://forge.example/you/");
    let word = Ime::Preedit("plants".into(), Some((6, 6)), Vec::new());
    ui.rt.ime(word);
    ui.frame(0.0);
    assert_eq!(field(&ui, "vaults-clone-name"), "plants");
}
