//! The About dialog, the Vault info dialog and the History panel's reads.
//!
//! - [`app_about`]: version, the commit it was built from, build and runtime
//!   details, for the About dialog and bug reports.
//! - [`vault_info`]: path, disk usage, objects by type and the repository
//!   summary of a vault (read-only, computed here off the main thread).
//! - [`git_log`] / [`git_show`]: the commits that changed a page and one
//!   commit's page diffs, through cerboid like every other git operation;
//!   `null` for a vault that is not git-backed.

use crate::agent::{call, CommandError, DaemonLink};
use crate::get_context;
use crate::git_commit::git_backed;
use cerbo_core::rpc::Call;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, State};

/// The commit this build comes from (`build.rs`): a short hash, with
/// `-dirty` for uncommitted changes; `None` when it is not known.
pub const GIT_REV: Option<&str> = option_env!("CERBO_GIT_REV");

/// The committer date of [`GIT_REV`], RFC 3339, when known.
pub const GIT_DATE: Option<&str> = option_env!("CERBO_GIT_DATE");

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AboutInfo {
    pub name: &'static str,
    /// The release version, with build metadata between releases
    /// (`0.1.0+137.g03f65c3`).
    pub version: &'static str,
    pub git_rev: Option<&'static str>,
    pub git_date: Option<&'static str>,
    /// `debug` or `release`.
    pub profile: &'static str,
    pub os: &'static str,
    pub arch: &'static str,
    pub tauri_version: &'static str,
    /// The system webview's version; `None` when it cannot be read.
    pub webview_version: Option<String>,
    /// The cerboid protocol this app speaks.
    pub protocol: u32,
    /// The daemon connection: `connecting`, `connected` or `unavailable`,
    /// with the daemon's version once connected.
    pub daemon: crate::agent::ConnectionStatus,
    pub config_dir: String,
    pub cache_dir: String,
    /// The vault storage folder (spec `vault-storage`); `None` when it cannot
    /// be resolved (a `storage.toml` that does not parse, say).
    pub storage_dir: Option<String>,
    pub license: &'static str,
}

#[tauri::command]
pub fn app_about(app: AppHandle, link: State<'_, DaemonLink>) -> Result<AboutInfo, String> {
    let ctx = get_context(&app)?;
    Ok(AboutInfo {
        name: "Cerbo",
        version: env!("CERBO_VERSION"),
        git_rev: GIT_REV.filter(|r| !r.is_empty()),
        git_date: GIT_DATE.filter(|d| !d.is_empty()),
        profile: if cfg!(debug_assertions) { "debug" } else { "release" },
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        tauri_version: tauri::VERSION,
        webview_version: tauri::webview_version().ok(),
        protocol: cerbo_core::rpc::PROTOCOL_VERSION,
        daemon: link.status(),
        config_dir: ctx.config_dir.to_string_lossy().into_owned(),
        cache_dir: ctx.cache_dir.to_string_lossy().into_owned(),
        storage_dir: cerbo_core::storage::storage_dir(&ctx).ok().map(|d| d.to_string_lossy().into_owned()),
        license: "LGPL-3.0-or-later",
    })
}

/// Vault info of a registered vault. Walks the whole vault folder, so it
/// runs off the main thread.
#[tauri::command(async)]
#[allow(non_snake_case)]
pub fn vault_info(app: AppHandle, vaultId: String) -> Result<cerbo_core::vault_stats::VaultStats, String> {
    let ctx = get_context(&app)?;
    let root = cerbo_core::vault::get_vault_path(&ctx, &vaultId).ok_or_else(|| format!("vault not found: {vaultId}"))?;
    cerbo_core::vault_stats::vault_stats(&ctx, &root)
}

/// The commits that changed object `object`, newest first, at most `limit`
/// (cerboid's `git_log`, each entry with that object's `changes`), or `null`
/// for a vault that is not git-backed.
#[tauri::command]
pub async fn git_log(
    app: AppHandle,
    link: State<'_, DaemonLink>,
    vault_id: String,
    object: Option<String>,
    limit: Option<usize>,
) -> Result<Value, CommandError> {
    if !git_backed(&app, &vault_id).await? {
        return Ok(Value::Null);
    }
    call(link, Call::GitLog { vault: vault_id, object, limit }).await
}

/// One commit with its changed objects and the text diff of each page
/// (cerboid's `git_show`).
#[tauri::command]
pub async fn git_show(link: State<'_, DaemonLink>, vault_id: String, commit: String) -> Result<Value, CommandError> {
    call(link, Call::GitShow { vault: vault_id, commit: Some(commit) }).await
}

/// The object types, their labels and whether they diff (spec
/// `object-types`): the table core holds, so the window keeps no copy.
#[tauri::command]
pub fn object_types() -> Vec<cerbo_core::object::ObjectTypeInfo> {
    cerbo_core::object::ObjectType::table()
}

/// What commit `commit` changed in object `object`'s text files (cerboid's
/// `git_object_versions`; the History tab's Preview).
#[tauri::command]
pub async fn git_object_versions(
    link: State<'_, DaemonLink>,
    vault_id: String,
    object: String,
    commit: Option<String>,
) -> Result<Value, CommandError> {
    call(link, Call::GitObjectVersions { vault: vault_id, object, commit }).await
}

/// Bring object `object` back as commit `commit` left it and commit that as a
/// new commit on top (cerboid's `git_restore`; the History tab's Restore).
#[tauri::command]
pub async fn git_restore(
    link: State<'_, DaemonLink>,
    vault_id: String,
    object: String,
    commit: String,
) -> Result<Value, CommandError> {
    call(link, Call::GitRestore { vault: vault_id, object, commit }).await
}

/// Put object `object` back as the last commit has it, committing nothing
/// (cerboid's `git_discard`; the vault history's Discard changes). Answers
/// `{"result"}`: `reverted`, `trashed`, `restored` or `unchanged`.
#[tauri::command]
pub async fn git_discard(link: State<'_, DaemonLink>, vault_id: String, object: String) -> Result<Value, CommandError> {
    call(link, Call::GitDiscard { vault: vault_id, object }).await
}

/// Remove every entry of the vault trash for good (cerboid's `trash_empty`,
/// spec `object-trash`): `{"removed": n}`.
#[tauri::command]
pub async fn trash_empty(link: State<'_, DaemonLink>, vault_id: String) -> Result<Value, CommandError> {
    call(link, Call::TrashEmpty { vault: vault_id }).await
}
