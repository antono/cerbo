//! Setting the vault's remote (spec `vault-git`, "Set the remote"; change
//! `add-git-setup-in-vault-info`, design D2).
//!
//! Only `origin` is set: nothing is fetched or pushed. A changed URL drops
//! the remote-tracking refs of the old remote, so ahead and behind counts
//! never compare the vault with a repository it no longer syncs with; the
//! next fetch fills them again. The caller clears the vault's announced
//! remote head ([`super::fetch::forget_announced`]) when the URL changed.

use super::{detect, not_backed, redact_credentials, GitError, GitState, REMOTE, SYNC_STATE_FILE};
use git2::Repository;
use std::path::Path;

/// What [`set_remote`] did.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RemoteChange {
    /// The `origin` URL now, for display (no user info).
    pub remote: String,
    /// Whether `origin` was added or its URL replaced; `false` when it
    /// already had this URL.
    pub changed: bool,
    /// Whether an existing `origin` pointed elsewhere and was replaced.
    pub replaced: bool,
}

/// The `origin` URL of the git-backed vault at `root` for display (no user
/// info), or `None` when it has no `origin`.
pub fn remote_url(root: &Path) -> Result<Option<String>, GitError> {
    let repo = open_backed(root)?;
    Ok(origin_url(&repo)?.map(|url| redact_credentials(&url)))
}

/// Set `origin` of the git-backed vault at `root` to `url` (spec "Set the
/// remote"): added when the vault has none, replaced when it points
/// elsewhere (dropping every ref under `refs/remotes/origin/`), left alone
/// when it already has this URL.
///
/// Refused with nothing changed when the URL cannot be used
/// ([`super::check_remote_url`]: SSH, user info), when the vault is not
/// git-backed, and while a sync is stopped on conflicts. The repository
/// around a submodule vault (its `.gitmodules`) is never changed.
pub fn set_remote(root: &Path, url: &str) -> Result<RemoteChange, GitError> {
    super::check_remote_url(url)?;
    let url = url.trim();
    let repo = open_backed(root)?;
    if repo.path().join(SYNC_STATE_FILE).exists() {
        return Err(GitError::SyncInProgress);
    }
    let shown = redact_credentials(url);
    match origin_url(&repo)? {
        Some(current) if current == url => Ok(RemoteChange { remote: shown, changed: false, replaced: false }),
        Some(_) => {
            repo.remote_set_url(REMOTE, url)?;
            drop_tracking_refs(&repo)?;
            Ok(RemoteChange { remote: shown, changed: true, replaced: true })
        }
        None => {
            repo.remote(REMOTE, url)?;
            Ok(RemoteChange { remote: shown, changed: true, replaced: false })
        }
    }
}

/// The repository of the git-backed vault at `root`, opened as it is (HEAD
/// is not attached: setting a remote changes no file).
fn open_backed(root: &Path) -> Result<Repository, GitError> {
    crate::layout::require_vault(root).map_err(GitError::NotAVault)?;
    match detect(root)? {
        GitState::Backed(_) => Ok(Repository::open(root)?),
        other => Err(not_backed(root, other)),
    }
}

/// The raw URL of `origin`, if any.
fn origin_url(repo: &Repository) -> Result<Option<String>, GitError> {
    match repo.find_remote(REMOTE) {
        Ok(remote) => Ok(remote.url().ok().map(str::to_string)),
        Err(e) if e.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Delete every ref under `refs/remotes/origin/` (the old remote's
/// branches and its `HEAD`).
fn drop_tracking_refs(repo: &Repository) -> Result<(), GitError> {
    let names: Vec<String> = repo
        .references_glob(&format!("refs/remotes/{REMOTE}/*"))?
        .filter_map(|r| r.ok().and_then(|r| r.name().ok().map(str::to_string)))
        .collect();
    for name in names {
        match repo.find_reference(&name) {
            Ok(mut reference) => reference.delete()?,
            Err(e) if e.code() == git2::ErrorCode::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
