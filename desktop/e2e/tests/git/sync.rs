//! News of the remote, and Sync.

use crate::kit::*;
use cerbo_gtk_e2e::*;
use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{ConnectionExt as _, InputFocus};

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
    assert_eq!(app.get("git-status-behind").text(), "↓1");
    app.click("git-status");
    app.click("commit-sync");
    app.gone("commit-dialog");
    wait_notice(&app, "Synced: 1 new commit pulled.");
    assert_eq!(head(&app.vault()), last);
}

#[test]
fn a_long_list_of_commits_is_cut() {
    let setup = repository();
    let laptop = with_remote(&setup);
    for n in 1..=6 {
        git(&laptop.dir, &["commit", "--quiet", "--allow-empty", &format!("--message=Step {n}")]);
    }
    let app = start_clean(setup);
    push_line(&laptop, "seven");
    wait_notice(&app, "7 new commits on main");
    app.get_text("Plan seven");
    app.get_text("Step 3");
    app.get_text("and 2 more");
    assert!(app.find_text("Step 2").is_none());
    app.as_phone();
    for name in ["remote-sync", "remote-later"] {
        app.expect_on_screen(name);
    }
    app.screenshot("git-notice-phone.png");
}

/// What the app tells the desktop's notification service, for which a
/// program that takes everything stands in.
struct Desktop {
    children: Vec<Child>,
    log: PathBuf,
}

impl Drop for Desktop {
    fn drop(&mut self) {
        for child in &mut self.children {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Desktop {
    fn of(app: &App) -> Self {
        let log = app.root().join("notifications.log");
        let out = fs::File::create(&log).unwrap();
        let start = |program: &str, args: &[&str], out: Stdio| {
            Command::new(program)
                .args(args)
                .env("DBUS_SESSION_BUS_ADDRESS", &app.bus)
                .stdin(Stdio::null())
                .stdout(out)
                .stderr(Stdio::null())
                .spawn()
                .unwrap_or_else(|e| panic!("{program}: {e} (dev shell?)"))
        };
        let watched = ["interface='org.gtk.Notifications'", "member='NameOwnerChanged'"];
        let monitor = start("dbus-monitor", &["--address", &app.bus, watched[0], watched[1]], out.into());
        let mut desktop = Self { children: vec![monitor], log };
        eventually("dbus-monitor", || desktop.said().contains("NameLost").then_some(()));
        let service = start("dbus-test-tool", &["black-hole", "--name=org.gtk.Notifications"], Stdio::null());
        desktop.children.push(service);
        eventually("the service", || desktop.said().contains("org.gtk.Notifications").then_some(()));
        desktop
    }

    fn said(&self) -> String {
        fs::read_to_string(&self.log).unwrap()
    }

    /// The calls of this kind so far.
    fn calls(&self, member: &str) -> Vec<String> {
        let said = self.said();
        let calls = said.split("\nmethod call ").skip(1);
        calls.filter(|c| c.contains(&format!("member={member}\n"))).map(str::to_owned).collect()
    }

    fn wait_calls(&self, member: &str, count: usize) -> String {
        eventually(&format!("{count} × {member}"), || (self.calls(member).len() >= count).then_some(()));
        let calls = self.calls(member);
        assert_eq!(calls.len(), count, "{calls:#?}");
        calls.last().unwrap().clone()
    }
}

/// Give the window the keyboard, or take it away.
fn focus(app: &App, on: bool) {
    let (x, _) = x11rb::connect(Some(&app.display)).unwrap();
    let window = if on { app.window().unwrap() } else { x11rb::NONE };
    x.set_input_focus(InputFocus::NONE, window, x11rb::CURRENT_TIME).unwrap().check().unwrap();
    x.flush().unwrap();
    app.settle();
}

#[test]
fn only_a_window_without_the_focus_notifies_the_desktop() {
    let setup = repository();
    let laptop = with_remote(&setup);
    let app = start_clean(setup);
    let desktop = Desktop::of(&app);
    // Who looks at the window has the notice there.
    push_line(&laptop, "day one");
    wait_notice(&app, "1 new commit on main");
    app.settle();
    assert!(desktop.calls("AddNotification").is_empty());

    focus(&app, false);
    let withdrawn = desktop.calls("RemoveNotification").len();
    push_line(&laptop, "day two");
    let shown = desktop.wait_calls("AddNotification", 1);
    assert!(shown.contains(&format!("\"{VAULT_NAME}: 2 new commits on main\"")), "{shown}");
    assert!(shown.contains("• Plan day two\n• Plan day one\nOpen Cerbo to sync."), "{shown}");
    let id = format!("\"remote-{VAULT_ID}\"");
    assert!(shown.contains(&id), "{shown}");

    // The same one, with the news.
    push_line(&laptop, "day three");
    let shown = desktop.wait_calls("AddNotification", 2);
    assert!(shown.contains(&id) && shown.contains("3 new commits on main"), "{shown}");
    assert_eq!(desktop.calls("RemoveNotification").len(), withdrawn);

    // It goes when the person comes back, says Later or syncs.
    focus(&app, true);
    assert!(desktop.wait_calls("RemoveNotification", withdrawn + 1).contains(&id));
    focus(&app, false);
    push_line(&laptop, "day four");
    desktop.wait_calls("AddNotification", 3);
    wait_notice(&app, "4 new commits on main");
    app.click("remote-later");
    desktop.wait_calls("RemoveNotification", withdrawn + 2);
    push_line(&laptop, "day five");
    desktop.wait_calls("AddNotification", 4);
    wait_notice(&app, "5 new commits on main");
    app.click("remote-sync");
    wait_notice(&app, "Synced: 5 new commits pulled.");
    desktop.wait_calls("RemoveNotification", withdrawn + 3);
}

#[test]
fn an_attachment_the_server_cannot_give_comes_with_the_next_sync() {
    const SCAN: &str = "5ca0e137-0000-4000-8000-0000000001a7";
    let setup = repository();
    let laptop = with_remote(&setup);
    // Nobody listens there.
    git(&setup.vault_path(), &["config", "lfs.url", "http://127.0.0.1:1/notes.git/info/lfs"]);
    let app = start_clean(setup);
    let picture = png(40);
    let file = app.root().join("scan.png");
    fs::write(&file, &picture).unwrap();
    let sum = Command::new("sha256sum").arg(&file).output().unwrap().stdout;
    let oid = String::from_utf8(sum).unwrap().split(' ').next().unwrap().to_owned();
    let stored = laptop.bare.join("lfs/objects").join(&oid[..2]).join(&oid[2..4]);
    fs::create_dir_all(&stored).unwrap();
    fs::write(stored.join(&oid), &picture).unwrap();
    laptop.push("Add scan", |dir| {
        // As Cerbo writes it.
        let mut attributes = String::new();
        for place in ["vault", "trash"] {
            attributes += &format!(
                "{place}/** filter=lfs diff=lfs merge=lfs -text\n\
                 {place}/*/page.md !filter !diff !merge !text\n\
                 {place}/*/meta.ttl !filter !diff !text merge=cerbo-ttl\n"
            );
        }
        fs::write(dir.join(".gitattributes"), attributes).unwrap();
        let pointer = format!("version https://git-lfs.github.com/spec/v1\noid sha256:{oid}\nsize {}\n", picture.len());
        attach(dir, SCAN, "scan.png", pointer.as_bytes());
        append(&dir.join(page_file(TEST_PAGE)), &format!("![The scan](cerbo:///{SCAN})"));
    });
    wait_notice(&app, "1 new commit on main");
    open_page(&app);
    app.click("remote-sync");
    wait_notice(&app, "Synced: 1 new commit pulled. 1 attachment is not downloaded yet; the next sync tries again.");
    app.get("attachment-not-downloaded");
    app.get_text("The scan: not downloaded");
    app.screenshot("git-not-downloaded.png");
    wait_indicator(&app, "no changes to commit");
    close_notice(&app);

    git(&app.vault(), &["config", "--unset", "lfs.url"]);
    app.click("git-status");
    app.click("commit-sync");
    app.gone("commit-dialog");
    wait_notice(&app, "Already up to date.");
    assert_eq!(fs::read(app.vault().join("vault").join(SCAN).join("scan.png")).unwrap(), picture);
    app.get("page-image");
    app.gone("attachment-not-downloaded");
    wait_indicator(&app, "no changes to commit");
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
