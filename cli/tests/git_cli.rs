//! `cerbo git init` (change `add-vault-git`, task 1.3 and 1.4): enabling git
//! on a vault, the refusals that change nothing, and fetching a registered
//! vault that is an uninitialised submodule. Repositories are made with
//! libgit2 in temporary folders; no `git` program and no network.
#![allow(clippy::disallowed_methods)]

use cerbo_core::git::git2::{self, IndexAddOption, Oid, Repository, Signature};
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

    fn run_in(&self, dir: &Path, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cerbo"))
            .env("HOME", self.home.path())
            .env("XDG_CONFIG_HOME", self.xdg.path().join("config"))
            .env("XDG_CACHE_HOME", self.xdg.path().join("cache"))
            .env("XDG_RUNTIME_DIR", self.xdg.path().join("run"))
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap()
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.tmp.path().join(rel)
    }

    /// Register `path` under `id`, as `cerbo vault add` does.
    fn register(&self, id: &str, path: &Path) {
        let dir = self.xdg.path().join("config").join("cerbo");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("vaults.toml"),
            format!("[[vaults]]\nid = \"{id}\"\nname = \"Notes\"\npath = \"{}\"\nisAuto = false\n", path.display()),
        )
        .unwrap();
    }
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn make_vault(root: &Path) {
    let object = layout::object_dir(root, PAGE);
    std::fs::create_dir_all(&object).unwrap();
    std::fs::create_dir_all(layout::trash_dir(root)).unwrap();
    std::fs::write(layout::config_file(root), format!("id = \"{ID}\"\n")).unwrap();
    std::fs::write(object.join(layout::PAGE_FILE), "# Berlin trip\n").unwrap();
    std::fs::write(object.join(layout::META_FILE), "<urn:x> <urn:y> \"Berlin trip\" .\n").unwrap();
}

fn author() -> Signature<'static> {
    Signature::now("Test User", "test@example.com").unwrap()
}

fn commit_all(repo: &Repository, message: &str) -> Oid {
    let mut index = repo.index().unwrap();
    index.add_all(["*"], IndexAddOption::DEFAULT, None).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repo.head().ok().map(|h| h.peel_to_commit().unwrap());
    let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
    repo.commit(Some("HEAD"), &author(), &author(), message, &tree, &parents).unwrap()
}

#[test]
fn git_init_with_a_remote_makes_one_commit_of_vault_data() {
    let env = Env::new();
    let root = env.path("notes.cerbo");
    make_vault(&root);
    std::fs::write(root.join("notes.txt"), "scratch\n").unwrap();

    let out = env.run_in(&root, &["git", "init", "--remote", "https://forge.example/u/notes.git", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let report: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(report["branch"], "main");
    assert_eq!(report["remote"], true);
    assert_eq!(report["other_files"][0]["path"], "notes.txt");

    let repo = Repository::open(&root).unwrap();
    assert_eq!(repo.find_remote("origin").unwrap().url().unwrap(), "https://forge.example/u/notes.git");
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.id().to_string(), report["commit"].as_str().unwrap());
    assert!(head.message().unwrap().lines().any(|l| l == "Cerbo-Trigger: init"));
    assert_eq!(head.author().name().unwrap(), "Test User");
    let tree = head.tree().unwrap();
    assert!(tree.get_path(Path::new("cerbo.toml")).is_ok());
    assert!(tree.get_path(Path::new(".gitattributes")).is_ok());
    assert!(tree.get_path(Path::new("notes.txt")).is_err());

    // A second run fails and changes nothing.
    let index = std::fs::read(repo.path().join("index")).unwrap();
    let out = env.run_in(&root, &["git", "init"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("already a git repository"), "{}", stderr(&out));
    assert_eq!(repo.head().unwrap().peel_to_commit().unwrap().id(), head.id());
    assert_eq!(std::fs::read(repo.path().join("index")).unwrap(), index);

    // The human-readable form names the file left out.
    let other = env.path("other.cerbo");
    make_vault(&other);
    std::fs::write(other.join("cerbo.toml"), "id = \"00000000-0000-4000-8000-000000000138\"\n").unwrap();
    std::fs::write(other.join("notes.txt"), "scratch\n").unwrap();
    let out = env.run_in(&other, &["git", "init"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("Enabled git in"), "{}", stdout(&out));
    assert!(stdout(&out).contains("Not vault data, not committed: notes.txt"), "{}", stdout(&out));
}

#[test]
fn git_init_refuses_a_vault_tracked_by_an_outer_repository() {
    let env = Env::new();
    let project = env.path("myproject");
    let root = project.join("notes");
    make_vault(&root);
    let outer = Repository::init(&project).unwrap();
    let head = commit_all(&outer, "Track the vault");
    let index = std::fs::read(outer.path().join("index")).unwrap();

    let out = env.run_in(&root, &["git", "init", "--json"]);
    assert!(!out.status.success());
    let error: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("one vault, one repository"), "{message}");
    assert!(message.contains("Remove the vault from that repository first"), "{message}");
    assert!(!root.join(".git").exists());
    assert!(!layout::gitattributes_file(&root).exists());
    assert_eq!(outer.head().unwrap().peel_to_commit().unwrap().id(), head);
    assert_eq!(std::fs::read(outer.path().join("index")).unwrap(), index);
}

#[test]
fn git_init_takes_ssh_remotes() {
    // The CLI is built with SSH (change `add-ssh-remotes`).
    let env = Env::new();
    let root = env.path("notes.cerbo");
    make_vault(&root);
    let out = env.run_in(&root, &["git", "init", "--remote", "git@forge.example:u/notes.git"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let repo = Repository::open(&root).unwrap();
    assert_eq!(repo.find_remote("origin").unwrap().url().unwrap(), "git@forge.example:u/notes.git");
}

#[test]
fn git_init_fetches_a_registered_vault_that_is_an_uninitialised_submodule() {
    let env = Env::new();
    // The vault's own repository, published as a bare repository.
    let source = env.path("vault-src");
    make_vault(&source);
    cerbo_core::git::init(&source, None, &author()).unwrap();
    let bare = env.path("vault.git");
    git2::build::RepoBuilder::new().bare(true).clone(source.to_str().unwrap(), &bare).unwrap();
    // A code project holding it as a submodule at notes/.
    let project = env.path("myproject");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
    let repo = Repository::init(&project).unwrap();
    commit_all(&repo, "Start");
    let mut sub = repo.submodule(bare.to_str().unwrap(), Path::new("notes"), true).unwrap();
    sub.clone(None).unwrap();
    sub.add_finalize().unwrap();
    commit_all(&repo, "Add notes");
    // Cloned without --recursive, and the empty notes/ registered as a vault.
    let clone = env.path("clone");
    Repository::clone(project.to_str().unwrap(), &clone).unwrap();
    let root = clone.join("notes");
    std::fs::create_dir_all(&root).unwrap();
    env.register(ID, &root);
    let outer = Repository::open(&clone).unwrap();
    let head = outer.head().unwrap().peel_to_commit().unwrap().id();
    let index = std::fs::read(outer.path().join("index")).unwrap();

    // Opening it says the data is not fetched and how to fetch it.
    let out = env.run_in(env.tmp.path(), &["page", "list", "--vault", ID]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("not fetched"), "{}", stderr(&out));
    assert!(stderr(&out).contains("cerbo git init"), "{}", stderr(&out));

    let out = env.run_in(env.tmp.path(), &["git", "init", "--vault", ID, "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let report: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(report["submodule_fetched"], true);
    assert!(layout::is_vault(&root));
    let vault = Repository::open(&root).unwrap();
    assert_eq!(vault.head().unwrap().name().unwrap(), "refs/heads/main");
    assert_eq!(outer.head().unwrap().peel_to_commit().unwrap().id(), head);
    assert_eq!(std::fs::read(outer.path().join("index")).unwrap(), index);

    let out = env.run_in(env.tmp.path(), &["page", "list", "--vault", ID]);
    assert!(out.status.success(), "{}", stderr(&out));
}

/// The repository's fixture vault (`test-vault.cerbo/`) copied to `to`, without a
/// local `cerbo/` symlink tree a developer may have built.
fn copy_fixture(to: &Path) {
    fn copy_dir(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            let kind = entry.file_type().unwrap();
            if kind.is_dir() && entry.file_name() != layout::SYMLINK_DIR {
                copy_dir(&entry.path(), &target);
            } else if kind.is_file() {
                std::fs::copy(entry.path(), &target).unwrap();
            }
        }
    }
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("test-vault.cerbo");
    copy_dir(&fixture, to);
}

/// The one page of `test-vault.cerbo/`, "Index".
const INDEX_UUID: &str = "ba079793-b2ff-4ca6-ba88-8764ce6668c3";

#[test]
fn git_status_lists_changes_as_objects_on_the_fixture_vault() {
    // Task 2.3: `cerbo git status [--json]` on the fixture vault.
    let env = Env::new();
    let root = env.path("notes.cerbo");
    copy_fixture(&root);
    let out = env.run_in(&root, &["git", "init"]);
    assert!(out.status.success(), "{}", stderr(&out));

    // Clean right after the first commit; the fixture's stray folders are
    // listed as not vault data and do not count.
    let out = env.run_in(&root, &["git", "status", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let status: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(status["clean"], true, "{status}");
    assert_eq!(status["objects"], serde_json::json!([]));
    let others: Vec<&str> = status["other_files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert!(others.contains(&"test-page/"), "{others:?}");
    let out = env.run_in(&root, &["git", "status"]);
    assert!(stdout(&out).contains("Nothing to commit"), "{}", stdout(&out));

    // Rename "Index" to "Start" and edit its text; create a page.
    let meta = layout::object_dir(&root, INDEX_UUID).join(layout::META_FILE);
    let ttl = std::fs::read_to_string(&meta).unwrap().replace("\"Index\"", "\"Start\"");
    std::fs::write(&meta, ttl).unwrap();
    let out = env.run_in(&root, &["page", "write", INDEX_UUID, "# Start\n\nWelcome.\n"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let out = env.run_in(&root, &["page", "create", "Packing list", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));

    let out = env.run_in(&root, &["git", "status", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let status: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(status["clean"], false);
    let objects = status["objects"].as_array().unwrap();
    assert_eq!(objects.len(), 2, "{status}");
    let index = objects.iter().find(|o| o["uuid"] == INDEX_UUID).expect("the renamed page is listed");
    assert_eq!(index["kind"], "page");
    assert_eq!(index["title"], "Start");
    assert_eq!(index["changes"], serde_json::json!(["edited", "renamed"]));
    assert_eq!(index["previous_title"], "Index");
    let created = objects.iter().find(|o| o["title"] == "Packing list").expect("the new page is listed");
    assert_eq!(created["changes"], serde_json::json!(["created"]));
    assert!(created.get("previous_title").is_none());

    let out = env.run_in(&root, &["git", "status"]);
    let text = stdout(&out);
    assert!(text.contains(&format!("page \"Start\" {INDEX_UUID}: edited, renamed (was \"Index\")")), "{text}");
    assert!(text.contains("page \"Packing list\" "), "{text}");
    assert!(text.contains("Not vault data, never committed:\n"), "{text}");
}

#[test]
fn git_status_refuses_a_vault_without_git() {
    let env = Env::new();
    let root = env.path("notes.cerbo");
    make_vault(&root);
    let out = env.run_in(&root, &["git", "status", "--json"]);
    assert!(!out.status.success());
    let error: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert!(error["message"].as_str().unwrap().contains("cerbo git init"), "{error}");
}

// ── cerbo git commit / cerbo git log (task 4.3) ──────────────────────────────

/// A flat vault with the page `Berlin trip`, made with Cerbo's page
/// functions so its `meta.ttl` is real; returns the page's id.
fn make_page_vault(root: &Path) -> String {
    std::fs::create_dir_all(layout::objects_dir(root)).unwrap();
    std::fs::create_dir_all(layout::trash_dir(root)).unwrap();
    std::fs::write(layout::config_file(root), format!("id = \"{ID}\"\n")).unwrap();
    page(root, "Berlin trip", "day one\n")
}

fn page(root: &Path, title: &str, text: &str) -> String {
    let ctx = cerbo_core::CerboContext { config_dir: root.to_path_buf(), cache_dir: root.join("..").join("cache") };
    let id = cerbo_core::page::page_create(&ctx, title.to_string()).unwrap();
    cerbo_core::page::page_write(&ctx, id.clone(), text.to_string()).unwrap();
    id
}

impl Env {
    /// The git program on the vault, with this user's home and no system
    /// config: it reads what Cerbo committed.
    fn git(&self, dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .env("HOME", self.home.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .current_dir(dir)
            .args(args)
            .output()
            .expect("the git program (in the devshell)");
        assert!(out.status.success(), "git {args:?}: {}", stderr(&out));
        stdout(&out)
    }

    /// The agent journal cerboid keeps for vault `ID` (design D9).
    fn journal(&self) -> PathBuf {
        cerbo_core::git::journal::journal_path(&self.xdg.path().join("cache").join("cerbo"), ID)
    }
}

#[test]
fn git_commit_writes_cerbo_trailers_that_git_reads() {
    let env = Env::new();
    let root = env.path("notes.cerbo");
    let berlin = make_page_vault(&root);
    let out = env.run_in(&root, &["git", "init"]);
    assert!(out.status.success(), "{}", stderr(&out));

    let packing = page(&root, "Packing list", "socks\n");
    let ctx = cerbo_core::CerboContext { config_dir: root.clone(), cache_dir: env.path("cache") };
    cerbo_core::page::page_write(&ctx, berlin.clone(), "day one\nday two\n".to_string()).unwrap();
    // An agent wrote to the Berlin page while cerboid ran.
    cerbo_core::git::journal::record_agent_write(&env.journal(), &berlin, "claude").unwrap();

    let out = env.run_in(&root, &["git", "commit", "-m", "Packed for the trip.\nCerbo-Trigger: forged", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let report: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(report["committed"], true);
    assert_eq!(report["subject"], "Create Packing list; edit Berlin trip");
    assert!(!env.journal().exists(), "the committed object left the journal");

    let trailers = env.git(&root, &["log", "-1", "--format=%(trailers)"]);
    let lines: Vec<&str> = trailers.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(
        lines,
        [
            "Cerbo-Format: 1".to_string(),
            "Cerbo-Trigger: user".to_string(),
            format!("Cerbo-Object: page {packing} created \"Packing list\""),
            format!("Cerbo-Object: page {berlin} edited \"Berlin trip\" by claude"),
            // The guide file lists the new page.
            "Cerbo-File: README.md edited".to_string(),
            "Co-authored-by: Cerbo agent claude <claude@agents.cerbo.invalid>".to_string(),
        ]
    );
    let objects = env.git(&root, &["log", "-1", "--format=%(trailers:key=Cerbo-Object,valueonly)"]);
    assert!(objects.contains(&format!("page {berlin} edited \"Berlin trip\" by claude")), "{objects}");
    let body = env.git(&root, &["log", "-1", "--format=%b"]);
    assert!(body.starts_with("Packed for the trip.\n"), "{body}");
    assert!(!body.contains("forged"), "a body line that looks like a trailer is removed: {body}");

    // `git log --grep=<uuid>` finds every commit that changed the object.
    let found = env.git(&root, &["log", &format!("--grep={berlin}"), "--format=%s"]);
    assert_eq!(found.lines().collect::<Vec<_>>(), ["Create Packing list; edit Berlin trip", "Enable git for the vault"]);

    // Nothing left to commit: no commit, and it says so.
    let head = env.git(&root, &["rev-parse", "HEAD"]);
    let out = env.run_in(&root, &["git", "commit"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("Nothing to commit"), "{}", stdout(&out));
    let out = env.run_in(&root, &["git", "commit", "--json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(report["committed"], false);
    assert_eq!(env.git(&root, &["rev-parse", "HEAD"]), head);

    // A plain-text commit names the commit and the subject.
    page(&root, "Visa", "apply\n");
    let out = env.run_in(&root, &["git", "commit"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("on main: Create Visa"), "{}", stdout(&out));
}

#[test]
fn git_log_lists_commits_with_their_objects_and_filters_by_object() {
    let env = Env::new();
    let root = env.path("notes.cerbo");
    let berlin = make_page_vault(&root);
    assert!(env.run_in(&root, &["git", "init"]).status.success());
    let visa = page(&root, "Visa", "apply\n");
    let out = env.run_in(&root, &["git", "commit", "-m", "Visa notes."]);
    assert!(out.status.success(), "{}", stderr(&out));

    let out = env.run_in(&root, &["git", "log", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let log: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    let entries = log.as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["subject"], "Create Visa");
    assert_eq!(entries[0]["body"], "Visa notes.");
    assert_eq!(entries[0]["author"], "Test User");
    assert_eq!(entries[0]["trailers"]["trigger"], "user");
    assert_eq!(entries[0]["trailers"]["objects"][0]["uuid"], visa.as_str());
    assert_eq!(entries[0]["trailers"]["objects"][0]["changes"][0], "created");
    assert_eq!(entries[0]["trailers"]["objects"][0]["title"], "Visa");
    assert_eq!(entries[1]["trailers"]["trigger"], "init");

    let out = env.run_in(&root, &["git", "log", "--object", &berlin, "--json"]);
    let log: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    let subjects: Vec<&str> = log.as_array().unwrap().iter().map(|e| e["subject"].as_str().unwrap()).collect();
    assert_eq!(subjects, ["Enable git for the vault"]);

    let out = env.run_in(&root, &["git", "log", "--limit", "1"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("Create Visa"), "{text}");
    assert!(text.contains(&format!("page \"Visa\" {visa}: created")), "{text}");
    assert!(!text.contains("Enable git"), "{text}");

    let out = env.run_in(&root, &["git", "log", "--object", "not-a-uuid"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("not an object UUID"), "{}", stderr(&out));
}

#[test]
fn git_commit_without_identity_fails_until_one_is_set() {
    let env = Env::new();
    let root = env.path("notes.cerbo");
    make_page_vault(&root);
    assert!(env.run_in(&root, &["git", "init"]).status.success());
    std::fs::remove_file(env.home.path().join(".gitconfig")).unwrap();
    page(&root, "Visa", "apply\n");
    let head = env.git(&root, &["rev-parse", "HEAD"]);

    let out = env.run_in(&root, &["git", "commit"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("git config --global user.name"), "{}", stderr(&out));
    assert_eq!(env.git(&root, &["rev-parse", "HEAD"]), head, "no commit was made");

    // Cerbo's own settings give an identity.
    let config = env.xdg.path().join("config").join("cerbo");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("git.toml"), "[user]\nname = \"Cerbo User\"\nemail = \"cerbo@example.com\"\n").unwrap();
    let out = env.run_in(&root, &["git", "commit"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(env.git(&root, &["log", "-1", "--format=%an <%ae>"]).trim(), "Cerbo User <cerbo@example.com>");
}

#[test]
fn git_commit_in_a_vault_without_git_says_so() {
    let env = Env::new();
    let root = env.path("notes.cerbo");
    make_page_vault(&root);
    let out = env.run_in(&root, &["git", "commit"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("not a git repository"), "{}", stderr(&out));
    let out = env.run_in(&root, &["git", "log"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("not a git repository"), "{}", stderr(&out));
}

/// `cerbo git remote` (change `add-git-setup-in-vault-info`, task 2.1; spec
/// `vault-git`, "Set the remote"): show, add, keep, replace; no daemon runs,
/// so the change is made on the files.
#[test]
fn git_remote_shows_adds_and_replaces_origin_without_pushing() {
    let env = Env::new();
    let root = env.path("notes.cerbo");
    make_vault(&root);

    // Not git-backed: told to enable git first, nothing created.
    let out = env.run_in(&root, &["git", "remote", "https://forge.example/u/notes.git"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("cerbo git init") && stderr(&out).contains("enable git"), "{}", stderr(&out));
    assert!(!root.join(".git").exists());

    assert!(env.run_in(&root, &["git", "init"]).status.success());
    let out = env.run_in(&root, &["git", "remote"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out).trim(), "none");
    let out = env.run_in(&root, &["git", "remote", "--json"]);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&stdout(&out)).unwrap(), serde_json::json!({ "remote": null }));

    let out = env.run_in(&root, &["git", "remote", "https://old.example/u/notes.git"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        stdout(&out).trim(),
        "Remote origin: https://old.example/u/notes.git; nothing was pushed (cerbo git sync)"
    );
    let out = env.run_in(&root, &["git", "remote", "https://old.example/u/notes.git", "--json"]);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&stdout(&out)).unwrap(),
        serde_json::json!({ "remote": "https://old.example/u/notes.git", "changed": false })
    );

    // A tracking ref of the old remote, as a fetch leaves it.
    let repo = Repository::open(&root).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap().id();
    repo.reference("refs/remotes/origin/main", head, true, "fetched").unwrap();

    let out = env.run_in(&root, &["git", "remote", "https://forge.example/u/notes.git", "--json"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&stdout(&out)).unwrap(),
        serde_json::json!({ "remote": "https://forge.example/u/notes.git", "changed": true })
    );
    assert_eq!(repo.find_remote("origin").unwrap().url().unwrap(), "https://forge.example/u/notes.git");
    assert!(repo.find_reference("refs/remotes/origin/main").is_err(), "the old remote's refs are dropped");
    let out = env.run_in(&root, &["git", "remote"]);
    assert_eq!(stdout(&out).trim(), "https://forge.example/u/notes.git");
}

#[test]
fn git_remote_refuses_token_urls_like_git_init_and_takes_ssh() {
    let env = Env::new();
    let root = env.path("notes.cerbo");
    make_vault(&root);
    assert!(env.run_in(&root, &["git", "init", "--remote", "https://forge.example/u/notes.git"]).status.success());

    for url in ["ssh://git:token@forge.example/u/notes.git", "https://token@forge.example/u/notes.git"] {
        let out = env.run_in(&root, &["git", "remote", url]);
        assert!(!out.status.success(), "{url}");
        // The same error as `cerbo git init --remote` gives.
        let why = cerbo_core::git::check_remote_url(url).unwrap_err();
        assert_eq!(stderr(&out), format!("Error: {why}\n"));
        assert!(!stderr(&out).contains("token@"));
        let repo = Repository::open(&root).unwrap();
        assert_eq!(repo.find_remote("origin").unwrap().url().unwrap(), "https://forge.example/u/notes.git");
    }
    let out = env.run_in(&root, &["git", "remote", "https://token@forge.example/u/notes.git", "--json"]);
    let value: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(value["error"], true);
    // An SSH remote is taken (change `add-ssh-remotes`).
    let out = env.run_in(&root, &["git", "remote", "git@forge.example:u/notes.git"]);
    assert!(out.status.success(), "{}", stderr(&out));
}
