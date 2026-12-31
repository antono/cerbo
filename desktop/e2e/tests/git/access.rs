//! What a remote asks for: a sign-in, a host, a passphrase; and who the
//! commits are from.

#[path = "../../../../core/tests/support/mock_git_http.rs"]
mod mock_git_http;

use crate::kit::*;
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};

fn commit_and_sync(app: &App) {
    app.click("git-status");
    app.click("commit-sync");
    app.gone("commit-dialog");
}

/// Wait for a shown text that contains `part`.
fn wait_part(app: &App, part: &str) {
    app.wait(&format!("“{part}”"), || {
        app.tree().iter().any(|n| n.visible() && n.text().contains(part)).then_some(())
    });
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
    app.get_text("Sign In");
    wait_part(&app, "The server needs a user name and a personal access token.");
    assert!(!app.tree().iter().any(|n| n.visible() && n.text().contains("authentication failed")));
    wait_part(&app, &format!("Remote: {}", server.url("notes.git")));
    wait_part(&app, "Stored in the system credential store once the sync works.");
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
    wait_part(&app, "The server refused that user name and token.");
    assert!(!app.tree().iter().any(|n| n.text().contains("remembered")), "a refused token is not stored");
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
    // Only now it is stored; a store that takes nothing is told.
    wait_part(&app, "not remembered");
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
    // It opens unselected: what is marked cannot be compared well.
    assert_ne!(app.get("ssh-host-fingerprint").0["focus"], true);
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
    wait_part(&app, "That passphrase was wrong.");
    app.wait("a new field", || (app.find("ssh-passphrase-input")?.text().is_empty()).then_some(()));
    app.click("ssh-passphrase-input");
    app.type_text("pass-137");
    app.click("ssh-passphrase-submit");
    app.gone("ssh-passphrase-dialog");
    wait_notice(&app, "Already up to date.");
    let trusted = fs::read_to_string(&known_hosts).unwrap();
    assert!(trusted.contains("127.0.0.1"));
    close_notice(&app);

    // The daemon keeps the passphrase: nothing is asked again.
    commit_and_sync(&app);
    wait_notice(&app, "Already up to date.");
    close_notice(&app);

    // Another key for the known host is refused, not asked about.
    let other = app.root().join("other_key");
    output("ssh-keygen", &["-q", "-t", "ed25519", "-N", "", "-f", &other.to_string_lossy()]);
    let public = fs::read_to_string(other.with_extension("pub")).unwrap();
    let key = public.split_whitespace().nth(1).unwrap();
    fs::write(&known_hosts, format!("[127.0.0.1]:{} ssh-ed25519 {key}\n", sshd.port)).unwrap();
    commit_and_sync(&app);
    wait_notice(&app, "Sync failed");
    wait_part(&app, "is not the one in ~/.ssh/known_hosts");
    assert!(app.find("ssh-host-dialog").is_none());
    let warning = || {
        let warned = |n: &Node| n.visible() && n.text().contains("is not the one in ~/.ssh/known_hosts");
        app.tree().into_iter().rev().find(warned).expect("the warning")
    };
    assert!(warning().text().ends_with("remove its old line from ~/.ssh/known_hosts."), "{}", warning().text());
    // More than the three lines other notices have.
    assert!(warning().bounds()[3] > 80.0, "the warning is cut: {:?}", warning().bounds());
    app.screenshot("git-ssh-host-changed.png");
    app.as_phone();
    app.expect_on_screen(&format!("notices-remote-{VAULT_ID}"));
    app.expect_on_screen("sync-again");
    assert!(warning().bounds()[3] > 80.0, "the warning is cut: {:?}", warning().bounds());
    app.screenshot("git-ssh-host-changed-phone.png");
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
    app.get_text("Git Identity");
    app.get_text("Save and Commit");
    app.screenshot("git-identity.png");
    app.click("git-identity-cancel");
    app.gone("git-identity-dialog");
    assert_eq!(head(&app.vault()), before);
    wait_focus(&app);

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
fn a_sync_asks_who_it_is_from() {
    let setup = nameless();
    with_remote(&setup);
    let app = start_clean(setup);
    commit_and_sync(&app);
    app.get("git-identity-dialog");
    app.get_text("Save and Sync");
    app.key("Escape");
    app.gone("git-identity-dialog");
    assert!(app.find(&format!("notices-remote-{VAULT_ID}")).is_none(), "nothing was synced");

    commit_and_sync(&app);
    app.get("git-identity-dialog");
    app.click("git-identity-name");
    app.type_text("Ann Example");
    app.click("git-identity-email");
    app.type_text("ann@example.com");
    app.key("Return");
    app.gone("git-identity-dialog");
    wait_notice(&app, "Already up to date.");
}

#[test]
fn a_stored_token_is_forgotten() {
    let setup = repository();
    git(&setup.vault_path(), &["remote", "add", "origin", "https://forge.example/u/notes.git"]);
    let store = setup.root().join("tokens.json");
    let token = |user: &str| json!({ "username": user, "token": "tok-137" });
    fs::write(
        &store,
        json!({ "https://forge.example": token("ann"), "https://other.example": token("bob") }).to_string(),
    )
    .unwrap();
    let setup = setup.env("CERBO_TEST_CREDENTIAL_FILE", store.to_str().unwrap());
    let app = start_clean(setup);
    app.click("primary-menu");
    app.click_text("Git Credentials…");
    app.get("git-credentials-forge.example");
    wait_part(&app, &format!("{VAULT_NAME} · Token stored"));
    app.screenshot("git-credentials-stored.png");
    app.click("git-credentials-forge.example-forget");
    wait_part(&app, "Forgot the credentials for https://forge.example.");
    wait_focus(&app);
    app.wait("the button", || (!app.find("git-credentials-forge.example-forget")?.enabled()).then_some(()));
    wait_part(&app, &format!("{VAULT_NAME} · No token stored"));
    assert!(!fs::read_to_string(&store).unwrap().contains("ann"));

    app.wheel("git-credentials-hosts", 20);
    app.click("git-credentials-other");
    app.type_text("other.example");
    app.key("Return");
    wait_part(&app, "Forgot the credentials for https://other.example.");
    assert!(!fs::read_to_string(&store).unwrap().contains("tok-137"));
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
    app.as_phone();
    for name in ["git-identity-cancel", "git-identity-submit", "git-identity-email"] {
        app.expect_on_screen(name);
    }
    app.as_desktop();
    app.key("Escape");
    app.gone("git-identity-dialog");

    command(&app, "git.credentials", "Git Credentials");
    app.get("git-credentials-dialog");
    app.get("git-credentials-forge.example");
    assert!(!app.get("git-credentials-forge.example-forget").enabled());
    app.screenshot("git-credentials.png");
    app.as_phone();
    app.expect_on_screen("git-credentials-forge.example");
    app.screenshot("git-credentials-phone.png");
    app.as_desktop();
    app.wheel("git-credentials-hosts", 20);
    app.click("git-credentials-other");
    app.type_text("other.example");
    app.click("git-credentials-other-forget");
    app.get("git-credentials-result");
    app.key("Escape");
    app.gone("git-credentials-dialog");
}
