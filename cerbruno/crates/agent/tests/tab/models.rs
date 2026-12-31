use std::time::{Duration, Instant};

use cerbo_core::rpc::{AgentDefaults, AgentKind, AgentOptionsInfo, Call};
use cerbruno_testkit::covers;
use rune::ElementInfo;
use serde_json::{Value, json};

use crate::home::{App, app};

fn value(value: &str, name: &str) -> Value {
    json!({ "value": value, "name": name })
}

fn models() -> Value {
    json!({ "id": "model", "category": "model", "type": "select", "name": "Model",
            "currentValue": "m137",
            "options": [value("m137", "Large Model 137"), value("m138", "Small 138")] })
}

fn efforts() -> Value {
    json!({ "id": "effort", "category": "thought_level", "type": "select", "name": "Effort",
            "currentValue": "medium",
            "options": [value("low", "Low"), value("medium", "Medium"), value("high", "High")] })
}

/// An agent with these choices that tells after every message what is set.
fn choosy(choices: Value) -> App {
    app(json!({ "config_options": choices, "turns": [[{ "do": "config" }]] }))
}

/// Open the list with this key and choose what is called `name`.
fn choose(app: &mut App, key: &str, name: &str) {
    app.ui.click_key(key);
    app.ui.until_shown("option", name);
    app.ui.frame(0.5);
    app.ui.click("option", name);
}

fn options(app: &App) -> Vec<ElementInfo> {
    let elements = app.ui.rt.elements().into_iter();
    elements
        .filter(|e| e.role == "option" && !e.exiting)
        .collect()
}

fn names(app: &App) -> Vec<String> {
    let options = options(app).into_iter();
    options.filter_map(|e| e.accessible_name).collect()
}

/// Wait until the daemon stored what new sessions start with.
fn until_stored(app: &mut App, model: Option<&str>, effort: Option<&str>) {
    let wanted = AgentDefaults {
        model: model.map(str::to_owned),
        effort: effort.map(str::to_owned),
    };
    let begin = Instant::now();
    loop {
        let agent = AgentKind::Opencode;
        let info: AgentOptionsInfo =
            serde_json::from_value(app.call(Call::AgentOptions { agent })).expect("options");
        if info.defaults == wanted {
            break;
        }
        assert!(begin.elapsed() < Duration::from_secs(20), "{info:?}");
        app.ui.frame(0.0);
    }
    let file = app.home.dirs().config_dir.join("agent-defaults.toml");
    let text = std::fs::read_to_string(file).unwrap_or_default();
    for value in [model, effort].into_iter().flatten() {
        assert!(text.contains(value), "{text}");
    }
}

#[test]
fn a_choice_changes_the_session_and_the_next_ones() {
    covers!("agent-54", "agent-59");
    let mut app = choosy(json!([models(), efforts()]));
    assert!(!app.ui.shows("agent-choices"), "there is no session yet");
    app.ask("one", "config: model=m137 effort=medium");
    app.until_help("agent-model", "Model: Large Model 137");
    app.until_help("agent-effort-trigger", "Effort: Medium");
    choose(&mut app, "agent-model", "Small 138");
    app.until_help("agent-model", "Model: Small 138");
    until_stored(&mut app, Some("m138"), None);
    app.ask("two", "config: model=m138 effort=medium");
    choose(&mut app, "agent-effort-trigger", "High");
    app.until_help("agent-effort-trigger", "Effort: High");
    // The other default stays.
    until_stored(&mut app, Some("m138"), Some("high"));
    assert_eq!(app.sessions().len(), 1, "it is still the same session");

    app.ui.click("button", "New session");
    app.until_sessions(2);
    app.say("three");
    app.ui.until_said("config: model=m138 effort=high");
    app.idle();
    app.until_help("agent-model", "Model: Small 138");
    app.until_help("agent-effort-trigger", "Effort: High");
}

/// Whether the model and the effort are shown for an agent with these choices,
/// while it runs. Once it stopped, neither is.
fn offered(choices: Value) -> (bool, bool) {
    let mut app = app(json!({ "config_options": choices, "turns": [
        [{ "do": "text", "text": "Here." }],
        [{ "do": "crash", "stderr": "gone", "code": 3 }],
    ] }));
    app.ask("one", "Here.");
    let shown = (
        app.ui.shows("agent-model"),
        app.ui.shows("agent-effort-trigger"),
    );
    app.say("two");
    app.ui.until_said("The agent stopped: ");
    app.idle();
    assert!(!app.ui.shows("agent-choices"), "it does not run any more");
    shown
}

#[test]
fn an_agent_with_models_only_shows_no_effort() {
    covers!("agent-54");
    assert_eq!(offered(json!([models()])), (true, false));
}

#[test]
fn an_agent_with_efforts_only_shows_no_model() {
    covers!("agent-54");
    assert_eq!(offered(json!([efforts()])), (false, true));
}

#[test]
fn an_agent_without_choices_shows_none() {
    covers!("agent-54");
    assert_eq!(offered(json!([])), (false, false));
}

#[test]
fn a_long_list_of_models_can_be_searched() {
    covers!("agent-55", "agent-56");
    let mut many: Vec<_> = (0..337)
        .map(|n| value(&format!("vendor/model-{n}"), &format!("Model {n}")))
        .collect();
    many.push(json!({ "value": "openai/gpt-5", "name": "OpenAI / GPT-5",
                      "description": "Thinks 137 steps" }));
    many.push(value("google/gemini-3", "Google / Gémini 3"));
    many.push(value("deepseek/v4.1", "DeepSeek V4.1"));
    let mut app = choosy(json!([{
        "id": "model", "category": "model", "type": "select", "name": "Model",
        "currentValue": "vendor/model-5", "options": many,
    }]));
    app.ask("one", "config: model=vendor/model-5");
    app.ui.click_key("agent-model");
    app.ui.until_shown("textbox", "Find a model");
    app.ui.until_shown("option", "Model 5");
    app.ui.frame(0.5);
    assert!(app.ui.says("140 more: type to narrow down."));
    let current = app.ui.rt.find_all_by_role("option", "Model 5")[0].clone();
    assert_eq!(current.description.as_deref(), Some("vendor/model-5"));
    let mark = app.ui.look("agent-model-current").rect;
    let row = current.rect;
    assert!(
        mark[1] >= row[1] && mark[1] + mark[3] <= row[1] + row[3],
        "{mark:?} marks {row:?}"
    );

    // The field has the keys at once.
    let search = |app: &mut App, query: &str| {
        app.ui.keys("ctrl+a");
        app.more(query);
        app.ui.frame(0.5);
    };
    search(&mut app, "gpt5");
    assert_eq!(names(&app), ["OpenAI / GPT-5"]);
    let hint = options(&app)[0].description.clone();
    assert_eq!(hint.as_deref(), Some("Thinks 137 steps"));
    assert!(!app.ui.says("more: type to narrow down."));
    for (query, found) in [
        ("steps thinks", "OpenAI / GPT-5"),
        ("3 GEMINI, google", "Google / Gémini 3"),
        ("deepsek", "DeepSeek V4.1"),
        ("vendor 137", "Model 137"),
    ] {
        search(&mut app, query);
        assert_eq!(names(&app), [found], "{query}");
    }
    search(&mut app, "zzz");
    assert!(names(&app).is_empty() && app.ui.says("Nothing matches."));
    app.ui.keys("enter");
    assert!(app.ui.has("textbox", "Find a model"), "nothing was chosen");

    search(&mut app, "vendor 137");
    app.ui.keys("enter");
    app.until_help("agent-model", "Model: Model 137");
    app.until_gone("textbox", "Find a model");
    // It opens at the current one; the arrows go on from there.
    app.ui.click_key("agent-model");
    app.ui.until_shown("textbox", "Find a model");
    app.ui.frame(0.5);
    app.ui.keys("down");
    app.ui.keys("enter");
    app.until_help("agent-model", "Model: Model 138");
    app.ask("two", "config: model=vendor/model-138");
}

fn open_settings(app: &mut App) {
    app.ui.click("button", "Agent settings");
    let begin = Instant::now();
    while !app.ui.shows("agent-default-model") {
        assert!(begin.elapsed() < Duration::from_secs(20), "the choices");
        app.ui.frame(0.0);
    }
}

fn close_settings(app: &mut App) {
    app.ui.click("button", "Agent settings");
    app.until_gone("region", "Agent settings");
}

#[test]
fn the_settings_choose_what_new_sessions_start_with() {
    covers!("agent-57", "agent-58");
    let mut app = choosy(json!([models(), efforts()]));
    app.hold_daemon();
    app.ui.click("button", "Agent settings");
    assert!(app.ui.says("Model and effort of new sessions"));
    assert!(app.ui.says("Loading…"));
    let unknown = "The agent's models and effort levels are listed after its first session.";
    app.ui.until_said(unknown);
    assert!(!app.ui.says("Loading…"));
    app.until_help("agent-default-model", "Model: Agent's default");
    app.until_help("agent-default-effort-trigger", "Effort: Agent's default");
    for key in ["agent-default-model", "agent-default-effort-trigger"] {
        app.ui.click_key(key);
        app.ui.until_shown("option", "Agent's default");
        assert_eq!(names(&app), ["Agent's default"], "{key}");
        app.ui.keys("escape");
        app.until_gone("option", "Agent's default");
    }
    close_settings(&mut app);

    app.ask("one", "config: model=m137 effort=medium");
    open_settings(&mut app);
    let begin = Instant::now();
    while app.ui.says(unknown) {
        assert!(begin.elapsed() < Duration::from_secs(20));
        app.ui.frame(0.0);
    }
    choose(&mut app, "agent-default-model", "Small 138");
    let saved = "Saved. New sessions start with these.";
    app.ui.until_said(saved);
    app.until_help("agent-default-model", "Model: Small 138");
    until_stored(&mut app, Some("m138"), None);
    choose(&mut app, "agent-default-effort-trigger", "High");
    app.until_help("agent-default-effort-trigger", "Effort: High");
    until_stored(&mut app, Some("m138"), Some("high"));
    // The session that runs goes on as it was.
    app.until_help("agent-model", "Model: Large Model 137");
    app.until_help("agent-effort-trigger", "Effort: Medium");
    close_settings(&mut app);
    app.ui.click("button", "New session");
    app.until_sessions(2);
    app.say("two");
    app.ui.until_said("config: model=m138 effort=high");
    app.idle();

    open_settings(&mut app);
    assert!(!app.ui.says(saved), "that was before");
    choose(&mut app, "agent-default-model", "Agent's default");
    app.until_help("agent-default-model", "Model: Agent's default");
    until_stored(&mut app, None, Some("high"));
}

#[test]
fn the_fields_of_the_settings_look_the_same() {
    let mut app = choosy(json!([models(), efforts()]));
    open_settings(&mut app);
    app.ui.frame(1.0);
    let look = |key: &str| {
        let field = app.ui.look(key);
        let [x, _, width, height] = field.rect;
        ([x, width, height, field.radius], field.fill)
    };
    let agent = look("agent-picker-trigger");
    for key in ["agent-default-model", "agent-default-effort-trigger"] {
        assert_eq!(look(key), agent, "{key}");
    }
    // Their lists are as wide as they are.
    for key in ["agent-picker", "agent-default-effort"] {
        app.ui.click_key(&format!("{key}-trigger"));
        app.ui.frame(1.0);
        app.ui.frame(1.0);
        let [x, _, width, _] = app.ui.look(&format!("{key}-trigger")).rect;
        let [list_x, _, list_width, _] = app.ui.look(&format!("{key}-content")).rect;
        assert!(
            (list_x - x).abs() < 0.5 && (list_width - width).abs() < 0.5,
            "{key}: {list_x} {list_width}, not {x} {width}"
        );
        app.ui.keys("escape");
        app.ui.frame(1.0);
        app.ui.frame(1.0);
    }
}

#[test]
fn a_default_the_agent_does_not_offer_any_more_stays() {
    covers!("agent-57", "agent-157");
    let mut app = choosy(json!([models(), efforts()]));
    app.call(Call::AgentDefaultsSet {
        agent: AgentKind::Opencode,
        model: Some("gone-137".into()),
        effort: Some("gone-too".into()),
    });
    // The agent does not know them, so it starts with its own.
    app.ask("one", "config: model=m137 effort=medium");
    open_settings(&mut app);
    app.until_help("agent-default-model", "Model: gone-137");
    app.ui.click_key("agent-default-model");
    app.ui.until_shown("option", "gone-137");
    let models = [
        "Agent's default",
        "Large Model 137",
        "Small 138",
        "gone-137",
    ];
    assert_eq!(names(&app), models);
    let hint = options(&app)[3].description.clone();
    assert_eq!(hint.as_deref(), Some("Not offered by the agent now"));
    app.ui.keys("escape");
    app.until_gone("option", "gone-137");
    app.ui.click_key("agent-default-effort-trigger");
    app.ui
        .until_shown("option", "gone-too · Not offered by the agent now");
    app.ui.click("option", "High");
    app.until_help("agent-default-effort-trigger", "Effort: High");
    until_stored(&mut app, Some("gone-137"), Some("high"));
}
