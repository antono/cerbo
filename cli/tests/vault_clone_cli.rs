//! `cerbo vault clone` (change `add-vault-git`, tasks 7.1–7.2; spec
//! `vault-git`, "Add a vault by cloning" and the refusals around it). Remotes
//! are local bare repositories made with libgit2; no `git` program and no
//! network.
#![allow(clippy::disallowed_methods)]

use cerbo_core::git::git2::{self, IndexAddOption, Repository, Signature};
use cerbo_core::layout;
use std::path::{Path, PathBuf};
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
    /// A user with a git identity in `~/.gitconfig`.
    fn new() -> Self {
        let home = TempDir::new().unwrap();
        std::fs::write(home.path().join(".gitconfig"), "[user]\n\tname = Test User\n\temail = test@example.com\n").unwrap();
        Self { xdg: TempDir::new().unwrap(), home, tmp: TempDir::new().unwrap() }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cerbo"))
            .env("HOME", self.home.path())
            .env("XDG_CONFIG_HOME", self.xdg.path().join("config"))
            .env("XDG_CACHE_HOME", self.xdg.path().join("cache"))
            .env("XDG_RUNTIME_DIR", self.xdg.path().join("run"))
            .env("CERBO_NO_DAEMON", "1")
            .env_remove("CERBO_GIT_USERNAME")
            .env_remove("CERBO_GIT_TOKEN")
            .current_dir(self.tmp.path())
            .args(args)
            .output()
            .unwrap()
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.tmp.path().join(rel)
    }

    fn vaults(&self) -> Vec<serde_json::Value> {
        let out = self.run(&["vault", "list", "--json"]);
        assert!(out.status.success(), "{}", stderr(&out));
        serde_json::from_str::<Vec<serde_json::Value>>(&stdout(&out)).unwrap()
    }
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn author() -> Signature<'static> {
    Signature::now("Test User", "test@example.com").unwrap()
}

/// A bare repository `<tmp>/srv/<name>.git` on `main`, holding `files`
/// (nothing when empty).
fn bare_with(env: &Env, name: &str, files: &[(&str, &str)]) -> String {
    let bare = env.path("srv").join(format!("{name}.git"));
    Repository::init_bare(&bare).unwrap().set_head("refs/heads/main").unwrap();
    if !files.is_empty() {
        let work = env.path(&format!("work-{name}"));
        let repo = Repository::init(&work).unwrap();
        for (rel, content) in files {
            let path = work.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        let mut index = repo.index().unwrap();
        index.add_all(["*"], IndexAddOption::DEFAULT, None).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        repo.commit(Some("refs/heads/main"), &author(), &author(), "files", &tree, &[]).unwrap();
        repo.remote("origin", bare.to_str().unwrap()).unwrap().push(&["refs/heads/main:refs/heads/main"], None).unwrap();
    }
    bare.to_string_lossy().into_owned()
}

fn vault_files() -> Vec<(String, String)> {
    vec![
        (layout::CONFIG_FILE.to_string(), format!("id = \"{ID}\"\n")),
        (format!("{}/{PAGE}/{}", layout::OBJECTS_DIR, layout::PAGE_FILE), "# Berlin trip\n".to_string()),
        (format!("{}/{PAGE}/{}", layout::OBJECTS_DIR, layout::META_FILE), "<urn:x> <urn:y> \"Berlin trip\" .\n".to_string()),
        (layout::GITIGNORE_FILE.to_string(), "/cerbo/\n".to_string()),
    ]
}

fn vault_bare(env: &Env, name: &str) -> String {
    let files = vault_files();
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    bare_with(env, name, &refs)
}

#[test]
fn vault_clone_checks_out_and_registers_the_vault_with_its_id() {
    let env = Env::new();
    let url = vault_bare(&env, "notes");
    let target = env.path("notes.cerbo");

    let out = env.run(&["vault", "clone", &url, target.to_str().unwrap()]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains(&format!("{ID}: notes")), "{}", stdout(&out));
    assert!(layout::object_dir(&target, PAGE).join(layout::PAGE_FILE).is_file());
    let vaults = env.vaults();
    assert_eq!(vaults.len(), 1, "{vaults:?}");
    assert_eq!(vaults[0]["id"], ID);
    assert_eq!(Path::new(vaults[0]["path"].as_str().unwrap()), target.canonicalize().unwrap());

    // Git status works on the clone; the missing `.gitattributes` rules were
    // written, an uncommitted change.
    let out = env.run(&["git", "--vault", ID, "status", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let status: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(status["remote"], url.as_str());
    assert_eq!(status["files"][0]["path"], ".gitattributes", "{status}");
}

#[test]
fn vault_clone_with_a_name_and_json() {
    let env = Env::new();
    let url = vault_bare(&env, "notes");
    let target = env.path("somewhere/notes.cerbo");
    let out = env.run(&["vault", "clone", &url, target.to_str().unwrap(), "--name", "My notes", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let report: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(report["outcome"], "cloned");
    assert_eq!(report["id"], ID);
    assert_eq!(report["name"], "My notes");
    assert_eq!(report["initialised"], false);
    assert_eq!(report["not_downloaded"], serde_json::json!([]));
}

#[test]
fn vault_clone_refuses_a_folder_that_is_not_empty() {
    let env = Env::new();
    let url = vault_bare(&env, "notes");
    let target = env.path("notes.cerbo");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("todo.txt"), "137\n").unwrap();

    let out = env.run(&["vault", "clone", &url, target.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("not empty"), "{}", stderr(&out));
    let entries: Vec<_> = std::fs::read_dir(&target).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(entries, vec![std::ffi::OsString::from("todo.txt")]);
    assert!(env.vaults().is_empty());
}

#[test]
fn vault_clone_refuses_a_second_copy_naming_the_registered_folder() {
    let env = Env::new();
    let url = vault_bare(&env, "notes");
    let first = env.path("notes.cerbo");
    assert!(env.run(&["vault", "clone", &url, first.to_str().unwrap()]).status.success());
    let registry = std::fs::read_to_string(env.xdg.path().join("config/cerbo/vaults.toml")).unwrap();

    let second = env.path("notes2.cerbo");
    let out = env.run(&["vault", "clone", &url, second.to_str().unwrap()]);
    assert!(!out.status.success());
    let err = stderr(&out);
    assert!(err.contains(&first.canonicalize().unwrap().display().to_string()), "{err}");
    assert!(!second.exists(), "the second clone was removed");
    assert_eq!(std::fs::read_to_string(env.xdg.path().join("config/cerbo/vaults.toml")).unwrap(), registry);
}

#[test]
fn vault_clone_refuses_a_repository_that_is_not_a_vault() {
    let env = Env::new();
    let url = bare_with(&env, "code", &[("src/main.rs", "fn main() {}\n"), ("README.md", "# code\n")]);
    let target = env.path("code.cerbo");
    let out = env.run(&["vault", "clone", &url, target.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("holds only vault data"), "{}", stderr(&out));
    assert!(!target.exists());
    assert!(env.vaults().is_empty());
}

#[test]
fn vault_clone_of_an_empty_repository_initialises_a_new_vault() {
    let env = Env::new();
    let url = bare_with(&env, "fresh", &[]);
    let target = env.path("fresh.cerbo");
    let out = env.run(&["vault", "clone", &url, target.to_str().unwrap(), "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let report: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(report["outcome"], "cloned");
    assert_eq!(report["initialised"], true);
    assert!(layout::is_vault(&target));
    assert_eq!(env.vaults().len(), 1);
    // Nothing is committed yet.
    let repo = Repository::open(&target).unwrap();
    assert_eq!(repo.head().err().map(|e| e.code()), Some(git2::ErrorCode::UnbornBranch));
    assert!(repo.references().unwrap().next().is_none());
}

#[test]
fn vault_clone_keeps_an_old_layout_vault_and_points_at_the_migration() {
    let env = Env::new();
    let page = format!(".cerbo/objects/{PAGE}/page.md");
    let vault_toml = format!("id = \"{ID}\"\n");
    let url = bare_with(&env, "old", &[(".cerbo/vault.toml", vault_toml.as_str()), (page.as_str(), "# Berlin trip\n")]);
    let target = env.path("old.cerbo");

    let out = env.run(&["vault", "clone", &url, target.to_str().unwrap()]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("old layout"), "{text}");
    assert!(text.contains(&format!("cerbo migrate --git {}", target.canonicalize().unwrap().display())), "{text}");
    assert!(target.join(".cerbo/vault.toml").is_file(), "the checkout is kept");
    assert!(env.vaults().is_empty(), "not registered");

    // The pointer works: the migration commits on the cloned branch.
    let out = env.run(&["migrate", "--git", target.to_str().unwrap(), "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let repo = Repository::open(&target).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.summary().unwrap(), Some("Migrate vault to flat layout"));
    let remote = repo.refname_to_id("refs/remotes/origin/main").unwrap();
    assert!(repo.graph_descendant_of(head.id(), remote).unwrap());

    let out = env.run(&["vault", "clone", &url, env.path("old-json.cerbo").to_str().unwrap(), "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let report: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(report["outcome"], "old_layout");
}
