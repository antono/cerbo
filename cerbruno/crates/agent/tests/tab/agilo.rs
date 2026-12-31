use cerbo_core::agilo;
use cerbo_core::rpc::AgentKind;
use cerbruno_shell::Plugin;
use cerbruno_testkit::{ModelServer, TestHome, Ui, covers};
use rune::text;
use serde_json::{Value, json};

use crate::home::{App, home, open, open_vault};

const KEY: &str = "sk-test-137137137137";

/// A home where Agilo is the only agent and `m137` its model.
fn ready() -> (TestHome, ModelServer) {
    let server = ModelServer::start(KEY);
    let home = home();
    home.agilo();
    let folder = &home.dirs().config_dir;
    agilo::save(folder, &server.url(), "m137", Some(KEY), false).expect("saved");
    (home, server)
}

#[test]
fn agilo_answers_like_every_other_agent() {
    covers!("agent-87");
    let (home, server) = ready();
    let vault = home.vault("notes");
    vault.page("Bread", "137 loaves\n");
    let mut app = open_vault(home, vault);
    assert!(app.ui.says("Agilo") && app.ui.has("status", "Connected"));
    app.ask("Hello", "Hello from Agilo");
    app.ui.until_shown("article", "Agent");
    app.ask("Which pages are there?", "Agilo found 137 pages.");
    let sessions = app.sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].agent, AgentKind::Agilo);

    // The tool of the vault it used is a call as those of others.
    app.ui.until_shown("button", "1 tool call");
    app.ui.click("button", "1 tool call");
    app.ui.until_shown("button", "Page list");
    app.ui.click("button", "Page list");
    app.ui.until_shown("group", "Details of the call");
    app.ui.until_said("Bread");

    // It asked the model it was set up with and offered it the vault's tools.
    let chats = server.chats();
    let last = chats.last().expect("a request");
    assert_eq!(last["model"], "m137");
    let tools: Vec<_> = last["tools"].as_array().into_iter().flatten().collect();
    let named = |name: &str| tools.iter().any(|t| t["function"]["name"] == name);
    assert!(named("cerbo__page_list"), "{tools:?}");
    let messages = last["messages"].as_array().expect("messages");
    let result = messages.last().map_or(&Value::Null, |m| &m["content"]);
    assert!(result.to_string().contains("Bread"), "{result}");

    app.ui.click("button", "Sessions");
    app.ui.until_said("Agilo · idle · now");
    app.ui.click("button", "Agent settings");
    app.ui.until_shown("region", "Agent settings");
    app.ui.click("combobox", "Agent");
    app.ui.until_shown("option", "Agilo");
    assert!(!app.ui.rt.find_all_by_role("option", "Agilo")[0].disabled);
}

#[test]
fn the_models_of_agilo_are_known_before_a_session() {
    covers!("agent-58");
    let (home, server) = ready();
    let mut app = open(home);
    app.ui.click("button", "Agent settings");
    app.ui.until_shown("combobox", "Model");
    assert!(!app.ui.shows("agent-set-unknown"));
    app.ui.click_key("agent-default-model");
    for name in ["Agent's default", "M 137", "M 138", "Think 137"] {
        app.ui.until_shown("option", name);
    }
    assert!(app.sessions().is_empty() && server.chats().is_empty());
}

const FORM: &str = "Set up Agilo";

/// Stands in for the feature with the form that sets Agilo up.
static SETUP: Plugin = Plugin {
    name: "setup",
    init: |s| {
        s.services_mut().agent_setup = |_, _| text(FORM).role("region").label(FORM);
    },
    ..Plugin::EMPTY
};

/// The app with that form in it.
fn with_form(home: TestHome) -> App {
    let vault = home.vault("notes");
    home.daemon();
    let plugins = [&cerbruno_agent::PLUGIN, &SETUP];
    let ui = Ui::open(&home, &vault, &plugins);
    let mut app = App { ui, vault, home };
    app.ui.until_shown("textbox", "Message to the agent");
    app
}

#[test]
fn choosing_agilo_without_settings_shows_its_form_in_place_of_the_feed() {
    covers!("agent-80");
    let server = ModelServer::start(KEY);
    let home = home();
    home.agent(json!({ "turns": [] }));
    home.agilo();
    let mut app = with_form(home);
    app.home.sign_out(AgentKind::Opencode);
    app.say("Are you there?");
    app.ui.until_said("OpenCode is not signed in");
    assert!(app.ui.shows("agent-error"), "an error over the feed");

    app.ui.click("button", "Agent settings");
    app.ui.until_shown("combobox", "Agent");
    app.ui.click("combobox", "Agent");
    app.ui.until_shown("option", "Agilo");
    app.ui.frame(0.5);
    app.ui.click("option", "Agilo");
    app.ui.until_shown("region", FORM);
    app.ui.frame(0.5);
    std::thread::sleep(std::time::Duration::from_millis(300));
    app.ui.frame(0.5);
    assert!(app.ui.has("region", FORM));
    assert!(!app.ui.has("log", "Agent conversation"));
    assert!(!app.ui.has("textbox", "Message to the agent"));
    assert!(!app.ui.shows("agent-error") && !app.ui.says("is not signed in"));
    assert!(app.sessions().is_empty(), "none was started that must fail");

    // The form stores what was typed, and tells nobody.
    let folder = app.home.dirs().config_dir.clone();
    agilo::save(&folder, &server.url(), "m137", Some(KEY), false).expect("saved");
    app.until_gone("region", FORM);
    app.ui.until_shown("textbox", "Message to the agent");
    assert!(app.sessions().is_empty(), "it waits for a message");
    app.ui.click("button", "Agent settings");
    app.until_gone("region", "Agent settings");
    app.ask("Hello", "Hello from Agilo");
    assert_eq!(app.sessions()[0].agent, AgentKind::Agilo);
}

#[test]
fn the_form_comes_back_when_the_settings_are_gone() {
    covers!("agent-80");
    let (home, _server) = ready();
    let mut app = with_form(home);
    let file = agilo::path(&app.home.dirs().config_dir);
    // As the dialog with the settings does when the person removes the key.
    app.ui.rt.update(|s, _| s.modal(true));
    app.ui.frame(0.0);
    std::fs::remove_file(file).expect("removed");
    app.ui.rt.update(|s, _| s.modal(false));
    app.ui.frame(0.0);
    app.ui.until_shown("region", FORM);
    assert!(!app.ui.has("textbox", "Message to the agent"));
}
