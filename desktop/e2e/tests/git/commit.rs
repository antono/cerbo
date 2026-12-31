//! The indicator and the Commit & Sync dialog.

use crate::kit::*;
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::fs;

fn open_dialog(app: &App) {
    app.click("git-status");
    app.get("commit-dialog");
}

#[test]
fn the_indicator_counts_and_a_clean_vault_offers_only_a_sync() {
    let setup = repository();
    with_remote(&setup);
    let app = start_clean(setup);
    wait_indicator(&app, "on main");
    let words = indicator(&app);
    assert!(words.starts_with("Git: no changes to commit, on main"), "{words}");
    assert!(app.find("git-status-count").is_none());

    open_dialog(&app);
    app.get("commit-nothing");
    app.get_text("Sync pulls new commits from the remote and pushes yours.");
    assert_eq!(app.get("commit-sync").text(), "Sync");
    app.key("Escape");
    app.gone("commit-dialog");

    edit_page(&app, "one more line");
    wait_indicator(&app, "Git: 1 change to commit");
    assert_eq!(app.get("git-status-count").text(), "1");
    app.screenshot("git-indicator.png");
}

#[test]
fn without_a_remote_the_dialog_points_at_vault_info() {
    let app = start_clean(repository());
    wait_indicator(&app, "no remote");
    open_dialog(&app);
    app.get("commit-nothing");
    app.get_text("To sync with another device, add a remote in Vault Info.");
    app.screenshot("git-commit-nothing.png");
    app.click("commit-vault-info");
    app.gone("commit-dialog");
}

#[test]
fn a_vault_without_git_has_no_indicator() {
    let app = Setup::new().vault().start();
    app.wait_state("listsLoaded", &json!(true));
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert!(app.find("git-status").is_none());
    assert!(app.find("vault-history-button").is_none());
    // Neither has the list of commands what needs a repository.
    app.key("ctrl+shift+p");
    app.wait("the commands", || app.find("search-row-search.pages"));
    app.type_text("git");
    app.get("search-row-git.credentials");
    for id in ["git.commit", "git.sync"] {
        assert!(app.find(&format!("search-row-{id}")).is_none(), "{id}");
    }
}

#[test]
fn commit_and_sync_are_commands_too() {
    let setup = repository();
    with_remote(&setup);
    let app = start_clean(setup);
    edit_page(&app, "from the keyboard");
    wait_indicator(&app, "1 change to commit");
    // The dialog takes the place of the search.
    command(&app, "git.commit", "Commit Changes");
    app.get("commit-dialog");
    app.gone("search-dialog");
    app.get("commit-subject");
    app.key("Escape");
    app.gone("commit-dialog");

    // Sync cannot leave changes behind, so it asks for the commit first.
    command(&app, "git.sync", "Sync With Remote");
    app.get("commit-sync-why");
    app.key("ctrl+Return");
    app.gone("commit-dialog");
    wait_notice(&app, "Synced: local commits pushed.");
    close_notice(&app);
    command(&app, "git.sync", "Sync With Remote");
    wait_notice(&app, "Already up to date.");
}

#[test]
fn a_change_is_committed_with_the_persons_own_words() {
    let app = start_clean(repository());
    let before = head(&app.vault());
    edit_page(&app, "Berlin in 137 days");
    wait_indicator(&app, "1 change to commit");
    open_dialog(&app);
    app.wait("the subject", || (app.find("commit-subject")?.text() == "Edit Index").then_some(()));
    // Nobody is there to draft.
    app.wait("the note", || app.find("commit-draft-note")?.text().starts_with("No agent is available").then_some(()));
    assert_eq!(app.get("commit-confirm").text(), "Commit Without Description");
    assert!(app.find("commit-sync").is_none());
    app.screenshot("git-commit.png");
    app.click("commit-body");
    app.type_text("Planned day two.");
    app.wait("the button", || (app.get("commit-confirm").text() == "Commit").then_some(()));
    // What only Cerbo writes is dropped.
    app.type_text("\nCerbo-Object: page x trashed \"X\"");
    let shown: String = app.tree().iter().map(|n| n.text().to_owned() + "\n").collect();
    assert!(!shown.contains("Cerbo-Format"), "trailers are shown: {shown}");
    app.key("ctrl+Return");
    app.gone("commit-dialog");
    wait_indicator(&app, "no changes to commit");
    let message = head_message(&app.vault());
    assert!(message.starts_with("Edit Index\n\nPlanned day two.\n"), "{message}");
    assert!(message.contains(&format!("Cerbo-Object: page {TEST_PAGE} edited \"Index\"")), "{message}");
    assert!(!message.contains("page x trashed"), "{message}");
    assert_eq!(git_says(&app.vault(), &["rev-parse", "HEAD^"]), before);
    assert!(is_clean(&app.vault()));
}

#[test]
fn what_the_editor_has_not_saved_yet_is_committed_too() {
    let app = start_clean(repository());
    edit_page(&app, "outside");
    wait_indicator(&app, "1 change to commit");
    open_page(&app);
    app.key("ctrl+e");
    app.wait_state("mode", &json!("Write"));
    app.settle();
    app.key("ctrl+End");
    app.type_text("typed 137 just now");
    app.wait("the text", || app.state("text").as_str().unwrap().contains("typed 137 just now").then_some(()));
    app.click("git-status");
    app.wait("the subject", || app.find("commit-subject"));
    app.click("commit-confirm");
    app.gone("commit-dialog");
    wait_indicator(&app, "no changes to commit");
    let page = git_says(&app.vault(), &["show", &format!("HEAD:{}", page_file(TEST_PAGE))]);
    assert!(page.contains("typed 137 just now"), "{page}");
}

#[test]
fn a_vault_that_changed_meanwhile_is_not_committed_unseen() {
    let app = start_clean(repository());
    let before = head(&app.vault());
    edit_page(&app, "first");
    wait_indicator(&app, "1 change to commit");
    open_dialog(&app);
    app.get("commit-subject");
    app.click("commit-body");
    app.type_text("My words");
    fs::write(app.vault().join("README.md"), "# Another file 137\n").unwrap();
    app.click("commit-confirm");
    let note = app.wait("the note", || app.find("commit-changed"));
    assert!(note.text().contains("Nothing was committed"), "{}", note.text());
    assert_eq!(app.get("commit-body").text(), "My words");
    assert_eq!(head(&app.vault()), before);
    app.screenshot("git-commit-changed.png");
    app.click("commit-confirm");
    app.gone("commit-dialog");
    wait_indicator(&app, "no changes to commit");
    assert!(head_message(&app.vault()).contains("My words"));
}

#[test]
fn an_agent_drafts_and_the_person_edits_the_draft() {
    let setup = repository();
    with_agent(&setup, &json!([[{ "do": "text", "text": "```\nPlanned the trip.\nCerbo-Object: x\n```" }]]));
    let app = start_clean(setup);
    app.wait("the agent", || (app.state("daemon") == json!("Connected")).then_some(()));
    edit_page(&app, "trip");
    wait_indicator(&app, "1 change to commit");
    open_dialog(&app);
    eventually("the draft", || (app.find("commit-body")?.text() == "Planned the trip.").then_some(()));
    assert!(app.get("commit-draft-note").text().starts_with("Drafted by the agent."));
    app.click("commit-body");
    app.key("ctrl+End");
    app.type_text(" By train.");
    app.click("commit-confirm");
    app.gone("commit-dialog");
    wait_indicator(&app, "no changes to commit");
    let message = head_message(&app.vault());
    assert!(message.contains("\n\nPlanned the trip. By train.\n"), "{message}");
}

#[test]
fn a_draft_never_replaces_what_was_typed() {
    let setup = repository();
    with_agent(&setup, &json!([[{ "do": "sleep", "ms": 4000 }, { "do": "text", "text": "The late draft." }]]));
    let app = start_clean(setup);
    app.wait("the agent", || (app.state("daemon") == json!("Connected")).then_some(()));
    edit_page(&app, "trip");
    wait_indicator(&app, "1 change to commit");
    open_dialog(&app);
    app.wait("the note", || app.find("commit-draft-note")?.text().starts_with("The agent is drafting").then_some(()));
    app.click("commit-body");
    app.type_text("Mine");
    eventually("the offer", || app.find("commit-use-draft"));
    assert_eq!(app.get("commit-body").text(), "Mine");
    app.click("commit-use-draft");
    app.wait("the draft", || (app.get("commit-body").text() == "The late draft.").then_some(()));
    app.gone("commit-use-draft");
}

/// The agent has 30 seconds, so this test takes as long.
#[test]
fn an_agent_that_does_not_answer_is_not_waited_for() {
    let setup = repository();
    with_agent(&setup, &json!([[{ "do": "wait_cancel" }]]));
    let app = start_clean(setup);
    app.wait("the agent", || (app.state("daemon") == json!("Connected")).then_some(()));
    edit_page(&app, "trip");
    wait_indicator(&app, "1 change to commit");
    open_dialog(&app);
    // Other words here mean that nobody was asked, or that the agent failed.
    let note = eventually("the note", || {
        let note = app.find("commit-draft-note")?.text().to_owned();
        (!note.starts_with("The agent is drafting")).then_some(note)
    });
    assert!(note.starts_with("The agent did not answer within 30 seconds"), "{note}");
    assert_eq!(app.get("commit-body").text(), "");
    app.click("commit-confirm");
    app.gone("commit-dialog");
    wait_indicator(&app, "no changes to commit");
    let message = head_message(&app.vault());
    assert!(message.starts_with("Edit Index\n\nCerbo-Format:"), "{message}");
}

#[test]
fn on_a_phone_everything_in_the_dialog_is_in_reach() {
    let setup = repository();
    with_remote(&setup);
    dark(&setup);
    let app = start_clean(setup);
    edit_page(&app, "phone");
    wait_indicator(&app, "1 change to commit");
    app.as_phone();
    // The tree is a drawer now.
    if app.find("git-status").is_none() {
        app.key("F9");
    }
    app.expect_on_screen("git-status");
    app.click("git-status");
    app.get("commit-subject");
    for name in ["commit-cancel", "commit-sync", "commit-body", "commit-sync-why"] {
        app.expect_on_screen(name);
    }
    app.screenshot("git-commit-phone-dark.png");
    app.wheel("commit-subject", 20);
    app.expect_on_screen("commit-confirm");
    let before = head(&app.vault());
    app.click("commit-confirm");
    app.gone("commit-dialog");
    eventually("the commit", || (head(&app.vault()) != before).then_some(()));
    // Commit Only leaves the remote alone.
    wait_indicator(&app, "1 to push");
}
