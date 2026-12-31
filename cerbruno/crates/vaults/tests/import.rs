//! Importing the notes of another app.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cerbo_core::VaultContext;
use cerbo_core::vault_import::{Format, ImportOptions, plan_import, run_import};
use cerbruno_testkit::fixtures::import_source;
use cerbruno_testkit::{TestHome, Ui, covers};

use common::*;

const NEXT: &str = "vaults-import-next";

/// The notes of another app in a folder of this test.
fn notes(home: &TestHome, app: &str, name: &str) -> PathBuf {
    let folder = home.path().join("from").join(name);
    copy(&import_source(app), &folder);
    folder
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &to);
        } else {
            std::fs::write(to, std::fs::read(entry.path()).unwrap()).unwrap();
        }
    }
}

/// Every file under a folder with what is in it.
fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            all.extend(files(&path));
        } else {
            let content = std::fs::read(&path).unwrap();
            all.insert(path, content);
        }
    }
    all
}

fn dialog(ui: &mut Ui) {
    run(ui, "vault.import");
    ui.frame(0.3);
    assert!(ui.has("dialog", "Import vault"));
}

fn choose_source(ui: &mut Ui, folder: &Path) {
    ui.click_key("vaults-import-source-choose");
    choose(ui, Some(folder));
    for _ in 0..2000 {
        if !ui.says("Looking…") {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        ui.frame(0.0);
    }
    panic!("the folder was never looked at");
}

fn until_preview(ui: &mut Ui) {
    ui.until_shown("button", "Import");
    ui.frame(0.3);
}

#[test]
fn obsidian_comes_first() {
    covers!("vault-94");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault);
    dialog(&mut ui);
    assert!(is_on(&ui, "Obsidian") && !is_on(&ui, "Tolaria"));
    let top = |key: &str| ui.look(key).rect[1];
    assert!(top("vaults-import-obsidian") < top("vaults-import-tolaria"));
    assert!(ui.says("A folder with .obsidian/"));
    assert!(ui.says("A folder of notes with type: frontmatter"));
    assert!(ui.says("Your notes are only read. The source folder is never changed."));

    ui.click_key("vaults-import-tolaria");
    assert!(is_on(&ui, "Tolaria") && !is_on(&ui, "Obsidian"));
    ui.click_key(NEXT);
    ui.frame(0.3);
    assert!(ui.says("Tolaria folder"), "named after the app");
    ui.click_key("vaults-import-back");
    ui.frame(0.3);
    assert!(is_on(&ui, "Tolaria"), "the choice is kept");
    ui.keys("escape");
    until_closed(&mut ui);
}

#[test]
fn a_folder_of_the_other_app_is_noticed() {
    covers!("vault-95");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let tolaria = notes(&home, "tolaria", "tolaria");
    let obsidian = notes(&home, "obsidian", "obsidian");
    let plain = home.path().join("plain");
    std::fs::create_dir(&plain).unwrap();
    std::fs::write(plain.join("a.md"), "one").unwrap();
    let mut ui = open(&home, &vault);
    dialog(&mut ui);
    ui.keys("enter");
    ui.frame(0.3);
    assert!(ui.says("Obsidian folder"));
    assert_eq!(example(&ui, "Obsidian folder"), "No folder chosen");
    assert!(!enabled(&ui, NEXT));

    choose_source(&mut ui, &tolaria);
    assert_eq!(
        field(&ui, "vaults-import-source-path"),
        tolaria.to_str().unwrap()
    );
    assert!(ui.says("This looks like a Tolaria vault."));
    assert!(!enabled(&ui, NEXT), "Next is held back");
    ui.click("button", "Switch to Tolaria");
    assert!(ui.says("Detected Tolaria ("));
    assert!(ui.says("Tolaria folder"));
    assert!(enabled(&ui, NEXT));

    choose_source(&mut ui, &obsidian);
    ui.click("button", "Switch to Obsidian");
    assert!(ui.says("Detected Obsidian ("));

    // Neither of the two: it says so, and lets the person decide.
    choose_source(&mut ui, &plain);
    assert!(ui.says("This does not look like an Obsidian or a Tolaria vault. Its notes are read as Obsidian notes."));
    assert!(enabled(&ui, NEXT));
}

#[test]
fn notes_become_a_new_vault_after_a_preview() {
    covers!("vault-96", "vault-94");
    let home = TestHome::with_env(OFFLINE);
    let source = notes(&home, "obsidian", "My Garden");
    let before = files(&source);
    let mut ui = start(&home);
    ui.until_said("Welcome to Cerbo. Add a vault to begin.");
    dialog(&mut ui);
    ui.keys("enter");
    ui.frame(0.3);
    choose_source(&mut ui, &source);
    ui.click_key(NEXT);
    ui.frame(0.3);

    assert!(is_on(&ui, "Create a new vault"));
    assert!(!ui.shows("vaults-import-into-existing"), "there is none");
    assert_eq!(field(&ui, "vaults-import-name"), "My Garden");
    assert!(!enabled(&ui, NEXT), "it needs a folder");
    let parent = home.path().join("vaults");
    std::fs::create_dir(&parent).unwrap();
    ui.click_key("vaults-import-target-choose");
    choose(&mut ui, Some(&parent));
    let folder = parent.join("my-garden.cerbo");
    assert!(!ui.says("Empty folder"), "it need not be empty");
    let whole = format!("The vault will be {}", folder.display());
    assert!(ui.says(&whole), "also when the field is too short for it");
    assert_eq!(
        field(&ui, "vaults-import-target-path"),
        folder.to_str().unwrap()
    );
    retype(&mut ui, "vaults-import-name", "...");
    assert!(ui.says("The name needs a letter or a digit."));
    assert!(!enabled(&ui, NEXT));
    retype(&mut ui, "vaults-import-name", "Garden 137");
    let folder = parent.join("garden-137.cerbo");
    ui.keys("enter");
    until_preview(&mut ui);

    // Nothing is written yet.
    assert!(!folder.exists() && vaults(&home).is_empty());
    let summary = text_of(&ui, "vaults-import-summary");
    let form = " pages, 1 canvas and 2 attachments (";
    assert!(summary.contains(form), "{summary}");
    assert!(
        summary.contains(" rewritten, ") && summary.contains(" relation"),
        "{summary}"
    );
    let list = "vaults-import-list-unreferenced";
    let title = text_of(&ui, list);
    assert!(
        title.contains("unreferenced file, imported as an attachment"),
        "{title}"
    );
    assert!(!ui.says("unused.pdf"), "folded");
    ui.click_key(list);
    assert!(ui.says("unused.pdf"));
    ui.click_key(list);
    assert!(!ui.says("unused.pdf"));

    let list = hold_list(&home, &mut ui);
    ui.click_key(NEXT);
    assert!(ui.has("button", "Importing…"));
    assert!(ui.says("Reading notes…") && ui.shows("vaults-import-bar"));
    ui.keys("escape");
    ui.click_at(5.0, 5.0);
    assert!(ui.shell().dialog_open(), "not while it works");
    list.let_go();
    ui.until("the vault opens", |s| s.vault().is_some());
    assert!(!ui.shell().dialog_open());
    let vault = named(&home, "Garden 137");
    assert_eq!(vault.path, folder);
    assert_eq!(opened(&ui), Some(vault.id));
    for title in ["Welcome", "Rust Ownership", "Deep"] {
        assert!(!ui.shell().objects().by_title(title).is_empty(), "{title}");
    }
    assert!(files(&source) == before, "the source is as it was");
}

#[test]
fn the_progress_of_an_import_is_shown() {
    covers!("vault-96");
    let home = TestHome::new();
    let vault = home.vault("notes");
    // Enough notes to see the import work.
    let source = home.path().join("many");
    std::fs::create_dir_all(source.join(".obsidian")).unwrap();
    for i in 0..400 {
        std::fs::write(
            source.join(format!("Note {i}.md")),
            format!("[[Note 137]] {i}"),
        )
        .unwrap();
    }
    let mut ui = open(&home, &vault);
    dialog(&mut ui);
    ui.keys("enter");
    ui.frame(0.3);
    choose_source(&mut ui, &source);
    ui.click_key(NEXT);
    ui.frame(0.3);
    ui.click_key("vaults-import-into-existing");
    ui.click_key(NEXT);
    until_preview(&mut ui);
    assert!(ui.says("400 pages and 0 attachments"));
    ui.click_key(NEXT);

    let (mut preparing, mut adding, mut last) = (false, false, 0.0);
    let start = Instant::now();
    while ui.shell().dialog_open() {
        assert!(start.elapsed() < Duration::from_secs(60), "it never ends");
        if ui.shows("vaults-import-bar") {
            preparing |= ui.says("Preparing ");
            adding |= ui.says("Adding to the vault ");
            let tree = ui.rt.accessibility_tree();
            let mut nodes = tree.nodes.iter().map(|(_, node)| node);
            let bar = nodes.find(|n| n.label() == Some("Import progress"));
            let now = bar.and_then(|n| n.numeric_value()).unwrap_or(last);
            assert!(now >= last, "from {last} back to {now}");
            last = now;
        }
        ui.frame(0.0);
    }
    assert!(preparing && adding, "{preparing} {adding}");
    until_vault(&mut ui, &vault.entry().id);
    ui.until("the pages are there", |s| {
        s.objects().by_title("Note 137").len() == 1
    });
}

#[test]
fn the_same_notes_again_need_a_tick() {
    covers!("vault-97", "vault-96");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let other = home.vault("other");
    let source = notes(&home, "obsidian", "Garden");
    let mut ui = open(&home, &vault);
    let to_preview = |ui: &mut Ui| {
        dialog(ui);
        ui.keys("enter");
        ui.frame(0.3);
        choose_source(ui, &source);
        ui.click_key(NEXT);
        ui.frame(0.3);
        ui.click_key("vaults-import-into-existing");
        ui.frame(0.3);
        assert!(
            text_of(ui, "vaults-import-existing-trigger").contains("notes"),
            "the open vault"
        );
        ui.click_key(NEXT);
        until_preview(ui);
    };
    to_preview(&mut ui);
    assert!(!ui.shows("vaults-import-again"), "it is the first time");
    ui.click_key(NEXT);
    until_closed(&mut ui);
    until_vault(&mut ui, &vault.entry().id);
    let welcome = |ui: &Ui| ui.shell().objects().by_title("Welcome").len();
    ui.until("the pages are there", |s| {
        s.objects().by_title("Welcome").len() == 1
    });

    to_preview(&mut ui);
    assert!(
        ui.rt.elements().iter().any(|e| e.role == "alert"),
        "it says so"
    );
    assert!(!ui.says("--force"), "that is for the command line");
    assert!(!enabled(&ui, NEXT));
    ui.keys("enter");
    assert!(!ui.has("button", "Importing…"));
    ui.frame(0.3);
    assert_eq!(welcome(&ui), 1);
    ui.click_key("vaults-import-again");
    assert!(is_on(&ui, "Import again anyway (makes a second copy)"));
    assert!(enabled(&ui, NEXT));
    ui.click_key(NEXT);
    until_closed(&mut ui);
    ui.until("the second copy is there", |s| {
        s.objects().by_title("Welcome").len() == 2
    });

    // Another vault does not have them yet.
    dialog(&mut ui);
    ui.keys("enter");
    ui.frame(0.3);
    choose_source(&mut ui, &source);
    ui.click_key(NEXT);
    ui.frame(0.3);
    ui.click_key("vaults-import-into-existing");
    ui.click_key("vaults-import-existing-trigger");
    ui.frame(0.3);
    ui.click_key(&format!(
        "vaults-import-existing-option-{}",
        other.entry().id
    ));
    ui.frame(0.3);
    ui.click_key(NEXT);
    until_preview(&mut ui);
    assert!(!ui.shows("vaults-import-again"));
}

#[test]
fn notes_that_came_after_the_preview_are_not_imported_twice() {
    covers!("vault-97");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let source = notes(&home, "obsidian", "Garden");
    let mut ui = open(&home, &vault);
    dialog(&mut ui);
    ui.keys("enter");
    ui.frame(0.3);
    choose_source(&mut ui, &source);
    ui.click_key(NEXT);
    ui.frame(0.3);
    ui.click_key("vaults-import-into-existing");
    ui.click_key(NEXT);
    until_preview(&mut ui);
    assert!(!ui.shows("vaults-import-again"), "it is the first time");

    // Another Cerbo app is faster.
    let to = VaultContext {
        vault_path: vault.path().to_owned(),
        global: home.dirs().clone(),
    };
    let plan = plan_import(&source, Some(Format::Obsidian)).unwrap();
    run_import(&to, &plan, ImportOptions::default()).unwrap();
    let before = files(&vault.path().join("vault"));

    ui.click_key(NEXT);
    let why = until_error(&mut ui);
    assert!(why.contains("already imported"), "{why}");
    assert!(!why.contains("--force"), "that is for the command line");
    assert!(
        files(&vault.path().join("vault")) == before,
        "no second copy"
    );
}

#[test]
fn a_target_that_does_not_fit_is_refused_before_anything_is_written() {
    covers!("vault-96");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let source = notes(&home, "obsidian", "Garden");
    let before = files(&source);
    let mut ui = open(&home, &vault);
    dialog(&mut ui);
    ui.keys("enter");
    ui.frame(0.3);
    choose_source(&mut ui, &source);
    ui.click_key(NEXT);
    ui.frame(0.3);
    // Inside the notes themselves.
    ui.click_key("vaults-import-target-choose");
    choose(&mut ui, Some(&source));
    ui.click_key(NEXT);
    until_error(&mut ui);
    assert!(files(&source) == before);
    assert_eq!(vaults(&home).len(), 1);

    // A folder with something in it.
    let parent = home.path().join("full");
    std::fs::create_dir_all(parent.join("garden.cerbo")).unwrap();
    std::fs::write(parent.join("garden.cerbo/taken"), "").unwrap();
    ui.click_key("vaults-import-target-choose");
    choose(&mut ui, Some(&parent));
    ui.click_key(NEXT);
    until_error(&mut ui);
    assert_eq!(vaults(&home).len(), 1);
    assert_eq!(files(&parent).len(), 1);
}
