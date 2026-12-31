use crate::kit::*;
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::path::PathBuf;

fn source(root: &std::path::Path, app: &str) -> PathBuf {
    let path = root.join(format!("{app} notes"));
    copy_dir(&repo().join("core/tests/fixtures/import").join(app), &path);
    path
}

fn wait_step(app: &App, step: &str) {
    wait_words(app, &format!(": {step}"));
    app.settle();
}

#[test]
fn imports_into_a_new_vault() {
    let setup = Setup::new().vault();
    let notes = source(setup.root(), "obsidian");
    let app = start(setup.picks(&[notes.to_str().unwrap()]));
    command(&app, "Import Vault");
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
        command(&app, "Import Vault");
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
    wait_no_dialog(&app);
}
