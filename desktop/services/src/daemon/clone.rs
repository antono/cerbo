//! Adding a vault from git.

use super::clone_progress::Throttle;
use super::git_types::RemoteAnswer;
use crate::{AppEvent, ServiceError, ServiceResult, Services};
use cerbo_core::CerboContext;
use cerbo_core::git::credentials::{self, CredentialStore, PassphraseRequest, Prompt, PromptRequest};
use cerbo_core::git::ssh::HostKey;
use cerbo_core::git::{
    BasicAuth, CloneOptions, CloneOutcome, Credentials, GitError, ProgressSink, clone_vault, clone_vault_to_storage,
};
use cerbo_core::vault::Vault;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Default)]
pub struct CloneRequest {
    pub url: String,
    /// `None`: a folder in the vault storage.
    pub path: Option<PathBuf>,
    pub name: Option<String>,
    /// The person agreed to start a new vault in an empty repository.
    pub init_empty: bool,
    pub answer: RemoteAnswer,
}

#[derive(Debug, Clone)]
pub enum CloneAnswer {
    Cloned {
        vault: Vault,
        /// The repository was empty and a new vault was started in it.
        initialised: bool,
        /// Attachments whose bytes could not be downloaded.
        not_downloaded: Vec<String>,
        /// About the credentials (not remembered, store failure).
        notes: Vec<String>,
    },
    /// Registered; opening it offers the migration.
    OldLayout {
        vault: Vault,
    },
    /// Nothing kept: ask before a new vault is started there.
    EmptyRepository,
    AuthRequired {
        message: String,
        rejected: bool,
    },
    SshPassphraseRequired {
        message: String,
        key: String,
        wrong: bool,
    },
    SshHostUnknown {
        message: String,
        host_key: HostKey,
    },
}

/// The person's answers, each handed to the first question and then no more.
/// A host is trusted only when the server presents the very key whose
/// fingerprint the person confirmed.
#[derive(Default)]
struct Given {
    auth: Option<BasicAuth>,
    passphrase: Option<String>,
    trust_host: Option<String>,
}

impl From<RemoteAnswer> for Given {
    fn from(answer: RemoteAnswer) -> Self {
        let (auth, ssh) = answer.complete();
        let ssh = ssh.unwrap_or_default();
        Self {
            auth: auth.map(|a| BasicAuth { username: a.username, password: a.token }),
            passphrase: ssh.passphrase,
            trust_host: ssh.trust_host,
        }
    }
}

impl Prompt for Given {
    fn ask(&mut self, _: &PromptRequest) -> Option<BasicAuth> {
        self.auth.take()
    }

    fn passphrase(&mut self, _: &PassphraseRequest) -> Option<String> {
        self.passphrase.take()
    }

    fn trust_host(&mut self, key: &HostKey) -> bool {
        self.trust_host.take().is_some_and(|fingerprint| fingerprint == key.fingerprint)
    }
}

fn clone(
    ctx: &CerboContext,
    request: CloneRequest,
    store: Result<Arc<dyn CredentialStore>, String>,
    progress: Option<ProgressSink>,
) -> ServiceResult<CloneAnswer> {
    let CloneRequest { url, path, name, init_empty, answer } = request;
    let given = Given::from(answer);
    let rejected = given.auth.is_some();
    let mut creds = Credentials::new(store).with_prompt(Box::new(given));
    let options = CloneOptions { name, init_empty, register_old_layout: true, progress };
    let cloned = match path.filter(|p| !p.as_os_str().is_empty()) {
        None => clone_vault_to_storage(ctx, &url, &options, &mut creds),
        Some(path) => clone_vault(ctx, &url, &path, &options, &mut creds),
    };
    match cloned {
        Ok(CloneOutcome::Cloned { vault, initialised, lfs, .. }) => Ok(CloneAnswer::Cloned {
            vault,
            initialised,
            not_downloaded: lfs.not_downloaded,
            notes: creds.notes().to_vec(),
        }),
        Ok(CloneOutcome::OldLayout { vault: Some(vault), .. }) => Ok(CloneAnswer::OldLayout { vault }),
        Ok(CloneOutcome::OldLayout { vault: None, .. }) => {
            Err(ServiceError::failed("the vault has an old layout and was not registered"))
        }
        Ok(CloneOutcome::EmptyRepository) => Ok(CloneAnswer::EmptyRepository),
        Err(e) => {
            let message = e.to_string();
            match e {
                e if e.is_auth() => Ok(CloneAnswer::AuthRequired { message, rejected }),
                GitError::SshPassphrase { key, wrong } => {
                    Ok(CloneAnswer::SshPassphraseRequired { message, key: key.to_string_lossy().into_owned(), wrong })
                }
                GitError::SshHostUnknown(host_key) => Ok(CloneAnswer::SshHostUnknown { message, host_key }),
                _ => Err(ServiceError::failed(message)),
            }
        }
    }
}

impl Services {
    /// Clone and register. Blocks until done; `AppEvent::Clone` tells how far.
    /// A typed token is stored only once the clone worked with it.
    pub fn vault_clone(&self, request: CloneRequest) -> ServiceResult<CloneAnswer> {
        let sink = Arc::clone(&self.sink);
        let throttle = Arc::new(Throttle::new(move |p| sink(AppEvent::Clone(p))));
        let progress = {
            let throttle = Arc::clone(&throttle);
            ProgressSink::new(move |p| throttle.offer(p, Instant::now()))
        };
        let answer = clone(self.context(), request, credentials::os_store(), Some(progress));
        throttle.flush();
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::git::credentials::MemoryStore;
    use cerbo_core::git::git2::{IndexAddOption, Repository, Signature};
    use std::path::Path;
    use tempfile::TempDir;

    const ID: &str = "00000000-0000-4000-8000-000000000137";

    /// Directories with the vault storage in them, never the person's.
    fn machine(tmp: &Path) -> (CerboContext, PathBuf) {
        let ctx = CerboContext { config_dir: tmp.join("config"), cache_dir: tmp.join("cache") };
        std::fs::create_dir_all(&ctx.config_dir).unwrap();
        let storage = tmp.join("storage");
        let settings = format!("vaults_dir = {:?}\n", storage.display().to_string());
        std::fs::write(cerbo_core::storage::settings_path(&ctx.config_dir), settings).unwrap();
        (ctx, storage)
    }

    /// A bare repository `srv.cerbo.git` whose `main` holds `files`.
    fn bare(tmp: &Path, files: &[(&str, &str)]) -> String {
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
            let mut origin = repo.remote("origin", bare.to_str().unwrap()).unwrap();
            origin.push(&["refs/heads/main:refs/heads/main"], None).unwrap();
        }
        bare.to_string_lossy().into_owned()
    }

    fn try_clone(ctx: &CerboContext, request: CloneRequest) -> ServiceResult<CloneAnswer> {
        clone(ctx, request, Ok(Arc::new(MemoryStore::new())), None)
    }

    #[test]
    fn an_empty_repository_asks_first_then_starts_a_vault() {
        let tmp = TempDir::new().unwrap();
        let (ctx, _) = machine(tmp.path());
        let target = tmp.path().join("notes.cerbo");
        let request =
            CloneRequest { url: bare(tmp.path(), &[]), path: Some(target.clone()), ..CloneRequest::default() };
        let answer = try_clone(&ctx, request.clone()).unwrap();
        assert!(matches!(answer, CloneAnswer::EmptyRepository), "{answer:?}");
        assert!(!target.exists());
        let answer = try_clone(&ctx, CloneRequest { name: Some("Notes".into()), init_empty: true, ..request }).unwrap();
        let CloneAnswer::Cloned { vault, initialised: true, .. } = answer else { panic!("{answer:?}") };
        assert_eq!(vault.name, "Notes");
    }

    #[test]
    fn an_old_layout_is_registered_for_the_migration() {
        let tmp = TempDir::new().unwrap();
        let (ctx, _) = machine(tmp.path());
        let vault_toml = format!("id = \"{ID}\"\n");
        let url = bare(tmp.path(), &[(".cerbo/vault.toml", &vault_toml), (".cerbo/objects/x/page.md", "# X\n")]);
        let path = Some(tmp.path().join("old.cerbo"));
        let answer = try_clone(&ctx, CloneRequest { url, path, ..CloneRequest::default() }).unwrap();
        let CloneAnswer::OldLayout { vault } = answer else { panic!("{answer:?}") };
        assert_eq!(vault.id, ID);
    }

    #[test]
    fn no_folder_clones_into_storage_named_after_the_url() {
        let tmp = TempDir::new().unwrap();
        let (ctx, storage) = machine(tmp.path());
        let toml = format!("id = \"{ID}\"\n");
        let url = bare(tmp.path(), &[("cerbo.toml", &toml), ("vault/.keep", "")]);
        let request = CloneRequest { url, path: Some(PathBuf::new()), ..CloneRequest::default() };
        let answer = try_clone(&ctx, request.clone()).unwrap();
        let CloneAnswer::Cloned { vault, .. } = answer else { panic!("{answer:?}") };
        assert_eq!(vault.path, storage.canonicalize().unwrap().join("srv.cerbo"));
        assert_eq!(vault.name, "srv", "the name comes from the URL");
        // The same vault again: refused, nothing left in storage.
        let error = try_clone(&ctx, request).unwrap_err().message;
        assert!(error.contains(&vault.path.display().to_string()), "{error}");
        let left: Vec<_> = std::fs::read_dir(&storage).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, ["srv.cerbo"]);
    }

    #[test]
    fn a_repository_without_a_vault_is_an_error() {
        let tmp = TempDir::new().unwrap();
        let (ctx, _) = machine(tmp.path());
        let url = bare(tmp.path(), &[("src/main.rs", "fn main() {}\n")]);
        let target = tmp.path().join("code.cerbo");
        let request = CloneRequest { url, path: Some(target.clone()), init_empty: true, ..CloneRequest::default() };
        let error = try_clone(&ctx, request).unwrap_err().message;
        assert!(error.contains("holds only vault data"), "{error}");
        assert!(!target.exists());
    }
}
