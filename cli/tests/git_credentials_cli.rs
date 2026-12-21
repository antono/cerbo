//! `cerbo git logout` and credential hygiene in `cerbo git status` (change
//! `add-vault-git`, tasks 6.2–6.3; spec `vault-git-credentials`). The OS
//! credential store is replaced by a JSON file through
//! `CERBO_TEST_CREDENTIAL_FILE` (honoured only by test builds). No network.
#![allow(clippy::disallowed_methods)]

use cerbo_core::git::git2::Repository;
use cerbo_core::layout;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

const ID: &str = "00000000-0000-4000-8000-000000000137";
const PAGE: &str = "7f3a9c1e-0000-4000-8000-000000000137";

struct Env {
    xdg: TempDir,
    home: TempDir,
    tmp: TempDir,
}

impl Env {
    fn new() -> Self {
        let home = TempDir::new().unwrap();
        std::fs::write(home.path().join(".gitconfig"), "[user]\n\tname = Test User\n\temail = test@example.com\n").unwrap();
        Self { xdg: TempDir::new().unwrap(), home, tmp: TempDir::new().unwrap() }
    }

    fn store(&self) -> std::path::PathBuf {
        self.tmp.path().join("credentials.json")
    }

    fn run_in(&self, dir: &Path, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cerbo"))
            .env("HOME", self.home.path())
            .env("XDG_CONFIG_HOME", self.xdg.path().join("config"))
            .env("XDG_CACHE_HOME", self.xdg.path().join("cache"))
            .env("XDG_RUNTIME_DIR", self.xdg.path().join("run"))
            .env("CERBO_TEST_CREDENTIAL_FILE", self.store())
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap()
    }
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn make_vault(root: &Path) {
    let object = layout::object_dir(root, PAGE);
    std::fs::create_dir_all(&object).unwrap();
    std::fs::create_dir_all(layout::trash_dir(root)).unwrap();
    std::fs::write(layout::config_file(root), format!("id = \"{ID}\"\n")).unwrap();
    std::fs::write(object.join(layout::PAGE_FILE), "# Berlin trip\n").unwrap();
    std::fs::write(object.join(layout::META_FILE), "<urn:x> <urn:y> \"Berlin trip\" .\n").unwrap();
}

#[test]
fn logout_removes_the_stored_entry_for_the_host() {
    let env = Env::new();
    std::fs::write(
        env.store(),
        r#"{"https://forge.example":{"username":"ann","token":"tok137"},"https://other.example":{"username":"bob","token":"t2"}}"#,
    )
    .unwrap();

    let out = env.run_in(env.tmp.path(), &["git", "logout", "forge.example", "--json"]);
    assert!(out.status.success(), "{out:?}");
    let value: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(value, serde_json::json!({ "host": "https://forge.example", "removed": true }));
    let stored: serde_json::Value = serde_json::from_slice(&std::fs::read(env.store()).unwrap()).unwrap();
    assert!(stored.get("https://forge.example").is_none(), "{stored}");
    assert!(stored.get("https://other.example").is_some(), "{stored}");

    // Nothing left to forget: says so, still succeeds.
    let out = env.run_in(env.tmp.path(), &["git", "logout", "forge.example"]);
    assert!(out.status.success(), "{out:?}");
    assert!(stdout(&out).contains("No credentials are stored for https://forge.example"), "{}", stdout(&out));
    assert!(!stdout(&out).contains("tok137"));

    // A URL names its host too.
    let out = env.run_in(env.tmp.path(), &["git", "logout", "https://other.example/u/notes.git"]);
    assert!(stdout(&out).contains("Forgot the stored credentials for https://other.example"), "{}", stdout(&out));
}

#[test]
fn logout_refuses_what_is_not_a_host_without_echoing_it() {
    let env = Env::new();
    let out = env.run_in(env.tmp.path(), &["git", "logout", "ann:tok137@forge.example/u", "--json"]);
    assert!(!out.status.success());
    let text = format!("{}{}", stdout(&out), String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("not a host name"), "{text}");
    assert!(!text.contains("tok137"), "{text}");
}

#[test]
fn status_shows_the_remote_without_user_info() {
    let env = Env::new();
    let root = env.tmp.path().join("notes.cerbo");
    make_vault(&root);
    let out = env.run_in(&root, &["git", "init", "--remote", "https://forge.example/u/notes.git"]);
    assert!(out.status.success(), "{out:?}");
    // Put a token into the URL by hand, as plain git would allow.
    let repo = Repository::open(&root).unwrap();
    repo.remote_set_url("origin", "https://ann:tok137@forge.example/u/notes.git").unwrap();

    let out = env.run_in(&root, &["git", "status", "--json"]);
    assert!(out.status.success(), "{out:?}");
    let value: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(value["remote"], "https://forge.example/u/notes.git");
    let out = env.run_in(&root, &["git", "status"]);
    let text = stdout(&out);
    assert!(text.contains("Remote: https://forge.example/u/notes.git"), "{text}");
    assert!(!text.contains("tok137"), "{text}");
}

#[test]
fn status_of_a_vault_without_remote_has_null_remote() {
    let env = Env::new();
    let root = env.tmp.path().join("notes.cerbo");
    make_vault(&root);
    assert!(env.run_in(&root, &["git", "init"]).status.success());
    let out = env.run_in(&root, &["git", "status", "--json"]);
    let value: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert!(value["remote"].is_null(), "{value}");
}
