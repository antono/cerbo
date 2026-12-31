//! Quitting commits what is left.

use crate::kit::*;
use serde_json::json;

#[test]
fn quitting_commits_the_changes_and_ends_the_app() {
    let mut app = start_clean(repository());
    let vault = app.vault();
    let before = head(&vault);
    edit_page(&app, "last words 137");
    wait_indicator(&app, "1 change to commit");
    app.key("ctrl+q");
    assert!(app.wait_exit());
    assert_eq!(git_says(&vault, &["rev-parse", "HEAD^"]), before);
    let message = head_message(&vault);
    assert!(message.starts_with("Edit Index\n\nCerbo-Format: 1\n"), "{message}");
    assert!(message.contains("Cerbo-Trigger: exit"), "{message}");
    assert!(is_clean(&vault));
}

#[test]
fn a_commit_nobody_confirms_at_quit_is_told_at_the_next_start() {
    let mut app = start_clean(repository());
    let before = head(&app.vault());
    edit_page(&app, "last words 137");
    wait_indicator(&app, "1 change to commit");
    app.as_phone();
    let paused = Paused::daemon(&app);
    app.key("ctrl+q");
    let said = app.get("exit-commit-text");
    assert_eq!(said.text(), "Committing the vault’s uncommitted changes…");
    app.expect_on_screen("exit-commit-text");
    app.screenshot("git-quit-phone.png");
    // There is nothing to stop.
    app.key("Escape");
    app.settle();
    app.get("exit-commit-dialog");
    // Nothing is lost, so nothing is asked.
    eventually("the end of the waiting", || app.log().contains("could not commit at quit").then_some(()));
    drop(paused);
    assert!(app.wait_exit());
    assert_eq!(head(&app.vault()), before, "a commit nobody waits for is not made");
    assert!(on_disk(&app).contains("last words 137"));

    app.reopen(&[]);
    app.wait_state("listsLoaded", &json!(true));
    app.get("notices-exit-commit");
    app.get_text("The commit did not finish before Cerbo quit. The changes are in the vault, not committed.");
}

#[test]
fn a_commit_that_fails_at_quit_is_told_at_the_next_start() {
    let mut app = start_clean(nameless());
    let vault = app.vault();
    let before = head(&vault);
    edit_page(&app, "last words 137");
    wait_indicator(&app, "1 change to commit");
    app.key("ctrl+q");
    assert!(app.wait_exit());
    assert_eq!(head(&vault), before);
    assert!(on_disk(&app).contains("last words 137") && !is_clean(&vault), "the change stays in the vault");

    app.reopen(&[]);
    app.wait_state("listsLoaded", &json!(true));
    app.get_text("Changes are not committed");
    let said = app.tree().iter().any(|n| n.visible() && n.text().contains("commits need a name and an email"));
    assert!(said, "the reason is not told");
    app.screenshot("git-quit-failed.png");
    app.as_phone();
    app.expect_on_screen("notices-exit-commit");
    app.expect_on_screen("exit-commit-again");
    app.screenshot("git-quit-failed-phone.png");
    app.as_desktop();
    app.click("exit-commit-again");
    app.get("commit-subject");
    app.click("commit-confirm");
    app.get("git-identity-dialog");
    app.click("git-identity-name");
    app.type_text("Ann Example");
    app.click("git-identity-email");
    app.type_text("ann@example.com");
    app.key("Return");
    app.gone("commit-dialog");
    wait_indicator(&app, "no changes to commit");
    assert_ne!(head(&vault), before);
    // It goes with the changes, and is told once.
    app.gone("notices-exit-commit");
}
