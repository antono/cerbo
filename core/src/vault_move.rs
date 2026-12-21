//! Moving a vault's folder (spec `vault-storage`, "Move a vault"; design D4
//! of `add-vault-storage`).
//!
//! ```text
//! refusals ─► daemon closes the vault ─► same filesystem? ─ yes ─► rename(2) ───────────┐
//!                                              │ no                                     │
//!                                              ▼                                        ▼
//!                       copy into PATH.cerbo-move/, fsync ─► rename to PATH ─► registry ─► delete source
//! ```
//!
//! Every step is recorded in `move.toml` in Cerbo's config folder (id, from,
//! to, state) before it starts, so a move that was interrupted is finished
//! by running it again. The source is deleted only after the registry points
//! at the complete copy, so no vault data ever exists only in a partial copy.
//! The git repository is the vault folder's own `.git` and moves with it; a
//! vault whose repository is part of another one is refused before anything
//! changes.

use crate::CerboContext;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// File name of the progress record, in Cerbo's config folder.
pub const PROGRESS_FILE: &str = "move.toml";

/// Suffix of the folder a move across filesystems copies into, next to the
/// target: `PATH.cerbo-move/`.
pub const STAGING_SUFFIX: &str = ".cerbo-move";

/// `<config_dir>/move.toml`.
pub fn progress_path(config_dir: &Path) -> PathBuf {
    config_dir.join(PROGRESS_FILE)
}

/// `<config_dir>/move.lock`: held (`flock`) by the one process moving or
/// renaming a vault folder, so two processes starting at once (the desktop
/// and `cerboid`) never move the same folder twice.
pub fn lock_path(config_dir: &Path) -> PathBuf {
    config_dir.join("move.lock")
}

/// Take the move lock: wait for it, or with `wait` false return `None` when
/// another process holds it. The lock lasts as long as the returned file.
fn take_lock(ctx: &CerboContext, wait: bool) -> Result<Option<std::fs::File>, String> {
    std::fs::create_dir_all(&ctx.config_dir).map_err(|e| format!("Cannot create {}: {e}", ctx.config_dir.display()))?;
    let path = lock_path(&ctx.config_dir);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    if wait {
        file.lock().map_err(|e| format!("Cannot lock {}: {e}", path.display()))?;
        return Ok(Some(file));
    }
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(format!("Cannot lock {}: {e}", path.display())),
    }
}

/// `PATH.cerbo-move`, next to `to`.
pub fn staging_path(to: &Path) -> PathBuf {
    let mut name = to.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(STAGING_SUFFIX);
    to.with_file_name(name)
}

/// Where a move stands. Each state is written before the work it names
/// starts (or once the work before it is done), so a rerun knows what to
/// finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// The folder is being renamed to `to` (same filesystem).
    Renaming,
    /// The folder is being copied into the staging folder (across
    /// filesystems). The source is untouched; a partial copy is discarded.
    Copying,
    /// The staging folder holds a complete, synced copy; it is being renamed
    /// to `to`.
    Copied,
    /// `to` holds the vault; the registry is being updated.
    Placed,
    /// The registry points at `to`; the source, if any is left, is being
    /// deleted.
    Registered,
}

/// The contents of `move.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub id: String,
    pub from: PathBuf,
    pub to: PathBuf,
    pub state: State,
}

/// The unfinished move recorded in `move.toml`, if there is one.
pub fn pending(ctx: &CerboContext) -> Result<Option<Progress>, String> {
    let path = progress_path(&ctx.config_dir);
    match std::fs::read_to_string(&path) {
        Ok(raw) => toml::from_str(&raw).map(Some).map_err(|e| format!("{} does not parse: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Cannot read {}: {e}", path.display())),
    }
}

fn save(ctx: &CerboContext, progress: &Progress) -> Result<(), String> {
    let path = progress_path(&ctx.config_dir);
    std::fs::create_dir_all(&ctx.config_dir).map_err(|e| format!("Cannot create {}: {e}", ctx.config_dir.display()))?;
    let text = toml::to_string(progress).map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
    crate::fsio::write_atomic_str(&path, &text).map_err(|e| format!("Cannot write {}: {e}", path.display()))
}

fn clear(ctx: &CerboContext) -> Result<(), String> {
    let path = progress_path(&ctx.config_dir);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Cannot remove {}: {e}", path.display())),
    }
}

/// How the folder got to its new place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// One `rename(2)`: both places are on one filesystem.
    Rename,
    /// Copied, synced and renamed into place, then the source deleted.
    Copy,
}

/// What [`move_vault`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MoveReport {
    pub id: String,
    pub from: PathBuf,
    pub to: PathBuf,
    pub method: Method,
    /// An interrupted move of this vault was finished.
    pub resumed: bool,
    /// The moved vault is the active vault (it stays active: the active vault
    /// is kept by id, and the registry now names its new folder).
    pub active: bool,
}

/// Test hooks: force the copy path, and stop the move as if interrupted.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Hooks {
    force_copy: bool,
    /// Stop with an error right after this state was recorded and before its
    /// work starts.
    stop_at: Option<State>,
    /// Stop with an error after this many files were copied.
    stop_after_files: Option<usize>,
}

const INTERRUPTED: &str = "interrupted (test hook)";

/// `cerbo vault move` (spec `vault-storage`, "Move a vault"): move the
/// registered vault `id` to `to`, by default `<storage>/<slug>.cerbo/`, and point the
/// registry at it. `close` is called once every check passed and before
/// anything changes: it asks a running daemon to stop serving the vault and
/// returns what keeps it closed (dropped when the move ends); its error
/// refuses the move (an agent session or pending approval uses the vault).
///
/// It refuses, changing nothing, when the vault is part of another
/// repository, when `to` exists and is not empty, or when a sync waits on
/// conflicts. An interrupted move of this vault (recorded in `move.toml`) is
/// finished instead; one still copying to another target is rolled back
/// first.
pub fn move_vault<L>(
    ctx: &CerboContext,
    id: &str,
    to: Option<&Path>,
    close: impl FnOnce(&str, &Path) -> Result<L, String>,
) -> Result<MoveReport, String> {
    move_vault_with(ctx, id, to, close, Hooks::default())
}

pub(crate) fn move_vault_with<L>(
    ctx: &CerboContext,
    id: &str,
    to: Option<&Path>,
    close: impl FnOnce(&str, &Path) -> Result<L, String>,
    hooks: Hooks,
) -> Result<MoveReport, String> {
    let _lock = take_lock(ctx, true)?;
    move_locked(ctx, id, to, close, hooks)
}

/// [`move_vault_with`] for a caller that holds the move lock.
fn move_locked<L>(
    ctx: &CerboContext,
    id: &str,
    to: Option<&Path>,
    close: impl FnOnce(&str, &Path) -> Result<L, String>,
    hooks: Hooks,
) -> Result<MoveReport, String> {
    let to = match to {
        Some(path) => Some(std::path::absolute(path).map_err(|e| format!("Cannot resolve {}: {e}", path.display()))?),
        None => None,
    };
    if let Some(progress) = pending(ctx)? {
        if progress.id != id {
            return Err(format!(
                "another move is not finished: vault {} from {} to {}; run `cerbo vault move {}` to finish it first",
                progress.id,
                progress.from.display(),
                progress.to.display(),
                progress.id
            ));
        }
        let same_target = to.as_ref().is_none_or(|t| same_path(t, &progress.to));
        if same_target {
            let _lease = close(id, &progress.from)?;
            return resume(ctx, progress, hooks);
        }
        if progress.state != State::Copying {
            return Err(format!(
                "the move of this vault to {} is not finished; run `cerbo vault move {id}` without a path to finish it first",
                progress.to.display()
            ));
        }
        // Still copying elsewhere: the source is complete, so the partial
        // copy goes and the new move starts from scratch.
        remove_if_exists(&staging_path(&progress.to))?;
        clear(ctx)?;
    }

    let vault = crate::vault::registered_with_id(ctx, id)?.ok_or_else(|| format!("no registered vault has the id {id}"))?;
    let from = std::fs::canonicalize(&vault.path)
        .map_err(|e| format!("Cannot find the vault folder {}: {e}", vault.path.display()))?;
    crate::layout::require_vault(&from)?;
    let to = match to {
        Some(to) => to,
        None => crate::storage::vault_dir(&crate::storage::storage_dir(ctx)?, &vault.name)?,
    };
    if !crate::vault_folder::has_suffix(&to) {
        return Err(format!(
            "cannot move the vault to {}: a vault folder must end in {}, for example {}",
            to.display(),
            crate::vault_folder::SUFFIX,
            crate::vault_folder::suggested_path(&to, None)?.display()
        ));
    }
    let to = resolve_existing_parent(&to);
    refuse(&from, &to)?;

    let _lease = close(id, &from)?;
    let parent = to.parent().ok_or_else(|| format!("{} has no parent folder", to.display()))?;
    std::fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
    let same_fs = !hooks.force_copy && same_filesystem(&from, parent);
    let state = if same_fs { State::Renaming } else { State::Copying };
    let progress = Progress { id: id.to_string(), from, to, state };
    save(ctx, &progress)?;
    let mut report = resume(ctx, progress, hooks)?;
    report.resumed = false;
    Ok(report)
}

/// The checks of design D4 step 1 that need no daemon: nothing is changed
/// when one fails.
fn refuse(from: &Path, to: &Path) -> Result<(), String> {
    if same_path(from, to) {
        return Err(format!("the vault is in {} already", from.display()));
    }
    if to.starts_with(from) {
        return Err(format!("cannot move the vault into its own folder ({})", to.display()));
    }
    if from.starts_with(to) {
        return Err(format!("cannot move the vault into a folder around it ({})", to.display()));
    }
    if let Some((how, outer)) = outer_repository(from).map_err(|e| format!("cannot move the vault: {e}"))? {
        return Err(format!(
            "cannot move the vault: it belongs to the repository at {} ({how} it); move it with that repository",
            outer.display()
        ));
    }
    if sync_in_progress(from) {
        return Err("cannot move the vault: a sync waits on conflicts; resolve or abort it first".to_string());
    }
    match std::fs::symlink_metadata(to) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("Cannot look at {}: {e}", to.display())),
        Ok(meta) if !meta.is_dir() => return Err(format!("cannot move the vault to {}: it exists and is not a folder", to.display())),
        Ok(_) => {
            let mut entries = std::fs::read_dir(to).map_err(|e| format!("Cannot read {}: {e}", to.display()))?;
            if entries.next().is_some() {
                return Err(format!("cannot move the vault to {}: the folder is not empty", to.display()));
            }
        }
    }
    let staging = staging_path(to);
    if std::fs::symlink_metadata(&staging).is_ok() {
        return Err(format!(
            "cannot move the vault to {}: {} exists and is not from a move Cerbo knows of; remove it first",
            to.display(),
            staging.display()
        ));
    }
    Ok(())
}

/// Move the vault folder `from`, which is not registered because its name
/// lacks `.cerbo` (spec `vault-storage`, "Move a vault", scenario "Rename in
/// place"), to `to` (default: `<storage>/<slug of its folder name>.cerbo`),
/// and register it there under its folder name. It is registered first, so
/// the move is the resumable [`move_vault`]; a refused move unregisters it
/// again.
pub fn move_unregistered<L>(
    ctx: &CerboContext,
    from: &Path,
    to: Option<&Path>,
    close: impl FnOnce(&str, &Path) -> Result<L, String>,
) -> Result<(MoveReport, String), String> {
    let from = std::fs::canonicalize(from).map_err(|e| format!("Cannot find the vault folder {}: {e}", from.display()))?;
    crate::layout::require_vault(&from)?;
    let name = from
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{} has no folder name", from.display()))?;
    let id = crate::vault_identity::ensure(&from, crate::vault_identity::new_id)?
        .ok_or_else(|| format!("{} has no vault id", from.display()))?;
    if let Some(existing) = crate::vault::registered_with_id(ctx, &id)? {
        return Err(format!(
            "{} has the vault id {id} of the registered vault {} in {}; it looks like a copy of that vault",
            from.display(),
            existing.name,
            existing.path.display()
        ));
    }
    crate::vault::register_with_id(ctx, name.clone(), from.clone(), id.clone())?;
    match move_vault(ctx, &id, to, close) {
        Ok(report) => Ok((report, name)),
        Err(e) => {
            let _ = crate::vault::vault_remove(ctx, id);
            Err(e)
        }
    }
}

/// What [`rename_vault`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameReport {
    pub id: String,
    pub name: String,
    pub previous_name: String,
    /// The folder before and after; equal when it was kept.
    pub from: PathBuf,
    pub to: PathBuf,
}

/// Rename the registered vault `id` to `name` (spec `vault-folder-name`,
/// "Rename a vault with its folder"): its folder becomes `<new slug>.cerbo`
/// in the same parent (in storage, the first free one), with the resumable
/// [`move_vault`], then the registry name and the README heading change.
/// A vault inside another repository, or one whose slug stays the same,
/// keeps its folder. Outside storage an existing folder of that name is
/// refused, changing nothing.
pub fn rename_vault<L>(
    ctx: &CerboContext,
    id: &str,
    name: &str,
    close: impl FnOnce(&str, &Path) -> Result<L, String>,
) -> Result<RenameReport, String> {
    let name = name.trim();
    let slug = crate::vault_folder::slug(name)?;
    let vault = crate::vault::registered_with_id(ctx, id)?.ok_or_else(|| format!("no registered vault has the id {id}"))?;
    let from = std::fs::canonicalize(&vault.path)
        .map_err(|e| format!("Cannot find the vault folder {}: {e}", vault.path.display()))?;
    crate::layout::require_vault(&from)?;
    let keeps_folder =
        crate::vault_folder::stem(&from) == Some(slug.as_str()) || crate::vault_folder::is_exempt(&from);
    let to = if keeps_folder {
        from.clone()
    } else {
        let parent = from.parent().ok_or_else(|| format!("{} has no parent folder", from.display()))?;
        let storage = crate::storage::resolve(&ctx.config_dir, &crate::storage::Places::from_env())
            .ok()
            .and_then(|s| std::fs::canonicalize(s).ok());
        let to = if storage.as_deref() == Some(parent) {
            crate::vault_folder::free_folder(parent, &slug)
        } else {
            parent.join(format!("{slug}{}", crate::vault_folder::SUFFIX))
        };
        if to.symlink_metadata().is_ok() {
            return Err(format!("cannot rename the vault to {name:?}: the folder {} exists already", to.display()));
        }
        move_vault(ctx, id, Some(&to), close)?.to
    };
    crate::vault::set_vault_name(ctx, id, name)?;
    if let Err(e) = crate::guide::rename_readme(&to, name) {
        eprintln!("Warning: {e}");
    }
    Ok(RenameReport { id: id.to_string(), name: name.to_string(), previous_name: vault.name, from, to })
}

/// Rename every registered vault folder in storage that is named by its id
/// (as earlier builds placed them) to `<storage>/<slug of its name>.cerbo`
/// (spec `vault-storage`, "Vault folder in storage"; design D4 of
/// `cerbo-vault-folder-suffix`), each with the resumable [`move_vault`].
/// Returns one line per vault renamed (`old -> new`) and one warning per
/// vault that could not be, for the caller to print; nothing fails the
/// caller. Does nothing while another move is unfinished, or when the
/// storage folder cannot be resolved.
pub fn rename_id_folders<L>(
    ctx: &CerboContext,
    mut close: impl FnMut(&str, &Path) -> Result<L, String>,
) -> (Vec<String>, Vec<String>) {
    let (mut renamed, mut warnings) = (Vec::new(), Vec::new());
    // Another process runs the pass (or a move) now: it renames them.
    let Ok(Some(_lock)) = take_lock(ctx, false) else {
        return (renamed, warnings);
    };
    let Ok(storage) = crate::storage::resolve(&ctx.config_dir, &crate::storage::Places::from_env()) else {
        return (renamed, warnings);
    };
    let Ok(storage) = std::fs::canonicalize(&storage) else {
        return (renamed, warnings);
    };
    if !matches!(pending(ctx), Ok(None)) {
        return (renamed, warnings);
    }
    let Ok(listed) = crate::vault::list_all_vaults(ctx) else {
        return (renamed, warnings);
    };
    for vault in listed {
        let Ok(path) = std::fs::canonicalize(&vault.path) else { continue };
        let named_by_id = path.parent() == Some(storage.as_path())
            && path.file_name().and_then(|n| n.to_str()).is_some_and(|n| uuid::Uuid::parse_str(n).is_ok());
        if !named_by_id {
            continue;
        }
        match move_locked(ctx, &vault.id, None, &mut close, Hooks::default()) {
            Ok(report) => renamed.push(format!("{} -> {}", report.from.display(), report.to.display())),
            Err(e) => warnings.push(format!("the vault {} stays in {}: {e}", vault.name, path.display())),
        }
    }
    (renamed, warnings)
}

/// The repository the vault at `root` is part of, when it is inside another
/// one (a submodule, a nested repository, or tracked by an outer one), with
/// how it is part of it: such a vault is never moved (design D4 step 1) and
/// keeps any folder name (spec `vault-folder-name`). `None` for a vault that is its own
/// repository or not in git.
pub fn outer_repository(root: &Path) -> Result<Option<(&'static str, PathBuf)>, String> {
    use crate::git::{GitState, RepoKind};
    Ok(match crate::git::detect(root).map_err(|e| e.to_string())? {
        GitState::Backed(RepoKind::Plain) | GitState::NotGit => None,
        GitState::Backed(RepoKind::Submodule { outer }) | GitState::UninitialisedSubmodule { outer, .. } => {
            Some(("a submodule of", outer))
        }
        GitState::Backed(RepoKind::Nested { outer }) => Some(("a repository nested in", outer)),
        GitState::OuterTracked { outer } => Some(("tracked by", outer)),
    })
}

/// Whether a sync of the vault at `root` stopped on conflicts
/// (`cerbo-sync.toml` in its git directory).
fn sync_in_progress(root: &Path) -> bool {
    if !root.join(".git").exists() {
        return false;
    }
    match git2::Repository::open(root) {
        Ok(repo) => repo.path().join(crate::git::sync::SYNC_STATE_FILE).exists(),
        Err(_) => false,
    }
}

/// Run (or finish) the move recorded in `progress` from its state on.
fn resume(ctx: &CerboContext, mut progress: Progress, hooks: Hooks) -> Result<MoveReport, String> {
    let method = match progress.state {
        State::Renaming => Method::Rename,
        State::Copying | State::Copied => Method::Copy,
        // Placed: a copy leaves the source behind until the end.
        State::Placed | State::Registered if exists(&progress.from) => Method::Copy,
        State::Placed | State::Registered => Method::Rename,
    };
    // A finished copy is trusted only while the lease that closed the
    // source is held. Here the move resumes under a new lease: until the
    // registry names the copy, the source was the live vault meanwhile (the
    // daemon served it again, the CLI wrote to it), so the copy may be stale.
    // It goes and the copy starts again.
    let stale_copy = match progress.state {
        State::Copied => true,
        State::Placed => method == Method::Copy && !registry_names(ctx, &progress.id, &progress.to)?,
        _ => false,
    };
    if stale_copy {
        remove_if_exists(&staging_path(&progress.to))?;
        if progress.state == State::Placed {
            remove_if_exists(&progress.to)?;
        }
        progress.state = State::Copying;
        save(ctx, &progress)?;
    }
    let stop = |state: State| if hooks.stop_at == Some(state) { Err(INTERRUPTED.to_string()) } else { Ok(()) };
    loop {
        match progress.state {
            State::Renaming => {
                stop(State::Renaming)?;
                if holds_vault(&progress.to, &progress.id) && !exists(&progress.from) {
                    // Renamed before the interruption.
                } else {
                    std::fs::rename(&progress.from, &progress.to).map_err(|e| {
                        format!("Cannot move {} to {}: {e}", progress.from.display(), progress.to.display())
                    })?;
                    sync_dir(progress.to.parent());
                }
                progress.state = State::Placed;
            }
            State::Copying => {
                stop(State::Copying)?;
                let staging = staging_path(&progress.to);
                // A copy cut short is never trusted: it starts again.
                remove_if_exists(&staging)?;
                copy_tree(&progress.from, &staging, hooks.stop_after_files)?;
                progress.state = State::Copied;
            }
            State::Copied => {
                stop(State::Copied)?;
                let staging = staging_path(&progress.to);
                if exists(&staging) {
                    // An empty target folder is replaced; anything else in it
                    // was refused before the copy started.
                    if is_empty_dir(&progress.to) {
                        std::fs::remove_dir(&progress.to)
                            .map_err(|e| format!("Cannot replace {}: {e}", progress.to.display()))?;
                    }
                    std::fs::rename(&staging, &progress.to).map_err(|e| {
                        format!("Cannot move {} to {}: {e}", staging.display(), progress.to.display())
                    })?;
                    sync_dir(progress.to.parent());
                } else if !holds_vault(&progress.to, &progress.id) {
                    return Err(format!(
                        "the copy of the vault in {} is gone; the vault is still in {}",
                        staging.display(),
                        progress.from.display()
                    ));
                }
                progress.state = State::Placed;
            }
            State::Placed => {
                stop(State::Placed)?;
                if !holds_vault(&progress.to, &progress.id) {
                    return Err(format!("{} does not hold the vault {}; the move cannot go on", progress.to.display(), progress.id));
                }
                point_registry_at(ctx, &progress.id, &progress.to)?;
                progress.state = State::Registered;
            }
            State::Registered => {
                stop(State::Registered)?;
                // The registry points at the complete copy; only now does the
                // source go.
                if exists(&progress.from) && !same_path(&progress.from, &progress.to) {
                    std::fs::remove_dir_all(&progress.from)
                        .map_err(|e| format!("Cannot remove the old folder {}: {e}", progress.from.display()))?;
                }
                clear(ctx)?;
                let active = crate::state::load_state(ctx)
                    .map(|st| st.active_vault_id.as_deref() == Some(progress.id.as_str()))
                    .unwrap_or(false);
                return Ok(MoveReport {
                    id: progress.id,
                    from: progress.from,
                    to: progress.to,
                    method,
                    resumed: true,
                    active,
                });
            }
        }
        save(ctx, &progress)?;
    }
}

/// Whether any registry entry (manual or auto) with `id` names `path`.
fn registry_names(ctx: &CerboContext, id: &str, path: &Path) -> Result<bool, String> {
    let manual = crate::vault::load_vaults(ctx)?;
    let auto = crate::vault::load_auto_vaults(ctx)?;
    Ok(manual.vaults.iter().chain(auto.vaults.iter()).any(|v| v.id == id && same_path(&v.path, path)))
}

/// Point every registry entry (manual and auto) with `id` at `to`.
fn point_registry_at(ctx: &CerboContext, id: &str, to: &Path) -> Result<(), String> {
    use crate::vault::{load_auto_vaults, load_vaults, save_auto_vaults, save_vaults};
    let mut found = false;
    let mut manual = load_vaults(ctx)?;
    if manual.vaults.iter().any(|v| v.id == id) {
        for v in manual.vaults.iter_mut().filter(|v| v.id == id) {
            v.path = to.to_path_buf();
        }
        save_vaults(ctx, &manual)?;
        found = true;
    }
    let mut auto = load_auto_vaults(ctx)?;
    if auto.vaults.iter().any(|v| v.id == id) {
        for v in auto.vaults.iter_mut().filter(|v| v.id == id) {
            v.path = to.to_path_buf();
        }
        save_auto_vaults(ctx, &auto)?;
        found = true;
    }
    if !found {
        return Err(format!("no registered vault has the id {id}; it is now in {}", to.display()));
    }
    Ok(())
}

/// Copy the folder `from` to `dest` (which must not exist): folders, files
/// with their permissions, and symlinks as symlinks. Every file and folder is
/// synced, so the copy is on disk before the source goes.
fn copy_tree(from: &Path, dest: &Path, stop_after_files: Option<usize>) -> Result<(), String> {
    let err = |p: &Path, e: std::io::Error| format!("Cannot copy {}: {e}", p.display());
    let mut files = 0usize;
    let mut dirs: Vec<PathBuf> = Vec::new();
    for entry in walkdir::WalkDir::new(from).follow_links(false).sort_by_file_name() {
        let entry = entry.map_err(|e| format!("Cannot read {}: {e}", from.display()))?;
        let rel = entry.path().strip_prefix(from).expect("walkdir stays under its root");
        let target = dest.join(rel);
        let kind = entry.file_type();
        if kind.is_dir() {
            std::fs::create_dir(&target).map_err(|e| err(entry.path(), e))?;
            let perms = entry.metadata().map_err(|e| format!("Cannot read {}: {e}", entry.path().display()))?.permissions();
            std::fs::set_permissions(&target, perms).map_err(|e| err(entry.path(), e))?;
            dirs.push(target);
        } else if kind.is_symlink() {
            let link = std::fs::read_link(entry.path()).map_err(|e| err(entry.path(), e))?;
            make_symlink(&link, &target, entry.path()).map_err(|e| err(entry.path(), e))?;
        } else if kind.is_file() {
            if stop_after_files.is_some_and(|n| files >= n) {
                return Err(INTERRUPTED.to_string());
            }
            std::fs::copy(entry.path(), &target).map_err(|e| err(entry.path(), e))?;
            // Read-only is enough to sync, and git objects are read-only.
            std::fs::File::open(&target)
                .and_then(|f| f.sync_all())
                .map_err(|e| err(entry.path(), e))?;
            files += 1;
        } else {
            return Err(format!(
                "cannot move the vault: {} is neither a file, a folder nor a symlink",
                entry.path().display()
            ));
        }
    }
    for dir in dirs.iter().rev() {
        sync_dir(Some(dir));
    }
    sync_dir(dest.parent());
    Ok(())
}

/// Recreate the symlink `source` (pointing at `link`) at `at`.
#[cfg(unix)]
fn make_symlink(link: &Path, at: &Path, _source: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(link, at)
}

/// Recreate the symlink `source` (pointing at `link`) at `at`: a folder
/// link (the `cerbo/` tree) stays a folder link.
#[cfg(windows)]
fn make_symlink(link: &Path, at: &Path, source: &Path) -> std::io::Result<()> {
    use std::os::windows::fs::FileTypeExt;
    if std::fs::symlink_metadata(source)?.file_type().is_symlink_dir() {
        std::os::windows::fs::symlink_dir(link, at)
    } else {
        std::os::windows::fs::symlink_file(link, at)
    }
}

/// fsync a folder so the names in it are on disk. Best effort: not every
/// platform can open a folder for that.
fn sync_dir(dir: Option<&Path>) {
    if let Some(dir) = dir
        && let Ok(f) = std::fs::File::open(dir)
    {
        let _ = f.sync_all();
    }
}

#[cfg(unix)]
fn same_filesystem(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_filesystem(_a: &Path, _b: &Path) -> bool {
    // Without a device number the copy path is always safe.
    false
}

/// `path` with its longest existing ancestor resolved (symlinks, `..`), so
/// it compares with canonical paths before it exists.
fn resolve_existing_parent(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut cur = path.to_path_buf();
    loop {
        if let Ok(canon) = std::fs::canonicalize(&cur) {
            return rest.into_iter().rev().fold(canon, |acc: PathBuf, part| acc.join(part));
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                cur = parent.to_path_buf();
            }
            _ => return path.to_path_buf(),
        }
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    resolve_existing_parent(a) == resolve_existing_parent(b)
}

fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

fn is_empty_dir(path: &Path) -> bool {
    std::fs::read_dir(path).is_ok_and(|mut d| d.next().is_none())
}

/// Whether `root` holds the vault `id` (its `cerbo.toml` says so).
fn holds_vault(root: &Path, id: &str) -> bool {
    crate::vault_identity::read(root).ok().flatten().as_deref() == Some(id)
}

fn remove_if_exists(path: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Cannot remove {}: {e}", path.display())),
    }
}

/// Close the vault `id` in the daemon at `paths` when one runs
/// ([`crate::rpc::Call::VaultClose`]): the returned connection keeps it
/// closed until dropped. `Ok(None)` when no daemon runs, or it does not
/// know the vault. A daemon that runs but cannot be asked (another protocol
/// version, not answering) refuses the move: moving the folder behind its
/// back would break its write queue.
#[cfg(unix)]
pub fn close_in_daemon(
    paths: &crate::daemon_paths::DaemonPaths,
    id: &str,
) -> Result<Option<crate::rpc::client::Client>, String> {
    use crate::rpc::client::{Client, ConnectError};
    use crate::rpc::ClientKind;
    match Client::connect(&paths.socket, ClientKind::Cli, Some("cerbo")) {
        Ok(client) => close_with(client, id),
        Err(ConnectError::Unavailable(_)) if !paths.daemon_alive() => Ok(None),
        Err(e) => Err(format!(
            "cannot move the vault: the running daemon cannot be asked to close it ({e}); \
             stop it with `cerbo daemon stop` and try again"
        )),
    }
}

/// [`close_in_daemon`] on a connection already made.
#[cfg(unix)]
pub fn close_with(
    mut client: crate::rpc::client::Client,
    id: &str,
) -> Result<Option<crate::rpc::client::Client>, String> {
    use crate::rpc::{Call, CODE_UNKNOWN_VAULT};
    match client.call(Call::VaultClose { vault: id.to_string() }) {
        Ok(_) => Ok(Some(client)),
        Err(e) if e.code == CODE_UNKNOWN_VAULT => Ok(None),
        Err(e) => Err(format!("cannot move the vault: {}", e.message)),
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use crate::vault::{load_auto_vaults, save_auto_vaults, vault_list, Vault, VaultsFile};
    use std::fs;
    use tempfile::TempDir;

    struct Env {
        tmp: TempDir,
        ctx: CerboContext,
        storage: PathBuf,
    }

    fn env() -> Env {
        let tmp = TempDir::new().unwrap();
        let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
        let storage = tmp.path().join("storage");
        fs::create_dir_all(&ctx.config_dir).unwrap();
        fs::write(
            crate::storage::settings_path(&ctx.config_dir),
            format!("vaults_dir = {:?}\n", storage.display().to_string()),
        )
        .unwrap();
        Env { tmp, ctx, storage }
    }

    impl Env {
        /// A registered vault `Braindump` in `<tmp>/Sync/Cerbo/Braindump`
        /// with a page, a symlink tree and (with `git`) a repository.
        fn vault(&self, git: bool) -> Vault {
            let root = self.tmp.path().join("Sync/Cerbo/braindump.cerbo");
            let (vault, _) =
                crate::vault::vault_create_named(&self.ctx, "Braindump".into(), Some(&root), false).unwrap();
            let obj = crate::layout::object_dir(&vault.path, "11111111-1111-1111-1111-111111111111");
            fs::create_dir_all(&obj).unwrap();
            fs::write(obj.join(crate::layout::PAGE_FILE), "# Hello\n\n137\n").unwrap();
            fs::create_dir_all(crate::layout::symlink_dir(&vault.path)).unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(
                "../vault/11111111-1111-1111-1111-111111111111/page.md",
                crate::layout::symlink_dir(&vault.path).join("Hello.md"),
            )
            .unwrap();
            if git {
                let repo = git2::Repository::init(&vault.path).unwrap();
                let mut index = repo.index().unwrap();
                index.add_all(["cerbo.toml", "vault"], git2::IndexAddOption::DEFAULT, None).unwrap();
                index.write().unwrap();
                let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
                let sig = git2::Signature::now("T", "t@example.com").unwrap();
                repo.commit(Some("HEAD"), &sig, &sig, "first", &tree, &[]).unwrap();
            }
            vault
        }

        fn default_target(&self, id: &str) -> PathBuf {
            {
            let _ = id;
            crate::storage::storage_dir(&self.ctx).unwrap().canonicalize().unwrap().join("braindump.cerbo")
        }
        }

        fn registered_path(&self, id: &str) -> PathBuf {
            vault_list(&self.ctx).unwrap().vaults.into_iter().find(|v| v.id == id).unwrap().path
        }
    }

    fn no_daemon(_: &str, _: &Path) -> Result<(), String> {
        Ok(())
    }

    fn head(root: &Path) -> String {
        git2::Repository::open(root).unwrap().head().unwrap().peel_to_commit().unwrap().id().to_string()
    }

    fn assert_moved(env: &Env, vault: &Vault, to: &Path) {
        assert!(!vault.path.exists(), "the old folder is gone");
        assert!(holds_vault(to, &vault.id));
        assert_eq!(
            fs::read_to_string(crate::layout::object_dir(to, "11111111-1111-1111-1111-111111111111").join("page.md"))
                .unwrap(),
            "# Hello\n\n137\n"
        );
        assert_eq!(env.registered_path(&vault.id), to);
        assert!(pending(&env.ctx).unwrap().is_none(), "move.toml is gone");
        assert!(!staging_path(to).exists(), "no staging folder is left");
        if to.parent() == env.storage.canonicalize().ok().as_deref() {
            assert_eq!(fs::read_dir(to.parent().unwrap()).unwrap().count(), 1, "nothing else is left in storage");
        }
        #[cfg(unix)]
        assert_eq!(
            fs::read_to_string(crate::layout::symlink_dir(to).join("Hello.md")).unwrap(),
            "# Hello\n\n137\n",
            "the relative symlink tree still works"
        );
    }

    #[test]
    fn move_into_storage_by_rename_keeps_the_git_history() {
        // Scenario "Move into storage".
        let env = env();
        let vault = env.vault(true);
        let before = head(&vault.path);
        let mut asked = Vec::new();
        let report = move_vault(&env.ctx, &vault.id, None, |id, from| {
            asked.push((id.to_string(), from.to_path_buf()));
            Ok(())
        })
        .unwrap();
        let to = env.default_target(&vault.id);
        assert_eq!(report.to, to);
        assert_eq!(report.method, Method::Rename);
        assert!(!report.resumed);
        assert!(report.active, "the first vault is the active one and stays so");
        assert_eq!(asked, [(vault.id.clone(), vault.path.clone())], "the daemon is asked to close it once");
        assert_moved(&env, &vault, &to);
        assert_eq!(head(&to), before, "git log shows the same commits");
        assert_eq!(
            crate::state::load_state(&env.ctx).unwrap().active_vault_id.as_deref(),
            Some(vault.id.as_str())
        );
    }

    #[test]
    fn move_across_filesystems_copies_then_deletes_the_source() {
        let env = env();
        let vault = env.vault(true);
        let before = head(&vault.path);
        let hooks = Hooks { force_copy: true, ..Hooks::default() };
        let report = move_vault_with(&env.ctx, &vault.id, None, no_daemon, hooks).unwrap();
        let to = env.default_target(&vault.id);
        assert_eq!(report.method, Method::Copy);
        assert_moved(&env, &vault, &to);
        assert_eq!(head(&to), before);
        let repo = git2::Repository::open(&to).unwrap();
        let changed = git2::Status::WT_MODIFIED | git2::Status::WT_DELETED | git2::Status::WT_TYPECHANGE;
        assert!(repo.statuses(None).unwrap().iter().all(|s| !s.status().intersects(changed)), "the copy is clean");
    }

    #[test]
    fn move_to_an_explicit_path_and_into_an_empty_folder() {
        let env = env();
        let vault = env.vault(false);
        let to = env.tmp.path().join("elsewhere/notes.cerbo");
        fs::create_dir_all(&to).unwrap();
        let report = move_vault(&env.ctx, &vault.id, Some(&to), no_daemon).unwrap();
        assert_eq!(report.to, to.canonicalize().unwrap());
        assert_moved(&env, &vault, &report.to);
    }

    #[test]
    fn an_auto_registered_vault_is_moved_in_the_auto_list() {
        let env = env();
        let root = env.tmp.path().join("auto-vault.cerbo");
        crate::vault::vault_init(&env.ctx.cache_dir, &root, false).unwrap();
        let id = crate::vault_identity::read(&root).unwrap().unwrap();
        save_auto_vaults(
            &env.ctx,
            &VaultsFile { vaults: vec![Vault { id: id.clone(), name: "Auto".into(), path: root.clone(), is_auto: true }] },
        )
        .unwrap();
        let report = move_vault(&env.ctx, &id, None, no_daemon).unwrap();
        assert_eq!(load_auto_vaults(&env.ctx).unwrap().vaults[0].path, report.to);
        assert!(crate::vault::load_vaults(&env.ctx).unwrap().vaults.is_empty());
    }

    /// Refusals change nothing: the folder, the registry and `move.toml`.
    fn assert_untouched(env: &Env, vault: &Vault) {
        assert!(holds_vault(&vault.path, &vault.id));
        assert_eq!(env.registered_path(&vault.id), vault.path);
        assert!(pending(&env.ctx).unwrap().is_none());
    }

    #[test]
    fn refuses_a_target_that_is_not_empty() {
        let env = env();
        let vault = env.vault(false);
        let to = env.tmp.path().join("full.cerbo");
        fs::create_dir_all(&to).unwrap();
        fs::write(to.join("x"), "137").unwrap();
        let err = move_vault(&env.ctx, &vault.id, Some(&to), no_daemon).unwrap_err();
        assert!(err.contains("not empty"), "{err}");
        assert_untouched(&env, &vault);
        assert_eq!(fs::read_to_string(to.join("x")).unwrap(), "137");
    }

    #[test]
    fn refuses_a_submodule_vault() {
        // Scenario "Submodule vault".
        let env = env();
        let project = env.tmp.path().join("project");
        let outer = git2::Repository::init(&project).unwrap();
        let sig = git2::Signature::now("T", "t@example.com").unwrap();
        // The vault's own repository, added to the project as a submodule.
        let upstream = env.tmp.path().join("upstream");
        crate::vault::vault_init(&env.ctx.cache_dir, &upstream, false).unwrap();
        {
            let repo = git2::Repository::init(&upstream).unwrap();
            let mut index = repo.index().unwrap();
            index.add_all(["cerbo.toml"], git2::IndexAddOption::DEFAULT, None).unwrap();
            let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
            repo.commit(Some("HEAD"), &sig, &sig, "vault", &tree, &[]).unwrap();
        }
        let mut sub = outer.submodule(&upstream.display().to_string(), Path::new("notes"), true).unwrap();
        sub.clone(None).unwrap();
        sub.add_finalize().unwrap();
        let root = project.join("notes");
        let vault = crate::vault::vault_add(&env.ctx, "Notes".into(), root.display().to_string()).unwrap();
        let vault = Vault { path: root.canonicalize().unwrap(), ..vault };
        let mut called = false;
        let err = move_vault(&env.ctx, &vault.id, None, |_, _| {
            called = true;
            Ok(())
        })
        .unwrap_err();
        assert!(err.contains("belongs to the repository at") && err.contains("project"), "{err}");
        assert!(!called, "the daemon is not asked when the move is refused");
        assert!(holds_vault(&root, &vault.id));
        assert!(pending(&env.ctx).unwrap().is_none());
        assert!(!env.storage.join(&vault.id).exists());
    }

    #[test]
    fn refuses_a_vault_tracked_by_an_outer_repository() {
        let env = env();
        let project = env.tmp.path().join("Sync");
        let outer = git2::Repository::init(&project).unwrap();
        let vault = env.vault(false);
        let mut index = outer.index().unwrap();
        index.add_all(["Cerbo"], git2::IndexAddOption::DEFAULT, None).unwrap();
        index.write().unwrap();
        let err = move_vault(&env.ctx, &vault.id, None, no_daemon).unwrap_err();
        assert!(err.contains("belongs to the repository at"), "{err}");
        assert_untouched(&env, &vault);
    }

    #[test]
    fn refuses_while_a_sync_waits_on_conflicts() {
        let env = env();
        let vault = env.vault(true);
        let git_dir = git2::Repository::open(&vault.path).unwrap().path().to_path_buf();
        fs::write(git_dir.join(crate::git::sync::SYNC_STATE_FILE), "version = 1\n").unwrap();
        let err = move_vault(&env.ctx, &vault.id, None, no_daemon).unwrap_err();
        assert!(err.contains("sync"), "{err}");
        assert_untouched(&env, &vault);
    }

    #[test]
    fn refuses_when_the_daemon_says_the_vault_is_in_use() {
        let env = env();
        let vault = env.vault(false);
        let err = move_vault(&env.ctx, &vault.id, None, |_, _| -> Result<(), String> {
            Err("cannot move the vault: 1 agent session(s) run in it".into())
        })
        .unwrap_err();
        assert!(err.contains("agent session"), "{err}");
        assert_untouched(&env, &vault);
        assert!(!env.storage.join(&vault.id).exists());
    }

    #[test]
    fn refuses_moving_into_itself_or_where_it_is() {
        let env = env();
        let vault = env.vault(false);
        assert!(move_vault(&env.ctx, &vault.id, Some(&vault.path.join("inner")), no_daemon).is_err());
        assert!(move_vault(&env.ctx, &vault.id, Some(&vault.path), no_daemon).unwrap_err().contains("already"));
        assert!(move_vault(&env.ctx, "137", None, no_daemon).is_err(), "an unknown id");
        assert_untouched(&env, &vault);
    }

    /// The lease `close` returns lives until the move is over.
    #[test]
    fn the_daemon_lease_is_held_for_the_whole_move() {
        struct Lease(std::rc::Rc<std::cell::Cell<bool>>);
        impl Drop for Lease {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let env = env();
        let vault = env.vault(false);
        let held = std::rc::Rc::new(std::cell::Cell::new(false));
        let lease_flag = held.clone();
        let to = env.default_target(&vault.id);
        let moved = move_vault(&env.ctx, &vault.id, None, |_, _| {
            held.set(true);
            Ok(Lease(lease_flag))
        });
        assert!(moved.is_ok());
        assert!(!held.get(), "released once the move is over");
        assert!(to.exists());
    }

    /// Interrupt a move at `state` (after it was recorded), check that the
    /// vault data is whole somewhere the registry or the source keeps, then
    /// rerun and check the move is finished.
    fn interrupted_at(state: State, force_copy: bool) {
        let env = env();
        let vault = env.vault(true);
        let before = head(&vault.path);
        let to = env.default_target(&vault.id);
        let hooks = Hooks { force_copy, stop_at: Some(state), ..Hooks::default() };
        let err = move_vault_with(&env.ctx, &vault.id, None, no_daemon, hooks).unwrap_err();
        assert_eq!(err, INTERRUPTED);
        let progress = pending(&env.ctx).unwrap().expect("move.toml records the move");
        assert_eq!(progress.state, state);
        assert_eq!((progress.from.as_path(), progress.to.as_path()), (vault.path.as_path(), to.as_path()));
        // The vault is whole where the registry points, or (renamed, not yet
        // registered) where move.toml says it went: never only in a partial
        // copy.
        let registered = env.registered_path(&vault.id);
        let whole = if holds_vault(&registered, &vault.id) { registered.clone() } else { progress.to.clone() };
        assert!(
            holds_vault(&whole, &vault.id) && (whole == registered || (state == State::Placed && !force_copy)),
            "{state:?}: the vault is whole where the registry points"
        );
        assert_eq!(head(&whole), before);
        if matches!(state, State::Renaming | State::Copying | State::Copied) {
            assert_eq!(registered, vault.path, "{state:?}: the source is still the vault");
        }
        // Another vault cannot start a move meanwhile.
        let other_root = env.tmp.path().join("other.cerbo");
        let other = crate::vault::vault_create_named(&env.ctx, "Other".into(), Some(&other_root), false).unwrap().0;
        let err = move_vault(&env.ctx, &other.id, Some(&env.tmp.path().join("o.cerbo")), no_daemon).unwrap_err();
        assert!(err.contains("another move is not finished"), "{err}");
        // The rerun finishes it.
        let report = move_vault(&env.ctx, &vault.id, None, no_daemon).unwrap();
        assert!(report.resumed);
        assert_eq!(report.to, to);
        assert_moved(&env, &vault, &to);
        assert_eq!(head(&to), before);
    }

    #[test]
    fn interrupted_rename_is_finished_by_a_rerun() {
        interrupted_at(State::Renaming, false);
    }

    #[test]
    fn interrupted_before_copying_is_finished_by_a_rerun() {
        interrupted_at(State::Copying, true);
    }

    #[test]
    fn interrupted_after_the_copy_is_finished_by_a_rerun() {
        interrupted_at(State::Copied, true);
    }

    #[test]
    fn interrupted_before_the_registry_is_finished_by_a_rerun() {
        interrupted_at(State::Placed, true);
        interrupted_at(State::Placed, false);
    }

    #[test]
    fn interrupted_before_deleting_the_source_is_finished_by_a_rerun() {
        interrupted_at(State::Registered, true);
        interrupted_at(State::Registered, false);
    }

    /// A copy left by an interrupted move is stale once the source was
    /// written to: the rerun copies again, so nothing written meanwhile is
    /// lost.
    fn written_after_interruption_at(state: State) {
        let env = env();
        let vault = env.vault(true);
        let hooks = Hooks { force_copy: true, stop_at: Some(state), ..Hooks::default() };
        assert_eq!(move_vault_with(&env.ctx, &vault.id, None, no_daemon, hooks).unwrap_err(), INTERRUPTED);
        assert_eq!(env.registered_path(&vault.id), vault.path, "{state:?}: the source is still the vault");
        // The source is served again and written to before the rerun.
        let page = vault.path.join("written-after-the-copy.md");
        fs::write(&page, "137\n").unwrap();
        let to = env.default_target(&vault.id);
        let report = move_vault(&env.ctx, &vault.id, None, no_daemon).unwrap();
        assert!(report.resumed);
        assert_eq!(report.method, Method::Copy);
        assert_moved(&env, &vault, &to);
        assert_eq!(fs::read_to_string(to.join("written-after-the-copy.md")).unwrap(), "137\n", "{state:?}");
    }

    #[test]
    fn a_write_after_an_interrupted_copy_survives_the_rerun() {
        written_after_interruption_at(State::Copied);
        written_after_interruption_at(State::Placed);
    }

    #[test]
    fn interrupted_copy_leaves_the_source_unchanged_and_a_rerun_completes_it() {
        // Scenario "Interrupted copy across filesystems".
        let env = env();
        let vault = env.vault(true);
        let before = head(&vault.path);
        let snapshot = |root: &Path| -> Vec<(PathBuf, Vec<u8>)> {
            walkdir::WalkDir::new(root)
                .sort_by_file_name()
                .into_iter()
                .map(|e| e.unwrap())
                .filter(|e| e.file_type().is_file())
                .map(|e| (e.path().strip_prefix(root).unwrap().to_path_buf(), fs::read(e.path()).unwrap()))
                .collect()
        };
        let source = snapshot(&vault.path);
        let hooks = Hooks { force_copy: true, stop_after_files: Some(3), ..Hooks::default() };
        assert_eq!(move_vault_with(&env.ctx, &vault.id, None, no_daemon, hooks).unwrap_err(), INTERRUPTED);
        let to = env.default_target(&vault.id);
        assert_eq!(snapshot(&vault.path), source, "the source folder is unchanged");
        assert_eq!(env.registered_path(&vault.id), vault.path);
        assert!(staging_path(&to).exists(), "a partial copy is there");
        assert!(!to.exists());
        assert_eq!(pending(&env.ctx).unwrap().unwrap().state, State::Copying);
        // The rerun throws the partial copy away and copies again.
        let report = move_vault(&env.ctx, &vault.id, None, no_daemon).unwrap();
        assert!(report.resumed);
        assert_eq!(report.method, Method::Copy);
        assert_moved(&env, &vault, &to);
        assert_eq!(snapshot(&to), source);
        assert_eq!(head(&to), before);
    }

    #[test]
    fn a_copy_cut_short_is_rolled_back_when_the_move_goes_elsewhere() {
        let env = env();
        let vault = env.vault(false);
        let hooks = Hooks { force_copy: true, stop_after_files: Some(1), ..Hooks::default() };
        move_vault_with(&env.ctx, &vault.id, None, no_daemon, hooks).unwrap_err();
        let first = env.default_target(&vault.id);
        assert!(staging_path(&first).exists());
        let elsewhere = env.tmp.path().join("elsewhere.cerbo");
        let report = move_vault(&env.ctx, &vault.id, Some(&elsewhere), no_daemon).unwrap();
        assert!(!staging_path(&first).exists(), "the partial copy is gone");
        assert_moved(&env, &vault, &report.to);
    }

    #[test]
    fn a_placed_move_cannot_be_redirected() {
        let env = env();
        let vault = env.vault(false);
        let hooks = Hooks { stop_at: Some(State::Placed), ..Hooks::default() };
        move_vault_with(&env.ctx, &vault.id, None, no_daemon, hooks).unwrap_err();
        let err = move_vault(&env.ctx, &vault.id, Some(&env.tmp.path().join("x.cerbo")), no_daemon).unwrap_err();
        assert!(err.contains("not finished"), "{err}");
        move_vault(&env.ctx, &vault.id, None, no_daemon).unwrap();
    }

    #[test]
    fn staging_is_next_to_the_target() {
        assert_eq!(staging_path(Path::new("/s/137")), PathBuf::from("/s/137.cerbo-move"));
    }

    /// Scenario "Id-named folder" (spec `vault-storage`): a vault an earlier
    /// build placed in `<storage>/<id>/` is renamed to its slug on start,
    /// keeping its id and history; one outside storage is left alone.
    #[test]
    fn id_named_folders_in_storage_are_renamed_to_their_slug() {
        let env = env();
        let id = crate::vault_identity::new_id();
        let storage = crate::storage::storage_dir(&env.ctx).unwrap().canonicalize().unwrap();
        let old = storage.join(&id);
        fs::create_dir_all(&old).unwrap();
        crate::vault::vault_init_with(&env.ctx.cache_dir, &old, false, Some("Second Brain"), Some(&id)).unwrap();
        crate::vault::register_with_id(&env.ctx, "Second Brain".into(), old.clone(), id.clone()).unwrap();
        let outside = env.vault(false);

        let (renamed, warnings) = rename_id_folders(&env.ctx, no_daemon);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(renamed.len(), 1, "{renamed:?}");
        let new = storage.join("second-brain.cerbo");
        assert!(!old.exists());
        assert_eq!(crate::vault_identity::read(&new).unwrap().as_deref(), Some(id.as_str()));
        assert_eq!(env.registered_path(&id), new);
        assert_eq!(env.registered_path(&outside.id), outside.path);

        // A second start has nothing to do.
        let (renamed, warnings) = rename_id_folders(&env.ctx, no_daemon);
        assert!(renamed.is_empty() && warnings.is_empty());
    }

    /// An id-named storage folder with its vault, registered under `name`.
    fn id_named_vault(env: &Env, name: &str) -> (String, PathBuf) {
        let id = crate::vault_identity::new_id();
        let storage = crate::storage::storage_dir(&env.ctx).unwrap().canonicalize().unwrap();
        let old = storage.join(&id);
        fs::create_dir_all(&old).unwrap();
        crate::vault::vault_init_with(&env.ctx.cache_dir, &old, false, Some(name), Some(&id)).unwrap();
        crate::vault::register_with_id(&env.ctx, name.into(), old.clone(), id.clone()).unwrap();
        (id, old)
    }

    #[test]
    fn a_rename_pass_cut_short_is_finished_and_the_next_pass_goes_on() {
        let env = env();
        let (first, first_old) = id_named_vault(&env, "First");
        let (second, second_old) = id_named_vault(&env, "Second");
        let storage = first_old.parent().unwrap().to_path_buf();
        // The pass was cut off half-way through the first rename.
        let hooks = Hooks { stop_at: Some(State::Placed), ..Hooks::default() };
        assert_eq!(move_vault_with(&env.ctx, &first, None, no_daemon, hooks).unwrap_err(), INTERRUPTED);
        // The next start leaves everything to the move that is not finished.
        let (renamed, warnings) = rename_id_folders(&env.ctx, no_daemon);
        assert!(renamed.is_empty() && warnings.is_empty(), "{renamed:?} {warnings:?}");
        assert!(second_old.exists());
        // Finishing it (`cerbo vault move`, the desktop's Finish move) lets the next pass go on.
        move_vault(&env.ctx, &first, None, no_daemon).unwrap();
        assert_eq!(env.registered_path(&first), storage.join("first.cerbo"));
        let (renamed, warnings) = rename_id_folders(&env.ctx, no_daemon);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(renamed.len(), 1, "{renamed:?}");
        assert_eq!(env.registered_path(&second), storage.join("second.cerbo"));
        assert!(!first_old.exists() && !second_old.exists());
    }

    #[test]
    fn a_second_process_skips_the_pass_while_another_holds_the_move_lock() {
        let env = env();
        let (id, old) = id_named_vault(&env, "Notes");
        // Another process (the desktop while `cerboid` starts) holds the lock.
        let held = take_lock(&env.ctx, false).unwrap().expect("the lock is free");
        let (renamed, warnings) = rename_id_folders(&env.ctx, no_daemon);
        assert!(renamed.is_empty() && warnings.is_empty(), "{renamed:?} {warnings:?}");
        assert!(old.exists());
        assert!(take_lock(&env.ctx, false).unwrap().is_none(), "a second handle does not get it");
        drop(held);
        let (renamed, _) = rename_id_folders(&env.ctx, no_daemon);
        assert_eq!(renamed.len(), 1);
        assert_eq!(env.registered_path(&id), old.parent().unwrap().join("notes.cerbo"));
        // Two passes in parallel threads rename it once, never to `notes-2.cerbo`.
        let (other, other_old) = id_named_vault(&env, "Other");
        std::thread::scope(|scope| {
            let a = scope.spawn(|| rename_id_folders(&env.ctx, no_daemon));
            let b = scope.spawn(|| rename_id_folders(&env.ctx, no_daemon));
            let (a, b) = (a.join().unwrap(), b.join().unwrap());
            assert_eq!(a.0.len() + b.0.len(), 1, "{a:?} {b:?}");
            assert!(a.1.is_empty() && b.1.is_empty(), "{a:?} {b:?}");
        });
        assert_eq!(env.registered_path(&other), other_old.parent().unwrap().join("other.cerbo"));
        assert!(!other_old.parent().unwrap().join("other-2.cerbo").exists());
    }

    #[test]
    fn refuses_a_target_without_the_suffix() {
        let env = env();
        let vault = env.vault(false);
        let err = move_vault(&env.ctx, &vault.id, Some(&env.tmp.path().join("plain")), no_daemon).unwrap_err();
        assert!(err.contains("must end in .cerbo") && err.contains("plain.cerbo"), "{err}");
        assert!(vault.path.exists());
    }


    /// Scenario "Rename" (spec `vault-folder-name`).
    #[test]
    fn rename_moves_the_folder_and_heads_the_readme() {
        let env = env();
        let vault = env.vault(true);
        let report = rename_vault(&env.ctx, &vault.id, "Second Brain", no_daemon).unwrap();
        let to = env.tmp.path().canonicalize().unwrap().join("Sync/Cerbo/second-brain.cerbo");
        assert_eq!(report.to, to);
        assert!(!vault.path.exists());
        assert_eq!(env.registered_path(&vault.id), to);
        let listed = vault_list(&env.ctx).unwrap().vaults;
        assert_eq!(listed.iter().find(|v| v.id == vault.id).unwrap().name, "Second Brain");
        let readme = fs::read_to_string(to.join("README.md")).unwrap();
        assert!(readme.contains("\n# Second Brain\n"), "{readme}");

        // Same slug: only the name changes.
        let report = rename_vault(&env.ctx, &vault.id, "second brain", no_daemon).unwrap();
        assert_eq!(report.from, report.to);
    }

    /// Scenario "Rename outside storage onto an existing folder".
    #[test]
    fn rename_onto_an_existing_folder_is_refused() {
        let env = env();
        let vault = env.vault(false);
        fs::create_dir_all(env.tmp.path().join("Sync/Cerbo/ideas.cerbo")).unwrap();
        let err = rename_vault(&env.ctx, &vault.id, "Ideas", no_daemon).unwrap_err();
        assert!(err.contains("ideas.cerbo") && err.contains("exists already"), "{err}");
        assert!(vault.path.exists());
        assert_eq!(vault_list(&env.ctx).unwrap().vaults[0].name, "Braindump");
    }

    /// Scenario "Rename a submodule vault": a vault inside another
    /// repository keeps its folder.
    #[test]
    fn rename_keeps_the_folder_of_a_vault_inside_another_repository() {
        let env = env();
        let outer = git2::Repository::init(env.tmp.path().join("Sync")).unwrap();
        let vault = env.vault(false);
        let mut index = outer.index().unwrap();
        index.add_all(["Cerbo"], git2::IndexAddOption::DEFAULT, None).unwrap();
        index.write().unwrap();
        let report = rename_vault(&env.ctx, &vault.id, "Ideas", no_daemon).unwrap();
        assert_eq!(report.from, report.to);
        assert!(vault.path.exists());
        assert_eq!(vault_list(&env.ctx).unwrap().vaults[0].name, "Ideas");
    }


    /// Scenario "Rename in place": `cerbo vault move ~/notes ~/notes.cerbo`.
    #[test]
    fn an_unregistered_folder_without_the_suffix_is_moved_and_registered() {
        let env = env();
        let from = env.tmp.path().join("notes");
        fs::create_dir_all(&from).unwrap();
        crate::vault::vault_init(&env.ctx.cache_dir, &from, false).unwrap();
        let to = env.tmp.path().join("notes.cerbo");
        let (report, name) = move_unregistered(&env.ctx, &from, Some(&to), no_daemon).unwrap();
        assert_eq!(name, "notes");
        assert!(!from.exists());
        assert_eq!(env.registered_path(&report.id), to.canonicalize().unwrap());
    }

}
