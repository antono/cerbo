//! The vault history, the diff view and the History tab.

use crate::kit::*;
use cerbo_gtk_e2e::*;
use serde_json::json;

fn open_history(app: &App) {
    app.click("vault-history-button");
    app.wait_state("mainView", &json!("vault-history"));
}

fn commit_line(app: &App, line: &str, subject: &str) {
    edit_page(app, line);
    git(&app.vault(), &["commit", "--quiet", "--all", &format!("--message={subject}")]);
}

#[test]
fn the_button_shows_the_commits_and_goes_back() {
    let app = start_clean(repository());
    commit_line(&app, "one", "First 137");
    commit_line(&app, "two", "Second 137");
    open_history(&app);
    app.get("vault-history-clean");
    app.wait("the commits", || (texts(&app, "vault-history-commit").first()? == "Second 137").then_some(()));
    let commits = texts(&app, "vault-history-commit");
    assert_eq!(commits[..2], ["Second 137", "First 137"]);
    assert_eq!(commits.last().unwrap(), "vault");
    app.screenshot("git-history.png");
    // A commit made meanwhile appears.
    commit_line(&app, "three", "Third 137");
    eventually("the new commit", || (texts(&app, "vault-history-commit").first()? == "Third 137").then_some(()));
    app.click("vault-history-close");
    app.wait_state("mainView", &json!("preview"));
    open_history(&app);
    app.click("vault-history-button");
    app.wait_state("mainView", &json!("preview"));
}

#[test]
fn an_uncommitted_change_is_shown_and_discarded() {
    let app = start_clean(repository());
    let (before, page) = (head(&app.vault()), on_disk(&app));
    open_page(&app);
    edit_page(&app, "unwanted 137");
    wait_indicator(&app, "1 change to commit");
    eventually("the page", || app.state("text").as_str()?.contains("unwanted 137").then_some(()));
    open_history(&app);
    app.wait("the change", || (app.find("vault-history-object")?.text() == "Index").then_some(()));
    app.get_text("Note · edited");
    app.click("vault-history-diff");
    app.wait_state("mainView", &json!("diff"));
    assert_eq!(app.get("object-diff-title").text(), "Index");
    assert_eq!(app.get("object-diff-about").text(), "Uncommitted changes");
    app.wait("the text", || app.find("object-diff-runs-text")?.text().contains("unwanted 137").then_some(()));
    app.screenshot("git-diff.png");
    app.click("object-diff-close");
    app.wait_state("mainView", &json!("vault-history"));

    app.click("vault-history-discard");
    app.get("vault-history-discard-dialog");
    app.get_text("Discard Changes to “Index”?");
    app.screenshot("git-discard.png");
    app.click_text("Cancel");
    app.gone("vault-history-discard-dialog");
    assert!(on_disk(&app).contains("unwanted 137"));
    app.click("vault-history-discard");
    app.get("vault-history-discard-dialog");
    app.click_text("Discard Changes");
    app.get("vault-history-clean");
    assert_eq!(on_disk(&app), page);
    assert_eq!(head(&app.vault()), before, "discarding makes no commit");
    app.click("vault-history-close");
    eventually("the page", || (!app.state("text").as_str()?.contains("unwanted 137")).then_some(()));
}

#[test]
fn discarding_a_new_page_trashes_it_and_a_trashed_one_comes_back() {
    let setup = repository();
    let root = setup.root().to_owned();
    let app = start_clean(setup);
    let vault = app.vault();
    let new = add_page(&root, &vault, "Fresh 137", None, "text\n");
    open_history(&app);
    app.get_text("Fresh 137");
    app.get_text("Note · created");
    app.click("vault-history-discard");
    app.click_text("Move to Trash");
    eventually("the trash", || (!vault.join("vault").join(&new).exists()).then_some(()));
    std::thread::sleep(std::time::Duration::from_secs(3));for n in app.tree().iter().filter(|n|n.visible()&&!n.text().is_empty()) {eprintln!("N {} {}",n.name(),n.text())}
    app.get_text("Note · trashed");
    // New and in the trash: nothing to go back to.
    app.gone("vault-history-discard");
    commit_leftovers(&vault);
    app.get("vault-history-clean");

    let ctx = vault_ctx(&root, &vault);
    cerbo_core::page::page_delete(&ctx, TEST_PAGE.into()).unwrap();
    eventually("the change", || app.find("vault-history-discard"));
    app.click("vault-history-discard");
    app.click_text("Bring Back");
    eventually("the page", || vault.join(page_file(TEST_PAGE)).exists().then_some(()));
    app.get("vault-history-clean");
}

#[test]
fn an_open_commit_shows_its_objects() {
    let app = start_clean(repository());
    commit_line(&app, "one", "First 137");
    commit_line(&app, "two", "Second 137\n\nWhy it was done.");
    open_history(&app);
    app.wait("the commits", || (texts(&app, "vault-history-commit").len() >= 3).then_some(()));
    app.click_text("Second 137");
    app.get("vault-history-commit-object");
    app.get_text("Why it was done.");
    app.get_text(&head(&app.vault())[..10]);
    app.screenshot("git-history-commit.png");
    app.click("vault-history-preview");
    app.wait_state("mainView", &json!("diff"));
    let about = app.get("object-diff-about").text().to_owned();
    assert_eq!(about, format!("Changes in {} · Second 137", &head(&app.vault())[..7]));
    app.wait("the text", || app.find("object-diff-runs-text")?.text().contains("two").then_some(()));
    app.click("object-diff-close");
    app.wait_state("mainView", &json!("vault-history"));
    app.get("vault-history-commit-object");
    // One at a time.
    app.click_text("First 137");
    app.wait("one open commit", || app.find_text("Why it was done.").is_none().then_some(()));
    app.click("object-row-open");
    app.wait_state("open", &json!(TEST_PAGE));
    app.wait("the page", || (app.state("mainView") != json!("vault-history")).then_some(()));
}

fn open_tab(app: &App) {
    app.key("ctrl+alt+5");
    app.wait_state("panel", &json!("history"));
    app.wait_state("rightShown", &json!(true));
}

#[test]
fn the_history_tab_previews_and_restores() {
    let app = start_clean(repository());
    let first = on_disk(&app);
    commit_line(&app, "line 137", "Add the line");
    let line = head(&app.vault());
    open_page(&app);
    open_tab(&app);
    app.wait("the entries", || (texts(&app, "history-entry") == ["Add the line", "vault"]).then_some(()));
    app.click_text("Add the line");
    app.click("history-preview");
    app.wait_state("mainView", &json!("diff"));
    app.wait("the text", || app.find("object-diff-runs-text")?.text().contains("line 137").then_some(()));
    app.screenshot("git-history-tab.png");
    app.click("object-diff-close");

    // Both can be open; the older one is restored.
    app.click_text("Add the line");
    app.gone("history-restore");
    app.click_text("vault");
    app.click("history-restore");
    eventually("the commit", || (head(&app.vault()) != line).then_some(()));
    assert_eq!(on_disk(&app), first);
    let message = head_message(&app.vault());
    assert!(message.contains("Restored from "), "{message}");
    assert_eq!(git_says(&app.vault(), &["rev-parse", "HEAD^"]), line, "the history stays whole");
    eventually("the page", || (!app.state("text").as_str()?.contains("line 137")).then_some(()));
    app.wait("the entry", || (texts(&app, "history-entry").len() == 3).then_some(()));
}

#[test]
fn restoring_over_uncommitted_changes_asks() {
    let app = start_clean(repository());
    let first = on_disk(&app);
    open_page(&app);
    open_tab(&app);
    edit_page(&app, "not committed 137");
    eventually("the note", || app.find("history-uncommitted"));
    app.click_text("vault");
    app.click("history-restore");
    app.get("history-restore-dialog");
    app.screenshot("git-restore.png");
    app.click_text("Cancel");
    app.gone("history-restore-dialog");
    assert!(on_disk(&app).contains("not committed 137"));
    app.click("history-restore");
    app.get("history-restore-dialog");
    app.click_text("Replace and Restore");
    eventually("the page", || (on_disk(&app) == first).then_some(()));
    app.gone("history-uncommitted");
}

#[test]
fn a_database_is_previewed_by_table_and_restored_whole() {
    use cerbo_core::database_edit::{DatabaseEdit, database_create, database_edit};
    let setup = repository();
    let (root, vault) = (setup.root().to_owned(), setup.vault_path());
    let ctx = vault_ctx(&root, &vault);
    let library = database_create(&ctx, "Library", None).unwrap();
    let edit = |edit: serde_json::Value| {
        let edit: DatabaseEdit = serde_json::from_value(edit).unwrap();
        database_edit(&ctx, &library, edit).unwrap()
    };
    edit(json!({ "kind": "addTable" }));
    edit(json!({ "kind": "renameTable", "table": "Table 2", "name": "books" }));
    commit_leftovers(&vault);
    let app = start_clean(setup);
    app.click_text("Library");
    app.wait_state("open", &json!(library));
    let books = vault.join(format!("vault/{library}/tables/books.csv"));
    let empty = std::fs::read_to_string(&books).unwrap();
    edit(json!({ "kind": "addRow", "table": "books", "cells": { "Name": "Fiasco" } }));
    git(&vault, &["commit", "--quiet", "--all", "--message=Add Fiasco"]);
    let full = head(&vault);

    open_tab(&app);
    eventually("the entries", || (texts(&app, "history-entry").first()? == "Add Fiasco").then_some(()));
    app.click_text("Add Fiasco");
    app.click("history-preview");
    app.wait_state("mainView", &json!("diff"));
    assert_eq!(texts(&app, "object-diff-file").len(), 1, "only the table changed");
    assert!(app.find("object-diff-file-heading").is_none(), "one file needs no heading");
    app.wait("the row", || app.tree().iter().any(|n| n.visible() && n.text().contains("Fiasco")).then_some(()));
    app.screenshot("git-diff-database.png");
    app.click("object-diff-close");
    app.click_text("Add Fiasco");
    app.gone("history-restore");

    let older = texts(&app, "history-entry")[1].clone();
    app.click_text(&older);
    app.click("history-restore");
    eventually("the commit", || (head(&vault) != full).then_some(()));
    assert_eq!(std::fs::read_to_string(&books).unwrap(), empty);
    assert!(is_clean(&vault));
    app.wait("the viewer", || (!app.tree().iter().any(|n| n.visible() && n.text() == "Fiasco")).then_some(()));
}

#[test]
fn an_attachment_can_only_be_restored() {
    let setup = repository();
    let vault = setup.vault_path();
    let uuid = "a7000137-0000-4000-8000-000000000001";
    let dir = vault.join("vault").join(uuid);
    std::fs::create_dir_all(&dir).unwrap();
    let meta = format!(
        "@prefix schema: <https://schema.org/> .\n<cerbo:///{uuid}> a schema:MediaObject ;\n\tschema:name \"data137.bin\" ;\n\tschema:encodingFormat \"application/octet-stream\" .\n"
    );
    std::fs::write(dir.join("meta.ttl"), meta).unwrap();
    std::fs::write(dir.join("data137.bin"), [1, 3, 7]).unwrap();
    append(&vault.join(page_file(TEST_PAGE)), &format!("[The data](cerbo:///{uuid})"));
    commit_leftovers(&vault);
    let app = start_clean(setup);
    app.key("ctrl+p");
    app.get("search-dialog");
    app.settle();
    app.type_text("data137");
    let hit = app.wait("the hit", || {
        app.tree().iter().map(|n| n.name().to_owned()).find(|n| n.starts_with("search-row-") && n.contains(uuid))
    });
    app.click(&hit);
    app.wait_state("open", &json!(uuid));
    open_tab(&app);
    app.click("history-entry");
    app.get("history-restore");
    assert!(app.find("history-preview").is_none());
}

#[test]
fn a_vault_without_git_keeps_no_history() {
    let app = Setup::new().vault().start();
    app.wait_state("listsLoaded", &json!(true));
    open_page(&app);
    open_tab(&app);
    app.get_text("This vault is not in git, so it keeps no history.");
}

#[test]
fn on_a_phone_the_history_and_the_diff_are_in_reach() {
    let setup = repository();
    dark(&setup);
    let app = start_clean(setup);
    open_page(&app);
    edit_page(&app, "phone 137");
    wait_indicator(&app, "1 change to commit");
    app.as_phone();
    if app.find("vault-history-button").is_none() {
        app.key("F9");
    }
    app.expect_on_screen("vault-history-button");
    app.click("vault-history-button");
    app.wait_state("mainView", &json!("vault-history"));
    if app.find("vault-history-close").is_none_or(|n| n.bounds()[0] < 0.0) {
        app.key("F9");
    }
    for name in ["vault-history-close", "vault-history-diff", "vault-history-discard"] {
        app.expect_on_screen(name);
    }
    app.screenshot("git-history-phone-dark.png");
    app.click("vault-history-diff");
    app.wait_state("mainView", &json!("diff"));
    app.expect_on_screen("object-diff-close");
    app.get("object-diff-runs-text");
    app.screenshot("git-diff-phone-dark.png");
    app.click("object-diff-close");
    app.click("vault-history-close");
    open_tab(&app);
    app.click_text("vault");
    app.expect_on_screen("history-preview");
    app.expect_on_screen("history-restore");
    app.screenshot("git-history-tab-phone-dark.png");
}
