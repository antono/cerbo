//! Remotes of three kinds, reached through the daemon as the app does.

use std::time::Duration;

use cerbo_core::rpc::{self, Call, GitAuth, RpcError, SshAnswer};
use cerbruno_testkit::{Daemon, GitRemote, TestHome, TestVault};
use serde_json::Value;

fn sync(
    daemon: &Daemon,
    vault: &TestVault,
    auth: Option<GitAuth>,
    ssh: Option<SshAnswer>,
) -> Result<Value, RpcError> {
    daemon.call(Call::GitSync {
        vault: vault.entry().id.clone(),
        merge_only: false,
        start: None,
        auth,
        ssh,
    })
}

/// "notes" with a page that is changed here and not yet on the remote.
fn ahead(home: &TestHome, serve: impl FnOnce(GitRemote) -> GitRemote) -> (TestVault, GitRemote) {
    home.git_identity();
    let vault = home.vault("notes");
    let page = vault.page("Berlin", "day one\n");
    let remote = serve(home.git_remote(&vault));
    assert_eq!(remote.head(), vault.head());
    vault.write(&page, "day one\nday two\n");
    vault.commit("Edit Berlin");
    assert_ne!(remote.head(), vault.head());
    (vault, remote)
}

#[test]
fn two_computers_share_a_folder() {
    let home = TestHome::new();
    let (vault, remote) = ahead(&home, |remote| remote);
    let laptop = remote.laptop();
    let theirs = laptop.page("From the laptop", "137\n");
    let commit = laptop.commit("Add a page");
    laptop.push();
    assert_eq!(remote.head(), commit);

    let report = sync(&home.daemon(), &vault, None, None).expect("a sync");
    assert_eq!(report["status"], "merged", "{report}");
    assert_eq!(vault.read(&theirs), "137\n");
    assert_eq!(remote.read(&theirs), "137\n");
    assert_eq!(remote.head(), vault.head());
}

#[test]
fn a_remote_can_want_a_password() {
    let home = TestHome::new();
    let (vault, remote) = ahead(&home, |remote| remote.with_password("ann", "tok-137"));
    remote.read_only("ann", "tok-read");
    assert!(remote.url().starts_with("http://127.0.0.1:"));
    let daemon = home.daemon();
    let auth = |token: &str| {
        Some(GitAuth {
            username: "ann".into(),
            token: token.into(),
        })
    };
    let before = remote.head();
    for wrong in [None, auth("wrong"), auth("tok-read")] {
        let error = sync(&daemon, &vault, wrong, None).expect_err("not allowed");
        assert_eq!(error.code, rpc::CODE_AUTH_REQUIRED, "{error:?}");
        assert_eq!(remote.head(), before);
    }
    sync(&daemon, &vault, auth("tok-137"), None).expect("a sync");
    assert_eq!(remote.head(), vault.head());
    assert!(!remote.requests().is_empty());
}

#[test]
fn a_busy_server_keeps_a_sync_waiting() {
    let home = TestHome::new();
    let (vault, remote) = ahead(&home, GitRemote::over_http);
    let daemon = home.daemon();
    let busy = remote.busy();
    std::thread::scope(|scope| {
        let running = scope.spawn(|| sync(&daemon, &vault, None, None));
        std::thread::sleep(Duration::from_millis(300));
        let waits = !running.is_finished();
        drop(busy);
        running.join().unwrap().expect("nobody is asked for a name");
        assert!(waits);
    });
    assert_eq!(remote.head(), vault.head());
}

#[test]
fn a_remote_over_ssh_is_trusted_first() {
    let home = TestHome::new();
    let (vault, remote) = ahead(&home, GitRemote::over_ssh);
    let daemon = home.daemon();
    let error = sync(&daemon, &vault, None, None).expect_err("an unknown server");
    assert_eq!(error.code, rpc::CODE_SSH_HOST_UNKNOWN, "{error:?}");
    let print = remote.ssh().fingerprint();
    assert!(error.message.contains(&print), "{}", error.message);
    assert_eq!(remote.ssh().known_hosts(), "");

    let trust = SshAnswer {
        trust_host: Some(print),
        passphrase: None,
    };
    sync(&daemon, &vault, None, Some(trust)).expect("a sync");
    assert_eq!(remote.head(), vault.head());
    assert_ne!(remote.ssh().known_hosts(), "");
}

#[test]
fn a_key_can_want_a_passphrase() {
    let home = TestHome::new();
    let (vault, remote) = ahead(&home, GitRemote::over_ssh);
    remote.ssh().trust();
    remote.ssh().use_new_key("opens sesame 137");
    let daemon = home.daemon();
    let error = sync(&daemon, &vault, None, None).expect_err("a locked key");
    assert_eq!(error.code, rpc::CODE_SSH_PASSPHRASE_REQUIRED, "{error:?}");
    let answer = SshAnswer {
        passphrase: Some("opens sesame 137".into()),
        trust_host: None,
    };
    sync(&daemon, &vault, None, Some(answer)).expect("a sync");
    assert_eq!(remote.head(), vault.head());
}

#[test]
fn a_remote_nobody_pushed_to() {
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    vault.git_init();
    let remote = home.empty_remote("notes");
    vault.git(&["remote", "add", "origin", remote.url()]);
    sync(&home.daemon(), &vault, None, None).expect("a sync");
    assert_eq!(remote.head(), vault.head());
}
