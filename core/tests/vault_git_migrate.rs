//! `cerbo migrate --git` (change `flatten-vault-layout`, task 5.5; spec
//! `vault-layout-migration` "Safety commit before migration", "Migration
//! inside another repository").
//!
//! Old-layout vaults are built in temporary folders. The author comes from
//! the fallback identity unless git config has one, so the user's config
//! never makes a test fail. No `git` program, no network.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

use cerbo_core::git::migrate::{self, GitMigrationOutcome, MIGRATION_SUBJECT, SAFETY_SUBJECT};
use cerbo_core::layout::{self, old};
use git2::{Delta, DiffFindOptions, Repository};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const ID: &str = "00000000-0000-4000-8000-000000000137";
const IDENTITY: Option<(&str, &str)> = Some(("Test User", "test@example.com"));
const PHOTO: [u8; 5] = [0, 159, 146, 150, 255];

fn uuid(n: usize) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

/// An old-layout vault in `<tmp>/v`: `objects` pages, an attachment in the
/// first, a trash entry and the `.gitignore` of the old `cerbo init`.
struct OldVault {
    tmp: TempDir,
    root: PathBuf,
}

impl OldVault {
    fn new(objects: usize) -> Self {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v");
        let objects_dir = old::objects_dir(&root);
        fs::create_dir_all(&objects_dir).unwrap();
        fs::write(old::vault_file(&root), format!("id = \"{ID}\"\n")).unwrap();
        for n in 0..objects {
            let dir = objects_dir.join(uuid(n));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("page.md"), format!("# Page {n}\n\nbody {n}\n")).unwrap();
            fs::write(
                dir.join("meta.ttl"),
                format!("<cerbo:///{}> <https://schema.org/name> \"Page {n}\" .\n", uuid(n)),
            )
            .unwrap();
        }
        fs::write(objects_dir.join(uuid(0)).join("photo.bin"), PHOTO).unwrap();
        let trashed = old::trash_dir(&root).join(format!("20261205T120000Z-{}", uuid(9000)));
        fs::create_dir_all(&trashed).unwrap();
        fs::write(trashed.join("page.md"), "# Gone\n").unwrap();
        fs::write(root.join(".gitignore"), "/cerbo/\n/.cerbo/trash/\n").unwrap();
        // The local symlink tree, never committed.
        fs::create_dir_all(layout::symlink_dir(&root)).unwrap();
        Self { tmp, root }
    }

    fn cache(&self) -> PathBuf {
        self.tmp.path().join("cache")
    }

    fn migrate(&self) -> Result<GitMigrationOutcome, String> {
        migrate::migrate(&self.cache(), &self.root, || panic!("the old vault has an id"), IDENTITY)
    }

    fn repo(&self) -> Repository {
        Repository::open(&self.root).unwrap()
    }
}

/// Every path in `commit`'s tree.
fn tree_paths(repo: &Repository, commit: &git2::Commit<'_>) -> Vec<String> {
    let mut out = Vec::new();
    commit
        .tree()
        .unwrap()
        .walk(git2::TreeWalkMode::PreOrder, |dir, entry| {
            if entry.kind() == Some(git2::ObjectType::Blob) {
                out.push(format!("{dir}{}", entry.name().unwrap()));
            }
            git2::TreeWalkResult::Ok
        })
        .unwrap();
    let _ = repo;
    out
}

fn blob_text(repo: &Repository, commit: &git2::Commit<'_>, path: &str) -> String {
    let entry = commit.tree().unwrap().get_path(Path::new(path)).unwrap();
    let blob = repo.find_blob(entry.id()).unwrap();
    String::from_utf8_lossy(blob.content()).into_owned()
}

#[test]
fn no_repository_yet_gives_a_safety_commit_and_a_migration_commit() {
    let v = OldVault::new(3);
    let outcome = v.migrate().unwrap();
    let GitMigrationOutcome::Migrated { report, git } = outcome else { panic!("should migrate") };
    assert_eq!(report.objects, 3);
    assert!(git.repository_created);
    assert_eq!(git.branch, "main");
    assert_eq!(layout::detect(&v.root), layout::Layout::Flat);

    let repo = v.repo();
    assert_eq!(repo.path(), v.root.join(".git/"), "the repository is rooted at the vault root");
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.id().to_string(), git.migration_commit.clone().unwrap());
    assert_eq!(head.parent_count(), 1);
    let safety = head.parent(0).unwrap();
    assert_eq!(safety.id().to_string(), git.safety_commit.clone().unwrap());
    assert_eq!(safety.parent_count(), 0, "the repository holds exactly two commits");

    // Both commits carry the migrate trigger; the second has the spec's subject.
    assert_eq!(safety.summary().unwrap().unwrap(), SAFETY_SUBJECT);
    assert_eq!(head.summary().unwrap().unwrap(), MIGRATION_SUBJECT);
    for commit in [&safety, &head] {
        let message = commit.message().unwrap();
        assert!(message.contains("\nCerbo-Trigger: migrate\n"), "{message}");
        assert!(message.contains("Cerbo-Format: 1\n"), "{message}");
    }
    assert!(head.message().unwrap().contains("Cerbo-File: cerbo.toml created"), "{}", head.message().unwrap());

    // The safety commit is the old layout as it was: `.cerbo/`, the ignore
    // file, no symlink tree, no trash (ignored then), no progress file.
    let old_paths = tree_paths(&repo, &safety);
    let page0 = format!(".cerbo/objects/{}/page.md", uuid(0));
    assert!(old_paths.contains(&page0), "{old_paths:?}");
    assert!(old_paths.contains(&".cerbo/vault.toml".to_string()));
    assert!(old_paths.contains(&".gitignore".to_string()));
    assert!(old_paths.iter().all(|p| !p.starts_with("cerbo/") && !p.starts_with(".cerbo/trash/")), "{old_paths:?}");
    assert!(!old_paths.contains(&".cerbo/migrate.toml".to_string()));
    // Attachments are LFS pointers, with rules for the old folders.
    let photo_old = format!(".cerbo/objects/{}/photo.bin", uuid(0));
    assert!(blob_text(&repo, &safety, &photo_old).starts_with("version https://git-lfs.github.com/spec/v1"));
    assert!(blob_text(&repo, &safety, ".gitattributes").contains(".cerbo/objects/** filter=lfs"));

    // The migration commit holds the flat layout and nothing of `.cerbo/`.
    let new_paths = tree_paths(&repo, &head);
    assert!(new_paths.iter().all(|p| !p.starts_with(".cerbo/")), "{new_paths:?}");
    for path in ["cerbo.toml", "README.md", "AGENTS.md", ".gitignore", ".gitattributes"] {
        assert!(new_paths.contains(&path.to_string()), "{path} missing: {new_paths:?}");
    }
    assert!(new_paths.contains(&format!("vault/{}/page.md", uuid(0))));
    assert!(new_paths.contains(&format!("trash/20261205T120000Z-{}/page.md", uuid(9000))), "trash is committed now");
    assert!(blob_text(&repo, &head, ".gitattributes").contains("vault/** filter=lfs"));
    assert!(!blob_text(&repo, &head, ".gitattributes").contains(".cerbo/"));
    // The bytes on disk are the attachment, not its pointer.
    assert_eq!(fs::read(layout::object_dir(&v.root, &uuid(0)).join("photo.bin")).unwrap(), PHOTO);

    // Each object move is a rename.
    let mut diff = repo.diff_tree_to_tree(Some(&safety.tree().unwrap()), Some(&head.tree().unwrap()), None).unwrap();
    diff.find_similar(Some(DiffFindOptions::new().renames(true))).unwrap();
    let renames: Vec<(String, String)> = diff
        .deltas()
        .filter(|d| d.status() == Delta::Renamed)
        .map(|d| {
            (
                d.old_file().path().unwrap().to_string_lossy().into_owned(),
                d.new_file().path().unwrap().to_string_lossy().into_owned(),
            )
        })
        .collect();
    for n in 0..3 {
        for file in ["page.md", "meta.ttl"] {
            let pair = (format!(".cerbo/objects/{}/{file}", uuid(n)), format!("vault/{}/{file}", uuid(n)));
            assert!(renames.contains(&pair), "{pair:?} not a rename: {renames:?}");
        }
    }
    assert!(renames.contains(&(photo_old, format!("vault/{}/photo.bin", uuid(0)))), "{renames:?}");

    // Nothing is left to commit, and the index has no `.cerbo/` entry.
    let vault = cerbo_core::git::open(&v.root).unwrap();
    assert!(vault.status().unwrap().is_clean(), "{:?}", vault.status().unwrap());
    let index = repo.index().unwrap();
    assert!(index.iter().all(|e| !e.path.starts_with(b".cerbo/")));
}

#[test]
fn a_vault_with_its_own_repository_gets_both_commits_on_top() {
    let v = OldVault::new(2);
    // The user's own repository with the old layout already committed.
    let repo = Repository::init(&v.root).unwrap();
    let mut index = repo.index().unwrap();
    index.add_all(["*"], git2::IndexAddOption::DEFAULT, None).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let sig = git2::Signature::now("Someone", "someone@example.com").unwrap();
    let first = repo.commit(Some("HEAD"), &sig, &sig, "my notes", &tree, &[]).unwrap();
    let branch = repo.head().unwrap().shorthand().unwrap().to_string();

    let GitMigrationOutcome::Migrated { git, .. } = v.migrate().unwrap() else { panic!("should migrate") };
    assert!(!git.repository_created);
    assert_eq!(git.branch, branch);
    let repo = v.repo();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.summary().unwrap().unwrap(), MIGRATION_SUBJECT);
    // The attachment became an LFS pointer in the safety commit.
    let safety = head.parent(0).unwrap();
    assert_eq!(safety.summary().unwrap().unwrap(), SAFETY_SUBJECT);
    assert_eq!(safety.parent(0).unwrap().id(), first, "the user's history is kept");
    assert!(tree_paths(&repo, &head).iter().all(|p| !p.starts_with(".cerbo/")));
}

#[test]
fn a_failed_migration_keeps_the_safety_commit() {
    let v = OldVault::new(1);
    // A file in `.cerbo/` the migration does not know stops it before
    // anything moves, after the old state was committed.
    fs::write(old::cerbo_dir(&v.root).join("mystuff.txt"), "mine\n").unwrap();
    let err = v.migrate().unwrap_err();
    assert!(err.contains("mystuff.txt"), "{err}");
    assert_eq!(layout::detect(&v.root), layout::Layout::Old, "nothing moved");
    let repo = v.repo();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.summary().unwrap().unwrap(), SAFETY_SUBJECT);
    assert!(tree_paths(&repo, &head).contains(&".cerbo/mystuff.txt".to_string()));

    // Once the user moved the file away, a rerun commits that and migrates.
    fs::remove_file(old::cerbo_dir(&v.root).join("mystuff.txt")).unwrap();
    let GitMigrationOutcome::Migrated { git, .. } = v.migrate().unwrap() else { panic!("should migrate") };
    assert!(!git.repository_created);
    assert!(git.safety_commit.is_some());
    assert_eq!(layout::detect(&v.root), layout::Layout::Flat);
}

#[test]
fn other_files_next_to_the_vault_refuse_without_creating_a_repository() {
    let v = OldVault::new(1);
    fs::write(v.root.join("notes.txt"), "mine\n").unwrap();
    let err = v.migrate().unwrap_err();
    assert!(err.contains("notes.txt"), "{err}");
    assert!(err.contains("folder of its own"), "{err}");
    assert!(!v.root.join(".git").exists(), "no repository is created");
    assert_eq!(layout::detect(&v.root), layout::Layout::Old, "nothing moved");
}

/// A vault from before 30 Nov 2026 is refused before a repository or a
/// safety commit is made (it once got the safety commit, then failed).
#[test]
fn a_pre_uri_vault_refuses_without_creating_a_repository() {
    let v = OldVault::new(1);
    fs::write(old::cerbo_dir(&v.root).join("ontology-map.json"), "{}").unwrap();
    let err = v.migrate().unwrap_err();
    assert!(err.contains("cerbo import-vault"), "{err}");
    assert!(!v.root.join(".git").exists(), "no repository is created");
    assert_eq!(layout::detect(&v.root), layout::Layout::Old, "nothing moved");
}

#[test]
fn a_vault_inside_a_code_project_refuses_without_committing() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("project");
    fs::create_dir_all(&project).unwrap();
    let outer = Repository::init(&project).unwrap();
    let root = project.join("notes");
    fs::create_dir_all(old::objects_dir(&root).join(uuid(1))).unwrap();
    fs::write(old::vault_file(&root), format!("id = \"{ID}\"\n")).unwrap();
    fs::write(old::objects_dir(&root).join(uuid(1)).join("page.md"), "# One\n").unwrap();

    let err = migrate::migrate(&tmp.path().join("cache"), &root, || panic!("has an id"), IDENTITY).unwrap_err();
    assert!(err.contains(&project.canonicalize().unwrap().display().to_string()), "{err}");
    assert!(!root.join(".git").exists());
    assert!(outer.head().is_err(), "the outer repository gets no commit");
    assert_eq!(layout::detect(&root), layout::Layout::Old);
}

#[test]
fn a_flat_vault_has_nothing_to_migrate() {
    let v = OldVault::new(1);
    v.migrate().unwrap();
    let head = v.repo().head().unwrap().peel_to_commit().unwrap().id();
    assert_eq!(v.migrate().unwrap(), GitMigrationOutcome::NothingToMigrate);
    assert_eq!(v.repo().head().unwrap().peel_to_commit().unwrap().id(), head, "no new commit");
}

#[test]
fn finishing_an_interrupted_migration_commits_only_the_result() {
    let v = OldVault::new(2);
    // A plain `cerbo migrate` stopped right after it recorded its progress.
    fs::write(old::migrate_file(&v.root), format!("state = \"started\"\nid = \"{ID}\"\n")).unwrap();
    let GitMigrationOutcome::Migrated { report, git } = v.migrate().unwrap() else { panic!("should migrate") };
    assert!(report.resumed);
    assert!(git.safety_commit.is_none(), "a half-moved folder is not committed as the old state");
    let repo = v.repo();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.summary().unwrap().unwrap(), MIGRATION_SUBJECT);
    assert_eq!(head.parent_count(), 0);
    assert_eq!(layout::detect(&v.root), layout::Layout::Flat);
}

#[test]
fn an_ignored_cerbo_folder_is_still_in_the_safety_commit() {
    let v = OldVault::new(2);
    // The old `cerbo init` took `.cerbo/` as satisfying its trash rule.
    fs::write(v.root.join(".gitignore"), "/cerbo/\n.cerbo/\n").unwrap();
    let GitMigrationOutcome::Migrated { git, .. } = v.migrate().unwrap() else { panic!("should migrate") };
    let repo = v.repo();
    let safety = repo.find_commit(git2::Oid::from_str(&git.safety_commit.unwrap()).unwrap()).unwrap();
    let old_paths = tree_paths(&repo, &safety);
    for path in [
        ".cerbo/vault.toml".to_string(),
        format!(".cerbo/objects/{}/page.md", uuid(0)),
        format!(".cerbo/objects/{}/meta.ttl", uuid(1)),
    ] {
        assert!(old_paths.contains(&path), "{path} missing: {old_paths:?}");
    }
    let photo_old = format!(".cerbo/objects/{}/photo.bin", uuid(0));
    assert!(blob_text(&repo, &safety, &photo_old).starts_with("version https://git-lfs.github.com/spec/v1"));
    assert!(old_paths.iter().all(|p| !p.starts_with(".cerbo/trash/")), "the ignored trash stays out: {old_paths:?}");

    // The migration commit still drops every `.cerbo/` path.
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.parent(0).unwrap().id(), safety.id());
    let new_paths = tree_paths(&repo, &head);
    assert!(new_paths.iter().all(|p| !p.starts_with(".cerbo/")), "{new_paths:?}");
    assert!(new_paths.contains(&format!("vault/{}/page.md", uuid(0))));
}

#[test]
fn a_rerun_makes_a_migration_commit_that_failed_after_the_move() {
    let v = OldVault::new(2);
    // The user's repository with the old layout committed, then the files
    // moved without the migration commit (the state a migration commit that
    // failed after the move leaves behind).
    let repo = Repository::init(&v.root).unwrap();
    let mut index = repo.index().unwrap();
    index.add_all(["*"], git2::IndexAddOption::DEFAULT, None).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let sig = git2::Signature::now("Someone", "someone@example.com").unwrap();
    let first = repo.commit(Some("HEAD"), &sig, &sig, "my notes", &tree, &[]).unwrap();
    cerbo_core::layout_migration::migrate(&v.cache(), &v.root, || panic!("has an id")).unwrap();
    assert_eq!(layout::detect(&v.root), layout::Layout::Flat);

    let GitMigrationOutcome::Committed(git) = v.migrate().unwrap() else { panic!("should commit the migration") };
    assert!(!git.repository_created);
    assert!(git.safety_commit.is_none());
    let repo = v.repo();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.id().to_string(), git.migration_commit.unwrap());
    assert_eq!(head.summary().unwrap().unwrap(), MIGRATION_SUBJECT);
    assert!(head.message().unwrap().contains("\nCerbo-Trigger: migrate\n"));
    assert_eq!(head.parent(0).unwrap().id(), first);
    let new_paths = tree_paths(&repo, &head);
    assert!(new_paths.iter().all(|p| !p.starts_with(".cerbo/")), "{new_paths:?}");
    assert!(new_paths.contains(&format!("vault/{}/page.md", uuid(1))));

    // Once committed, there is nothing left to do.
    assert_eq!(v.migrate().unwrap(), GitMigrationOutcome::NothingToMigrate);
    assert_eq!(v.repo().head().unwrap().peel_to_commit().unwrap().id(), head.id());
}

#[test]
fn a_flat_vault_without_a_repository_has_nothing_to_commit() {
    let v = OldVault::new(1);
    cerbo_core::layout_migration::migrate(&v.cache(), &v.root, || panic!("has an id")).unwrap();
    assert_eq!(v.migrate().unwrap(), GitMigrationOutcome::NothingToMigrate);
    assert!(!v.root.join(".git").exists(), "no repository is created");
}
