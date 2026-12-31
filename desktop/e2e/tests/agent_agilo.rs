//! Agilo, the agent built into Cerbo, against a mock of an OpenAI-compatible
//! API on this computer.

mod agent_kit;

use agent_kit::*;
use cerbo_gtk_e2e::*;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

/// Not a key of anything; the mock takes only this one.
const KEY: &str = "sk-e2e-0137137137";
const HINT: &str = "sk-…7137";
const SETUP: &str = "agent-empty-agilo";
const PAGE: &str = "agent-settings";

/// The API: what it was asked to answer, in order.
struct Api {
    url: String,
    chats: Arc<Mutex<Vec<Value>>>,
}

impl Api {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let chats = Arc::<Mutex<Vec<Value>>>::default();
        let seen = chats.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let seen = seen.clone();
                // A client that went away is no failure of the test.
                std::thread::spawn(move || answer(stream, &seen).ok());
            }
        });
        Self { url, chats }
    }

    fn models(&self) -> Vec<String> {
        self.chats.lock().unwrap().iter().map(|c| c["model"].as_str().unwrap_or("").to_owned()).collect()
    }
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &str) -> std::io::Result<()> {
    let length = body.len();
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    )
}

fn answer(mut stream: TcpStream, chats: &Mutex<Vec<Value>>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let (mut length, mut allowed) = (0, false);
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let Some((name, value)) = line.trim().split_once(':') else { break };
        match name.to_lowercase().as_str() {
            "content-length" => length = value.trim().parse().unwrap_or(0),
            "authorization" => allowed = value.trim() == format!("Bearer {KEY}"),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    if !allowed {
        return respond(
            &mut stream,
            "401 Unauthorized",
            "application/json",
            &json!({ "error": { "message": "invalid key" } }).to_string(),
        );
    }
    if first.starts_with("GET") {
        let efforts = json!({ "supported_efforts": ["none", "low", "high"] });
        let models = json!({ "data": [
            { "id": "m137", "name": "M 137" },
            { "id": "m138", "name": "M 138" },
            { "id": "think-137", "name": "Think 137", "reasoning": efforts },
        ] });
        return respond(&mut stream, "200 OK", "application/json", &models.to_string());
    }
    let asked: Value = serde_json::from_slice(&body)?;
    let last = asked["messages"].as_array().and_then(|m| m.last()).cloned().unwrap_or_default();
    chats.lock().unwrap().push(asked);
    let says = |words: &str| json!({ "choices": [{ "delta": { "content": words }, "finish_reason": "stop" }] });
    let pieces = if last["role"] == "tool" {
        vec![says("Agilo found 137 pages.")]
    } else if last["content"].to_string().contains("pages") {
        let call = json!({ "index": 0, "id": "call_1", "type": "function",
            "function": { "name": "cerbo__page_list", "arguments": "{}" } });
        vec![
            json!({ "choices": [{ "delta": { "tool_calls": [call] } }] }),
            json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] }),
        ]
    } else {
        vec![says("Hello from Agilo")]
    };
    let stream_text: String = pieces.iter().map(|p| format!("data: {p}\n\n")).collect();
    respond(&mut stream, "200 OK", "text/event-stream", &format!("{stream_text}data: [DONE]\n\n"))
}

/// Only Agilo is installed, and it is not set up.
fn start_unset(setup: Setup) -> App {
    let agilo = fake().with_file_name("cerbo-agilo");
    assert!(agilo.exists(), "cerbo-agilo is not built (cargo build -p cerboid)");
    setup.config(
        "agents.toml",
        &format!(
            "[agent]\nsandbox = \"none\"\nopencode = \"/nonexistent/opencode\"\nclaude = \"/nonexistent/claude\"\n\
             codex = \"/nonexistent/codex\"\nantigravity = \"/nonexistent/agy\"\nagilo = \"{}\"\n",
            agilo.display()
        ),
    );
    let app = setup.start();
    app.wait_state("open", &json!(TEST_PAGE));
    show(&app);
    app.get("agilo-settings");
    app
}

/// Put `text` in the place of what a field of `page` holds.
fn fill(app: &App, page: &str, name: &str, text: &str) {
    press(app, page, name);
    app.key("ctrl+a");
    app.type_text(text);
}

fn wait_error(app: &App, words: &str) {
    app.wait(&format!("the error {words:?}"), || app.find("agilo-error")?.text().contains(words).then_some(()));
}

/// Fill in the form for the mock and save it.
fn set_up(app: &App, api: &Api) {
    press(app, SETUP, "agilo-provider-other");
    fill(app, SETUP, "agilo-base-url", &api.url);
    fill(app, SETUP, "agilo-model", "m137");
    fill(app, SETUP, "agilo-api-key", KEY);
    press(app, SETUP, "agilo-save");
    app.get("agent-composer");
}

#[test]
fn the_form_asks_for_what_is_missing_and_refuses_a_wrong_key() {
    let api = Api::start();
    let app = start_unset(Setup::new().vault());
    assert!(app.get("area-agent-agent").has_class("not-logged-in"));
    assert!(app.find("agent-error").is_none() && app.find("agent-composer").is_none());
    assert!(app.get("agilo-provider-openrouter").0["active"] == true, "OpenRouter comes first");
    app.get("agilo-api-key");
    assert!(app.find("agilo-base-url").is_none() && app.find("agilo-model").is_none(), "it needs only a key");
    app.screenshot("agilo-setup.png");
    press(&app, SETUP, "agilo-save");
    wait_error(&app, "OpenRouter API key");

    press(&app, SETUP, "agilo-provider-other");
    wait_text(&app, "agilo-base-url", "https://api.openai.com/v1");
    // Hints are in the text above, which wraps; the titles are only names.
    app.wait("the hints", || {
        let form = inside(&app, "agilo-fields");
        let title = |name: &str| form.lines().any(|l| l == name);
        (form.contains("such as gpt-4.1-mini")
            && form.contains("Leave the key empty")
            && title("Model")
            && title("API Key"))
        .then_some(())
    });
    press(&app, SETUP, "agilo-save");
    wait_error(&app, "Enter the model name");
    fill(&app, SETUP, "agilo-model", "m137");
    fill(&app, SETUP, "agilo-base-url", "ftp://example.org");
    press(&app, SETUP, "agilo-save");
    wait_error(&app, "must start with https:// or http://");

    fill(&app, SETUP, "agilo-base-url", &api.url);
    fill(&app, SETUP, "agilo-api-key", "sk-e2e-wrong");
    press(&app, SETUP, "agilo-save");
    wait_error(&app, "refused this key");
    assert!(app.get("area-agent-agent").has_class("not-logged-in"));
    assert!(!app.root().join("config/cerbo/agilo.toml").exists(), "nothing was saved");
    assert!(api.models().is_empty(), "a check costs no request");
    app.screenshot("agilo-refused.png");
}

#[test]
fn it_is_ready_once_saved_and_answers_with_the_tools_of_the_vault() {
    let api = Api::start();
    let app = start_unset(Setup::new().vault());
    set_up(&app, &api);
    assert_eq!(app.get("agent-current").text(), "Agilo");

    // The models of the API are there before the first session.
    settings(&app);
    press(&app, PAGE, "default-model");
    app.get("default-model-picker-row-m138");
    app.get("default-model-picker-row-think-137");
    app.key("Escape");
    app.gone("default-model-picker-search");
    app.click("agent-settings-toggle");

    say(&app, "How many pages are there?");
    wait_reply(&app, "Agilo found 137 pages.");
    wait_idle(&app);
    app.get("agent-tools-summary");
    say(&app, "Hello");
    wait_reply(&app, "Hello from Agilo");
    wait_idle(&app);
    app.screenshot("agilo-chat.png");

    // A model that thinks brings its effort levels.
    app.click("session-model");
    app.click("session-model-picker-row-think-137");
    app.get("session-effort");
    app.wait("the other model", || {
        say(&app, "Hello");
        wait_idle(&app);
        (api.models().last()? == "think-137").then_some(())
    });
}

#[test]
fn the_settings_change_later_and_the_key_is_removed_after_a_question() {
    let api = Api::start();
    let app = start_unset(Setup::new().vault());
    set_up(&app, &api);
    settings(&app);
    app.get("agilo-key-hint");
    assert!(inside(&app, "agilo-key-hint").contains(HINT), "{}", inside(&app, "agilo-key-hint"));
    assert!(app.find("agilo-api-key").is_none());
    assert!(app.tree().iter().all(|n| !n.text().contains(KEY)), "the key never comes back");
    wait_text(&app, "agilo-model", "m137");
    fill(&app, PAGE, "agilo-model", "m138");
    press(&app, PAGE, "agilo-save");
    app.get("agilo-saved");
    app.get("agilo-key-hint");
    reach(&app, PAGE, "agilo-save");
    app.screenshot("agilo-settings.png");
    app.click("agent-settings-toggle");
    say(&app, "Hello");
    wait_reply(&app, "Hello from Agilo");
    wait_idle(&app);
    assert_eq!(api.models(), ["m138"]);

    settings(&app);
    press(&app, PAGE, "agilo-key-remove");
    wait_dialog(&app, Some("agilo-key-remove-dialog"));
    app.click_text("Cancel");
    wait_dialog(&app, None);
    app.get("agilo-key-hint");
    press(&app, PAGE, "agilo-key-remove");
    wait_dialog(&app, Some("agilo-key-remove-dialog"));
    app.click_text("Remove");
    wait_dialog(&app, None);
    app.get("agilo-api-key");
    assert!(app.find("agilo-key-hint").is_none());
    wait_text(&app, "agilo-base-url", &api.url);
    wait_text(&app, "agilo-model", "m138");
}

#[test]
fn the_form_fits_a_phone() {
    let app = start_unset(Setup::new().vault());
    app.as_phone();
    app.wait_state("rightShown", &json!(false));
    app.click("header-right-panel");
    app.get("agilo-settings");
    for name in ["agilo-provider-openrouter-row", "agilo-api-key", "agilo-save"] {
        reach(&app, SETUP, name);
        let [x, _, w, _] = app.get(name).bounds();
        assert!(x >= 0.0 && x + w <= 390.0, "{name} is wider than the screen");
    }
    app.screenshot("agilo-phone.png");
    press(&app, SETUP, "agilo-provider-other");
    for name in ["agilo-base-url", "agilo-model", "agilo-api-key", "agilo-save"] {
        reach(&app, SETUP, name);
    }
    app.screenshot("agilo-other-phone.png");
}
