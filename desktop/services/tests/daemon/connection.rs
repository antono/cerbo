//! Starting the daemon, losing it, and an area alone without one.

use crate::support::{Setup, private_home, services, wait_for};
use cerbo_core::rpc::client::Client;
use cerbo_core::rpc::{Call, ClientKind};
use cerbo_services::daemon::ConnectionState;
use cerbo_services::{AppEvent, Services};
use std::time::{Duration, Instant};

/// The only test that uses the process's own directories.
#[test]
fn the_app_starts_a_daemon_and_starts_it_again_when_it_ends() {
    let home = private_home();
    let (services, events) = services(Services::start);
    let state = |wanted| {
        wait_for(&events, "news of the connection", |event| match event {
            AppEvent::Daemon(s) if s.state == wanted => Some(s.clone()),
            _ => None,
        })
    };
    let status = state(ConnectionState::Connected);
    assert_eq!(status.daemon_version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(status, services.daemon_status());
    let socket = &services.daemon_paths().socket;
    assert_eq!(*socket, home.join("run/cerbo/cerboid.sock"));
    let first = services.daemon_paths().lock_pid().unwrap();

    services.call(Call::Stop).unwrap();
    assert!(state(ConnectionState::Unavailable).message.is_some());
    services.daemon_retry().unwrap();
    state(ConnectionState::Connected);
    assert_ne!(services.daemon_paths().lock_pid(), Some(first));
    assert_eq!(services.call_as::<String>(Call::Ping).unwrap(), "pong");

    // Without its app the daemon runs on: end it.
    services.shutdown();
    let mut client = Client::connect(socket, ClientKind::Cli, Some("test")).unwrap();
    client.call(Call::Stop).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while services.daemon_paths().daemon_alive() {
        assert!(Instant::now() < deadline, "the daemon did not stop");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn an_unknown_vault_is_refused_by_name() {
    let machine = Setup::new().start();
    for error in
        [machine.services.git_status("nowhere").unwrap_err(), machine.services.agent_permission("nowhere").unwrap_err()]
    {
        assert_eq!(error.message, "vault not found: nowhere");
        assert!(error.is(cerbo_core::rpc::CODE_UNKNOWN_VAULT));
    }
}
