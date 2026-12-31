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
    eventually("no changes", || app.find("vault-history-clean"));
    eventually("the commits", || (texts(&app, "vault-history-commit").first()? == "Second 137").then_some(()));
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
    // Another view of the vault takes its place.
    open_history(&app);
    app.click("trash-button");
    app.wait_state("mainView", &json!("trash"));
    app.gone("vault-history-close");
}

#[test]
fn a_commit_tells_what_it_has() {
    let setup = repository();
    let root = setup.root().to_owned();
    let app = start_clean(setup);
    let vault = app.vault();
    let commit = |message: &str| {
        git(&vault, &["add", "--all"]);
        git(&vault, &["commit", "--quiet", "--allow-empty", &format!("--message={message}")]);
    };
    // More than the 256 KiB a diff shows, in a page that goes again.
    let big = add_page(&root, &vault, "Big 137", None, &"All of it is new. \n".repeat(16_000));
    commit("Add a big page");
    std::fs::remove_dir_all(vault.join("vault").join(&big)).unwrap();
    commit("Remove it");
    commit("Nothing 137");
    append(&vault.join("README.md"), "A line 137");
    open_history(&app);
    eventually("the file", || (app.find("vault-history-file")?.text() == "README.md").then_some(()));
    app.get_text("File · edited");
    assert!(app.find("vault-history-diff").is_none(), "a file has no diff");
    commit("Edit the readme");
    // Only git's own files changed: the app sees it when it next reads the
    // status, which it does every 15 s.
    eventually("no changes", || app.find("vault-history-clean"));
    eventually("the commits", || (texts(&app, "vault-history-commit").first()? == "Edit the readme").then_some(()));

    app.click_text("Edit the readme");
    app.wait("the file", || (app.find("vault-history-commit-file")?.text() == "README.md").then_some(()));
    app.click_text("Nothing 137");
    app.get("vault-history-commit-empty");
    app.get_text("This commit changed no vault objects.");
    app.click_text("Add a big page");
    app.wait("the page", || (app.find("vault-history-commit-object")?.text() == "Big 137").then_some(()));
    assert!(app.find("history-restore").is_none());
    // The vault does not have it any more.
    eventually("the lists", || app.find("object-row-open").is_none().then_some(()));
    app.click("vault-history-preview");
    app.wait_state("mainView", &json!("diff"));
    app.get("object-diff-too-large");
    app.get_text("This file is too large to show its changes.");
    app.screenshot("git-diff-too-large.png");
}

#[test]
fn a_long_history_comes_in_parts() {
    let setup = repository();
    let vault = setup.vault_path();
    for n in 1..=200 {
        let about = format!("Cerbo-Format: 1\nCerbo-Trigger: user\nCerbo-Object: page {TEST_PAGE} edited \"Index\"");
        git(&vault, &["commit", "--quiet", "--allow-empty", &format!("--message=Step {n}\n\n{about}")]);
    }
    let app = start_clean(setup);
    open_history(&app);
    let shown = |count: usize| {
        app.wait(&format!("{count} commits"), || (texts(&app, "vault-history-commit").len() == count).then_some(()));
    };
    shown(50);
    app.wheel("vault-history-clean", 80);
    app.expect_on_screen("vault-history-more");
    app.click("vault-history-more");
    shown(100);
    app.click("vault-history-close");

    open_page(&app);
    open_tab(&app);
    app.wait("the entries", || (texts(&app, "history-entry").len() == 200).then_some(()));
    app.get_text("Showing the latest 200 commits.");
}

#[test]
fn the_history_tab_names_agents_and_old_titles() {
    let setup = repository();
    let root = setup.root().to_owned();
    let app = start_clean(setup);
    let about = format!(
        "Cerbo-Format: 1\nCerbo-Trigger: user\nCerbo-Object: page {TEST_PAGE} renamed \"Index\" was \"Old 137\" by claude"
    );
    let message = format!("Rename the index\n\nIt is one now.\n\n{about}");
    git(&app.vault(), &["commit", "--quiet", "--allow-empty", &format!("--message={message}")]);
    open_page(&app);
    open_tab(&app);
    eventually("the entry", || (texts(&app, "history-entry").first()? == "Rename the index").then_some(()));
    let said = |part: &str| {
        app.wait(&format!("“{part}”"), || {
            app.tree().iter().any(|n| n.visible() && n.text().contains(part)).then_some(())
        });
    };
    said("E2E with agent claude");
    said("Old 137 → Index");
    app.click_text("Rename the index");
    said("It is one now.");
    app.screenshot("git-history-tab-rename.png");
    // A new title is no other text.
    app.click("history-preview");
    app.wait_state("mainView", &json!("diff"));
    said("Rename the index · no changes in the text");
    app.click("object-diff-close");
    app.gone("object-diff-close");

    // Made just now: in no commit yet.
    let new = add_page(&root, &app.vault(), "Fresh 137", None, "text\n");
    app.click_text("Fresh 137");
    app.wait_state("open", &json!(new));
    app.get_text("No commits have changed this note yet.");
    app.wait("the note", || (app.find("history-uncommitted")?.text() == "Uncommitted").then_some(()));
    said("created");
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
    app.as_phone();
    expect_text_on_phone(&app, "Discard Changes");
    expect_text_on_phone(&app, "Cancel");
    app.as_desktop();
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
    app.get_text("Note · created, trashed");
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
    app.as_phone();
    expect_text_on_phone(&app, "Replace and Restore");
    expect_text_on_phone(&app, "Cancel");
    app.as_desktop();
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
    edit(json!({ "kind": "addRow", "table": "Table", "cells": { "Name": "Rome" } }));
    edit(json!({ "kind": "addRow", "table": "books", "cells": { "Name": "Dune" } }));
    git(&vault, &["commit", "--quiet", "--all", "--message=Fill both"]);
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
    // The row about the uncommitted change goes, and the list moves up.
    eventually("the commit to be known", || texts(&app, "history-uncommitted").is_empty().then_some(()));
    app.click_text("Add Fiasco");
    app.click("history-preview");
    app.wait_state("mainView", &json!("diff"));
    let files = texts(&app, "object-diff-file");
    let heads = texts(&app, "object-diff-file-heading");
    assert_eq!(files.len(), 1, "only the table changed: {heads:?} {files:?}");
    assert!(app.find("object-diff-file-heading").is_none(), "one file needs no heading");
    app.wait("the row", || app.tree().iter().any(|n| n.visible() && n.text().contains("Fiasco")).then_some(()));
    app.screenshot("git-diff-database.png");
    app.click("object-diff-close");
    app.click_text("Add Fiasco");
    app.gone("history-restore");

    // Every changed table has its part, under its name.
    app.click_text("Fill both");
    app.click("history-preview");
    app.wait("both tables", || (texts(&app, "object-diff-file-heading") == ["Table", "books"]).then_some(()));
    app.screenshot("git-diff-tables.png");
    app.click("object-diff-close");
    app.click_text("Fill both");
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
    let file = vault.join("vault").join(uuid).join("data137.png");
    attach(&vault, uuid, "data137.png", &png(40));
    git(&vault, &["add", "--all"]);
    git(&vault, &["commit", "--quiet", "--message=A small picture"]);
    std::fs::write(&file, png(80)).unwrap();
    git(&vault, &["commit", "--quiet", "--all", "--message=A large picture"]);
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
    app.wait("the picture", || (app.find("image-size")?.text() == "80 × 80").then_some(()));
    open_tab(&app);
    app.click_text("A small picture");
    app.get("history-restore");
    assert!(app.find("history-preview").is_none());
    app.screenshot("git-history-tab-attachment.png");
    app.click("history-restore");
    eventually("the first picture", || (std::fs::read(&file).unwrap() == png(40)).then_some(()));
    app.wait("the picture", || (app.find("image-size")?.text() == "40 × 40").then_some(()));
    app.wait("the entry", || (texts(&app, "history-entry").len() == 3).then_some(()));
    wait_indicator(&app, "no changes to commit");
    // Cerbo commits an attachment as an LFS pointer and its bytes to the LFS
    // store, so git without LFS calls this one file changed.
    let path = format!("vault/{uuid}/data137.png");
    assert_eq!(git_says(&vault, &["status", "--porcelain"]), format!(" M {path}"));
    let pointer = git_says(&vault, &["show", &format!("HEAD:{path}")]);
    let oid = pointer.lines().find_map(|l| l.strip_prefix("oid sha256:")).expect("an LFS pointer");
    let stored = vault.join(".git/lfs/objects").join(&oid[..2]).join(&oid[2..4]).join(oid);
    assert_eq!(std::fs::read(stored).unwrap(), png(40));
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
