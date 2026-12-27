//! Credentials for git remotes (spec `vault-git-credentials`, design D7).
//!
//! Cerbo talks HTTPS to a remote with HTTP basic auth: the account's user
//! name and a personal access token as the password. The same pair serves
//! git (libgit2's credential callback) and Git LFS (the batch API).
//!
//! ```text
//!   operation ──► Credentials::run(url) ──► key = https://<host>
//!                     │  1. CERBO_GIT_USERNAME / CERBO_GIT_TOKEN (never prompts)
//!                     │  2. this run's credentials, else the OS credential store
//!                     │  3. none: a public remote needs none
//!                     ▼
//!               operation(auth) ── refused ──► ask (dialog / terminal) ─► retry
//!                     │ ok
//!                     ▼
//!               store what was asked for, only now
//! ```
//!
//! Tokens live only in the OS credential store ([`KeyringStore`]): never in
//! the vault, `.git/config`, the remote URL, a log, an error, or Cerbo's
//! settings. Without a store they serve the current operation only.

use super::lfs::{self, BasicAuth};
use super::GitError;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// The service name of every Cerbo entry in the OS credential store; the
/// entry's user is the [key](key_for_url) (`https://<host>`).
pub const KEYRING_SERVICE: &str = "cerbo-git";
/// The user name a headless run authenticates with (with [`ENV_TOKEN`]).
pub const ENV_USERNAME: &str = "CERBO_GIT_USERNAME";
/// The token a headless run authenticates with (with [`ENV_USERNAME`]).
pub const ENV_TOKEN: &str = "CERBO_GIT_TOKEN";

/// Where tokens are kept, by [key](key_for_url). Errors are messages that
/// never hold a token.
pub trait CredentialStore: Send + Sync {
    /// The credentials stored for `key`, if any.
    fn get(&self, key: &str) -> Result<Option<BasicAuth>, String>;
    /// Store `auth` for `key`, replacing what was there.
    fn set(&self, key: &str, auth: &BasicAuth) -> Result<(), String>;
    /// Remove the entry for `key`; `false` when there was none.
    fn delete(&self, key: &str) -> Result<bool, String>;
}

/// A [`CredentialStore`] over a `keyring-core` store: the OS one
/// ([`os_store`]) or, in tests, `keyring_core::mock::Store`. Each entry is
/// (service [`KEYRING_SERVICE`], user `<key>`) and holds the user name and
/// token as a small JSON object.
pub struct KeyringStore {
    store: Arc<keyring_core::CredentialStore>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredSecret {
    username: String,
    token: String,
}

impl KeyringStore {
    pub fn new(store: Arc<keyring_core::CredentialStore>) -> KeyringStore {
        KeyringStore { store }
    }

    fn entry(&self, key: &str) -> Result<keyring_core::Entry, String> {
        self.store.build(KEYRING_SERVICE, key, None).map_err(describe_keyring_error)
    }
}

impl CredentialStore for KeyringStore {
    fn get(&self, key: &str) -> Result<Option<BasicAuth>, String> {
        match self.entry(key)?.get_secret() {
            Ok(bytes) => {
                let secret: StoredSecret = serde_json::from_slice(&bytes)
                    .map_err(|_| format!("the stored credentials for {key} are not readable"))?;
                Ok(Some(BasicAuth { username: secret.username, password: secret.token }))
            }
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(describe_keyring_error(e)),
        }
    }

    fn set(&self, key: &str, auth: &BasicAuth) -> Result<(), String> {
        let secret = StoredSecret { username: auth.username.clone(), token: auth.password.clone() };
        let bytes = serde_json::to_vec(&secret).map_err(|e| e.to_string())?;
        self.entry(key)?.set_secret(&bytes).map_err(describe_keyring_error)
    }

    fn delete(&self, key: &str) -> Result<bool, String> {
        match self.entry(key)?.delete_credential() {
            Ok(()) => Ok(true),
            Err(keyring_core::Error::NoEntry) => Ok(false),
            Err(e) => Err(describe_keyring_error(e)),
        }
    }
}

/// A keyring error as a message. Errors that carry secret bytes
/// (`BadEncoding`, `BadDataFormat`) never show them.
fn describe_keyring_error(e: keyring_core::Error) -> String {
    use keyring_core::Error as E;
    match e {
        E::NoStorageAccess(why) => format!("the credential store is locked or cannot be reached: {why}"),
        E::PlatformFailure(why) => format!("the credential store failed: {why}"),
        E::NoDefaultStore => "no credential store is available".to_string(),
        E::BadEncoding(_) | E::BadDataFormat(..) => "the stored credentials are not readable".to_string(),
        E::NoEntry => "no stored credentials".to_string(),
        other => format!("the credential store failed: {}", redact_store_error(&other)),
    }
}

fn redact_store_error(e: &keyring_core::Error) -> String {
    super::redact_credentials(&e.to_string())
}

/// An in-memory [`CredentialStore`]: what [`Credentials`] keeps for one
/// run, and a stand-in store for tests.
#[derive(Default)]
pub struct MemoryStore {
    entries: Mutex<HashMap<String, BasicAuth>>,
}

impl MemoryStore {
    pub fn new() -> MemoryStore {
        MemoryStore::default()
    }
}

impl CredentialStore for MemoryStore {
    fn get(&self, key: &str) -> Result<Option<BasicAuth>, String> {
        Ok(self.entries.lock().map_err(|e| e.to_string())?.get(key).cloned())
    }

    fn set(&self, key: &str, auth: &BasicAuth) -> Result<(), String> {
        self.entries.lock().map_err(|e| e.to_string())?.insert(key.to_string(), auth.clone());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<bool, String> {
        Ok(self.entries.lock().map_err(|e| e.to_string())?.remove(key).is_some())
    }
}

/// The platform's `keyring-core` store: Secret Service (Linux and the
/// BSDs), Keychain (macOS, iOS), Credential Manager (Windows), Keystore-backed
/// SharedPreferences (Android, which needs `ndk-context` initialised by the
/// app framework first). Opened once per process.
fn platform_store() -> Result<Arc<keyring_core::CredentialStore>, String> {
    #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
    {
        let store: Arc<keyring_core::CredentialStore> =
            zbus_secret_service_keyring_store::Store::new().map_err(describe_keyring_error)?;
        Ok(store)
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        let store: Arc<keyring_core::CredentialStore> =
            apple_native_keyring_store::keychain::Store::new().map_err(describe_keyring_error)?;
        Ok(store)
    }
    #[cfg(target_os = "windows")]
    {
        let store: Arc<keyring_core::CredentialStore> =
            windows_native_keyring_store::Store::new().map_err(describe_keyring_error)?;
        Ok(store)
    }
    #[cfg(target_os = "android")]
    {
        let store: Arc<keyring_core::CredentialStore> =
            android_native_keyring_store::Store::new().map_err(describe_keyring_error)?;
        Ok(store)
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err("this platform has no supported credential store".to_string())
    }
}

/// Environment variable naming a JSON file that replaces the OS credential
/// store. Only builds with the `test-utils` feature (the CLI's integration
/// tests) honour it: the file holds tokens in plain text.
pub const TEST_STORE_ENV: &str = "CERBO_TEST_CREDENTIAL_FILE";

/// The Secret Service entry of Google Antigravity CLI on the host: the
/// service and account names `agy` uses in the OS credential store.
pub const ANTIGRAVITY_KEYRING_SERVICE: &str = "gemini";
pub const ANTIGRAVITY_KEYRING_USER: &str = "antigravity";

/// Read a raw secret from the OS credential store by service and account
/// name, for another CLI's login store (Antigravity uses `gemini` /
/// `antigravity`). The bytes are never put into errors.
pub fn read_os_secret(service: &str, user: &str) -> Result<Option<Vec<u8>>, String> {
    static STORE: OnceLock<Result<Arc<keyring_core::CredentialStore>, String>> = OnceLock::new();
    let store = match STORE.get_or_init(platform_store) {
        Ok(store) => store,
        Err(why) => return Err(why.clone()),
    };
    let entry = store.build(service, user, None).map_err(describe_keyring_error)?;
    match entry.get_secret() {
        Ok(bytes) => Ok(Some(bytes)),
        Err(keyring_core::Error::NoEntry) => Ok(None),
        Err(e) => Err(describe_keyring_error(e)),
    }
}

/// The OS credential store, or why there is none (no Secret Service running,
/// a headless machine). Opened once per process.
pub fn os_store() -> Result<Arc<dyn CredentialStore>, String> {
    #[cfg(feature = "test-utils")]
    if let Some(path) = std::env::var_os(TEST_STORE_ENV).filter(|v| !v.is_empty()) {
        return Ok(Arc::new(FileStore { path: path.into() }));
    }
    static STORE: OnceLock<Result<Arc<keyring_core::CredentialStore>, String>> = OnceLock::new();
    match STORE.get_or_init(platform_store) {
        Ok(store) => Ok(Arc::new(KeyringStore::new(store.clone()))),
        Err(why) => Err(why.clone()),
    }
}

/// A plain JSON file of `{key: {username, token}}`, for the CLI tests only.
#[cfg(feature = "test-utils")]
struct FileStore {
    path: std::path::PathBuf,
}

#[cfg(feature = "test-utils")]
impl FileStore {
    fn read(&self) -> Result<HashMap<String, StoredSecret>, String> {
        match std::fs::read(&self.path) {
            Ok(bytes) if bytes.is_empty() => Ok(HashMap::new()),
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HashMap::new()),
            Err(e) => Err(e.to_string()),
        }
    }

    fn write(&self, entries: &HashMap<String, StoredSecret>) -> Result<(), String> {
        let bytes = serde_json::to_vec(entries).map_err(|e| e.to_string())?;
        crate::fsio::write_atomic(&self.path, &bytes).map_err(|e| e.to_string())
    }
}

#[cfg(feature = "test-utils")]
impl CredentialStore for FileStore {
    fn get(&self, key: &str) -> Result<Option<BasicAuth>, String> {
        Ok(self.read()?.remove(key).map(|s| BasicAuth { username: s.username, password: s.token }))
    }

    fn set(&self, key: &str, auth: &BasicAuth) -> Result<(), String> {
        let mut entries = self.read()?;
        entries.insert(key.to_string(), StoredSecret { username: auth.username.clone(), token: auth.password.clone() });
        self.write(&entries)
    }

    fn delete(&self, key: &str) -> Result<bool, String> {
        let mut entries = self.read()?;
        let removed = entries.remove(key).is_some();
        if removed {
            self.write(&entries)?;
        }
        Ok(removed)
    }
}

/// The store key for a remote URL: `scheme://host[:port]`, lowercased,
/// without user info. Only `https://` (and plain `http://` on the loopback
/// interface, where nothing crosses a network) have one: credentials are
/// never sent in cleartext, and `file://` or path remotes need none.
pub fn key_for_url(url: &str) -> Option<String> {
    lfs::credential_origin(url.trim())
}

/// The store key for what the user typed to name a host: `forge.example`
/// (or `forge.example:8443`) means `https://forge.example`; a URL gives its
/// [`key_for_url`].
pub fn key_for_host(host: &str) -> Result<String, GitError> {
    let host = host.trim();
    if host.contains("://") {
        return key_for_url(host).ok_or_else(|| {
            GitError::Other("credentials are kept only for https:// remotes; give the host name, like forge.example".to_string())
        });
    }
    let valid = !host.is_empty()
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']' | '_'));
    if !valid {
        // Not echoed: it may hold a token pasted by mistake.
        return Err(GitError::Other(
            "that is not a host name; give the host of the remote, like forge.example".to_string(),
        ));
    }
    Ok(format!("https://{}", host.to_ascii_lowercase()))
}

/// The credentials of `CERBO_GIT_USERNAME` and `CERBO_GIT_TOKEN`, when both
/// are set and not empty.
pub fn env_credentials() -> Option<BasicAuth> {
    let username = std::env::var(ENV_USERNAME).ok().filter(|v| !v.is_empty())?;
    let password = std::env::var(ENV_TOKEN).ok().filter(|v| !v.is_empty())?;
    Some(BasicAuth { username, password })
}

/// What an operation needs the token to allow, for the error that says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Fetch, clone, LFS download.
    Read,
    /// Push, LFS upload.
    Write,
}

/// What the person is asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptRequest {
    /// `https://<host>` the credentials are for.
    pub origin: String,
    pub access: Access,
    /// The server refused the credentials it was given before.
    pub rejected: bool,
    /// Whether the credentials will be remembered once they work; `false`
    /// when no credential store is available.
    pub remembered: bool,
}

/// Asks the person for a user name and token: a dialog in the desktop app, a
/// terminal prompt in the CLI. `None` when they decline.
///
/// For SSH remotes (change `add-ssh-remotes`) it also asks for a key's
/// passphrase and whether to trust a host not in `known_hosts`; a prompt
/// that cannot (cerboid's, until a person answered) declines both.
pub trait Prompt: Send {
    fn ask(&mut self, request: &PromptRequest) -> Option<BasicAuth>;

    /// The passphrase of the SSH key file `request.key`; `None` declines.
    fn passphrase(&mut self, _request: &PassphraseRequest) -> Option<String> {
        None
    }

    /// Whether to trust `key` (a host not in `known_hosts`) and add it.
    fn trust_host(&mut self, _key: &super::ssh::HostKey) -> bool {
        false
    }
}

/// What the person is asked when an SSH key file is encrypted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassphraseRequest {
    pub key: std::path::PathBuf,
    /// The passphrase given before was wrong.
    pub wrong: bool,
}

/// Where the credentials an attempt used came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    None,
    Env,
    Stored,
    Session,
    Asked,
}

/// The credentials of one run (a CLI command, one desktop operation): the
/// store, the environment, the prompt, and what was asked for during the run
/// (kept in memory, so a second operation in the same run does not ask again,
/// even with no store).
pub struct Credentials {
    store: Option<Arc<dyn CredentialStore>>,
    store_error: Option<String>,
    env: Option<BasicAuth>,
    prompt: Option<Box<dyn Prompt>>,
    session: HashMap<String, BasicAuth>,
    hint: Option<String>,
    notes: Vec<String>,
    /// While set ([`Credentials::hold`]), credentials that were asked for and
    /// worked are kept in `held` instead of being stored, until the caller's
    /// whole operation succeeds ([`Credentials::store_held`]).
    holding: bool,
    held: Vec<(String, BasicAuth)>,
}

impl Credentials {
    /// Credentials over `store`; `Err` (why no store is available) means the
    /// credentials of this run are not remembered.
    pub fn new(store: Result<Arc<dyn CredentialStore>, String>) -> Credentials {
        let (store, store_error) = match store {
            Ok(store) => (Some(store), None),
            Err(why) => (None, Some(why)),
        };
        Credentials {
            store,
            store_error,
            env: None,
            prompt: None,
            session: HashMap::new(),
            hint: None,
            notes: Vec::new(),
            holding: false,
            held: Vec::new(),
        }
    }

    /// Use `env` (from [`env_credentials`]) for every remote, and never ask.
    pub fn with_env(mut self, env: Option<BasicAuth>) -> Credentials {
        self.env = env;
        self
    }

    /// Ask with `prompt` when a remote wants credentials and none work.
    pub fn with_prompt(mut self, prompt: Box<dyn Prompt>) -> Credentials {
        self.prompt = Some(prompt);
        self
    }

    /// A sentence added to the error when credentials are needed and there is
    /// no way to ask (the CLI names its environment variables).
    pub fn with_hint(mut self, hint: impl Into<String>) -> Credentials {
        self.hint = Some(hint.into());
        self
    }

    /// Whether credentials that work are remembered.
    pub fn remembers(&self) -> bool {
        self.store.is_some()
    }

    /// Messages for the person from the last operations (credentials that
    /// will not be remembered, a store that failed). Never holds a token.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// The credentials an operation on `url` would start with, without
    /// asking: the environment, this run's, then the store's. For transfers
    /// that never ask (an LFS download after a fetch that already worked).
    pub fn lookup(&mut self, url: &str) -> Option<BasicAuth> {
        let key = key_for_url(url)?;
        self.initial(&key).map(|(auth, _)| auth)
    }

    fn initial(&mut self, key: &str) -> Option<(BasicAuth, Source)> {
        if let Some(env) = &self.env {
            return Some((env.clone(), Source::Env));
        }
        if let Some(auth) = self.session.get(key) {
            return Some((auth.clone(), Source::Session));
        }
        let store = self.store.as_ref()?;
        match store.get(key) {
            Ok(found) => found.map(|auth| (auth, Source::Stored)),
            Err(why) => {
                self.notes.push(format!("Could not read the stored credentials for {key}: {why}"));
                None
            }
        }
    }

    /// Run `operation` against the remote at `url` with the credentials it
    /// needs (spec "Asking for credentials"): it first gets the
    /// environment's, this run's or the stored ones, or none (a public
    /// remote needs none). When the server refuses (an [auth
    /// error](GitError::is_auth)), the person is asked, if there is a
    /// prompt and the credentials did not come from the environment, and the
    /// operation runs again. Credentials that were asked for are stored only
    /// once the operation succeeds with them. Refused credentials that were
    /// asked for or came from the environment end the operation with an
    /// authentication error; nothing is stored then.
    pub fn run<T>(
        &mut self,
        url: &str,
        access: Access,
        mut operation: impl FnMut(Option<&BasicAuth>) -> Result<T, GitError>,
    ) -> Result<T, GitError> {
        if super::ssh::is_ssh_url(url) {
            return self.run_ssh(|| operation(None));
        }
        let Some(key) = key_for_url(url) else {
            // file://, a path, or plain http to another machine: no
            // credentials go there.
            return operation(None);
        };
        let (mut auth, mut source) = match self.initial(&key) {
            Some((auth, source)) => (Some(auth), source),
            None => (None, Source::None),
        };
        loop {
            match operation(auth.as_ref()) {
                Ok(value) => {
                    if source == Source::Asked
                        && let Some(auth) = &auth
                    {
                        self.remember(&key, auth);
                    }
                    return Ok(value);
                }
                Err(e) if e.is_auth() => {
                    let rejected = auth.is_some();
                    let may_ask = matches!(source, Source::None | Source::Stored | Source::Session);
                    let asked = match (&mut self.prompt, may_ask) {
                        (Some(prompt), true) => prompt.ask(&PromptRequest {
                            origin: key.clone(),
                            access,
                            rejected,
                            remembered: self.store.is_some(),
                        }),
                        _ => None,
                    };
                    match asked {
                        Some(new) => {
                            auth = Some(new);
                            source = Source::Asked;
                        }
                        None => return Err(self.auth_error(&key, access, rejected, e)),
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// [`Credentials::run`] for an SSH remote: the key and host checks run
    /// inside the operation ([`AuthTracker`]); when it stops on an encrypted
    /// key or an unknown host, the prompt is asked, and on an answer the
    /// passphrase is kept in memory ([`super::ssh::remember_passphrase`]) or
    /// the host added to `known_hosts`, and the operation runs again. A
    /// changed host key is never asked about.
    fn run_ssh<T>(&mut self, mut operation: impl FnMut() -> Result<T, GitError>) -> Result<T, GitError> {
        use super::ssh;
        // Each question at most a few times: a prompt that keeps answering
        // the same wrong thing must not loop.
        for _ in 0..5 {
            match operation() {
                Err(GitError::SshPassphrase { key, wrong }) => {
                    if wrong {
                        ssh::forget_passphrase(&key);
                    }
                    let env = std::env::var(ssh::ENV_SSH_PASSPHRASE).ok().filter(|p| !p.is_empty() && !wrong);
                    let request = PassphraseRequest { key: key.clone(), wrong };
                    let answer = env.or_else(|| self.prompt.as_mut().and_then(|p| p.passphrase(&request)));
                    match answer {
                        Some(passphrase) => ssh::remember_passphrase(&key, passphrase),
                        None => return Err(GitError::SshPassphrase { key, wrong }),
                    }
                }
                Err(GitError::SshHostUnknown(host)) => {
                    let trusted = self.prompt.as_mut().is_some_and(|p| p.trust_host(&host));
                    if !trusted {
                        return Err(GitError::SshHostUnknown(host));
                    }
                    let dir = ssh::ssh_dir()
                        .ok_or_else(|| GitError::Other("no home folder for ~/.ssh/known_hosts".to_string()))?;
                    ssh::add_host(&dir, &host)?;
                }
                other => return other,
            }
        }
        operation()
    }

    /// Hold credentials that are asked for and work, instead of storing them
    /// at once: for an operation that can still be refused after the
    /// transfer (a clone of a repository that is not a vault). They serve
    /// this run meanwhile; [`Credentials::store_held`] stores them once the
    /// whole operation succeeded, [`Credentials::drop_held`] forgets them.
    pub fn hold(&mut self) {
        self.holding = true;
    }

    /// Store the held credentials and stop holding.
    pub fn store_held(&mut self) {
        self.holding = false;
        for (key, auth) in std::mem::take(&mut self.held) {
            self.store_now(&key, &auth);
        }
    }

    /// Forget the held credentials without storing them, and stop holding.
    pub fn drop_held(&mut self) {
        self.holding = false;
        for (key, _) in std::mem::take(&mut self.held) {
            self.session.remove(&key);
        }
    }

    fn remember(&mut self, key: &str, auth: &BasicAuth) {
        self.session.insert(key.to_string(), auth.clone());
        if self.holding {
            self.held.retain(|(k, _)| k != key);
            self.held.push((key.to_string(), auth.clone()));
            return;
        }
        self.store_now(key, auth);
    }

    fn store_now(&mut self, key: &str, auth: &BasicAuth) {
        match &self.store {
            Some(store) => {
                if let Err(why) = store.set(key, auth) {
                    self.notes.push(format!("The credentials for {key} were not remembered: {why}"));
                }
            }
            None => self.notes.push(format!(
                "The credentials for {key} will not be remembered: no credential store is available{}",
                self.store_error.as_deref().map(|w| format!(" ({w})")).unwrap_or_default()
            )),
        }
    }

    fn auth_error(&self, key: &str, access: Access, rejected: bool, cause: GitError) -> GitError {
        let need = match access {
            Access::Write => {
                "Pushing needs a personal access token with write access to the repository (on Forgejo and Gitea: write:repository)"
            }
            Access::Read => {
                "The personal access token needs read access to the repository (on Forgejo and Gitea: read:repository), and write access to push"
            }
        };
        let what = if rejected {
            format!("the server at {key} refused the user name and token")
        } else {
            format!("the server at {key} needs a user name and a personal access token, and none were given")
        };
        let detail = match cause {
            GitError::LfsAuth(why) => format!(" ({why})"),
            _ => String::new(),
        };
        let hint = match (&self.hint, rejected) {
            (Some(hint), false) => format!(". {hint}"),
            _ => String::new(),
        };
        GitError::Auth(super::redact_credentials(&format!("authentication failed: {what}{detail}. {need}{hint}")))
    }
}

/// Remove the stored credentials for `host` (spec "Forget credentials").
/// Returns the store key and whether there was an entry.
pub fn forget(store: &dyn CredentialStore, host: &str) -> Result<(String, bool), GitError> {
    let key = key_for_host(host)?;
    let removed = store.delete(&key).map_err(GitError::Other)?;
    Ok((key, removed))
}

/// A remote host of the registered vaults, for the credentials settings.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct HostCredentials {
    /// The store key, `https://<host>`.
    pub host: String,
    /// Names of the git-backed vaults whose `origin` is on this host.
    pub vaults: Vec<String>,
    /// Whether credentials are stored for it.
    pub stored: bool,
}

/// What the credentials settings show.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CredentialsOverview {
    /// Whether an OS credential store is available.
    pub available: bool,
    /// Why there is none, or why reading it failed (no token in it).
    pub error: Option<String>,
    /// One entry per host, sorted.
    pub hosts: Vec<HostCredentials>,
}

/// The hosts the `origin` remotes of `vaults` (name, root) are on, and
/// whether `store` holds credentials for each. Vaults that are not
/// git-backed, have no `origin` or a local one are skipped. Reads only.
pub fn overview(vaults: &[(String, std::path::PathBuf)], store: Result<Arc<dyn CredentialStore>, String>) -> CredentialsOverview {
    let mut hosts: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
    for (name, root) in vaults {
        let Some(key) = origin_url(root).and_then(|url| key_for_url(&url)) else { continue };
        let names = hosts.entry(key).or_default();
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    let (store, mut error) = match store {
        Ok(store) => (Some(store), None),
        Err(why) => (None, Some(why)),
    };
    let hosts = hosts
        .into_iter()
        .map(|(host, vaults)| {
            let stored = match &store {
                Some(store) => match store.get(&host) {
                    Ok(found) => found.is_some(),
                    Err(why) => {
                        error.get_or_insert(why);
                        false
                    }
                },
                None => false,
            };
            HostCredentials { host, vaults, stored }
        })
        .collect();
    CredentialsOverview { available: store.is_some(), error, hosts }
}

/// The URL of `origin` of the git-backed vault at `root`, read without
/// [`super::open`], which may attach a detached HEAD (a checkout): the
/// settings only look. `None` when the vault is not git-backed or has no
/// `origin`.
fn origin_url(root: &std::path::Path) -> Option<String> {
    if !matches!(super::detect(root), Ok(super::GitState::Backed(_))) {
        return None;
    }
    let repo = git2::Repository::open(root).ok()?;
    let remote = repo.find_remote(super::REMOTE).ok()?;
    remote.url().ok().map(str::to_string)
}

/// Tracks libgit2's credential requests for one network operation, so a
/// refusal or a missing credential becomes [`GitError::Auth`].
///
/// libgit2 calls the credential callback when the server answers 401: once
/// with nothing given yet, then again after each refusal. Answering a second
/// time would loop, so the second call (or a first call with no credentials)
/// fails the operation and is remembered here. A server that answers 403 to
/// credentials it was given (a token without write access, on a push) fails
/// on credentials too.
///
/// Credentials go only to the origin they are kept for: libgit2 follows a
/// redirect on the first request to another host, and that host gets none.
#[derive(Default)]
pub(crate) struct AuthTracker {
    state: std::cell::Cell<AuthState>,
    /// SSH remotes (change `add-ssh-remotes`): the keys to try and how far
    /// libgit2 got with them.
    ssh: std::cell::RefCell<SshTrack>,
}

/// How an SSH connection went, for [`AuthTracker::error`].
#[derive(Default)]
struct SshTrack {
    /// The keys, made on the first request ([`super::ssh::key_plan`]).
    plan: Option<super::ssh::KeyPlan>,
    /// The next key to give.
    next: usize,
    /// The key given last.
    given: Option<super::ssh::KeyChoice>,
    host: String,
    /// The host key `known_hosts` did not accept.
    host_error: Option<GitError>,
    /// Every key was refused (`Some(locked key)` when one waits for its
    /// passphrase).
    exhausted: Option<Option<std::path::PathBuf>>,
    /// The port of the SSH URL: libgit2's certificate callback names the
    /// host only.
    port: Option<u16>,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum AuthState {
    #[default]
    NotAsked,
    Given,
    Missing,
    Refused,
    /// Asked for by a host other than the allowed origin.
    OtherHost,
    /// Asked for over plain http to a host credentials never go to.
    Cleartext,
}

/// Why the operation ended when a plain http remote asked for credentials.
const CLEARTEXT: &str = "the remote needs credentials, and Cerbo sends them only over https, to this machine or to a Tailscale address; give the remote by its https:// URL";

/// Why the operation ended when another host asked for the credentials.
const OTHER_HOST: &str = "the remote redirected to another host, which asks for credentials; Cerbo sends the credentials only to the remote's own host";

impl AuthTracker {
    /// A tracker for an operation on the remote `url` (its SSH port, for
    /// the host key check).
    pub(crate) fn for_url(url: Option<&str>) -> AuthTracker {
        let tracker = AuthTracker::default();
        tracker.ssh.borrow_mut().port = url.and_then(super::ssh::parse_url).map(|u| u.port());
        tracker
    }

    /// Answer libgit2's credential requests from `auth` on `callbacks`, for
    /// URLs whose [key](key_for_url) is `allowed` only.
    pub(crate) fn install<'a>(
        &'a self,
        callbacks: &mut git2::RemoteCallbacks<'a>,
        auth: Option<&'a BasicAuth>,
        allowed: Option<&'a str>,
    ) {
        callbacks.certificate_check(move |cert, host| self.check_certificate(cert, host));
        callbacks.credentials(move |url, user, allowed_types| {
            if let Some(ssh_url) = super::ssh::parse_url(url) {
                return self.ssh_credential(&ssh_url, user, allowed_types);
            }
            if !allowed_types.contains(git2::CredentialType::USER_PASS_PLAINTEXT) {
                return Err(git2::Error::from_str("the remote asks for credentials Cerbo does not support (https only)"));
            }
            let Some(allowed) = allowed else {
                // Plain http to another machine, or no remote URL: no
                // credentials go there. Typing a token would not help, so
                // plain http is not an auth error that asks for one.
                if lfs::is_cleartext_http(url) {
                    self.state.set(AuthState::Cleartext);
                    return Err(git2::Error::from_str(CLEARTEXT));
                }
                self.state.set(AuthState::Missing);
                return Err(git2::Error::from_str("the remote needs credentials; Cerbo sends them only over https"));
            };
            if key_for_url(url).as_deref() != Some(allowed) {
                self.state.set(AuthState::OtherHost);
                return Err(git2::Error::from_str(OTHER_HOST));
            }
            match (self.state.get(), auth) {
                (AuthState::NotAsked, Some(auth)) => {
                    self.state.set(AuthState::Given);
                    git2::Cred::userpass_plaintext(&auth.username, &auth.password)
                }
                (AuthState::NotAsked, None) => {
                    self.state.set(AuthState::Missing);
                    Err(git2::Error::from_str("the remote needs credentials"))
                }
                _ => {
                    self.state.set(AuthState::Refused);
                    Err(git2::Error::from_str("the remote refused the credentials"))
                }
            }
        });
    }

    /// libgit2's certificate callback: an SSH host key is checked against
    /// `known_hosts` ([`super::ssh::check_host`]); a TLS certificate is left
    /// to libgit2's own check.
    fn check_certificate(&self, cert: &git2::cert::Cert<'_>, host: &str) -> Result<git2::CertificateCheckStatus, git2::Error> {
        use super::ssh;
        let Some(hostkey) = cert.as_hostkey() else { return Ok(git2::CertificateCheckStatus::CertificatePassthrough) };
        let Some(blob) = hostkey.hostkey() else {
            return Err(git2::Error::from_str("the SSH server's host key could not be read"));
        };
        let port = self.ssh.borrow().plan_port(host);
        let key = ssh::HostKey::from_blob(host, port, blob);
        let Some(dir) = ssh::ssh_dir() else {
            return Err(git2::Error::from_str("no home folder for ~/.ssh/known_hosts"));
        };
        match ssh::host_error(ssh::check_host(&dir, host, port, blob), key) {
            None => Ok(git2::CertificateCheckStatus::CertificateOk),
            Some(e) => {
                let message = e.to_string();
                self.ssh.borrow_mut().host_error = Some(e);
                Err(git2::Error::from_str(&message))
            }
        }
    }

    /// libgit2's credential callback for an SSH remote: the account name,
    /// then each key of [`super::ssh::key_plan`] in turn (libgit2 asks again
    /// after each refusal).
    fn ssh_credential(
        &self,
        url: &super::ssh::SshUrl,
        user: Option<&str>,
        allowed_types: git2::CredentialType,
    ) -> Result<git2::Cred, git2::Error> {
        use super::ssh::KeyChoice;
        let user = user.unwrap_or(url.user());
        if allowed_types.contains(git2::CredentialType::USERNAME) && !allowed_types.contains(git2::CredentialType::SSH_KEY) {
            return git2::Cred::username(user);
        }
        if !allowed_types.contains(git2::CredentialType::SSH_KEY) {
            return Err(git2::Error::from_str("the SSH server asks for a password; Cerbo signs in with SSH keys only"));
        }
        let mut track = self.ssh.borrow_mut();
        track.host = url.host.clone();
        let next = track.next;
        let plan = track.plan.get_or_insert_with(super::ssh::key_plan);
        let choice = plan.choices.get(next).cloned();
        let locked = plan.locked.clone();
        match choice {
            Some(choice) => {
                track.next += 1;
                track.given = Some(choice.clone());
                match choice {
                    KeyChoice::Agent => git2::Cred::ssh_key_from_agent(user),
                    KeyChoice::File { path, passphrase } => git2::Cred::ssh_key(user, None, &path, passphrase.as_deref()),
                }
            }
            None => {
                track.exhausted = Some(locked);
                Err(git2::Error::from_str("the SSH server accepted none of the keys"))
            }
        }
    }

    /// The error for a failed libgit2 network call: [`GitError::Auth`] when
    /// it failed on credentials.
    pub(crate) fn error(&self, e: git2::Error) -> GitError {
        if let Some(ssh_error) = self.ssh_error(&e) {
            return ssh_error;
        }
        let state = self.state.get();
        if state == AuthState::OtherHost {
            return GitError::Other(OTHER_HOST.to_string());
        }
        if state == AuthState::Cleartext {
            return GitError::Other(CLEARTEXT.to_string());
        }
        let auth_failed = matches!(state, AuthState::Missing | AuthState::Refused)
            || e.code() == git2::ErrorCode::Auth
            || (state == AuthState::Given && is_forbidden(&e));
        if auth_failed {
            GitError::Auth(super::redact_credentials(&format!("authentication failed: {}", e.message())))
        } else {
            e.into()
        }
    }
}

impl AuthTracker {
    /// The error of a failed SSH connection, or `None` when SSH was not
    /// involved.
    fn ssh_error(&self, e: &git2::Error) -> Option<GitError> {
        use super::ssh::KeyChoice;
        let mut track = self.ssh.borrow_mut();
        if let Some(host_error) = track.host_error.take() {
            return Some(host_error);
        }
        if let Some(locked) = track.exhausted.take() {
            return Some(match locked {
                Some(key) => GitError::SshPassphrase { key, wrong: false },
                None => super::ssh::no_key_error(&track.host, track.plan.as_ref()?),
            });
        }
        // libssh2 fails at once (no new request) when a key file cannot be
        // opened with the passphrase given.
        if let Some(KeyChoice::File { path, passphrase: Some(_) }) = &track.given {
            let message = e.message().to_ascii_lowercase();
            if e.class() == git2::ErrorClass::Ssh && (message.contains("passphrase") || message.contains("private key")) {
                return Some(GitError::SshPassphrase { key: path.clone(), wrong: true });
            }
        }
        if track.plan.is_some() && e.code() == git2::ErrorCode::Auth {
            return Some(super::ssh::no_key_error(&track.host, track.plan.as_ref()?));
        }
        None
    }
}

impl SshTrack {
    /// The port of the SSH remote being reached, from its URL
    /// ([`AuthTracker::for_url`]); 22 when unknown.
    fn plan_port(&self, _host: &str) -> u16 {
        self.port.unwrap_or(22)
    }
}

/// Whether libgit2 failed on an HTTP 403 answer ("unexpected http status
/// code: 403"): the server knows the credentials but they do not allow the
/// operation, as Forgejo, Gitea and GitHub answer a push with a read-only
/// token.
fn is_forbidden(e: &git2::Error) -> bool {
    e.class() == git2::ErrorClass::Http && e.message().contains("403")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auth(user: &str, token: &str) -> BasicAuth {
        BasicAuth { username: user.to_string(), password: token.to_string() }
    }

    fn mock_keyring() -> KeyringStore {
        KeyringStore::new(keyring_core::mock::Store::new().unwrap())
    }

    #[test]
    fn keys_are_scheme_and_host() {
        assert_eq!(key_for_url("https://Forge.Example/u/notes.git").as_deref(), Some("https://forge.example"));
        assert_eq!(key_for_url("https://u:t@forge.example:8443/u/notes.git").as_deref(), Some("https://forge.example:8443"));
        assert_eq!(key_for_url("http://127.0.0.1:137/vault.git").as_deref(), Some("http://127.0.0.1:137"));
        // No credentials in cleartext, none for local remotes.
        assert_eq!(key_for_url("http://forge.example/u/notes.git"), None);
        assert_eq!(key_for_url("/srv/git/notes.git"), None);
        assert_eq!(key_for_url("file:///srv/git/notes.git"), None);
        assert_eq!(key_for_host("forge.example").unwrap(), "https://forge.example");
        assert_eq!(key_for_host(" Forge.Example:8443 ").unwrap(), "https://forge.example:8443");
        assert_eq!(key_for_host("https://forge.example/u/notes.git").unwrap(), "https://forge.example");
        assert!(key_for_host("forge.example/u").is_err());
        assert!(key_for_host("").is_err());
        let err = key_for_host("u:secret@forge.example").unwrap_err().to_string();
        assert!(!err.contains("secret"), "{err}");
    }

    #[test]
    fn keyring_store_keeps_username_and_token_per_host() {
        let store = mock_keyring();
        assert_eq!(store.get("https://forge.example").unwrap(), None);
        store.set("https://forge.example", &auth("ann", "tok-137")).unwrap();
        store.set("https://other.example", &auth("bob", "tok-2")).unwrap();
        assert_eq!(store.get("https://forge.example").unwrap(), Some(auth("ann", "tok-137")));
        store.set("https://forge.example", &auth("ann", "tok-new")).unwrap();
        assert_eq!(store.get("https://forge.example").unwrap(), Some(auth("ann", "tok-new")));
        assert!(store.delete("https://forge.example").unwrap());
        assert!(!store.delete("https://forge.example").unwrap());
        assert_eq!(store.get("https://forge.example").unwrap(), None);
        assert_eq!(store.get("https://other.example").unwrap(), Some(auth("bob", "tok-2")));
    }

    #[test]
    fn keyring_errors_never_show_the_secret() {
        let message = describe_keyring_error(keyring_core::Error::BadEncoding(b"tok-137".to_vec()));
        assert!(!message.contains("tok-137"), "{message}");
    }

    /// A prompt that answers from a list and records what it was asked.
    struct Scripted {
        answers: Vec<Option<BasicAuth>>,
        asked: Arc<Mutex<Vec<PromptRequest>>>,
    }

    impl Prompt for Scripted {
        fn ask(&mut self, request: &PromptRequest) -> Option<BasicAuth> {
            self.asked.lock().unwrap().push(request.clone());
            if self.answers.is_empty() { None } else { self.answers.remove(0) }
        }
    }

    fn scripted(answers: Vec<Option<BasicAuth>>) -> (Box<dyn Prompt>, Arc<Mutex<Vec<PromptRequest>>>) {
        let asked = Arc::new(Mutex::new(Vec::new()));
        (Box::new(Scripted { answers, asked: asked.clone() }), asked)
    }

    /// A server that accepts only `want`.
    fn server(want: Option<BasicAuth>) -> impl FnMut(Option<&BasicAuth>) -> Result<&'static str, GitError> {
        move |given| match (&want, given) {
            (None, _) => Ok("ok"),
            (Some(w), Some(g)) if w == g => Ok("ok"),
            _ => Err(GitError::Auth("refused".to_string())),
        }
    }

    const URL: &str = "https://forge.example/u/notes.git";
    const KEY: &str = "https://forge.example";

    #[test]
    fn public_remote_needs_no_credentials_and_never_asks() {
        let store = Arc::new(MemoryStore::new());
        let (prompt, asked) = scripted(vec![]);
        let mut creds = Credentials::new(Ok(store.clone())).with_prompt(prompt);
        assert_eq!(creds.run(URL, Access::Read, server(None)).unwrap(), "ok");
        assert!(asked.lock().unwrap().is_empty());
        assert_eq!(store.get(KEY).unwrap(), None);
    }

    #[test]
    fn stored_credentials_are_used_without_asking() {
        let store = Arc::new(MemoryStore::new());
        store.set(KEY, &auth("ann", "tok-137")).unwrap();
        let (prompt, asked) = scripted(vec![]);
        let mut creds = Credentials::new(Ok(store)).with_prompt(prompt);
        assert_eq!(creds.run(URL, Access::Write, server(Some(auth("ann", "tok-137")))).unwrap(), "ok");
        assert!(asked.lock().unwrap().is_empty());
    }

    #[test]
    fn asked_credentials_are_stored_only_after_success() {
        let store = Arc::new(MemoryStore::new());
        let (prompt, asked) = scripted(vec![Some(auth("ann", "tok-137"))]);
        let mut creds = Credentials::new(Ok(store.clone())).with_prompt(prompt);
        let mut calls = 0;
        let mut inner = server(Some(auth("ann", "tok-137")));
        let result = creds.run(URL, Access::Write, |a| {
            calls += 1;
            // Not stored while the operation runs.
            assert_eq!(store.get(KEY).unwrap(), None);
            inner(a)
        });
        assert_eq!(result.unwrap(), "ok");
        assert_eq!(calls, 2);
        assert_eq!(store.get(KEY).unwrap(), Some(auth("ann", "tok-137")));
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0], PromptRequest { origin: KEY.to_string(), access: Access::Write, rejected: false, remembered: true });
        assert!(creds.notes().is_empty());
    }

    #[test]
    fn wrong_token_fails_stores_nothing_and_says_write_access_is_needed() {
        let store = Arc::new(MemoryStore::new());
        let (prompt, _) = scripted(vec![Some(auth("ann", "wrong-137"))]);
        let mut creds = Credentials::new(Ok(store.clone())).with_prompt(prompt);
        let err = creds.run(URL, Access::Write, server(Some(auth("ann", "right")))).unwrap_err();
        assert!(matches!(err, GitError::Auth(_)), "{err:?}");
        let message = err.to_string();
        assert!(message.contains("refused"), "{message}");
        assert!(message.contains("write access"), "{message}");
        assert!(!message.contains("wrong-137"), "{message}");
        assert_eq!(store.get(KEY).unwrap(), None);
    }

    #[test]
    fn rejected_stored_credentials_lead_to_a_prompt_and_are_replaced() {
        let store = Arc::new(MemoryStore::new());
        store.set(KEY, &auth("ann", "expired")).unwrap();
        let (prompt, asked) = scripted(vec![Some(auth("ann", "fresh"))]);
        let mut creds = Credentials::new(Ok(store.clone())).with_prompt(prompt);
        creds.run(URL, Access::Write, server(Some(auth("ann", "fresh")))).unwrap();
        assert!(asked.lock().unwrap()[0].rejected);
        assert_eq!(store.get(KEY).unwrap(), Some(auth("ann", "fresh")));
    }

    #[test]
    fn environment_credentials_never_prompt_and_are_not_stored() {
        let store = Arc::new(MemoryStore::new());
        let (prompt, asked) = scripted(vec![Some(auth("x", "y"))]);
        let mut creds = Credentials::new(Ok(store.clone()))
            .with_env(Some(auth("ci", "env-137")))
            .with_prompt(prompt);
        creds.run(URL, Access::Write, server(Some(auth("ci", "env-137")))).unwrap();
        let err = creds.run(URL, Access::Write, server(Some(auth("ci", "other")))).unwrap_err();
        assert!(err.is_auth());
        assert!(asked.lock().unwrap().is_empty());
        assert_eq!(store.get(KEY).unwrap(), None);
    }

    #[test]
    fn no_prompt_and_no_credentials_fails_with_the_hint() {
        let mut creds = Credentials::new(Ok(Arc::new(MemoryStore::new()))).with_hint("Set CERBO_GIT_USERNAME and CERBO_GIT_TOKEN");
        let err = creds.run(URL, Access::Read, server(Some(auth("a", "b")))).unwrap_err();
        let message = err.to_string();
        assert!(message.contains("none were given"), "{message}");
        assert!(message.contains("CERBO_GIT_TOKEN"), "{message}");
    }

    #[test]
    fn without_a_store_credentials_serve_this_run_only_and_say_so() {
        let (prompt, asked) = scripted(vec![Some(auth("ann", "tok-137"))]);
        let mut creds = Credentials::new(Err("no Secret Service".to_string())).with_prompt(prompt);
        assert!(!creds.remembers());
        creds.run(URL, Access::Write, server(Some(auth("ann", "tok-137")))).unwrap();
        assert!(!asked.lock().unwrap()[0].remembered);
        assert_eq!(creds.notes().len(), 1);
        assert!(creds.notes()[0].contains("will not be remembered"), "{:?}", creds.notes());
        assert!(!creds.notes()[0].contains("tok-137"));
        // A second operation of the same run does not ask again.
        creds.run(URL, Access::Write, server(Some(auth("ann", "tok-137")))).unwrap();
        assert_eq!(asked.lock().unwrap().len(), 1);
        assert_eq!(creds.lookup(URL), Some(auth("ann", "tok-137")));
    }

    #[test]
    fn local_and_cleartext_remotes_get_no_credentials() {
        let store = Arc::new(MemoryStore::new());
        let mut creds = Credentials::new(Ok(store)).with_env(Some(auth("ci", "env-137")));
        for url in ["/srv/notes.git", "file:///srv/notes.git", "http://forge.example/notes.git"] {
            creds.run(url, Access::Write, |a| {
                assert!(a.is_none(), "{url}");
                Ok(())
            })
            .unwrap();
        }
    }

    #[test]
    fn other_errors_pass_through_without_asking() {
        let (prompt, asked) = scripted(vec![Some(auth("a", "b"))]);
        let mut creds = Credentials::new(Ok(Arc::new(MemoryStore::new()))).with_prompt(prompt);
        let err = creds.run(URL, Access::Write, |_| Err::<(), _>(GitError::PushRejected("moved".into()))).unwrap_err();
        assert!(matches!(err, GitError::PushRejected(_)));
        assert!(asked.lock().unwrap().is_empty());
    }

    #[test]
    fn environment_gives_credentials_only_when_both_are_set() {
        // No other test reads these variables.
        // SAFETY: tests of this crate do not read the environment concurrently
        // with these two variables.
        unsafe {
            std::env::set_var(ENV_USERNAME, "ci");
            std::env::remove_var(ENV_TOKEN);
        }
        assert_eq!(env_credentials(), None);
        unsafe { std::env::set_var(ENV_TOKEN, "") };
        assert_eq!(env_credentials(), None);
        unsafe { std::env::set_var(ENV_TOKEN, "env-137") };
        assert_eq!(env_credentials(), Some(auth("ci", "env-137")));
        unsafe {
            std::env::remove_var(ENV_USERNAME);
            std::env::remove_var(ENV_TOKEN);
        }
    }

    #[test]
    fn forget_removes_the_entry_for_a_host() {
        let store = mock_keyring();
        store.set(KEY, &auth("ann", "tok")).unwrap();
        assert_eq!(forget(&store, "forge.example").unwrap(), (KEY.to_string(), true));
        assert_eq!(forget(&store, "forge.example").unwrap(), (KEY.to_string(), false));
    }
}
