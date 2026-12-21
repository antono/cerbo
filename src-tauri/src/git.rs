//! Git credentials in the desktop settings (spec `vault-git-credentials`,
//! "Forget credentials"): which remote hosts of the registered vaults have a
//! token in the OS credential store, and forgetting one. Tokens never cross
//! into the webview: only host names and a stored flag do.

use crate::get_context;
use cerbo_core::git::credentials::{self, CredentialsOverview};
use serde::Serialize;
use tauri::AppHandle;

/// The hosts of the registered vaults' `origin` remotes and whether
/// credentials are stored for each. Runs off the main thread: the credential
/// store may take a moment (D-Bus, an unlock prompt).
#[tauri::command(async)]
pub fn git_credentials_overview(app: AppHandle) -> Result<CredentialsOverview, String> {
    let ctx = get_context(&app)?;
    let vaults: Vec<(String, std::path::PathBuf)> = cerbo_core::vault::list_all_vaults(&ctx)?
        .into_iter()
        .map(|v| (v.name, v.path))
        .collect();
    Ok(credentials::overview(&vaults, credentials::os_store()))
}

#[derive(Serialize)]
pub struct LogoutReport {
    host: String,
    removed: bool,
}

/// Forget the stored credentials for `host` (`forge.example` or a URL);
/// the next push or fetch to it asks again.
#[tauri::command(async)]
pub fn git_logout(host: String) -> Result<LogoutReport, String> {
    let store = credentials::os_store().map_err(|why| format!("no credential store is available: {why}"))?;
    let (host, removed) = credentials::forget(store.as_ref(), &host).map_err(String::from)?;
    Ok(LogoutReport { host, removed })
}

// ── Commit identity ──────────────────────────────────────────────────────────

/// The name and email commits are made with.
#[derive(Debug, Serialize)]
pub struct GitIdentity {
    name: String,
    email: String,
}

/// The identity commits get now (git config, else Cerbo's `git.toml`), or
/// `None` when a commit would fail for want of one: the app asks before
/// committing, syncing or migrating with git.
#[tauri::command]
pub fn git_identity(app: AppHandle) -> Result<Option<GitIdentity>, String> {
    let ctx = get_context(&app)?;
    Ok(cerbo_core::git::current_identity(&ctx.config_dir).map(|(name, email)| GitIdentity { name, email }))
}

/// Save the name and email as Cerbo's own identity in `git.toml`.
#[tauri::command]
pub fn git_identity_set(app: AppHandle, name: String, email: String) -> Result<(), String> {
    let ctx = get_context(&app)?;
    cerbo_core::git::set_cerbo_identity(&ctx.config_dir, &name, &email).map_err(String::from)
}

// ── Add vault from git ───────────────────────────────────────────────────────

use cerbo_core::git::credentials::{Prompt, PromptRequest};
use cerbo_core::git::{self as core_git, BasicAuth, CloneOptions, CloneOutcome, CloneProgress, Credentials, ProgressSink};
use crate::clone_progress::Throttle;
use tauri::ipc::Channel;
use cerbo_core::vault::Vault;

/// What the "Add vault from git" dialog gets back. A token never travels
/// this way: the dialog sends it once, and only `authRequired` comes back.
#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum CloneAnswer {
    /// Cloned (or, from an empty repository, initialised) and registered.
    Cloned {
        vault: Vault,
        initialised: bool,
        /// Attachments whose bytes could not be downloaded.
        not_downloaded: Vec<String>,
        /// About the credentials (not remembered, store failure).
        notes: Vec<String>,
    },
    /// An old-layout vault: kept and registered, so opening it shows the
    /// migration dialog.
    OldLayout { vault: Vault },
    /// The repository is empty: nothing kept; the dialog asks before a new
    /// vault is initialised.
    EmptyRepository,
    /// The remote wants a user name and token (or refused the ones given).
    AuthRequired { message: String, rejected: bool },
    /// The SSH key file `key` is encrypted: ask for its passphrase
    /// (`wrong`: the one given was refused). Change `add-ssh-remotes`.
    SshPassphraseRequired { message: String, key: String, wrong: bool },
    /// The SSH host is not in `known_hosts`: ask whether to trust it.
    SshHostUnknown { message: String, host_key: core_git::ssh::HostKey },
}

/// The dialog's answers, each handed to the first question and then no
/// more. A host is trusted only when the server presents the key whose
/// fingerprint the person confirmed.
#[derive(Default)]
struct Given {
    auth: Option<BasicAuth>,
    passphrase: Option<String>,
    trust_host: Option<String>,
}

impl Prompt for Given {
    fn ask(&mut self, _request: &PromptRequest) -> Option<BasicAuth> {
        self.auth.take()
    }

    fn passphrase(&mut self, _request: &cerbo_core::git::credentials::PassphraseRequest) -> Option<String> {
        self.passphrase.take()
    }

    fn trust_host(&mut self, key: &core_git::ssh::HostKey) -> bool {
        self.trust_host.take().is_some_and(|fingerprint| fingerprint == key.fingerprint)
    }
}

/// Clone `url` into `path`, or into the vault storage when `path` is empty,
/// and register it (spec `vault-git`, "Add a vault by cloning"; spec
/// `vault-storage`, "Clone into storage"). `username` and `token` are what the dialog asked for after an
/// `authRequired` answer; they are stored in the OS credential store only
/// once the clone worked. `initEmpty` confirms initialising a new vault in
/// an empty repository. How far the clone got goes to `onProgress`,
/// throttled (spec `vault-git`, "Clone progress").
#[tauri::command(async)]
#[allow(non_snake_case)]
pub fn vault_clone(
    app: AppHandle,
    url: String,
    path: String,
    name: Option<String>,
    initEmpty: Option<bool>,
    username: Option<String>,
    token: Option<String>,
    passphrase: Option<String>,
    trustHost: Option<String>,
    onProgress: Channel<CloneProgress>,
) -> Result<CloneAnswer, String> {
    let ctx = get_context(&app)?;
    let auth = match (username, token) {
        (Some(username), Some(password)) if !username.trim().is_empty() && !password.is_empty() => {
            Some(BasicAuth { username: username.trim().to_string(), password })
        }
        _ => None,
    };
    let given = Given { auth, passphrase: passphrase.filter(|p| !p.is_empty()), trust_host: trustHost };
    let throttle = std::sync::Arc::new(Throttle::new(move |p: CloneProgress| {
        // A closed window drops the channel; the clone goes on.
        let _ = onProgress.send(p);
    }));
    let sink = {
        let throttle = throttle.clone();
        ProgressSink::new(move |p| throttle.offer(p, std::time::Instant::now()))
    };
    let answer =
        clone_answer(&ctx, &url, &path, name, initEmpty.unwrap_or(false), given, credentials::os_store(), Some(sink));
    throttle.flush();
    answer
}

#[allow(clippy::too_many_arguments)]
fn clone_answer(
    ctx: &cerbo_core::CerboContext,
    url: &str,
    path: &str,
    name: Option<String>,
    init_empty: bool,
    given: Given,
    store: Result<std::sync::Arc<dyn credentials::CredentialStore>, String>,
    progress: Option<ProgressSink>,
) -> Result<CloneAnswer, String> {
    let rejected = given.auth.is_some();
    let mut creds = Credentials::new(store).with_prompt(Box::new(given));
    let options = CloneOptions { name, init_empty, register_old_layout: true, progress };
    // No folder: into the vault storage, `<storage>/<slug>.cerbo`, named from the
    // URL (spec `vault-storage`, "Clone into storage").
    let cloned = match path.trim() {
        "" => core_git::clone_vault_to_storage(ctx, url, &options, &mut creds),
        path => core_git::clone_vault(ctx, url, std::path::Path::new(path), &options, &mut creds),
    };
    match cloned {
        Ok(CloneOutcome::Cloned { vault, initialised, lfs, .. }) => Ok(CloneAnswer::Cloned {
            vault,
            initialised,
            not_downloaded: lfs.not_downloaded,
            notes: creds.notes().to_vec(),
        }),
        Ok(CloneOutcome::OldLayout { vault: Some(vault), .. }) => Ok(CloneAnswer::OldLayout { vault }),
        Ok(CloneOutcome::OldLayout { vault: None, .. }) => unreachable!("the desktop registers an old-layout clone"),
        Ok(CloneOutcome::EmptyRepository) => Ok(CloneAnswer::EmptyRepository),
        Err(e) if e.is_auth() => Ok(CloneAnswer::AuthRequired { message: e.to_string(), rejected }),
        Err(core_git::GitError::SshPassphrase { key, wrong }) => Ok(CloneAnswer::SshPassphraseRequired {
            message: core_git::GitError::SshPassphrase { key: key.clone(), wrong }.to_string(),
            key: key.to_string_lossy().into_owned(),
            wrong,
        }),
        Err(core_git::GitError::SshHostUnknown(host_key)) => Ok(CloneAnswer::SshHostUnknown {
            message: core_git::GitError::SshHostUnknown(host_key.clone()).to_string(),
            host_key,
        }),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod clone_tests {
    use super::*;
    use cerbo_core::git::credentials::MemoryStore;
    use cerbo_core::git::git2::{IndexAddOption, Repository, Signature};
    use std::sync::Arc;
    use tempfile::TempDir;

    const ID: &str = "00000000-0000-4000-8000-000000000137";

    fn machine(tmp: &std::path::Path) -> cerbo_core::CerboContext {
        let ctx = cerbo_core::CerboContext { config_dir: tmp.join("config"), cache_dir: tmp.join("cache") };
        std::fs::create_dir_all(&ctx.config_dir).unwrap();
        ctx
    }

    fn bare(tmp: &std::path::Path, files: &[(&str, &str)]) -> String {
        let bare = tmp.join("srv.cerbo.git");
        Repository::init_bare(&bare).unwrap().set_head("refs/heads/main").unwrap();
        if !files.is_empty() {
            let work = tmp.join("work");
            let repo = Repository::init(&work).unwrap();
            for (rel, content) in files {
                let p = work.join(rel);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(p, content).unwrap();
            }
            let mut index = repo.index().unwrap();
            index.add_all(["*"], IndexAddOption::DEFAULT, None).unwrap();
            let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
            let sig = Signature::now("T", "t@example.com").unwrap();
            repo.commit(Some("refs/heads/main"), &sig, &sig, "files", &tree, &[]).unwrap();
            repo.remote("origin", bare.to_str().unwrap()).unwrap().push(&["refs/heads/main:refs/heads/main"], None).unwrap();
        }
        bare.to_string_lossy().into_owned()
    }

    fn store() -> Result<Arc<dyn credentials::CredentialStore>, String> {
        Ok(Arc::new(MemoryStore::new()))
    }

    #[test]
    fn empty_repository_asks_first_then_initialises() {
        let tmp = TempDir::new().unwrap();
        let ctx = machine(tmp.path());
        let url = bare(tmp.path(), &[]);
        let target = tmp.path().join("notes.cerbo");
        let path = target.to_string_lossy().into_owned();
        let answer = clone_answer(&ctx, &url, &path, None, false, Given::default(), store(), None).unwrap();
        assert!(matches!(answer, CloneAnswer::EmptyRepository), "{answer:?}");
        assert!(!target.exists());
        let answer = clone_answer(&ctx, &url, &path, Some("Notes".into()), true, Given::default(), store(), None).unwrap();
        let CloneAnswer::Cloned { vault, initialised, .. } = answer else { panic!("{answer:?}") };
        assert!(initialised);
        assert_eq!(vault.name, "Notes");
        let json = serde_json::to_value(CloneAnswer::EmptyRepository).unwrap();
        assert_eq!(json, serde_json::json!({ "status": "emptyRepository" }));
    }

    #[test]
    fn old_layout_clone_is_registered_for_the_migration_dialog() {
        let tmp = TempDir::new().unwrap();
        let ctx = machine(tmp.path());
        let vault_toml = format!("id = \"{ID}\"\n");
        let url = bare(tmp.path(), &[(".cerbo/vault.toml", vault_toml.as_str()), (".cerbo/objects/x/page.md", "# X\n")]);
        let path = tmp.path().join("old.cerbo").to_string_lossy().into_owned();
        let answer = clone_answer(&ctx, &url, &path, None, false, Given::default(), store(), None).unwrap();
        let CloneAnswer::OldLayout { vault } = answer else { panic!("{answer:?}") };
        assert_eq!(vault.id, ID);
        let json = serde_json::to_value(CloneAnswer::AuthRequired { message: "m".into(), rejected: true }).unwrap();
        assert_eq!(json, serde_json::json!({ "status": "authRequired", "message": "m", "rejected": true }));
    }

    /// [`machine`] with its vault storage in `<tmp>/storage`, never the real data folder.
    fn machine_with_storage(tmp: &std::path::Path) -> (cerbo_core::CerboContext, std::path::PathBuf) {
        let ctx = machine(tmp);
        let storage = tmp.join("storage");
        std::fs::write(
            cerbo_core::storage::settings_path(&ctx.config_dir),
            format!("vaults_dir = {:?}\n", storage.display().to_string()),
        )
        .unwrap();
        (ctx, storage)
    }

    #[test]
    fn no_folder_clones_into_storage_named_after_the_url() {
        // Spec `vault-storage`, "Clone into storage", scenario "Clone without a path".
        let tmp = TempDir::new().unwrap();
        let (ctx, storage) = machine_with_storage(tmp.path());
        let toml = format!("id = \"{ID}\"\n");
        let url = bare(tmp.path(), &[("cerbo.toml", toml.as_str()), ("vault/.keep", "")]);
        let answer = clone_answer(&ctx, &url, "  ", None, false, Given::default(), store(), None).unwrap();
        let CloneAnswer::Cloned { vault, .. } = answer else { panic!("{answer:?}") };
        assert_eq!(vault.path, storage.canonicalize().unwrap().join("srv.cerbo"));
        assert_eq!(vault.name, "srv", "the name comes from the URL");
        // Scenario "Duplicate id": refused, nothing left in storage.
        let err = clone_answer(&ctx, &url, "", None, false, Given::default(), store(), None).unwrap_err();
        assert!(err.contains(&vault.path.display().to_string()), "{err}");
        let left: Vec<_> = std::fs::read_dir(&storage).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, [std::ffi::OsString::from("srv.cerbo")]);
    }

    #[test]
    fn not_a_vault_is_an_error() {
        let tmp = TempDir::new().unwrap();
        let ctx = machine(tmp.path());
        let url = bare(tmp.path(), &[("src/main.rs", "fn main() {}\n")]);
        let target = tmp.path().join("code.cerbo");
        let err = clone_answer(&ctx, &url, &target.to_string_lossy(), None, true, Given::default(), store(), None).unwrap_err();
        assert!(err.contains("holds only vault data"), "{err}");
        assert!(!target.exists());
    }
}
