//! `cerbo vault create`, `cerbo vault clone URL` without PATH, `cerbo vault
//! move` and `cerbo vault path` (change `add-vault-storage`, task 2.1; spec
//! `vault-storage`), and the `.cerbo` folder names (change
//! `cerbo-vault-folder-suffix`: `cerbo init NAME`, `cerbo vault rename`,
//! spec `vault-folder-name`). Remotes are local bare repositories made with libgit2;
//! no `git` program and no network. Every run gets its own HOME and XDG
//! folders, so the real vault storage is never touched.
#![allow(clippy::disallowed_methods)]

use cerbo_core::git::git2::{self, IndexAddOption, Repository, Signature};
use cerbo_core::layout;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

const ID: &str = "00000000-0000-4000-8000-000000000137";
const PAGE: &str = "7f3a9c1e-0000-4000-8000-000000000137";

struct Env {
    xdg: TempDir,
    /// The only folder on `PATH`: a `curl` that prints a stand-in ontology,
    /// so the bundled ontologies of a new vault never go to the network.
    bin: TempDir,
    home: TempDir,
    tmp: TempDir,
    /// `XDG_DATA_HOME`, or `None` to leave it unset (storage under HOME).
    data_home: Option<PathBuf>,
}

impl Env {
    fn new() -> Self {
        let mut env = Self::without_data_home();
        env.data_home = Some(env.xdg.path().join("data"));
        env
    }

    /// `XDG_DATA_HOME` unset: the storage is `~/.local/share/cerbo/vaults`.
    fn without_data_home() -> Self {
        let home = TempDir::new().unwrap();
        std::fs::write(home.path().join(".gitconfig"), "[user]\n\tname = Test User\n\temail = test@example.com\n").unwrap();
        let bin = TempDir::new().unwrap();
        let curl = bin.path().join("curl");
        std::fs::write(&curl, "#!/bin/sh\necho '# Stand-in ontology'\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Self { xdg: TempDir::new().unwrap(), bin, home, tmp: TempDir::new().unwrap(), data_home: None }
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_in(self.tmp.path(), args)
    }

    /// [`Env::run`] in the folder `dir`.
    fn run_in(&self, dir: &Path, args: &[&str]) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerbo"));
        cmd.env("HOME", self.home.path())
            .env("XDG_CONFIG_HOME", self.xdg.path().join("config"))
            .env("XDG_CACHE_HOME", self.xdg.path().join("cache"))
            .env("XDG_RUNTIME_DIR", self.xdg.path().join("run"))
            .env("CERBO_NO_DAEMON", "1")
            .env("PATH", self.bin.path())
            .env_remove("CERBO_GIT_USERNAME")
            .env_remove("CERBO_GIT_TOKEN")
            .current_dir(dir)
            .args(args);
        match &self.data_home {
            Some(dir) => cmd.env("XDG_DATA_HOME", dir),
            None => cmd.env_remove("XDG_DATA_HOME"),
        };
        cmd.output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(out.status.success(), "{args:?}: {}", stderr(&out));
        stdout(&out)
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.ok(args)).unwrap()
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.tmp.path().join(rel)
    }

    /// The storage folder for [`Env::new`].
    fn storage(&self) -> PathBuf {
        self.data_home.as_ref().expect("XDG_DATA_HOME is set").join("cerbo").join("vaults")
    }

    fn config_dir(&self) -> PathBuf {
        PathBuf::from(self.json(&["info", "--json"])["config_dir"].as_str().unwrap())
    }

    fn vaults(&self) -> Vec<Value> {
        serde_json::from_str(&self.ok(&["vault", "list", "--json"])).unwrap()
    }
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn canon(path: &Path) -> PathBuf {
    path.canonicalize().unwrap()
}

/// Entries of `dir` (none when it is missing).
fn entries(dir: &Path) -> Vec<String> {
    match std::fs::read_dir(dir) {
        Ok(read) => read.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect(),
        Err(_) => Vec::new(),
    }
}

fn author() -> Signature<'static> {
    Signature::now("Test User", "test@example.com").unwrap()
}

/// Commit everything in the work tree of `repo` (the `.gitignore` applies).
fn commit_all(repo: &Repository, message: &str) -> git2::Oid {
    let mut index = repo.index().unwrap();
    index.add_all(["*"], IndexAddOption::DEFAULT, None).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
    let parents: Vec<&git2::Commit> = parent.iter().collect();
    repo.commit(Some("HEAD"), &author(), &author(), message, &tree, &parents).unwrap()
}

/// A bare repository `<tmp>/srv/<name>.git` on `main` holding a vault with
/// the id [`ID`].
fn vault_bare(env: &Env, name: &str) -> String {
    let bare = env.path("srv").join(format!("{name}.git"));
    Repository::init_bare(&bare).unwrap().set_head("refs/heads/main").unwrap();
    let work = env.path(&format!("work-{name}"));
    let repo = Repository::init(&work).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    let files = [
        (layout::CONFIG_FILE.to_string(), format!("id = \"{ID}\"\n")),
        (format!("{}/{PAGE}/{}", layout::OBJECTS_DIR, layout::PAGE_FILE), "# Berlin trip\n".to_string()),
        (format!("{}/{PAGE}/{}", layout::OBJECTS_DIR, layout::META_FILE), "<urn:x> <urn:y> \"Berlin trip\" .\n".to_string()),
        (layout::GITIGNORE_FILE.to_string(), "/cerbo/\n".to_string()),
    ];
    for (rel, content) in &files {
        let path = work.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    commit_all(&repo, "files");
    repo.remote("origin", bare.to_str().unwrap()).unwrap().push(&["refs/heads/main:refs/heads/main"], None).unwrap();
    bare.to_string_lossy().into_owned()
}

// ── vault create ─────────────────────────────────────────────────────────────

#[test]
fn create_puts_the_vault_in_storage_under_its_slug() {
    // Scenario "Create" and "Path".
    let env = Env::new();
    let created = env.run(&["vault", "create", "Braindump"]);
    assert!(created.status.success(), "{}", stderr(&created));
    let out = stdout(&created);
    let vaults = env.vaults();
    assert_eq!(vaults.len(), 1, "{vaults:?}");
    let id = vaults[0]["id"].as_str().unwrap();
    assert_eq!(vaults[0]["name"], "Braindump");
    assert!(out.contains(&format!("{id}: Braindump")), "{out}");
    let root = canon(&env.storage()).join("braindump.cerbo");
    assert_eq!(Path::new(vaults[0]["path"].as_str().unwrap()), root);
    assert_eq!(cerbo_core::vault_identity::read(&root).unwrap().as_deref(), Some(id));
    assert!(env.ok(&["vault", "list"]).contains(&format!("{id}: Braindump")));
    // The bundled ontologies (Schema.org, FOAF) are parsed into their
    // `ontology.ttl`; they are not pages. Each refreshes the README: its
    // heading is the registry name all the same, never the folder name.
    let readme = std::fs::read_to_string(root.join(layout::README_FILE)).unwrap();
    assert!(readme.contains("\n# Braindump\n"), "{readme}");
    assert!(!readme.contains("# braindump"), "{readme}");
    // They are downloaded: without a network (the Nix build sandbox) the
    // create warns and goes on, and this part skips itself with a message.
    let warnings = stderr(&created);
    if warnings.contains("Failed to bundle") {
        eprintln!("skipping the bundled ontology checks, no network: {warnings}");
    } else {
        let vocabularies: Vec<String> = std::fs::read_dir(layout::objects_dir(&root))
            .unwrap()
            .filter_map(|e| std::fs::read_to_string(e.unwrap().path().join("ontology.ttl")).ok())
            .collect();
        assert_eq!(vocabularies.len(), 2, "Schema.org and FOAF");
        assert!(vocabularies.iter().any(|v| v.contains("schema:Recipe")), "Schema.org parsed");
        assert!(vocabularies.iter().any(|v| v.contains("<http://xmlns.com/foaf/0.1/Person>")), "FOAF parsed");
    }

    // `cerbo vault path Braindump` prints `<storage>/braindump.cerbo`, by name, id or path.
    assert_eq!(env.ok(&["vault", "path", "Braindump"]).trim_end(), root.to_str().unwrap());
    assert_eq!(env.ok(&["vault", "path", id]).trim_end(), root.to_str().unwrap());
    let json = env.json(&["vault", "path", "Braindump", "--json"]);
    assert_eq!(json["id"], id);
    assert_eq!(json["name"], "Braindump");
    assert_eq!(Path::new(json["path"].as_str().unwrap()), root);
}

#[test]
fn create_with_json_and_two_vaults_with_one_name() {
    // Scenario "Two vaults with one name".
    let env = Env::new();
    let first = env.json(&["vault", "create", "Notes", "--json"]);
    let second = env.json(&["vault", "create", "Notes", "--json"]);
    assert_ne!(first["id"], second["id"]);
    assert_eq!(first["is_auto"], false);
    // The second gets the next free folder (spec `vault-storage`, "Vault
    // folder in storage").
    for (vault, folder) in [(&first, "notes.cerbo"), (&second, "notes-2.cerbo")] {
        assert_eq!(vault["name"], "Notes");
        assert_eq!(Path::new(vault["path"].as_str().unwrap()), canon(&env.storage()).join(folder));
    }
    let mut folders = entries(&env.storage());
    folders.sort();
    assert_eq!(folders, ["notes-2.cerbo", "notes.cerbo"]);
    let list = env.ok(&["vault", "list"]);
    assert_eq!(list.matches(": Notes").count(), 2, "{list}");
}

#[test]
fn move_and_path_refuse_a_name_two_vaults_share() {
    // Scenario "Two vaults with one name": a shared name never picks one of
    // them by registry order; the id or the path still does.
    let env = Env::new();
    let first = env.json(&["vault", "create", "Notes", "--json"]);
    let second = env.json(&["vault", "create", "Notes", "--json"]);
    let ids = [first["id"].as_str().unwrap(), second["id"].as_str().unwrap()];
    let before = env.vaults();
    let target = env.path("moved/notes.cerbo");

    let out = env.run(&["vault", "move", "Notes", target.to_str().unwrap(), "--json"]);
    assert!(!out.status.success());
    let error: Value = serde_json::from_str(&stdout(&out)).unwrap();
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("2 vaults are named Notes"), "{message}");
    for (vault, id) in [&first, &second].into_iter().zip(ids) {
        assert!(message.contains(&format!("{id}: Notes  {}", vault["path"].as_str().unwrap())), "{message}");
        assert!(Path::new(vault["path"].as_str().unwrap()).join(layout::CONFIG_FILE).is_file());
    }
    assert!(!target.exists(), "nothing moved");
    assert_eq!(env.vaults(), before, "registry unchanged");

    let out = env.run(&["vault", "path", "Notes"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("2 vaults are named Notes"), "{}", stderr(&out));

    for vault in [&first, &second] {
        let path = vault["path"].as_str().unwrap();
        assert_eq!(env.ok(&["vault", "path", vault["id"].as_str().unwrap()]).trim_end(), path);
        assert_eq!(env.ok(&["vault", "path", path]).trim_end(), path);
    }

    let moved = env.json(&["vault", "move", ids[1], target.to_str().unwrap(), "--json"]);
    assert_eq!(moved["id"], ids[1]);
    assert_eq!(Path::new(moved["to"].as_str().unwrap()), canon(&target));
    assert!(Path::new(first["path"].as_str().unwrap()).join(layout::CONFIG_FILE).is_file(), "the other Notes stays");
}

#[test]
fn create_with_a_path_uses_that_folder_and_refuses_one_that_is_not_empty() {
    let env = Env::new();
    let target = env.path("elsewhere/braindump.cerbo");
    let vault = env.json(&["vault", "create", "Braindump", "--path", target.to_str().unwrap(), "--json"]);
    assert_eq!(Path::new(vault["path"].as_str().unwrap()), canon(&target));
    assert!(target.join(layout::CONFIG_FILE).is_file());
    assert!(entries(&env.storage()).is_empty(), "nothing in storage");

    let full = env.path("full.cerbo");
    std::fs::create_dir_all(&full).unwrap();
    std::fs::write(full.join("keep.txt"), "mine").unwrap();
    let out = env.run(&["vault", "create", "Other", "--path", full.to_str().unwrap(), "--json"]);
    assert!(!out.status.success());
    let error: Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(error["error"], true, "{error}");
    assert!(error["message"].as_str().unwrap().contains("not empty"), "{error}");
    assert_eq!(entries(&full), vec!["keep.txt".to_string()]);
    assert_eq!(env.vaults().len(), 1);
}

#[test]
fn storage_defaults_to_local_share_and_follows_storage_toml() {
    // Scenarios "Default folder on Linux" and "Override".
    let env = Env::without_data_home();
    let vault = env.json(&["vault", "create", "Default", "--json"]);
    let expected = canon(env.home.path()).join(".local/share/cerbo/vaults/default.cerbo");
    assert_eq!(Path::new(vault["path"].as_str().unwrap()), expected);

    std::fs::write(env.config_dir().join("storage.toml"), "vaults_dir = \"~/vaults\"\n").unwrap();
    let vault = env.json(&["vault", "create", "Moved", "--json"]);
    assert_eq!(Path::new(vault["path"].as_str().unwrap()), canon(env.home.path()).join("vaults/moved.cerbo"));

    // A storage.toml that does not parse is an error naming the file.
    std::fs::write(env.config_dir().join("storage.toml"), "vaults_dir = [\n").unwrap();
    let out = env.run(&["vault", "create", "Broken"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("storage.toml"), "{}", stderr(&out));
}

// ── vault clone without PATH ─────────────────────────────────────────────────

#[test]
fn clone_without_a_path_goes_into_storage_named_from_the_url() {
    // Scenario "Clone without a path".
    let env = Env::new();
    let url = vault_bare(&env, "braindump");
    let out = env.ok(&["vault", "clone", &url]);
    let root = canon(&env.storage()).join("braindump.cerbo");
    assert!(out.contains(&format!("{ID}: braindump")), "{out}");
    assert!(out.contains(&root.display().to_string()), "{out}");
    assert!(layout::object_dir(&root, PAGE).join(layout::PAGE_FILE).is_file());
    assert_eq!(entries(&env.storage()), vec!["braindump.cerbo".to_string()], "no staging folder is left");
    let vaults = env.vaults();
    assert_eq!(vaults.len(), 1);
    assert_eq!((vaults[0]["id"].as_str(), vaults[0]["name"].as_str()), (Some(ID), Some("braindump")));
    assert_eq!(env.ok(&["vault", "path", "braindump"]).trim_end(), root.to_str().unwrap());
}

#[test]
fn clone_without_a_path_takes_name_and_prints_json() {
    let env = Env::new();
    let url = vault_bare(&env, "braindump");
    let json = env.json(&["vault", "clone", &url, "--name", "Brain", "--json"]);
    assert_eq!(json["outcome"], "cloned");
    assert_eq!(json["id"], ID);
    assert_eq!(json["name"], "Brain");
    assert_eq!(Path::new(json["path"].as_str().unwrap()), canon(&env.storage()).join("brain.cerbo"));
}

#[test]
fn clone_of_a_registered_id_names_the_folder_and_leaves_nothing_in_storage() {
    // Scenario "Duplicate id".
    let env = Env::new();
    let url = vault_bare(&env, "braindump");
    let first = env.path("mine.cerbo");
    env.ok(&["vault", "clone", &url, first.to_str().unwrap()]);

    let out = env.run(&["vault", "clone", &url]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains(&canon(&first).display().to_string()), "{}", stderr(&out));
    assert!(entries(&env.storage()).is_empty(), "{:?}", entries(&env.storage()));
    assert_eq!(env.vaults().len(), 1);
}

// ── vault move ───────────────────────────────────────────────────────────────

/// `Braindump` in `<tmp>/Sync/Cerbo/braindump.cerbo` with a git repository
/// and one commit; its id and the commit.
fn synced_vault(env: &Env) -> (String, PathBuf, git2::Oid) {
    let root = env.path("Sync/Cerbo/braindump.cerbo");
    let vault = env.json(&["vault", "create", "Braindump", "--path", root.to_str().unwrap(), "--json"]);
    let repo = Repository::init(&root).unwrap();
    let head = commit_all(&repo, "Braindump");
    (vault["id"].as_str().unwrap().to_string(), canon(&root), head)
}

#[test]
fn move_puts_the_vault_and_its_history_into_storage() {
    // Scenario "Move into storage".
    let env = Env::new();
    let (id, old, head) = synced_vault(&env);
    let out = env.ok(&["vault", "move", "Braindump"]);
    let new = canon(&env.storage()).join("braindump.cerbo");
    assert!(out.contains(&new.display().to_string()), "{out}");
    assert!(!old.exists(), "the old folder is gone");
    let repo = Repository::open(&new).unwrap();
    assert_eq!(repo.head().unwrap().target(), Some(head), "the same commits");
    assert!(repo.statuses(None).unwrap().iter().all(|s| s.status().is_ignored()), "nothing changed");
    let vaults = env.vaults();
    assert_eq!(Path::new(vaults[0]["path"].as_str().unwrap()), new);
    assert_eq!(env.ok(&["vault", "path", &id]).trim_end(), new.to_str().unwrap());
    assert!(env.ok(&["vault", "list"]).contains(&format!("{id}: Braindump (current)")));
}

#[test]
fn move_to_a_path_with_json() {
    let env = Env::new();
    let (id, old, _) = synced_vault(&env);
    let target = env.path("Other/braindump.cerbo");
    let json = env.json(&["vault", "move", old.to_str().unwrap(), target.to_str().unwrap(), "--json"]);
    assert_eq!(json["id"], id);
    assert_eq!(json["name"], "Braindump");
    assert_eq!(Path::new(json["from"].as_str().unwrap()), old);
    assert_eq!(json["method"], "rename");
    assert_eq!(json["resumed"], false);
    assert_eq!(json["active"], true);
    assert!(target.join(layout::CONFIG_FILE).is_file());
    assert_eq!(Path::new(env.vaults()[0]["path"].as_str().unwrap()), canon(&target));
}

#[test]
fn move_refuses_a_target_that_is_not_empty_and_changes_nothing() {
    let env = Env::new();
    let (id, old, _) = synced_vault(&env);
    let target = env.path("full.cerbo");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("keep.txt"), "mine").unwrap();
    let out = env.run(&["vault", "move", &id, target.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("not empty"), "{}", stderr(&out));
    assert!(old.join(layout::CONFIG_FILE).is_file());
    assert_eq!(entries(&target), vec!["keep.txt".to_string()]);
    assert_eq!(Path::new(env.vaults()[0]["path"].as_str().unwrap()), old);
    assert!(!env.config_dir().join(cerbo_core::vault_move::PROGRESS_FILE).exists());
}

#[test]
fn move_refuses_a_submodule_vault_naming_its_repository() {
    // Scenario "Submodule vault".
    let env = Env::new();
    let url = vault_bare(&env, "notes");
    let project = env.path("project");
    let outer = Repository::init(&project).unwrap();
    std::fs::write(project.join("main.rs"), "fn main() {}\n").unwrap();
    commit_all(&outer, "code");
    let mut sub = outer.submodule(&url, Path::new("notes"), true).unwrap();
    sub.clone(None).unwrap();
    sub.add_finalize().unwrap();
    let notes = project.join("notes");
    env.ok(&["vault", "add", "notes", notes.to_str().unwrap()]);

    let out = env.run(&["vault", "move", "notes"]);
    assert!(!out.status.success());
    let err = stderr(&out);
    assert!(err.contains("belongs to the repository at"), "{err}");
    assert!(err.contains(&canon(&project).display().to_string()), "{err}");
    assert!(notes.join(layout::CONFIG_FILE).is_file());
    assert!(entries(&env.storage()).is_empty());
    assert_eq!(Path::new(env.vaults()[0]["path"].as_str().unwrap()), canon(&notes));
}

#[test]
fn an_interrupted_copy_is_finished_by_a_rerun() {
    // Scenario "Interrupted copy across filesystems": `move.toml` says the
    // copy was under way and a partial copy lies next to the target.
    let env = Env::new();
    let (id, old, head) = synced_vault(&env);
    std::fs::create_dir_all(env.storage()).unwrap();
    let to = canon(&env.storage()).join("braindump.cerbo");
    let staging = cerbo_core::vault_move::staging_path(&to);
    std::fs::create_dir_all(&staging).unwrap();
    std::fs::write(staging.join(layout::CONFIG_FILE), "partial").unwrap();
    let progress = format!("id = {id:?}\nfrom = {:?}\nto = {:?}\nstate = \"copying\"\n", old.display().to_string(), to.display().to_string());
    std::fs::write(env.config_dir().join(cerbo_core::vault_move::PROGRESS_FILE), progress).unwrap();

    // Another vault cannot be moved meanwhile.
    env.ok(&["vault", "create", "Other"]);
    let out = env.run(&["vault", "move", "Other", env.path("x.cerbo").to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("another move is not finished"), "{}", stderr(&out));

    let json = env.json(&["vault", "move", "Braindump", "--json"]);
    assert_eq!(json["resumed"], true);
    assert!(!old.exists());
    assert!(!staging.exists());
    assert_eq!(Repository::open(&to).unwrap().head().unwrap().target(), Some(head));
    let id_in_copy = cerbo_core::vault_identity::read(&to).unwrap();
    assert_eq!(id_in_copy.as_deref(), Some(id.as_str()));
    assert!(!env.config_dir().join(cerbo_core::vault_move::PROGRESS_FILE).exists());
    let moved = env.vaults().into_iter().find(|v| v["id"] == id.as_str()).unwrap();
    assert_eq!(Path::new(moved["path"].as_str().unwrap()), to);
}

#[test]
fn path_and_move_of_an_unknown_vault_fail() {
    let env = Env::new();
    for args in [["vault", "path", "Nope"], ["vault", "move", "Nope"]] {
        let out = env.run(&args);
        assert!(!out.status.success());
        assert!(stderr(&out).contains("vault not found: Nope"), "{args:?}: {}", stderr(&out));
    }
}

// ── vault folder names (spec `vault-folder-name`, `vault-init`) ──────────────

#[test]
fn init_with_a_name_makes_its_slug_folder_and_registers_nothing() {
    // Scenario "Initialize new vault".
    let env = Env::new();
    let out = env.ok(&["init", "My Notes"]);
    let root = env.path("my-notes.cerbo");
    assert!(out.contains(&format!("Vault initialized in {}", root.display())), "{out}");
    assert!(root.join(layout::CONFIG_FILE).is_file());
    assert!(layout::objects_dir(&root).is_dir());
    let readme = std::fs::read_to_string(root.join(layout::README_FILE)).unwrap();
    assert!(readme.contains("\n# My Notes\n"), "headed by the name: {readme}");
    assert!(env.vaults().is_empty(), "init registers nothing");

    // Run again, the folder holds a vault now: nothing is overwritten.
    let out = env.run(&["init", "My Notes"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("not empty"), "{}", stderr(&out));

    // Inside the vault, `cerbo init` without a name tops it up.
    let out = env.run_in(&root, &["init"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("Vault already initialized"), "{}", stdout(&out));
}

#[test]
fn init_without_a_name_outside_a_vault_fails_and_writes_nothing() {
    // Scenario "Init without a name outside a vault".
    let env = Env::new();
    let out = env.run(&["init"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("no vault here"), "{}", stderr(&out));
    assert!(stderr(&out).contains("cerbo init NAME"), "{}", stderr(&out));
    assert!(entries(env.tmp.path()).is_empty(), "{:?}", entries(env.tmp.path()));
}

#[test]
fn a_command_in_a_vault_folder_without_the_suffix_fails_naming_the_rename() {
    let env = Env::new();
    let root = env.path("notes");
    std::fs::create_dir_all(layout::objects_dir(&root)).unwrap();
    std::fs::write(root.join(layout::CONFIG_FILE), format!("id = \"{ID}\"\n")).unwrap();

    let out = env.run_in(&root, &["page", "list"]);
    assert!(!out.status.success());
    let err = stderr(&out);
    assert!(err.contains("must end in .cerbo"), "{err}");
    assert!(err.contains("cerbo vault move"), "{err}");
    assert!(err.contains(&env.path("notes.cerbo").display().to_string()), "names the new folder: {err}");
    assert!(env.vaults().is_empty(), "not auto-registered");

    // `vault add` refuses it too.
    let out = env.run(&["vault", "add", "Notes", root.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("must end in .cerbo"), "{}", stderr(&out));
    assert!(env.vaults().is_empty());
}

#[test]
fn move_registers_an_unsuffixed_folder_at_its_new_path() {
    let env = Env::new();
    let root = env.path("notes");
    std::fs::create_dir_all(layout::objects_dir(&root)).unwrap();
    std::fs::write(root.join(layout::CONFIG_FILE), format!("id = \"{ID}\"\n")).unwrap();
    let target = env.path("notes.cerbo");

    let json = env.json(&["vault", "move", root.to_str().unwrap(), target.to_str().unwrap(), "--json"]);
    assert_eq!(json["id"], ID);
    assert_eq!(Path::new(json["to"].as_str().unwrap()), canon(&target));
    assert!(!root.exists());
    let vaults = env.vaults();
    assert_eq!(vaults.len(), 1, "{vaults:?}");
    assert_eq!(vaults[0]["id"], ID);
    assert_eq!(vaults[0]["name"], "notes", "registered under its folder name");
    assert_eq!(Path::new(vaults[0]["path"].as_str().unwrap()), canon(&target));
    assert!(env.run_in(&target, &["page", "list"]).status.success());
}

#[test]
fn rename_changes_name_heading_and_folder() {
    let env = Env::new();
    let vault = env.json(&["vault", "create", "Braindump", "--json"]);
    let id = vault["id"].as_str().unwrap();
    let old = canon(&env.storage()).join("braindump.cerbo");
    assert_eq!(Path::new(vault["path"].as_str().unwrap()), old);

    let json = env.json(&["vault", "rename", "Braindump", "Second Brain", "--json"]);
    let new = canon(&env.storage()).join("second-brain.cerbo");
    assert_eq!(json["id"], id);
    assert_eq!(json["name"], "Second Brain");
    assert_eq!(json["previousName"], "Braindump");
    assert_eq!(Path::new(json["from"].as_str().unwrap()), old);
    assert_eq!(Path::new(json["to"].as_str().unwrap()), new);
    assert!(!old.exists());
    assert_eq!(cerbo_core::vault_identity::read(&new).unwrap().as_deref(), Some(id));
    let readme = std::fs::read_to_string(new.join(layout::README_FILE)).unwrap();
    assert!(readme.contains("\n# Second Brain\n"), "{readme}");
    assert!(!readme.contains("# Braindump"), "{readme}");
    let vaults = env.vaults();
    assert_eq!(vaults.len(), 1);
    assert_eq!(vaults[0]["name"], "Second Brain");
    assert_eq!(Path::new(vaults[0]["path"].as_str().unwrap()), new);
    assert_eq!(env.ok(&["vault", "path", "Second Brain"]).trim_end(), new.to_str().unwrap());

    // The plain output names both folders.
    let out = env.ok(&["vault", "rename", id, "Notes"]);
    let notes = canon(&env.storage()).join("notes.cerbo");
    assert!(out.contains("Renamed Second Brain to Notes"), "{out}");
    assert!(out.contains(&notes.display().to_string()), "{out}");
    assert!(notes.join(layout::CONFIG_FILE).is_file());
}

#[test]
fn clone_of_a_url_not_named_like_a_vault_warns_and_lands_in_its_slug_folder() {
    // Scenario "Folder name of a clone": `…/braindump.git` → `braindump.cerbo`.
    let env = Env::new();
    let url = vault_bare(&env, "braindump");
    let out = env.run(&["vault", "clone", &url]);
    assert!(out.status.success(), "{}", stderr(&out));
    let err = stderr(&out);
    assert!(err.contains("Warning: the repository is not named like a Cerbo vault"), "{err}");
    assert!(err.contains("braindump.cerbo.git"), "{err}");
    let root = canon(&env.storage()).join("braindump.cerbo");
    assert!(layout::object_dir(&root, PAGE).join(layout::PAGE_FILE).is_file());
    assert_eq!(env.vaults()[0]["name"], "braindump");
}

#[test]
fn clone_json_has_a_warning_only_for_a_url_not_named_like_a_vault() {
    let env = Env::new();
    let plain = vault_bare(&env, "braindump");
    let json = env.json(&["vault", "clone", &plain, env.path("one.cerbo").to_str().unwrap(), "--json"]);
    assert!(json["warning"].as_str().unwrap().contains("braindump.cerbo.git"), "{json}");
    assert_eq!(Path::new(json["path"].as_str().unwrap()), canon(&env.path("one.cerbo")));
    env.ok(&["vault", "remove", ID]);

    // `…/braindump.cerbo.git` follows the convention: no warning, and the
    // name and folder drop both `.git` and `.cerbo`.
    let named = vault_bare(&env, "braindump.cerbo");
    let out = env.run(&["vault", "clone", &named, "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!stderr(&out).contains("not named like a Cerbo vault"), "{}", stderr(&out));
    let json: Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(json["warning"], Value::Null, "{json}");
    assert_eq!(json["name"], "braindump");
    assert_eq!(Path::new(json["path"].as_str().unwrap()), canon(&env.storage()).join("braindump.cerbo"));
}
