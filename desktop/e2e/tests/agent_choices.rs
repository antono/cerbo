//! The model and the effort, and how full the context window is.

mod agent_kit;

use agent_kit::*;
use cerbo_gtk_e2e::*;
use serde_json::{Value, json};

const FLASH: &str = "opencode-go/deepseek-v4.1-flash";
const PAGE: &str = "agent-settings";

/// An agent with many models, effort levels, and an option the panel leaves
/// out. It answers with what it uses.
fn with_models() -> Value {
    let mut models = vec![
        json!({ "value": "default", "name": "Default (recommended)", "description": "The agent picks" }),
        json!({ "value": "sonnet", "name": "Sonnet" }),
        json!({ "value": FLASH, "name": "OpenCode Go / DeepSeek V4.1 Flash" }),
        json!({ "value": "opencode/deepseek-v4.1-flash", "name": "OpenCode / DeepSeek V4.1 Flash" }),
    ];
    models.extend((0..40).map(|i| json!({ "value": format!("extra-{i}"), "name": format!("Extra model {i}") })));
    let effort = ["Default", "Low", "High"].map(|n| json!({ "value": n.to_lowercase(), "name": n }));
    json!({
        "config_options": [
            { "id": "model", "name": "Model", "category": "model", "type": "select", "currentValue": "default",
              "options": models },
            { "id": "effort", "name": "Effort", "category": "thought_level", "type": "select",
              "currentValue": "default", "options": effort },
            { "id": "fast", "name": "Fast mode", "category": "speed", "type": "select", "currentValue": "off",
              "options": [{ "value": "off", "name": "Fast is off" }] },
        ],
        "turns": [[{ "do": "config" }]],
    })
}

/// Pick a model by typing a part of its name.
fn pick(app: &App, button: &str, words: &str, id: &str) {
    app.click(button);
    app.get(&format!("{button}-picker-search"));
    app.type_text(words);
    app.get(&format!("{button}-picker-row-{id}"));
    app.key("Return");
    app.gone(&format!("{button}-picker-search"));
}

#[test]
fn the_model_and_the_effort_of_a_session_are_changed_and_kept_for_the_next() {
    let app = start(with_models());
    assert!(app.find("session-model").is_none(), "no session, nothing to choose");
    say(&app, "What are you?");
    wait_reply(&app, "model=default effort=default");
    wait_idle(&app);
    wait_tooltip(&app, "session-model", "Model: Default (recommended)");
    assert!(app.find_text("Fast is off").is_none(), "only the model and the effort");

    // Words in any order, each the start of one: only the model of "Go" has both.
    app.click("session-model");
    app.get("session-model-picker-search");
    app.type_text("deeps go");
    app.get(&format!("session-model-picker-row-{FLASH}"));
    assert!(app.find("session-model-picker-row-opencode/deepseek-v4.1-flash").is_none());
    assert!(app.find("session-model-picker-row-sonnet").is_none());
    app.screenshot("agent-models.png");
    app.key("Escape");
    app.gone("session-model-picker-search");
    wait_tooltip(&app, "session-model", "Model: Default (recommended)");
    pick(&app, "session-model", "deeps go", FLASH);
    wait_tooltip(&app, "session-model", "Model: OpenCode Go / DeepSeek V4.1 Flash");

    let kept = |words: &str| {
        let file = app.root().join("config/cerbo/agent-defaults.toml");
        app.wait(&format!("{words} to be kept"), || std::fs::read_to_string(&file).ok()?.contains(words).then_some(()));
    };
    kept(FLASH);

    app.click("session-effort");
    app.click_text("High");
    app.wait("the list to close", || app.find_text("Low").is_none().then_some(()));
    app.settle();
    let both = format!("model={FLASH} effort=high");
    // The choice is on its way to the agent: ask until it is there.
    app.wait("the agent to use both", || {
        say(&app, "And now?");
        wait_idle(&app);
        replies(&app).contains(&both).then_some(())
    });
    kept("high");

    new_session(&app);
    say(&app, "And you?");
    wait_reply(&app, &both);
    wait_idle(&app);

    settings(&app);
    wait_tooltip(&app, "default-model", "Model: OpenCode Go / DeepSeek V4.1 Flash");
    reach(&app, PAGE, "default-model");
    app.click("default-model");
    // The list opens at the chosen model; the agent's default is the first.
    app.wheel("default-model-picker-list", -10);
    app.click("default-model-picker-row-:agent-default");
    app.get_text("Saved. New sessions start with these.");
    wait_tooltip(&app, "default-model", "Model: Agent's default");
    app.click("agent-settings-toggle");
    new_session(&app);
    say(&app, "And you?");
    wait_reply(&app, "model=default effort=high");
}

#[test]
fn before_the_first_session_only_the_agents_default_is_there() {
    let app = start(with_models());
    settings(&app);
    app.get_text("The agent’s models and effort levels are listed after its first session.");
    press(&app, PAGE, "default-model");
    app.get("default-model-picker-row-:agent-default");
    let rows = app.tree().into_iter().filter(|n| n.name().starts_with("default-model-picker-row-") && n.visible());
    assert_eq!(rows.count(), 1);
}

#[test]
fn a_default_the_agent_no_longer_offers_is_kept_and_told() {
    let setup = setup(&with_models());
    setup.config("agent-defaults.toml", "[opencode]\nmodel = \"old-137\"\neffort = \"old-138\"\n");
    let app = open(setup);
    settings(&app);
    wait_tooltip(&app, "default-model", "Model: old-137");
    press(&app, PAGE, "default-model");
    app.get("default-model-picker-row-old-137");
    app.get_text("Not offered by the agent now");
    app.key("Escape");
    app.gone("default-model-picker-search");
    assert!(inside(&app, "default-effort").contains("old-138"));
    press(&app, PAGE, "default-effort");
    app.get_text("Not offered by the agent now");
    app.settle();
    app.screenshot("agent-effort-gone.png");
}

#[test]
fn a_default_that_cannot_be_stored_does_not_stay() {
    let app = start(with_models());
    say(&app, "What are you?");
    wait_reply(&app, "model=default effort=default");
    wait_idle(&app);
    settings(&app);
    app.wait("the effort", || inside(&app, "default-effort").contains("Agent's default").then_some(()));
    // A folder in the place of the file: it cannot be written.
    std::fs::create_dir(app.root().join("config/cerbo/agent-defaults.toml")).unwrap();
    press(&app, PAGE, "default-effort");
    app.click_text("High");
    app.get("agent-defaults-error");
    app.wait("the stored effort again", || {
        let shown = inside(&app, "default-effort");
        (shown.contains("Agent's default") && !shown.contains("High")).then_some(())
    });
    assert!(app.find_text("Saved. New sessions start with these.").is_none());
}

/// 37 % with its parts, then 93 % without, then no window size.
fn filling() -> Value {
    let meta = json!({ "cerbo/spent": 137_000, "cerbo/estimated": true, "cerbo/parts": [
        { "label": "System prompt", "tokens": 1370 },
        { "label": "Tools", "tokens": 60_000 },
        { "label": "Conversation", "tokens": 12_630 },
    ] });
    json!({ "turns": [
        [{ "do": "text", "text": "nothing yet" }],
        [{ "do": "usage", "used": 74_000, "size": 200_000, "meta": meta }, { "do": "text", "text": "some" }],
        [{ "do": "usage", "used": 185_000, "size": 200_000, "cost": 0.137 }, { "do": "text", "text": "a lot" }],
        [{ "do": "usage", "used": 150_000, "size": 200_000 }, { "do": "text", "text": "less" }],
    ] })
}

fn turn(app: &App, answer: &str) {
    say(app, "Go on");
    wait_reply(app, answer);
    wait_idle(app);
}

#[test]
fn the_pill_tells_how_full_the_context_is_and_with_what() {
    let app = start(filling());
    turn(&app, "nothing yet");
    assert!(app.find("context-pill").is_none(), "nothing was reported");
    turn(&app, "some");
    wait_text(&app, "context-pill-text", "37%");
    assert!(app.get("context-pill").has_class("ok"));
    wait_tooltip(&app, "context-pill", "Context: 74k of 200k tokens");
    app.click("context-pill");
    assert_eq!(app.get("context-used").text(), "74k of 200k tokens");
    assert_eq!(app.get("context-gauge").text(), "37%");
    let parts: Vec<String> = app
        .tree()
        .iter()
        .filter(|n| n.visible() && n.name().starts_with("context-part-") && n.name() != "context-part-bar")
        .map(|n| n.name().trim_start_matches("context-part-").to_owned())
        .collect();
    assert_eq!(parts, ["Tools", "Conversation", "System prompt", "free"], "the biggest first");
    app.get("context-estimated");
    assert_eq!(texts(&app, "context-fact-name"), ["Spent in This Session"]);
    assert_eq!(texts(&app, "context-fact-value"), ["137k tokens"]);
    assert!(app.find("context-no-parts").is_none());
    app.screenshot("agent-context.png");
    app.key("Escape");
    app.gone("context-summary");

    turn(&app, "a lot");
    wait_text(&app, "context-pill-text", "93%");
    assert!(app.get("context-pill").has_class("full"));
    app.click("context-pill");
    app.get("context-no-parts");
    app.wait("the cost", || texts(&app, "context-fact-value").contains(&"$0.14".to_owned()).then_some(()));
    app.key("Escape");
    app.gone("context-summary");

    turn(&app, "less");
    wait_text(&app, "context-pill-text", "75%");
    assert!(app.get("context-pill").has_class("filling"));
}

/// The model, the effort and the share can be read: none is cut to a letter,
/// and none covers another.
fn expect_readable(app: &App) {
    let [model, effort, pill] = ["session-model", "session-effort", "context-pill"].map(|name| app.get(name).bounds());
    assert!(model[2] > 120.0, "the model has only {}", model[2]);
    assert!(effort[2] > 80.0, "the effort has only {}", effort[2]);
    let apart = |a: [f64; 4], b: [f64; 4]| {
        a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1]
    };
    assert!(apart(model, effort) && apart(model, pill) && apart(effort, pill), "{model:?} {effort:?} {pill:?}");
    let share = app.get("context-pill-text").bounds();
    assert!(share[2] > 22.0, "the share has only {}", share[2]);
}

#[test]
fn the_choices_and_the_context_can_be_read_beside_a_page() {
    let mut script = with_models();
    script["turns"] = filling()["turns"].clone();
    let app = start(script);
    turn(&app, "nothing yet");
    turn(&app, "some");
    wait_text(&app, "context-pill-text", "37%");
    app.settle();
    expect_readable(&app);
    app.screenshot("agent-options.png");
}

#[test]
fn the_choices_and_the_context_fit_a_phone() {
    let mut script = with_models();
    script["turns"] = filling()["turns"].clone();
    let app = start(script);
    phone(&app);
    turn(&app, "nothing yet");
    turn(&app, "some");
    for part in ["session-model", "session-effort", "context-pill"] {
        app.expect_on_screen(part);
    }
    expect_readable(&app);
    app.click("context-pill");
    app.expect_on_screen("context-summary");
    app.screenshot("agent-context-phone.png");
    app.key("Escape");
    app.gone("context-summary");
    app.click("session-model");
    app.expect_on_screen("session-model-picker-search");
    app.screenshot("agent-models-phone.png");
}
