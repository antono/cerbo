//! What the panel shows when something is missing or ends, and sessions that
//! go on.

mod agent_kit;

use agent_kit::*;
use cerbo_gtk_e2e::*;
use serde_json::{Value, json};
use std::fs;

const OTHER: &str = "00000000-0000-4000-8000-000000000138";

fn text(words: &str) -> Value {
    json!([{ "do": "text", "text": words }])
}

/// Start without waiting for an agent.
fn shown(setup: Setup) -> App {
    let app = setup.start();
    app.wait_state("open", &json!(TEST_PAGE));
    show(&app);
    app
}

/// Leave the tab and come back to it.
fn look_again(app: &App) {
    app.click("header-right-panel");
    app.gone("area-agent-agent");
    show(app);
}

fn sign_in(app: &App) {
    fs::write(app.root().join("data/opencode/auth.json"), "{}").unwrap();
}

fn sign_out(root: &std::path::Path) {
    fs::remove_file(root.join("data/opencode/auth.json")).unwrap();
}

fn notices(app: &App) -> Vec<String> {
    texts(app, "agent-notice-text")
}

fn wait_notice(app: &App, start: &str) {
    app.wait(&format!("the notice {start:?}"), || notices(app).iter().any(|n| n.starts_with(start)).then_some(()));
}

// ── What is missing ────────────────────────────────────────────────────────

#[test]
fn without_an_agent_the_panel_says_what_to_install() {
    let app = shown(Setup::new().vault());
    assert_eq!(app.get("agent-empty-no-agent").text(), "No Agent Installed");
    assert!(app.get("area-agent-agent").has_class("no-agent"));
    assert_eq!(app.get("agent-current").text(), "No Agent");
    assert_eq!(app.get("agent-connection").text(), "Connected");
    app.wait_state("agentBadge", &json!("Connected"));
    let names: Vec<String> = app
        .tree()
        .iter()
        .filter(|n| n.visible() && n.name().starts_with("agent-missing-"))
        .map(|n| n.text().to_owned())
        .collect();
    assert_eq!(names, ["OpenCode", "Claude Agent", "Agilo", "Codex", "Antigravity"]);
    assert!(inside(&app, "agent-missing-claude").contains("claude-agent-acp"));
    assert!(app.find("agent-composer").is_none() && app.find("agent-feed").is_none());
    app.screenshot("agent-none.png");
    press(&app, "agent-empty-no-agent", "agent-recheck");
    app.get("agent-empty-no-agent");
    app.as_phone();
    app.wait_state("rightShown", &json!(false));
    app.click("header-right-panel");
    app.get("area-agent-agent");
    reach(&app, "agent-empty-no-agent", "agent-missing-opencode");
    reach(&app, "agent-empty-no-agent", "agent-recheck");
    app.screenshot("agent-none-phone.png");
}

#[test]
fn a_signed_out_agent_is_ready_after_signing_in() {
    let setup = setup(&json!({}));
    sign_out(setup.root());
    let app = shown(setup);
    assert_eq!(app.get("agent-empty-login").text(), "OpenCode Is Not Signed In");
    assert!(inside(&app, "agent-empty-login").contains("opencode auth login"));
    app.screenshot("agent-signed-out.png");
    app.click("agent-recheck");
    app.settle();
    app.get("agent-empty-login");
    sign_in(&app);
    app.click("agent-recheck");
    app.get("agent-composer");
}

#[test]
fn looking_at_the_tab_again_finds_an_agent_that_signed_in() {
    let setup = setup(&json!({}));
    sign_out(setup.root());
    let app = shown(setup);
    app.get("agent-empty-login");
    sign_in(&app);
    look_again(&app);
    app.get("agent-composer");
}

#[test]
fn a_provider_key_in_the_configuration_is_a_login() {
    let setup = setup(&json!({}));
    sign_out(setup.root());
    let (key, dir) = (setup.root().join("home/provider.key"), setup.root().join("config/opencode"));
    fs::write(&key, "not-a-real-key-137").unwrap();
    fs::create_dir_all(&dir).unwrap();
    let config =
        json!({ "provider": { "opencode-go": { "options": { "apiKey": format!("{{file:{}}}", key.display()) } } } });
    fs::write(dir.join("opencode.json"), config.to_string()).unwrap();
    let app = shown(setup);
    app.get("agent-composer");
    say(&app, "Hello");
    wait_reply(&app, "echo:");
}

/// How many buttons to try again are on the screen.
fn retries(app: &App) -> usize {
    app.tree().iter().filter(|n| n.0["type"] == "GtkButton" && n.visible() && n.text() == "Retry").count()
}

#[test]
fn a_daemon_that_cannot_start_is_tried_again() {
    let setup = setup(&json!({}));
    let later = setup.root().join("later");
    let app = shown(setup.env("CERBOID_BIN", later.display().to_string()));
    assert_eq!(app.get("agent-empty-daemon").text(), "The Cerbo Daemon Is Not Reachable");
    assert_eq!(app.get("agent-connection").text(), "Not connected");
    app.get("agent-empty-reason");
    // Told once: not in a line above the page, nor over the window.
    assert!(app.find("agent-connection-notice").is_none() && app.find("agent-error").is_none());
    app.wait("no banner beside the page", || (retries(&app) == 1).then_some(()));
    // Without the panel the banner of the window says it.
    app.click("header-right-panel");
    app.gone("area-agent-agent");
    app.wait("the banner", || (retries(&app) == 1).then_some(()));
    show(&app);
    app.wait("the banner to go", || (retries(&app) == 1 && app.find("agent-retry").is_some()).then_some(()));
    app.wait_state("agentBadge", &json!("Disconnected"));
    app.screenshot("agent-no-daemon.png");
    std::os::unix::fs::symlink(app.root().join("cerboid"), &later).unwrap();
    app.click("agent-retry");
    app.get("agent-composer");
    assert_eq!(app.get("agent-connection").text(), "Connected");
    app.wait_state("agentBadge", &json!("Connected"));
}

#[test]
fn a_lost_daemon_comes_back_with_the_session() {
    let app = start(json!({ "turns": [text("First answer 137")] }));
    say(&app, "First question");
    wait_reply(&app, "First answer 137");
    wait_idle(&app);
    let pid = fs::read_to_string(app.root().join("run/cerbo/cerboid.lock")).unwrap();
    let pid = pid.split_whitespace().next().unwrap().to_owned();
    assert!(std::process::Command::new("kill").arg(&pid).status().unwrap().success());
    // The session ended with it, and the feed says so without a click.
    wait_notice(&app, "Session ended");
    wait_text(&app, "agent-connection", "Connected");
    assert_eq!(texts(&app, "agent-message-text"), ["First question", "First answer 137"], "nothing twice");
}

#[test]
fn a_session_that_cannot_be_created_leaves_the_chat_as_it_was() {
    let app = start(json!({ "turns": [text("An answer 137")] }));
    say(&app, "About vendors");
    wait_reply(&app, "An answer 137");
    wait_idle(&app);
    sign_out(app.root());
    app.click("agent-new-session");
    app.wait("the reason", || app.find("agent-error")?.text().contains("is not signed in").then_some(()));
    wait_texts(&app, "agent-message-text", &["About vendors", "An answer 137"]);
    // Signing in takes the error away.
    sign_in(&app);
    look_again(&app);
    app.gone("agent-error");
}

#[test]
fn an_unprotected_session_is_told() {
    let app = start(json!({ "turns": [text("Hello")] }));
    assert!(app.find("agent-sandbox-warning").is_none());
    say(&app, "Hi");
    wait_reply(&app, "Hello");
    let banner = app.get("agent-sandbox-warning");
    assert_eq!(banner.text(), "The agent runs without a sandbox", "short, without the file and its keys");
    app.screenshot("agent-sandbox.png");
    app.click_text("Details");
    app.get("agent-settings");
    let about = app.get("agent-sandbox-about");
    for words in ["agents.toml", "sandbox", "every file"] {
        assert!(about.text().contains(words), "{words} in {}", about.text());
    }
    reach(&app, "agent-settings", "agent-sandbox-about");
    app.screenshot("agent-sandbox-settings.png");
}

// ── Sessions ───────────────────────────────────────────────────────────────

#[test]
fn a_new_session_shows_at_once_while_the_agent_starts() {
    let app = start(json!({ "turns": [text("An answer")] }));
    wait_text(&app, "agent-feed-hint", "Ask the agent about this vault.\nType @ to name a page.");
    assert_eq!(app.get("agent-input-placeholder").text(), "Ask the agent…");
    say(&app, "About vendors");
    wait_reply(&app, "An answer");
    wait_idle(&app);
    script(app.root(), "opencode", &json!({ "init_delay_ms": 2500, "turns": [text("Late but there")] }));
    app.click("agent-new-session");
    app.wait("an empty chat", || all(&app, "agent-message").is_empty().then_some(()));
    wait_text(&app, "agent-feed-hint", "Initializing OpenCode…");
    app.screenshot("agent-initializing.png");
    write(&app, "Hello");
    app.click("agent-send");
    wait_reply(&app, "Late but there");
    app.click("agent-sessions-toggle");
    app.wait("both", || (sessions(&app).len() == 2).then_some(()));
    let about = texts(&app, "agent-session-about");
    assert!(about[1].contains("ended"), "the one before is over: {about:?}");
}

#[test]
fn a_message_in_an_ended_session_goes_on_with_it() {
    let app = start(json!({ "load_session": true, "turns": [text("An answer")] }));
    say(&app, "About vendors");
    wait_reply(&app, "An answer");
    wait_idle(&app);
    new_session(&app);
    app.click("agent-sessions-toggle");
    app.click_text("About vendors");
    app.wait("its chat", || (texts(&app, "agent-message-text").first()? == "About vendors").then_some(()));
    wait_notice(&app, "Session ended");
    say(&app, "And more");
    wait_notice(&app, "Session resumed");
    app.wait("the second answer", || (texts(&app, "agent-message-text").len() == 4).then_some(()));
    assert_eq!(texts(&app, "agent-message-text")[2], "And more");
}

#[test]
fn a_link_into_another_vault_takes_the_panel_along() {
    let setup = setup(&json!({}));
    let page = setup.other_vault(OTHER, "Other");
    let link = format!("See [the page](cerbo://{OTHER}/{page}).");
    script(setup.root(), "opencode", &json!({ "turns": [text(&link)] }));
    let app = open(setup);
    permit(&app, "approve");
    wait_tooltip(&app, "agent-settings-toggle", "Agent Settings · Ask First");
    say(&app, "Where?");
    wait_reply(&app, "See the page.");
    wait_idle(&app);
    app.press_at(1, place_of(&app, "agent-message-text", "the page"));
    app.wait_state("vault", &json!(OTHER));
    app.wait_state("open", &json!(page));
    // Nothing of the first vault is left: not its chat, not what was allowed.
    app.wait("an empty chat", || all(&app, "agent-message").is_empty().then_some(()));
    wait_tooltip(&app, "agent-settings-toggle", "Agent Settings · Read Only");
    app.click("agent-sessions-toggle");
    app.get("agent-sessions-empty");
}

#[test]
fn what_an_earlier_vault_still_waits_for_does_not_reach_the_next() {
    let setup = setup(&json!({ "init_delay_ms": 8000, "turns": [text("Too late 137")] }));
    let page = setup.other_vault(OTHER, "Other");
    let mut app = open(setup);
    let begun = std::time::Instant::now();
    say(&app, "Keep me");
    wait_text(&app, "agent-feed-hint", "Initializing OpenCode…");
    // The message waits for its agent while the vault changes.
    let second = app.start_again(&[&format!("cerbo://{OTHER}/{page}")]);
    assert!(app.wait_exit_of(second).success());
    app.wait_state("vault", &json!(OTHER));
    wait_text(&app, "agent-feed-hint", "Ask the agent about this vault.\nType @ to name a page.");
    // Longer than the agent takes to start.
    std::thread::sleep(std::time::Duration::from_secs(11).saturating_sub(begun.elapsed()));
    assert_eq!(app.get("agent-input").text(), "Keep me", "it was not sent, so it is still there");
    assert!(all(&app, "agent-message").is_empty() && app.find("agent-error").is_none());
    assert!(app.find("agent-sandbox-warning").is_none(), "no session of the first vault shows");
    app.click("agent-sessions-toggle");
    app.get("agent-sessions-empty");
}

#[test]
fn the_agent_goes_on_while_the_panel_is_hidden() {
    let app = start(json!({ "turns": [[
        { "do": "text", "text": "Busy. " },
        { "do": "sleep", "ms": 2000 },
        { "do": "permission", "title": "Run ls" },
        { "do": "text", "text": "Done." },
    ]] }));
    permit(&app, "approve");
    say(&app, "Work");
    wait_reply(&app, "Busy.");
    app.click("header-right-panel");
    app.gone("area-agent-agent");
    app.wait_state("agentBadge", &json!("Working"));
    app.wait_state("agentBadge", &json!("WaitingForApproval"));
    show(&app);
    answer(&app, true);
    wait_reply(&app, "Done.");
    app.wait_state("agentBadge", &json!("Connected"));
}

// ── Ends of a turn ─────────────────────────────────────────────────────────

#[test]
fn every_end_of_a_turn_has_its_words() {
    let stop = |reason: &str| json!([{ "do": "text", "text": "Hm" }, { "do": "stop", "reason": reason }]);
    let app = start(json!({ "turns": [
        stop("end_turn"),
        stop("max_tokens"),
        stop("max_turn_requests"),
        stop("refusal"),
        [{ "do": "text", "text": "busy" }, { "do": "wait_cancel" }],
    ] }));
    say(&app, "0");
    wait_reply(&app, "Hm");
    wait_idle(&app);
    assert!(notices(&app).is_empty(), "a good end needs no words");
    let mut told = Vec::new();
    for words in [
        "The agent stopped: it reached its length limit",
        "The agent stopped: it reached its request limit",
        "The agent declined to continue",
    ] {
        say(&app, "Go on");
        told.push(words);
        wait_texts(&app, "agent-notice-text", &told);
        wait_idle(&app);
    }
    say(&app, "Go on");
    wait_reply(&app, "busy");
    app.click("agent-cancel");
    told.push("Stopped");
    wait_texts(&app, "agent-notice-text", &told);
}

// ── The feed ───────────────────────────────────────────────────────────────

const RICH: &str = "\
## A heading

- one :tada:
- two

| Vendor | Price |
|---|---|
| Alpha | 137 |

- [x] ~~done~~

```rust
let n = 137;
```

<script>alert(137)</script>

[[Vendors]] stays.
";

#[test]
fn a_reply_is_formatted_and_can_be_copied() {
    let app = start(json!({ "turns": [text(RICH), [{ "do": "echo" }]] }));
    say(&app, "Show me");
    wait_reply(&app, "A heading");
    wait_idle(&app);
    let shown = inside(&app, "agent-message-text");
    for raw in ["##", ":tada:", "~~", "|---", "<script>"] {
        assert!(!shown.contains(raw), "{raw} in {shown}");
    }
    assert!(shown.contains("[[Vendors]] stays."), "two brackets are plain text: {shown}");
    app.get_text("rust");
    app.wait("the button of the code", || {
        app.tree().iter().any(|n| n.visible() && n.0["tooltip"] == "Copy Code").then_some(())
    });
    app.screenshot("agent-markdown.png");
    let copy = all(&app, "agent-copy").len() - 1;
    press_nth(&app, "agent-copy", copy);
    wait_tooltip(&app, "agent-copy", "Copied");
    app.click("agent-input");
    app.key("ctrl+v");
    app.wait("its Markdown", || app.get("agent-input").text().contains("| Alpha | 137 |").then_some(()));
    wait_tooltip(&app, "agent-copy", "Copy Message");
}

#[test]
fn a_dead_link_in_a_reply_says_what_is_wrong() {
    let gone = "00000000-0000-4000-8000-000000000999";
    let reply = format!("[one](cerbo:///{gone}) and [two](cerbo://{OTHER}/{gone})");
    let app = start(json!({ "turns": [text(&reply)] }));
    say(&app, "Where?");
    wait_reply(&app, "one and two");
    wait_idle(&app);
    let says = |words: &str| {
        app.wait(words, || app.tree().into_iter().find(|n| n.visible() && n.text().contains(words)));
    };
    app.press_at(1, place_of(&app, "agent-message-text", "one"));
    says("Nothing in this vault has the id");
    app.press_at(1, place_of(&app, "agent-message-text", "two"));
    says("The link points to a vault that is not registered here");
    assert_eq!(app.state("open"), json!(TEST_PAGE));
}

#[test]
fn a_long_feed_starts_with_its_newest_entries() {
    let turn: Vec<Value> = (0..100)
        .flat_map(|i| [json!({ "do": "thought", "text": "Hm" }), json!({ "do": "text", "text": format!("Line {i}") })])
        .collect();
    let app = start(json!({ "turns": [turn] }));
    say(&app, "Count");
    wait_reply(&app, "Line 99");
    wait_idle(&app);
    app.settle();
    let drawn = |app: &App| app.tree().iter().filter(|n| n.name() == "agent-message").count();
    let before = drawn(&app);
    assert!(before < 100, "{before}");
    // One message of the person and 200 entries of the agent, of which 150 show.
    let up = || {
        for _ in 0..20 {
            app.wheel("agent-feed", -10);
        }
    };
    up();
    app.wait("the start of what is drawn", || {
        app.wheel("agent-feed", -10);
        let (feed, button) = (app.get("agent-feed").bounds(), app.find("agent-show-earlier")?.bounds());
        (button[1] >= feed[1] - 1.0).then_some(())
    });
    assert_eq!(app.get("agent-show-earlier").text(), "Show 51 Earlier of 51");
    app.click("agent-show-earlier");
    app.gone("agent-show-earlier");
    app.wait("all of it", || (drawn(&app) == 101).then_some(()));
    assert!(app.get("agent-feed").has_class("free"), "the reading place stays");
}
