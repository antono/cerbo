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
//!
//! Without a target ([`clone_vault_to_storage`], spec `vault-storage`, "Clone
//! into storage", design D2) the clone goes into a staging folder
//! `<storage>/.clone-<random>/`; once the checks above pass, and before the
//! vault is registered, it is renamed to `<storage>/<vault id>/` (one rename,
//! the same filesystem). Undo then removes the staging folder, or the renamed
//! one, so a failed clone leaves nothing in storage.

use super::credentials::{key_for_url, Access, AuthTracker, Credentials};
use super::lfs::BasicAuth;
use super::progress::{self, CloneProgress, CloneStage, ProgressSink};
use super::{GitError, SmudgeReport, DEFAULT_BRANCH, REMOTE};
use crate::layout::{self, Layout};
use crate::vault::Vault;
use crate::CerboContext;
use git2::Repository;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// Prefix of the staging folder a clone into storage is made in.
const STAGING_PREFIX: &str = ".clone-";

/// What the caller wants done in the cases that need a choice.
#[derive(Debug, Clone, Default)]
pub struct CloneOptions {
    /// The name the vault is registered under; default: the target folder's
    /// name, or for a clone into storage the URL's last path segment without
    /// `.git` (see [`name_from_url`]).
    pub name: Option<String>,
    /// An empty repository: initialise a new vault in it (`true`, the CLI),
    /// or undo the clone and answer [`CloneOutcome::EmptyRepository`] so the
    /// person can confirm first (the desktop dialog).
    pub init_empty: bool,
    /// An old-layout repository: register the kept checkout under its old id,
    /// so the desktop app opens it with its migration dialog. The CLI does
    /// not: it points at `cerbo migrate --git` instead.
    pub register_old_layout: bool,
    /// Where to send how far the clone got (spec "Clone progress"); every
    /// update, unthrottled.
    pub progress: Option<ProgressSink>,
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
    /// A staging folder in storage: the vault is renamed to `<storage>/<id>`
    /// before it is registered (design D2).
    staging: bool,
    /// Where [`Target::place`] renamed the staging folder to.
    placed: RefCell<Option<PathBuf>>,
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
            return Ok(Target { path: path.to_path_buf(), created: None, staging: false, placed: RefCell::default() });
        }
        let mut created = path.to_path_buf();
        while let Some(parent) = created.parent() {
            if parent.as_os_str().is_empty() || parent.exists() {
                break;
            }
            created = parent.to_path_buf();
        }
        std::fs::create_dir_all(path).map_err(io)?;
        Ok(Target { path: path.to_path_buf(), created: Some(created), staging: false, placed: RefCell::default() })
    }

    /// A new staging folder `<storage>/.clone-<random>/` (design D2).
    fn staging(storage: &Path) -> Result<Target, GitError> {
        let path = storage.join(format!("{STAGING_PREFIX}{}", crate::vault_identity::new_id()));
        // A fresh random name: `create_dir`, never reuse a folder that is there.
        std::fs::create_dir(&path)
            .map_err(|e| GitError::Other(format!("cannot create {}: {e}", path.display())))?;
        Ok(Target { created: Some(path.clone()), path, staging: true, placed: RefCell::default() })
    }

    /// The folder the vault with `id`, checked out at `root` (the target,
    /// resolved), is registered at: `root` itself, or for a staging folder
    /// `<storage>/<id>`, which it is renamed to. An existing `<storage>/<id>`
    /// is never replaced.
    fn place(&self, root: &Path, id: &str) -> Result<PathBuf, GitError> {
        if !self.staging {
            return Ok(root.to_path_buf());
        }
        let storage = root
            .parent()
            .ok_or_else(|| GitError::Other(format!("{} has no parent folder", root.display())))?;
        let dest = crate::storage::vault_dir(storage, id);
        if dest.symlink_metadata().is_ok() {
            return Err(GitError::Other(format!(
                "cannot put the cloned vault (id {id}) into {}: that folder already exists in the vault storage. \
                 Register it with `cerbo vault add`, or move it away first; nothing was cloned",
                dest.display()
            )));
        }
        std::fs::rename(root, &dest).map_err(|e| {
            GitError::Other(format!("cannot rename {} to {}: {e}", root.display(), dest.display()))
        })?;
        *self.placed.borrow_mut() = Some(dest.clone());
        Ok(dest)
    }

    /// Put the target back as it was before the clone.
    fn restore(&self) {
        if let Some(placed) = self.placed.borrow_mut().take() {
            let _ = std::fs::remove_dir_all(placed);
        }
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
            let only_contents =
                Target { path: self.path.clone(), created: None, staging: false, placed: RefCell::default() };
            only_contents.restore();
        }
        Ok(())
    }
}

/// Clone `url` into `target` with libgit2, sending `auth` only to the URL's
/// own host.
fn clone_into(
    url: &str,
    target: &Path,
    auth: Option<&BasicAuth>,
    sink: Option<&ProgressSink>,
) -> Result<Repository, GitError> {
    progress::report(sink, CloneProgress::stage(CloneStage::Connecting));
    let allowed = key_for_url(url);
    let tracker = AuthTracker::for_url(Some(url));
    let mut callbacks = git2::RemoteCallbacks::new();
    tracker.install(&mut callbacks, auth, allowed.as_deref());
    if let Some(sink) = sink {
        callbacks.transfer_progress(move |p| {
            sink.send(progress::from_transfer(&p));
            true
        });
    }
    let mut fetch = git2::FetchOptions::new();
    fetch.remote_callbacks(callbacks);
    let mut checkout = git2::build::CheckoutBuilder::new();
    if let Some(sink) = sink {
        checkout.progress(move |_, done, total| sink.send(progress::from_checkout(done, total)));
    }
    let mut builder = git2::build::RepoBuilder::new();
    builder.fetch_options(fetch);
    builder.with_checkout(checkout);
    let cloned = builder.clone(url, target);
    drop(builder);
    cloned.map_err(|e| tracker.error(e))
}

/// Check out Cerbo's branch when the clone checked nothing out because the
/// remote's HEAD names a branch it does not have (a bare repository made
/// with `git init --bare` points HEAD at `master`, while Cerbo pushes
/// `main`): create `main` from `origin/main`, tracking it, and check it out.
fn checkout_default_branch(repo: &Repository, sink: Option<&ProgressSink>) -> Result<(), GitError> {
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
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.force();
    if let Some(sink) = sink {
        checkout.progress(move |_, done, total| sink.send(progress::from_checkout(done, total)));
    }
    repo.checkout_head(Some(&mut checkout))?;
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
    clone_into_target(ctx, url, target, None, options, creds)
}

/// Add a vault by cloning `url` into the vault storage (spec `vault-storage`,
/// "Clone into storage", design D2): the clone is made in a staging folder
/// `<storage>/.clone-<random>/` and, after the checks of [`clone_vault`]
/// pass, renamed to `<storage>/<vault id>/` and registered. Without
/// [`CloneOptions::name`] the vault is registered under [`name_from_url`].
/// On every failure the staging folder (or the renamed one) is removed and
/// the registry is unchanged; an existing `<storage>/<id>/` is never touched.
pub fn clone_vault_to_storage(
    ctx: &CerboContext,
    url: &str,
    options: &CloneOptions,
    creds: &mut Credentials,
) -> Result<CloneOutcome, GitError> {
    let url = url.trim();
    super::check_remote_url(url)?;
    let storage = crate::storage::storage_dir(ctx).map_err(GitError::Other)?;
    let target = Target::staging(&storage)?;
    clone_into_target(ctx, url, target, Some(name_from_url(url)), options, creds)
}

/// The default name of a vault cloned from `url`: its last path segment
/// without `.git` (`https://forge.example/antono/braindump.git` →
/// `braindump`; also scp-like `git@host:braindump.git` and local paths), or
/// `Vault` when there is none.
pub fn name_from_url(url: &str) -> String {
    let url = url.trim();
    // Query and fragment are not part of the path.
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let path = path.trim_end_matches(['/', '\\']);
    let segment = path.rsplit(['/', '\\', ':']).next().unwrap_or_default();
    let name = segment.strip_suffix(".git").unwrap_or(segment).trim();
    if name.is_empty() { "Vault".to_string() } else { name.to_string() }
}

/// Clone into a prepared `target`, then [`finish`]; undo on every failure.
fn clone_into_target(
    ctx: &CerboContext,
    url: &str,
    target: Target,
    default_name: Option<String>,
    options: &CloneOptions,
    creds: &mut Credentials,
) -> Result<CloneOutcome, GitError> {
    // Credentials asked for are stored only once the vault is added: the
    // clone itself can work and the repository still be refused.
    creds.hold();
    let cloned = creds.run(url, Access::Read, |auth| {
        target.ensure_empty()?;
        clone_into(url, &target.path, auth, options.progress.as_ref()).inspect_err(|_| target.restore())
    });
    let repo = match cloned {
        Ok(repo) => repo,
        Err(e) => {
            creds.drop_held();
            target.restore();
            return Err(e);
        }
    };
    match finish(ctx, url, &target, repo, default_name, options, creds) {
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
    default_name: Option<String>,
    options: &CloneOptions,
    creds: &mut Credentials,
) -> Result<CloneOutcome, GitError> {
    let root = target
        .path
        .canonicalize()
        .map_err(|e| GitError::Other(format!("cannot resolve {}: {e}", target.path.display())))?;
    let name = options.name.clone().filter(|n| !n.trim().is_empty()).or(default_name).unwrap_or_else(|| {
        root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Vault".to_string())
    });

    let sink = options.progress.as_ref();
    let registering = || progress::report(sink, CloneProgress::stage(CloneStage::Registering));
    checkout_default_branch(&repo, sink)?;
    if is_empty(&repo)? {
        if !options.init_empty {
            target.restore();
            return Ok(CloneOutcome::EmptyRepository);
        }
        start_branch(&repo)?;
        drop(repo);
        // Bundled ontologies are fetched over the network; a clone sets up
        // only what the vault needs, the person can import them later.
        // The README block is headed by the registry name (design D3), never
        // by a staging folder's name.
        crate::vault::vault_init_with(&ctx.cache_dir, &root, false, Some(&name), None).map_err(GitError::Other)?;
        let gitattributes_written = super::ensure_gitattributes(&root)?;
        let id = crate::vault_identity::read(&root)
            .map_err(GitError::Other)?
            .ok_or_else(|| GitError::Other("the new vault has no id".to_string()))?;
        let root = target.place(&root, &id)?;
        registering();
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
            let lfs = download_attachments(&root, url, creds, sink)?;
            let root = target.place(&root, &id)?;
            registering();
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
            let lfs = download_attachments(&root, url, creds, sink)?;
            // In storage the folder is named by the old id, or, for an old
            // vault without one, by a new id. That id is written into the old
            // layout's `.cerbo/vault.toml`, which the migration reads first,
            // so the migrated vault keeps it whether or not it is registered:
            // the folder name stays the vault's id.
            let id = match id {
                Some(id) => Some(id),
                None if options.register_old_layout || target.staging => {
                    let id = crate::vault_identity::new_id();
                    let file = layout::old::vault_file(&root);
                    crate::fsio::write_atomic_str(&file, &format!("id = \"{id}\"\n"))
                        .map_err(|e| GitError::Other(format!("cannot write {}: {e}", file.display())))?;
                    Some(id)
                }
                None => None,
            };
            let root = match &id {
                Some(id) => target.place(&root, id)?,
                None => root,
            };
            let vault = match id.filter(|_| options.register_old_layout) {
                Some(id) => {
                    registering();
                    Some(crate::vault::register_with_id(ctx, name, root.clone(), id).map_err(GitError::Other)?)
                }
                None => None,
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
fn download_attachments(
    root: &Path,
    url: &str,
    creds: &mut Credentials,
    sink: Option<&ProgressSink>,
) -> Result<SmudgeReport, GitError> {
    let auth = creds.lookup(url);
    super::open(root)?.smudge_with_progress(auth.as_ref(), sink)
}
