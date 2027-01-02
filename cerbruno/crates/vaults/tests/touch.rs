//! Every dialog and view of this crate on a phone, with fingers.

mod common;

use cerbo_core::agilo;
use cerbo_core::layout::{self, Layout};
use cerbruno_shell::{Event, Side};
use cerbruno_testkit::{TestHome, Ui};
use serde_json::json;

use common::*;

/// Tap the element with this key, after scrolling to it.
fn reach(ui: &mut Ui, key: &str) {
    let to = key.to_owned();
    ui.rt.update(move |_, tx| tx.scroll_into_view(to));
    ui.frame(0.5);
    ui.tap_key(key);
    ui.frame(0.5);
}

/// All of the element is on screen.
fn is_whole(ui: &Ui, key: &str) {
    let look = ui.look(key);
    assert_eq!(look.visible, look.rect, "{key}");
}

/// Answer the question of the shell that is open.
fn answer_question(ui: &mut Ui, title: &str, key: &str) {
    ui.until_said(title);
    ui.frame(0.5);
    ui.fits_fingers(title);
    ui.tap_key(key);
    ui.frame(0.5);
}

#[test]
fn vaults_are_switched_and_removed() {
    let home = TestHome::new();
    let notes = home.vault("notes");
    let work = home.vault("work");
    let gone = home.vault("gone");
    std::fs::remove_dir_all(gone.path()).unwrap();
    let mut ui = open(&home, &notes);
    ui.phone();
    run(&mut ui, "vault.switch");
    ui.until_shown("button", "Remove missing (1)");
    ui.frame(0.5);
    ui.fits_fingers("the selector");
    assert!(!ui.says("Esc"), "there are no keys");

    reach(&mut ui, &format!("vaults-remove-{}", work.entry().id));
    answer_question(&mut ui, "Remove vault from list?", "confirm-no");
    assert_eq!(vaults(&home).len(), 3);
    reach(&mut ui, &format!("vaults-row-{}", work.entry().id));
    until_vault(&mut ui, &work.entry().id);
}

#[test]
fn many_vaults_leave_room_for_the_buttons() {
    let home = TestHome::new();
    let first = home.vault("first");
    for i in 0..12 {
        home.vault(&format!("vault-{i}"));
    }
    let mut ui = open(&home, &first);
    ui.phone();
    run(&mut ui, "vault.switch");
    ui.until_shown("option", "vault-11");
    ui.frame(0.5);
    for key in ["new", "add", "folder"] {
        is_whole(&ui, &format!("vaults-selector-{key}"));
    }
    ui.tap_key("vaults-selector-close");
    until_closed(&mut ui);
}

#[test]
fn a_vault_is_made_or_cloned_above_the_keyboard() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault);
    ui.phone();
    run(&mut ui, "vault.new");
    ui.frame(0.5);
    ui.fits_fingers("a new vault");
    ui.rt.set_keyboard_inset(300.0);
    ui.frame(0.5);
    reach(&mut ui, "vaults-new-name");
    typed(&mut ui, "Field Notes 137");
    assert_eq!(field(&ui, "vaults-new-name"), "Field Notes 137");
    assert!(enabled(&ui, "vaults-new-create"));
    for key in ["vaults-new-name", "vaults-new-create"] {
        is_whole(&ui, key);
        let [_, y, _, h] = ui.look(key).rect;
        assert!(y + h <= 340.0, "{key} is under the keyboard");
    }
    ui.rt.set_keyboard_inset(0.0);
    ui.frame(0.5);
    ui.tap_key("vaults-new-cancel");
    until_closed(&mut ui);

    run(&mut ui, "vault.clone");
    ui.frame(0.5);
    ui.fits_fingers("a clone");
    let address = ui.look("vaults-clone-url").rect;
    assert!(address[2] >= 200.0, "an address can be read: {address:?}");
    ui.tap_key("vaults-clone-url-ssh");
    ui.frame(0.5);
    assert_eq!(
        example(&ui, "Repository URL"),
        "git@forge.example:you/notes.git"
    );
    ui.tap_key("vaults-clone-cancel");
    until_closed(&mut ui);
}

#[test]
fn notes_are_imported_twice() {
    const NEXT: &str = "vaults-import-next";
    let home = TestHome::new();
    let vault = home.vault("notes");
    let garden = home.path().join("garden");
    std::fs::create_dir_all(garden.join(".obsidian")).unwrap();
    std::fs::write(garden.join("Plan.md"), "one 137 and [[Nothing]]").unwrap();
    std::fs::write(garden.join("unused.pdf"), "%PDF").unwrap();
    // Its title is the longest one.
    std::fs::write(garden.join("broken.canvas"), "no canvas").unwrap();
    let mut ui = open(&home, &vault);
    ui.phone();
    for again in [false, true] {
        run(&mut ui, "vault.import");
        ui.frame(0.5);
        ui.fits_fingers("the app");
        ui.tap_key("vaults-import-tolaria");
        ui.tap_key(NEXT);
        ui.frame(0.5);
        ui.fits_fingers("the folder");
        reach(&mut ui, "vaults-import-source-choose");
        choose(&mut ui, Some(&garden));
        ui.until_shown("button", "Switch to Obsidian");
        ui.frame(0.5);
        ui.fits_fingers("the folder of the other app");
        reach(&mut ui, "vaults-import-switch");
        ui.tap_key(NEXT);
        ui.frame(0.5);
        ui.fits_fingers("a new vault for the notes");
        reach(&mut ui, "vaults-import-into-existing");
        ui.fits_fingers("a vault of the list for the notes");
        reach(&mut ui, "vaults-import-existing-trigger");
        ui.fits_fingers("the list of vaults");
        let option = ui.rt.elements().into_iter().find(|e| e.role == "option");
        let [x, y, w, h] = option.expect("a vault to choose").visible;
        ui.tap_at((x + w / 2.0, y + h / 2.0));
        ui.frame(0.5);
        ui.tap_key(NEXT);
        ui.until_shown("button", "Import");
        ui.frame(0.5);
        ui.fits_fingers("the preview");
        reach(&mut ui, "vaults-import-list-unreferenced");
        assert!(ui.says("unused.pdf"));
        ui.fits_fingers("the preview with an open list");
        if again {
            assert!(!enabled(&ui, NEXT));
            reach(&mut ui, "vaults-import-again");
        }
        ui.tap_key(NEXT);
        until_closed(&mut ui);
        until_vault(&mut ui, &vault.entry().id);
    }
}

#[test]
fn a_folder_is_renamed_before_it_opens() {
    let home = TestHome::new();
    let old = home.unsuffixed_vault("Diary");
    let mut ui = start(&home);
    until_gate(&mut ui);
    ui.phone();
    ui.fits_fingers("the new name of the folder");
    ui.tap_key("vaults-gate-main");
    until_vault(&mut ui, &old.entry().id);
}

#[test]
fn an_old_vault_is_migrated_with_or_without_git() {
    let home = TestHome::new();
    let old = home.old_layout_vault("archive");
    let mut ui = start(&home);
    until_gate(&mut ui);
    ui.phone();
    ui.fits_fingers("the migration");
    for key in ["cancel", "other", "main"] {
        is_whole(&ui, &format!("vaults-gate-{key}"));
    }
    // Commits need a name first.
    ui.tap_key("vaults-gate-main");
    ui.until_shown("dialog", "Git name and email");
    ui.frame(0.5);
    ui.fits_fingers("the name for commits");
    ui.tap_key("vaults-identity-cancel");
    ui.frame(0.5);
    ui.tap_key("vaults-gate-other");
    until_vault(&mut ui, &old.entry().id);
    assert_eq!(layout::detect(old.path()), Layout::Flat);
}

#[test]
fn the_warnings_of_a_migration_can_be_scrolled() {
    let home = TestHome::new();
    let old = home.old_layout_vault("archive");
    for i in 0..7 {
        std::fs::write(old.path().join(format!("extra-{i}.rs")), "").unwrap();
    }
    let mut ui = start(&home);
    until_gate(&mut ui);
    ui.phone();
    ui.fits_fingers("the warnings");
    assert!(!enabled(&ui, "vaults-gate-main"));
    reach(&mut ui, "vaults-gate-read");
    is_whole(&ui, "vaults-gate-main");
    ui.tap_key("vaults-gate-main");
    until_vault(&mut ui, &old.entry().id);
}

#[test]
fn a_submodule_asks_to_be_fetched() {
    let home = TestHome::new();
    home.install_daemon();
    home.unfetched_vault("archive");
    let mut ui = start(&home);
    until_gate(&mut ui);
    ui.phone();
    ui.fits_fingers("the question to fetch");
    ui.tap_key("vaults-gate-cancel");
    until_closed(&mut ui);
}

#[test]
fn the_info_renames_and_sets_up_git() {
    let home = TestHome::new();
    home.install_daemon();
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault);
    ui.phone();
    run(&mut ui, "vault.info");
    ui.until_said("Size on disk");
    ui.frame(0.5);
    ui.fits_fingers("the info");
    assert!(ui.says(&format!("ID {}", vault.entry().id)));
    ui.tap_key("vaults-info-rename");
    ui.frame(0.5);
    ui.fits_fingers("the new name");
    reach(&mut ui, "vaults-info-rename-cancel");
    assert!(!ui.shows("vaults-info-name"));

    reach(&mut ui, "vaults-info-setup");
    ui.fits_fingers("the address of the remote");
    reach(&mut ui, "vaults-setup-confirm");
    ui.until_shown("dialog", "Git name and email");
    ui.frame(0.5);
    ui.fits_fingers("the name for commits");
    ui.tap_key("vaults-identity-cancel");
    ui.frame(0.5);
    reach(&mut ui, "vaults-setup-cancel");
    ui.tap_key("vaults-info-close");
    until_closed(&mut ui);
}

#[test]
fn a_long_remote_leaves_room_for_its_button() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.git_init();
    let url = "https://forge.example/somebody/notes-of-the-whole-year-137.cerbo.git";
    vault.git(&["remote", "add", "origin", url]);
    let mut ui = open(&home, &vault);
    ui.phone();
    run(&mut ui, "vault.info");
    ui.until_shown("button", "Change");
    ui.frame(0.5);
    ui.fits_fingers("the info of a repository");
    reach(&mut ui, "vaults-info-setup");
    assert_eq!(field(&ui, "vaults-setup-url"), url);
    ui.fits_fingers("another address");
}

#[test]
fn the_agent_settings_fit() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.entry().id.clone();
    let work = home.path().join("a/rather/long/way/down/to/the/folder");
    std::fs::create_dir_all(&work).unwrap();
    let shown = work.display().to_string();
    cerbo_core::agent::set_host_enabled(home.dirs(), &id, true).unwrap();
    cerbo_core::agent::add_host_path_checked(home.dirs(), &id, &shown, false).unwrap();
    home.opencode_settings(json!({"mcp": {
        "a-calendar-with-a-rather-long-name-137": {"type": "local", "command": ["calendar-137"]},
    }}));
    let config = &home.dirs().config_dir;
    let api = "https://openrouter.ai/api/v1";
    agilo::save(config, api, "m137", Some("sk-or-v1-137137137137"), false).unwrap();
    let mut ui = open(&home, &vault);
    ui.phone();
    emit(&mut ui, Event::ShowAgentSettings);
    ui.until_said("Agent may");
    ui.until_shown("button", "Remove the stored key");
    ui.frame(0.5);
    ui.fits_fingers("the agent settings");
    let path = ui.rt.elements().into_iter();
    let mut path = path.filter(|e| e.text.as_ref() == Some(&shown));
    assert!(!path.next().unwrap().truncate, "all of the path is there");

    reach(&mut ui, "vaults-host-write-0");
    answer_question(&mut ui, "Let the agent write files?", "confirm-yes");
    ui.until("the agent may write", |_| {
        host_paths(&home, &vault) == [(work.clone(), true)]
    });

    reach(&mut ui, "vaults-agilo-settings-remove");
    ui.fits_fingers("the question about the key");
    reach(&mut ui, "vaults-agilo-settings-remove-no");
    reach(&mut ui, "vaults-agilo-settings-other");
    ui.fits_fingers("another API");
    ui.tap_key("vaults-agent-close");
    until_closed(&mut ui);
}

#[test]
fn agilo_is_set_up_in_its_tab() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plan", "one");
    let mut ui = open_page(&home, &vault, &page);
    ui.phone();
    ui.rt.update(|s, _| {
        s.show_panel(Side::Right, true);
        s.show_tab(Some("agent"));
    });
    ui.frame(0.5);
    ui.fits_fingers("the tab of the agent");
    reach(&mut ui, "vaults-agilo-tab-keys");
    ui.until_outside("the page with the keys", |o| {
        o.addresses == ["https://openrouter.ai/keys"]
    });
}

#[test]
fn a_window_without_a_vault_offers_one() {
    let home = TestHome::new();
    let gone = home.vault("gone");
    std::fs::remove_dir_all(gone.path()).unwrap();
    let mut ui = start(&home);
    ui.until_shown("button", "Remove the missing vault");
    ui.phone();
    ui.fits_fingers("the welcome");
    ui.tap_key("vaults-welcome-remove");
    answer_question(&mut ui, "Remove vault from list?", "confirm-no");
    ui.rt.update(|s, _| s.show_panel(Side::Tree, true));
    ui.frame(0.5);
    ui.fits_fingers("the sidebar");
    ui.tap_key("vaults-sidebar-switch");
    ui.frame(0.5);
    assert!(ui.shows("vaults-selector"));
}

#[test]
fn a_move_that_was_cut_short_is_finished() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.entry().id.clone();
    let to = home.path().join("moved").join("notes.cerbo");
    std::fs::create_dir(to.parent().unwrap()).unwrap();
    std::fs::rename(vault.path(), &to).unwrap();
    let record = format!(
        "id = {id:?}\nfrom = {:?}\nto = {:?}\nstate = \"placed\"\n",
        vault.path().display().to_string(),
        to.display().to_string()
    );
    let file = cerbo_core::vault_move::progress_path(&home.dirs().config_dir);
    std::fs::write(file, record).unwrap();
    let mut ui = start(&home);
    ui.until_said("The move of “notes” was cut short");
    ui.phone();
    ui.fits_fingers("the bar about the move");
    ui.tap_key("vaults-move-finish");
    until_vault(&mut ui, &id);
}
