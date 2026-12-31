//! Quitting commits what is left.

use crate::kit::*;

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
fn a_commit_nobody_confirms_at_quit_is_told() {
    let app = start_clean(repository());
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
    eventually("the question", || app.find("quit-uncommitted-dialog"));
    app.get_text("Commit Not Confirmed");
    expect_text_on_phone(&app, "Quit Anyway");
    expect_text_on_phone(&app, "Cancel");
    app.screenshot("git-quit-unknown-phone.png");
    drop(paused);
    app.click_text("Cancel");
    app.gone("quit-uncommitted-dialog");
    app.as_desktop();
    wait_indicator(&app, "1 change to commit");
    assert_eq!(head(&app.vault()), before, "a commit nobody waits for is not made");
}

#[test]
fn a_commit_that_fails_at_quit_is_not_passed_over() {
    let mut app = start_clean(nameless());
    let vault = app.vault();
    let before = head(&vault);
    edit_page(&app, "last words 137");
    wait_indicator(&app, "1 change to commit");
    app.key("ctrl+q");
    app.get("quit-uncommitted-dialog");
    app.get_text("Changes Not Committed");
    let said = app.tree().iter().any(|n| n.text().contains("no commit identity") && n.text().contains("uncommitted"));
    assert!(said, "the reason is not told");
    app.screenshot("git-quit-failed.png");
    app.click_text("Cancel");
    app.gone("quit-uncommitted-dialog");
    wait_indicator(&app, "1 change to commit");
    assert_eq!(head(&vault), before);

    app.as_phone();
    app.key("ctrl+q");
    app.get("quit-uncommitted-dialog");
    expect_text_on_phone(&app, "Quit Anyway");
    expect_text_on_phone(&app, "Cancel");
    app.screenshot("git-quit-failed-phone.png");
    app.click_text("Quit Anyway");
    assert!(app.wait_exit());
    assert_eq!(head(&vault), before);
    assert!(!is_clean(&vault), "the change stays in the vault");
}
