//! Git setup from the Vault info dialog (change `add-git-setup-in-vault-info`,
//! task 3.1; spec `vault-git`, "Git setup in Vault info"). Both go through
//! cerboid's write queue, like every other git operation of the window.
//!
//! - [`git_init`]: Enable git, with an optional remote URL.
//! - [`git_set_remote`]: Add remote, and Change next to `origin`.
//!
//! Neither syncs: after a remote is set the window runs Sync itself
//! ([`crate::git_sync::git_sync`]), so its sign-in prompt and conflict view
//! work as for the Sync button.

use crate::agent::{call, CommandError, DaemonLink};
use cerbo_core::rpc::Call;
use serde_json::Value;
use tauri::State;

/// The remote URL the window sent, `None` when the field was left empty.
fn given_url(url: Option<String>) -> Option<String> {
    url.map(|u| u.trim().to_string()).filter(|u| !u.is_empty())
}

/// Enable git on a vault that is not git-backed: the repository on `main`,
/// `origin` set to `remote` when given, and the first commit. Answers the
/// init report (`{"branch", "commit", "remote", "gitattributes_written",
/// "other_files"}`); a refused URL or a missing identity change nothing.
#[tauri::command]
pub async fn git_init(link: State<'_, DaemonLink>, vault_id: String, remote: Option<String>) -> Result<Value, CommandError> {
    call(link, Call::GitInit { vault: vault_id, remote: given_url(remote) }).await
}

/// Set `origin` of a git-backed vault to `url` (added, replaced, or left as
/// it is for the same URL). Nothing is fetched or pushed. Answers
/// `{"remote", "changed"}`.
#[tauri::command]
pub async fn git_set_remote(link: State<'_, DaemonLink>, vault_id: String, url: String) -> Result<Value, CommandError> {
    call(link, Call::GitRemote { vault: vault_id, url: url.trim().to_string() }).await
}

#[cfg(test)]
mod tests {
    use super::given_url;

    #[test]
    fn an_empty_url_field_means_no_remote() {
        assert_eq!(given_url(None), None);
        assert_eq!(given_url(Some("   ".into())), None);
        assert_eq!(
            given_url(Some(" https://forge.example/u/notes.git ".into())).as_deref(),
            Some("https://forge.example/u/notes.git")
        );
    }
}
