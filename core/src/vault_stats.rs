//! What the desktop's Vault info dialog shows: where the vault is, how much
//! disk it takes, how many objects of each type it holds and, for a
//! git-backed vault, a summary of its repository.
//!
//! Everything here only reads. The git summary opens the repository with
//! libgit2 directly instead of [`crate::git::open`], which may move a
//! detached HEAD.

use crate::layout;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

/// Bytes a part of the vault takes on disk.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskUsage {
    /// Everything under the vault root, the git directory included when it
    /// lies there.
    pub total: u64,
    /// The objects folder (`vault/`).
    pub objects: u64,
    /// The trash folder (`trash/`).
    pub trash: u64,
    /// The git directory, wherever it is (a submodule's is in the outer
    /// project); 0 for a vault without git.
    pub git: u64,
    /// Files counted in `total`.
    pub files: u64,
    /// Of `objects`: page text (`page.md`).
    pub pages: u64,
    /// Of `objects`: `meta.ttl`, `annotations.ttl` and the folders themselves.
    pub metadata: u64,
    /// Of `objects`: view trees, database schemas, table CSVs and canvas boards.
    pub structured: u64,
    /// Of `objects`: every other file of an object folder (attachments).
    pub attachments: u64,
    /// Of `git`: Git LFS objects (`<git dir>/lfs`).
    pub lfs: u64,
}

/// Objects of the vault by type (`Note`, `Attachment`, …).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectCounts {
    pub by_type: BTreeMap<String, usize>,
    pub total: usize,
    /// Objects in the trash.
    pub trashed: usize,
    /// Attachments whose bytes were never downloaded from the LFS server.
    pub not_downloaded: usize,
}

/// A remote of the repository, its URL without credentials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemoteInfo {
    pub name: String,
    pub url: String,
}

/// One commit, briefly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitBrief {
    pub commit: String,
    pub subject: String,
    pub author: String,
    /// Author time, RFC 3339.
    pub date: String,
}

/// The repository of a git-backed vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitSummary {
    /// The branch HEAD is on; `None` on a detached HEAD.
    pub branch: Option<String>,
    pub remotes: Vec<RemoteInfo>,
    /// Commits reachable from HEAD.
    pub commit_count: usize,
    pub first_commit: Option<CommitBrief>,
    pub last_commit: Option<CommitBrief>,
    /// The git directory.
    pub git_dir: String,
    /// The vault is a submodule of a code project.
    pub submodule: bool,
}

/// The whole Vault info answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStats {
    pub path: String,
    pub disk: DiskUsage,
    pub objects: ObjectCounts,
    /// `None` for a vault that is not git-backed.
    pub git: Option<GitSummary>,
}

/// Gather the Vault info of the vault at `root`.
pub fn vault_stats(ctx: &crate::CerboContext, root: &Path) -> Result<VaultStats, String> {
    let git = if crate::git::is_git_backed(root) { Some(git_summary(root)?) } else { None };
    let mut disk = DiskUsage::default();
    let (total, files) = dir_usage(root);
    disk.total = total;
    disk.files = files;
    let objects = objects_usage(&layout::objects_dir(root));
    disk.objects = objects.total();
    disk.pages = objects.pages;
    disk.metadata = objects.metadata;
    disk.structured = objects.structured;
    disk.attachments = objects.attachments;
    disk.trash = dir_usage(&layout::trash_dir(root)).0;
    if let Some(g) = &git {
        disk.git = dir_usage(Path::new(&g.git_dir)).0;
        disk.lfs = dir_usage(&Path::new(&g.git_dir).join("lfs")).0;
    }
    Ok(VaultStats { path: root.to_string_lossy().into_owned(), disk, objects: object_counts(ctx, root)?, git })
}

/// Bytes on disk and file count of everything under `dir`, symbolic links
/// counted as themselves and never followed. A missing folder is empty;
/// entries that cannot be read are skipped.
pub fn dir_usage(dir: &Path) -> (u64, u64) {
    let mut bytes = 0;
    let mut files = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(path) = stack.pop() {
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        bytes += on_disk(&meta);
        if meta.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&path) {
                stack.extend(entries.flatten().map(|e| e.path()));
            }
        } else {
            files += 1;
        }
    }
    (bytes, files)
}

/// The objects folder by kind of file (design D4).
#[derive(Debug, Default, PartialEq, Eq)]
struct ObjectsUsage {
    pages: u64,
    metadata: u64,
    structured: u64,
    attachments: u64,
}

impl ObjectsUsage {
    fn total(&self) -> u64 {
        self.pages + self.metadata + self.structured + self.attachments
    }
}

/// Bytes under the objects folder `dir`, sorted by what each file is from
/// its path inside the object folder. Folders count as metadata; symbolic
/// links are never followed.
fn objects_usage(dir: &Path) -> ObjectsUsage {
    let mut usage = ObjectsUsage::default();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(path) = stack.pop() {
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        let bytes = on_disk(&meta);
        if meta.is_dir() {
            usage.metadata += bytes;
            if let Ok(entries) = std::fs::read_dir(&path) {
                stack.extend(entries.flatten().map(|e| e.path()));
            }
            continue;
        }
        let rel = path.strip_prefix(dir).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
        let parts: Vec<&str> = rel.split('/').collect();
        match parts.as_slice() {
            [_, f] if *f == layout::PAGE_FILE => usage.pages += bytes,
            [_, f] if *f == layout::META_FILE || *f == layout::ANNOTATIONS_FILE => usage.metadata += bytes,
            [_, f] if *f == layout::VIEW_FILE || *f == crate::database::SCHEMA_FILE || *f == layout::CANVAS_FILE => {
                usage.structured += bytes
            }
            [_, d, f] if *d == crate::database::TABLES_DIR && f.ends_with(".csv") => usage.structured += bytes,
            _ => usage.attachments += bytes,
        }
    }
    usage
}

#[cfg(unix)]
fn on_disk(meta: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    // Allocated blocks are what the file takes on disk; a sparse or tiny
    // file differs from its length.
    meta.blocks() * 512
}

#[cfg(not(unix))]
fn on_disk(meta: &std::fs::Metadata) -> u64 {
    meta.len()
}

fn object_counts(ctx: &crate::CerboContext, root: &Path) -> Result<ObjectCounts, String> {
    let mut counts = ObjectCounts::default();
    for object in crate::vault::list_vault_objects(ctx, root)? {
        *counts.by_type.entry(object.object_type.clone()).or_default() += 1;
        counts.total += 1;
        if object.not_downloaded {
            counts.not_downloaded += 1;
        }
    }
    counts.trashed = std::fs::read_dir(layout::trash_dir(root))
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.path().is_dir() && !crate::fsio::is_temp_name(&e.file_name().to_string_lossy()))
                .count()
        })
        .unwrap_or(0);
    Ok(counts)
}

/// The repository summary of the git-backed vault at `root`.
pub fn git_summary(root: &Path) -> Result<GitSummary, String> {
    let repo = git2::Repository::open(root).map_err(|e| e.message().to_string())?;
    let git_dir = repo.path().to_path_buf();
    let submodule = !git_dir.starts_with(root);
    let branch = match repo.head() {
        Ok(head) if head.is_branch() => Some(String::from_utf8_lossy(head.shorthand_bytes()).into_owned()),
        Ok(_) => None,
        // No commit yet: HEAD names the branch to be.
        Err(_) => repo
            .find_reference("HEAD")
            .ok()
            .and_then(|r| r.symbolic_target().ok().flatten().map(|t| t.trim_start_matches("refs/heads/").to_string())),
    };
    let mut remotes = Vec::new();
    if let Ok(names) = repo.remotes() {
        for name in names.iter().filter_map(|n| n.ok().flatten()) {
            if let Ok(remote) = repo.find_remote(name) {
                let url = crate::git::redact_credentials(&String::from_utf8_lossy(remote.url_bytes()));
                remotes.push(RemoteInfo { name: name.to_string(), url });
            }
        }
    }
    let (mut commit_count, mut first_commit, mut last_commit) = (0, None, None);
    if repo.head().is_ok() {
        let mut walk = repo.revwalk().map_err(|e| e.message().to_string())?;
        walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::TIME).map_err(|e| e.message().to_string())?;
        walk.push_head().map_err(|e| e.message().to_string())?;
        let mut oldest = None;
        for oid in walk.flatten() {
            if commit_count == 0 {
                last_commit = brief(&repo, oid);
            }
            commit_count += 1;
            oldest = Some(oid);
        }
        first_commit = oldest.and_then(|oid| brief(&repo, oid));
    }
    Ok(GitSummary {
        branch,
        remotes,
        commit_count,
        first_commit,
        last_commit,
        git_dir: git_dir.to_string_lossy().trim_end_matches(['/', '\\']).to_string(),
        submodule,
    })
}

fn brief(repo: &git2::Repository, oid: git2::Oid) -> Option<CommitBrief> {
    let commit = repo.find_commit(oid).ok()?;
    let author = commit.author();
    Some(CommitBrief {
        commit: oid.to_string(),
        subject: commit.summary_bytes().map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default(),
        author: String::from_utf8_lossy(author.name_bytes()).into_owned(),
        date: chrono::DateTime::from_timestamp(author.when().seconds(), 0).map(|d| d.to_rfc3339()).unwrap_or_default(),
    })
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn commit(repo: &git2::Repository, root: &Path, rel: &str, text: &str, subject: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new(rel)).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = git2::Signature::now("Tester", "t@example.com").unwrap();
        let parents: Vec<git2::Commit> = repo.head().ok().and_then(|h| h.peel_to_commit().ok()).into_iter().collect();
        let parents: Vec<&git2::Commit> = parents.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, subject, &tree, &parents).unwrap();
    }

    #[test]
    fn dir_usage_counts_files_and_skips_missing_folders() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("a/b")).unwrap();
        std::fs::write(tmp.path().join("a/one.txt"), vec![b'x'; 137]).unwrap();
        std::fs::write(tmp.path().join("a/b/two.txt"), b"y").unwrap();
        let (bytes, files) = dir_usage(tmp.path());
        assert_eq!(files, 2);
        assert!(bytes > 0);
        assert_eq!(dir_usage(&tmp.path().join("missing")), (0, 0));
    }

    #[test]
    fn objects_usage_sorts_files_by_kind() {
        let tmp = TempDir::new().unwrap();
        let obj = tmp.path().join("u1");
        std::fs::create_dir_all(obj.join(crate::database::TABLES_DIR)).unwrap();
        std::fs::write(obj.join(layout::PAGE_FILE), vec![b'p'; 137]).unwrap();
        std::fs::write(obj.join(layout::META_FILE), b"m").unwrap();
        std::fs::write(obj.join(crate::database::SCHEMA_FILE), b"s").unwrap();
        std::fs::write(obj.join(crate::database::TABLES_DIR).join("t.csv"), b"c").unwrap();
        std::fs::write(obj.join("photo.png"), vec![0u8; 137 * 1024]).unwrap();
        let usage = objects_usage(tmp.path());
        assert!(usage.pages > 0 && usage.metadata > 0 && usage.structured > 0);
        assert!(usage.attachments >= 137 * 1024, "the png is an attachment");
        assert!(usage.attachments > usage.pages);
        assert_eq!(usage.total(), dir_usage(tmp.path()).0);
    }

    #[test]
    fn a_canvas_board_is_structured_data() {
        let tmp = TempDir::new().unwrap();
        let obj = tmp.path().join("u1");
        std::fs::create_dir_all(&obj).unwrap();
        std::fs::write(obj.join(layout::CANVAS_FILE), vec![b'c'; 137 * 1024]).unwrap();
        let usage = objects_usage(tmp.path());
        assert!(usage.structured >= 137 * 1024, "the canvas is structured data");
        assert_eq!(usage.attachments, 0);
    }

    #[test]
    fn git_summary_counts_commits_and_hides_credentials() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let repo = git2::Repository::init(root).unwrap();
        repo.remote("origin", "https://user:secret137@forge.example/notes.git").unwrap();
        commit(&repo, root, "cerbo.toml", "a", "first");
        commit(&repo, root, "README.md", "b", "second");
        commit(&repo, root, "README.md", "c", "third");
        let summary = git_summary(root).unwrap();
        assert_eq!(summary.commit_count, 3);
        assert_eq!(summary.first_commit.unwrap().subject, "first");
        assert_eq!(summary.last_commit.unwrap().subject, "third");
        assert_eq!(summary.remotes, vec![RemoteInfo { name: "origin".into(), url: "https://forge.example/notes.git".into() }]);
        assert!(!summary.submodule);
        assert!(summary.branch.is_some());
    }

    #[test]
    fn git_summary_of_an_empty_repository() {
        let tmp = TempDir::new().unwrap();
        git2::Repository::init(tmp.path()).unwrap();
        let summary = git_summary(tmp.path()).unwrap();
        assert_eq!(summary.commit_count, 0);
        assert!(summary.first_commit.is_none() && summary.last_commit.is_none());
        assert!(summary.branch.is_some(), "an unborn HEAD still names its branch");
    }
}
