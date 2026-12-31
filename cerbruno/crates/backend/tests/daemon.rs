//! The link to a real `cerboid`, and to stand-ins of other versions.
#![allow(clippy::disallowed_methods)] // The tests write as another program would.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::{
    AdminAction, AdminInfo, AdminReply, AdminRequest, CODE_CLIENT_TIMEOUT, CODE_PROTOCOL_MISMATCH,
    CODE_UNAVAILABLE, Call, Event, PROTOCOL_VERSION, RpcError, ServerMessage, TemporaryChange,
};
use cerbruno_backend::{Backend, Lane, LinkStatus, Notice};
use cerbruno_testkit::{TestHome, TestVault, covers};
use common::{connected, link, notice, until};
use serde_json::to_string as json;

const LIMIT: Duration = Duration::from_secs(30);

fn status_of(vault: &TestVault) -> Call {
    let vault = vault.entry().id.clone();
    Call::GitStatus { vault }
}

fn temporary_page(vault: &TestVault) -> Call {
    Call::PageCreate {
        vault: vault.entry().id.clone(),
        title: "Report".into(),
        content: Some("137 days".into()),
        path: None,
        temporary: true,
    }
}

#[test]
fn a_link_that_was_not_started_starts_nothing() {
    let home = TestHome::new();
    home.install_daemon();
    let backend = home.backend();
    let error = backend.daemon().call(Call::Ping).unwrap_err();
    assert_eq!(error.code, CODE_UNAVAILABLE);
    assert!(!home.daemon_if_any().is_running());
}

#[test]
fn the_app_starts_a_daemon_that_outlives_it() {
    covers!("agent-02", "agent-06");
    let home = TestHome::new();
    home.install_daemon();
    let vault = home.vault("notes");
    let backend = home.backend();
    backend.daemon().start();
    assert_eq!(backend.daemon().status(), LinkStatus::Connecting);
    // Nobody waits for the daemon to open a vault.
    let session = backend.open(vault.entry()).unwrap();
    // A call made while the link is being made waits for it.
    assert!(backend.daemon().call(Call::Ping).is_ok());
    let LinkStatus::Connected { version, note } = backend.daemon().status() else {
        panic!("{:?}", backend.daemon().status());
    };
    assert!(!version.is_empty());
    assert_eq!(note, None);

    let pid = home.daemon_if_any().pid();
    assert!(pid.is_some());
    drop(session);
    backend.quit().unwrap();
    drop(backend);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(home.daemon_if_any().pid(), pid);
}

#[test]
fn temporary_objects_come_as_events_and_are_read_from_their_store() {
    let home = TestHome::new();
    home.daemon();
    let vault = home.vault("notes");
    let backend = home.backend();
    backend.daemon().start();
    link(&backend, "connected", connected);
    let session = backend.open(vault.entry()).unwrap();
    let made = backend.daemon().call(temporary_page(&vault)).unwrap();
    let told = notice(
        &backend,
        "the new object",
        |n| matches!(n, Notice::Daemon(e) if matches!(**e, Event::TemporaryChanged { .. })),
    );
    let Notice::Daemon(event) = told else {
        unreachable!()
    };
    let Event::TemporaryChanged {
        vault: of,
        object,
        change,
    } = *event
    else {
        unreachable!()
    };
    assert_eq!((&of, change), (&session.id, TemporaryChange::Created));
    assert!(made.to_string().contains(&object), "{made}");
    assert_eq!(session.read(&object).unwrap(), "137 days");
    let objects = session.objects().unwrap();
    assert_eq!(objects.temporary.len(), 1);
    assert!(!objects.vault.iter().any(|o| o.uuid == object));
}

#[test]
fn a_lost_daemon_is_started_again() {
    covers!("agent-02");
    let home = TestHome::new();
    let daemon = home.daemon();
    let backend = home.backend();
    backend.daemon().start();
    link(&backend, "connected", connected);
    // Leaves a connection in the pool that dies with the daemon.
    backend.daemon().call(Call::Ping).unwrap();
    let before = daemon.pid();
    daemon.stop();
    let lost = |s: &LinkStatus| matches!(s, LinkStatus::Unavailable(_));
    link(&backend, "lost", lost);
    link(&backend, "connected again", connected);
    assert_ne!(daemon.pid(), before);
    assert!(backend.daemon().call(Call::Ping).is_ok());
}

/// The person acts just when the daemon is gone.
#[test]
fn a_call_right_after_the_loss_waits_for_the_new_daemon() {
    let home = TestHome::new();
    let daemon = home.daemon();
    let backend = home.backend();
    backend.daemon().start();
    backend.daemon().call(Call::Ping).unwrap();
    daemon.stop();
    backend.daemon().call(Call::Ping).unwrap();
}

#[test]
fn without_a_daemon_calls_fail_with_the_reason_and_retry_helps() {
    covers!("agent-02");
    let home = TestHome::new();
    let backend = home.backend();
    backend.daemon().start();
    let status = link(&backend, "no daemon", |s| *s != LinkStatus::Connecting);
    let LinkStatus::Unavailable(why) = status else {
        panic!("{status:?}");
    };
    assert!(why.contains("cannot start"), "{why}");
    let start = Instant::now();
    let error = backend.daemon().call(Call::Ping).unwrap_err();
    assert_eq!(error.code, CODE_UNAVAILABLE);
    assert!(error.message.contains("cannot start"), "{error}");
    assert!(start.elapsed() < Duration::from_secs(5));

    // Long enough without one for a wait of seconds between attempts.
    std::thread::sleep(Duration::from_secs(4));
    home.install_daemon();
    backend.daemon().retry();
    link(&backend, "connected", connected);
}

#[test]
fn git_goes_through_the_daemon() {
    let home = TestHome::new();
    home.daemon();
    home.git_identity();
    let vault = home.vault("notes");
    let id = vault.page("Plans", "one");
    vault.git_init();
    let backend = home.backend();
    backend.daemon().start();
    let clean = || backend.daemon().call(status_of(&vault)).unwrap()["clean"] == true;
    let commit = || Call::GitCommit {
        vault: vault.entry().id.clone(),
        body: None,
        exit: false,
        expected: None,
        deadline_ms: None,
    };
    assert!(clean());
    let session = backend.open(vault.entry()).unwrap();
    session.save(&id, "137", "one").unwrap();
    until("the daemon sees the save", || !clean());
    backend.daemon().call_slow(commit(), LIMIT).unwrap();
    assert!(clean());
}

#[test]
fn remote_commits_are_told_once_the_window_can_show_them() {
    let home = TestHome::with_env(&[("CERBO_TEST_FETCH_INTERVAL_MS", "300")]);
    home.git_identity();
    let vault = home.vault("notes");
    vault.page("Plans", "one");
    vault.git_init();
    let remote = home.git_remote(&vault);
    let clone = home.path().join("laptop");
    let git = |folder: &std::path::Path, args: &[&str]| {
        let author = ["-c", "user.name=Test", "-c", "user.email=test@example.com"];
        let mut git = std::process::Command::new("git");
        let done = git.args(author).args(args).current_dir(folder).status();
        assert!(done.unwrap().success(), "git {args:?}");
    };
    git(
        home.path(),
        &["clone", "--quiet", remote.url(), clone.to_str().unwrap()],
    );
    std::fs::write(clone.join("NOTES.md"), "137").unwrap();
    git(&clone, &["add", "--all"]);
    git(&clone, &["commit", "--quiet", "--message=From the laptop"]);
    git(&clone, &["push", "--quiet"]);

    home.daemon();
    let backend = home.backend();
    backend.daemon().start();
    link(&backend, "connected", connected);
    let ahead =
        |n: &Notice| matches!(n, Notice::Daemon(e) if matches!(**e, Event::RemoteAhead { .. }));
    std::thread::sleep(Duration::from_secs(2));
    while let Some(early) = backend.next_notice() {
        assert!(!ahead(&early), "told to a window that does not show it");
    }
    backend.daemon().show_remote_changes();
    let told = notice(&backend, "the remote commit", ahead);
    let Notice::Daemon(event) = told else {
        unreachable!()
    };
    let Event::RemoteAhead {
        count, subjects, ..
    } = *event
    else {
        unreachable!()
    };
    assert_eq!((count, &*subjects[0]), (1, "From the laptop"));
}

/// A slow call on the `Free` lane does not hold up a short one.
#[test]
fn short_calls_run_beside_each_other() {
    let home = TestHome::new();
    home.daemon();
    let backend = home.backend();
    backend.daemon().start();
    let (answer, answers) = channel();
    for _ in 0..20 {
        let answer = answer.clone();
        backend.run(Lane::Daemon, move |b: &Backend| {
            answer.send(b.daemon().call(Call::Ping).is_ok()).unwrap();
        });
    }
    for _ in 0..20 {
        assert!(answers.recv_timeout(LIMIT).unwrap());
    }
}

/// How a daemon of another version behaves.
#[derive(Clone, Copy)]
enum StandIn {
    /// Refuses the connection and tells its protocol; exits when a newer
    /// program asks.
    Protocol(u32),
    /// Speaks our protocol but never answers a call besides `subscribe`.
    Silent,
}

/// Serve the socket of `home` from a thread, holding the lock of the daemon,
/// until told to exit.
fn stand_in(home: &TestHome, kind: StandIn) {
    let paths = DaemonPaths::for_user(&home.dirs().cache_dir);
    paths.prepare_dir().unwrap();
    let lock = std::fs::File::create(&paths.lock).unwrap();
    lock.lock().unwrap();
    let listener = UnixListener::bind(&paths.socket).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut out = stream.unwrap();
            let mut lines = BufReader::new(out.try_clone().unwrap()).lines();
            // The other side may be gone already.
            let mut send = move |line: String| drop(writeln!(out, "{line}"));
            let first = lines.next().unwrap().unwrap();
            match kind {
                StandIn::Protocol(protocol) => {
                    let admin = serde_json::from_str::<AdminRequest>(&first);
                    if let Ok(AdminRequest { admin }) = admin {
                        let info = AdminInfo {
                            protocol,
                            version: "0.0.7".into(),
                            pid: std::process::id(),
                            uptime_secs: 137,
                        };
                        send(json(&AdminReply { admin: info }).unwrap());
                        if matches!(admin, AdminAction::Shutdown { .. }) {
                            break;
                        }
                    } else {
                        let error = RpcError::new(CODE_PROTOCOL_MISMATCH, "another protocol");
                        send(json(&ServerMessage::Error { error }).unwrap());
                    }
                }
                StandIn::Silent => {
                    let welcome = ServerMessage::Welcome {
                        protocol: PROTOCOL_VERSION,
                        daemon_version: "stand-in".into(),
                        pid: std::process::id(),
                    };
                    send(json(&welcome).unwrap());
                    std::thread::spawn(move || {
                        for line in lines.map_while(Result::ok) {
                            if line.contains("subscribe") {
                                let answer = ServerMessage::ok(1, serde_json::Value::Null);
                                send(json(&answer).unwrap());
                            }
                        }
                    });
                }
            }
        }
        drop(listener);
        std::fs::remove_file(&paths.socket).unwrap();
        drop(lock);
    });
}

#[test]
fn an_older_daemon_is_replaced_and_that_is_told_once() {
    covers!("agent-07", "vault-18");
    let home = TestHome::new();
    home.install_daemon();
    stand_in(&home, StandIn::Protocol(1));
    let backend = home.backend();
    backend.daemon().start();
    let LinkStatus::Connected { note, .. } = link(&backend, "connected", connected) else {
        unreachable!()
    };
    let note = note.expect("a note");
    assert!(note.contains("after an update"), "{note}");
    assert!(home.daemon_if_any().pid().is_some());

    home.daemon_if_any().stop();
    link(&backend, "gone", |s| {
        matches!(s, LinkStatus::Unavailable(_))
    });
    let LinkStatus::Connected { note, .. } = link(&backend, "connected again", connected) else {
        unreachable!()
    };
    assert_eq!(note, None, "it was told already");
}

#[test]
fn a_newer_daemon_is_left_alone_and_vaults_still_open() {
    covers!("agent-07", "vault-19");
    let home = TestHome::new();
    home.install_daemon();
    let vault = home.vault("notes");
    let id = vault.page("Plans", "one");
    stand_in(&home, StandIn::Protocol(PROTOCOL_VERSION + 1));
    let backend = home.backend();
    backend.daemon().start();
    let status = link(&backend, "refused", |s| *s != LinkStatus::Connecting);
    let LinkStatus::Unavailable(why) = status else {
        panic!("{status:?}");
    };
    assert!(why.contains("update Cerbo"), "{why}");
    let session = backend.open(vault.entry()).unwrap();
    assert_eq!(session.read(&id).unwrap(), "one");
    assert!(DaemonPaths::for_user(&home.dirs().cache_dir).daemon_alive());
}

#[test]
fn a_slow_call_ends_at_its_limit() {
    let home = TestHome::new();
    stand_in(&home, StandIn::Silent);
    let backend = home.backend();
    backend.daemon().start();
    link(&backend, "connected", connected);
    let start = Instant::now();
    let limit = Duration::from_millis(500);
    let error = backend.daemon().call_slow(Call::Ping, limit).unwrap_err();
    assert_eq!(error.code, CODE_CLIENT_TIMEOUT);
    assert!(start.elapsed() < Duration::from_secs(2));
}
