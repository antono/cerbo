//! SSH remotes (change `add-ssh-remotes`, tasks 3.2, 3.3, 4.1; spec
//! `vault-git-credentials` "SSH key authentication", "Key passphrase", "SSH
//! host key check"; spec `vault-git-lfs` "LFS transfer").
//!
//! A throwaway `sshd` (OpenSSH, from the dev shell) runs as the current user
//! on 127.0.0.1, serving a bare repository; keys and `known_hosts` live in a
//! temporary folder ([`ssh::ENV_SSH_DIR`]) and ssh-agent is not used. Without
//! `sshd` on PATH the test says so and passes.
//!
//! One test runs every scenario in turn: they share the process-wide key
//! folder and the passphrases kept in memory.

#![cfg(feature = "ssh")]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#![allow(clippy::disallowed_methods)]

#[path = "support/mock_lfs.rs"]
mod mock_lfs;

use cerbo_core::git::credentials::{MemoryStore, PassphraseRequest, Prompt, PromptRequest};
use cerbo_core::git::ssh::{self, HostKey};
use cerbo_core::git::sync::{self, SyncHooks};
use cerbo_core::git::{self, BasicAuth, CloneOptions, CloneOutcome, Credentials, GitError};
use cerbo_core::{layout, object, CerboContext};
use git2::Repository;
use mock_lfs::MockLfs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

const VAULT_ID: &str = "00000000-0000-4000-8000-000000000137";
const PASSPHRASE: &str = "pass-137";

fn which(program: &str) -> Option<PathBuf> {
    let out = Command::new("sh").arg("-c").arg(format!("command -v {program}")).output().ok()?;
    out.status.success().then(|| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
}

fn run(cmd: &mut Command) {
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{cmd:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn keygen(path: &Path, kind: &str, passphrase: &str) {
    run(Command::new("ssh-keygen").args(["-q", "-t", kind, "-N", passphrase, "-C", "cerbo-test", "-f"]).arg(path));
}

fn current_user() -> String {
    std::env::var("USER").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| {
        let out = Command::new("id").arg("-un").output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    })
}

/// A running `sshd` and its folders.
struct Sshd {
    tmp: TempDir,
    port: u16,
    child: Child,
}

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Sshd {
    fn dir(&self) -> PathBuf {
        self.tmp.path().join("server")
    }

    /// The client's key folder (`~/.ssh` for Cerbo here).
    fn client(&self) -> PathBuf {
        self.tmp.path().join("client")
    }

    fn url(&self, repo: &Path) -> String {
        format!("ssh://{}@127.0.0.1:{}{}", current_user(), self.port, repo.display())
    }

    fn host_key_blob(&self) -> Vec<u8> {
        use base64::Engine;
        let text = std::fs::read_to_string(self.dir().join("host_key.pub")).unwrap();
        base64::engine::general_purpose::STANDARD.decode(text.split_whitespace().nth(1).unwrap()).unwrap()
    }

    fn authorize(&self, public_key: &Path) {
        let mut keys = std::fs::read_to_string(self.dir().join("authorized_keys")).unwrap_or_default();
        keys.push_str(&std::fs::read_to_string(public_key).unwrap());
        std::fs::write(self.dir().join("authorized_keys"), keys).unwrap();
    }

    fn start() -> Option<Sshd> {
        let sshd = which("sshd")?;
        let git = which("git")?;
        let tmp = TempDir::new().unwrap();
        let server = tmp.path().join("server");
        let client = tmp.path().join("client");
        std::fs::create_dir_all(server.join("bin")).unwrap();
        std::fs::create_dir_all(&client).unwrap();
        keygen(&server.join("host_key"), "ed25519", "");
        keygen(&client.join("id_ed25519"), "ed25519", "");
        // Every command runs with git and the test's git-lfs-authenticate on
        // PATH, whatever the user's login shell sets up.
        let force = server.join("bin/force");
        std::fs::write(
            &force,
            format!(
                "#!/bin/sh\nexport PATH=\"{}:{}:/usr/bin:/bin\"\nexec sh -c \"$SSH_ORIGINAL_COMMAND\"\n",
                server.join("bin").display(),
                git.parent().unwrap().display()
            ),
        )
        .unwrap();
        make_executable(&force);
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        std::fs::write(
            server.join("sshd_config"),
            format!(
                "Port {port}\nListenAddress 127.0.0.1\nHostKey {d}/host_key\nAuthorizedKeysFile {d}/authorized_keys\n\
                 PidFile {d}/sshd.pid\nStrictModes no\nUsePAM no\nPasswordAuthentication no\n\
                 KbdInteractiveAuthentication no\nMaxAuthTries 50\nForceCommand {force}\n",
                d = server.display(),
                force = force.display()
            ),
        )
        .unwrap();
        let child = Command::new(sshd)
            .args(["-D", "-e", "-f"])
            .arg(server.join("sshd_config"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let sshd = Sshd { tmp, port, child };
        sshd.authorize(&client.join("id_ed25519.pub"));
        for _ in 0..100 {
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return Some(sshd);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("sshd did not start listening");
    }
}

fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// What the test's prompt answers and what it was asked.
#[derive(Default)]
struct Answers {
    trust: bool,
    passphrases: Vec<String>,
    asked_hosts: Vec<HostKey>,
    asked_passphrases: Vec<PassphraseRequest>,
}

#[derive(Clone, Default)]
struct TestPrompt(Arc<Mutex<Answers>>);

impl Prompt for TestPrompt {
    fn ask(&mut self, _request: &PromptRequest) -> Option<BasicAuth> {
        panic!("an SSH remote never asks for a user name and token")
    }

    fn passphrase(&mut self, request: &PassphraseRequest) -> Option<String> {
        let mut answers = self.0.lock().unwrap();
        answers.asked_passphrases.push(request.clone());
        (!answers.passphrases.is_empty()).then(|| answers.passphrases.remove(0))
    }

    fn trust_host(&mut self, key: &HostKey) -> bool {
        let mut answers = self.0.lock().unwrap();
        answers.asked_hosts.push(key.clone());
        answers.trust
    }
}

fn creds(prompt: Option<&TestPrompt>) -> Credentials {
    let creds = Credentials::new(Ok(Arc::new(MemoryStore::new())));
    match prompt {
        Some(prompt) => creds.with_prompt(Box::new(prompt.clone())),
        None => creds,
    }
}

fn vault(root: &Path, url: &str) -> CerboContext {
    std::fs::create_dir_all(layout::objects_dir(root)).unwrap();
    std::fs::write(layout::config_file(root), format!("id = \"{VAULT_ID}\"\n")).unwrap();
    git::init(root, Some(url), &author()).unwrap();
    CerboContext { config_dir: root.to_path_buf(), cache_dir: root.with_extension("cache") }
}

fn author() -> git2::Signature<'static> {
    git2::Signature::now("Test User", "test@example.com").unwrap()
}

const IDENTITY: Option<(&str, &str)> = Some(("Test User", "test@example.com"));

fn sync_with(root: &Path, creds: &mut Credentials) -> Result<sync::SyncReport, GitError> {
    sync::sync(root, creds, IDENTITY, SyncHooks::default())
}

fn remote_main(bare: &Path) -> Option<git2::Oid> {
    Repository::open_bare(bare).unwrap().refname_to_id("refs/heads/main").ok()
}

fn head(root: &Path) -> git2::Oid {
    Repository::open(root).unwrap().head().unwrap().target().unwrap()
}

#[test]
fn ssh_remote_end_to_end() {
    let Some(server) = Sshd::start() else {
        eprintln!("sshd is not on PATH: SSH remote tests skipped (run them in `devenv shell`)");
        return;
    };
    // SAFETY: the only test of this binary, before any thread of its own.
    unsafe {
        std::env::set_var(ssh::ENV_SSH_DIR, server.client());
        std::env::remove_var("SSH_AUTH_SOCK");
        std::env::remove_var(ssh::ENV_SSH_PASSPHRASE);
    }
    let work = TempDir::new().unwrap();
    let bare = work.path().join("remote.git");
    Repository::init_bare(&bare).unwrap().set_head("refs/heads/main").unwrap();
    let url = server.url(&bare);
    let root = work.path().join("notes");
    let ctx = vault(&root, &url);
    let known_hosts = server.client().join("known_hosts");

    // Unknown host, nobody to ask: refused, known_hosts untouched.
    let err = sync_with(&root, &mut creds(None)).unwrap_err();
    let GitError::SshHostUnknown(key) = &err else { panic!("expected an unknown host, got {err:?}") };
    assert_eq!(key.fingerprint, ssh::fingerprint(&server.host_key_blob()));
    assert_eq!(key.name(), format!("[127.0.0.1]:{}", server.port));
    assert!(!known_hosts.exists());

    // Asked and declined: the same.
    let prompt = TestPrompt::default();
    assert!(matches!(sync_with(&root, &mut creds(Some(&prompt))), Err(GitError::SshHostUnknown(_))));
    assert_eq!(prompt.0.lock().unwrap().asked_hosts.len(), 1);
    assert!(!known_hosts.exists());

    // Trusted: added to known_hosts, and the sync pushes.
    prompt.0.lock().unwrap().trust = true;
    let report = sync_with(&root, &mut creds(Some(&prompt))).unwrap();
    assert!(report.pushed.is_some(), "{report:?}");
    assert_eq!(remote_main(&bare), Some(head(&root)));
    let known = std::fs::read_to_string(&known_hosts).unwrap();
    assert!(known.starts_with(&format!("[127.0.0.1]:{} ssh-ed25519 ", server.port)), "{known}");

    // Known now: no question, also for a clone over SSH.
    let clone_root = work.path().join("clone.cerbo");
    let cloned = git::clone_vault(
        &CerboContext { config_dir: work.path().join("machine"), cache_dir: work.path().join("machine-cache") },
        &url,
        &clone_root,
        &CloneOptions { name: None, init_empty: false, register_old_layout: false, progress: None },
        &mut creds(None),
    )
    .unwrap();
    assert!(matches!(cloned, CloneOutcome::Cloned { .. }), "{cloned:?}");
    assert_eq!(Repository::open(&clone_root).unwrap().find_remote("origin").unwrap().url().unwrap(), url);

    // A changed host key is refused and never asked about.
    let good_known = known.clone();
    let other = work.path().join("other_host_key");
    keygen(&other, "ed25519", "");
    let other_key = std::fs::read_to_string(other.with_extension("pub")).unwrap();
    let mut fields = other_key.split_whitespace();
    let (kind, blob) = (fields.next().unwrap(), fields.next().unwrap());
    std::fs::write(&known_hosts, format!("[127.0.0.1]:{} {kind} {blob}\n", server.port)).unwrap();
    let asked_before = prompt.0.lock().unwrap().asked_hosts.len();
    let err = git::fetch::fetch_with(&root, &mut creds(Some(&prompt))).unwrap_err();
    assert!(matches!(err, GitError::SshHostChanged(_)), "{err:?}");
    assert!(err.to_string().contains("known_hosts"), "{err}");
    assert_eq!(prompt.0.lock().unwrap().asked_hosts.len(), asked_before);
    assert_eq!(std::fs::read_to_string(&known_hosts).unwrap(), format!("[127.0.0.1]:{} {kind} {blob}\n", server.port));
    std::fs::write(&known_hosts, &good_known).unwrap();

    // No key the server accepts: an error that says what was tried.
    let key = server.client().join("id_ed25519");
    let aside = work.path().join("id_ed25519.aside");
    std::fs::rename(&key, &aside).unwrap();
    let stranger = server.client().join("id_rsa");
    keygen(&stranger, "rsa", "");
    let err = git::fetch::fetch_with(&root, &mut creds(None)).unwrap_err();
    assert!(matches!(err, GitError::SshAuth(_)), "{err:?}");
    assert!(err.to_string().contains("accepted none") && err.to_string().contains("id_rsa"), "{err}");
    assert!(!err.is_auth(), "an SSH refusal never asks for a token");
    std::fs::remove_file(&stranger).unwrap();
    std::fs::remove_file(stranger.with_extension("pub")).unwrap();

    // An encrypted key: its passphrase is asked for (a wrong one again).
    let locked = server.client().join("id_ecdsa");
    keygen(&locked, "ecdsa", PASSPHRASE);
    server.authorize(&locked.with_extension("pub"));
    let err = git::fetch::fetch_with(&root, &mut creds(None)).unwrap_err();
    assert_eq!(err, GitError::SshPassphrase { key: locked.clone(), wrong: false });
    let prompt = TestPrompt::default();
    prompt.0.lock().unwrap().passphrases = vec!["wrong-137".to_string(), PASSPHRASE.to_string()];
    git::fetch::fetch_with(&root, &mut creds(Some(&prompt))).unwrap();
    let asked = prompt.0.lock().unwrap().asked_passphrases.clone();
    assert_eq!(
        asked,
        vec![
            PassphraseRequest { key: locked.clone(), wrong: false },
            PassphraseRequest { key: locked.clone(), wrong: true }
        ]
    );
    // Kept in memory: a later run without a prompt (cerboid's background
    // fetch) uses it.
    git::fetch::fetch_with(&root, &mut creds(None)).unwrap();
    std::fs::rename(&aside, &key).unwrap();

    // Attachments over SSH: git-lfs-authenticate hands out the endpoint and
    // a token, which goes with the batch requests only.
    let lfs = MockLfs::start();
    lfs.with(|s| s.require_auth = Some("RemoteAuth tok-137".to_string()));
    let script = server.dir().join("bin/git-lfs-authenticate");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\n[ \"$1\" = '{}' ] || exit 2\necho '{{\"href\":\"{}\",\"header\":{{\"Authorization\":\"RemoteAuth tok-137\"}},\"expires_in\":137}}'\n",
            bare.display(),
            lfs.url
        ),
    )
    .unwrap();
    make_executable(&script);
    let bytes: Vec<u8> = (0..1500u32).map(|i| (i % 251) as u8).collect();
    let id = object::attachment_add_bytes(&ctx, "scan.pdf", &bytes).unwrap();
    git::open(&root).unwrap().commit_vault_data("attachment\n", &author()).unwrap();
    let report = sync_with(&root, &mut creds(None)).unwrap();
    assert_eq!(report.pushed.as_ref().map(|p| p.lfs_objects), Some(1), "{report:?}");
    assert_eq!(remote_main(&bare), Some(head(&root)));
    let oid = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(&bytes));
    assert_eq!(lfs.object(&oid).as_deref(), Some(&bytes[..]));
    assert!(lfs.with(|s| s.auth_headers.iter().all(|h| h == "RemoteAuth tok-137")));
    let _ = id;
}
