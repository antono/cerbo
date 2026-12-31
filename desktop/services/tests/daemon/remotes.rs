//! Remotes that ask: a user name and token, an SSH host, a key's passphrase;
//! and a vault that is a submodule nobody fetched.

#[path = "../../../../core/tests/support/mock_git_http.rs"]
mod mock_git_http;

use crate::support::{Machine, Setup, private_home};
use cerbo_core::git::git2::{IndexAddOption, Repository, Signature};
use cerbo_core::rpc::{self, GitAuth, SshAnswer};
use cerbo_core::vault::Vault;
use cerbo_services::daemon::*;
use std::path::Path;
use std::process::{Child, Command, Stdio};

fn token(token: &str) -> RemoteAnswer {
    RemoteAnswer { auth: Some(GitAuth { username: "ann".into(), token: token.into() }), ssh: None }
}

fn passphrase(passphrase: &str) -> RemoteAnswer {
    RemoteAnswer { auth: None, ssh: Some(SshAnswer { passphrase: Some(passphrase.into()), trust_host: None }) }
}

fn trust(fingerprint: &str) -> RemoteAnswer {
    RemoteAnswer { auth: None, ssh: Some(SshAnswer { passphrase: None, trust_host: Some(fingerprint.into()) }) }
}

/// A machine whose vault "notes" has `origin` at what `url` makes of the
/// folder with the bare repository `notes.git`.
fn with_remote(url: impl FnOnce(&Path) -> String) -> (Machine, Vault) {
    let setup = Setup::new();
    let vault = setup.vault("notes");
    let machine = setup.start();
    machine.sign_commits();
    machine.bare("notes.git");
    machine.services.git_init(&vault.id, Some(&url(machine.root.path()))).unwrap();
    (machine, vault)
}

fn pushed(report: SyncReport) {
    assert!(matches!(report, SyncReport::Merged { pushed: Some(_), .. }), "{report:?}");
}

#[test]
fn a_remote_that_wants_a_token_asks_and_takes_the_answer() {
    let mut server = None;
    let (machine, vault) = with_remote(|root| {
        let started = server.insert(mock_git_http::MockGitHttp::start(root));
        started.with(|s| s.require_auth = Some(mock_git_http::basic("ann", "tok-137")));
        started.url("notes.git")
    });
    let services = &machine.services;
    let error = services.git_sync(&vault.id, RemoteAnswer::default()).unwrap_err();
    assert!(error.is(rpc::CODE_AUTH_REQUIRED), "{error:?}");
    let error = services.git_sync(&vault.id, token("wrong-137")).unwrap_err();
    assert!(error.is(rpc::CODE_AUTH_REQUIRED) && !error.message.contains("wrong-137"), "{error:?}");
    let report = services.git_sync(&vault.id, token("tok-137")).unwrap();
    let SyncReport::Merged { pushed: Some(_), notes, .. } = report else { panic!("{report:?}") };
    assert!(!notes.is_empty(), "the token could not be stored, which the person is told");

    // The same questions for a clone, which runs in the app.
    let bo = Setup::new().start();
    let url = server.unwrap().url("notes.git");
    let clone = |answer| bo.services.vault_clone(CloneRequest { url: url.clone(), answer, ..Default::default() });
    let answer = clone(RemoteAnswer::default()).unwrap();
    assert!(matches!(answer, CloneAnswer::AuthRequired { rejected: false, .. }), "{answer:?}");
    let answer = clone(token("wrong-137")).unwrap();
    assert!(matches!(answer, CloneAnswer::AuthRequired { rejected: true, .. }), "{answer:?}");
    let answer = clone(token("tok-137")).unwrap();
    let CloneAnswer::Cloned { vault: cloned, notes, .. } = answer else { panic!("{answer:?}") };
    assert_eq!(cloned.id, vault.id);
    assert!(!notes.is_empty(), "there is no credential store here, which the person is told");

    let overview = bo.services.credentials_overview().unwrap();
    assert!(!overview.available, "{overview:?}");
    let error = bo.services.git_logout("127.0.0.1").unwrap_err();
    assert!(error.message.starts_with("no credential store is available: "), "{error}");
}

struct Sshd {
    child: Child,
    port: u16,
    // Removed after the server ended.
    dir: tempfile::TempDir,
}

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn output(program: &str, args: &[&str]) -> String {
    let out = Command::new(program).args(args).output().unwrap_or_else(|e| panic!("{program}: {e} (dev shell?)"));
    assert!(out.status.success(), "{program}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().into()
}

impl Sshd {
    /// A server for whoever has the key `key`.
    fn start(key: &Path) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().display();
        output("ssh-keygen", &["-q", "-t", "ed25519", "-N", "", "-f", &format!("{d}/host_key")]);
        std::fs::copy(key.with_extension("pub"), dir.path().join("authorized_keys")).unwrap();
        let git = output("sh", &["-c", "dirname \"$(command -v git)\""]);
        let force = dir.path().join("force");
        let script = format!("#!/bin/sh\nPATH=\"{git}:/usr/bin:/bin\" exec sh -c \"$SSH_ORIGINAL_COMMAND\"\n");
        std::fs::write(&force, script).unwrap();
        std::fs::set_permissions(&force, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let config = format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {d}/host_key\nAuthorizedKeysFile {d}/authorized_keys\n\
             PidFile {d}/pid\nStrictModes no\nUsePAM no\nPasswordAuthentication no\n\
             KbdInteractiveAuthentication no\nForceCommand {d}/force\n"
        );
        std::fs::write(dir.path().join("config"), config).unwrap();
        let child = Command::new(output("sh", &["-c", "command -v sshd"]))
            .args(["-D", "-e", "-f", &format!("{d}/config")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let sshd = Self { child, port, dir };
        for _ in 0..200 {
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return sshd;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("sshd did not start");
    }

    fn fingerprint(&self) -> String {
        let line = output("ssh-keygen", &["-lf", &self.dir.path().join("host_key.pub").to_string_lossy()]);
        line.split_whitespace().nth(1).unwrap().into()
    }
}

#[test]
fn an_ssh_remote_asks_about_the_host_and_the_key() {
    let ssh = private_home().join("ssh");
    let key = ssh.join("id_ed25519");
    output("ssh-keygen", &["-q", "-t", "ed25519", "-N", "pass-137", "-f", &key.to_string_lossy()]);
    let sshd = Sshd::start(&key);
    let user = output("id", &["-un"]);
    let url = |root: &Path| format!("ssh://{user}@127.0.0.1:{}{}/notes.git", sshd.port, root.display());
    let (machine, vault) = with_remote(url);
    let sync = |answer| machine.services.git_sync(&vault.id, answer);

    let error = sync(RemoteAnswer::default()).unwrap_err();
    assert!(error.is(rpc::CODE_SSH_HOST_UNKNOWN), "{error:?}");
    let shown = error.data.as_ref().unwrap()["fingerprint"].as_str().unwrap();
    assert_eq!(shown, sshd.fingerprint());
    let error = sync(trust("SHA256:another")).unwrap_err();
    assert!(error.is(rpc::CODE_SSH_HOST_UNKNOWN), "another key than the confirmed one: {error:?}");

    let error = sync(trust(shown)).unwrap_err();
    assert!(error.is(rpc::CODE_SSH_PASSPHRASE_REQUIRED), "{error:?}");
    let asked = |wrong: bool| serde_json::json!({ "key": key, "wrong": wrong });
    assert_eq!(error.data, Some(asked(false)));
    let error = sync(passphrase("wrong")).unwrap_err();
    assert_eq!(error.data, Some(asked(true)));
    pushed(sync(passphrase("pass-137")).unwrap());

    // A clone in the app asks the same. The host is known by now.
    let known_hosts = ssh.join("known_hosts");
    let known = std::fs::read(&known_hosts).unwrap();
    std::fs::remove_file(&known_hosts).unwrap();
    let bo = Setup::new().start();
    let request = CloneRequest { url: url(machine.root.path()), ..Default::default() };
    let clone = |answer| bo.services.vault_clone(CloneRequest { answer, ..request.clone() }).unwrap();
    let answer = clone(RemoteAnswer::default());
    let CloneAnswer::SshHostUnknown { host_key, .. } = answer else { panic!("{answer:?}") };
    assert_eq!(host_key.fingerprint, sshd.fingerprint());
    std::fs::write(&known_hosts, known).unwrap();
    let answer = clone(RemoteAnswer::default());
    let CloneAnswer::SshPassphraseRequired { key: asked, wrong: false, .. } = answer else { panic!("{answer:?}") };
    assert_eq!(Path::new(&asked), key);
    let answer = clone(passphrase("pass-137"));
    assert!(matches!(&answer, CloneAnswer::Cloned { vault: v, .. } if v.id == vault.id), "{answer:?}");
}

fn commit_all(repo: &Repository) {
    let mut index = repo.index().unwrap();
    index.add_all(["*"], IndexAddOption::DEFAULT, None).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repo.head().ok().map(|h| h.peel_to_commit().unwrap());
    let sign = Signature::now("Ann", "ann@example.com").unwrap();
    repo.commit(Some("HEAD"), &sign, &sign, "Work", &tree, &parent.iter().collect::<Vec<_>>()).unwrap();
}

#[test]
fn a_submodule_nobody_fetched_is_fetched() {
    // The vault's repository, a project with it as a submodule, and a plain
    // clone of the project, whose empty folder is registered.
    let setup = Setup::new();
    let at = |name: &str| setup.root.path().join(name);
    let vault = setup.vault("notes");
    let sign = Signature::now("Ann", "ann@example.com").unwrap();
    cerbo_core::git::init(&vault.path, None, &sign).unwrap();
    cerbo_core::vault::vault_remove(&setup.ctx, vault.id.clone()).unwrap();
    setup.write("project/src/main.rs", "fn main() {}\n");
    let project = Repository::init(at("project")).unwrap();
    commit_all(&project);
    let mut submodule = project.submodule(vault.path.to_str().unwrap(), Path::new("notes"), true).unwrap();
    submodule.clone(None).unwrap();
    submodule.add_finalize().unwrap();
    commit_all(&project);
    Repository::clone(at("project").to_str().unwrap(), at("copy")).unwrap();
    let folder = at("copy/notes");
    std::fs::create_dir_all(&folder).unwrap();
    let registered =
        cerbo_core::vault::vault_add(&setup.ctx, "notes".into(), folder.to_string_lossy().into_owned()).unwrap();

    let machine = setup.start();
    let error = machine.services.call(rpc::Call::PageList { vault: registered.id.clone() }).unwrap_err();
    assert!(error.is(rpc::CODE_NOT_FETCHED), "{error:?}");
    let fetched = machine.services.vault_fetch(&registered.id, RemoteAnswer::default()).unwrap();
    assert_eq!(fetched.vault.as_deref(), Some(vault.id.as_str()));
    assert!(fetched.not_downloaded.is_empty() && cerbo_core::layout::is_vault(&folder));
    assert!(machine.services.git_status(&vault.id).unwrap().is_some());
}
