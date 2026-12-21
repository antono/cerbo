//! `core::git` foundation (change `add-vault-git`, tasks 1.2–1.6): the
//! repository is the vault root, git-backed vaults are detected as plain,
//! submodule or nested, an outer repository that tracks the vault turns git
//! off, only vault data is committed, and nothing ever changes the repository
//! around the vault.
//!
//! Every repository here is a temporary one made with libgit2; no `git`
//! program and no network are used.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::git::{self, GitError, GitState, HeadState, RepoKind};
use cerbo_core::layout;
use git2::{IndexAddOption, Oid, Repository, Signature};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const VAULT_ID: &str = "00000000-0000-4000-8000-000000000137";
const PAGE: &str = "7f3a9c1e-0000-4000-8000-000000000137";

fn author() -> Signature<'static> {
    Signature::now("Test User", "test@example.com").unwrap()
}

/// A flat-layout vault at `root` with one page and one attachment.
fn make_vault(root: &Path) {
    std::fs::create_dir_all(layout::trash_dir(root)).unwrap();
    let object = layout::object_dir(root, PAGE);
    std::fs::create_dir_all(&object).unwrap();
    std::fs::write(layout::config_file(root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    std::fs::write(object.join(layout::PAGE_FILE), "# Berlin trip\n").unwrap();
    std::fs::write(object.join(layout::META_FILE), "<urn:x> <urn:y> \"Berlin trip\" .\n").unwrap();
    std::fs::write(object.join("map.png"), [0x89, b'P', b'N', b'G']).unwrap();
    for guide in layout::guide_files(root) {
        std::fs::write(guide, "# Guide\n").unwrap();
    }
    // The local symlink tree; ignored through `.gitignore`.
    std::fs::create_dir_all(layout::symlink_dir(root)).unwrap();
    std::fs::write(layout::symlink_dir(root).join("Berlin trip.md"), "x").unwrap();
}

/// Commit everything in `repo`'s working tree (an outer project).
fn commit_all(repo: &Repository, message: &str) -> Oid {
    let mut index = repo.index().unwrap();
    index.add_all(["*"], IndexAddOption::DEFAULT, None).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repo.head().ok().map(|h| h.peel_to_commit().unwrap());
    let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
    repo.commit(Some("HEAD"), &author(), &author(), message, &tree, &parents).unwrap()
}

/// Every file path in the tree of `commit`.
fn tree_paths(repo: &Repository, commit: Oid) -> Vec<String> {
    let tree = repo.find_commit(commit).unwrap().tree().unwrap();
    let mut paths = Vec::new();
    tree.walk(git2::TreeWalkMode::PreOrder, |dir, entry| {
        if entry.kind() != Some(git2::ObjectType::Tree) {
            paths.push(format!("{dir}{}", entry.name().unwrap()));
        }
        git2::TreeWalkResult::Ok
    })
    .unwrap();
    paths
}

fn head_oid(repo: &Repository) -> Oid {
    repo.head().unwrap().peel_to_commit().unwrap().id()
}

/// What an operation must leave alone in an outer repository: HEAD, the
/// index file's bytes and the gitlink (submodule pointer) at `rel`.
#[derive(Debug, PartialEq)]
struct OuterSnapshot {
    head: Oid,
    index: Vec<u8>,
    gitlink: Option<Oid>,
}

fn snapshot(outer: &Path, rel: &str) -> OuterSnapshot {
    let repo = Repository::open(outer).unwrap();
    let index = repo.index().unwrap();
    OuterSnapshot {
        head: head_oid(&repo),
        index: std::fs::read(repo.path().join("index")).unwrap(),
        gitlink: index.get_path(Path::new(rel), 0).filter(|e| e.mode == 0o160000).map(|e| e.id),
    }
}

/// A git-backed vault in `dir/vault` and a bare copy of it in `dir/vault.git`,
/// the copy's path being the submodule URL.
fn vault_remote(dir: &Path) -> PathBuf {
    let vault = dir.join("vault-src");
    make_vault(&vault);
    git::init(&vault, None, &author()).unwrap();
    let bare = dir.join("vault.git");
    git2::build::RepoBuilder::new().bare(true).clone(vault.to_str().unwrap(), &bare).unwrap();
    bare
}

/// A code project at `dir/myproject` with `src/main.rs` and the vault as a
/// submodule at `notes/`, committed.
fn project_with_submodule(dir: &Path) -> PathBuf {
    let bare = vault_remote(dir);
    let project = dir.join("myproject");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
    let repo = Repository::init(&project).unwrap();
    commit_all(&repo, "Start the project");
    let mut sub = repo.submodule(bare.to_str().unwrap(), Path::new("notes"), true).unwrap();
    sub.clone(None).unwrap();
    sub.add_finalize().unwrap();
    commit_all(&repo, "Add notes submodule");
    project
}

// ── 1.2 detection ────────────────────────────────────────────────────────────

#[test]
fn plain_folder_is_not_git_backed() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    assert_eq!(git::detect(&root).unwrap(), GitState::NotGit);
    assert!(!git::is_git_backed(&root));
    let err = git::open(&root).unwrap_err();
    assert!(matches!(err, GitError::NotARepository(_)));
    assert!(err.to_string().contains("not a git repository"), "{err}");
}

#[test]
fn plain_repository_at_the_vault_root_is_git_backed() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    git::init(&root, None, &author()).unwrap();
    assert_eq!(git::detect(&root).unwrap(), GitState::Backed(RepoKind::Plain));
    let vault = git::open(&root).unwrap();
    assert_eq!(vault.head_state(), &HeadState::OnBranch("main".to_string()));
    assert_eq!(std::fs::canonicalize(vault.git_dir()).unwrap(), std::fs::canonicalize(root.join(".git")).unwrap());
}

#[test]
fn a_folder_inside_a_vault_repository_is_not_the_vault_root() {
    // Open never discovers: a sub-folder of a git-backed vault is not itself
    // a repository root.
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    git::init(&root, None, &author()).unwrap();
    let inner = layout::objects_dir(&root);
    assert!(git::open(&inner).is_err());
}

#[test]
fn nested_repository_ignored_by_a_project_is_git_backed() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("myproject");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(project.join(".gitignore"), "notes/\n").unwrap();
    let outer = Repository::init(&project).unwrap();
    commit_all(&outer, "Start the project");
    let root = project.join("notes");
    make_vault(&root);
    assert_eq!(git::detect(&root).unwrap(), GitState::NotGit);
    let before = snapshot(&project, "notes");

    git::init(&root, None, &author()).unwrap();

    match git::detect(&root).unwrap() {
        GitState::Backed(RepoKind::Nested { outer }) => {
            assert_eq!(std::fs::canonicalize(outer).unwrap(), std::fs::canonicalize(&project).unwrap())
        }
        other => panic!("expected a nested repository, got {other:?}"),
    }
    let vault = git::open(&root).unwrap();
    assert_eq!(std::fs::canonicalize(vault.git_dir()).unwrap(), std::fs::canonicalize(root.join(".git")).unwrap());
    // The project is untouched and still clean (it ignores notes/).
    assert_eq!(snapshot(&project, "notes"), before);
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true).include_ignored(false);
    let statuses = outer.statuses(Some(&mut opts)).unwrap();
    assert_eq!(statuses.len(), 0, "the project shows changes");
}

#[test]
fn vault_tracked_by_an_outer_repository_turns_git_off() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("myproject");
    let root = project.join("notes");
    make_vault(&root);
    let outer = Repository::init(&project).unwrap();
    commit_all(&outer, "Track the vault directly");
    let before = snapshot(&project, "notes");
    let gitignore_before = std::fs::read(layout::gitignore_file(&root)).ok();

    match git::detect(&root).unwrap() {
        GitState::OuterTracked { outer } => {
            assert_eq!(std::fs::canonicalize(outer).unwrap(), std::fs::canonicalize(&project).unwrap())
        }
        other => panic!("expected outer-tracked, got {other:?}"),
    }
    assert!(!git::is_git_backed(&root));
    let err = git::open(&root).unwrap_err();
    assert!(err.to_string().contains("one vault, one repository"), "{err}");

    // `cerbo git init` refuses and changes nothing.
    let err = git::init(&root, Some("https://forge.example/u/notes.git"), &author()).unwrap_err();
    assert!(matches!(err, GitError::OuterTracked { .. }), "{err:?}");
    assert!(err.to_string().contains("Remove the vault from that repository first"), "{err}");
    assert!(err.to_string().contains("submodule"), "{err}");
    assert!(!root.join(".git").exists());
    assert!(!layout::gitattributes_file(&root).exists());
    assert_eq!(std::fs::read(layout::gitignore_file(&root)).ok(), gitignore_before);
    assert_eq!(snapshot(&project, "notes"), before);
}

// ── 1.3 cerbo git init ──────────────────────────────────────────────────────

/// `git log --grep=<pattern>`: the commits reachable from HEAD whose message
/// contains `pattern` (no `git` program in the build sandbox).
fn log_grep(repo: &Repository, pattern: &str) -> Vec<Oid> {
    let mut walk = repo.revwalk().unwrap();
    walk.push_head().unwrap();
    walk.map(Result::unwrap)
        .filter(|oid| repo.find_commit(*oid).unwrap().message().unwrap().contains(pattern))
        .collect()
}

#[test]
fn init_commit_lists_every_object_as_created() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    let report = git::init(&root, None, &author()).unwrap();

    let repo = Repository::open(&root).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    // `git log --grep=<uuid>` lists the init commit.
    assert_eq!(log_grep(&repo, PAGE), vec![head.id()]);
    assert_eq!(head.id().to_string(), report.commit);

    // The trailer block parses as git trailers (`%(trailers)`).
    let message = head.message().unwrap();
    let trailers = git2::message_trailers_strs(message).unwrap();
    let objects: Vec<&str> = trailers.iter().filter(|(k, _)| *k == "Cerbo-Object").map(|(_, v)| v).collect();
    // The fixture's meta.ttl names no title, so the uuid stands for it.
    assert_eq!(objects, vec![format!("page {PAGE} created \"{PAGE}\"").as_str()], "{message}");
    let files: Vec<&str> = trailers.iter().filter(|(k, _)| *k == "Cerbo-File").map(|(_, v)| v).collect();
    for file in [".gitattributes created", ".gitignore created", "AGENTS.md created", "README.md created", "cerbo.toml created"] {
        assert!(files.contains(&file), "missing Cerbo-File: {file}: {message}");
    }
    assert!(trailers.iter().any(|(k, v)| k == "Cerbo-Trigger" && v == "init"), "{message}");
}

#[test]
fn init_creates_the_repository_with_one_commit_of_vault_data() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);

    let report = git::init(&root, Some("https://forge.example/u/notes.git"), &author()).unwrap();
    assert_eq!(report.branch, "main");
    assert!(report.remote);
    assert!(report.gitattributes_written);

    let repo = Repository::open(&root).unwrap();
    assert_eq!(repo.find_remote("origin").unwrap().url().unwrap(), "https://forge.example/u/notes.git");
    assert_eq!(repo.head().unwrap().name().unwrap(), "refs/heads/main");
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.id().to_string(), report.commit);
    assert_eq!(head.parent_count(), 0);
    let message = head.message().unwrap();
    assert!(message.starts_with(&format!("{}\n\n", git::INIT_SUBJECT)), "{message}");
    for trailer in ["Cerbo-Format: 1", "Cerbo-Trigger: init", "Cerbo-File: .gitattributes created", "Cerbo-File: cerbo.toml created"] {
        assert!(message.lines().any(|l| l == trailer), "missing {trailer}: {message}");
    }
    assert_eq!(head.author().email().unwrap(), "test@example.com");

    let mut paths = tree_paths(&repo, head.id());
    paths.sort();
    let page = format!("vault/{PAGE}");
    let expected: Vec<String> = vec![
        ".gitattributes".into(),
        ".gitignore".into(),
        "AGENTS.md".into(),
        "README.md".into(),
        "cerbo.toml".into(),
        format!("{page}/map.png"),
        format!("{page}/meta.ttl"),
        format!("{page}/page.md"),
    ];
    assert_eq!(paths, expected);
    // The symlink tree stays local.
    let gitignore = std::fs::read_to_string(layout::gitignore_file(&root)).unwrap();
    assert!(gitignore.lines().any(|l| l == "/cerbo/"), "{gitignore}");
    let attributes = std::fs::read_to_string(layout::gitattributes_file(&root)).unwrap();
    assert!(attributes.contains("vault/** filter=lfs diff=lfs merge=lfs -text"), "{attributes}");
    assert!(attributes.contains("vault/*/meta.ttl !filter !diff !text merge=cerbo-ttl"), "{attributes}");
    // Status is clean after the first commit.
    assert!(git::open(&root).unwrap().other_files().unwrap().is_empty());
}

#[test]
fn second_init_fails_and_changes_nothing() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    git::init(&root, None, &author()).unwrap();
    let repo = Repository::open(&root).unwrap();
    let head = head_oid(&repo);
    let index = std::fs::read(repo.path().join("index")).unwrap();
    let config = std::fs::read(repo.path().join("config")).unwrap();
    let attributes = std::fs::read(layout::gitattributes_file(&root)).unwrap();

    let err = git::init(&root, Some("https://forge.example/u/other.git"), &author()).unwrap_err();
    assert!(matches!(err, GitError::AlreadyGitBacked(_)), "{err:?}");
    assert!(err.to_string().contains("already a git repository"), "{err}");

    assert_eq!(head_oid(&repo), head);
    assert_eq!(std::fs::read(repo.path().join("index")).unwrap(), index);
    assert_eq!(std::fs::read(repo.path().join("config")).unwrap(), config);
    assert_eq!(std::fs::read(layout::gitattributes_file(&root)).unwrap(), attributes);
    assert!(repo.find_remote("origin").is_err());
}

#[test]
fn init_takes_an_ssh_remote_on_the_desktop() {
    if !git::ssh::SUPPORTED {
        return;
    }
    for (i, url) in ["git@forge.example:u/notes.git", "ssh://ann@forge.example:2222/u/notes.git"].into_iter().enumerate() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join(format!("notes-{i}"));
        make_vault(&root);
        git::init(&root, Some(url), &author()).unwrap();
        let repo = git2::Repository::open(&root).unwrap();
        assert_eq!(repo.find_remote("origin").unwrap().url().unwrap(), url);
    }
}

#[test]
fn init_refuses_a_folder_that_is_not_a_vault() {
    let tmp = TempDir::new().unwrap();
    let err = git::init(tmp.path(), None, &author()).unwrap_err();
    assert!(matches!(err, GitError::NotAVault(_)), "{err:?}");
    assert!(!tmp.path().join(".git").exists());
}

#[test]
fn init_refuses_unusable_remotes_without_echoing_them() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    // SSH remotes (change `add-ssh-remotes`): desktop builds only.
    if !git::ssh::SUPPORTED {
        for url in ["ssh://git@forge.example/u/notes.git", "git@forge.example:u/notes.git"] {
            let err = git::init(&root, Some(url), &author()).unwrap_err();
            assert!(err.to_string().contains("desktop-only"), "{err}");
        }
    }
    let err = git::init(&root, Some("ssh://git:s3cr3t@forge.example/u/notes.git"), &author()).unwrap_err();
    assert!(!err.to_string().contains("s3cr3t"), "{err}");
    // User info of any form: password, a token as the user name, a user name.
    for url in [
        "https://me:s3cr3t-token@forge.example/u/notes.git",
        "https://s3cr3t-token@forge.example/u/notes.git",
        "https://s3cr3t-user@forge.example/u/notes.git",
    ] {
        let err = git::init(&root, Some(url), &author()).unwrap_err();
        assert!(!err.to_string().contains("s3cr3t"), "{err}");
        assert!(err.to_string().contains("password or token"), "{err}");
    }
    assert!(!root.join(".git").exists());
    assert!(!layout::gitattributes_file(&root).exists());
    // A plain https URL, one with a port and a local path are fine.
    for url in ["https://forge.example/u/notes.git", "https://forge.example:8443/u/notes.git", "/srv/git/notes.git"] {
        git::check_remote_url(url).unwrap();
    }
}

#[test]
fn credentials_are_removed_from_messages() {
    assert_eq!(
        git::redact_credentials("failed to push to https://me:tok@forge.example/u/n.git: 403"),
        "failed to push to https://forge.example/u/n.git: 403"
    );
    assert_eq!(git::redact_credentials("no url here"), "no url here");
}

#[test]
fn identity_comes_from_git_config_or_the_fallback() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("gitconfig");
    std::fs::write(&path, "").unwrap();
    let mut config = git2::Config::open(&path).unwrap();
    assert_eq!(git::identity(&config, None).err(), Some(GitError::NoIdentity));
    assert!(GitError::NoIdentity.to_string().contains("git config --global user.name"));
    let fallback = git::identity(&config, Some(("Cerbo User", "cerbo@example.com"))).unwrap();
    assert_eq!(fallback.email().unwrap(), "cerbo@example.com");
    config.set_str("user.name", "Git User").unwrap();
    config.set_str("user.email", "git@example.com").unwrap();
    let from_git = git::identity(&config, Some(("Cerbo User", "cerbo@example.com"))).unwrap();
    assert_eq!(from_git.name().unwrap(), "Git User");
}

#[test]
fn gitattributes_keeps_existing_lines_and_is_written_once() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    std::fs::write(layout::gitattributes_file(root), "*.pdf binary\n*.sh text eol=lf").unwrap();
    assert!(git::ensure_gitattributes(root).unwrap());
    let written = std::fs::read_to_string(layout::gitattributes_file(root)).unwrap();
    assert!(written.starts_with("*.pdf binary\n*.sh text eol=lf\n\n# Cerbo"), "{written}");
    assert!(written.ends_with(&git::attributes_section()));
    // Already present: not written again.
    assert!(!git::ensure_gitattributes(root).unwrap());
    assert_eq!(std::fs::read_to_string(layout::gitattributes_file(root)).unwrap(), written);
}

/// A vault written by an older version gets only the rules it lacks
/// (spec `database-editing`, "Database files in git").
#[test]
fn gitattributes_of_an_older_version_gets_only_the_missing_rules() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let section = git::attributes_section();
    let old: String = section.lines().filter(|l| !l.contains("schema.toml") && !l.contains(".csv")).map(|l| format!("{l}\n")).collect();
    std::fs::write(layout::gitattributes_file(root), &old).unwrap();
    assert!(git::ensure_gitattributes(root).unwrap());
    let written = std::fs::read_to_string(layout::gitattributes_file(root)).unwrap();
    assert!(written.starts_with(&old), "{written}");
    let added = &written[old.len()..];
    assert!(added.contains("vault/*/schema.toml !filter") && added.contains("vault/*/tables/*.csv !filter"), "{added}");
    assert!(!added.contains("filter=lfs"), "{added}");
    assert!(!git::ensure_gitattributes(root).unwrap());
}

/// A vault from before canvases gets only the `canvas.json` rules, and a
/// canvas is committed as its JSON text, not as an LFS pointer (spec
/// `canvas-object`, "Canvas files in git").
#[test]
fn canvas_json_is_committed_as_text() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    let section = git::attributes_section();
    assert!(section.lines().any(|l| l == "vault/*/canvas.json !filter !diff !merge !text"), "{section}");
    assert!(section.lines().any(|l| l == "trash/*/canvas.json !filter !diff !merge !text"), "{section}");
    let old: String = section.lines().filter(|l| !l.contains("canvas.json")).map(|l| format!("{l}\n")).collect();
    std::fs::write(layout::gitattributes_file(&root), &old).unwrap();
    assert!(git::ensure_gitattributes(&root).unwrap());
    let written = std::fs::read_to_string(layout::gitattributes_file(&root)).unwrap();
    let added = &written[old.len()..];
    let rules: Vec<&str> = added.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    assert_eq!(rules, ["vault/*/canvas.json !filter !diff !merge !text", "trash/*/canvas.json !filter !diff !merge !text"]);

    const BOARD: &str = "c0000137-0000-4000-8000-000000000137";
    let board = layout::object_dir(&root, BOARD);
    std::fs::create_dir_all(&board).unwrap();
    std::fs::write(board.join(layout::META_FILE), "<urn:x> <urn:y> \"Board\" .\n").unwrap();
    let json = "{\n\"nodes\": [],\n\"edges\": []\n}\n";
    std::fs::write(board.join(layout::CANVAS_FILE), json).unwrap();
    git::init(&root, None, &author()).unwrap();
    let repo = Repository::open(&root).unwrap();
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    let blob_at = |rel: String| repo.find_blob(tree.get_path(Path::new(&rel)).unwrap().id()).unwrap().content().to_vec();
    assert_eq!(String::from_utf8(blob_at(format!("vault/{BOARD}/canvas.json"))).unwrap(), json);
}

// ── 1.5 only vault data is committed ─────────────────────────────────────────

#[test]
fn a_stray_root_file_stays_out_of_every_commit_and_never_blocks() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    std::fs::write(root.join("notes.txt"), "scratch\n").unwrap();
    std::fs::create_dir_all(root.join("drafts")).unwrap();
    std::fs::write(root.join("drafts/a.md"), "a\n").unwrap();

    let report = git::init(&root, None, &author()).unwrap();
    let others: Vec<&str> = report.other_files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(others, ["drafts/", "notes.txt"]);
    let repo = Repository::open(&root).unwrap();
    let paths = tree_paths(&repo, head_oid(&repo));
    assert!(!paths.iter().any(|p| p == "notes.txt" || p.starts_with("drafts/")), "{paths:?}");

    // A later commit of a page edit goes through and still leaves it out.
    std::fs::write(layout::object_dir(&root, PAGE).join(layout::PAGE_FILE), "# Berlin trip\n\nDay one.\n").unwrap();
    std::fs::write(root.join("notes.txt"), "more scratch\n").unwrap();
    let vault = git::open(&root).unwrap();
    let commit = vault.commit_vault_data("Edit Berlin trip\n\nCerbo-Format: 1\nCerbo-Trigger: user\n", &author()).unwrap();
    let commit = commit.expect("the page edit is committed");
    let paths = tree_paths(&repo, commit);
    assert!(!paths.iter().any(|p| p == "notes.txt"), "{paths:?}");
    let others: Vec<String> = vault.other_files().unwrap().into_iter().map(|f| f.path).collect();
    assert_eq!(others, ["drafts/", "notes.txt"]);
    // Nothing else to commit: no commit is made, the stray file notwithstanding.
    assert_eq!(vault.commit_vault_data("Nothing", &author()).unwrap(), None);
    assert_eq!(head_oid(&repo), commit);
}

#[test]
fn a_file_staged_with_the_git_cli_stays_out_of_cerbo_commits() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    git::init(&root, None, &author()).unwrap();
    std::fs::write(root.join("notes.txt"), "scratch\n").unwrap();
    std::fs::write(root.join("stray.toml"), "x = 1\n").unwrap();
    let repo = Repository::open(&root).unwrap();
    // As `git add notes.txt stray.toml` does.
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("notes.txt")).unwrap();
    index.add_path(Path::new("stray.toml")).unwrap();
    index.write().unwrap();

    // Only the staged stray files changed: nothing to commit.
    let vault = git::open(&root).unwrap();
    assert_eq!(vault.commit_vault_data("Nothing", &author()).unwrap(), None);

    std::fs::write(layout::object_dir(&root, PAGE).join(layout::PAGE_FILE), "# Berlin trip\n\nDay one.\n").unwrap();
    let commit = vault.commit_vault_data("Edit Berlin trip", &author()).unwrap().unwrap();
    let paths = tree_paths(&repo, commit);
    assert!(!paths.iter().any(|p| p == "notes.txt" || p == "stray.toml"), "{paths:?}");
    assert!(paths.iter().any(|p| p.ends_with("/page.md")), "{paths:?}");
    // The user's staging is kept.
    let mut index = repo.index().unwrap();
    index.read(true).unwrap();
    assert!(index.get_path(Path::new("notes.txt"), 0).is_some());
    assert!(index.get_path(Path::new("stray.toml"), 0).is_some());
}

#[test]
fn attachments_are_committed_as_lfs_pointers() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    git::init(&root, None, &author()).unwrap();
    let vault = git::open(&root).unwrap();
    let repo = vault.repository();
    let blob_at = |commit: Oid, rel: &str| -> Vec<u8> {
        let tree = repo.find_commit(commit).unwrap().tree().unwrap();
        let entry = tree.get_path(Path::new(rel)).unwrap();
        repo.find_blob(entry.id()).unwrap().content().to_vec()
    };
    let map = format!("vault/{PAGE}/map.png");
    let bytes = [0x89, b'P', b'N', b'G'];
    let pointer = git::lfs::Pointer::parse(&blob_at(head_oid(repo), &map)).expect("the init commit holds a pointer");
    assert_eq!(pointer.size, 4);
    assert_eq!(std::fs::read(git::lfs::object_path(vault.git_dir(), &pointer.oid)).unwrap(), bytes);
    // Page text is a plain blob.
    assert_eq!(blob_at(head_oid(repo), &format!("vault/{PAGE}/page.md")), b"# Berlin trip\n");
    // The working tree keeps the bytes, and an unchanged attachment is not
    // a change.
    assert_eq!(std::fs::read(layout::object_dir(&root, PAGE).join("map.png")).unwrap(), bytes);
    assert_eq!(vault.commit_vault_data("Nothing", &author()).unwrap(), None);

    // A changed attachment gets a new pointer; a deleted one leaves the tree.
    std::fs::write(layout::object_dir(&root, PAGE).join("map.png"), b"new map bytes").unwrap();
    std::fs::write(layout::object_dir(&root, PAGE).join("plan.pdf"), b"%PDF").unwrap();
    let commit = vault.commit_vault_data("Edit map", &author()).unwrap().unwrap();
    let changed = git::lfs::Pointer::parse(&blob_at(commit, &map)).unwrap();
    assert_eq!(changed.size, 13);
    assert_ne!(changed.oid, pointer.oid);
    assert!(git::lfs::Pointer::parse(&blob_at(commit, &format!("vault/{PAGE}/plan.pdf"))).is_some());
    std::fs::remove_file(layout::object_dir(&root, PAGE).join("plan.pdf")).unwrap();
    let commit = vault.commit_vault_data("Drop plan", &author()).unwrap().unwrap();
    assert!(!tree_paths(repo, commit).iter().any(|p| p.ends_with("plan.pdf")));
    // A file that is itself a pointer (bytes never downloaded) is committed
    // as that pointer, never wrapped in another one.
    std::fs::write(layout::object_dir(&root, PAGE).join("map.png"), pointer.text()).unwrap();
    let commit = vault.commit_vault_data("Back to the old map", &author()).unwrap().unwrap();
    assert_eq!(blob_at(commit, &map), pointer.text().as_bytes());
}

#[test]
fn deletions_and_trash_moves_are_committed() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    git::init(&root, None, &author()).unwrap();
    let trashed = layout::trash_dir(&root).join(format!("20261205T000000-{PAGE}"));
    std::fs::rename(layout::object_dir(&root, PAGE), &trashed).unwrap();
    let vault = git::open(&root).unwrap();
    let commit = vault.commit_vault_data("Trash Berlin trip", &author()).unwrap().unwrap();
    let paths = tree_paths(vault.repository(), commit);
    assert!(paths.iter().all(|p| !p.starts_with("vault/")), "{paths:?}");
    assert!(paths.iter().any(|p| p.starts_with("trash/") && p.ends_with("/page.md")), "{paths:?}");
}

// ── 1.4 submodules and detached HEAD ─────────────────────────────────────────

#[test]
fn fresh_submodule_update_is_attached_to_main_with_no_file_change() {
    let tmp = TempDir::new().unwrap();
    let project = project_with_submodule(tmp.path());
    let root = project.join("notes");
    // `git submodule update` leaves the submodule detached at the recorded commit.
    let sub = Repository::open(&root).unwrap();
    let tip = head_oid(&sub);
    sub.set_head_detached(tip).unwrap();
    let page_before = std::fs::read(layout::object_dir(&root, PAGE).join(layout::PAGE_FILE)).unwrap();
    let before = snapshot(&project, "notes");

    match git::detect(&root).unwrap() {
        GitState::Backed(RepoKind::Submodule { outer }) => {
            assert_eq!(std::fs::canonicalize(outer).unwrap(), std::fs::canonicalize(&project).unwrap())
        }
        other => panic!("expected a submodule, got {other:?}"),
    }
    let vault = git::open(&root).unwrap();
    assert_eq!(vault.head_state(), &HeadState::Attached { branch: "main".into(), moved: false });
    assert!(!sub.head_detached().unwrap());
    assert_eq!(sub.head().unwrap().name().unwrap(), "refs/heads/main");
    assert_eq!(head_oid(&sub), tip);
    assert_eq!(std::fs::read(layout::object_dir(&root, PAGE).join(layout::PAGE_FILE)).unwrap(), page_before);
    assert_eq!(vault.require_on_branch().unwrap(), "main");
    // The git directory is the one under the project's .git/modules/.
    let git_dir = std::fs::canonicalize(vault.git_dir()).unwrap();
    assert!(git_dir.starts_with(std::fs::canonicalize(project.join(".git/modules")).unwrap()), "{git_dir:?}");
    assert_eq!(snapshot(&project, "notes"), before);
}

#[test]
fn commit_in_a_submodule_leaves_the_project_and_its_pointer_alone() {
    let tmp = TempDir::new().unwrap();
    let project = project_with_submodule(tmp.path());
    let root = project.join("notes");
    let before = snapshot(&project, "notes");
    let pointer = before.gitlink.expect("the project records the submodule");

    std::fs::write(layout::object_dir(&root, PAGE).join(layout::PAGE_FILE), "# Berlin trip\n\nEdited.\n").unwrap();
    let vault = git::open(&root).unwrap();
    let commit = vault.commit_vault_data("Edit Berlin trip", &author()).unwrap().unwrap();
    assert_ne!(commit, pointer);
    let sub = Repository::open(&root).unwrap();
    assert_eq!(head_oid(&sub), commit);

    // The project's HEAD, index and recorded pointer are unchanged; it only
    // shows the submodule as having new commits, for the user to commit.
    assert_eq!(snapshot(&project, "notes"), before);
    let outer = Repository::open(&project).unwrap();
    let status = outer.status_file(Path::new("notes")).unwrap();
    assert!(status.contains(git2::Status::WT_MODIFIED), "{status:?}");
    assert_eq!(head_oid(&outer), before.head);
}

#[test]
fn detached_on_a_foreign_commit_refuses_to_commit() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    git::init(&root, None, &author()).unwrap();
    let repo = Repository::open(&root).unwrap();
    // A commit made on a detached HEAD, on no branch.
    let base = head_oid(&repo);
    repo.set_head_detached(base).unwrap();
    std::fs::write(layout::object_dir(&root, PAGE).join(layout::PAGE_FILE), "# Elsewhere\n").unwrap();
    let foreign = commit_all(&repo, "Foreign");
    assert!(repo.head_detached().unwrap());
    std::fs::write(layout::object_dir(&root, PAGE).join(layout::PAGE_FILE), "# Uncommitted\n").unwrap();

    let vault = git::open(&root).unwrap();
    assert!(matches!(vault.head_state(), HeadState::Detached { branch: Some(b), .. } if b == "main"));
    let err = vault.commit_vault_data("Edit", &author()).unwrap_err();
    assert!(matches!(err, GitError::NotOnBranch { .. }), "{err:?}");
    assert!(err.to_string().contains("not on its branch"), "{err}");
    assert_eq!(head_oid(&repo), foreign);
    assert!(repo.head_detached().unwrap());
    assert_eq!(repo.refname_to_id("refs/heads/main").unwrap(), base);
}

#[test]
fn detached_behind_the_branch_tip_checks_out_the_tip() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    git::init(&root, None, &author()).unwrap();
    let repo = Repository::open(&root).unwrap();
    let first = head_oid(&repo);
    let page = layout::object_dir(&root, PAGE).join(layout::PAGE_FILE);
    std::fs::write(&page, "# Berlin trip\n\nSecond.\n").unwrap();
    let second = git::open(&root).unwrap().commit_vault_data("Edit", &author()).unwrap().unwrap();
    let commit = repo.find_commit(first).unwrap();
    repo.checkout_tree(commit.as_object(), Some(git2::build::CheckoutBuilder::new().force())).unwrap();
    repo.set_head_detached(first).unwrap();
    assert_eq!(std::fs::read_to_string(&page).unwrap(), "# Berlin trip\n");

    let vault = git::open(&root).unwrap();
    assert_eq!(vault.head_state(), &HeadState::Attached { branch: "main".into(), moved: true });
    assert_eq!(head_oid(&repo), second);
    assert_eq!(std::fs::read_to_string(&page).unwrap(), "# Berlin trip\n\nSecond.\n");
}

#[test]
fn detached_behind_with_conflicting_local_edits_opens_detached() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    git::init(&root, None, &author()).unwrap();
    let repo = Repository::open(&root).unwrap();
    let first = head_oid(&repo);
    let page = layout::object_dir(&root, PAGE).join(layout::PAGE_FILE);
    std::fs::write(&page, "# Berlin trip\n\nSecond.\n").unwrap();
    git::open(&root).unwrap().commit_vault_data("Edit", &author()).unwrap().unwrap();
    let commit = repo.find_commit(first).unwrap();
    repo.checkout_tree(commit.as_object(), Some(git2::build::CheckoutBuilder::new().force())).unwrap();
    repo.set_head_detached(first).unwrap();
    // A local edit to the file the branch tip changes.
    std::fs::write(&page, "# Berlin trip\n\nLocal edit.\n").unwrap();

    let vault = git::open(&root).expect("the vault opens with local edits");
    assert_eq!(vault.head_state(), &HeadState::Detached { branch: Some("main".into()), head: first.to_string()[..7].to_string() });
    assert!(repo.head_detached().unwrap());
    assert_eq!(head_oid(&repo), first);
    assert_eq!(std::fs::read_to_string(&page).unwrap(), "# Berlin trip\n\nLocal edit.\n");
    assert!(matches!(vault.commit_vault_data("x", &author()).unwrap_err(), GitError::NotOnBranch { .. }));
}

#[test]
fn detached_at_origin_tip_ahead_of_local_main_moves_main_there() {
    // The project moved its submodule pointer to the remote tip; `git
    // submodule update` detached the vault there while local `main` is older.
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    git::init(&root, None, &author()).unwrap();
    let repo = Repository::open(&root).unwrap();
    let first = head_oid(&repo);
    std::fs::write(layout::object_dir(&root, PAGE).join(layout::PAGE_FILE), "# Newer\n").unwrap();
    let second = git::open(&root).unwrap().commit_vault_data("Edit", &author()).unwrap().unwrap();
    repo.reference("refs/remotes/origin/main", second, true, "test").unwrap();
    repo.set_head_detached(second).unwrap();
    repo.reference("refs/heads/main", first, true, "test").unwrap();

    let vault = git::open(&root).unwrap();
    assert_eq!(vault.head_state(), &HeadState::Attached { branch: "main".into(), moved: false });
    assert_eq!(repo.refname_to_id("refs/heads/main").unwrap(), second);
    assert_eq!(std::fs::read_to_string(layout::object_dir(&root, PAGE).join(layout::PAGE_FILE)).unwrap(), "# Newer\n");
}

#[test]
fn uninitialised_submodule_is_detected_and_only_it_is_fetched() {
    let tmp = TempDir::new().unwrap();
    let project = project_with_submodule(tmp.path());
    // Cloned without --recursive: notes/ is registered but empty.
    let clone = tmp.path().join("clone");
    Repository::clone(project.to_str().unwrap(), &clone).unwrap();
    let root = clone.join("notes");
    std::fs::create_dir_all(&root).unwrap();
    assert!(std::fs::read_dir(&root).unwrap().next().is_none());
    let before = snapshot(&clone, "notes");

    match git::detect(&root).unwrap() {
        GitState::UninitialisedSubmodule { name, .. } => assert_eq!(name, "notes"),
        other => panic!("expected an uninitialised submodule, got {other:?}"),
    }
    let err = git::open(&root).unwrap_err();
    assert!(err.to_string().contains("not fetched"), "{err}");
    // Not a vault yet, and `cerbo git init` cannot turn it into one.
    assert!(git::init(&root, None, &author()).is_err());
    // Opening it (desktop, cerboid) says the data is not fetched, and no new
    // vault is created in the project's working tree.
    let err = layout::require_vault(&root).unwrap_err();
    assert!(err.contains("not fetched"), "{err}");
    let err = cerbo_core::vault::vault_init(&tmp.path().join("cache"), &root, false).unwrap_err();
    assert!(err.contains("not fetched"), "{err}");
    assert!(std::fs::read_dir(&root).unwrap().next().is_none());

    let vault = git::init_submodule(&root, None).unwrap();
    assert!(matches!(vault.kind(), RepoKind::Submodule { .. }));
    assert_eq!(vault.head_state(), &HeadState::Attached { branch: "main".into(), moved: false });
    assert!(layout::is_vault(&root));
    assert_eq!(snapshot(&clone, "notes"), before);
    // The project's other files are untouched.
    assert_eq!(std::fs::read_to_string(clone.join("src/main.rs")).unwrap(), "fn main() {}\n");
    // A second fetch is refused: it is already there.
    assert!(matches!(git::init_submodule(&root, None).unwrap_err(), GitError::AlreadyGitBacked(_)));
}

/// Copy every file under `from` to the same place under `to`.
fn copy_tree(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            std::fs::create_dir_all(&target).unwrap();
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

#[test]
fn fetch_submodule_checks_out_the_vault_and_reports_attachments_not_downloaded() {
    // Spec "Uninitialised submodule", scenario "Project cloned without
    // recursion": the fetch the desktop app and cerboid offer (task 9.6).
    let tmp = TempDir::new().unwrap();
    let project = project_with_submodule(tmp.path());
    let clone = tmp.path().join("clone");
    Repository::clone(project.to_str().unwrap(), &clone).unwrap();
    let root = clone.join("notes");
    std::fs::create_dir_all(&root).unwrap();
    let before = snapshot(&clone, "notes");
    let url = git::submodule_url(&root).unwrap().expect("the submodule has a URL");
    assert!(url.ends_with("vault.git"), "{url}");

    // The submodule's remote is away: the fetch fails, and leaves the folder
    // empty and no half-made git directory, so it can be tried again.
    let bare = tmp.path().join("vault.git");
    let away = tmp.path().join("away.git");
    std::fs::rename(&bare, &away).unwrap();
    let mut creds = git::Credentials::new(Err("no store in tests".to_string()));
    assert!(git::fetch_submodule(&root, &mut creds).is_err());
    assert!(std::fs::read_dir(&root).unwrap().next().is_none(), "the folder stays empty");
    assert!(!Repository::open(&clone).unwrap().path().join("modules/notes").exists());
    assert!(matches!(git::detect(&root).unwrap(), GitState::UninitialisedSubmodule { .. }));
    std::fs::rename(&away, &bare).unwrap();

    // The bare copy has no LFS objects (a plain clone copies none), so the
    // attachment is checked out as its pointer and reported not downloaded.
    let fetched = git::fetch_submodule(&root, &mut creds).unwrap();
    assert!(matches!(fetched.vault.kind(), RepoKind::Submodule { .. }));
    assert_eq!(fetched.vault.head_state(), &HeadState::Attached { branch: "main".into(), moved: false });
    let attachment = format!("vault/{PAGE}/map.png");
    assert_eq!(fetched.lfs.not_downloaded, vec![attachment.clone()]);
    assert!(git::lfs::is_not_downloaded(&root.join(&attachment)));
    assert!(layout::is_vault(&root));
    assert_eq!(snapshot(&clone, "notes"), before, "the project's index, HEAD and pointer are untouched");
    // Its git directory is the project's `.git/modules/notes`.
    assert_eq!(
        std::fs::canonicalize(fetched.vault.git_dir()).unwrap(),
        std::fs::canonicalize(Repository::open(&clone).unwrap().path().join("modules/notes")).unwrap()
    );

    // Once the remote has the object, the next download gets the bytes.
    let source_lfs = Repository::open(tmp.path().join("vault-src")).unwrap().path().join("lfs");
    std::fs::create_dir_all(bare.join("lfs")).unwrap();
    copy_tree(&source_lfs, &bare.join("lfs"));
    let report = git::open(&root).unwrap().smudge(None).unwrap();
    assert_eq!(report.downloaded, vec![attachment.clone()]);
    assert_eq!(std::fs::read(root.join(&attachment)).unwrap(), [0x89, b'P', b'N', b'G']);

    // Fetched once: a second fetch is refused.
    assert!(matches!(git::fetch_submodule(&root, &mut creds).unwrap_err(), GitError::AlreadyGitBacked(_)));
    assert!(git::submodule_url(&root).is_err());
}

/// The names at the root of `refs/heads/main` in the bare repository `bare`.
fn remote_root(bare: &Path) -> Vec<String> {
    let repo = Repository::open_bare(bare).unwrap();
    let tree = repo.find_reference("refs/heads/main").unwrap().peel_to_tree().unwrap();
    let mut names: Vec<String> = tree.iter().map(|e| e.name().unwrap().to_string()).collect();
    names.sort();
    names
}

/// Spec `vault-git` "One vault, one repository", scenario "Layout of a vault
/// repository": the pushed remote's root shows the vault data. Git keeps no
/// empty folders and Cerbo commits no placeholder, so `trash/` (like
/// `vault/`) shows once it holds an object.
#[test]
fn pushed_remote_root_shows_the_vault_layout() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("notes");
    make_vault(&root);
    let trashed = layout::trash_dir(&root).join("20261206T101010.000137Z-9a1b2c3d-0000-4000-8000-000000000137");
    std::fs::create_dir_all(&trashed).unwrap();
    std::fs::write(trashed.join(layout::PAGE_FILE), "# Old plan\n").unwrap();
    std::fs::write(trashed.join(layout::META_FILE), "<urn:x> <urn:y> \"Old plan\" .\n").unwrap();
    let bare = tmp.path().join("srv").join("notes.git");
    Repository::init_bare(&bare).unwrap().set_head("refs/heads/main").unwrap();
    git::init(&root, Some(&bare.to_string_lossy()), &author()).unwrap();
    git::open(&root).unwrap().push(None).unwrap();
    let names = remote_root(&bare);
    for wanted in ["cerbo.toml", "vault", "trash", "README.md", "AGENTS.md"] {
        assert!(names.iter().any(|n| n == wanted), "{wanted} missing from the remote root: {names:?}");
    }
    // Only vault data: no symlink tree, no `.git` and nothing else.
    assert_eq!(names, [".gitattributes", ".gitignore", "AGENTS.md", "README.md", "cerbo.toml", "trash", "vault"]);
}
