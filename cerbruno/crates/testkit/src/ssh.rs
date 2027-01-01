//! A throwaway SSH server, run as the current user on 127.0.0.1.

use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::programs::{self, Helper};

const STARTS_WITHIN: Duration = Duration::from_secs(10);

pub struct SshServer {
    folder: PathBuf,
    port: u16,
    _process: Helper,
}

impl SshServer {
    pub(crate) fn start(folder: &Path) -> SshServer {
        std::fs::create_dir(folder).expect("a new folder");
        new_key(&folder.join("host_key"), "");
        // Every command finds git, whatever the login shell of the user does.
        let force = folder.join("force");
        let git = programs::on_path("git");
        let git = git.parent().expect("a program in a folder").display();
        let script = format!(
            "#!/bin/sh\nexport PATH=\"{git}:/usr/bin:/bin\"\nexec sh -c \"$SSH_ORIGINAL_COMMAND\"\n"
        );
        std::fs::write(&force, script).expect("a new file");
        std::fs::set_permissions(&force, PermissionsExt::from_mode(0o755)).expect("our file");

        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|free| free.local_addr())
            .expect("a free port")
            .port();
        let d = folder.display();
        let config = format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {d}/host_key\n\
             AuthorizedKeysFile {d}/authorized_keys\nPidFile none\nStrictModes no\nUsePAM no\n\
             PasswordAuthentication no\nKbdInteractiveAuthentication no\nMaxAuthTries 50\n\
             ForceCommand {d}/force\n"
        );
        std::fs::write(folder.join("sshd_config"), config).expect("a new file");
        let log = std::fs::File::create(folder.join("log")).expect("a log file");
        let mut command = Command::new(programs::on_path("sshd"));
        command
            .args(["-D", "-e", "-f"])
            .arg(folder.join("sshd_config"));
        let process = Helper(programs::start(command.stdout(Stdio::null()).stderr(log)));

        let begin = Instant::now();
        while TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(
                begin.elapsed() < STARTS_WITHIN,
                "sshd did not start. It said:\n{}",
                std::fs::read_to_string(folder.join("log")).unwrap_or_default()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let server = SshServer {
            folder: folder.to_owned(),
            port,
            _process: process,
        };
        server.use_new_key("");
        server
    }

    pub(crate) fn url(&self, repository: &Path) -> String {
        let user = programs::run(Command::new("id").arg("-un"));
        let (user, port) = (user.trim_end(), self.port);
        format!("ssh://{user}@127.0.0.1:{port}{}", repository.display())
    }

    /// Give Cerbo a new key the server accepts, instead of the one it has.
    /// An empty passphrase means none.
    pub fn use_new_key(&self, passphrase: &str) {
        let key = keys().join("id_ed25519");
        let public = key.with_extension("pub");
        for old in [&key, &public] {
            if old.exists() {
                std::fs::remove_file(old).expect("our file");
            }
        }
        new_key(&key, passphrase);
        std::fs::copy(public, self.folder.join("authorized_keys")).expect("a copied key");
    }

    /// The fingerprint a person compares: `SHA256:..`.
    pub fn fingerprint(&self) -> String {
        let key = self.folder.join("host_key.pub");
        let line = programs::run(Command::new("ssh-keygen").args(["-l", "-f"]).arg(key));
        let print = line.split_whitespace().nth(1);
        print.expect("a fingerprint").to_owned()
    }

    /// Cerbo knows this server already.
    pub fn trust(&self) {
        let key = std::fs::read_to_string(self.folder.join("host_key.pub")).expect("a key");
        let line = format!("[127.0.0.1]:{} {key}", self.port);
        std::fs::write(keys().join("known_hosts"), line).expect("a written file");
    }

    /// The servers Cerbo knows, as the text of its `known_hosts`.
    pub fn known_hosts(&self) -> String {
        std::fs::read_to_string(keys().join("known_hosts")).unwrap_or_default()
    }
}

/// What `~/.ssh` is for a person.
fn keys() -> PathBuf {
    std::env::var_os("CERBO_SSH_DIR")
        .expect("a TestHome sets it")
        .into()
}

fn new_key(path: &Path, passphrase: &str) {
    let kind = ["-q", "-t", "ed25519", "-C", "test", "-N", passphrase, "-f"];
    programs::run(Command::new("ssh-keygen").args(kind).arg(path));
}
