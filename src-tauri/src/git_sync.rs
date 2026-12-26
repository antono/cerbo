//! Remote changes and sync conflicts in the desktop (change `add-vault-git`,
//! tasks 9.3 and 9.4; spec `vault-git` "Notify about remote changes",
//! "Manual sync", "Conflicts stop sync"; design D8). Every git operation goes
//! through cerboid, like the Commit dialog's.
//!
//! - [`git_watch_remote_changes`]: the window listens for `git-event` now,
//!   so the daemon may announce remote heads to it.
//! - [`git_remote_notification`], [`git_clear_remote_notification`]: the OS
//!   notification of new remote commits, one per vault, shown only while the
//!   window is not focused.
//! - [`git_sync`], [`git_resolve`], [`git_abort`]: the Sync button and the
//!   conflict list's take ours / take theirs / edit, and abort.
//! - [`git_conflicts`]: the conflicts of a stopped sync, also after a restart.

use crate::agent::{call, CommandError, DaemonLink};
use crate::{get_context, remote_notification};
use cerbo_core::git::ConflictKind;
use cerbo_core::rpc::{Call, GitAuth, SshAnswer};
use serde_json::Value;
use std::time::Duration;
use tauri::{AppHandle, Manager, State};

/// How long a sync may take: fetch, merge, attachment downloads and push.
/// Longer than a plain call's minute, as a large attachment takes a while.
pub const SYNC_TIMEOUT: Duration = Duration::from_secs(600);

/// The window listens for `git-event`: from now on the event connection
/// subscribes with `remote_changes`, and the daemon announces each new
/// remote head to it, including one fetched before (the fetch on open).
#[tauri::command]
pub fn git_watch_remote_changes(link: State<'_, DaemonLink>) {
    link.show_remote_changes();
}

/// Show `title` and `body` as the OS notification of the vault's remote
/// changes, in place of the one shown before, when the main window is not
/// focused (spec `vault-git` "One OS notification of remote changes per
/// vault"; the window shows its own notice with the Sync button either way).
/// A focused window withdraws the one shown before, as its count is outdated.
/// Answers whether one was shown. A desktop without a notification service
/// only logs why.
#[tauri::command]
pub async fn git_remote_notification(app: AppHandle, vault_id: String, title: String, body: String) -> bool {
    let focused = app
        .get_webview_window("main")
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false);
    if focused {
        git_clear_remote_notification(app, vault_id).await;
        return false;
    }
    notify(move || remote_notification::show(&app, &vault_id, &title, &body)).await
}

/// Withdraw the OS notification of the vault's remote changes, if one is
/// shown: the vault was synced, or the person chose Later.
#[tauri::command]
pub async fn git_clear_remote_notification(app: AppHandle, vault_id: String) {
    notify(move || remote_notification::withdraw(&app, &vault_id)).await;
}

/// Run `step` off the main thread, as it waits for the notification service.
/// Answers whether it worked; a failure is only logged.
async fn notify(step: impl FnOnce() -> Result<(), String> + Send + 'static) -> bool {
    let result = tauri::async_runtime::spawn_blocking(step).await;
    match result.map_err(|e| e.to_string()).and_then(|r| r) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("Warning: could not update the notification: {e}");
            false
        }
    }
}

/// Run one long call on a connection of its own, so a sync does not hold a
/// pooled connection nor end at the pool's one-minute timeout.
async fn long_call(link: State<'_, DaemonLink>, call: Call, timeout: Duration) -> Result<Value, CommandError> {
    let link = link.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut client = link.connect_fresh()?;
        client.call_with_timeout(call, timeout)
    })
    .await
    .map_err(|e| CommandError::from(format!("the sync did not finish: {e}")))?
    .map_err(Into::into)
}

/// Sync the vault with `origin` (spec `vault-git` "Manual sync"): fetch,
/// merge, push; or, for a sync stopped on conflicts, its conflicts while any
/// is open, else the merge commit and the push. Refused with uncommitted
/// changes (the error says how many), so the window offers to commit first.
/// Answers cerboid's sync report (`{"status": "merged", …}` or `{"status":
/// "conflicts", "conflicts": [...]}`).
///
/// A remote that wants credentials the stored ones do not satisfy fails with
/// the code `auth_required` (spec `vault-git-credentials`, "Asking for
/// credentials"): the window asks for a user name and token and calls again
/// with them. They go to cerboid once, which stores them in the OS
/// credential store only after the sync worked; they never come back.
///
/// For an SSH remote (change `add-ssh-remotes`) it fails with
/// `ssh_passphrase_required` or `ssh_host_unknown`; the window asks and calls
/// again with `passphrase` or `trust_host` (the fingerprint confirmed).
#[tauri::command]
pub async fn git_sync(
    link: State<'_, DaemonLink>,
    vault_id: String,
    username: Option<String>,
    token: Option<String>,
    passphrase: Option<String>,
    trust_host: Option<String>,
) -> Result<Value, CommandError> {
    let auth = typed_auth(username, token);
    let ssh = ssh_answer(passphrase, trust_host);
    long_call(link, Call::GitSync { vault: vault_id, merge_only: false, start: None, auth, ssh }, SYNC_TIMEOUT).await
}

/// The passphrase or confirmed host fingerprint the window's SSH dialogs
/// sent, when either is given.
fn ssh_answer(passphrase: Option<String>, trust_host: Option<String>) -> Option<SshAnswer> {
    let passphrase = passphrase.filter(|p| !p.is_empty());
    let trust_host = trust_host.filter(|t| !t.trim().is_empty());
    (passphrase.is_some() || trust_host.is_some()).then_some(SshAnswer { passphrase, trust_host })
}

/// The user name and token the window's credentials dialog sent, when both
/// are given.
fn typed_auth(username: Option<String>, token: Option<String>) -> Option<GitAuth> {
    match (username, token) {
        (Some(username), Some(token)) if !username.trim().is_empty() && !token.is_empty() => {
            Some(GitAuth { username: username.trim().to_string(), token })
        }
        _ => None,
    }
}

/// Resolve the open conflicts of `object` in a stopped sync: `resolution`
/// `ours` (this machine's side) or `theirs` (the remote's), or `content`, the
/// page's new text (a text conflict). Answers `{"resolved", "remaining"}`;
/// once nothing remains, [`git_sync`] makes the merge commit and pushes.
#[tauri::command]
pub async fn git_resolve(
    link: State<'_, DaemonLink>,
    vault_id: String,
    object: String,
    resolution: Option<String>,
    content: Option<String>,
    kind: Option<ConflictKind>,
) -> Result<Value, CommandError> {
    call(link, Call::GitResolve { vault: vault_id, object, resolution, content, kind }).await
}

/// Abort a sync stopped on conflicts: the working tree and the local branch
/// go back to how they were before it started.
#[tauri::command]
pub async fn git_abort(link: State<'_, DaemonLink>, vault_id: String) -> Result<Value, CommandError> {
    call(link, Call::GitAbort { vault: vault_id }).await
}

/// Fetch the data of the registered vault `vault_id`, an uninitialised
/// submodule of a code project (spec `vault-git`, "Uninitialised
/// submodule"): cerboid initialises and checks out only that submodule,
/// downloads its attachments and serves it. Answers `{"vault": <id>, "path",
/// "not_downloaded"}`; the id is the one in the fetched `cerbo.toml`. Like
/// [`git_sync`], fails with `auth_required` when the remote wants a user name
/// and token, which the window asks for and sends with the next call.
#[tauri::command]
pub async fn vault_fetch(
    link: State<'_, DaemonLink>,
    vault_id: String,
    username: Option<String>,
    token: Option<String>,
    passphrase: Option<String>,
    trust_host: Option<String>,
) -> Result<Value, CommandError> {
    let auth = typed_auth(username, token);
    let ssh = ssh_answer(passphrase, trust_host);
    long_call(link, Call::VaultFetch { vault: vault_id, auth, ssh }, SYNC_TIMEOUT).await
}

/// The conflicts of a stopped sync of the vault (cerboid's `git_conflicts`),
/// or `null`: no sync is stopped, or the vault is not git-backed.
#[tauri::command]
pub async fn git_conflicts(app: AppHandle, link: State<'_, DaemonLink>, vault_id: String) -> Result<Value, CommandError> {
    let ctx = get_context(&app)?;
    let root = cerbo_core::vault::get_vault_path(&ctx, &vault_id)
        .ok_or_else(|| CommandError::from(format!("vault not found: {vault_id}")))?;
    let backed = tauri::async_runtime::spawn_blocking(move || cerbo_core::git::is_git_backed(&root))
        .await
        .map_err(|e| CommandError::from(format!("the check did not finish: {e}")))?;
    if !backed {
        return Ok(Value::Null);
    }
    call(link, Call::GitConflicts { vault: vault_id }).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sync_may_take_longer_than_a_plain_call() {
        assert!(SYNC_TIMEOUT > Duration::from_secs(60));
    }

    #[test]
    fn typed_credentials_go_to_the_daemon_only_when_both_are_given() {
        assert_eq!(typed_auth(None, None), None);
        assert_eq!(typed_auth(Some("ann".into()), None), None);
        assert_eq!(typed_auth(Some("  ".into()), Some("t137".into())), None);
        assert_eq!(typed_auth(Some("ann".into()), Some(String::new())), None);
        let auth = typed_auth(Some(" ann ".into()), Some("t137".into())).unwrap();
        assert_eq!(auth.username, "ann");
        assert_eq!(auth.token, "t137");
        assert!(!format!("{auth:?}").contains("t137"));
    }

    #[test]
    fn ssh_answers_go_to_the_daemon_only_when_given() {
        assert_eq!(ssh_answer(None, None), None);
        assert_eq!(ssh_answer(Some(String::new()), Some("  ".into())), None);
        let answer = ssh_answer(Some("pass-137".into()), None).unwrap();
        assert_eq!(answer.passphrase.as_deref(), Some("pass-137"));
        assert!(!format!("{answer:?}").contains("pass-137"));
        assert_eq!(ssh_answer(None, Some("SHA256:x".into())).unwrap().trust_host.as_deref(), Some("SHA256:x"));
    }

    #[test]
    fn conflict_kinds_come_from_the_window_as_words() {
        let kind: ConflictKind = serde_json::from_value(serde_json::json!("text")).unwrap();
        assert_eq!(kind, ConflictKind::Text);
        let kind: ConflictKind = serde_json::from_value(serde_json::json!("deleted")).unwrap();
        assert_eq!(kind, ConflictKind::Deleted);
    }
}
