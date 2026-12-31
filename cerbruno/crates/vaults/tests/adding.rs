//! Vaults that come into the list, and leave it.

mod common;

use cerbo_core::storage::storage_dir;
use cerbruno_testkit::{TestHome, Ui, covers};

use common::*;

#[test]
fn a_chosen_folder_is_added_and_opens() {
    covers!("vault-07", "shell-12", "shell-13");
    let home = TestHome::new();
    let other = home.unregistered_vault("other");
    let mut ui = start(&home);
    ui.until_shown("button", "Add vault to begin");
    ui.click_key("vaults-welcome-add");
    let (_, options) = ui.rt.file_dialog().expect("at once");
    assert_eq!(options.directory, std::env::home_dir(), "it starts at home");
    choose(&mut ui, None);
    assert!(vaults(&home).is_empty(), "nothing was chosen");
    assert!(!ui.says("Adding vault..."));

    ui.click_key("vaults-welcome-add");
    let files = hold_files(&mut ui);
    choose(&mut ui, Some(other.path()));
    assert!(ui.says("Adding vault..."));
    drop(files);
    until_vault(&mut ui, &other.entry().id);
    assert!(!ui.says("Adding vault..."));
    assert_eq!(vaults(&home)[0].name, "other", "without .cerbo");
}

#[test]
fn a_folder_that_is_no_vault_stays_out_of_the_list() {
    covers!("vault-07");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let empty = home.path().join("empty.cerbo");
    let plain = home.path().join("plain");
    let unnamed = home.path().join("unnamed");
    std::fs::create_dir(&empty).unwrap();
    std::fs::create_dir(&plain).unwrap();
    std::fs::rename(home.unregistered_vault("other").path(), &unnamed).unwrap();
    let mut ui = open(&home, &vault);
    for folder in [&empty, &plain] {
        run(&mut ui, "vault.add");
        choose(&mut ui, Some(folder));
        ui.until_said("Not a Cerbo vault");
        assert!(!ui.says("cerbo vault move"), "that would not help");
        ui.frame(0.3);
        ui.click("button", "Cancel");
        until_closed(&mut ui);
        assert_eq!(vaults(&home).len(), 1);
        assert_eq!(opened(&ui).as_ref(), Some(&vault.entry().id));
    }
    for (folder, why) in [
        (&unnamed, "cerbo vault move"),
        (&vault.path().to_owned(), "already"),
    ] {
        run(&mut ui, "vault.add");
        choose(&mut ui, Some(folder));
        ui.until_said(why);
        assert!(ui.says("Could not add the vault"));
        assert_eq!(vaults(&home).len(), 1);
        assert_eq!(opened(&ui).as_ref(), Some(&vault.entry().id));
    }
}

#[test]
fn notes_added_as_a_vault_can_be_imported() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let garden = home.path().join("garden");
    std::fs::create_dir_all(garden.join(".obsidian")).unwrap();
    std::fs::write(garden.join("Plan.md"), "one 137").unwrap();
    let mut ui = open(&home, &vault);
    run(&mut ui, "vault.add");
    choose(&mut ui, Some(&garden));
    ui.until_said("Not a Cerbo vault");
    ui.frame(0.3);
    ui.click("button", "Import vault");
    ui.until_said("Detected Obsidian (");
    assert!(ui.has("dialog", "Import vault"));
    assert_eq!(
        field(&ui, "vaults-import-source-path"),
        garden.to_str().unwrap()
    );
    assert!(enabled(&ui, "vaults-import-next"));
}

fn name(ui: &mut Ui, name: &str) {
    retype(ui, "vaults-new-name", name);
}

#[test]
fn a_new_vault_goes_into_the_storage() {
    covers!("vault-08");
    let home = TestHome::with_env(OFFLINE);
    let storage = storage_dir(home.dirs()).unwrap();
    let mut ui = start(&home);
    ui.until_shown("button", "New vault");
    ui.click_key("vaults-welcome-new");
    ui.frame(0.0);
    assert!(has_caret(&ui, "vaults-new-name"));
    assert!(!enabled(&ui, "vaults-new-create"));
    assert!(!ui.says("Enter a name for the vault."), "not before typing");

    typed(&mut ui, "...");
    ui.frame(0.0);
    assert!(ui.says("The name needs a letter or a digit."));
    assert!(!enabled(&ui, "vaults-new-create"));
    name(&mut ui, "Field Notes 137");
    let hint = format!(
        "Leave empty to keep the vault in {}, as field-notes-137.cerbo",
        storage.display()
    );
    assert!(ui.says(&hint));
    ui.keys("enter");
    ui.until("the vault opens", |s| s.vault().is_some());
    assert!(!ui.shell().dialog_open());
    let vault = named(&home, "Field Notes 137");
    assert_eq!(vault.path, storage.join("field-notes-137.cerbo"));
    assert!(vault.path.join("cerbo.toml").is_file());
    assert_eq!(opened(&ui), Some(vault.id));
}

#[test]
fn a_new_vault_wants_a_folder_with_the_suffix() {
    covers!("vault-08");
    let home = TestHome::with_env(OFFLINE);
    let mut ui = start(&home);
    ui.until_shown("button", "New vault");
    ui.click_key("vaults-welcome-new");
    name(&mut ui, "Recipes");
    ui.type_text("vaults-new-folder", "/tmp/recipes");
    assert!(ui.says("The folder name must end in .cerbo."));
    assert!(!enabled(&ui, "vaults-new-create"));

    let parent = home.path().join("kitchen");
    std::fs::create_dir(&parent).unwrap();
    ui.click_key("vaults-new-choose");
    choose(&mut ui, Some(&parent));
    let folder = parent.join("recipes.cerbo");
    assert_eq!(field(&ui, "vaults-new-folder"), folder.to_str().unwrap());
    assert!(ui.says("The folder must be missing or empty, and its name must end in .cerbo."));

    // It says why it cannot, and stays open.
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("taken"), "").unwrap();
    ui.click_key("vaults-new-create");
    ui.until("the refusal", |s| s.dialog_open());
    ui.until_shown("button", "Create");
    assert!(vaults(&home).is_empty());
    assert!(ui.rt.elements().iter().any(|e| e.role == "alert"));

    std::fs::remove_file(folder.join("taken")).unwrap();
    let list = hold_list(&home, &mut ui);
    ui.click_key("vaults-new-create");
    assert!(ui.has("button", "Creating…"));
    ui.keys("escape");
    ui.click_at(5.0, 5.0);
    assert!(ui.shell().dialog_open(), "not while it works");
    list.let_go();
    ui.until("the vault opens", |s| s.vault().is_some());
    assert_eq!(named(&home, "Recipes").path, folder);
}

#[test]
fn a_missing_vault_is_marked_and_can_be_removed() {
    covers!("vault-16");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let gone: Vec<_> = ["one", "two"].map(|n| home.vault(n)).into();
    for vault in &gone {
        std::fs::remove_dir_all(vault.path()).unwrap();
    }
    let mut ui = open(&home, &vault);
    ui.keys("ctrl+o");
    ui.until_shown("button", "Remove missing (2)");
    assert!(ui.says("folder missing"));

    // One that is picked is not opened.
    ui.click("option", "one");
    ui.until_said("Remove vault from list?");
    let text = format!(
        "\"one\" will be removed from Cerbo's list. Its folder {} no longer exists.",
        gone[0].path().display()
    );
    assert!(ui.says(&text));
    ui.keys("escape");
    ui.frame(0.3);
    assert!(ui.shows("vaults-selector"), "back to the list");
    assert_eq!(vaults(&home).len(), 3);

    ui.click("button", "Remove missing (2)");
    ui.until_said("Remove 2 vaults from list?");
    assert!(ui.says("\"one\", \"two\"."));
    ui.click("button", "Remove");
    until_listed(&mut ui, 1);
    assert_eq!(vaults(&home).len(), 1);
    assert!(ui.shows("vaults-selector"));
    assert!(!ui.has("button", "Remove missing (2)"));
}

fn until_listed(ui: &mut Ui, count: usize) {
    for _ in 0..400 {
        let rows = ui.rt.elements().into_iter().filter(|e| e.role == "option");
        if rows.count() == count {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        ui.frame(0.1);
    }
    panic!("the list never had {count} vaults");
}

#[test]
fn removing_a_vault_asks_and_keeps_its_files() {
    covers!("vault-16");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let other = home.vault("other");
    let mut ui = open(&home, &vault);
    ui.keys("ctrl+o");
    ui.click("button", "Remove other from the list");
    ui.until_said("Remove vault from list?");
    let text = format!(
        "\"other\" will be removed from Cerbo's list. Its files stay in {}; Add vault brings it back.",
        other.path().display()
    );
    assert!(ui.says(&text));
    ui.frame(0.3);
    ui.keys("enter");
    ui.frame(0.3);
    assert_eq!(vaults(&home).len(), 2, "Cancel is preselected");

    ui.keys("end");
    ui.keys("delete");
    ui.until_said("Remove vault from list?");
    ui.frame(0.3);
    ui.keys("right");
    ui.keys("enter");
    until_listed(&mut ui, 1);
    assert_eq!(vaults(&home).len(), 1);
    assert!(other.path().join("cerbo.toml").is_file());
    assert_eq!(opened(&ui).as_ref(), Some(&vault.entry().id));
}

#[test]
fn removing_the_open_vault_saves_and_opens_the_next() {
    covers!("vault-16");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plan", "one");
    let other = home.vault("other");
    let mut ui = open_page(&home, &vault, &page);
    ui.click_key("around-text");
    ui.keys("ctrl+end");
    typed(&mut ui, "137");
    ui.frame(0.0);
    run(&mut ui, "vault.remove");
    ui.until_said("Remove vault from list?");
    ui.click("button", "Remove");
    until_vault(&mut ui, &other.entry().id);
    assert!(vault.read(&page).contains("one137"));

    run(&mut ui, "vault.remove");
    ui.until_said("Remove vault from list?");
    ui.click("button", "Remove");
    ui.until_said("Welcome to Cerbo. Add a vault to begin.");
    assert!(opened(&ui).is_none());
    assert!(vaults(&home).is_empty());
}

#[test]
fn the_open_vault_stays_while_an_edit_cannot_be_saved() {
    covers!("vault-16");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plan", "one");
    let other = home.vault("other");
    let mut ui = open_page(&home, &vault, &page);
    write_on(&mut ui, "137");
    allow_saving(&vault, &page, false);
    run(&mut ui, "vault.remove");
    ui.until_said("Remove vault from list?");
    ui.click("button", "Remove");
    until_not_saved(&mut ui);
    assert_eq!(vaults(&home).len(), 2, "Cerbo still knows the vault");
    assert_eq!(opened(&ui).as_ref(), Some(&vault.entry().id));
    assert!(!vault.read(&page).contains("137"));

    allow_saving(&vault, &page, true);
    run(&mut ui, "vault.remove");
    ui.until_said("Remove vault from list?");
    ui.click("button", "Remove");
    until_vault(&mut ui, &other.entry().id);
    assert_eq!(vaults(&home).len(), 1);
    assert!(vault.read(&page).contains("one137"));
}

#[test]
fn a_missing_vault_that_came_back_stays_in_the_list() {
    covers!("vault-16");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let one = home.vault("one");
    let away = home.path().join("away");
    std::fs::rename(one.path(), &away).unwrap();
    let mut ui = open(&home, &vault);
    ui.keys("ctrl+o");
    ui.until_shown("button", "Remove missing (1)");
    ui.click("button", "Remove missing (1)");
    ui.until_said("Remove vault from list?");
    assert!(ui.says("no longer exists."));

    // Such as a disk that is there again before the person answers.
    std::fs::rename(&away, one.path()).unwrap();
    ui.click("button", "Remove");
    finish_files(&mut ui);
    assert_eq!(vaults(&home).len(), 2);
    // The list is read again after that.
    finish_files(&mut ui);
    ui.frame(0.3);
    assert!(!ui.has("button", "Remove missing (1)"));
}

#[test]
fn the_folder_of_the_vault_opens_in_the_file_manager() {
    covers!("vault-15");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault);
    ui.keys("ctrl+o");
    ui.click_key("vaults-selector-folder");
    assert!(!ui.shows("vaults-selector"));
    let folder = vault.path().to_owned();
    ui.until_outside("the folder opens", |o| o.opened == [folder.clone()]);
    run(&mut ui, "vault.showFolder");
    ui.until_outside("the command does the same", |o| o.opened.len() == 2);
}

/// The app starts with the vaults "notes" and "other", but the folder of
/// "notes", which was open last, is gone.
fn start_without_the_last(home: &TestHome) -> (Ui, String) {
    let last = home.vault("notes");
    let other = home.vault("other");
    std::fs::remove_dir_all(last.path()).unwrap();
    let mut ui = start(home);
    ui.until_said("Could not open the vault");
    ui.until_said("Welcome to Cerbo. Choose a vault to open.");
    assert!(!ui.says("Add a vault to begin") && !ui.says("Add a vault to get started."));
    (ui, other.entry().id.clone())
}

#[test]
fn the_other_vaults_are_offered_when_the_last_one_is_gone() {
    let home = TestHome::new();
    let (mut ui, other) = start_without_the_last(&home);
    assert!(ui.shows("vaults-sidebar-switch"));
    ui.click_key("vaults-welcome-switch");
    ui.frame(0.3);
    ui.click("option", "other");
    until_vault(&mut ui, &other);
    assert!(!ui.says("Could not open the vault"));
}

#[test]
fn the_last_vault_is_taken_out_of_the_list_when_it_is_gone() {
    let home = TestHome::new();
    let (mut ui, other) = start_without_the_last(&home);
    ui.click_key("vaults-welcome-remove");
    ui.until_said("Remove vault from list?");
    assert!(ui.says("no longer exists."));
    ui.frame(0.3);
    ui.click("button", "Remove");
    until_vault(&mut ui, &other);
    assert_eq!(vaults(&home).len(), 1);
}
