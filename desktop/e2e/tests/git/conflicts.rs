//! A sync that stops on conflicts.

use crate::kit::*;
use cerbo_gtk_e2e::*;
use serde_json::json;

struct Stopped {
    app: App,
    laptop: Laptop,
    before: String,
    mine: String,
}

/// Both sides end the page differently.
fn both_edited(setup: Setup, laptop: Laptop) -> Stopped {
    let app = start_clean(setup);
    laptop.push("Laptop ending", |dir| append(&dir.join(page_file(TEST_PAGE)), "laptop ending 137"));
    edit_page(&app, "desktop ending 137");
    git(&app.vault(), &["commit", "--quiet", "--all", "--message=Desktop ending"]);
    wait_indicator(&app, "no changes to commit");
    wait_notice(&app, "1 new commit on main");
    let (before, mine) = (head(&app.vault()), on_disk(&app));
    app.click("remote-sync");
    app.get("conflict");
    Stopped { app, laptop, before, mine }
}

fn stopped() -> Stopped {
    let setup = repository();
    let laptop = with_remote(&setup);
    both_edited(setup, laptop)
}

impl Stopped {
    fn merged_and_pushed(&self) {
        self.app.gone("conflicts-dialog");
        wait_notice(&self.app, "Synced: 1 new commit merged and pushed.");
        let vault = self.app.vault();
        assert_eq!(self.laptop.remote_head(), head(&vault));
        assert_eq!(git_says(&vault, &["rev-list", "--parents", "-n", "1", "HEAD"]).split(' ').count(), 3);
        assert!(is_clean(&vault));
    }
}

/// Both sides changed the second and the eighteenth of twenty lines.
fn two_places() -> Stopped {
    let page = |who: &str| -> String {
        (1..=20).map(|n| if n == 2 || n == 18 { format!("{who} {n}\n") } else { format!("line {n}\n") }).collect()
    };
    let write = |vault: &std::path::Path, text: String| std::fs::write(vault.join(page_file(TEST_PAGE)), text).unwrap();
    let setup = repository();
    write(&setup.vault_path(), page("line"));
    commit_leftovers(&setup.vault_path());
    let laptop = with_remote(&setup);
    let app = start_clean(setup);
    laptop.push("Laptop lines", |dir| write(dir, page("laptop")));
    write(&app.vault(), page("desktop"));
    git(&app.vault(), &["commit", "--quiet", "--all", "--message=Desktop lines"]);
    wait_indicator(&app, "no changes to commit");
    wait_notice(&app, "1 new commit on main");
    let (before, mine) = (head(&app.vault()), on_disk(&app));
    app.click("remote-sync");
    app.get("conflict");
    Stopped { app, laptop, before, mine }
}

#[test]
fn each_place_is_decided_by_itself() {
    let s = two_places();
    let app = &s.app;
    app.get_text("Conflict 1 of 2");
    app.get_text("Conflict 2 of 2");
    assert_eq!(texts(app, "conflict-diff-hidden"), ["⋯ 9 unchanged lines"]);
    assert_eq!(
        texts(app, "conflict-diff-same"),
        ["line 1", "line 3\nline 4\nline 5", "line 15\nline 16\nline 17", "line 19\nline 20"]
    );
    assert_eq!(app.get("conflict-place-accept").text(), "Take _Theirs");
    assert_eq!(app.get("conflict-place-reject").text(), "Take _Mine");
    app.screenshot("git-conflicts-two.png");
    app.click("conflict-place-accept");
    app.get_text("Conflict 1 of 2 · Theirs taken");
    assert_eq!(app.get("conflict-diff-progress").text(), "1 of 2 decided");
    assert!(!app.get("conflict-diff-use").enabled());
    app.wheel("conflict-title", 30);
    app.click("conflict-place-reject");
    app.get_text("Conflict 2 of 2 · Mine taken");
    app.click("conflict-diff-use");
    s.merged_and_pushed();
    let wanted = s.mine.replace("desktop 2\n", "laptop 2\n");
    assert_eq!(on_disk(app), wanted);
}

#[test]
fn a_text_conflict_is_shown_as_a_diff_and_abort_puts_the_page_back() {
    let s = stopped();
    let app = &s.app;
    let theirs = s.laptop.remote_head();
    assert_eq!(app.get("conflict-title").text(), "Index");
    assert_eq!(app.get("conflict-kind").text(), "Text conflict");
    assert_eq!(head(&app.vault()), s.before, "nothing was committed");
    assert_eq!(s.laptop.remote_head(), theirs, "nothing was pushed");
    assert_eq!(app.get("conflict-diff-progress").text(), "0 of 1 decided");
    let diff = app.get("conflict-place-diff-text");
    assert!(diff.text().contains("desktop") && diff.text().contains("laptop"), "{}", diff.text());
    assert!(
        app.tree().iter().all(|n| !n.name().starts_with("conflict") || !n.text().contains("<<<<<<<")),
        "git's markers are shown"
    );
    assert!(!app.get("conflict-diff-use").enabled());
    // As high as its text, not as in the narrow dialog it was measured for.
    app.wait("the height of the text", || (app.find("conflict-place-diff-text")?.bounds()[3] < 137.0).then_some(()));
    app.expect_on_screen("conflict-diff-use");
    app.screenshot("git-conflicts.png");

    app.as_phone();
    for name in ["conflicts-abort", "conflict-ours", "conflict-theirs"] {
        app.expect_on_screen(name);
    }
    app.screenshot("git-conflicts-phone.png");
    app.wheel("conflict-title", 30);
    for name in ["conflict-place-accept", "conflict-place-reject", "conflict-place-both", "conflict-diff-use"] {
        app.expect_on_screen(name);
    }
    app.click("conflicts-abort");
    expect_text_on_phone(app, "Abort Sync");
    expect_text_on_phone(app, "Cancel");
    app.screenshot("git-conflicts-abort-phone.png");
    app.click_text("Cancel");
    app.gone("conflicts-abort-dialog");
    app.get("conflicts-dialog");
    app.as_desktop();

    app.click("conflicts-abort");
    app.get("conflicts-abort-dialog");
    app.click_text("Abort Sync");
    app.gone("conflicts-dialog");
    wait_notice(app, "Sync aborted: the vault is as it was before.");
    assert_eq!(on_disk(app), s.mine);
    assert_eq!(head(&app.vault()), s.before);
    assert!(is_clean(&app.vault()));
}

#[test]
fn deciding_every_place_finishes_the_sync() {
    let s = stopped();
    let app = &s.app;
    app.click("conflict-place-accept");
    app.wait("the state", || app.find("conflict-place-state")?.text().contains("Theirs taken").then_some(()));
    assert_eq!(app.get("conflict-diff-progress").text(), "1 of 1 decided");
    assert!(app.get("conflict-diff-use").enabled());
    // The list is read again meanwhile; what was decided stays.
    std::thread::sleep(std::time::Duration::from_secs(4));
    assert_eq!(app.get("conflict-diff-progress").text(), "1 of 1 decided");
    app.click("conflict-place-undo");
    app.wait("the button", || (!app.get("conflict-diff-use").enabled()).then_some(()));
    app.click("conflict-place-both");
    app.click("conflict-diff-use");
    s.merged_and_pushed();
    let page = on_disk(app);
    let (mine, theirs) = (page.find("desktop ending 137").unwrap(), page.find("laptop ending 137").unwrap());
    assert!(mine < theirs && !page.contains("<<<<<<<") && !page.contains(">>>>>>>"), "{page}");
    let message = head_message(&app.vault());
    assert!(message.contains(&format!("Cerbo-Resolved: {TEST_PAGE} text edited by user")), "{message}");
}

#[test]
fn one_side_can_be_taken_as_it_is() {
    let s = stopped();
    let theirs = std::fs::read_to_string(s.laptop.dir.join(page_file(TEST_PAGE))).unwrap();
    s.app.click("conflict-theirs");
    s.merged_and_pushed();
    assert_eq!(on_disk(&s.app), theirs);
    let message = head_message(&s.app.vault());
    assert!(message.contains(&format!("Cerbo-Resolved: {TEST_PAGE} text theirs by user")), "{message}");
}

#[test]
fn a_page_deleted_there_and_edited_here_can_be_kept() {
    let setup = repository();
    let laptop = with_remote(&setup);
    let app = start_clean(setup);
    laptop.push("Trash Index", |dir| {
        let trash = dir.join("trash");
        std::fs::create_dir_all(&trash).unwrap();
        std::fs::rename(dir.join("vault").join(TEST_PAGE), trash.join(TEST_PAGE)).unwrap();
    });
    edit_page(&app, "still needed 137");
    git(&app.vault(), &["commit", "--quiet", "--all", "--message=Still needed"]);
    wait_indicator(&app, "no changes to commit");
    wait_notice(&app, "1 new commit on main");
    app.click("remote-sync");
    app.get("conflict");
    assert_eq!(app.get("conflict-kind").text(), "Deleted on the remote, edited here");
    assert_eq!(app.get("conflict-ours").text(), "Keep the Edited Page");
    assert_eq!(app.get("conflict-theirs").text(), "Trash It");
    assert!(app.find("conflict-diff").is_none());
    app.screenshot("git-conflict-deleted.png");
    app.click("conflict-ours");
    app.gone("conflicts-dialog");
    wait_notice(&app, "Synced: 1 new commit merged and pushed.");
    assert!(on_disk(&app).contains("still needed 137"));
}

#[test]
fn a_stopped_sync_is_found_again_after_a_restart() {
    let setup = repository();
    let laptop = with_remote(&setup);
    laptop.push("Laptop ending", |dir| append(&dir.join(page_file(TEST_PAGE)), "laptop ending 137"));
    append(&setup.vault_path().join(page_file(TEST_PAGE)), "desktop ending 137");
    git(&setup.vault_path(), &["commit", "--quiet", "--all", "--message=Desktop ending"]);
    // As the CLI does it, before the app is started.
    let said = cli(setup.root(), &["git", "sync"]);
    assert!(said.to_lowercase().contains("conflict"), "{said}");
    let app = setup.start();
    wait_notice(&app, "Sync stopped on 1 conflict");
    app.screenshot("git-notice-conflicts.png");
    app.click("sync-resolve");
    app.get("conflict");
    app.key("Escape");
    app.gone("conflicts-dialog");
    // Closing gives nothing up.
    app.click("sync-resolve");
    app.click("conflict-ours");
    app.gone("conflicts-dialog");
    wait_notice(&app, "Synced: 1 new commit merged and pushed.");
}

#[test]
fn a_sync_that_broke_off_half_way_can_only_be_given_up() {
    let setup = repository();
    let laptop = with_remote(&setup);
    laptop.push("Laptop ending", |dir| append(&dir.join(page_file(TEST_PAGE)), "laptop ending 137"));
    let vault = setup.vault_path();
    append(&vault.join(page_file(TEST_PAGE)), "desktop ending 137");
    git(&vault, &["commit", "--quiet", "--all", "--message=Desktop ending"]);
    let (before, page) = (head(&vault), std::fs::read_to_string(vault.join(page_file(TEST_PAGE))).unwrap());
    let said = cli(setup.root(), &["git", "sync"]);
    assert!(said.to_lowercase().contains("conflict"), "{said}");
    // What a full disk leaves.
    let state = vault.join(".git/cerbo-sync.toml");
    let text = std::fs::read_to_string(&state).unwrap();
    let broken = text.replacen("remote_commits = ", "updating = true\nremote_commits = ", 1);
    assert_ne!(broken, text);
    std::fs::write(&state, broken).unwrap();

    let app = setup.start();
    wait_notice(&app, "Sync stopped on 1 conflict");
    app.click("sync-resolve");
    app.get_text("Sync Stopped Half-Way");
    for name in ["conflict", "conflicts-finish", "conflicts-merge-agent"] {
        assert!(app.find(name).is_none(), "{name}");
    }
    app.screenshot("git-conflicts-broken-off.png");
    app.click("conflicts-abort");
    app.get("conflicts-abort-dialog");
    app.click_text("Abort Sync");
    app.gone("conflicts-dialog");
    wait_notice(&app, "Sync aborted: the vault is as it was before.");
    assert_eq!((head(&vault), on_disk(&app)), (before, page));
    assert!(!state.exists());
}

#[test]
fn what_the_command_line_does_shows_at_once() {
    let setup = repository();
    let laptop = with_remote(&setup);
    let app = start_clean(setup);
    laptop.push("Laptop ending", |dir| append(&dir.join(page_file(TEST_PAGE)), "laptop ending 137"));
    edit_page(&app, "desktop ending 137");
    git(&app.vault(), &["commit", "--quiet", "--all", "--message=Desktop ending"]);
    wait_indicator(&app, "no changes to commit");
    wait_notice(&app, "1 new commit on main");
    let said = cli(app.root(), &["git", "sync"]);
    assert!(said.to_lowercase().contains("conflict"), "{said}");
    wait_notice(&app, "Sync stopped on 1 conflict");
    app.click("sync-resolve");
    app.get("conflict");
    let said = cli(app.root(), &["git", "resolve", TEST_PAGE, "theirs"]);
    // It goes on by itself, and the list and the notice hear of it.
    eventually("the end of the sync", || app.find_text("No Conflicts"));
    assert_eq!(laptop.remote_head(), head(&app.vault()), "{said}");
    app.gone("conflict");
    app.key("Escape");
    app.gone("conflicts-dialog");
    app.gone(&format!("notices-remote-{VAULT_ID}"));
    assert!(on_disk(&app).contains("laptop ending 137"));
}

#[test]
fn the_agent_can_be_asked_to_merge() {
    let setup = repository();
    let laptop = with_remote(&setup);
    // The agent may resolve without asking.
    let resolve = json!({ "do": "mcp_call", "tool": "git_resolve",
        "arguments": { "object": TEST_PAGE, "resolution": "ours" } });
    with_agent(&setup, &json!([[resolve, { "do": "text", "text": "Kept the local ending." }]]));
    let ctx = fixtures_ctx(&setup);
    cerbo_core::agent::set_permission(&ctx, VAULT_ID, cerbo_core::agent::AgentPermission::Auto).unwrap();
    let s = both_edited(setup, laptop);
    let app = &s.app;
    eventually("the agent", || app.find("conflicts-merge-agent"));
    // Escape takes one layer at a time and gives nothing up.
    app.click("conflicts-merge-agent");
    app.get("conflicts-agent-dialog");
    app.key("Escape");
    app.gone("conflicts-agent-dialog");
    app.get("conflict");
    app.click("conflicts-abort");
    app.get("conflicts-abort-dialog");
    app.key("Escape");
    app.gone("conflicts-abort-dialog");
    app.get("conflict");
    app.key("Escape");
    app.gone("conflicts-dialog");
    wait_notice(app, "Sync stopped on 1 conflict");
    app.click("sync-resolve");
    eventually("the agent", || app.find("conflicts-merge-agent"));
    app.click("conflicts-merge-agent");
    app.get("conflicts-agent-dialog");
    app.as_phone();
    app.expect_on_screen("conflicts-agent-comment-text");
    app.expect_on_screen("conflicts-agent-send");
    app.screenshot("git-conflicts-agent-phone.png");
    app.as_desktop();
    app.click("conflicts-agent-comment-text");
    app.type_text("keep my ending 137");
    app.key("ctrl+Return");
    app.gone("conflicts-agent-dialog");
    app.get("conflicts-asked");
    // What the agent resolved leaves the list; the person ends the sync.
    eventually("the end of the list", || app.find("conflicts-finish"));
    wait_notice(app, "Sync is not finished");
    app.screenshot("git-conflicts-resolved.png");
    app.click("conflicts-finish");
    s.merged_and_pushed();
    assert_eq!(on_disk(app), s.mine);
}

fn fixtures_ctx(setup: &Setup) -> cerbo_core::CerboContext {
    cerbo_core::CerboContext {
        config_dir: setup.root().join("config/cerbo"),
        cache_dir: setup.root().join("cache/cerbo"),
    }
}
