//! `cerboid` and the agents it runs.

use std::path::Path;
use std::time::{Duration, Instant};

use cerbo_core::agilo::{self, AgiloSettings};
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::launch::connect_or_replace;
use cerbo_core::rpc::{AgentKind, Call, ClientKind, SessionEvent, SessionEventBody};
use cerbruno_testkit::{Daemon, ModelServer, TestHome, TestVault};
use serde_json::{Value, json};

fn process_exists(pid: u32) -> bool {
    Path::new("/proc").join(pid.to_string()).exists()
}

/// Say `text` to a new session of `agent` and wait for the end of its turn.
fn talk(daemon: &Daemon, vault: &TestVault, agent: AgentKind, text: &str) -> Vec<SessionEventBody> {
    let call = |call| daemon.call(call).expect("an answer");
    let session = call(Call::SessionCreate {
        vault: vault.entry().id.clone(),
        agent,
        resume_from: None,
        ephemeral: false,
        text_only: false,
    });
    let session = session["id"].as_str().expect("an id").to_owned();
    let feed = |done: fn(&SessionEventBody) -> bool| {
        let begin = Instant::now();
        loop {
            let feed = call(Call::SessionEvents {
                session: session.clone(),
                after_seq: None,
                limit: 137,
            });
            let feed: Vec<SessionEvent> = serde_json::from_value(feed).expect("a feed");
            let feed: Vec<_> = feed.into_iter().map(|e| e.body).collect();
            if feed.iter().any(done) {
                return feed;
            }
            assert!(begin.elapsed() < Duration::from_secs(30), "{feed:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    feed(|e| matches!(e, SessionEventBody::State { state, .. } if json!(state) == "idle"));
    call(Call::SessionSend {
        session: session.clone(),
        text: text.into(),
        context: vec![],
        open: None,
        attachments: vec![],
    });
    feed(|e| matches!(e, SessionEventBody::TurnEnded { .. }))
}

fn said(feed: &[SessionEventBody]) -> String {
    let texts = feed.iter().filter_map(|e| match e {
        SessionEventBody::AgentText { text } => Some(text.as_str()),
        _ => None,
    });
    texts.collect()
}

#[test]
fn a_daemon_runs_as_long_as_the_home() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plans", "137\n");
    let daemon = home.daemon();
    let pid = daemon.pid().expect("it runs");
    assert_ne!(pid, std::process::id());
    let pages = daemon.call(Call::PageList {
        vault: vault.entry().id.clone(),
    });
    assert!(pages.expect("an answer").to_string().contains(&page));
    assert_eq!(home.daemon().pid(), Some(pid), "not a second one");
    drop(home);
    assert!(!process_exists(pid));
}

#[test]
fn a_daemon_can_be_stopped_and_started_again() {
    let home = TestHome::new();
    let daemon = home.daemon();
    let first = daemon.pid().expect("it runs");
    daemon.stop();
    assert!(!daemon.is_running() && !process_exists(first));
    assert!(daemon.connect().is_err());
    assert_ne!(home.daemon().pid(), Some(first));
}

#[test]
fn a_daemon_the_app_starts_is_stopped_too() {
    let home = TestHome::new();
    let paths = DaemonPaths::for_user(&home.dirs().cache_dir);
    let start = || connect_or_replace(&paths, ClientKind::App, Some("test"), None);
    assert!(start().is_err(), "none is installed yet");
    home.install_daemon();
    let client = start().expect("the app finds it");
    let pid = home.daemon_if_any().pid().expect("it runs");
    drop((client, home));
    assert!(!process_exists(pid));
}

#[test]
#[should_panic(expected = "needs `cerboid`, and /nowhere/cerboid cannot be used")]
fn a_missing_daemon_stops_the_test() {
    // SAFETY: the test has no other thread yet.
    unsafe { std::env::set_var("CERBOID_BIN", "/nowhere/cerboid") };
    TestHome::new().daemon();
}

#[test]
#[should_panic(expected = "needs `cerbo-fake-agent`, and /nowhere/agent cannot be used")]
fn a_missing_agent_stops_the_test() {
    let home = TestHome::with_env(&[("CERBO_E2E_FAKE_AGENT", "/nowhere/agent")]);
    home.agent(json!({}));
}

#[test]
fn an_agent_does_what_the_script_says() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    home.agent(json!({ "turns": [[{ "do": "text", "text": "137 apples" }]] }));
    let daemon = home.daemon();
    let feed = talk(&daemon, &vault, AgentKind::Opencode, "How many?");
    assert_eq!(said(&feed), "137 apples");
}

#[test]
fn only_the_agents_a_test_wants_are_there() {
    let home = TestHome::new();
    let daemon = home.daemon();
    let ready = |daemon: &Daemon| -> Vec<Value> {
        let list = daemon.call(Call::AgentList {}).expect("a list");
        let list = list.as_array().expect("a list").iter();
        let ready = list.filter(|a| a["available"] == true && a["logged_in"] == true);
        ready.map(|a| a["agent"].clone()).collect()
    };
    assert!(ready(&daemon).is_empty());
    for kind in [
        AgentKind::Opencode,
        AgentKind::Claude,
        AgentKind::Codex,
        AgentKind::Antigravity,
    ] {
        home.agent_as(kind, json!({}));
        assert_eq!(ready(&daemon), [json!(kind)]);
        home.sign_out(kind);
        assert!(ready(&daemon).is_empty());
    }
}

#[test]
fn agilo_talks_to_the_model_of_the_test() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    home.agilo();
    let model = ModelServer::start("sk-test-137");
    let limit = Duration::from_secs(5);
    assert!(agilo::check_key(&model.url(), "sk-wrong", limit).is_err());
    assert_eq!(agilo::check_key(&model.url(), "sk-test-137", limit), Ok(()));
    assert_eq!(model.lists(), 2);
    let settings = AgiloSettings {
        base_url: model.url(),
        model: "m137".into(),
        api_key: Some("sk-test-137".into()),
    };
    let text = toml::to_string(&settings).expect("settings");
    std::fs::write(agilo::path(&home.dirs().config_dir), text).expect("written settings");

    let feed = talk(&home.daemon(), &vault, AgentKind::Agilo, "How many pages?");
    assert_eq!(said(&feed), "Agilo found 137 pages.", "{feed:?}");
    assert!(model.chats().iter().all(|chat| chat["model"] == "m137"));
}

#[test]
fn an_agent_in_the_sandbox() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let secret = home.path().join("home/secret");
    std::fs::write(&secret, "137").expect("a new file");
    home.agent(json!({ "turns": [[
        { "do": "write_file", "path": secret, "contents": "changed" },
    ]] }));
    home.sandbox();
    let feed = talk(&home.daemon(), &vault, AgentKind::Opencode, "Write");
    assert!(said(&feed).contains("write_file"), "{feed:?}");
    assert_eq!(std::fs::read_to_string(&secret).expect("a file"), "137");
}
