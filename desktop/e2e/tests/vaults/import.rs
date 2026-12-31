use crate::kit::*;
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn source(root: &std::path::Path, app: &str) -> PathBuf {
    let path = root.join(format!("{app} notes"));
    copy_dir(&repo().join("core/tests/fixtures/import").join(app), &path);
    path
}

fn wait_step(app: &App, step: &str) {
    wait_words(app, &format!(": {step}"));
    app.settle();
}

/// Wait until the import that was just started has ended well. It takes
/// seconds of computing, and many times that on a busy machine.
fn wait_imported(app: &App) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while app.find("import-spinner").is_some() {
        assert!(Instant::now() < deadline, "the import does not end");
        std::thread::sleep(Duration::from_millis(50));
    }
    if let Some(error) = app.find("import-error") {
        panic!("the import failed: {}", error.text());
    }
}

#[test]
fn imports_into_a_new_vault() {
    let setup = Setup::new().vault();
    let notes = source(setup.root(), "obsidian");
    let app = start(setup.picks(&[notes.to_str().unwrap()]));
    command(&app, "vault.import", "Import Vault");
    wait_dialog(&app, "import-vault-dialog");
    wait_step(&app, "Source");
    shot(&app, "vaults-import-source.png");
    on_phone(&app, "vaults-import-source-phone.png", &["import-source-tolaria-row", "import-next"]);
    app.key("Return");
    wait_step(&app, "Folder");
    wait_enabled(&app, "import-next", false);
    app.click("import-choose");
    app.get("import-detected");
    shot(&app, "vaults-import-folder.png");
    app.click("import-next");
    wait_step(&app, "Target");
    wait_words(&app, "obsidian notes");
    shot(&app, "vaults-import-target.png");
    on_phone(&app, "vaults-import-target-phone.png", &["import-name", "import-next"]);
    app.click("import-next");
    wait_step(&app, "Preview");
    wait_words(&app, "pages");
    shot(&app, "vaults-import-preview.png");
    on_phone(&app, "vaults-import-preview-phone.png", &["import-preview", "import-run"]);
    assert_eq!(registry(&app).matches("[[vaults]]").count(), 1);
    // Back and forth keeps what was chosen.
    app.click("import-back");
    wait_step(&app, "Target");
    app.click("import-next");
    wait_step(&app, "Preview");
    app.click("import-run");
    wait_imported(&app);
    app.wait("the new vault", || (app.state("vault") != json!(VAULT_ID)).then_some(()));
    wait_no_dialog(&app);
    app.wait_state("listsLoaded", &json!(true));
    assert_eq!(app.get("toolbar-vault-name").text(), "obsidian notes");
    app.get_text("Rust Ownership");
    assert!(app.root().join("data/cerbo/vaults/obsidian-notes.cerbo/cerbo.toml").exists());
    shot(&app, "vaults-import-done.png");
}

#[test]
fn another_format_is_noticed_and_a_repeat_asks() {
    let setup = Setup::new().vault();
    let notes = source(setup.root(), "tolaria");
    let app = start(setup.picks(&[notes.to_str().unwrap(), notes.to_str().unwrap()]));
    let to_preview = |again: bool| {
        command(&app, "vault.import", "Import Vault");
        wait_dialog(&app, "import-vault-dialog");
        if again {
            app.click("import-source-tolaria-row");
        }
        app.click("import-next");
        wait_step(&app, "Folder");
        app.click("import-choose");
        if !again {
            app.get("import-mismatch");
            wait_enabled(&app, "import-next", false);
            shot(&app, "vaults-import-mismatch.png");
            app.click("import-switch");
        }
        app.get("import-detected");
        wait_enabled(&app, "import-next", true);
        app.click("import-next");
        wait_step(&app, "Target");
        app.click("import-existing-row");
        app.get("import-existing-vault");
        app.click("import-next");
        wait_step(&app, "Preview");
        app.click("import-run");
    };
    to_preview(false);
    wait_imported(&app);
    wait_no_dialog(&app);
    app.get_text("Orange PI Zero 2W 2G - Octoprint");
    assert_eq!(app.state("vault"), json!(VAULT_ID));

    to_preview(true);
    wait_dialog(&app, "import-again-dialog");
    shot(&app, "vaults-import-again.png");
    app.key("Escape");
    wait_dialog(&app, "import-vault-dialog");
    app.get("import-error");
    app.click("import-run");
    wait_dialog(&app, "import-again-dialog");
    app.click_text("Import Again");
    wait_imported(&app);
    wait_no_dialog(&app);
}

/// From the command to the step that asks where the notes go.
fn to_target(app: &App) {
    command(app, "vault.import", "Import Vault");
    wait_dialog(app, "import-vault-dialog");
    app.click("import-next");
    wait_step(app, "Folder");
    app.click("import-choose");
    app.get("import-detected");
    wait_enabled(app, "import-next", true);
    app.click("import-next");
    wait_step(app, "Target");
}

#[test]
fn imports_into_a_chosen_folder_and_tells_what_stays_behind() {
    let setup = Setup::new().vault();
    let (notes, home) = (source(setup.root(), "obsidian"), setup.root().join("home"));
    let app = start(setup.picks(&[notes.to_str().unwrap(), home.to_str().unwrap()]));
    to_target(&app);
    fill(&app, "import-path", "/tmp/elsewhere");
    wait_words(&app, "must end in .cerbo");
    wait_enabled(&app, "import-next", false);
    app.click("import-path-choose");
    let folder = home.join("obsidian-notes.cerbo");
    wait_words(&app, folder.to_str().unwrap());
    wait_enabled(&app, "import-next", true);
    app.click("import-next");
    wait_step(&app, "Preview");
    app.get("import-unreferenced");
    assert!(!has_words(&app, "Missing Note"), "the details are folded");
    app.click("import-unresolved");
    wait_words(&app, "Missing Note");
    shot(&app, "vaults-import-details.png");
    assert!(!folder.exists(), "nothing is written before Import");
    app.click("import-run");
    wait_imported(&app);
    app.wait("the new vault", || (app.state("vault") != json!(VAULT_ID)).then_some(()));
    wait_no_dialog(&app);
    assert!(folder.join("cerbo.toml").exists());
}

#[test]
fn an_import_that_fails_says_why_and_changes_nothing() {
    let setup = Setup::new().vault();
    let notes = source(setup.root(), "obsidian");
    let taken = setup.root().join("taken.cerbo");
    fs::create_dir(&taken).unwrap();
    fs::write(taken.join("letter.txt"), "137").unwrap();
    let app = start(setup.picks(&[notes.to_str().unwrap()]));
    let before = registry(&app);
    to_target(&app);
    fill(&app, "import-path", taken.to_str().unwrap());
    app.click("import-next");
    wait_step(&app, "Preview");
    app.click("import-run");
    app.get("import-error");
    shot(&app, "vaults-import-failed.png");
    wait_dialog(&app, "import-vault-dialog");
    assert_eq!(fs::read_dir(&taken).unwrap().count(), 1);

    // The dialog can go on: a folder inside the notes is no better.
    app.click("import-back");
    wait_step(&app, "Target");
    let inside = notes.join("inside.cerbo");
    fill(&app, "import-path", inside.to_str().unwrap());
    app.click("import-next");
    wait_step(&app, "Preview");
    app.click("import-run");
    wait_words(&app, "inside the source folder");
    assert!(!inside.exists());
    assert_eq!(registry(&app), before);
    assert_eq!(app.state("vault"), json!(VAULT_ID));
    app.key("Escape");
    wait_no_dialog(&app);
}
