//! What a remote asks for: a sign-in, a host, a passphrase; and who the
//! commits are from.

#[path = "../../../../core/tests/support/mock_git_http.rs"]
mod mock_git_http;

use crate::kit::*;
use cerbo_gtk_e2e::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};

fn commit_and_sync(app: &App) {
    app.click("git-status");
    app.click("commit-sync");
    app.gone("commit-dialog");
}

#[test]
fn a_remote_that_wants_a_token_asks_until_it_is_right() {
    let setup = repository();
    let laptop = with_remote(&setup);
    let server = mock_git_http::MockGitHttp::start(laptop.bare.parent().unwrap());
    server.with(|s| s.require_auth = Some(mock_git_http::basic("ann", "tok-137")));
    git(&setup.vault_path(), &["remote", "set-url", "origin", &server.url("notes.git")]);
    let app = start_clean(setup);

    commit_and_sync(&app);
    app.get("git-sign-in-dialog");
    app.screenshot("git-sign-in.png");
    app.key("Escape");
    app.gone("git-sign-in-dialog");
    // The error of the server ends it.
    wait_notice(&app, "Sync failed");
    app.click("sync-again");

    app.get("git-sign-in-dialog");
    assert!(!app.get("git-sign-in-submit").enabled());
    app.click("git-sign-in-username");
    app.type_text("ann");
    app.click("git-sign-in-token");
    app.type_text("wrong-137");
    app.click("git-sign-in-submit");
    app.wait("the refusal", || {
        app.tree().iter().any(|n| n.text().contains("The server refused that user name and token.")).then_some(())
    });
    app.wait("the user name", || (app.find("git-sign-in-username")?.text() == "ann").then_some(()));
    assert_eq!(app.get("git-sign-in-token").text(), "", "a token is never kept");
    app.as_phone();
    for name in ["git-sign-in-cancel", "git-sign-in-submit", "git-sign-in-token"] {
        app.expect_on_screen(name);
    }
    app.screenshot("git-sign-in-phone.png");
    app.as_desktop();
    app.click("git-sign-in-token");
    app.type_text("tok-137");
    app.key("Return");
    app.gone("git-sign-in-dialog");
    wait_notice(&app, "Already up to date.");
    // Without a credential store the person is told that it is not kept.
    app.screenshot("git-signed-in.png");
    assert!(!app.log().contains("tok-137"));
}

struct Sshd {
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

impl Sshd {
    /// A server on this computer for whoever has the key.
    fn start(key: &Path) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().display();
        output("ssh-keygen", &["-q", "-t", "ed25519", "-N", "", "-f", &format!("{d}/host_key")]);
        fs::copy(key.with_extension("pub"), dir.path().join("authorized_keys")).unwrap();
        let git = output("sh", &["-c", "dirname \"$(command -v git)\""]);
        let force = dir.path().join("force");
        fs::write(&force, format!("#!/bin/sh\nPATH=\"{git}:/usr/bin:/bin\" exec sh -c \"$SSH_ORIGINAL_COMMAND\"\n"))
            .unwrap();
        fs::set_permissions(&force, fs::Permissions::from_mode(0o755)).unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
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
        eventually("sshd", || std::net::TcpStream::connect(("127.0.0.1", port)).ok());
        sshd
    }

    fn fingerprint(&self) -> String {
        let line = output("ssh-keygen", &["-lf", &self.dir.path().join("host_key.pub").to_string_lossy()]);
        line.split_whitespace().nth(1).unwrap().into()
    }
}

#[test]
fn a_new_ssh_host_and_a_locked_key_are_asked_about() {
    let setup = repository();
    let laptop = with_remote(&setup);
    let key = setup.root().join("ssh/id_ed25519");
    output("ssh-keygen", &["-q", "-t", "ed25519", "-N", "pass-137", "-f", &key.to_string_lossy()]);
    let sshd = Sshd::start(&key);
    let url = format!("ssh://{}@127.0.0.1:{}{}", output("id", &["-un"]), sshd.port, laptop.bare.display());
    git(&setup.vault_path(), &["remote", "set-url", "origin", &url]);
    let app = start_clean(setup);
    let known_hosts = app.root().join("ssh/known_hosts");

    commit_and_sync(&app);
    app.get("ssh-host-dialog");
    app.get_text(&format!("New SSH Host 127.0.0.1:{}", sshd.port));
    assert_eq!(app.get("ssh-host-fingerprint").text(), sshd.fingerprint());
    app.screenshot("git-ssh-host.png");
    app.click_text("Cancel");
    app.gone("ssh-host-dialog");
    wait_notice(&app, "Sync failed");
    assert!(!fs::read_to_string(&known_hosts).unwrap_or_default().contains("127.0.0.1"));

    app.as_phone();
    app.click("sync-again");
    app.get("ssh-host-dialog");
    app.expect_on_screen("ssh-host-fingerprint");
    app.screenshot("git-ssh-host-phone.png");
    app.click_text("Trust and Sync");
    app.get("ssh-passphrase-dialog");
    for name in ["ssh-passphrase-cancel", "ssh-passphrase-submit", "ssh-passphrase-input"] {
        app.expect_on_screen(name);
    }
    app.screenshot("git-ssh-passphrase-phone.png");
    app.as_desktop();
    app.click("ssh-passphrase-input");
    app.type_text("wrong");
    app.key("Return");
    app.wait("the refusal", || {
        app.tree().iter().any(|n| n.text().contains("That passphrase was wrong.")).then_some(())
    });
    app.wait("a new field", || (app.find("ssh-passphrase-input")?.text().is_empty()).then_some(()));
    app.click("ssh-passphrase-input");
    app.type_text("pass-137");
    app.click("ssh-passphrase-submit");
    app.gone("ssh-passphrase-dialog");
    wait_notice(&app, "Already up to date.");
    assert!(fs::read_to_string(&known_hosts).unwrap().contains("127.0.0.1"));
}

#[test]
fn the_first_commit_asks_who_it_is_from() {
    let app = start_clean(nameless());
    let before = head(&app.vault());
    edit_page(&app, "who 137");
    wait_indicator(&app, "1 change to commit");
    app.click("git-status");
    app.get("commit-subject");
    app.click("commit-confirm");
    app.get("git-identity-dialog");
    app.screenshot("git-identity.png");
    app.click("git-identity-cancel");
    app.gone("git-identity-dialog");
    assert_eq!(head(&app.vault()), before);

    app.as_phone();
    app.click("commit-confirm");
    for name in ["git-identity-cancel", "git-identity-submit", "git-identity-name", "git-identity-email"] {
        app.expect_on_screen(name);
    }
    app.as_desktop();
    assert!(!app.get("git-identity-submit").enabled());
    app.click("git-identity-name");
    app.type_text("Ann Example");
    app.click("git-identity-email");
    app.type_text("ann");
    assert!(!app.get("git-identity-submit").enabled());
    app.type_text("@example.com");
    app.click("git-identity-submit");
    app.gone("git-identity-dialog");
    app.gone("commit-dialog");
    wait_indicator(&app, "no changes to commit");
    let author = git_says(&app.vault(), &["log", "-1", "--format=%an <%ae>"]);
    assert_eq!(author, "Ann Example <ann@example.com>");
}

#[test]
fn the_name_and_the_credentials_have_commands() {
    let setup = repository();
    let vault = setup.vault_path();
    git(&vault, &["remote", "add", "origin", "https://forge.example/u/notes.git"]);
    let app = start_clean(setup);
    command(&app, "git.identity", "Git Name and Email");
    app.wait("the name", || (app.find("git-identity-name")?.text() == "E2E User").then_some(()));
    assert_eq!(app.get("git-identity-email").text(), "e2e@example.com");
    app.key("Escape");
    app.gone("git-identity-dialog");

    command(&app, "git.credentials", "Git Credentials");
    app.get("git-credentials-dialog");
    std::thread::sleep(std::time::Duration::from_secs(3));for n in app.tree().iter().filter(|n|n.visible()&&!n.text().is_empty()) {eprintln!("N {} {}",n.name(),n.text())}
    app.get("git-credentials-forge.example");
    assert!(!app.get("git-credentials-forge.example-forget").enabled());
    app.screenshot("git-credentials.png");
    app.as_phone();
    app.expect_on_screen("git-credentials-forge.example");
    app.screenshot("git-credentials-phone.png");
    app.as_desktop();
    app.click("git-credentials-other");
    app.type_text("other.example");
    app.click("git-credentials-other-forget");
    app.get("git-credentials-result");
    app.key("Escape");
    app.gone("git-credentials-dialog");
}
