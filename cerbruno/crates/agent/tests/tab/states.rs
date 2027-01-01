use cerbo_core::rpc::AgentKind;
use cerbruno_testkit::{Ui, covers};
use rune::PhysicalKeyCode;
use serde_json::json;

use crate::home::{App, app, home, open, open_vault, turns};

/// The tab where no composer is shown.
fn bare(home: cerbruno_testkit::TestHome) -> App {
    let vault = home.vault("notes");
    let ui = Ui::open(&home, &vault, &[&cerbruno_agent::PLUGIN]);
    App { ui, vault, home }
}

#[test]
fn without_an_agent_it_says_what_to_install() {
    covers!("agent-01", "agent-09");
    let home = home();
    home.daemon();
    let mut app = bare(home);
    app.ui.until_said("No agent installed");
    for command in [
        "opencode",
        "claude-agent-acp",
        "cerbo-agilo",
        "codex-acp",
        "agy",
    ] {
        assert!(app.ui.has("listitem", command), "{command}");
    }
    assert!(app.ui.says("Install one of these, then check again."));
    assert!(app.ui.says("No agent"), "in the header");
    app.ui.click("button", "Check again");
    app.ui.frame(0.5);
    app.ui.until_said("No agent installed");
    // Once there is one, the same button finds it.
    app.home.agent(json!({ "turns": [] }));
    app.ui.until_shown("button", "Check again");
    app.ui.click("button", "Check again");
    app.ui.until_shown("textbox", "Message to the agent");
    assert!(app.ui.says("OpenCode"));
}

fn signed_out(kind: AgentKind, name: &str, hint: &str) {
    let home = home();
    home.agent_as(kind, json!({ "turns": [] }));
    home.sign_out(kind);
    home.daemon();
    let mut app = bare(home);
    app.ui.until_said(&format!("{name} is not signed in"));
    let words = format!("Sign in from a terminal: {hint}. Then check again.");
    app.ui.until_said(&words);
    assert!(!app.ui.has("textbox", "Message to the agent"));
    app.home.agent_as(kind, json!({ "turns": [] }));
    app.ui.click("button", "Check again");
    app.ui.until_shown("textbox", "Message to the agent");
}

#[test]
fn opencode_says_how_to_sign_in() {
    covers!("agent-01", "agent-09");
    signed_out(AgentKind::Opencode, "OpenCode", "opencode auth login");
}

#[test]
fn claude_says_how_to_sign_in() {
    covers!("agent-01", "agent-09");
    signed_out(AgentKind::Claude, "Claude Agent", "claude, then /login");
}

#[test]
fn codex_says_how_to_sign_in() {
    covers!("agent-01", "agent-09");
    signed_out(AgentKind::Codex, "Codex", "codex login");
}

#[test]
fn antigravity_says_how_to_sign_in() {
    covers!("agent-01", "agent-09");
    signed_out(AgentKind::Antigravity, "Antigravity", "agy");
}

#[test]
fn an_unreachable_daemon_is_told_only_in_the_tab_and_can_be_tried_again() {
    covers!("agent-01", "agent-03");
    let home = home();
    home.agent(json!({ "turns": [] }));
    let mut app = bare(home);
    app.ui.start_link();
    app.ui.until_said("The Cerbo daemon is not reachable");
    assert!(app.ui.says("The agent runs in the background daemon, cerboid. Cerbo tried to start it and could not connect."));
    assert!(app.ui.has("tab", "Agent, Agent not connected"));
    assert!(app.ui.says("Not connected"));
    assert!(!app.ui.has("textbox", "Message to the agent"));
    app.home.daemon();
    app.ui.click("button", "Retry");
    app.ui.until_shown("textbox", "Message to the agent");
    assert!(app.ui.has("tab", "Agent, Agent connected"));
}

#[test]
fn the_header_names_the_agent_and_opens_sessions_and_settings() {
    covers!("agent-08", "agent-09", "agent-159");
    let home = home();
    home.agent(json!({ "turns": [] }));
    home.agent_as(AgentKind::Codex, json!({ "turns": [] }));
    let mut app = open(home);
    assert!(app.ui.says("OpenCode") && app.ui.has("status", "Connected"));
    let look = app.ui.look("agent-settings");
    assert_eq!(look.accessible_name.as_deref(), Some("Agent settings"));
    app.ui.click("button", "Sessions");
    app.ui.until_said("No sessions yet.");
    // The settings push the feed too, and take the place of the list.
    app.ui.click("button", "Agent settings");
    app.ui.until_shown("region", "Agent settings");
    app.ui.click("combobox", "Agent");
    app.ui.until_shown("option", "Codex");
    let mut above = 0.0;
    for (name, there) in [
        ("OpenCode", true),
        ("Claude Agent · Not found", false),
        ("Agilo · Not found", false),
        ("Codex", true),
        ("Antigravity · Not found", false),
    ] {
        let option = &app.ui.rt.find_all_by_role("option", name)[0];
        assert_eq!(!option.disabled, there, "{name}");
        assert!(option.rect[1] > above, "{name} is in its place");
        above = option.rect[1];
    }
    app.ui.click("option", "Codex");
    app.ui
        .until("a Codex session", |s| s.facts().agent.working == 0);
    app.ui.until_said("Codex");
    app.until_sessions(1);
    assert_eq!(app.sessions()[0].agent, AgentKind::Codex);
    let chosen = std::fs::read_to_string(app.home.dirs().config_dir.join("agent-tab.toml"));
    assert_eq!(chosen.expect("written").trim(), "agent = \"codex\"");
    // The next window starts with it.
    let mut app = app.reopen();
    app.ui.until_shown("textbox", "Message to the agent");
    assert!(app.ui.says("Codex") && !app.ui.says("OpenCode"));
}

#[test]
fn choosing_the_agent_of_the_live_session_does_nothing() {
    covers!("agent-08");
    let mut app = turns(json!([[{ "do": "text", "text": "Hello." }]]));
    app.ask("hi", "Hello.");
    app.ui.click("button", "Agent settings");
    app.ui.until_shown("combobox", "Agent");
    app.ui.click("combobox", "Agent");
    app.ui.until_shown("option", "OpenCode");
    app.ui.click("option", "OpenCode");
    app.ui.frame(0.5);
    std::thread::sleep(std::time::Duration::from_millis(300));
    app.ui.frame(0.5);
    assert_eq!(app.sessions().len(), 1);
    assert!(app.ui.says("Hello."));
}

#[test]
fn the_tab_is_marked_with_what_the_agent_does() {
    covers!("agent-08", "agent-13");
    let home = home();
    let vault = home.vault("notes");
    home.agent(json!({ "turns": [[
        { "do": "text", "text": "Wait." },
        { "do": "sleep", "ms": 400 },
        { "do": "permission", "title": "Bake 137 loaves" },
    ]] }));
    crate::home::ask_first(&home, &vault);
    let mut app = open_vault(home, vault);
    assert!(app.ui.has("tab", "Agent, Agent connected"));
    app.say("go");
    app.ui.until_shown("tab", "Agent, Agent working");
    app.ui
        .until_shown("tab", "Agent, Agent waiting for approval");
    app.ui.click("button", "Cancel the agent's turn");
    app.ui.until_shown("tab", "Agent, Agent connected");
    app.ui.until_said("Cancelled");
}

#[test]
fn the_hotkey_opens_the_tab_and_hides_it() {
    covers!("agent-08");
    let mut app = turns(json!([]));
    app.ui.key_at("ctrl+alt", PhysicalKeyCode::Digit4, '4');
    app.ui.frame(1.0);
    assert!(!app.ui.shows("agent-tab"), "hidden on the selected tab");
    app.ui.key_at("ctrl+alt", PhysicalKeyCode::Digit4, '4');
    app.ui.until_shown("textbox", "Message to the agent");
}

#[test]
fn a_failed_agent_leaves_its_words_and_a_new_message_starts_another() {
    covers!("agent-01", "agent-28", "agent-10");
    let mut app = turns(json!([
        [{ "do": "text", "text": "Then it broke." },
         { "do": "crash", "stderr": "panic at line 137", "code": 3 }],
    ]));
    app.say("go");
    app.ui.until_said("The agent stopped: ");
    assert!(app.ui.says("Then it broke."));
    assert!(!app.ui.says("panic at line 137"));
    app.ui.click("button", "Agent output");
    app.ui.until_said("panic at line 137");
    app.ui.click("button", "Sessions");
    app.ui.until_said("OpenCode · failed · now");
    app.ui.click("button", "Sessions");
    app.say("again");
    app.until_sessions(2);
}

#[test]
fn an_agent_that_does_not_start_leaves_the_message_in_the_field() {
    covers!("agent-10", "agent-28");
    let mut app = app(json!({ "init_error": "no licence 137", "turns": [] }));
    app.say("Are you there?");
    app.ui.until_said("no licence 137");
    assert_eq!(app.field(), "Are you there?");
}
