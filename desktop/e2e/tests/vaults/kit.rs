//! What the tests of the vaults area share.

#[path = "../../../../core/tests/support/mock_git_http.rs"]
mod mock_git_http;

use cerbo_gtk_e2e::*;
use mock_git_http::MockGitHttp;
use serde_json::json;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub const OTHER_ID: &str = "00000000-0000-4000-8000-000000000138";
pub const THIRD_ID: &str = "00000000-0000-4000-8000-000000000139";

/// Wait until this vault is open and its lists are there.
pub fn wait_open(app: &App, vault: &str) {
    app.wait_state("vault", &json!(vault));
    app.wait_state("listsLoaded", &json!(true));
}

pub fn start(setup: Setup) -> App {
    let app = setup.start();
    wait_open(&app, VAULT_ID);
    app
}

/// Run the command `id` from the search dialog, where these words find it.
pub fn command(app: &App, id: &str, words: &str) {
    app.key("ctrl+shift+p");
    wait_dialog(app, "search-dialog");
    app.type_text(words);
    let row = format!("search-row-{id}");
    app.wait(&format!("the command {id} alone"), || {
        (app.find(&row).is_some() && app.find("search-row-search.pages").is_none()).then_some(())
    });
    app.click(&row);
    app.wait("the search to close", || (app.probe("dialog", json!(null)) != json!("search-dialog")).then_some(()));
}

/// Whether the dialog of this name is the one in front.
pub fn wait_dialog(app: &App, name: &str) {
    app.wait(&format!("the dialog {name}"), || (app.probe("dialog", json!(null)) == json!(name)).then_some(()));
    app.settle();
}

pub fn wait_no_dialog(app: &App) {
    app.wait("every dialog to close", || app.probe("dialog", json!(null)).is_null().then_some(()));
    // A closed one still fades or slides away, over what is under it.
    app.wait("every dialog to go", || {
        (!app.tree().iter().any(|n| n.name().ends_with("-dialog") && n.visible())).then_some(())
    });
    app.settle();
}

pub fn wait_enabled(app: &App, name: &str, enabled: bool) {
    app.wait(&format!("{name} enabled: {enabled}"), || {
        app.find(name).is_some_and(|n| n.enabled() == enabled).then_some(())
    });
}

/// Put a text into a field, instead of what is there.
pub fn fill(app: &App, field: &str, text: &str) {
    app.click(field);
    app.key("ctrl+a");
    app.key("BackSpace");
    app.type_text(text);
    app.settle();
}

/// The texts of every shown widget of this name.
pub fn texts(app: &App, name: &str) -> Vec<String> {
    app.tree().iter().filter(|n| n.name() == name && n.visible()).map(|n| n.text().to_owned()).collect()
}

/// Wait until some shown widget has these words in it.
pub fn wait_words(app: &App, words: &str) -> Node {
    app.wait(&format!("“{words}”"), || {
        app.tree().into_iter().rev().find(|n| n.visible() && n.text().contains(words))
    })
}

pub fn has_words(app: &App, words: &str) -> bool {
    app.tree().iter().any(|n| n.visible() && n.text().contains(words))
}

pub fn registry(app: &App) -> String {
    fs::read_to_string(app.root().join("config/cerbo/vaults.toml")).unwrap_or_default()
}

/// What git says about a folder.
pub fn git_says(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim_end().into()
}

/// A name for the commits.
pub fn with_identity(setup: &Setup) {
    setup.config("git.toml", "[user]\nname = \"E2E User\"\nemail = \"e2e@example.com\"\n");
}

pub fn dark(setup: &Setup) {
    setup.config("ui.toml", "theme = \"dark\"\n[windowBounds]\nwidth = 1200.0\nheight = 760.0\n");
}

/// A copy of the fixture vault with another id, at `path`.
pub fn vault_at(path: &Path, id: &str) {
    copy_dir(&repo().join("test-vault.cerbo"), path);
    let file = path.join("cerbo.toml");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(VAULT_ID));
    fs::write(file, text.replace(VAULT_ID, id)).unwrap();
}

/// A vault with everything in `.cerbo/`, as before the flat layout.
pub fn old_vault(path: &Path, id: &str) {
    fs::create_dir_all(path.join(".cerbo")).unwrap();
    copy_dir(&repo().join("test-vault.cerbo/vault"), &path.join(".cerbo/objects"));
    fs::write(path.join(".cerbo/vault.toml"), format!("id = \"{id}\"\n")).unwrap();
    fs::write(path.join(".gitignore"), ".cerbo/index.sqlite\n").unwrap();
}

/// Commit this folder and answer a bare clone of it, `srv/<name>`.
pub fn served(root: &Path, work: &Path, name: &str) -> PathBuf {
    let bare = root.join("srv").join(name);
    fs::create_dir_all(root.join("srv")).unwrap();
    commit_all(work);
    git(root, &["clone", "--quiet", "--bare", work.to_str().unwrap(), bare.to_str().unwrap()]);
    bare
}

/// A bare repository with a vault of this id in it.
pub fn remote_vault(root: &Path, name: &str, id: &str) -> PathBuf {
    let work = root.join("work").join(name);
    vault_at(&work, id);
    served(root, &work, name)
}

/// Serves `srv/` to ann, whose token is `tok-137`.
pub fn private_server(root: &Path) -> MockGitHttp {
    fs::create_dir_all(root.join("srv")).unwrap();
    let server = MockGitHttp::start(&root.join("srv"));
    server.with(|s| s.require_auth = Some(mock_git_http::basic("ann", "tok-137")));
    server
}

/// The sign-in question in front, alone: the one before has gone.
pub fn wait_sign_in(app: &App) {
    wait_dialog(app, "git-sign-in-dialog");
    app.wait("one sign-in question", || (texts(app, "git-sign-in-username").len() == 1).then_some(()));
    app.settle();
}

/// A file manager that only notes in `shown` what it was asked for.
pub fn with_file_manager(setup: Setup) -> Setup {
    let (bin, log) = (setup.root().join("bin"), setup.root().join("shown"));
    fs::create_dir(&bin).unwrap();
    let script = bin.join("xdg-open");
    fs::write(&script, format!("#!/bin/sh\necho \"$1\" >> '{}'\n", log.display())).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    setup.env("PATH", format!("{}:{path}", bin.display()))
}

/// Wait until the file manager was asked `times` times, always for `folder`.
pub fn wait_shown(app: &App, times: usize, folder: &Path) {
    let log = app.root().join("shown");
    let text = app.wait(&format!("folder {times} to be shown"), || {
        fs::read_to_string(&log).ok().filter(|t| t.lines().count() == times)
    });
    assert!(text.lines().all(|line| Path::new(line) == folder), "{text}");
}

/// A picture for a person to look at, once nothing moves any more.
pub fn shot(app: &App, file: &str) {
    std::thread::sleep(Duration::from_millis(500));
    app.screenshot(file);
}

/// Look at a dialog in a phone-sized window: it and what is named are on the
/// screen. The window is wide again afterwards.
pub fn on_phone(app: &App, file: &str, names: &[&str]) {
    app.as_phone();
    for name in names {
        app.expect_on_screen(name);
    }
    crate::kit::shot(app, file);
    app.as_desktop();
}

/// The last row of a dialog is all there in a phone-sized window, with room
/// below it.
pub fn expect_last_row(app: &App, name: &str) {
    app.wait(&format!("{name} to be whole"), || {
        let [_, y, _, h] = app.find(name)?.bounds();
        (h > 0.0 && y + h + 6.0 <= f64::from(PHONE.1)).then_some(())
    });
}

/// Press hotkeys that work elsewhere: the dialog `name`, which must be answered
/// first, stays in front.
pub fn expect_no_hotkeys(app: &App, name: &str) {
    let objects = app.state("objects");
    for key in ["ctrl+n", "ctrl+t", "ctrl+o", "ctrl+shift+p", "ctrl+shift+e", "F1"] {
        app.key(key);
        app.settle();
        assert_eq!(app.probe("dialog", json!(null)), json!(name), "after {key}");
    }
    assert_eq!(app.state("objects"), objects);
}

/// Click a switch and wait until it has turned: GTK moves its knob first and
/// only then changes its value, so a button pressed at once sends the old one.
pub fn turn(app: &App, name: &str, on: bool) {
    app.click(name);
    let inside = format!("/{name}/");
    app.wait(&format!("{name} to be {}", if on { "on" } else { "off" }), || {
        let knob = |n: &Node| n.0["type"] == "GtkSwitch" && n.0["path"].as_str().is_some_and(|p| p.contains(&inside));
        app.tree().iter().find(|n| knob(n)).filter(|n| n.0["active"] == on).map(|_| ())
    });
}
