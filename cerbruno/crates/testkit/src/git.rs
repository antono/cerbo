//! Vaults in git, and remotes of three kinds: a folder, a server that asks
//! for a password, and a server over SSH.

// The one server that `core` and `cerboid` test with, too. `cargo fmt` here
// must not touch their file.
#[rustfmt::skip]
#[path = "../../../../core/tests/support/mock_git_http.rs"]
mod mock_git_http;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::MutexGuard;

use cerbo_core::git::{self as core_git, git2};
use cerbo_core::vault::Vault;

use crate::ssh::SshServer;
use crate::{TestHome, TestVault, programs};
use mock_git_http::{MockGitHttp, State, basic};

/// The branch Cerbo makes.
const BRANCH: &str = "main";

/// Run git in `folder`, as nobody in particular and with no settings of the
/// person. Returns what it printed, without the last line break.
pub(crate) fn git(folder: &Path, args: &[&str]) -> String {
    output(folder, args).trim_end().to_owned()
}

fn output(folder: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args([
            "-c",
            "user.name=Somebody",
            "-c",
            "user.email=somebody@example.com",
        ])
        .arg("-C")
        .arg(folder)
        .args(args);
    programs::run(&mut command)
}

fn author() -> git2::Signature<'static> {
    git2::Signature::now("Somebody", "somebody@example.com").expect("a name and an address")
}

/// These work once the vault is in git: see [`TestVault::git_init`].
impl TestVault {
    /// Enable git as Cerbo does, with everything committed.
    pub fn git_init(&self) {
        core_git::init(self.path(), None, &author()).expect("a new repository");
    }

    /// Put the folder in git with everything committed and no branch checked
    /// out, though `notes` and `drafts` are both there. Cerbo cannot tell which
    /// one is meant, so it cannot commit.
    pub fn git_init_detached(&self) {
        self.git(&["init", "--quiet", "--initial-branch=notes"]);
        self.git(&["add", "--all"]);
        self.git(&["commit", "--quiet", "--message=My notes"]);
        self.git(&["branch", "drafts"]);
        self.git(&["checkout", "--quiet", "--detach"]);
    }

    /// Run the git program in the vault.
    pub fn git(&self, args: &[&str]) -> String {
        git(self.path(), args)
    }

    /// Commit every change of vault data; returns the commit.
    pub fn commit(&self, message: &str) -> String {
        core_git::open(self.path())
            .and_then(|repo| repo.commit_vault_data(message, &author()))
            .expect("a commit")
            .expect("something to commit")
            .to_string()
    }

    /// Push to an `origin` that is a folder, as [`GitRemote::laptop`] has it.
    pub fn push(&self) {
        core_git::open(self.path())
            .and_then(|repo| repo.push(None))
            .expect("a push");
    }

    /// The last commit.
    pub fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }
}

enum Server {
    /// A folder on this computer.
    None,
    Http(MockGitHttp),
    Ssh(SshServer),
}

/// A bare repository and the way to it.
pub struct GitRemote {
    folder: PathBuf,
    url: String,
    /// The vault this is `origin` of.
    vault: Option<PathBuf>,
    clones: PathBuf,
    server: Server,
}

/// See [`GitRemote::busy`].
#[must_use = "the server answers again when this is dropped"]
pub struct Busy<'a> {
    _state: MutexGuard<'a, State>,
}

impl TestHome {
    /// A remote with everything of `vault` pushed to it, as its `origin`.
    /// Puts the vault in git if it is not yet.
    pub fn git_remote(&self, vault: &TestVault) -> GitRemote {
        if !vault.path().join(".git").exists() {
            vault.git_init();
        }
        let mut remote = self.empty_remote(&vault.entry().name);
        vault.git(&["remote", "add", "origin", &remote.url]);
        vault.push();
        remote.vault = Some(vault.path().to_owned());
        remote
    }

    /// A remote nobody pushed to yet, for a vault that gets one in the test.
    pub fn empty_remote(&self, name: &str) -> GitRemote {
        let folder = self.path().join("srv").join(format!("{name}.git"));
        std::fs::create_dir_all(&folder).expect("a folder");
        let branch = format!("--initial-branch={BRANCH}");
        git(&folder, &["init", "--quiet", "--bare", &branch]);
        GitRemote {
            url: folder.display().to_string(),
            folder,
            vault: None,
            clones: self.path().join("laptop"),
            server: Server::None,
        }
    }
}

impl GitRemote {
    /// Behind an HTTP server that lets anybody in.
    pub fn over_http(self) -> GitRemote {
        let server = MockGitHttp::start(self.folder.parent().expect("it is in a folder"));
        let url = server.url(&self.name());
        self.served(url, Server::Http(server))
    }

    /// Behind an HTTP server that wants this name and password.
    pub fn with_password(self, user: &str, password: &str) -> GitRemote {
        let remote = self.over_http();
        let http = remote.http();
        http.with(|s| s.require_auth = Some(basic(user, password)));
        remote
    }

    /// Behind an SSH server Cerbo has not seen yet, which accepts a key
    /// without a passphrase. See [`GitRemote::ssh`].
    pub fn over_ssh(self) -> GitRemote {
        let work = self.folder.parent().expect("it is in a folder");
        let server = SshServer::start(&work.join("sshd"));
        let url = server.url(&self.folder);
        self.served(url, Server::Ssh(server))
    }

    fn served(mut self, url: String, server: Server) -> GitRemote {
        if let Some(vault) = &self.vault {
            git(vault, &["remote", "set-url", "origin", &url]);
        }
        (self.url, self.server) = (url, server);
        self
    }

    fn name(&self) -> String {
        let name = self.folder.file_name().expect("it has a name");
        name.to_string_lossy().into_owned()
    }

    /// The address Cerbo uses.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Also let this name and password read, but not push.
    pub fn read_only(&self, user: &str, password: &str) {
        self.http()
            .with(|s| s.read_only = Some(basic(user, password)));
    }

    /// The requests to the HTTP server so far: `401 GET /notes.git/info/refs..`.
    pub fn requests(&self) -> Vec<String> {
        self.http().with(|s| s.log.clone())
    }

    /// The HTTP server answers nobody until this is dropped, so a sync runs for
    /// as long as a test needs. [`GitRemote::requests`] would wait for ever.
    pub fn busy(&self) -> Busy<'_> {
        Busy {
            _state: self.http().state.lock().expect("no request panicked"),
        }
    }

    fn http(&self) -> &MockGitHttp {
        let Server::Http(server) = &self.server else {
            panic!("not a remote over HTTP");
        };
        server
    }

    pub fn ssh(&self) -> &SshServer {
        let Server::Ssh(server) = &self.server else {
            panic!("not a remote over SSH");
        };
        server
    }

    /// The last commit on the remote.
    pub fn head(&self) -> String {
        git(&self.folder, &["rev-parse", BRANCH])
    }

    /// The text of a page on the remote.
    pub fn read(&self, uuid: &str) -> String {
        let page = format!("{BRANCH}:vault/{uuid}/page.md");
        output(&self.folder, &["show", &page])
    }

    /// Another computer: a clone of the remote, to change, commit and
    /// [`TestVault::push`] in. It is past the server and not in Cerbo's list.
    pub fn laptop(&self) -> TestVault {
        std::fs::create_dir_all(&self.clones).expect("a folder");
        let name = self.name().replace(".git", ".cerbo");
        let from = self.folder.display().to_string();
        git(&self.clones, &["clone", "--quiet", &from, &name]);
        let path = self.clones.join(&name);
        let id = cerbo_core::vault_identity::read(&path).expect("a vault");
        let vault = Vault {
            id: id.expect("an id"),
            name,
            path,
            is_auto: false,
        };
        TestVault::new(vault, self.clones.join("cache"))
    }
}
