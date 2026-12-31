//! What the tests of the agent panel share: the whole app with an own daemon,
//! whose OpenCode is the scripted agent.
#![allow(dead_code)]

use cerbo_gtk_e2e::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The scripted agent, built beside the daemon.
pub fn fake() -> PathBuf {
    let daemon = PathBuf::from(std::env::var_os("CERBOID_BIN").expect("CERBOID_BIN (desktop/test.sh sets it)"));
    daemon.with_file_name("fake-acp-agent")
}

/// What the agent `name` does in the sessions that start from now on.
pub fn script(root: &Path, name: &str, script: &Value) {
    let home = root.join("data/cerbo/agents").join(name).join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("fake-acp-script.json"), script.to_string()).unwrap();
}

/// The fixture vault, with OpenCode as the scripted agent.
pub fn setup(what: &Value) -> Setup {
    let setup = Setup::new().vault();
    let fake = fake();
    setup.config(
        "agents.toml",
        &format!(
            "[agent]\nsandbox = \"none\"\nopencode = \"{}\"\nclaude = \"/nonexistent/claude\"\n\
             codex = \"/nonexistent/codex\"\nantigravity = \"/nonexistent/agy\"\nagilo = \"/nonexistent/agilo\"\n",
            fake.display()
        ),
    );
    let login = setup.root().join("data/opencode");
    std::fs::create_dir_all(&login).unwrap();
    std::fs::write(login.join("auth.json"), "{}").unwrap();
    script(setup.root(), "opencode", what);
    setup
}

/// Start, show the panel and wait for the agent.
pub fn open(setup: Setup) -> App {
    let app = setup.start();
    app.wait_state("open", &json!(TEST_PAGE));
    show(&app);
    app.wait("the agent to be ready", || app.find("agent-composer"));
    app
}

pub fn start(what: Value) -> App {
    open(setup(&what))
}

/// Bring the tab to the front.
pub fn show(app: &App) {
    if app.find("right-tab-agent").is_none() {
        app.click("header-right-panel");
    }
    app.click("right-tab-agent");
    app.get("area-agent-agent");
}

/// Type a message and send it with Enter.
pub fn say(app: &App, text: &str) {
    write(app, text);
    app.key("Return");
}

pub fn write(app: &App, text: &str) {
    app.click("agent-input");
    app.type_text(text);
}

pub fn all(app: &App, name: &str) -> Vec<Node> {
    app.tree().into_iter().filter(|n| n.name() == name && n.visible()).collect()
}

pub fn texts(app: &App, name: &str) -> Vec<String> {
    all(app, name).iter().map(|n| n.text().trim().to_owned()).collect()
}

pub fn wait_texts(app: &App, name: &str, wanted: &[&str]) {
    app.wait(&format!("{name} = {wanted:?}, not {:?}", texts(app, name)), || {
        (texts(app, name) == wanted).then_some(())
    });
}

/// Every text of the replies together.
pub fn replies(app: &App) -> String {
    texts(app, "agent-message-text").join("\n")
}

pub fn wait_reply(app: &App, part: &str) {
    app.wait(&format!("“{part}” in the chat"), || replies(app).contains(part).then_some(()));
}

/// Until the turn is over.
pub fn wait_idle(app: &App) {
    app.gone("agent-cancel");
}

pub fn answer(app: &App, ok: bool) {
    app.click(if ok { "agent-approve" } else { "agent-reject" });
}

/// Leave what was there and begin with an empty chat.
pub fn new_session(app: &App) {
    app.click("agent-new-session");
    app.wait("an empty chat", || (all(app, "agent-message").is_empty() && app.find("agent-feed-empty").is_some()).then_some(()));
}

/// The sessions in the list, from the top.
pub fn sessions(app: &App) -> Vec<Node> {
    app.tree().into_iter().filter(|n| n.name().starts_with("agent-session-item-") && n.visible()).collect()
}

pub fn settings(app: &App) {
    if app.find("agent-settings").is_none() {
        app.click("agent-settings-toggle");
        app.get("agent-settings");
        app.settle();
    }
}

/// Scroll a widget of the settings into view and press it.
pub fn press(app: &App, page: &str, name: &str) {
    reach(app, page, name);
    app.click(name);
}

/// Scroll until the middle of a widget is on the screen, wherever it is in
/// `page`.
pub fn reach(app: &App, page: &str, name: &str) {
    app.get(name);
    for _ in 0..60 {
        let area = app.get(page).bounds();
        let (_, y) = app.get(name).center();
        let bottom = (area[1] + area[3]).min(app.find("agent-composer").map_or(f64::MAX, |c| c.bounds()[1]));
        if y > area[1] + 20.0 && y < bottom - 20.0 {
            app.settle();
            return;
        }
        app.wheel(page, if y > area[1] + 20.0 { 1 } else { -1 });
        app.settle();
    }
    panic!("{name} cannot be scrolled into view");
}

/// Set what the agent may do, and say yes to the question if one comes.
pub fn permit(app: &App, level: &str) {
    settings(app);
    let row = format!("agent-permission-{level}");
    press(app, "agent-settings", &row);
    app.settle();
    if app.find("agent-permission-confirm-dialog").is_some() {
        app.click_text("Allow");
        app.gone("agent-permission-confirm-dialog");
    }
    app.wait("the permission", || (app.get(&row).0["active"] == true).then_some(()));
    app.click("agent-settings-toggle");
    app.gone("agent-settings");
}

pub fn page_file(app: &App, uuid: &str) -> String {
    std::fs::read_to_string(app.vault().join("vault").join(uuid).join("page.md")).unwrap_or_default()
}

/// Open the panel over a narrow window.
pub fn phone(app: &App) {
    app.as_phone();
    app.wait_state("width", &json!("Narrow"));
    app.wait_state("rightShown", &json!(false));
    app.click("header-right-panel");
    app.get("area-agent-agent");
    app.expect_on_screen("agent-composer");
}

/// What is on the screen now, for a failed step.
pub fn shot(app: &App, name: &str) {
    app.settle();
    app.screenshot(&format!("dbg-{name}.png"));
    eprintln!("{name}: {:?}", texts(app, "agent-message-text"));
}
