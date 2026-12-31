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
    assert!(app.tree().iter().all(|n| !n.name().starts_with("conflict") || !n.text().contains("<<<<<<<")), "git's markers are shown");
    assert!(!app.get("conflict-diff-use").enabled());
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
    app.wait("the state", || app.find("conflict-place-state")?.text().contains("Accepted").then_some(()));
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
    let cli = std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().join("cerbo");
    let root = setup.root();
    let out = std::process::Command::new(cli)
        .args(["git", "sync", "--vault", VAULT_ID])
        .env("HOME", root.join("home"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_CACHE_HOME", root.join("cache"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_RUNTIME_DIR", root.join("run"))
        .env("CERBO_SSH_DIR", root.join("ssh"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("CERBO_TEST_MOCK_EMBEDDER", "1")
        .output()
        .unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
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
