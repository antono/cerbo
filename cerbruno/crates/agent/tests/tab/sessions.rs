use std::time::Duration;

use cerbo_core::rpc::{AgentKind, Call, SessionInfo, SessionState};
use cerbruno_testkit::{Daemon, covers};
use serde_json::json;

use crate::home::{app, home, open, turns};

/// Another client starts a session and says `text` in it.
fn elsewhere(daemon: &Daemon, vault: &str, text: &str) -> String {
    // The app may have started it a moment ago.
    while daemon.connect().is_err() {
        std::thread::sleep(Duration::from_millis(20));
    }
    let call = |call| daemon.call(call).expect("an answer");
    let session = call(Call::SessionCreate {
        vault: vault.to_owned(),
        agent: AgentKind::Opencode,
        resume_from: None,
        ephemeral: false,
        text_only: false,
    });
    let session: SessionInfo = serde_json::from_value(session).expect("a session");
    let state = || {
        let vault = Some(vault.to_owned());
        let sessions = call(Call::SessionList { vault });
        let sessions: Vec<SessionInfo> = serde_json::from_value(sessions).expect("sessions");
        let found = sessions.into_iter().find(|s| s.id == session.id);
        found.expect("the session").state
    };
    while state() != SessionState::Idle {
        std::thread::sleep(Duration::from_millis(20));
    }
    call(Call::SessionSend {
        session: session.id.clone(),
        text: text.to_owned(),
        context: vec![],
        open: None,
        attachments: vec![],
    });
    session.id
}

#[test]
fn a_new_session_shows_at_once_and_ends_the_one_before() {
    covers!("agent-11", "agent-12");
    let mut app = app(json!({
        "init_delay_ms": 700,
        "turns": [[{ "do": "text", "text": "Hello from the first." }]],
    }));
    app.say("one");
    app.ui.until_shown("button", "The agent is initializing");
    app.ui.until_said("Hello from the first.");
    app.idle();
    app.ui.click("button", "New session");
    assert!(app.ui.says("Initializing OpenCode…"), "without waiting");
    assert!(!app.ui.says("Hello from the first."));
    app.ui.until_shown("button", "The agent is initializing");
    // Writing is possible, and the message goes when the agent is there.
    app.say("two");
    app.ui.until_said("Hello from the first.");
    app.idle();
    let sessions = app.sessions();
    assert_eq!(sessions.len(), 2);
    assert_eq!(app.sent(), ["two"]);
    assert_eq!(sessions[1].state, SessionState::Ended);
    assert_eq!(sessions[0].state, SessionState::Idle);
}

#[test]
fn the_old_chat_comes_back_when_no_new_one_can_be_made() {
    covers!("agent-12", "agent-11");
    let mut app = turns(json!([[{ "do": "text", "text": "Still here." }]]));
    app.ask("one", "Still here.");
    let settings = app.home.dirs().config_dir.join("agents.toml");
    let text = std::fs::read_to_string(&settings).expect("settings");
    let wrong = text.replace("sandbox = \"none\"", "sandbox = \"mode 137\"");
    std::fs::write(&settings, wrong).expect("written");
    app.ui.click("button", "New session");
    assert!(!app.ui.says("Still here."));
    app.ui.until_said("Still here.");
    assert!(app.ui.shows("agent-error") && app.ui.says("mode 137"));
    assert_eq!(app.sessions().len(), 1);
    assert_eq!(app.sessions()[0].state, SessionState::Idle, "not ended");
}

#[test]
fn the_list_opens_deletes_and_resumes_sessions() {
    covers!("agent-31", "agent-11");
    let mut app = app(json!({
        "load_session": true,
        "turns": [
            [{ "do": "text", "text": "First answer." }],
            [{ "do": "text", "text": "Second answer." }],
        ],
    }));
    app.ask("Count the plans\nand the plants", "First answer.");
    app.ui.click("button", "New session");
    app.until_sessions(2);
    app.ui.until_shown("button", "Send");
    app.ui.click("button", "Sessions");
    let (new, old) = (
        "New session, OpenCode · idle · now",
        "Count the plans, OpenCode · ended · now",
    );
    app.ui.until_shown("menuitem", old);
    app.ui.until_shown("menuitem", new);
    let place = |name| app.ui.rt.find_all_by_role("menuitem", name)[0].rect[1];
    // The one that something happened in last is first, as the daemon says.
    let new_first = app.sessions()[0].title == "New session";
    assert_eq!(place(new) < place(old), new_first);
    assert!(!app.ui.has("button", "Delete session New session"));
    assert!(app.ui.has("button", "Delete session Count the plans"));
    app.ui.click("menuitem", old);
    app.ui.until_said("First answer.");
    assert!(!app.ui.has("menu", "Sessions"), "the list closed");
    // A message goes on with it.
    app.say("go on");
    app.ui.until_said("Session resumed");
    app.until_sent(2);
    assert_eq!(app.sent(), ["Count the plans\nand the plants", "go on"]);
    assert_eq!(app.sessions()[0].state, SessionState::Idle);
    // Another one that ended can be deleted.
    app.ui.click("button", "New session");
    app.until_ended("Count the plans");
    app.ui.click("button", "Sessions");
    let delete = "Delete session Count the plans";
    app.ui.until_shown("button", delete);
    app.ui.click("button", delete);
    app.until_gone("button", delete);
    let left = app.sessions();
    assert!(left.iter().all(|s| s.title == "New session"), "{left:?}");
}

#[test]
fn a_session_is_called_by_the_text_of_the_links_in_it() {
    covers!("agent-31");
    let mut app = turns(json!([[{ "do": "text", "text": "Read." }]]));
    let uuid = "00000000-0000-4000-8000-000000000137";
    // The daemon cuts titles, here within the second link.
    app.ask(
        &format!("Compare [Trip](cerbo:///{uuid}) and [Diary](cerbo:///{uuid})"),
        "Read.",
    );
    app.ui.click("button", "Sessions");
    app.ui
        .until_shown("menuitem", "Compare Trip and Diary…, OpenCode · idle · now");
    assert!(app.ui.says("Compare Trip and Diary…"));
}

#[test]
fn a_window_opened_later_shows_what_was_said_meanwhile() {
    covers!("agent-30");
    let home = home();
    home.agent(json!({ "turns": [[{ "do": "text", "text": "Said alone." }]] }));
    let vault = home.vault("notes");
    let other = home.vault("other");
    let daemon = home.daemon();
    elsewhere(&daemon, &vault.entry().id, "Nobody looks");
    elsewhere(&daemon, &other.entry().id, "Another vault");
    let mut app = crate::home::open_vault(home, vault);
    app.ui.until_said("Said alone.");
    assert!(app.ui.says("Nobody looks") && !app.ui.says("Another vault"));
    // Closing the window leaves the session alone.
    let mut app = app.reopen();
    app.ui.until_said("Said alone.");
    assert_eq!(app.sessions()[0].state, SessionState::Idle);
}

#[test]
fn another_vault_has_other_sessions() {
    covers!("agent-30");
    let home = home();
    home.agent(json!({ "turns": [[{ "do": "echo" }]] }));
    let other = home.vault("other");
    let mut app = open(home);
    app.say("in the first");
    app.until_sent(1);
    app.type_text("half a thought");
    let id = other.entry().id.clone();
    app.ui.rt.update(move |s, tx| s.open_vault(id, None, tx));
    app.ui.until("the other vault", |s| {
        s.vault().is_some_and(|v| v.name == "other")
    });
    app.ui.until_shown("textbox", "Message to the agent");
    app.ui.until_said("Ask the agent about this vault.");
    assert!(!app.ui.says("in the first"));
    assert_eq!(app.field(), "half a thought");
}

#[test]
fn a_lost_connection_leaves_no_gap() {
    covers!("agent-29", "agent-03");
    let mut app = app(json!({
        "load_session": true,
        "turns": [[{ "do": "text", "text": "Kept." }]],
    }));
    app.ask("one", "Kept.");
    app.home.daemon().stop();
    app.ui.until_shown("tab", "Agent, Agent not connected");
    let daemon = app.home.daemon();
    // Said before the app is linked again.
    elsewhere(&daemon, &app.vault.entry().id, "while you were away");
    app.ui.until_shown("tab", "Agent, Agent connected");
    app.ui.click("button", "Sessions");
    app.ui
        .until_shown("menuitem", "while you were away, OpenCode · idle · now");
    app.ui
        .click("menuitem", "while you were away, OpenCode · idle · now");
    app.ui.until_said("while you were away");
    app.ui.until_said("Kept.");
    // And what comes now is heard.
    app.say("and now");
    app.ui.until_said("and now");
    app.until_sent(2);
}

#[test]
fn an_agent_goes_on_while_the_window_is_closed() {
    covers!("agent-05");
    let mut app = turns(json!([[
        { "do": "text", "text": "Baking." },
        { "do": "sleep", "ms": 6000 },
        { "do": "text", "text": "Baked 137 loaves." },
    ]]));
    app.say("Bake");
    app.ui.until_said("Baking.");
    let mut app = app.reopen();
    assert_eq!(app.sessions()[0].state, SessionState::Working, "it goes on");
    app.ui.until_said("Baked 137 loaves.");
    app.idle();
    assert_eq!(app.sessions().len(), 1);
}
