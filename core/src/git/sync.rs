//! Manual sync (spec `vault-git`, "Manual sync", "Pushed history is kept",
//! "Triple-level merge of Turtle files", "Conflicts stop sync"; design D4).
//!
//! A sync fetches `origin`, merges `origin/<branch>` into the local branch and
//! pushes. It refuses to start while there are uncommitted changes. The merge
//! fast-forwards when it can; otherwise it merges the trees:
//!
//! ```text
//!  merge_trees(base, ours, theirs)          (no rename detection)
//!    │
//!    ├─ object gone on one side, edited on the other ── deleted conflict
//!    ├─ *.ttl changed on both sides ── ttl_merge ── clean, or title/property conflict
//!    ├─ tables/*.csv changed on both sides ── merge_table_csv ── clean, or text conflict
//!    ├─ canvas.json changed on both sides ── merge_canvas ── clean, or text conflict
//!    └─ other index conflicts ── text conflict (page.md gets conflict markers)
//!    │
//!  no conflicts ─► merge commit (Cerbo-Trigger: sync) ─► push (one retry) ─► done
//!  conflicts    ─► cerbo-sync.toml in the git directory; resolve / abort; the
//!                  next sync (or the last resolve) makes the merge commit
//! ```
//!
//! The sync state lives in `cerbo-sync.toml` in the git directory
//! ([`VaultRepo::git_dir`]): the head before sync started (what abort
//! restores), both merge parents and the conflicts with the blobs of each side,
//! so a restart can resume. While it exists, commit is refused. It is written
//! before a fast-forward or merge changes the first file (`updating`, with
//! every path the step touches), so a step that fails half-way is undone by
//! abort; it is removed once the branch moved. Abort goes back to the start
//! only past this sync's own merge commits, never past anyone else's commit.
//!
//! Before anything is written, every path is checked: none may name the git
//! directory or leave the vault root (a crafted remote commit), no folder on
//! the way may be a symbolic link, and no local file that is not vault data
//! (which never blocks sync) may be overwritten or removed unless it is
//! committed as it is.
//!
//! Working-tree changes go through [`VaultRepo`]'s own writer, which writes
//! only the paths that change and keeps the index in step, so files that are
//! not touched keep their stat data and a page written elsewhere in the vault
//! during a conflict stays uncommitted: the merge commit is built from the
//! index, never from the working tree. Callers keep page writes out while a
//! step runs (cerboid's write queue).
//!
//! Push is never forced: when the remote moved on, sync fetches and merges once
//! more, and a second rejection stops with an error that keeps the local
//! commits (spec "Push rejected twice").

use super::credentials::{self, Credentials};
use super::lfs::{self, BasicAuth};
use super::status::{object_uuid_of, parse_meta};
use super::{
    canonical_uuid, identity, stat_entry, AgentJournal, ConflictKind, GitError, Message, Outcome, PushReport,
    Resolution, VaultRepo, REMOTE,
};
use crate::layout;
use git2::{Oid, Repository};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The sync state file in the git directory.
pub const SYNC_STATE_FILE: &str = "cerbo-sync.toml";
const STATE_VERSION: u32 = 1;

/// One side of a merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// The local branch (this machine).
    Ours,
    /// The remote branch.
    Theirs,
}

/// A file of a conflict with the blob each side has (`None`: the file is not
/// there on that side). For a title or property conflict, `ours` and `theirs`
/// are the triple-merged file holding that side's values.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ConflictPath {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ours: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theirs: Option<String>,
}

/// A sync conflict on one object (or one vault file outside the objects).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Conflict {
    /// The object's uuid, or the path of a vault file outside the objects.
    pub object: String,
    pub kind: ConflictKind,
    /// The object's title (the edited side's for a deleted conflict).
    pub title: String,
    /// For a deleted conflict: the side that trashed or deleted the object.
    /// Taking that side trashes it; taking the other keeps the edited object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted_on: Option<Side>,
    /// For a title or property conflict: the predicates both sides changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<String>,
    pub paths: Vec<ConflictPath>,
    /// How it was resolved; `None` while it is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved: Option<Outcome>,
    /// The agent that resolved it; `None` for the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_by: Option<String>,
}

impl Conflict {
    pub fn is_open(&self) -> bool {
        self.resolved.is_none()
    }
}

/// A merge that stopped on conflicts, as kept in `cerbo-sync.toml`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SyncState {
    pub version: u32,
    pub branch: String,
    /// The local head when sync started: what abort restores.
    pub pre_sync_head: String,
    /// The first parent of the merge commit (the local head it merges into).
    pub ours: String,
    /// The second parent (the remote head being merged).
    pub theirs: String,
    pub remote_commits: usize,
    pub conflicts: Vec<Conflict>,
    /// Set while a step updates the working tree and the index (written
    /// before the first file changes): a step that failed half-way leaves it
    /// set, and only abort is then allowed, which restores `pre_sync_head`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub updating: bool,
    /// While `updating`: every path the step writes or removes, so abort can
    /// put each back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub touched: Vec<String>,
}

impl SyncState {
    /// The conflicts not resolved yet.
    pub fn open_conflicts(&self) -> Vec<&Conflict> {
        self.conflicts.iter().filter(|c| c.is_open()).collect()
    }
}

/// How the local branch got the remote's commits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeOutcome {
    /// The local branch already had every remote commit.
    UpToDate,
    /// The local branch moved to the remote head.
    FastForward,
    /// A merge commit was made.
    Merged,
}

/// The local step of a sync: what merging `origin/<branch>` (as fetched)
/// into the local branch did.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum MergeStep {
    Merged {
        branch: String,
        outcome: MergeOutcome,
        /// The local head afterwards (empty for a branch with no commit).
        head: String,
        /// Commits the merge brought in.
        remote_commits: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        merge_commit: Option<String>,
        /// Whether the local branch has commits the remote lacks.
        needs_push: bool,
        /// Attachments whose bytes could not be downloaded.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        not_downloaded: Vec<String>,
    },
    /// The merge stopped on conflicts; nothing was committed or pushed.
    Conflicts { branch: String, remote_commits: usize, conflicts: Vec<Conflict> },
}

/// What a whole sync did.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SyncReport {
    #[serde(flatten)]
    pub step: MergeStep,
    /// The push, when there was one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pushed: Option<PushReport>,
    /// Whether the push was rejected once and sync fetched and merged again.
    pub retried: bool,
}

/// How to resolve a conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Keep the local side.
    Ours,
    /// Take the remote side.
    Theirs,
    /// New text for the page (a text conflict only).
    Content(String),
}

/// What [`VaultRepo::resolve`] did.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolveReport {
    /// The conflicts just resolved.
    pub resolved: Vec<Conflict>,
    /// The conflicts still open; when none, the next sync makes the merge
    /// commit and pushes.
    pub remaining: Vec<Conflict>,
}

/// What [`VaultRepo::abort_sync`] restored.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AbortReport {
    pub branch: String,
    /// The local head, as it was before sync started.
    pub head: String,
}

/// A tree entry: blob id and file mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    id: Oid,
    mode: u32,
}

type Blobs = BTreeMap<String, Entry>;

/// An index conflict: the ancestor's, our and their entries.
type Sides = (Option<Entry>, Option<Entry>, Option<Entry>);

/// Every blob of `tree` (all paths), by path.
fn tree_entries(tree: &git2::Tree<'_>) -> Result<Blobs, GitError> {
    let mut out = BTreeMap::new();
    tree.walk(git2::TreeWalkMode::PreOrder, |dir, entry| {
        if entry.kind() == Some(git2::ObjectType::Blob)
            && let Ok(name) = entry.name()
        {
            out.insert(format!("{dir}{name}"), Entry { id: entry.id(), mode: entry.filemode() as u32 });
        }
        git2::TreeWalkResult::Ok
    })?;
    Ok(out)
}

/// The stage-0 entries of `index`, by path.
fn index_entries(index: &git2::Index) -> Blobs {
    index
        .iter()
        .filter(|e| (e.flags >> 12) & 0x3 == 0)
        .map(|e| (String::from_utf8_lossy(&e.path).into_owned(), Entry { id: e.id, mode: e.mode }))
        .collect()
}

fn parse_oid(text: &str) -> Result<Oid, GitError> {
    Oid::from_str(text).map_err(|_| GitError::Other(format!("the sync state names an invalid commit or blob: {text}")))
}

fn opt_oid(text: &Option<String>) -> Result<Option<Oid>, GitError> {
    text.as_deref().map(parse_oid).transpose()
}

fn io_err(what: &str, path: &Path, e: std::io::Error) -> GitError {
    GitError::Other(format!("cannot {what} {}: {e}", path.display()))
}

/// The head commit of the repository; `None` for a branch with no commit.
fn head_commit(repo: &Repository) -> Result<Option<Oid>, GitError> {
    match repo.head() {
        Ok(head) => Ok(Some(head.peel_to_commit()?.id())),
        Err(e) if e.code() == git2::ErrorCode::UnbornBranch => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// The number of commits reachable from `theirs` and not from `ours`.
fn count_new(repo: &Repository, theirs: Oid, ours: Option<Oid>) -> Result<usize, GitError> {
    let mut walk = repo.revwalk()?;
    walk.push(theirs)?;
    if let Some(ours) = ours {
        walk.hide(ours)?;
    }
    let mut count = 0;
    for id in walk {
        id?;
        count += 1;
    }
    Ok(count)
}

/// Whether the path component `name` names the git directory, as git itself
/// rejects it in a tree (`verify_path`): `.git` in any case, also with the
/// trailing dots and spaces or the stream suffix NTFS ignores, its 8.3 short
/// name `git~1`, and with the invisible characters HFS+ ignores.
fn is_git_dir_name(name: &str) -> bool {
    let visible: String = name
        .chars()
        .filter(|c| {
            !matches!(c, '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}')
        })
        .collect::<String>()
        .to_lowercase();
    let stem = visible.split(':').next().unwrap_or_default().trim_end_matches(['.', ' ']);
    stem == ".git" || stem == "git~1"
}

/// Refuse a tree path a sync must not write: empty, absolute, `.` or `..`
/// components, a backslash or NUL, or any component naming the git
/// directory. Such a path can only come from a crafted commit; writing it
/// would change the repository's own files (hooks, config) or files outside
/// the vault.
fn check_tree_path(path: &str) -> Result<(), GitError> {
    let bad = path.is_empty()
        || path.contains(['\\', '\0'])
        || path.split('/').any(|c| c.is_empty() || c == "." || c == ".." || is_git_dir_name(c));
    if bad {
        return Err(GitError::Other(format!(
            "the remote's commits hold a file at a path Cerbo does not write ({path:?}); nothing was changed. \
             Remove that path from the remote branch and sync again"
        )));
    }
    Ok(())
}

/// The paths [`VaultRepo::apply`] writes or removes to go from `old` to `new`.
fn changed_paths(old: &Blobs, new: &Blobs, force: &BTreeSet<String>) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = new.iter().filter(|(p, e)| old.get(*p) != Some(*e)).map(|(p, _)| p.clone()).collect();
    out.extend(old.keys().filter(|p| !new.contains_key(*p)).cloned());
    out.extend(force.iter().cloned());
    out
}

/// A sync step failed while it updated the files.
fn interrupted() -> GitError {
    GitError::Other(
        "a sync stopped while it updated the vault's files; abort it (cerbo git abort) to restore the vault \
         as it was before the sync, then sync again"
            .to_string(),
    )
}

/// Whether `commit` is a merge commit sync made (`Cerbo-Trigger: sync`).
fn is_sync_merge(commit: &git2::Commit<'_>) -> bool {
    commit.parent_count() == 2
        && String::from_utf8_lossy(commit.message_bytes()).lines().any(|l| l.trim() == "Cerbo-Trigger: sync")
}

/// The head a sync may restore on abort: `start` when it is `head` or every
/// commit after it up to `head` is a sync merge commit (one an earlier round
/// of this sync made), else `head`. So abort never drops a commit someone
/// made while the sync ran.
fn restorable_start(repo: &Repository, start: Oid, head: Oid) -> Result<Oid, GitError> {
    if start == head {
        return Ok(head);
    }
    if !repo.graph_descendant_of(head, start)? {
        return Ok(head);
    }
    // Along first parents only: a sync merge's second parent brings the
    // remote's commits, which are not this machine's to judge.
    let mut walk = repo.revwalk()?;
    walk.simplify_first_parent()?;
    walk.push(head)?;
    walk.hide(start)?;
    for id in walk {
        if !is_sync_merge(&repo.find_commit(id?)?) {
            return Ok(head);
        }
    }
    Ok(start)
}

impl VaultRepo {
    fn sync_state_path(&self) -> std::path::PathBuf {
        self.repo.path().join(SYNC_STATE_FILE)
    }

    /// The sync that stopped on conflicts, when there is one.
    pub fn sync_state(&self) -> Result<Option<SyncState>, GitError> {
        let path = self.sync_state_path();
        let raw = match std::fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io_err("read", &path, e)),
        };
        let state: SyncState = toml::from_str(&raw)
            .map_err(|e| GitError::Other(format!("the sync state {} cannot be read: {e}", path.display())))?;
        if state.version != STATE_VERSION {
            return Err(GitError::Other(format!(
                "the sync state {} was written by another version of Cerbo (format {})",
                path.display(),
                state.version
            )));
        }
        Ok(Some(state))
    }

    fn write_sync_state(&self, state: &SyncState) -> Result<(), GitError> {
        let path = self.sync_state_path();
        let text = toml::to_string(state).map_err(|e| GitError::Other(format!("cannot write the sync state: {e}")))?;
        crate::fsio::write_atomic(&path, text.as_bytes()).map_err(|e| io_err("write", &path, e))
    }

    fn clear_sync_state(&self) -> Result<(), GitError> {
        let path = self.sync_state_path();
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io_err("remove", &path, e)),
        }
    }

    /// Refuse a commit while a sync waits on conflicts.
    pub(super) fn require_no_sync(&self) -> Result<(), GitError> {
        if self.sync_state_path().exists() {
            return Err(GitError::SyncInProgress);
        }
        Ok(())
    }

    /// Whether sync may start: on the branch, with an `origin`, and no
    /// uncommitted change to vault data unless a stopped sync is resumed.
    /// Returns the head a new sync starts from (what abort restores): the
    /// stopped sync's, else the current head.
    pub fn sync_precheck(&self) -> Result<Option<Oid>, GitError> {
        self.require_on_branch()?;
        if self.remote_url()?.is_none() {
            return Err(GitError::Other(format!(
                "the vault has no remote '{REMOTE}'; set one with 'cerbo git remote URL'"
            )));
        }
        if let Some(state) = self.sync_state()? {
            if state.updating {
                return Err(interrupted());
            }
            return Ok(Some(parse_oid(&state.pre_sync_head)?));
        }
        let status = self.status()?;
        if !status.is_clean() {
            return Err(GitError::Uncommitted { objects: status.objects.len(), files: status.files.len() });
        }
        head_commit(&self.repo)
    }

    /// The local step of a sync: merge `origin/<branch>` as fetched into the
    /// local branch. Refused with uncommitted changes. A stopped sync is
    /// resumed instead: its conflicts are reported while any is open, else
    /// the merge commit is made. `start` is the head the sync started from
    /// (kept for abort; the current head when `None`). `lfs_auth` serves the
    /// attachment downloads after the merge.
    pub fn merge_remote(
        &self,
        start: Option<Oid>,
        fallback_identity: Option<(&str, &str)>,
        lfs_auth: Option<&BasicAuth>,
    ) -> Result<MergeStep, GitError> {
        let branch = self.require_on_branch()?;
        if let Some(state) = self.sync_state()? {
            return self.continue_merge(state, fallback_identity, lfs_auth);
        }
        let status = self.status()?;
        if !status.is_clean() {
            return Err(GitError::Uncommitted { objects: status.objects.len(), files: status.files.len() });
        }
        let local = head_commit(&self.repo)?;
        let remote = match self.repo.refname_to_id(&format!("refs/remotes/{REMOTE}/{branch}")) {
            Ok(id) => Some(id),
            Err(e) if e.code() == git2::ErrorCode::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        // Nothing to merge: still retry the attachments an earlier sync or
        // clone could not download, so the next successful sync fetches them
        // even when the remote has no new commit.
        let up_to_date = |needs_push: bool| -> Result<MergeStep, GitError> {
            let smudge = self.smudge(lfs_auth)?;
            Ok(MergeStep::Merged {
                branch: branch.clone(),
                outcome: MergeOutcome::UpToDate,
                head: local.map(|l| l.to_string()).unwrap_or_default(),
                remote_commits: 0,
                merge_commit: None,
                needs_push,
                not_downloaded: smudge.not_downloaded,
            })
        };
        let Some(remote) = remote else {
            // The remote has no such branch yet: the first push makes it.
            return up_to_date(local.is_some());
        };
        match local {
            Some(l) if l == remote => up_to_date(false),
            Some(l) if self.repo.graph_descendant_of(l, remote)? => up_to_date(true),
            Some(l) if !self.repo.graph_descendant_of(remote, l)? => {
                // A start the caller took earlier (the CLI, before its fetch)
                // counts only while nothing but this sync's own merge commits
                // came after it; abort must never drop someone's commit.
                let start = match start {
                    Some(start) => restorable_start(&self.repo, start, l)?,
                    None => l,
                };
                self.merge(&branch, l, remote, start, fallback_identity, lfs_auth)
            }
            _ => self.fast_forward(&branch, local, remote, lfs_auth),
        }
    }

    /// Move the local branch (and the working tree) to the remote head.
    fn fast_forward(
        &self,
        branch: &str,
        local: Option<Oid>,
        remote: Oid,
        lfs_auth: Option<&BasicAuth>,
    ) -> Result<MergeStep, GitError> {
        let remote_commits = count_new(&self.repo, remote, local)?;
        let target = tree_entries(&self.repo.find_commit(remote)?.tree()?)?;
        let current = index_entries(&self.repo.index()?);
        let none = BTreeSet::new();
        self.check_update(&current, &target, &none)?;
        // Recorded before the first file changes: a step that fails half-way
        // can be aborted back to `local`.
        let local_text = local.map(|l| l.to_string()).unwrap_or_default();
        self.write_sync_state(&SyncState {
            version: STATE_VERSION,
            branch: branch.to_string(),
            pre_sync_head: local_text.clone(),
            ours: local_text,
            theirs: remote.to_string(),
            remote_commits,
            conflicts: Vec::new(),
            updating: true,
            touched: changed_paths(&current, &target, &none).into_iter().collect(),
        })?;
        self.apply(&current, &target, &none)?;
        self.repo.reference(&format!("refs/heads/{branch}"), remote, true, "cerbo: sync (fast-forward)")?;
        self.clear_sync_state()?;
        let smudge = self.smudge(lfs_auth)?;
        Ok(MergeStep::Merged {
            branch: branch.to_string(),
            outcome: MergeOutcome::FastForward,
            head: remote.to_string(),
            remote_commits,
            merge_commit: None,
            needs_push: false,
            not_downloaded: smudge.not_downloaded,
        })
    }

    /// Merge `theirs` into the local head `ours` (design D4).
    fn merge(
        &self,
        branch: &str,
        ours: Oid,
        theirs: Oid,
        start: Oid,
        fallback_identity: Option<(&str, &str)>,
        lfs_auth: Option<&BasicAuth>,
    ) -> Result<MergeStep, GitError> {
        let repo = &self.repo;
        // No identity fails before anything changes.
        let author = identity(&repo.config()?, fallback_identity)?;
        let remote_commits = count_new(repo, theirs, Some(ours))?;
        let ours_tree = repo.find_commit(ours)?.tree()?;
        let theirs_tree = repo.find_commit(theirs)?.tree()?;
        let base_tree = match repo.merge_base(ours, theirs) {
            Ok(base) => repo.find_commit(base)?.tree()?,
            Err(e) if e.code() == git2::ErrorCode::NotFound => repo.find_tree(repo.treebuilder(None)?.write()?)?,
            Err(e) => return Err(e.into()),
        };
        let mut options = git2::MergeOptions::new();
        // A trashed page is a deletion plus an addition under `trash/`;
        // rename detection would carry the other side's edit into the trash
        // silently instead of reporting a deleted-on-one-side conflict.
        options.find_renames(false);
        let merged = repo.merge_trees(&base_tree, &ours_tree, &theirs_tree, Some(&options))?;

        let base = tree_entries(&base_tree)?;
        let mine = tree_entries(&ours_tree)?;
        let other = tree_entries(&theirs_tree)?;
        let mut result = index_entries(&merged);
        let mut git_conflicts: BTreeMap<String, Sides> = BTreeMap::new();
        for conflict in merged.conflicts()? {
            let conflict = conflict?;
            let entry = |e: &Option<git2::IndexEntry>| e.as_ref().map(|e| Entry { id: e.id, mode: e.mode });
            let path = [&conflict.our, &conflict.their, &conflict.ancestor]
                .into_iter()
                .flatten()
                .map(|e| String::from_utf8_lossy(&e.path).into_owned())
                .next()
                .unwrap_or_default();
            git_conflicts.insert(path, (entry(&conflict.ancestor), entry(&conflict.our), entry(&conflict.their)));
        }
        let mut conflicts: Vec<Conflict> = Vec::new();
        let set = |result: &mut Blobs, path: &str, entry: Option<Entry>| match entry {
            Some(e) => {
                result.insert(path.to_string(), e);
            }
            None => {
                result.remove(path);
            }
        };
        let oid_text = |e: Option<&Entry>| e.map(|e| e.id.to_string());

        // 1. Objects gone on one side and edited on the other.
        let uuids: BTreeSet<String> =
            base.keys().chain(mine.keys()).chain(other.keys()).filter_map(|p| object_uuid_of(p)).collect();
        let mut handled: BTreeSet<String> = BTreeSet::new();
        for uuid in &uuids {
            let live_dir = format!("{}/{uuid}/", layout::OBJECTS_DIR);
            let live = |side: &Blobs| -> BTreeMap<String, Oid> {
                side.iter().filter_map(|(p, e)| p.strip_prefix(&live_dir).map(|n| (n.to_string(), e.id))).collect()
            };
            let (b, o, t) = (live(&base), live(&mine), live(&other));
            if b.is_empty() {
                continue;
            }
            let deleted_on = if o.is_empty() && !t.is_empty() && t != b {
                Side::Ours
            } else if t.is_empty() && !o.is_empty() && o != b {
                Side::Theirs
            } else {
                continue;
            };
            let paths: BTreeSet<String> = base
                .keys()
                .chain(mine.keys())
                .chain(other.keys())
                .filter(|p| object_uuid_of(p).as_deref() == Some(uuid.as_str()))
                .cloned()
                .collect();
            // Until it is resolved, the object stays as this machine has it.
            for path in &paths {
                set(&mut result, path, mine.get(path).copied());
                git_conflicts.remove(path);
            }
            let edited = if deleted_on == Side::Ours { &other } else { &mine };
            conflicts.push(Conflict {
                object: uuid.clone(),
                kind: ConflictKind::Deleted,
                title: self.title_in(uuid, &[edited, &base])?,
                deleted_on: Some(deleted_on),
                properties: Vec::new(),
                paths: paths
                    .iter()
                    .map(|p| ConflictPath {
                        path: p.clone(),
                        base: oid_text(base.get(p)),
                        ours: oid_text(mine.get(p)),
                        theirs: oid_text(other.get(p)),
                    })
                    .collect(),
                resolved: None,
                resolved_by: None,
            });
            handled.insert(uuid.clone());
        }

        // 2. Turtle files changed on both sides: merged as triples.
        let ttl_paths: BTreeSet<String> =
            mine.keys().chain(other.keys()).filter(|p| p.ends_with(".ttl")).cloned().collect();
        for path in ttl_paths {
            let object = object_uuid_of(&path);
            if object.as_ref().is_some_and(|u| handled.contains(u)) {
                continue;
            }
            let (b, o, t) = (base.get(&path), mine.get(&path), other.get(&path));
            let (Some(o), Some(t)) = (o, t) else { continue };
            if o.id == t.id || b.is_some_and(|b| b.id == o.id || b.id == t.id) {
                continue;
            }
            let text = |id: Oid| -> Result<Option<String>, GitError> {
                Ok(String::from_utf8(repo.find_blob(id)?.content().to_vec()).ok())
            };
            let base_text = match b {
                Some(b) => match text(b.id)? {
                    Some(t) => Some(t),
                    None => continue,
                },
                None => None,
            };
            let (Some(ours_text), Some(theirs_text)) = (text(o.id)?, text(t.id)?) else { continue };
            // A file that is not valid Turtle stays a text conflict.
            let Ok(ttl) = super::ttl_merge(base_text.as_deref(), &ours_text, &theirs_text) else { continue };
            let merged_blob = repo.blob(ttl.text.as_bytes())?;
            result.insert(path.clone(), Entry { id: merged_blob, mode: o.mode });
            git_conflicts.remove(&path);
            if ttl.is_clean() {
                continue;
            }
            // The other choice: the same merge holding the remote's values.
            let theirs_merge = super::ttl_merge(base_text.as_deref(), &theirs_text, &ours_text)
                .map_err(|e| GitError::Other(format!("cannot merge {path}: {e}")))?;
            let theirs_blob = repo.blob(theirs_merge.text.as_bytes())?;
            let is_title = ttl.conflicts.iter().any(|c| c.kind == ConflictKind::Title);
            let properties: Vec<String> = ttl.conflicts.iter().map(|c| c.predicate.clone()).collect();
            let object = object.unwrap_or_else(|| path.clone());
            let cpath = ConflictPath {
                path: path.clone(),
                base: oid_text(b),
                ours: Some(merged_blob.to_string()),
                theirs: Some(theirs_blob.to_string()),
            };
            match conflicts
                .iter_mut()
                .find(|c| c.object == object && matches!(c.kind, ConflictKind::Title | ConflictKind::Property))
            {
                Some(existing) => {
                    if is_title {
                        existing.kind = ConflictKind::Title;
                    }
                    existing.properties.extend(properties);
                    existing.paths.push(cpath);
                }
                None => conflicts.push(Conflict {
                    title: self.title_in(&object, &[&mine, &other, &base])?,
                    object,
                    kind: if is_title { ConflictKind::Title } else { ConflictKind::Property },
                    deleted_on: None,
                    properties,
                    paths: vec![cpath],
                    resolved: None,
                    resolved_by: None,
                }),
            }
        }

        // 2b. Database tables changed on both sides: merged by row id and cell
        // (spec `database-editing`, "Tables merge by row in sync"). Canvases
        // likewise by node and edge id and field (spec `canvas-object`,
        // "Canvases merge by card in sync"). What cannot be merged cleanly
        // stays a text conflict below.
        let structural_paths: BTreeSet<String> = mine
            .keys()
            .chain(other.keys())
            .filter(|p| layout::is_database_table_path(p) || crate::canvas_merge::is_canvas_path(p))
            .cloned()
            .collect();
        for path in structural_paths {
            if object_uuid_of(&path).is_some_and(|u| handled.contains(&u)) {
                continue;
            }
            let (b, o, t) = (base.get(&path), mine.get(&path), other.get(&path));
            let (Some(o), Some(t)) = (o, t) else { continue };
            if o.id == t.id || b.is_some_and(|b| b.id == o.id || b.id == t.id) {
                continue;
            }
            let text = |id: Oid| -> Result<Option<String>, GitError> {
                Ok(String::from_utf8(repo.find_blob(id)?.content().to_vec()).ok())
            };
            let base_text = match b {
                Some(b) => match text(b.id)? {
                    Some(t) => Some(t),
                    None => continue,
                },
                None => None,
            };
            let (Some(ours_text), Some(theirs_text)) = (text(o.id)?, text(t.id)?) else { continue };
            let merged = if layout::is_database_table_path(&path) {
                crate::database::merge_table_csv(base_text.as_deref(), &ours_text, &theirs_text)
            } else {
                crate::canvas_merge::merge_canvas(base_text.as_deref(), &ours_text, &theirs_text)
            };
            let Some(merged) = merged else { continue };
            let merged_blob = repo.blob(merged.as_bytes())?;
            result.insert(path.clone(), Entry { id: merged_blob, mode: o.mode });
            git_conflicts.remove(&path);
        }

        // 3. Every other conflict is a text conflict. Until it is resolved
        // the index keeps this machine's version and a text file shows the
        // conflict markers.
        let mut markers: Vec<(String, Vec<u8>)> = Vec::new();
        for (path, (a, o, t)) in std::mem::take(&mut git_conflicts) {
            set(&mut result, &path, o);
            if let (Some(o), Some(t)) = (o, t)
                && !layout::is_lfs_path(&path)
                && let Some(text) = self.conflict_markers(a.map(|a| a.id), o.id, t.id)?
            {
                markers.push((path.clone(), text));
            }
            let object = object_uuid_of(&path).unwrap_or_else(|| path.clone());
            let cpath = ConflictPath { path: path.clone(), base: oid_text(a.as_ref()), ours: oid_text(o.as_ref()), theirs: oid_text(t.as_ref()) };
            match conflicts.iter_mut().find(|c| c.object == object && c.kind == ConflictKind::Text) {
                Some(existing) => existing.paths.push(cpath),
                None => conflicts.push(Conflict {
                    title: self.title_in(&object, &[&mine, &other, &base])?,
                    object,
                    kind: ConflictKind::Text,
                    deleted_on: None,
                    properties: Vec::new(),
                    paths: vec![cpath],
                    resolved: None,
                    resolved_by: None,
                }),
            }
        }

        // 4. Bring the working tree and the index to the merge result. The
        // sync state is written first, so a step that fails half-way can be
        // aborted back to `start`.
        let current = index_entries(&repo.index()?);
        let none = BTreeSet::new();
        self.check_update(&current, &result, &none)?;
        for (path, _) in &markers {
            self.check_write_path(path)?;
        }
        let mut touched = changed_paths(&current, &result, &none);
        touched.extend(markers.iter().map(|(p, _)| p.clone()));
        conflicts.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.object.cmp(&b.object)));
        let mut state = SyncState {
            version: STATE_VERSION,
            branch: branch.to_string(),
            pre_sync_head: start.to_string(),
            ours: ours.to_string(),
            theirs: theirs.to_string(),
            remote_commits,
            conflicts: conflicts.clone(),
            updating: true,
            touched: touched.into_iter().collect(),
        };
        self.write_sync_state(&state)?;
        self.apply(&current, &result, &none)?;
        for (path, text) in &markers {
            let abs = self.root.join(path);
            crate::fsio::write_atomic(&abs, text).map_err(|e| io_err("write", &abs, e))?;
        }

        if !conflicts.is_empty() {
            state.updating = false;
            state.touched = Vec::new();
            self.write_sync_state(&state)?;
            return Ok(MergeStep::Conflicts { branch: branch.to_string(), remote_commits, conflicts });
        }

        let tree = self.repo.find_tree(self.write_tree(&result)?)?;
        let commit = self.commit_merge(branch, ours, theirs, remote_commits, &tree, &[], &author)?;
        self.clear_sync_state()?;
        let smudge = self.smudge(lfs_auth)?;
        Ok(MergeStep::Merged {
            branch: branch.to_string(),
            outcome: MergeOutcome::Merged,
            head: commit.to_string(),
            remote_commits,
            merge_commit: Some(commit.to_string()),
            needs_push: true,
            not_downloaded: smudge.not_downloaded,
        })
    }

    /// Resume a stopped sync: its conflicts while any is open, else the
    /// merge commit from the index (resolutions included; a page written
    /// meanwhile stays uncommitted).
    fn continue_merge(
        &self,
        state: SyncState,
        fallback_identity: Option<(&str, &str)>,
        lfs_auth: Option<&BasicAuth>,
    ) -> Result<MergeStep, GitError> {
        if state.updating {
            return Err(interrupted());
        }
        if !state.open_conflicts().is_empty() {
            return Ok(MergeStep::Conflicts {
                branch: state.branch.clone(),
                remote_commits: state.remote_commits,
                conflicts: state.conflicts,
            });
        }
        let ours = parse_oid(&state.ours)?;
        let theirs = parse_oid(&state.theirs)?;
        if head_commit(&self.repo)? != Some(ours) {
            return Err(GitError::Other(
                "the branch moved while the sync waited on its conflicts; abort the sync (cerbo git abort) and sync again"
                    .to_string(),
            ));
        }
        let author = identity(&self.repo.config()?, fallback_identity)?;
        let index = self.repo.index()?;
        let tree = self.repo.find_tree(self.write_tree(&index_entries(&index))?)?;
        let resolved: Vec<Resolution> = state
            .conflicts
            .iter()
            .map(|c| Resolution {
                uuid: c.object.clone(),
                kind: c.kind,
                outcome: c.resolved.unwrap_or(Outcome::Ours),
                agent: c.resolved_by.clone(),
            })
            .collect();
        let commit = self.commit_merge(&state.branch, ours, theirs, state.remote_commits, &tree, &resolved, &author)?;
        self.clear_sync_state()?;
        let smudge = self.smudge(lfs_auth)?;
        Ok(MergeStep::Merged {
            branch: state.branch,
            outcome: MergeOutcome::Merged,
            head: commit.to_string(),
            remote_commits: state.remote_commits,
            merge_commit: Some(commit.to_string()),
            needs_push: true,
            not_downloaded: smudge.not_downloaded,
        })
    }

    /// Make the merge commit of `tree` on `branch` with parents `ours` and
    /// `theirs`, in the commit message format (spec "Merge commit message").
    #[allow(clippy::too_many_arguments)]
    fn commit_merge(
        &self,
        branch: &str,
        ours: Oid,
        theirs: Oid,
        remote_commits: usize,
        tree: &git2::Tree<'_>,
        resolved: &[Resolution],
        author: &git2::Signature<'_>,
    ) -> Result<Oid, GitError> {
        let ours_commit = self.repo.find_commit(ours)?;
        let theirs_commit = self.repo.find_commit(theirs)?;
        let (objects, files) = self.tree_changes(Some(&ours_commit.tree()?), tree)?;
        let message = Message::merge(remote_commits, branch, &objects, &files, resolved, &AgentJournal::new(), None);
        Ok(self.repo.commit(Some("HEAD"), author, author, &message.render(), tree, &[&ours_commit, &theirs_commit])?)
    }

    /// The text of a conflicted file with conflict markers, when all sides
    /// are text.
    fn conflict_markers(&self, base: Option<Oid>, ours: Oid, theirs: Oid) -> Result<Option<Vec<u8>>, GitError> {
        let read = |id: Oid| -> Result<Vec<u8>, GitError> { Ok(self.repo.find_blob(id)?.content().to_vec()) };
        let (b, o, t) = (base.map(read).transpose()?.unwrap_or_default(), read(ours)?, read(theirs)?);
        if [&b, &o, &t].iter().any(|bytes| std::str::from_utf8(bytes).is_err()) {
            return Ok(None);
        }
        let mut bi = git2::MergeFileInput::new();
        bi.content(&b);
        let mut oi = git2::MergeFileInput::new();
        oi.content(&o);
        let mut ti = git2::MergeFileInput::new();
        ti.content(&t);
        let mut opts = git2::MergeFileOptions::new();
        opts.ancestor_label("base").our_label("local").their_label("remote");
        let merged = git2::merge_file(&bi, &oi, &ti, Some(&mut opts))?;
        Ok(Some(merged.content().to_vec()))
    }

    /// The title of the object `object` in the first of `sides` that has a
    /// readable one (the live folder first), else `object` itself.
    fn title_in(&self, object: &str, sides: &[&Blobs]) -> Result<String, GitError> {
        let live = format!("{}/{object}/{}", layout::OBJECTS_DIR, layout::META_FILE);
        for side in sides {
            let metas = side
                .iter()
                .filter(|(p, _)| p.ends_with(&format!("/{}", layout::META_FILE)))
                .filter(|(p, _)| object_uuid_of(p).as_deref() == Some(object));
            let mut candidates: Vec<(&String, &Entry)> = metas.collect();
            candidates.sort_by_key(|(p, _)| **p != live);
            for (_, entry) in candidates {
                if let Some(meta) = parse_meta(self.repo.find_blob(entry.id)?.content(), object)
                    && !meta.title.is_empty()
                {
                    return Ok(meta.title);
                }
            }
        }
        Ok(object.to_string())
    }

    /// A tree holding exactly `blobs`.
    fn write_tree(&self, blobs: &Blobs) -> Result<Oid, GitError> {
        let mut index = git2::Index::new()?;
        for (path, entry) in blobs {
            let mut e = super::blob_entry(path, 0);
            e.id = entry.id;
            e.mode = entry.mode;
            index.add(&e)?;
        }
        Ok(index.write_tree_to(&self.repo)?)
    }

    /// Bring the working tree and the index from the entries `old` to `new`:
    /// write each path whose entry changes (or is in `force`), remove each
    /// path `new` lacks. Other files are not touched.
    /// Every path is checked first ([`check_tree_path`], and no folder on
    /// the way is a symbolic link), so a refused path changes nothing.
    fn apply(&self, old: &Blobs, new: &Blobs, force: &BTreeSet<String>) -> Result<(), GitError> {
        for path in changed_paths(old, new, force) {
            self.check_write_path(&path)?;
        }
        let mut index = self.repo.index()?;
        for (path, entry) in new {
            if old.get(path) != Some(entry) || force.contains(path) {
                self.write_path(&mut index, path, Some(*entry))?;
            }
        }
        for path in old.keys().chain(force.iter()) {
            if !new.contains_key(path) {
                self.write_path(&mut index, path, None)?;
            }
        }
        index.write()?;
        Ok(())
    }

    /// Refuse to write `path` unless it is a safe tree path whose folders
    /// under the vault root are real folders, not symbolic links (a write
    /// through one could land outside the vault or in the git directory).
    fn check_write_path(&self, path: &str) -> Result<(), GitError> {
        check_tree_path(path)?;
        let mut dir = self.root.clone();
        let parts: Vec<&str> = path.split('/').collect();
        for part in &parts[..parts.len() - 1] {
            dir.push(part);
            match std::fs::symlink_metadata(&dir) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    return Err(GitError::Other(format!(
                        "sync would write {path} through the symbolic link {}; nothing was changed. \
                         Remove the link and sync again",
                        dir.display()
                    )));
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(io_err("read", &dir, e)),
            }
        }
        Ok(())
    }

    /// Before a fast-forward or merge changes anything: every path it would
    /// write is one sync may write, and no local file that is not vault data
    /// (so it never blocks sync) would be lost: one that is not tracked, or
    /// has edits not committed, at a path the update writes or removes
    /// refuses the sync, naming the files (as git's "would be overwritten").
    fn check_update(&self, old: &Blobs, new: &Blobs, force: &BTreeSet<String>) -> Result<(), GitError> {
        let mut at_risk = Vec::new();
        for path in changed_paths(old, new, force) {
            self.check_write_path(&path)?;
            if layout::is_vault_data(&path) {
                continue;
            }
            let abs = self.root.join(&path);
            let on_disk = match std::fs::symlink_metadata(&abs) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    let target = std::fs::read_link(&abs).map_err(|e| io_err("read", &abs, e))?;
                    Some(Oid::hash_object(git2::ObjectType::Blob, target.as_os_str().as_encoded_bytes())?)
                }
                Ok(meta) if meta.is_file() => Some(Oid::hash_file(git2::ObjectType::Blob, &abs)?),
                // A folder where a file goes: something local is in the way.
                Ok(_) => {
                    at_risk.push(path);
                    continue;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(io_err("read", &abs, e)),
            };
            let Some(on_disk) = on_disk else { continue };
            let expected = old.get(&path).or_else(|| new.get(&path)).map(|e| e.id);
            if expected != Some(on_disk) {
                at_risk.push(path);
            }
        }
        if at_risk.is_empty() {
            return Ok(());
        }
        Err(GitError::Other(format!(
            "sync would overwrite or remove local files that are not committed: {}; nothing was changed. \
             Move them away (or commit them with git) and sync again",
            at_risk.join(", ")
        )))
    }

    /// Write the blob `entry` at `path` (an attachment's bytes from the local
    /// LFS store when it has them, else its pointer for the smudge after) and
    /// stage it with the file's stat data; `None` removes the file and its
    /// index entry, and the folders it leaves empty.
    fn write_path(&self, index: &mut git2::Index, path: &str, entry: Option<Entry>) -> Result<(), GitError> {
        self.check_write_path(path)?;
        let abs = self.root.join(path);
        let Some(entry) = entry else {
            match std::fs::remove_file(&abs) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(io_err("remove", &abs, e)),
            }
            let mut dir = abs.parent();
            while let Some(d) = dir {
                if d == self.root || d.parent() == Some(self.root.as_path()) || std::fs::remove_dir(d).is_err() {
                    break;
                }
                dir = d.parent();
            }
            if index.get_path(Path::new(path), 0).is_some() {
                index.remove_path(Path::new(path))?;
            }
            return Ok(());
        };
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent).map_err(|e| io_err("create", parent, e))?;
        }
        let blob = self.repo.find_blob(entry.id)?;
        let stored = if layout::is_lfs_path(path) {
            lfs::Pointer::parse(blob.content())
                .map(|p| lfs::object_path(self.repo.path(), &p.oid))
                .filter(|p| p.is_file())
        } else {
            None
        };
        match stored {
            Some(stored) => {
                crate::fsio::copy_atomic(&stored, &abs).map_err(|e| io_err("write", &abs, e))?;
            }
            None => crate::fsio::write_atomic(&abs, blob.content()).map_err(|e| io_err("write", &abs, e))?,
        }
        let meta = std::fs::metadata(&abs).map_err(|e| io_err("read", &abs, e))?;
        let mut e = stat_entry(path, &meta);
        e.id = entry.id;
        e.mode = entry.mode;
        index.add(&e)?;
        Ok(())
    }

    /// Resolve the open conflicts of `object` (a uuid, or a file's path):
    /// all of them, or only the one of `kind` (spec "Conflicts stop sync").
    /// `by` names the agent that resolved it; `None` for the user. Content
    /// resolves only a text conflict. The merge commit is made by the next
    /// sync once no conflict is open.
    pub fn resolve(
        &self,
        object: &str,
        kind: Option<ConflictKind>,
        choice: &Choice,
        by: Option<&str>,
    ) -> Result<ResolveReport, GitError> {
        let mut state = self.sync_state()?.ok_or(GitError::NoSyncInProgress)?;
        if state.updating {
            return Err(interrupted());
        }
        let picked = pick_conflicts(&state, object, kind, choice)?;
        let mut index = self.repo.index()?;
        for &i in &picked {
            let conflict = &state.conflicts[i];
            match choice {
                Choice::Ours | Choice::Theirs => {
                    for p in &conflict.paths {
                        let side = if *choice == Choice::Ours { &p.ours } else { &p.theirs };
                        let entry = self.side_entry(&p.path, opt_oid(side)?)?;
                        self.write_path(&mut index, &p.path, entry)?;
                    }
                }
                Choice::Content(text) => {
                    let target = content_target(conflict)?;
                    for p in &conflict.paths {
                        if p.path == target.path {
                            let id = self.repo.blob(text.as_bytes())?;
                            let mode = self.side_entry(&p.path, opt_oid(&p.ours)?)?.map(|e| e.mode).unwrap_or(0o100644);
                            self.write_path(&mut index, &p.path, Some(Entry { id, mode }))?;
                        } else {
                            let entry = self.side_entry(&p.path, opt_oid(&p.ours)?)?;
                            self.write_path(&mut index, &p.path, entry)?;
                        }
                    }
                }
            }
        }
        index.write()?;
        let outcome = match choice {
            Choice::Ours => Outcome::Ours,
            Choice::Theirs => Outcome::Theirs,
            Choice::Content(_) => Outcome::Edited,
        };
        let mut resolved = Vec::new();
        for &i in &picked {
            let conflict = &mut state.conflicts[i];
            conflict.resolved = Some(outcome);
            conflict.resolved_by = by.map(str::to_string);
            resolved.push(conflict.clone());
        }
        self.write_sync_state(&state)?;
        let remaining = state.open_conflicts().into_iter().cloned().collect();
        Ok(ResolveReport { resolved, remaining })
    }

    /// The entry for `path` holding the blob `id`, with the mode the merge
    /// parents give the path.
    fn side_entry(&self, path: &str, id: Option<Oid>) -> Result<Option<Entry>, GitError> {
        let Some(id) = id else { return Ok(None) };
        let mode = self
            .repo
            .index()?
            .get_path(Path::new(path), 0)
            .map(|e| e.mode)
            .filter(|m| *m != 0)
            .unwrap_or(0o100644);
        Ok(Some(Entry { id, mode }))
    }

    /// Abort a sync that stopped on conflicts: the working tree, the index
    /// and the local branch go back to how they were before sync started
    /// (spec "Abort"). A page written meanwhile that the merge did not touch
    /// keeps its text.
    pub fn abort_sync(&self) -> Result<AbortReport, GitError> {
        let state = self.sync_state()?.ok_or(GitError::NoSyncInProgress)?;
        let refname = format!("refs/heads/{}", state.branch);
        let branch_head = self.repo.refname_to_id(&refname).ok();
        // An empty start: the branch had no commit (an interrupted first
        // fast-forward).
        let start = opt_oid(&Some(state.pre_sync_head.clone()).filter(|s| !s.is_empty()))?;
        // Only commits sync itself made and never pushed are dropped: a start
        // with any other commit after it is not gone back to.
        let start = match (start, branch_head) {
            (Some(start), Some(head)) => Some(restorable_start(&self.repo, start, head)?),
            (start, _) => start,
        };
        let target = match start {
            Some(start) => tree_entries(&self.repo.find_commit(start)?.tree()?)?,
            None => Blobs::new(),
        };
        let current = index_entries(&self.repo.index()?);
        // Conflicted files may hold conflict markers or a resolution; a step
        // that failed half-way may have changed any path it touched.
        let force: BTreeSet<String> = state
            .conflicts
            .iter()
            .flat_map(|c| c.paths.iter().map(|p| p.path.clone()))
            .chain(state.touched.iter().cloned())
            .collect();
        self.apply(&current, &target, &force)?;
        match (start, branch_head) {
            (Some(start), head) if head != Some(start) => {
                self.repo.reference(&refname, start, true, "cerbo: abort sync")?;
            }
            (None, Some(_)) => self.repo.find_reference(&refname)?.delete()?,
            _ => {}
        }
        self.clear_sync_state()?;
        Ok(AbortReport { branch: state.branch, head: start.map(|s| s.to_string()).unwrap_or_default() })
    }
}

/// The open conflicts of `object` (a uuid, or a file's path) that a
/// resolution with `choice` resolves: all of them, or only the one of
/// `kind`; new content resolves only text conflicts, and each of those must
/// have a text file to take it. Checked before anything is written.
fn pick_conflicts(
    state: &SyncState,
    object: &str,
    kind: Option<ConflictKind>,
    choice: &Choice,
) -> Result<Vec<usize>, GitError> {
    let wanted = canonical_uuid(object).unwrap_or_else(|| object.trim().to_string());
    let mut picked: Vec<usize> = state
        .conflicts
        .iter()
        .enumerate()
        .filter(|(_, c)| c.is_open() && c.object == wanted && kind.is_none_or(|k| c.kind == k))
        .map(|(i, _)| i)
        .collect();
    if picked.is_empty() {
        let open: Vec<String> =
            state.open_conflicts().iter().map(|c| format!("{} ({}, {})", c.object, c.title, c.kind.as_str())).collect();
        return Err(GitError::Other(format!(
            "no open conflict on {wanted}{}; open conflicts: {}",
            kind.map(|k| format!(" of kind {}", k.as_str())).unwrap_or_default(),
            if open.is_empty() { "none".to_string() } else { open.join(", ") }
        )));
    }
    if matches!(choice, Choice::Content(_)) {
        picked.retain(|&i| state.conflicts[i].kind == ConflictKind::Text);
        if picked.is_empty() {
            return Err(GitError::Other(
                "new content resolves only a text conflict; resolve this conflict with ours or theirs".to_string(),
            ));
        }
        for &i in &picked {
            content_target(&state.conflicts[i])?;
        }
    }
    Ok(picked)
}

/// The file new content replaces in a text conflict: the page text, or the
/// conflict's only file. Never an attachment: only its LFS pointer is ever
/// committed, so it takes one side, never new content.
fn content_target(conflict: &Conflict) -> Result<&ConflictPath, GitError> {
    let target = conflict
        .paths
        .iter()
        .find(|p| p.path.ends_with(&format!("/{}", layout::PAGE_FILE)))
        .or(if conflict.paths.len() == 1 { conflict.paths.first() } else { None })
        .ok_or_else(|| {
            GitError::Other(format!(
                "the conflict on {} has several files and no page text; resolve it with ours or theirs",
                conflict.object
            ))
        })?;
    if layout::is_lfs_path(&target.path) {
        return Err(GitError::Other(format!(
            "{} is an attachment; new content resolves only text, so resolve this conflict with ours or theirs",
            target.path
        )));
    }
    Ok(target)
}

/// One file of a conflict as an agent reads it (spec `agent-vault-git`
/// "Conflicts reported to the agent"): its text in the merge base, on this
/// machine and on the remote. A side is `None` where the file is not there.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ConflictFile {
    pub path: String,
    pub base: Option<String>,
    pub local: Option<String>,
    pub remote: Option<String>,
    /// An attachment: kept in LFS, so no side's bytes are shown (only its
    /// pointer is committed); it is resolved by taking one side.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub attachment: bool,
    /// A side is not UTF-8 text, so it is not shown.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub binary: bool,
}

/// What resolving one conflict would leave in one of its files: the local
/// and remote texts and the result (`None`: the file is removed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedFile {
    pub path: String,
    pub local: Option<String>,
    pub remote: Option<String>,
    pub result: Option<String>,
    pub attachment: bool,
}

/// What [`VaultRepo::resolution_preview`] shows for one conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolutionPreview {
    pub conflict: Conflict,
    pub files: Vec<ResolvedFile>,
}

/// A commit on the local branch that `origin` lacks.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct UnpushedCommit {
    pub commit: String,
    pub subject: String,
}

impl VaultRepo {
    /// The text of a blob a conflict names: `(None, false)` when the side
    /// has no file, `(None, true)` when it is not UTF-8.
    fn blob_text(&self, id: &Option<String>) -> Result<(Option<String>, bool), GitError> {
        let Some(id) = opt_oid(id)? else { return Ok((None, false)) };
        let blob = self.repo.find_blob(id)?;
        match std::str::from_utf8(blob.content()) {
            Ok(text) => Ok((Some(text.to_string()), false)),
            Err(_) => Ok((None, true)),
        }
    }

    /// Every file of `conflict` with its base, local and remote texts.
    pub fn conflict_files(&self, conflict: &Conflict) -> Result<Vec<ConflictFile>, GitError> {
        let mut out = Vec::with_capacity(conflict.paths.len());
        for p in &conflict.paths {
            if layout::is_lfs_path(&p.path) {
                out.push(ConflictFile {
                    path: p.path.clone(),
                    base: None,
                    local: None,
                    remote: None,
                    attachment: true,
                    binary: false,
                });
                continue;
            }
            let (base, b1) = self.blob_text(&p.base)?;
            let (local, b2) = self.blob_text(&p.ours)?;
            let (remote, b3) = self.blob_text(&p.theirs)?;
            out.push(ConflictFile { path: p.path.clone(), base, local, remote, attachment: false, binary: b1 || b2 || b3 });
        }
        Ok(out)
    }

    /// What [`VaultRepo::resolve`] with the same arguments would write,
    /// without writing it: for a person to approve an agent's resolution
    /// (spec `agent-vault-git` "Resolve conflict tool").
    pub fn resolution_preview(
        &self,
        object: &str,
        kind: Option<ConflictKind>,
        choice: &Choice,
    ) -> Result<Vec<ResolutionPreview>, GitError> {
        let state = self.sync_state()?.ok_or(GitError::NoSyncInProgress)?;
        if state.updating {
            return Err(interrupted());
        }
        let mut out = Vec::new();
        for i in pick_conflicts(&state, object, kind, choice)? {
            let conflict = &state.conflicts[i];
            let target = match choice {
                Choice::Content(_) => Some(content_target(conflict)?.path.clone()),
                _ => None,
            };
            let mut files = Vec::new();
            for p in &conflict.paths {
                let attachment = layout::is_lfs_path(&p.path);
                let (local, remote) = if attachment {
                    (None, None)
                } else {
                    (self.blob_text(&p.ours)?.0, self.blob_text(&p.theirs)?.0)
                };
                let result = match choice {
                    Choice::Ours => local.clone(),
                    Choice::Theirs => remote.clone(),
                    Choice::Content(text) if target.as_deref() == Some(p.path.as_str()) => Some(text.clone()),
                    Choice::Content(_) => local.clone(),
                };
                files.push(ResolvedFile { path: p.path.clone(), local, remote, result, attachment });
            }
            out.push(ResolutionPreview { conflict: conflict.clone(), files });
        }
        Ok(out)
    }

    /// What the working tree holds now at `path`, a file of a conflict: its
    /// bytes, or `None` when there is no file. A resolution writes over that
    /// file, so what a person approved must still be what is there.
    pub fn worktree_bytes(&self, path: &str) -> Result<Option<Vec<u8>>, GitError> {
        self.check_write_path(path)?;
        let abs = self.root.join(path);
        match std::fs::read(&abs) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io_err("read", &abs, e)),
        }
    }

    /// The commits of the local branch that `origin/<branch>` (as last
    /// fetched) lacks, newest first: what a push would send.
    pub fn unpushed_commits(&self) -> Result<Vec<UnpushedCommit>, GitError> {
        let branch = self.require_on_branch()?;
        let Some(head) = head_commit(&self.repo)? else { return Ok(Vec::new()) };
        let mut walk = self.repo.revwalk()?;
        walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::TIME)?;
        walk.push(head)?;
        if let Ok(remote) = self.repo.refname_to_id(&format!("refs/remotes/{REMOTE}/{branch}")) {
            walk.hide(remote)?;
        }
        let mut out = Vec::new();
        for id in walk {
            let commit = self.repo.find_commit(id?)?;
            out.push(UnpushedCommit {
                commit: commit.id().to_string(),
                subject: commit.summary().ok().flatten().unwrap_or_default().to_string(),
            });
        }
        Ok(out)
    }
}

/// The sync loop (spec "Manual sync", "Pushed history is kept"): `precheck`
/// (refuses uncommitted changes before anything is fetched), then `fetch`,
/// `merge` and, when the local branch has commits the remote lacks, `push`.
/// A push the remote rejects because it moved on is retried once after
/// another fetch and merge; a second rejection is an error, and the local
/// commits are kept. Never forces. The steps are given by the caller, so the
/// CLI can run the network steps itself (with its credentials) and the merge
/// through the daemon's write queue.
pub fn run_sync(
    precheck: impl FnOnce() -> Result<(), GitError>,
    mut fetch: impl FnMut() -> Result<(), GitError>,
    mut merge: impl FnMut() -> Result<MergeStep, GitError>,
    mut push: impl FnMut() -> Result<PushReport, GitError>,
) -> Result<SyncReport, GitError> {
    precheck()?;
    let mut retried = false;
    loop {
        fetch()?;
        let step = merge()?;
        if !matches!(step, MergeStep::Merged { needs_push: true, .. }) {
            return Ok(SyncReport { step, pushed: None, retried });
        }
        match push() {
            Ok(pushed) => return Ok(SyncReport { step, pushed: Some(pushed), retried }),
            Err(GitError::PushRejected(_)) if !retried => retried = true,
            Err(GitError::PushRejected(why)) => {
                return Err(GitError::PushRejected(format!(
                    "{why}. The remote moved on again while syncing; nothing was force-pushed and the local \
                     commits (merge commits included) are kept: sync again"
                )));
            }
            Err(e) => return Err(e),
        }
    }
}

/// Test hooks of [`sync`].
#[doc(hidden)]
#[derive(Default)]
pub struct SyncHooks<'a> {
    /// Runs right before each push.
    pub before_push: Option<&'a mut dyn FnMut()>,
}

/// Sync the git-backed vault at `root` with `origin` ([`run_sync`] over
/// [`VaultRepo::merge_remote`]), with `creds` for fetch, push and the
/// attachment downloads. Callers keep page writes out while this runs.
pub fn sync(
    root: &Path,
    creds: &mut Credentials,
    fallback_identity: Option<(&str, &str)>,
    hooks: SyncHooks<'_>,
) -> Result<SyncReport, GitError> {
    let creds = std::cell::RefCell::new(creds);
    let mut before_push = hooks.before_push;
    let start = std::cell::Cell::new(None);
    run_sync(
        || {
            start.set(super::open(root)?.sync_precheck()?);
            Ok(())
        },
        || {
            super::fetch::fetch_with(root, &mut creds.borrow_mut())?;
            Ok(())
        },
        || {
            let repo = super::open(root)?;
            let auth = repo.remote_url()?.and_then(|url| creds.borrow_mut().lookup(&url));
            repo.merge_remote(start.get(), fallback_identity, auth.as_ref())
        },
        || {
            if let Some(hook) = before_push.as_mut() {
                hook();
            }
            super::open(root)?.push_with(&mut creds.borrow_mut())
        },
    )
}

/// Credentials for a sync that never asks (the daemon): the stored ones or
/// `CERBO_GIT_USERNAME`/`CERBO_GIT_TOKEN` for an https remote; the credential
/// store is not opened for a local remote.
pub fn unattended_credentials(remote_url: Option<&str>) -> Credentials {
    match remote_url.and_then(credentials::key_for_url) {
        Some(_) => Credentials::new(credentials::os_store()).with_env(credentials::env_credentials()),
        None => Credentials::new(Err("no credentials are needed for this remote".to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::check_tree_path;

    #[test]
    fn tree_paths_naming_the_git_directory_or_leaving_the_root_are_refused() {
        for bad in [
            "",
            "/etc/passwd",
            "../x",
            "vault/../../x",
            "vault/./x",
            "vault//x",
            ".git/config",
            ".GIT/hooks/post-checkout",
            "vault/.Git/config",
            ".git./config",
            ".git . /config",
            "git~1/config",
            "GIT~1/config",
            ".git::$INDEX_ALLOCATION/config",
            ".g\u{200c}it/config",
            "\u{feff}.git/config",
            "vault\\..\\x",
            "a\0b",
        ] {
            assert!(check_tree_path(bad).is_err(), "{bad:?} must be refused");
        }
        for good in ["cerbo.toml", ".gitignore", ".gitattributes", "vault/7f3a/page.md", "notes/.github/x", "git~2"] {
            assert!(check_tree_path(good).is_ok(), "{good:?} must be allowed");
        }
    }
}
