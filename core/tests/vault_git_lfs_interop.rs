//! Interop with the standard `git lfs` client (change `add-vault-git`, task
//! 5.5; spec `vault-git-lfs` "Compatible with git-lfs" and "Attachments
//! already in git history"):
//!
//! - a vault pushed by Cerbo, cloned with `git clone` + `git lfs`, checks out
//!   the same attachment bytes, and git sees no change;
//! - commits made with `git lfs` and pushed are read by Cerbo (fetch,
//!   fast-forward, smudge) with the same bytes;
//! - an attachment committed as an ordinary blob stays readable.
//!
//! Needs the `git` and `git-lfs` programs (the devshell and the package's
//! check inputs provide them). Each git command runs with a temporary HOME
//! and no system config; the LFS server is the in-process mock on 127.0.0.1.

// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

#[path = "support/mock_lfs.rs"]
mod mock_lfs;

use cerbo_core::git::{self, lfs};
use cerbo_core::{layout, object, page, CerboContext};
use git2::{Repository, Signature};
use mock_lfs::MockLfs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

const VAULT_ID: &str = "00000000-0000-4000-8000-000000000137";

fn author() -> Signature<'static> {
    Signature::now("Test User", "test@example.com").unwrap()
}

/// Runs the git CLI with a private HOME, no system config and no prompts.
struct GitCli {
    home: PathBuf,
}

impl GitCli {
    fn new(tmp: &Path, lfs_url: &str) -> GitCli {
        let home = tmp.join("home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(
            home.join(".gitconfig"),
            format!(
                "[user]\n\tname = Git User\n\temail = git@example.com\n[init]\n\tdefaultBranch = main\n[lfs]\n\turl = {lfs_url}\n"
            ),
        )
        .unwrap();
        let cli = GitCli { home };
        let version = Command::new("git-lfs").arg("version").output();
        assert!(
            version.as_ref().is_ok_and(|o| o.status.success()),
            "this test needs the git-lfs program (it is in the nix devshell and the package's check inputs)"
        );
        cli.run(tmp, &["lfs", "install", "--skip-repo"]);
        cli
    }

    fn run(&self, dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .expect("the git program runs");
        assert!(
            out.status.success(),
            "git {args:?} failed:\n{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
}

fn binary(seed: u8, n: usize) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_mul(29).wrapping_add(seed) ^ 0x80).collect()
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/")
}

fn same_bytes(a: &Path, b: &Path) {
    let (x, y) = (std::fs::read(a).unwrap(), std::fs::read(b).unwrap());
    assert!(x == y, "{} and {} differ ({} vs {} bytes)", a.display(), b.display(), x.len(), y.len());
}

#[test]
fn cerbo_and_git_lfs_read_each_others_attachments() {
    let tmp = TempDir::new().unwrap();
    let server = MockLfs::start();
    let cli = GitCli::new(tmp.path(), &server.url);

    // Cerbo: a vault with two attachments, pushed to a bare repository.
    let bare = tmp.path().join("remote.git");
    Repository::init_bare(&bare).unwrap().set_head("refs/heads/main").unwrap();
    let root = tmp.path().join("notes");
    std::fs::create_dir_all(layout::objects_dir(&root)).unwrap();
    std::fs::write(layout::config_file(&root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    let ctx = CerboContext { config_dir: root.clone(), cache_dir: tmp.path().join("cache") };
    let map = object::attachment_add_bytes(&ctx, "map.png", &binary(1, 5000)).unwrap();
    let plan = object::attachment_add_bytes(&ctx, "plan.pdf", &binary(2, 300)).unwrap();
    page::page_create(&ctx, "Trip".to_string()).unwrap();
    git::init(&root, Some(bare.to_str().unwrap()), &author()).unwrap();
    Repository::open(&root)
        .unwrap()
        .config()
        .unwrap()
        .open_level(git2::ConfigLevel::Local)
        .unwrap()
        .set_str("lfs.url", &server.url)
        .unwrap();
    git::open(&root).unwrap().push(None).unwrap();
    let map_file = object::attachment_file_path(&ctx, &map).unwrap();
    let plan_file = object::attachment_file_path(&ctx, &plan).unwrap();

    // git + git lfs: clone, same bytes, nothing modified.
    let clone = tmp.path().join("clone");
    cli.run(tmp.path(), &["clone", "-b", "main", bare.to_str().unwrap(), clone.to_str().unwrap()]);
    for file in [&map_file, &plan_file] {
        same_bytes(file, &clone.join(rel(&root, file)));
    }
    assert_eq!(cli.run(&clone, &["status", "--porcelain"]), "", "git sees Cerbo's pointers as its own");
    let listed = cli.run(&clone, &["lfs", "ls-files", "--name-only"]);
    assert!(listed.contains(&rel(&root, &map_file)) && listed.contains(&rel(&root, &plan_file)), "{listed}");

    // git + git lfs: change one attachment, add another file to an object
    // folder, and commit an attachment as an ordinary blob (a client without
    // the LFS rules); push.
    cli.run(&clone, &["lfs", "install"]);
    std::fs::write(clone.join(rel(&root, &map_file)), binary(3, 6000)).unwrap();
    let extra = format!("{}/extra.bin", rel(&root, plan_file.parent().unwrap()));
    std::fs::write(clone.join(&extra), binary(4, 2500)).unwrap();
    cli.run(&clone, &["add", "-A"]);
    cli.run(&clone, &["commit", "-q", "-m", "Edit attachments with git lfs"]);
    let scan = format!("{}/scan.pdf", rel(&root, plan_file.parent().unwrap()));
    let info_attributes = clone.join(".git/info/attributes");
    std::fs::create_dir_all(info_attributes.parent().unwrap()).unwrap();
    std::fs::write(&info_attributes, "scan.pdf -filter -diff -merge\n").unwrap();
    std::fs::write(clone.join(&scan), binary(5, 1200)).unwrap();
    cli.run(&clone, &["add", &scan]);
    cli.run(&clone, &["commit", "-q", "-m", "Scan without LFS"]);
    std::fs::remove_file(&info_attributes).unwrap();
    cli.run(&clone, &["push", "-q", "origin", "main"]);
    let head = Repository::open(&clone).unwrap();
    let tree = head.head().unwrap().peel_to_tree().unwrap();
    let blob = |p: &str| head.find_blob(tree.get_path(Path::new(p)).unwrap().id()).unwrap().content().to_vec();
    let extra_pointer = lfs::Pointer::parse(&blob(&extra)).expect("git lfs wrote a pointer Cerbo reads");
    assert!(server.object(&extra_pointer.oid).is_some(), "git lfs uploaded it");
    assert!(lfs::Pointer::parse(&blob(&scan)).is_none(), "scan.pdf is an ordinary blob");

    // Cerbo: fetch, fast-forward, smudge: the bytes git lfs committed.
    let repo = Repository::open(&root).unwrap();
    repo.find_remote("origin").unwrap().fetch(&["refs/heads/main:refs/remotes/origin/main"], None, None).unwrap();
    let target = repo.refname_to_id("refs/remotes/origin/main").unwrap();
    repo.checkout_tree(repo.find_commit(target).unwrap().as_object(), Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    repo.reference("refs/heads/main", target, true, "test fast-forward").unwrap();
    let report = git::open(&root).unwrap().smudge(None).unwrap();
    assert!(report.not_downloaded.is_empty(), "{report:?}");
    assert!(report.downloaded.contains(&extra), "{report:?}");
    for path in [rel(&root, &map_file), extra.clone(), rel(&root, &plan_file), scan.clone()] {
        same_bytes(&root.join(&path), &clone.join(&path));
    }
    assert!(git::open(&root).unwrap().status().unwrap().is_clean(), "{:?}", git::open(&root).unwrap().status());

    // Cerbo commits on top; git lfs reads that back too.
    std::fs::write(&map_file, binary(6, 7000)).unwrap();
    git::open(&root).unwrap().commit_vault_data("Edit map\n", &author()).unwrap().unwrap();
    git::open(&root).unwrap().push(None).unwrap();
    cli.run(&clone, &["pull", "-q", "--ff-only", "origin", "main"]);
    same_bytes(&map_file, &clone.join(rel(&root, &map_file)));
    same_bytes(&root.join(&scan), &clone.join(&scan));
    // Cerbo kept scan.pdf as the ordinary blob git committed (no rewrite).
    let cerbo_head = Repository::open(&root).unwrap();
    let tree = cerbo_head.head().unwrap().peel_to_tree().unwrap();
    let scan_blob = cerbo_head.find_blob(tree.get_path(Path::new(&scan)).unwrap().id()).unwrap();
    assert!(lfs::Pointer::parse(scan_blob.content()).is_none());
    // Git itself shows a plain blob under an LFS rule as modified (git lfs
    // calls it "should have been a pointer"); every other file is clean.
    let status = cli.run(&clone, &["status", "--porcelain"]);
    let others: Vec<&str> = status.lines().filter(|l| !l.ends_with(&scan)).collect();
    assert!(others.is_empty(), "{status}");
}
