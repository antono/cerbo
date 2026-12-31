//! Switching between vaults: the button, the list and its keys.

mod common;

use cerbruno_shell::{How, Target};
use cerbruno_testkit::{TestHome, Ui, covers};

use common::*;

fn rows(ui: &Ui) -> Vec<String> {
    let options = ui.rt.elements().into_iter().filter(|e| e.role == "option");
    options.filter_map(|e| e.label).collect()
}

/// The name of the selected row.
fn selected(ui: &Ui) -> String {
    let selected = ui.rt.elements().into_iter().find(|e| {
        let row = e
            .key
            .as_deref()
            .is_some_and(|k| k.starts_with("vaults-row-"));
        row && e.fill.a > 0.0
    });
    selected.and_then(|e| e.label).expect("a selected row")
}

/// Press a key and let the colours follow.
fn press(ui: &mut Ui, key: &str) {
    ui.keys(key);
    ui.frame(0.5);
}

fn is_open(ui: &Ui) -> bool {
    ui.shows("vaults-selector")
}

#[test]
fn the_chosen_vault_opens_and_edits_of_the_old_one_are_kept() {
    covers!("vault-01");
    let home = TestHome::new();
    let notes = home.vault("notes");
    let page = notes.page("Plan", "one");
    let work = home.vault("work");
    let mut ui = open_page(&home, &notes, &page);

    ui.click_key("around-text");
    ui.keys("ctrl+end");
    typed(&mut ui, "137");
    ui.frame(0.0);
    ui.keys("ctrl+o");
    ui.keys("down");
    ui.keys("enter");
    ui.frame(0.0);
    assert!(!is_open(&ui), "it closes at once");
    until_vault(&mut ui, &work.entry().id);
    assert!(notes.read(&page).contains("one137"), "the edit was saved");

    ui.keys("ctrl+o");
    ui.click("option", "notes");
    assert!(!is_open(&ui));
    until_vault(&mut ui, &notes.entry().id);
    assert_eq!(home.backend().last_vault().unwrap().id, notes.entry().id);
}

#[test]
fn the_window_says_that_another_vault_is_opening() {
    covers!("vault-01", "vault-104");
    let home = TestHome::new();
    let notes = home.vault("notes");
    let work = home.vault("work");
    let mut ui = open(&home, &notes);
    for (width, from, to) in [(1200.0, &notes, &work), (400.0, &work, &notes)] {
        ui.resize(width, 760.0);
        ui.frame(0.3);
        assert!(!ui.says("Opening vault…"));
        let files = hold_files(&mut ui);
        let id = to.entry().id.clone();
        ui.rt.update(move |s, tx| s.open_vault(id, None, tx));
        ui.frame(0.0);
        ui.frame(0.3);
        assert_eq!(opened(&ui), Some(from.entry().id.clone()), "it still shows");
        let sign = ui.look("vaults-working");
        assert_eq!(sign.label.as_deref(), Some("Opening vault…"));
        assert_eq!(sign.rect, sign.visible, "in a window {width} wide");
        drop(files);
        until_vault(&mut ui, &to.entry().id);
        assert!(!ui.says("Opening vault…"));
    }
}

#[test]
fn the_toolbar_names_the_vault_and_opens_the_list() {
    covers!("vault-02", "shell-44", "shell-179");
    let home = TestHome::new();
    // The name is the one in the list, not the one of the folder.
    let vault = home.vault("notes");
    let mut list = cerbo_core::vault::load_vaults(home.dirs()).unwrap();
    list.vaults[0].name = "My Notes".into();
    cerbo_core::vault::save_vaults(home.dirs(), &list).unwrap();

    let mut ui = open(&home, &vault);
    ui.rt.update(|s, tx| s.open(Target::Nothing, How::Push, tx));
    ui.until("no page is open", |s| s.doc().is_none());
    assert!(ui.says("Select a page from the sidebar, or create a new one."));
    assert_eq!(ui.rt.window_title(), Some("My Notes"));
    let button = ui.look("vault-button");
    assert_eq!(button.label.as_deref(), Some("Switch vault: My Notes"));
    let page = vault.page("Plan", "one");
    ui.until("the new page is known", |s| {
        s.objects().by_title("Plan").len() == 1
    });
    ui.rt
        .update(move |s, tx| s.open(Target::object(page), How::Push, tx));
    ui.until("the page opens", |s| s.doc().is_some());
    assert_eq!(ui.rt.window_title(), Some("Plan — My Notes"));

    ui.click_key("vault-button");
    assert!(is_open(&ui));
    ui.keys("escape");
    assert!(!is_open(&ui));
}

#[test]
fn without_a_vault_the_button_adds_one() {
    covers!("vault-02", "shell-44", "shell-179");
    let home = TestHome::new();
    let mut ui = start(&home);
    ui.until_said("Welcome to Cerbo. Add a vault to begin.");
    assert!(ui.says("Add a vault to get started."), "in the sidebar");
    assert_eq!(ui.rt.window_title(), Some("Cerbo"));
    assert_eq!(ui.look("vault-button").label.as_deref(), Some("Add vault"));
    ui.click_key("vault-button");
    choose(&mut ui, None);
    assert!(!is_open(&ui));
}

#[test]
fn a_narrow_window_has_the_button_in_the_drawer() {
    covers!("vault-02");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault);
    ui.resize(400.0, 760.0);
    ui.frame(0.3);
    assert!(!ui.shows("vault-button"));
    ui.click_key("toggle-tree");
    ui.frame(0.3);
    ui.click_key("vault-button");
    ui.frame(0.3);
    assert!(is_open(&ui));
    let panel = ui.look("vaults-selector").rect;
    assert!(panel[0] >= 0.0 && panel[0] + panel[2] <= 400.0, "{panel:?}");
}

#[test]
fn keys_open_the_list_and_add_a_vault() {
    covers!("vault-03", "shell-10", "shell-11", "shell-12", "shell-13");
    let home = TestHome::new();
    let notes = home.vault("notes");
    let other = home.unregistered_vault("other");
    let mut ui = open(&home, &notes);
    ui.keys("ctrl+o");
    assert!(ui.has("dialog", "Switch Vault"));
    ui.keys("ctrl+o");
    assert!(!is_open(&ui));

    ui.keys("ctrl+shift+o");
    assert!(!is_open(&ui), "the list is not shown");
    let (_, options) = ui.rt.file_dialog().expect("the dialog of the system");
    assert_eq!(
        options.directory.as_deref(),
        std::env::home_dir().as_deref()
    );
    choose(&mut ui, Some(other.path()));
    until_vault(&mut ui, &other.entry().id);
    assert_eq!(named(&home, "other").path, other.path());

    let labels: Vec<_> = ui
        .shell()
        .actions()
        .map(|a| (a.id, (a.label)(ui.shell())))
        .collect();
    for (id, label) in [("vault.switch", "Switch vault"), ("vault.add", "Add vault")] {
        assert!(
            labels.contains(&(id, label.to_owned())),
            "command mode has {label}"
        );
    }
}

#[test]
fn the_list_is_walked_with_keys_and_tells_vaults_apart() {
    covers!("vault-04", "editor-79");
    let home = TestHome::new();
    let long = home
        .path()
        .join("a/rather/long/way/down/to/the/folder/where/somebody/keeps/their/notes/of/the/year");
    let first = home.vault("notes");
    let open_one = home.vault_in(&long, "notes");
    let last = home.vault("work");
    let mut ui = open(&home, &open_one);
    ui.keys("ctrl+o");
    ui.frame(0.5);
    assert_eq!(rows(&ui), ["notes", "notes", "work"]);

    let key = |v: &cerbruno_testkit::TestVault| format!("vaults-row-{}", v.entry().id);
    let is_selected = |ui: &Ui, v| ui.look(&key(v)).fill.a > 0.0;
    assert!(is_selected(&ui, &open_one), "the open vault is selected");
    press(&mut ui, "j");
    assert!(is_selected(&ui, &last));
    press(&mut ui, "down");
    assert!(is_selected(&ui, &first), "it goes round");
    press(&mut ui, "k");
    assert_eq!(selected(&ui), "work");
    assert!(is_on(&ui, "work"), "a screen reader hears it too");
    press(&mut ui, "home");
    assert!(is_selected(&ui, &first));
    press(&mut ui, "end");
    assert!(is_selected(&ui, &last));

    // The folder is seen, however long the way to it is.
    assert!(ui.says(first.path().to_str().unwrap().rsplit_once('/').unwrap().0));
    let row = ui.look(&key(&open_one));
    let mut folder = ui.rt.elements().into_iter().filter(|e| {
        let inside = e.rect[1] >= row.rect[1] && e.rect[1] < row.rect[1] + row.rect[3];
        inside && e.text.as_deref() == Some("/notes.cerbo")
    });
    let folder = folder.next_back().expect("the last folder of the path");
    let right = folder.rect[0] + folder.rect[2];
    assert!(
        right <= row.rect[0] + row.rect[2] - 30.0,
        "it is not cut off"
    );
    ui.hover("option", "notes");
    assert_eq!(row.help.as_deref(), open_one.path().to_str());
}

#[test]
fn new_and_add_take_the_place_of_the_list() {
    covers!("vault-05");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault);
    ui.keys("ctrl+o");
    ui.click_key("vaults-selector-new");
    assert!(!is_open(&ui));
    assert!(ui.has("dialog", "New vault"));
    ui.keys("escape");
    ui.frame(0.3);

    ui.keys("ctrl+o");
    ui.click_key("vaults-selector-add");
    assert!(!is_open(&ui));
    choose(&mut ui, None);
    assert_eq!(vaults(&home).len(), 1);
}

#[test]
fn every_vault_has_the_icon_of_cerbo() {
    covers!("vault-06");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault);
    ui.keys("ctrl+o");
    let row = ui.look(&format!("vaults-row-{}", vault.entry().id)).rect;
    // The picture has no name of its own, so nothing is said about it.
    let node = ui.look(&format!("vaults-icon-{}", vault.entry().id));
    assert_eq!(node.accessible_name, None);
    let [x, y, w, h] = node.rect;
    assert!(
        x >= row[0] && x < row[0] + 30.0 && w == h,
        "before the name"
    );
    assert!(y > row[1] && y + h < row[1] + row[3], "inside its line");
    let file = include_str!("../../../../src/favicon.svg");
    assert!(file.contains("<svg"), "{file}");
    assert!(cerbruno_shell::icons::CERBO.body == file, "it is that file");
}
