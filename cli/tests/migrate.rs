//! `cerbo migrate` and the refusal of the old layout by every other command
//! (spec `vault-layout-migration`).
#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

use cerbo_core::layout::{self, old};

const ID: &str = "00000000-0000-4000-8000-000000000137";

struct Env {
    xdg: TempDir,
    /// The vault root, `<tmp>/vault-137.cerbo`.
    root: PathBuf,
    _tmp: TempDir,
}

impl Env {
    fn new() -> Self {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("vault-137.cerbo");
        std::fs::create_dir_all(&root).unwrap();
        Self { xdg: TempDir::new().unwrap(), root, _tmp: tmp }
    }

    fn cmd(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerbo"));
        cmd.env("XDG_CONFIG_HOME", self.xdg.path().join("config"))
            .env("XDG_CACHE_HOME", self.xdg.path().join("cache"))
            .env("XDG_RUNTIME_DIR", self.xdg.path().join("run"))
            .current_dir(&self.root);
        cmd
    }

    fn run(&self, args: &[&str]) -> Output {
        self.cmd().args(args).output().unwrap()
    }

    /// Register the vault by hand, as an older Cerbo did before the layout changed.
    fn register(&self, id: &str) {
        let dir = self.xdg.path().join("config").join("cerbo");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("vaults.toml"),
            format!("[[vaults]]\nid = \"{id}\"\nname = \"Old\"\npath = \"{}\"\nisAuto = false\n", self.root.display()),
        )
        .unwrap();
    }

    /// Make the root an old-layout vault with `pages` real pages: create them
    /// in the flat layout, then move everything under `.cerbo/` the way an
    /// older Cerbo kept it.
    fn old_vault(&self, pages: usize) {
        let root = &self.root;
        std::fs::create_dir_all(layout::objects_dir(root)).unwrap();
        std::fs::write(layout::config_file(root), format!("id = \"{ID}\"\n")).unwrap();
        let ctx = cerbo_core::CerboContext { config_dir: root.clone(), cache_dir: self.xdg.path().join("scratch") };
        for n in 0..pages {
            cerbo_core::page::page_create(&ctx, format!("Page {n}")).unwrap();
        }
        // Writes above may have produced guide files; an old vault has none.
        for file in layout::guide_files(root) {
            let _ = std::fs::remove_file(file);
        }
        std::fs::create_dir_all(old::cerbo_dir(root)).unwrap();
        std::fs::rename(layout::objects_dir(root), old::objects_dir(root)).unwrap();
        std::fs::rename(layout::config_file(root), old::vault_file(root)).unwrap();
        let _ = std::fs::remove_dir_all(layout::trash_dir(root));
        std::fs::create_dir_all(old::trash_dir(root)).unwrap();
        std::fs::write(
            old::ontology_map_file(root),
            "[prefixes.ex]\nnamespace = \"https://example.org/vocab#\"\n",
        )
        .unwrap();
        std::fs::write(root.join(".gitignore"), "/cerbo/\n/.cerbo/trash/\n").unwrap();
        assert_eq!(layout::detect(root), layout::Layout::Old);
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Every file under `dir`, relative, with its bytes.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(path.strip_prefix(dir).unwrap().to_path_buf(), std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

#[test]
fn migrate_moves_137_pages_and_keeps_id_and_bytes() {
    let env = Env::new();
    env.old_vault(137);
    let before = files(&old::objects_dir(&env.root));

    let out = env.run(&["migrate", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["migrated"], true);
    assert_eq!(report["id"], ID);
    assert_eq!(report["objects"], 137);

    assert!(!old::cerbo_dir(&env.root).exists(), ".cerbo/ is gone");
    assert_eq!(cerbo_core::vault_identity::read(&env.root).unwrap().as_deref(), Some(ID));
    assert_eq!(files(&layout::objects_dir(&env.root)), before, "object files unchanged");
    assert!(layout::trash_dir(&env.root).is_dir());
    let cerbo_toml = std::fs::read_to_string(layout::config_file(&env.root)).unwrap();
    assert!(cerbo_toml.contains("[prefixes.ex]"), "{cerbo_toml}");
    assert_eq!(std::fs::read_to_string(env.root.join(".gitignore")).unwrap(), "/cerbo/\n");
    assert!(env.root.join("README.md").is_file() && env.root.join("AGENTS.md").is_file());

    // The vault opens again.
    let list = env.run(&["page", "list", "--json"]);
    assert!(list.status.success(), "{}", stderr(&list));
    let pages: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(pages.as_array().map(Vec::len), Some(137), "{pages}");
}

/// Spec `vault-tree-view`, scenario "Migrate an old vault with a layout".
#[test]
fn migrate_moves_the_sidebar_layout_into_the_default_view() {
    let env = Env::new();
    env.old_vault(1);
    std::fs::write(old::tree_file(&env.root), "pinned = [\"inbox\"]\n").unwrap();

    let out = env.run(&["migrate"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!old::tree_file(&env.root).exists() && !old::flat_tree_file(&env.root).exists(), "no tree.toml left");
    let view = layout::object_dir(&env.root, &cerbo_core::tree::default_view_uuid_for(ID)).join(layout::VIEW_FILE);
    let text = std::fs::read_to_string(&view).unwrap();
    assert!(text.contains("all_pages = true") && text.contains("pinned = [\"inbox\"]"), "{text}");

    let list = env.run(&["folder", "list"]);
    assert!(list.status.success(), "{}", stderr(&list));
    assert!(stdout(&list).lines().any(|l| l == "inbox/"), "{}", stdout(&list));
}

#[test]
fn migrate_from_a_subfolder_and_by_path() {
    let env = Env::new();
    env.old_vault(1);
    let sub = env.root.join("notes");
    std::fs::create_dir_all(&sub).unwrap();
    let out = env.cmd().arg("migrate").current_dir(&sub).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("Migrated"), "{}", stdout(&out));
    assert_eq!(layout::detect(&env.root), layout::Layout::Flat);

    let other = Env::new();
    other.old_vault(1);
    let elsewhere = TempDir::new().unwrap();
    let out = other
        .cmd()
        .args(["migrate", other.root.to_str().unwrap()])
        .current_dir(elsewhere.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(layout::detect(&other.root), layout::Layout::Flat);
}

#[test]
fn registered_vault_stays_registered_with_the_same_id() {
    let env = Env::new();
    env.old_vault(2);
    env.register(ID);
    assert!(env.run(&["migrate"]).status.success());
    let list = env.run(&["vault", "list", "--json"]);
    assert!(list.status.success(), "{}", stderr(&list));
    let vaults: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    let vaults = vaults.as_array().unwrap();
    assert_eq!(vaults.len(), 1, "{vaults:?}");
    assert_eq!(vaults[0]["id"], ID);
    assert_eq!(Path::new(vaults[0]["path"].as_str().unwrap()), env.root);
}

#[test]
fn vault_without_an_id_keeps_its_registry_id() {
    let env = Env::new();
    env.old_vault(1);
    std::fs::remove_file(old::vault_file(&env.root)).unwrap();
    let registry_id = "00000000-0000-4000-8000-000000000138";
    env.register(registry_id);
    let out = env.run(&["migrate", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(cerbo_core::vault_identity::read(&env.root).unwrap().as_deref(), Some(registry_id));
}

#[test]
fn already_flat_has_nothing_to_migrate() {
    let env = Env::new();
    std::fs::create_dir_all(layout::objects_dir(&env.root)).unwrap();
    std::fs::write(layout::config_file(&env.root), format!("id = \"{ID}\"\n")).unwrap();
    let before = files(&env.root);
    let out = env.run(&["migrate"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("Nothing to migrate"), "{}", stdout(&out));
    assert_eq!(files(&env.root), before);
    let registry = env.xdg.path().join("config/cerbo/vaults.auto.toml");
    assert!(!registry.exists() || !std::fs::read_to_string(registry).unwrap().contains("vault-137"));
}

#[test]
fn user_vault_folder_blocks_the_migration() {
    let env = Env::new();
    env.old_vault(1);
    std::fs::create_dir_all(env.root.join("vault")).unwrap();
    std::fs::write(env.root.join("vault/diary.txt"), "mine").unwrap();
    let before = files(&env.root);
    let out = env.run(&["migrate"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("vault/"), "{}", stderr(&out));
    assert_eq!(files(&env.root), before, "no file moved");
}

#[test]
fn not_a_vault_is_an_error() {
    let env = Env::new();
    let out = env.run(&["migrate", "--json"]);
    assert!(!out.status.success());
    assert!(stdout(&out).contains("Not a Cerbo vault"), "{}", stdout(&out));
}

/// Apart from `cerbo migrate`, every command that works on a vault refuses the
/// old layout with a pointer to `cerbo migrate`, and changes nothing.
#[test]
fn other_commands_refuse_the_old_layout() {
    let env = Env::new();
    env.old_vault(1);
    let before = files(&env.root);
    let root = env.root.to_str().unwrap().to_string();
    let commands: Vec<Vec<&str>> = vec![
        vec!["page", "list"],
        vec!["page", "create", "New"],
        vec!["init"],
        vec!["folder", "list"],
        vec!["view", "list"],
        vec!["index"],
        vec!["sparql", "SELECT * WHERE { ?s ?p ?o }"],
        vec!["symlink"],
        vec!["symlink", "--vault", &root],
        vec!["vault", "add", "Old", &root],
        vec!["import-ontology", "https://example.org/x.ttl"],
        vec!["search", "berlin"],
    ];
    for args in commands {
        let out = env.run(&args);
        let all = format!("{}{}", stdout(&out), stderr(&out));
        assert!(!out.status.success(), "{args:?} must fail: {all}");
        assert!(all.contains("cerbo migrate"), "{args:?}: {all}");
    }
    assert_eq!(files(&env.root), before, "nothing changed");
    assert!(!layout::config_file(&env.root).exists());
}

/// `cerbo migrate --git` (spec "Safety commit before migration"): a vault
/// with no repository gets one, the old layout committed, then the migration.
#[test]
fn migrate_git_commits_the_old_layout_then_the_migration() {
    use cerbo_core::git::git2::{Delta, DiffFindOptions, Repository};
    let env = Env::new();
    env.old_vault(3);
    // An isolated identity: Cerbo's own settings, no global git config.
    let home = TempDir::new().unwrap();
    let settings = env.xdg.path().join("config").join("cerbo");
    std::fs::create_dir_all(&settings).unwrap();
    std::fs::write(settings.join("git.toml"), "[user]\nname = \"Cerbo User\"\nemail = \"cerbo@example.com\"\n").unwrap();

    let out = env.cmd().env("HOME", home.path()).env("GIT_CONFIG_NOSYSTEM", "1").args(["migrate", "--git", "--json"]).output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["migrated"], true);
    assert_eq!(report["objects"], 3);
    assert_eq!(report["git"]["repositoryCreated"], true);
    assert_eq!(layout::detect(&env.root), layout::Layout::Flat);

    let repo = Repository::open(&env.root).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.id().to_string(), report["git"]["migrationCommit"].as_str().unwrap());
    assert_eq!(head.summary().unwrap().unwrap(), "Migrate vault to flat layout");
    assert_eq!(head.author().name().unwrap(), "Cerbo User");
    let safety = head.parent(0).unwrap();
    assert_eq!(safety.parent_count(), 0, "two commits");
    for commit in [&head, &safety] {
        assert!(commit.message().unwrap().contains("Cerbo-Trigger: migrate"));
    }
    let mut diff = repo.diff_tree_to_tree(Some(&safety.tree().unwrap()), Some(&head.tree().unwrap()), None).unwrap();
    diff.find_similar(Some(DiffFindOptions::new().renames(true))).unwrap();
    let renamed_pages = diff
        .deltas()
        .filter(|d| d.status() == Delta::Renamed && d.new_file().path().unwrap().ends_with("page.md"))
        .count();
    assert_eq!(renamed_pages, 3, "every page.md move is a rename");

    // Run again: nothing to migrate, no new commit.
    let again = env.cmd().env("HOME", home.path()).env("GIT_CONFIG_NOSYSTEM", "1").args(["migrate", "--git"]).output().unwrap();
    assert!(again.status.success(), "{}", stderr(&again));
    assert!(stdout(&again).contains("Nothing to migrate"));
    assert_eq!(Repository::open(&env.root).unwrap().head().unwrap().peel_to_commit().unwrap().id(), head.id());
}

/// `cerbo migrate --git` next to files that are not vault files creates no
/// repository and moves nothing; plain `cerbo migrate` still works.
#[test]
fn migrate_git_refuses_a_shared_folder() {
    let env = Env::new();
    env.old_vault(1);
    std::fs::write(env.root.join("notes.txt"), "mine\n").unwrap();
    let out = env.run(&["migrate", "--git"]);
    assert!(!out.status.success());
    let err = stderr(&out);
    assert!(err.contains("notes.txt") && err.contains("without --git"), "{err}");
    assert!(!env.root.join(".git").exists());
    assert_eq!(layout::detect(&env.root), layout::Layout::Old);
}
