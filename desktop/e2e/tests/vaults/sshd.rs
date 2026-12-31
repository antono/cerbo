//! An SSH server on this computer, for whoever has one key.

use std::fs;
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub struct Sshd {
    child: Child,
    port: u16,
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

/// Make a key at `path`, locked with this passphrase.
pub fn new_key(path: &Path, passphrase: &str) -> PathBuf {
    output("ssh-keygen", &["-q", "-t", "ed25519", "-N", passphrase, "-f", path.to_str().unwrap()]);
    path.into()
}

impl Sshd {
    pub fn start(key: &Path) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().display();
        new_key(&dir.path().join("host_key"), "");
        fs::copy(key.with_extension("pub"), dir.path().join("authorized_keys")).unwrap();
        let git = output("sh", &["-c", "dirname \"$(command -v git)\""]);
        let force = dir.path().join("force");
        let run = format!("#!/bin/sh\nPATH=\"{git}:/usr/bin:/bin\" exec sh -c \"$SSH_ORIGINAL_COMMAND\"\n");
        fs::write(&force, run).unwrap();
        fs::set_permissions(&force, fs::Permissions::from_mode(0o755)).unwrap();
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let config = format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {d}/host_key\nAuthorizedKeysFile {d}/authorized_keys\n\
             PidFile {d}/pid\nStrictModes no\nUsePAM no\nPasswordAuthentication no\n\
             KbdInteractiveAuthentication no\nForceCommand {d}/force\n"
        );
        fs::write(dir.path().join("config"), config).unwrap();
        let child = Command::new(output("sh", &["-c", "command -v sshd"]))
            .args(["-D", "-e", "-f", &format!("{d}/config")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let sshd = Self { child, port, dir };
        let deadline = Instant::now() + Duration::from_secs(20);
        while TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(Instant::now() < deadline, "sshd does not answer");
            std::thread::sleep(Duration::from_millis(20));
        }
        sshd
    }

    /// The address of a repository on this computer.
    pub fn url(&self, repository: &Path) -> String {
        format!("ssh://{}@127.0.0.1:{}{}", output("id", &["-un"]), self.port, repository.display())
    }

    pub fn fingerprint(&self) -> String {
        let line = output("ssh-keygen", &["-lf", self.dir.path().join("host_key.pub").to_str().unwrap()]);
        line.split_whitespace().nth(1).unwrap().into()
    }
}
