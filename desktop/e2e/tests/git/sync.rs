//! News of the remote, and Sync.

use crate::kit::*;
use cerbo_gtk_e2e::*;
use std::time::Duration;

fn push_line(laptop: &Laptop, line: &str) -> String {
    laptop.push(&format!("Plan {line}"), |dir| append(&dir.join(page_file(TEST_PAGE)), line))
}

#[test]
fn new_commits_are_announced_once_and_synced_on_request() {
    let setup = repository();
    let laptop = with_remote(&setup);
    let app = start_clean(setup);
    for (i, line) in ["day one", "day two"].iter().enumerate() {
        push_line(&laptop, line);
        let count = i + 1;
        let commits = if count == 1 { "1 new commit".into() } else { format!("{count} new commits") };
        wait_notice(&app, &format!("{commits} on main"));
    }
    let last = push_line(&laptop, "day three");
    wait_notice(&app, "3 new commits on main");
    let shown = app.tree();
    let at = |text: &str| shown.iter().position(|n| n.text() == text).unwrap_or_else(|| panic!("no {text}"));
    assert!(at("Plan day three") < at("Plan day two") && at("Plan day two") < at("Plan day one"));
    assert!(!on_disk(&app).contains("day one"), "a fetch changes nothing");
    app.screenshot("git-notice.png");

    app.click("remote-sync");
    wait_notice(&app, "Synced: 3 new commits pulled.");
    assert_eq!(head(&app.vault()), last);
    assert!(on_disk(&app).contains("day three"));
    assert!(app.find("remote-sync").is_none());
    app.screenshot("git-synced.png");
    close_notice(&app);

    // Later: the same head stays quiet, and can still be synced.
    let last = push_line(&laptop, "day four");
    wait_notice(&app, "1 new commit on main");
    app.click("remote-later");
    std::thread::sleep(Duration::from_secs(3));
    assert!(app.find("remote-sync").is_none());
    wait_indicator(&app, "1 to pull");
    app.click("git-status");
    app.click("commit-sync");
    app.gone("commit-dialog");
    wait_notice(&app, "Synced: 1 new commit pulled.");
    assert_eq!(head(&app.vault()), last);
}

#[test]
fn an_open_page_shows_what_a_sync_brought() {
    let setup = repository();
    let laptop = with_remote(&setup);
    let app = start_clean(setup);
    open_page(&app);
    push_line(&laptop, "from the laptop");
    wait_notice(&app, "1 new commit on main");
    app.click("remote-sync");
    wait_notice(&app, "Synced: 1 new commit pulled.");
    eventually("the text", || app.state("text").as_str()?.contains("from the laptop").then_some(()));
}

#[test]
fn local_commits_are_pushed_from_the_indicator() {
    let setup = repository();
    let laptop = with_remote(&setup);
    let app = start_clean(setup);
    for phone in [false, true] {
        edit_page(&app, "mine");
        git(&app.vault(), &["commit", "--quiet", "--all", "--message=Mine"]);
        wait_indicator(&app, "1 to push");
        if phone {
            app.as_phone();
            if app.find("git-status").is_none() {
                app.key("F9");
            }
        }
        app.expect_on_screen("git-status");
        assert_eq!(app.get("git-status-ahead").text(), "↑1");
        app.click("git-status");
        app.get("commit-nothing");
        app.wait("the line", || app.tree().iter().any(|n| n.text().starts_with("main · ↑1")).then_some(()));
        app.expect_on_screen("commit-sync");
        app.click("commit-sync");
        app.gone("commit-dialog");
        wait_notice(&app, "Synced: local commits pushed.");
        app.expect_on_screen(&format!("notices-remote-{VAULT_ID}-close"));
        if phone {
            app.screenshot("git-synced-phone.png");
        }
        assert_eq!(laptop.remote_head(), head(&app.vault()));
        close_notice(&app);
        wait_indicator(&app, "up to date with the remote");
    }
}

#[test]
fn a_sync_with_uncommitted_changes_commits_them_first() {
    let setup = repository();
    let laptop = with_remote(&setup);
    let app = start_clean(setup);
    laptop.push("Add laptop note", |dir| append(&dir.join("README.md"), "Laptop note 137"));
    wait_notice(&app, "1 new commit on main");
    edit_page(&app, "desktop line");
    let before = head(&app.vault());
    app.click("remote-sync");
    app.get("commit-sync-why");
    assert_eq!(app.get("commit-sync").text(), "Commit & Sync");
    assert_eq!(app.get("commit-subject").text(), "Edit Index");
    assert_eq!(head(&app.vault()), before);
    app.screenshot("git-commit-sync.png");
    app.click("commit-sync");
    app.gone("commit-dialog");
    wait_notice(&app, "Synced: 1 new commit merged and pushed.");
    assert_eq!(laptop.remote_head(), head(&app.vault()));
    assert_eq!(git_says(&app.vault(), &["rev-list", "--parents", "-n", "1", "HEAD"]).split(' ').count(), 3);
    assert!(on_disk(&app).contains("desktop line"));
    wait_indicator(&app, "no changes to commit");
}

#[test]
fn a_sync_that_fails_says_why_and_can_be_tried_again() {
    let setup = repository();
    let laptop = with_remote(&setup);
    let app = start_clean(setup);
    let away = laptop.bare.with_extension("away");
    std::fs::rename(&laptop.bare, &away).unwrap();
    app.click("git-status");
    app.click("commit-sync");
    wait_notice(&app, "Sync failed");
    app.screenshot("git-sync-failed.png");
    std::fs::rename(&away, &laptop.bare).unwrap();
    app.click("sync-again");
    wait_notice(&app, "Already up to date.");
}

#[test]
fn another_vault_has_its_own_notice_with_its_name() {
    let setup = repository();
    let other = "00000000-0000-4000-8000-000000000138";
    setup.other_vault(other, "Second");
    let path = setup.root().join("Second.cerbo");
    commit_all(&path);
    let laptop = {
        let bare = setup.root().join("second.git");
        let clone = setup.root().join("second-laptop");
        git(setup.root(), &["init", "--quiet", "--bare", "--initial-branch=main", bare.to_str().unwrap()]);
        git(&path, &["remote", "add", "origin", bare.to_str().unwrap()]);
        git(&path, &["push", "--quiet", "-u", "origin", "main"]);
        git(setup.root(), &["clone", "--quiet", bare.to_str().unwrap(), clone.to_str().unwrap()]);
        Laptop { dir: clone, bare }
    };
    // The daemon fetches the vaults it has open: open that one, then ours.
    let app = start_clean(setup);
    let name = app.window_title();
    let switch = |vault: &str| {
        app.click("toolbar-vault");
        app.click_text(vault);
    };
    switch("Second");
    app.wait_state("vault", &serde_json::json!(other));
    app.wait_state("listsLoaded", &serde_json::json!(true));
    commit_leftovers(&path);
    switch(VAULT_NAME);
    app.wait_state("vault", &serde_json::json!(VAULT_ID));
    laptop.push("From afar", |dir| append(&dir.join("cerbo.toml"), "# 137"));
    wait_notice(&app, "Second: 1 new commit on main");
    edit_like(&path);
    app.click("remote-sync");
    wait_notice(&app, "Second: Sync needs a commit first");
    assert!(app.find("sync-commit-first").is_none(), "the dialog is about the open vault ({name})");
    app.screenshot("git-notice-other-vault.png");
    switch("Second");
    app.wait_state("vault", &serde_json::json!(other));
    app.click("sync-commit-first");
    app.get("commit-dialog");
}

fn edit_like(vault: &std::path::Path) {
    append(&vault.join("README.md"), "changed 137");
}
