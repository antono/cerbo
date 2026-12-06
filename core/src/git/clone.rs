//! Adding a vault by cloning its repository (spec `vault-git`, "Add a vault by
//! cloning", "Cloning a repository that is not a vault", "Cloning an
//! old-layout vault", "Cloning a vault that is already registered").
//!
//! ```text
//! target missing or empty? ──no──► refuse (nothing contacted, nothing changed)
//!        │ yes
//!        ▼
//! clone URL into target (credentials: stored, env, asked)
//!        │
//!        ├─ empty repository ──► init a new vault, uncommitted (or, when the
//!        │                       caller wants to ask first, undo and say so)
//!        ├─ cerbo.toml ─────────► id registered elsewhere? ─yes─► undo, refuse
//!        │                        │ no
//!        │                        ▼
//!        │                       .gitattributes, LFS download, register
//!        ├─ .cerbo/vault.toml ──► keep, LFS download, offer migration
//!        └─ anything else ──────► undo, refuse: not a vault repository
//! ```
//!
//! "Undo" leaves the target folder as it was before: a folder the clone
//! created is removed, an empty one that was there is emptied again.

use super::credentials::{key_for_url, Access, AuthTracker, Credentials};
use super::lfs::BasicAuth;
use super::{GitError, SmudgeReport, DEFAULT_BRANCH, REMOTE};
use crate::layout::{self, Layout};
use crate::vault::Vault;
use crate::CerboContext;
use git2::Repository;
use std::path::{Path, PathBuf};

/// What the caller wants done in the cases that need a choice.
#[derive(Debug, Clone, Default)]
pub struct CloneOptions {
    /// The name the vault is registered under; default: the target folder's name.
    pub name: Option<String>,
    /// An empty repository: initialise a new vault in it (`true`, the CLI),
    /// or undo the clone and answer [`CloneOutcome::EmptyRepository`] so the
    /// person can confirm first (the desktop dialog).
    pub init_empty: bool,
    /// An old-layout repository: register the kept checkout under its old id,
    /// so the desktop app opens it with its migration dialog. The CLI does
    /// not: it points at `cerbo migrate --git` instead.
    pub register_old_layout: bool,
}

/// What [`clone_vault`] did.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum CloneOutcome {
    /// The vault was cloned (or, from an empty repository, initialised) and
    /// registered.
    Cloned {
        vault: Vault,
        /// The repository was empty: a new vault was initialised in it, and
        /// the init changes are not committed.
        initialised: bool,
        /// `.gitattributes` was written or extended (an uncommitted change).
        gitattributes_written: bool,
        /// The LFS download of the attachments.
        lfs: SmudgeReport,
    },
    /// The repository holds a vault in the old `.cerbo/` layout: the
    /// checkout is kept and the vault is not opened; it needs a migration.
    OldLayout {
        path: PathBuf,
        /// The registry entry, when [`CloneOptions::register_old_layout`].
        vault: Option<Vault>,
        lfs: SmudgeReport,
    },
    /// The repository is empty and the caller asked to confirm before a new
    /// vault is initialised: nothing was kept.
    EmptyRepository,
}

/// The target folder and how to put it back as it was.
struct Target {
    path: PathBuf,
    /// The topmost folder this clone created, when the target was missing.
    created: Option<PathBuf>,
}

impl Target {
    /// Check that `path` is missing or an empty folder (spec "Target folder
    /// not empty"), before anything goes over the network, and create it.
    fn prepare(path: &Path) -> Result<Target, GitError> {
        let io = |e: std::io::Error| GitError::Other(format!("cannot use {}: {e}", path.display()));
        if path.exists() {
            if !path.is_dir() {
                return Err(GitError::Other(format!("cannot clone into {}: it is not a folder", path.display())));
            }
            if std::fs::read_dir(path).map_err(io)?.next().is_some() {
                return Err(GitError::Other(format!(
                    "cannot clone into {}: the folder is not empty; give a missing or empty folder",
                    path.display()
                )));
            }
            return Ok(Target { path: path.to_path_buf(), created: None });
        }
        let mut created = path.to_path_buf();
        while let Some(parent) = created.parent() {
            if parent.as_os_str().is_empty() || parent.exists() {
                break;
            }
            created = parent.to_path_buf();
        }
        std::fs::create_dir_all(path).map_err(io)?;
        Ok(Target { path: path.to_path_buf(), created: Some(created) })
    }

    /// Put the target back as it was before the clone.
    fn restore(&self) {
        match &self.created {
            Some(created) => {
                let _ = std::fs::remove_dir_all(created);
            }
            None => {
                if let Ok(entries) = std::fs::read_dir(&self.path) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        let _ = if entry.file_type().is_ok_and(|t| t.is_dir()) {
                            std::fs::remove_dir_all(&path)
                        } else {
                            std::fs::remove_file(&path)
                        };
                    }
                }
            }
        }
    }

    /// Whether the target is (again) empty, for a retry with other credentials.
    fn ensure_empty(&self) -> Result<(), GitError> {
        if !self.path.exists() {
            std::fs::create_dir_all(&self.path)
                .map_err(|e| GitError::Other(format!("cannot create {}: {e}", self.path.display())))?;
            return Ok(());
        }
        let busy = std::fs::read_dir(&self.path).map(|mut d| d.next().is_some()).unwrap_or(true);
        if busy {
            let only_contents = Target { path: self.path.clone(), created: None };
            only_contents.restore();
        }
        Ok(())
    }
}

/// Clone `url` into `target` with libgit2, sending `auth` only to the URL's
/// own host.
fn clone_into(url: &str, target: &Path, auth: Option<&BasicAuth>) -> Result<Repository, GitError> {
    let allowed = key_for_url(url);
    let tracker = AuthTracker::default();
    let mut callbacks = git2::RemoteCallbacks::new();
    tracker.install(&mut callbacks, auth, allowed.as_deref());
    let mut fetch = git2::FetchOptions::new();
    fetch.remote_callbacks(callbacks);
    let mut builder = git2::build::RepoBuilder::new();
    builder.fetch_options(fetch);
    let cloned = builder.clone(url, target);
    drop(builder);
    cloned.map_err(|e| tracker.error(e))
}

/// Check out Cerbo's branch when the clone checked nothing out because the
/// remote's HEAD names a branch it does not have (a bare repository made
/// with `git init --bare` points HEAD at `master`, while Cerbo pushes
/// `main`): create `main` from `origin/main`, tracking it, and check it out.
fn checkout_default_branch(repo: &Repository) -> Result<(), GitError> {
    match repo.head() {
        Err(e) if e.code() == git2::ErrorCode::UnbornBranch => {}
        Ok(_) => return Ok(()),
        Err(e) => return Err(e.into()),
    }
    let remote_ref = format!("refs/remotes/{REMOTE}/{DEFAULT_BRANCH}");
    let commit = match repo.find_reference(&remote_ref) {
        Ok(reference) => reference.peel_to_commit()?,
        Err(e) if e.code() == git2::ErrorCode::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    repo.branch(DEFAULT_BRANCH, &commit, false)?;
    start_branch(repo)?;
    repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))?;
    Ok(())
}

/// Whether the clone is of an empty repository: HEAD has no commit and no
/// branch exists. (libgit2's `is_empty` also wants HEAD on the default
/// branch name of the machine's git config, which a clone need not match.)
fn is_empty(repo: &Repository) -> Result<bool, GitError> {
    match repo.head() {
        Ok(_) => return Ok(false),
        Err(e) if e.code() == git2::ErrorCode::UnbornBranch => {}
        Err(e) => return Err(e.into()),
    }
    Ok(repo.references()?.flatten().next().is_none())
}

/// The clone of an empty repository: put HEAD on Cerbo's branch, tracking
/// `origin`, so the first commit and sync go there.
fn start_branch(repo: &Repository) -> Result<(), GitError> {
    let refname = format!("refs/heads/{DEFAULT_BRANCH}");
    repo.set_head(&refname)?;
    let mut config = repo.config()?.open_level(git2::ConfigLevel::Local)?;
    config.set_str(&format!("branch.{DEFAULT_BRANCH}.remote"), REMOTE)?;
    config.set_str(&format!("branch.{DEFAULT_BRANCH}.merge"), &refname)?;
    Ok(())
}

/// The error for a vault id that is already registered (spec "Second copy of
/// the same vault"): it names the folder where it is.
fn already_registered(existing: &Vault, id: &str, target: &Path) -> GitError {
    GitError::Other(format!(
        "the vault in this repository (id {id}) is already registered at {} as {:?}; one machine keeps one copy of a vault, \
         so the clone into {} was removed. Open the vault at {} instead, or remove it from the vault list first",
        existing.path.display(),
        existing.name,
        target.display(),
        existing.path.display(),
    ))
}

/// Add a vault by cloning `url` into `target` (spec `vault-git`, "Add a vault
/// by cloning"): `target` must be missing or empty, which is checked before
/// the remote is contacted. Credentials come from `creds` (stored, the
/// environment, or asked for); asked ones are stored only once the vault is added. The
/// attachments' LFS objects are downloaded; one that cannot be is left "not
/// downloaded" (see [`SmudgeReport`]), which does not fail the clone.
///
/// Every refusal after the clone (not a vault repository, a vault already
/// registered, an empty repository the caller wants to confirm first) leaves
/// `target` as it was before and the registry unchanged.
pub fn clone_vault(
    ctx: &CerboContext,
    url: &str,
    target: &Path,
    options: &CloneOptions,
    creds: &mut Credentials,
) -> Result<CloneOutcome, GitError> {
    let url = url.trim();
    super::check_remote_url(url)?;
    let target = Target::prepare(target)?;

    // Credentials asked for are stored only once the vault is added: the
    // clone itself can work and the repository still be refused.
    creds.hold();
    let cloned = creds.run(url, Access::Read, |auth| {
        target.ensure_empty()?;
        clone_into(url, &target.path, auth).inspect_err(|_| target.restore())
    });
    let repo = match cloned {
        Ok(repo) => repo,
        Err(e) => {
            creds.drop_held();
            target.restore();
            return Err(e);
        }
    };
    match finish(ctx, url, &target, repo, options, creds) {
        Ok(outcome @ (CloneOutcome::Cloned { .. } | CloneOutcome::OldLayout { .. })) => {
            creds.store_held();
            Ok(outcome)
        }
        Ok(outcome) => {
            // An empty repository the caller confirms first: nothing was
            // kept, so neither are the credentials.
            creds.drop_held();
            Ok(outcome)
        }
        Err(e) => {
            creds.drop_held();
            target.restore();
            Err(e)
        }
    }
}

/// Everything after the clone itself. An error here undoes the clone.
fn finish(
    ctx: &CerboContext,
    url: &str,
    target: &Target,
    repo: Repository,
    options: &CloneOptions,
    creds: &mut Credentials,
) -> Result<CloneOutcome, GitError> {
    let root = target
        .path
        .canonicalize()
        .map_err(|e| GitError::Other(format!("cannot resolve {}: {e}", target.path.display())))?;
    let name = options.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| {
        root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Vault".to_string())
    });

    checkout_default_branch(&repo)?;
    if is_empty(&repo)? {
        if !options.init_empty {
            target.restore();
            return Ok(CloneOutcome::EmptyRepository);
        }
        start_branch(&repo)?;
        drop(repo);
        // Bundled ontologies are fetched over the network; a clone sets up
        // only what the vault needs, the person can import them later.
        crate::vault::vault_init(&ctx.cache_dir, &root, false).map_err(GitError::Other)?;
        let gitattributes_written = super::ensure_gitattributes(&root)?;
        let id = crate::vault_identity::read(&root)
            .map_err(GitError::Other)?
            .ok_or_else(|| GitError::Other("the new vault has no id".to_string()))?;
        let vault = crate::vault::register_with_id(ctx, name, root, id).map_err(GitError::Other)?;
        return Ok(CloneOutcome::Cloned { vault, initialised: true, gitattributes_written, lfs: SmudgeReport::default() });
    }
    drop(repo);

    match layout::detect(&root) {
        Layout::Flat => {
            let id = crate::vault_identity::read(&root)
                .map_err(GitError::NotAVault)?
                .ok_or_else(|| GitError::NotAVault(format!("{} has no {}", root.display(), layout::CONFIG_FILE)))?;
            if let Some(existing) = crate::vault::registered_with_id(ctx, &id).map_err(GitError::Other)? {
                return Err(already_registered(&existing, &id, &target.path));
            }
            let gitattributes_written = super::ensure_gitattributes(&root)?;
            let lfs = download_attachments(&root, url, creds)?;
            let vault = crate::vault::register_with_id(ctx, name, root, id).map_err(GitError::Other)?;
            Ok(CloneOutcome::Cloned { vault, initialised: false, gitattributes_written, lfs })
        }
        Layout::Old => {
            let id = crate::layout_migration::old_id(&root).map_err(GitError::NotAVault)?;
            if let Some(id) = &id
                && let Some(existing) = crate::vault::registered_with_id(ctx, id).map_err(GitError::Other)?
            {
                return Err(already_registered(&existing, id, &target.path));
            }
            let lfs = download_attachments(&root, url, creds)?;
            let vault = if options.register_old_layout {
                let id = id.unwrap_or_else(crate::vault_identity::new_id);
                Some(crate::vault::register_with_id(ctx, name, root.clone(), id).map_err(GitError::Other)?)
            } else {
                None
            };
            Ok(CloneOutcome::OldLayout { path: root, vault, lfs })
        }
        Layout::None => Err(GitError::NotAVault(format!(
            "the repository is not a Cerbo vault: its root has no {}. A vault repository holds only vault data \
             ({}, {}/, {}/, {}, {}) at its root; nothing was kept in {}",
            layout::CONFIG_FILE,
            layout::CONFIG_FILE,
            layout::OBJECTS_DIR,
            layout::TRASH_DIR,
            layout::README_FILE,
            layout::AGENTS_FILE,
            target.path.display(),
        ))),
    }
}

/// Download the checked-out attachments' LFS objects with the credentials the
/// clone used (never asking again).
fn download_attachments(root: &Path, url: &str, creds: &mut Credentials) -> Result<SmudgeReport, GitError> {
    let auth = creds.lookup(url);
    super::open(root)?.smudge(auth.as_ref())
}
