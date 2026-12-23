//! Git for vaults (change `add-vault-git`).
//!
//! The hard rule (design D0): one vault, one repository, holding only vault
//! data, rooted at the vault root. So the repository is always opened with
//! [`Repository::open`] at the vault root, never discovered: discovery would
//! walk up into a repository around the vault (a code project), and Cerbo never
//! runs a git operation there. Every path inside the git directory comes from
//! [`Repository::path`], which for a submodule points into the outer project's
//! `.git/modules/…`.
//!
//! This module has no daemon assumptions (design D2): cerboid, the CLI and the
//! desktop app all call it, cerboid through its write queue.
//!
//! ```text
//! standalone          code project, submodule      code project, nested
//! notes/ ◄── repo     myproject/                   myproject/
//!                     ├── .gitmodules              ├── .gitignore (notes/)
//!                     └── notes/ ◄── submodule     └── notes/ ◄── own repo
//! ```

mod clone;
mod commit;
pub mod credentials;
pub mod fetch;
mod init;
pub mod journal;
pub mod lfs;
mod log;
mod message;
pub mod migrate;
mod progress;
mod push;
mod remote;
mod show;
mod status;
pub mod ssh;
pub mod sync;
pub mod tls;
pub mod ttl_merge;

/// The libgit2 binding this module is built on, for callers that need its
/// types (signatures, fetch options) without a dependency of their own.
pub use git2;

pub use init::{
    attributes_section, ensure_gitattributes, fetch_submodule, init, init_submodule, submodule_url, InitReport,
    SubmoduleFetch,
    INIT_SUBJECT,
};
pub use message::{
    agent_name, merge_subject, object_trailer, quote, sanitize_body, subject, AgentJournal, ConflictKind, Message,
    Outcome, Resolution, Trigger, AGENT_EMAIL_DOMAIN, FORMAT, SUBJECT_MAX,
};
pub use clone::{clone_vault, clone_vault_to_storage, name_from_url, CloneOptions, CloneOutcome};
pub use progress::{CloneProgress, CloneStage, ProgressSink};
pub use credentials::{Access, Credentials};
pub use lfs::{BasicAuth, Endpoint};
pub use fetch::{FetchReport, RemoteAhead};
pub use push::{PushReport, SmudgeReport};
pub use remote::{remote_url, set_remote, RemoteChange};
pub use ttl_merge::{ttl_merge, TtlConflict, TtlMerge};
pub use sync::{
    run_sync, AbortReport, Choice, Conflict, ConflictFile, ConflictPath, MergeOutcome, MergeStep, ResolutionPreview,
    ResolveReport, ResolvedFile, Side, SyncReport, SyncState, UnpushedCommit,
    SYNC_STATE_FILE,
};
pub use show::{
    build_draft_request, is_commit_id, text_diff, CommitShow, DraftRequest, FileVersions, HeadObject, ObjectAt, ObjectVersions, OmittedPage, PageDiff, VERSION_TEXT_MAX,
    RemoteCounts,
    DRAFT_DIFF_LIMIT,
};
pub use status::{Change, FileChange, FileStatus, ObjectKind, ObjectStatus, VaultStatus};
pub use commit::{
    cerbo_identity, commit, current_identity, set_cerbo_identity, settings_path, CommitOutcome, CommitReport, CommitRequest, SETTINGS_FILE,
};
pub use log::{
    canonical_uuid, parse_object_trailer, parse_trailers, split_message, FileTrailer, LogEntry, ObjectTrailer, ResolvedTrailer,
    Trailers,
};

use crate::layout;
use git2::{BranchType, IndexAddOption, Oid, Repository, Signature, StatusOptions};
use std::fmt;
use std::path::{Path, PathBuf};

/// The one remote Cerbo works with.
pub const REMOTE: &str = "origin";
/// The branch a new vault repository starts on. Everything goes to it.
pub const DEFAULT_BRANCH: &str = "main";

/// Why a git operation on a vault cannot run. Messages never hold credentials.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitError {
    /// The vault root is not the top of a git working tree.
    NotARepository(PathBuf),
    /// The vault root is not a repository root, but a repository around it
    /// tracks its files.
    OuterTracked { root: PathBuf, outer: PathBuf },
    /// The folder is a submodule of `outer` that was never initialised.
    UninitialisedSubmodule { root: PathBuf, outer: PathBuf },
    /// `cerbo git init` on a vault that already has its repository.
    AlreadyGitBacked(PathBuf),
    /// HEAD is detached and could not be attached to the vault branch.
    NotOnBranch { branch: Option<String>, head: String },
    /// Neither git config nor Cerbo settings give an author.
    NoIdentity,
    /// The remote URL cannot be used (user info inside an https URL, or SSH
    /// where it is not built in).
    BadRemote(String),
    /// The SSH key file at this path is encrypted and no passphrase was
    /// given (`wrong`: the one given was refused).
    SshPassphrase { key: PathBuf, wrong: bool },
    /// The SSH server's host key is not in `known_hosts`: ask, then add it.
    SshHostUnknown(ssh::HostKey),
    /// The SSH server's host key differs from the one in `known_hosts`, or
    /// is revoked: refused, never asked about.
    SshHostChanged(ssh::HostKey),
    /// The SSH server accepted none of the keys tried.
    SshAuth(String),
    /// The folder is not a vault (or has the old layout).
    NotAVault(String),
    /// The remote has no Git LFS API (at the endpoint shown), so attachments
    /// cannot be pushed; nothing was pushed.
    NoLfs(String),
    /// The LFS server refused the credentials.
    LfsAuth(String),
    /// The git server wants credentials and got none, or refused the ones it
    /// got ([`credentials::Credentials::run`] says which, and what access the
    /// token needs).
    Auth(String),
    /// Some attachments could not be uploaded; no ref was pushed. Each entry
    /// names the attachment (its path) and why.
    LfsUpload(Vec<String>),
    /// The remote refused the branch update (it moved on: fetch and merge).
    PushRejected(String),
    /// Sync was asked for while vault data has uncommitted changes (that
    /// many objects and other vault files): commit first.
    Uncommitted { objects: usize, files: usize },
    /// A sync stopped on conflicts and waits for them to be resolved or for
    /// an abort; commit is refused meanwhile.
    SyncInProgress,
    /// Resolve or abort with no sync waiting on conflicts.
    NoSyncInProgress,
    /// The commit was asked for with a deadline that passed before it wrote
    /// anything; nothing was committed.
    DeadlinePassed,
    /// A libgit2 or file system failure, with credentials removed.
    Other(String),
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GitError::NotARepository(root) => write!(
                f,
                "the vault at {} is not a git repository; run 'cerbo git init' to enable git",
                root.display()
            ),
            GitError::OuterTracked { root, outer } => write!(
                f,
                "the vault's files at {} are tracked by the repository at {}. A vault needs a git \
                 repository of its own, rooted at the vault folder and holding only vault data \
                 (one vault, one repository); Cerbo never runs git in the repository around it. \
                 Remove the vault from that repository first (git rm -r --cached), or make it a submodule",
                root.display(),
                outer.display()
            ),
            GitError::UninitialisedSubmodule { root, outer } => write!(
                f,
                "the vault data at {} is not fetched: it is an uninitialised submodule of the \
                 repository at {}; run 'cerbo git init --vault {}' to fetch it",
                root.display(),
                outer.display(),
                root.display()
            ),
            GitError::AlreadyGitBacked(root) => {
                write!(f, "the vault at {} is already a git repository; nothing changed", root.display())
            }
            GitError::NotOnBranch { branch: Some(branch), head } => write!(
                f,
                "the vault is not on its branch: HEAD is detached at {head}, which is not on '{branch}'; \
                 check out '{branch}' before committing or syncing"
            ),
            GitError::NotOnBranch { branch: None, head } => write!(
                f,
                "the vault is not on a branch: HEAD is detached at {head}; check out the vault's \
                 branch before committing or syncing"
            ),
            GitError::NoIdentity => write!(
                f,
                "no commit identity is set; set one with: git config --global user.name \"Your Name\" \
                 and git config --global user.email you@example.com (or set name and email under [user] \
                 in git.toml in Cerbo's config folder)"
            ),
            GitError::NoLfs(endpoint) => write!(
                f,
                "the server has no Git LFS (no LFS API at {endpoint}), so the vault's attachments cannot be \
                 pushed; nothing was pushed. Enable LFS for the repository on the server"
            ),
            GitError::LfsUpload(failed) => write!(
                f,
                "{} attachment(s) could not be uploaded to the LFS server, so nothing was pushed: {}",
                failed.len(),
                failed.join("; ")
            ),
            GitError::PushRejected(why) => write!(f, "the remote refused the push: {why}"),
            GitError::Uncommitted { objects, files } => {
                let n = objects + files;
                write!(
                    f,
                    "the vault has {n} uncommitted change{}; commit first (cerbo git commit), then sync; nothing was fetched or merged",
                    if n == 1 { "" } else { "s" }
                )
            }
            GitError::SyncInProgress => write!(
                f,
                "a sync stopped on conflicts: resolve them (cerbo git resolve) and sync again, or abort the sync (cerbo git abort)"
            ),
            GitError::NoSyncInProgress => write!(f, "no sync is waiting on conflicts"),
            GitError::DeadlinePassed => write!(f, "the commit did not start before its deadline; nothing was committed"),
            GitError::SshPassphrase { key, wrong: false } => {
                write!(
                    f,
                    "the SSH key {} is protected by a passphrase; give it to connect (the cerbo command line \
                     reads it from CERBO_SSH_PASSPHRASE when it cannot ask), or load the key into ssh-agent",
                    key.display()
                )
            }
            GitError::SshPassphrase { key, wrong: true } => {
                write!(f, "the passphrase for the SSH key {} is wrong", key.display())
            }
            GitError::SshHostUnknown(key) => write!(
                f,
                "the SSH host {} is not known yet: its {} key has the fingerprint {}. Confirm it to connect \
                 (it is then added to ~/.ssh/known_hosts)",
                key.name(),
                key.key_type,
                key.fingerprint
            ),
            GitError::SshHostChanged(key) => write!(
                f,
                "the SSH host key of {} is not the one in ~/.ssh/known_hosts (it now offers {} {}), so Cerbo \
                 refuses to connect: someone may be intercepting the connection. If the server's key really \
                 changed, remove its old line from ~/.ssh/known_hosts",
                key.name(),
                key.key_type,
                key.fingerprint
            ),
            GitError::BadRemote(why)
            | GitError::NotAVault(why)
            | GitError::LfsAuth(why)
            | GitError::Auth(why)
            | GitError::SshAuth(why)
            | GitError::Other(why) => {
                f.write_str(why)
            }
        }
    }
}

impl std::error::Error for GitError {}

impl GitError {
    /// Whether the operation failed on credentials (git or LFS): asking for
    /// other credentials may make it work.
    pub fn is_auth(&self) -> bool {
        matches!(self, GitError::Auth(_) | GitError::LfsAuth(_))
    }
}

impl From<GitError> for String {
    fn from(e: GitError) -> String {
        e.to_string()
    }
}

impl From<git2::Error> for GitError {
    fn from(e: git2::Error) -> Self {
        GitError::Other(redact_credentials(e.message()))
    }
}

/// `text` with the user-info part of every URL in it removed
/// (`https://user:token@host/…` → `https://host/…`), so no error, log line or
/// agent tool result can carry a credential.
pub fn redact_credentials(text: &str) -> String {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"([A-Za-z][A-Za-z0-9+.-]*://)([^/@\s]*)@").expect("valid regex"));
    re.replace_all(text, |caps: &regex::Captures| {
        // An SSH URL's user names the account, not a secret: kept, unless a
        // password follows it.
        let scheme = caps[1].to_ascii_lowercase();
        let ssh = matches!(scheme.as_str(), "ssh://" | "git+ssh://" | "ssh+git://");
        if ssh && !caps[2].contains(':') { caps[0].to_string() } else { caps[1].to_string() }
    })
    .into_owned()
}

/// How the vault's repository sits on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoKind {
    /// No repository around it.
    Plain,
    /// A submodule of the repository at `outer`.
    Submodule { outer: PathBuf },
    /// A repository of its own inside the working tree of `outer`, which
    /// ignores it (or simply does not track it).
    Nested { outer: PathBuf },
}

/// What git looks like at a vault root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitState {
    /// The root is the top of a git working tree: a git-backed vault.
    Backed(RepoKind),
    /// No repository at the root, and none around it tracks it: git is off,
    /// and `cerbo git init` may enable it.
    NotGit,
    /// No repository at the root, and the repository at `outer` tracks the
    /// vault's files: git is off and stays off (spec "Vault files tracked by
    /// an outer repository").
    OuterTracked { outer: PathBuf },
    /// The root is a registered submodule of `outer` with no checkout.
    UninitialisedSubmodule { outer: PathBuf, name: String },
}

/// Canonical form of `path`, or the path itself when it cannot be resolved.
fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// `path` relative to `base` with `/` separators, as git names paths.
fn git_rel(base: &Path, path: &Path) -> Option<String> {
    let rel = canonical(path).strip_prefix(canonical(base)).ok()?.to_path_buf();
    let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    Some(parts.join("/"))
}

/// The repository around `root` (found from its parent), with `root`'s path
/// inside that repository's working tree. Only ever read.
fn outer_repository(root: &Path) -> Option<(Repository, String)> {
    let parent = canonical(root).parent()?.to_path_buf();
    let outer = Repository::discover(&parent).ok()?;
    let workdir = outer.workdir()?.to_path_buf();
    let rel = git_rel(&workdir, root)?;
    if rel.is_empty() {
        return None;
    }
    Some((outer, rel))
}

/// Whether `outer` knows `rel` as a submodule: a `.gitmodules` entry or a
/// gitlink in its index.
fn is_submodule_of(outer: &Repository, rel: &str) -> Option<String> {
    if let Ok(sub) = outer.find_submodule(rel) {
        return Some(sub.name().unwrap_or(rel).to_string());
    }
    let index = outer.index().ok()?;
    let entry = index.get_path(Path::new(rel), 0)?;
    (entry.mode == 0o160000).then(|| rel.to_string())
}

/// Whether `outer`'s index tracks any file under `rel/`.
fn tracks_files_under(outer: &Repository, rel: &str) -> bool {
    let Ok(index) = outer.index() else { return false };
    let prefix = format!("{rel}/");
    index.iter().any(|entry| entry.path.starts_with(prefix.as_bytes()))
}

/// What git looks like at `root`. Reads only; touches no repository.
pub fn detect(root: &Path) -> Result<GitState, GitError> {
    let dot_git = root.join(".git");
    if dot_git.exists() {
        let repo = Repository::open(root)?;
        let workdir = repo
            .workdir()
            .ok_or_else(|| GitError::Other(format!("the repository at {} has no working tree", root.display())))?;
        if canonical(workdir) != canonical(root) {
            return Err(GitError::Other(format!(
                "the repository at {} has its working tree elsewhere ({}); a vault repository is rooted at the vault folder",
                root.display(),
                workdir.display()
            )));
        }
        let kind = match outer_repository(root) {
            None => RepoKind::Plain,
            Some((outer, rel)) => {
                let outer_dir = outer.workdir().map(Path::to_path_buf).unwrap_or_default();
                if is_submodule_of(&outer, &rel).is_some() {
                    RepoKind::Submodule { outer: outer_dir }
                } else {
                    RepoKind::Nested { outer: outer_dir }
                }
            }
        };
        return Ok(GitState::Backed(kind));
    }
    let Some((outer, rel)) = outer_repository(root) else {
        return Ok(GitState::NotGit);
    };
    let outer_dir = outer.workdir().map(Path::to_path_buf).unwrap_or_default();
    if let Some(name) = is_submodule_of(&outer, &rel) {
        return Ok(GitState::UninitialisedSubmodule { outer: outer_dir, name });
    }
    if tracks_files_under(&outer, &rel) {
        return Ok(GitState::OuterTracked { outer: outer_dir });
    }
    Ok(GitState::NotGit)
}

/// Whether the vault at `root` is git-backed (git features are offered).
pub fn is_git_backed(root: &Path) -> bool {
    matches!(detect(root), Ok(GitState::Backed(_)))
}

/// Where HEAD stands once the vault is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadState {
    /// On `branch`, as it was.
    OnBranch(String),
    /// A new repository with no commit yet, on `branch`.
    Unborn(String),
    /// HEAD was detached (as a submodule update leaves it) and has been
    /// attached to `branch`; `moved` when the branch tip was checked out
    /// (HEAD was behind it), so files changed.
    Attached { branch: String, moved: bool },
    /// Detached on a commit that is not on the vault branch: commit and sync
    /// are refused.
    Detached { branch: Option<String>, head: String },
}

/// A git-backed vault's repository.
pub struct VaultRepo {
    repo: Repository,
    root: PathBuf,
    kind: RepoKind,
    head: HeadState,
}

impl fmt::Debug for VaultRepo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VaultRepo").field("root", &self.root).field("kind", &self.kind).field("head", &self.head).finish()
    }
}

/// The error for a vault root whose git state is not [`GitState::Backed`].
fn not_backed(root: &Path, state: GitState) -> GitError {
    match state {
        GitState::Backed(_) => unreachable!("only called for a vault that is not git-backed"),
        GitState::NotGit => GitError::NotARepository(root.to_path_buf()),
        GitState::OuterTracked { outer } => GitError::OuterTracked { root: root.to_path_buf(), outer },
        GitState::UninitialisedSubmodule { outer, .. } => {
            GitError::UninitialisedSubmodule { root: root.to_path_buf(), outer }
        }
    }
}

/// Open the git-backed vault at `root`: the repository rooted there, never one
/// around it. A detached HEAD is attached to the vault branch when it is at or
/// behind the branch tip (spec "Detached HEAD is attached before work");
/// otherwise the vault opens with [`HeadState::Detached`] and commits are
/// refused.
pub fn open(root: &Path) -> Result<VaultRepo, GitError> {
    let kind = match detect(root)? {
        GitState::Backed(kind) => kind,
        other => return Err(not_backed(root, other)),
    };
    let repo = Repository::open(root)?;
    let head = attach_head(&repo)?;
    Ok(VaultRepo { repo, root: root.to_path_buf(), kind, head })
}

/// The vault branch of a repository whose HEAD is detached: what
/// `origin/HEAD` points at, else the only local branch, else `main` when it
/// exists locally or on `origin`.
fn vault_branch(repo: &Repository) -> Option<String> {
    let origin_head = format!("refs/remotes/{REMOTE}/HEAD");
    if let Ok(reference) = repo.find_reference(&origin_head)
        && let Ok(Some(target)) = reference.symbolic_target()
        && let Some(name) = target.strip_prefix(&format!("refs/remotes/{REMOTE}/"))
    {
        return Some(name.to_string());
    }
    let locals: Vec<String> = repo
        .branches(Some(BranchType::Local))
        .ok()?
        .filter_map(|b| b.ok()?.0.name().ok().flatten().map(str::to_string))
        .collect();
    if locals.len() == 1 {
        return locals.into_iter().next();
    }
    let has = |name: &str| repo.find_reference(name).is_ok();
    (has(&format!("refs/heads/{DEFAULT_BRANCH}")) || has(&format!("refs/remotes/{REMOTE}/{DEFAULT_BRANCH}")))
        .then(|| DEFAULT_BRANCH.to_string())
}

fn short(oid: Oid) -> String {
    oid.to_string()[..7].to_string()
}

/// Attach a detached HEAD to the vault branch where that loses nothing:
/// - HEAD is the local branch tip: point HEAD at the branch (no file changes);
/// - HEAD is behind the local branch tip: check out the tip (safe checkout);
/// - HEAD is ahead of the local branch (or there is none) and at or behind
///   `origin/<branch>`, as `git submodule update` leaves it after the project
///   moved its pointer: move the local branch to HEAD, then attach (no file
///   changes).
///
/// Anything else stays detached.
fn attach_head(repo: &Repository) -> Result<HeadState, GitError> {
    if repo.head_detached()? {
        let head = repo.head()?.peel_to_commit()?.id();
        let Some(branch) = vault_branch(repo) else {
            return Ok(HeadState::Detached { branch: None, head: short(head) });
        };
        let local_ref = format!("refs/heads/{branch}");
        let local = repo.refname_to_id(&local_ref).ok();
        let remote = repo.refname_to_id(&format!("refs/remotes/{REMOTE}/{branch}")).ok();
        let at_or_behind = |tip: Oid| -> Result<bool, GitError> {
            Ok(tip == head || repo.graph_descendant_of(tip, head)?)
        };
        if local == Some(head) {
            repo.set_head(&local_ref)?;
            return Ok(HeadState::Attached { branch, moved: false });
        }
        if let Some(tip) = local
            && repo.graph_descendant_of(tip, head)?
        {
            let commit = repo.find_commit(tip)?;
            // A safe checkout refuses to overwrite local edits. Then HEAD
            // stays detached and the vault still opens: only commit and sync
            // are refused (spec "Detached HEAD is attached before work").
            if repo.checkout_tree(commit.as_object(), Some(git2::build::CheckoutBuilder::new().safe())).is_err() {
                return Ok(HeadState::Detached { branch: Some(branch), head: short(head) });
            }
            repo.set_head(&local_ref)?;
            return Ok(HeadState::Attached { branch, moved: true });
        }
        let local_behind = match local {
            None => true,
            Some(tip) => repo.graph_descendant_of(head, tip)?,
        };
        if local_behind && let Some(remote_tip) = remote && at_or_behind(remote_tip)? {
            repo.reference(&local_ref, head, true, "cerbo: attach detached HEAD to the vault branch")?;
            repo.set_head(&local_ref)?;
            return Ok(HeadState::Attached { branch, moved: false });
        }
        return Ok(HeadState::Detached { branch: Some(branch), head: short(head) });
    }
    match repo.head() {
        Ok(head) => Ok(HeadState::OnBranch(head.shorthand().unwrap_or(DEFAULT_BRANCH).to_string())),
        Err(e) if e.code() == git2::ErrorCode::UnbornBranch => {
            let target = repo.find_reference("HEAD")?.symbolic_target()?.map(str::to_string);
            let branch = target
                .as_deref()
                .and_then(|t| t.strip_prefix("refs/heads/"))
                .unwrap_or(DEFAULT_BRANCH)
                .to_string();
            Ok(HeadState::Unborn(branch))
        }
        Err(e) => Err(e.into()),
    }
}

/// A file in the repository that is not vault data: listed by status, never
/// committed, never blocking (spec "Only vault data is committed").
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct OtherFile {
    /// Path relative to the vault root; a folder ends with `/`.
    pub path: String,
}

impl VaultRepo {
    /// The vault root, the repository's working tree.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// How the repository sits on disk.
    pub fn kind(&self) -> &RepoKind {
        &self.kind
    }

    /// Where HEAD stood when the vault opened.
    pub fn head_state(&self) -> &HeadState {
        &self.head
    }

    /// The git directory: `.git/` of a plain repository, or the outer
    /// project's `.git/modules/<name>/` for a submodule. Every Cerbo file
    /// inside the git directory (LFS store, sync state) goes under it.
    pub fn git_dir(&self) -> &Path {
        self.repo.path()
    }

    /// The underlying libgit2 repository.
    pub fn repository(&self) -> &Repository {
        &self.repo
    }

    /// The branch HEAD is on, or [`GitError::NotOnBranch`] when HEAD is
    /// detached. Commit and sync call this first: Cerbo never commits on a
    /// detached HEAD.
    pub fn require_on_branch(&self) -> Result<String, GitError> {
        match &self.head {
            HeadState::OnBranch(b) | HeadState::Unborn(b) | HeadState::Attached { branch: b, .. } => {
                // HEAD may have moved since open (the git CLI); look again.
                if self.repo.head_detached()? {
                    let head = self.repo.head()?.peel_to_commit()?.id();
                    return Err(GitError::NotOnBranch { branch: Some(b.clone()), head: short(head) });
                }
                Ok(b.clone())
            }
            HeadState::Detached { branch, head } => {
                Err(GitError::NotOnBranch { branch: branch.clone(), head: head.clone() })
            }
        }
    }

    /// Files that are changed or untracked and are not vault data, sorted.
    /// An untracked folder is one entry ending in `/`.
    pub fn other_files(&self) -> Result<Vec<OtherFile>, GitError> {
        let mut opts = StatusOptions::new();
        opts.include_untracked(true).recurse_untracked_dirs(false).include_ignored(false).exclude_submodules(true);
        let statuses = self.repo.statuses(Some(&mut opts))?;
        let mut out: Vec<OtherFile> = statuses
            .iter()
            .filter_map(|entry| entry.path().ok().map(str::to_string))
            .filter(|path| !layout::is_vault_data(path))
            .map(|path| OtherFile { path })
            .collect();
        out.sort_by(|a, b| a.path.cmp(&b.path));
        out.dedup();
        Ok(out)
    }

    /// Stage every change to vault data (`git add -A` limited to vault data)
    /// and commit it with `message`, as `author` (also the committer).
    /// Attachments are staged as LFS pointers, their bytes going to the local
    /// LFS store ([`lfs::clean`]). The commit's tree holds only vault data
    /// (spec "Only vault data is committed"): a file that is not vault data is
    /// committed as HEAD has it (normally not at all), even when the user
    /// staged it with the git CLI, and stays staged in the index as it was.
    /// `Ok(None)` when there is nothing to commit; no commit is made then.
    pub fn commit_vault_data(&self, message: &str, author: &Signature<'_>) -> Result<Option<Oid>, GitError> {
        self.commit_selected(message, author, &Selection::vault_data(&self.root))
    }

    /// Stage the files `select` chooses and commit them with `message`, as
    /// `author`: the general form of [`Self::commit_vault_data`], which the
    /// layout migration also uses for its two commits (old-layout paths, and
    /// dropping them again). Paths `select.drop` names leave both the commit
    /// and the index.
    fn commit_selected(&self, message: &str, author: &Signature<'_>, select: &Selection<'_>) -> Result<Option<Oid>, GitError> {
        self.require_on_branch()?;
        let mut index = self.repo.index()?;
        // 0 = take the path, 1 = skip it. Attachments are staged below.
        let mut only_text = |path: &Path, _spec: &[u8]| -> i32 {
            let rel = path.to_string_lossy().replace('\\', "/");
            let leftover = path.file_name().is_some_and(|n| crate::fsio::is_temp_name(&n.to_string_lossy()));
            if (select.is_data)(&rel) && !(select.is_lfs)(&rel) && !leftover { 0 } else { 1 }
        };
        index.add_all(["*"], IndexAddOption::DEFAULT, Some(&mut only_text))?;
        if let Some(force) = select.force {
            // Paths staged even when `.gitignore` ignores them.
            let mut forced = |path: &Path, spec: &[u8]| -> i32 {
                let rel = path.to_string_lossy().replace('\\', "/");
                if force(&rel) { only_text(path, spec) } else { 1 }
            };
            index.add_all(["*"], IndexAddOption::FORCE, Some(&mut forced))?;
        }
        index.update_all(["*"], Some(&mut only_text))?;
        self.stage_attachments(&mut index, select)?;
        if let Some((rel, bytes)) = select.extra {
            index.add_frombuffer(&blob_entry(rel, bytes.len()), bytes)?;
        }
        let dropped: Vec<String> = index
            .iter()
            .map(|e| String::from_utf8_lossy(&e.path).into_owned())
            .filter(|rel| (select.drop)(rel))
            .collect();
        for rel in dropped {
            index.remove_path(Path::new(&rel))?;
        }
        let parent = match self.repo.head() {
            Ok(head) => Some(head.peel_to_commit()?),
            Err(e) if e.code() == git2::ErrorCode::UnbornBranch => None,
            Err(e) => return Err(e.into()),
        };
        let tree_id = selected_tree(&self.repo, &index, parent.as_ref(), select)?;
        if parent.as_ref().is_some_and(|p| p.tree_id() == tree_id) {
            index.write()?;
            return Ok(None);
        }
        let tree = self.repo.find_tree(tree_id)?;
        let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
        let oid = self.repo.commit(Some("HEAD"), author, author, message, &tree, &parents)?;
        index.write()?;
        Ok(Some(oid))
    }

    /// Stage every attachment ([`layout::is_lfs_path`]) as its LFS pointer:
    /// new and changed files are cleaned into the LFS store, unchanged ones
    /// (same size and modification time as their index entry) are left, and
    /// entries whose file is gone are removed.
    fn stage_attachments(&self, index: &mut git2::Index, select: &Selection<'_>) -> Result<(), GitError> {
        let mut on_disk = Vec::new();
        for dir in &select.lfs_dirs {
            collect_files(&self.root, dir, &mut on_disk)?;
        }
        let on_disk: Vec<(String, PathBuf)> = on_disk
            .into_iter()
            .filter(|(rel, path)| {
                (select.is_lfs)(rel)
                    && !path.file_name().is_some_and(|n| crate::fsio::is_temp_name(&n.to_string_lossy()))
            })
            .filter(|(rel, _)| {
                // An ignored file is not added, unless git already tracks it
                // or the selection forces it.
                index.get_path(Path::new(rel), 0).is_some()
                    || select.force.is_some_and(|force| force(rel))
                    || !self.repo.is_path_ignored(rel).unwrap_or(false)
            })
            .collect();
        let present: std::collections::HashSet<&str> = on_disk.iter().map(|(rel, _)| rel.as_str()).collect();
        let gone: Vec<String> = index
            .iter()
            .map(|e| String::from_utf8_lossy(&e.path).into_owned())
            .filter(|rel| (select.is_lfs)(rel) && !present.contains(rel.as_str()))
            .collect();
        for rel in gone {
            index.remove_path(Path::new(&rel))?;
        }
        let written = index_file_mtime(&self.repo);
        for (rel, path) in &on_disk {
            let meta = std::fs::metadata(path)
                .map_err(|e| GitError::Other(format!("cannot read {}: {e}", path.display())))?;
            let mut entry = stat_entry(rel, &meta);
            if let Some(old) = index.get_path(Path::new(rel), 0)
                && old.file_size == entry.file_size
                && old.mtime == entry.mtime
                && old.mode == entry.mode
                && !is_racy(old.mtime, written)
            {
                continue;
            }
            // An attachment the repository holds as an ordinary blob (committed
            // before the LFS rules) stays that blob while its bytes are
            // unchanged: only a change goes through LFS (spec "Attachments
            // already in git history").
            if let Some(old) = index.get_path(Path::new(rel), 0)
                && !is_pointer_blob(&self.repo, old.id)?
                && Oid::hash_file(git2::ObjectType::Blob, path)? == old.id
            {
                entry.id = old.id;
                entry.mode = old.mode;
                index.add(&entry)?;
                continue;
            }
            let pointer = lfs::clean(self.repo.path(), path)?;
            entry.id = self.repo.blob(pointer.text().as_bytes())?;
            index.add(&entry)?;
        }
        Ok(())
    }
}

/// Whether the blob `id` is an LFS pointer. A blob missing from the object
/// database counts as one (nothing to keep).
fn is_pointer_blob(repo: &Repository, id: Oid) -> Result<bool, GitError> {
    let Ok((size, _)) = repo.odb()?.read_header(id) else { return Ok(true) };
    if size > 1024 {
        return Ok(false);
    }
    Ok(lfs::Pointer::parse(repo.find_blob(id)?.content()).is_some())
}

/// Every regular file under `dir` (recursively), as (path relative to
/// `root` with `/` separators, absolute path). Symbolic links are skipped.
fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), GitError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(GitError::Other(format!("cannot read {}: {e}", dir.display()))),
    };
    for entry in entries {
        let entry = entry.map_err(|e| GitError::Other(format!("cannot read {}: {e}", dir.display())))?;
        let kind = entry.file_type().map_err(|e| GitError::Other(format!("cannot read {}: {e}", entry.path().display())))?;
        let path = entry.path();
        if kind.is_dir() {
            collect_files(root, &path, out)?;
        } else if kind.is_file()
            && let Some(rel) = git_rel(root, &path)
        {
            out.push((rel, path));
        }
    }
    Ok(())
}

/// An index entry for the working-tree file `rel` with its stat data (the
/// blob id is set by the caller). The size is the working-tree file's, as
/// git records it for a filtered file, so git sees it unchanged until it is.
/// When the index file was last written, as an index time; `None` when it
/// cannot be read (no index yet).
fn index_file_mtime(repo: &Repository) -> Option<git2::IndexTime> {
    let meta = std::fs::metadata(repo.path().join("index")).ok()?;
    let since = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(git2::IndexTime::new(since.as_secs() as i32, since.subsec_nanos()))
}

/// Git's racy-git rule: an index entry whose mtime is not strictly older
/// than the index file may have been rewritten, with the same size, in the
/// same clock tick after it was staged, so its stat data proves nothing and
/// the file must be hashed. Without a readable index file every entry is racy.
fn is_racy(entry_mtime: git2::IndexTime, index_written: Option<git2::IndexTime>) -> bool {
    match index_written {
        Some(w) => (entry_mtime.seconds(), entry_mtime.nanoseconds()) >= (w.seconds(), w.nanoseconds()),
        None => true,
    }
}

fn stat_entry(rel: &str, meta: &std::fs::Metadata) -> git2::IndexEntry {
    #[cfg(unix)]
    let (ctime, mtime, dev, ino, uid, gid, executable) = {
        use std::os::unix::fs::MetadataExt;
        (
            git2::IndexTime::new(meta.ctime() as i32, meta.ctime_nsec() as u32),
            git2::IndexTime::new(meta.mtime() as i32, meta.mtime_nsec() as u32),
            meta.dev() as u32,
            meta.ino() as u32,
            meta.uid(),
            meta.gid(),
            meta.mode() & 0o111 != 0,
        )
    };
    #[cfg(not(unix))]
    let (ctime, mtime, dev, ino, uid, gid, executable) = {
        let since = |t: std::io::Result<std::time::SystemTime>| {
            t.ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| git2::IndexTime::new(d.as_secs() as i32, d.subsec_nanos()))
                .unwrap_or_else(|| git2::IndexTime::new(0, 0))
        };
        (since(meta.created()), since(meta.modified()), 0, 0, 0, 0, false)
    };
    git2::IndexEntry {
        ctime,
        mtime,
        dev,
        ino,
        mode: if executable { 0o100755 } else { 0o100644 },
        uid,
        gid,
        file_size: meta.len() as u32,
        id: Oid::ZERO_SHA1,
        flags: rel.len().min(0xfff) as u16,
        flags_extended: 0,
        path: rel.as_bytes().to_vec(),
    }
}

/// An index entry for `rel` that has no working-tree file to take stat data
/// from (a blob Cerbo writes itself): git hashes it when it compares.
fn blob_entry(rel: &str, len: usize) -> git2::IndexEntry {
    let zero = git2::IndexTime::new(0, 0);
    git2::IndexEntry {
        ctime: zero,
        mtime: zero,
        dev: 0,
        ino: 0,
        mode: 0o100644,
        uid: 0,
        gid: 0,
        file_size: len as u32,
        id: Oid::ZERO_SHA1,
        flags: rel.len().min(0xfff) as u16,
        flags_extended: 0,
        path: rel.as_bytes().to_vec(),
    }
}

/// Which files a commit takes from the working tree (design D3: only vault
/// data; the layout migration's two commits choose differently).
struct Selection<'a> {
    /// Paths the commit takes; everything else stays as the parent has it.
    is_data: &'a dyn Fn(&str) -> bool,
    /// Data paths staged as LFS pointers.
    is_lfs: &'a dyn Fn(&str) -> bool,
    /// The folders holding the LFS paths.
    lfs_dirs: Vec<PathBuf>,
    /// Paths removed from the commit and the index whatever the parent has.
    drop: &'a dyn Fn(&str) -> bool,
    /// One file staged from these bytes instead of the working tree.
    extra: Option<(&'a str, &'a [u8])>,
    /// Data paths staged even when `.gitignore` ignores them (the old
    /// layout's safety commit); `None` follows the ignore rules everywhere.
    force: Option<&'a dyn Fn(&str) -> bool>,
}

impl<'a> Selection<'a> {
    /// Vault data, attachments in LFS: every ordinary Cerbo commit.
    fn vault_data(root: &Path) -> Selection<'a> {
        Selection {
            is_data: &layout::is_vault_data,
            is_lfs: &layout::is_lfs_path,
            lfs_dirs: layout::VAULT_DATA_DIRS.iter().map(|dir| root.join(dir)).collect(),
            drop: &|_| false,
            extra: None,
            force: None,
        }
    }
}

/// The tree a Cerbo commit records: the vault data staged in `index`, and
/// everything else as `parent` has it. Built in a separate in-memory index,
/// so the user's own staged changes to other files are never committed and
/// stay staged.
fn selected_tree(
    repo: &Repository,
    index: &git2::Index,
    parent: Option<&git2::Commit<'_>>,
    select: &Selection<'_>,
) -> Result<Oid, GitError> {
    let mut tree_index = git2::Index::new()?;
    if let Some(parent) = parent {
        tree_index.read_tree(&parent.tree()?)?;
    }
    let is_data = |path: &[u8]| (select.is_data)(&String::from_utf8_lossy(path));
    let stale: Vec<Vec<u8>> = tree_index
        .iter()
        .filter(|e| is_data(&e.path) || (select.drop)(&String::from_utf8_lossy(&e.path)))
        .map(|e| e.path)
        .collect();
    for path in stale {
        tree_index.remove_path(Path::new(&*String::from_utf8_lossy(&path)))?;
    }
    for entry in index.iter() {
        let stage = (entry.flags >> 12) & 0x3;
        if stage == 0 && is_data(&entry.path) {
            tree_index.add(&entry)?;
        }
    }
    Ok(tree_index.write_tree_to(repo)?)
}

/// The author for a commit: `user.name` and `user.email` from `config`
/// (repository, global and system git config), else `fallback` (Cerbo's
/// settings), else [`GitError::NoIdentity`].
pub fn identity(config: &git2::Config, fallback: Option<(&str, &str)>) -> Result<Signature<'static>, GitError> {
    let name = config.get_string("user.name").ok().filter(|s| !s.trim().is_empty());
    let email = config.get_string("user.email").ok().filter(|s| !s.trim().is_empty());
    let (name, email) = match (name, email) {
        (Some(n), Some(e)) => (n, e),
        _ => match fallback {
            Some((n, e)) if !n.trim().is_empty() && !e.trim().is_empty() => (n.to_string(), e.to_string()),
            _ => return Err(GitError::NoIdentity),
        },
    };
    Ok(Signature::now(&name, &email)?)
}

/// The author from the user's git config (global and system; the
/// repository's own config when `root` is git-backed).
pub fn default_identity(root: &Path, fallback: Option<(&str, &str)>) -> Result<Signature<'static>, GitError> {
    let config = match Repository::open(root) {
        Ok(repo) if root.join(".git").exists() => repo.config()?,
        _ => git2::Config::open_default()?,
    };
    identity(&config, fallback)
}

/// Refuse a remote URL Cerbo cannot use: an `https://` URL carrying a user
/// name, password or token, and an SSH URL where SSH is not built in
/// (Android; change `add-ssh-remotes`). An SSH URL's user is allowed: it
/// names the account, not a secret. The URL itself is never echoed.
pub fn check_remote_url(url: &str) -> Result<(), GitError> {
    let url = url.trim();
    if url.is_empty() {
        return Err(GitError::BadRemote("the remote URL is empty".to_string()));
    }
    let lower = url.to_ascii_lowercase();
    let ssh_scheme = ["ssh://", "git+ssh://", "ssh+git://"].iter().any(|s| lower.starts_with(s));
    if ssh_scheme || ssh::is_ssh_url(url) {
        if !ssh::SUPPORTED {
            return Err(GitError::BadRemote(ssh::DESKTOP_ONLY.to_string()));
        }
        let Some(parsed) = ssh::parse_url(url) else {
            return Err(GitError::BadRemote(
                "that SSH URL has no host or no path; give it as git@host:owner/repo.git or ssh://host/owner/repo.git"
                    .to_string(),
            ));
        };
        if parsed.user.as_deref().is_some_and(|u| u.contains(':')) {
            return Err(GitError::BadRemote(
                "the SSH URL holds a password; give it without one, and Cerbo uses your SSH key".to_string(),
            ));
        }
        return Ok(());
    }
    if let Some((_, rest)) = url.split_once("://") {
        let authority = rest.split('/').next().unwrap_or("");
        // Any user info is refused, a user name alone too: forges take a
        // token as the user name (`https://<token>@host/…`), and the origin
        // URL in `.git/config` holds no user name or token (spec
        // `vault-git-credentials`, "Token not in the URL").
        if authority.contains('@') {
            return Err(GitError::BadRemote(
                "the remote URL holds a user name, password or token; give the URL without it, and Cerbo asks for credentials"
                    .to_string(),
            ));
        }
    }
    Ok(())
}
