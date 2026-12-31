//! The settings of the agent: which one, what it may do, files outside the
//! vault, and its MCP servers.

mod agent_kit;

use agent_kit::*;
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::fs;

const PAGE: &str = "agent-settings";

fn active(app: &App, name: &str) -> bool {
    app.get(name).0["active"] == true
}

fn wait_active(app: &App, name: &str) {
    app.wait(&format!("{name} to be chosen"), || active(app, name).then_some(()));
}

#[test]
fn more_freedom_is_asked_about_and_less_is_not() {
    let app = start(json!({}));
    settings(&app);
    wait_active(&app, "agent-permission-read");
    press(&app, PAGE, "agent-permission-auto");
    wait_dialog(&app, Some("agent-permission-confirm-dialog"));
    let warning = inside(&app, "agent-permission-confirm-dialog");
    for words in ["Read Only to Auto", "commands", "ssh", "MCP servers"] {
        assert!(warning.contains(words), "{words} in {warning}");
    }
    app.screenshot("agent-permission-question.png");
    app.click_text("Cancel");
    wait_dialog(&app, None);
    wait_active(&app, "agent-permission-read");
    wait_tooltip(&app, "agent-settings-toggle", "Agent Settings · Read Only");

    press(&app, PAGE, "agent-permission-auto");
    wait_dialog(&app, Some("agent-permission-confirm-dialog"));
    app.click_text("Allow");
    wait_tooltip(&app, "agent-settings-toggle", "Agent Settings · Auto");
    wait_dialog(&app, None);
    press(&app, PAGE, "agent-permission-approve");
    wait_tooltip(&app, "agent-settings-toggle", "Agent Settings · Ask First");
    wait_dialog(&app, None);
}

#[test]
fn a_folder_outside_the_vault_is_allowed_raised_lowered_and_forbidden() {
    let setup = setup(&json!({}));
    let docs = setup.root().join("home/docs");
    fs::create_dir_all(&docs).unwrap();
    let docs = fs::canonicalize(docs).unwrap().display().to_string();
    let app = open(setup.picks(&[docs.as_str()]));
    settings(&app);
    press(&app, PAGE, "agent-host-switch");
    wait_dialog(&app, Some("agent-host-confirm-dialog"));
    assert!(inside(&app, "agent-host-confirm-dialog").contains("keep the list short"));
    app.click_text("Cancel");
    wait_dialog(&app, None);
    wait_on(&app, "agent-host-switch", false);
    assert!(app.find("agent-host-input").is_none());

    press(&app, PAGE, "agent-host-switch");
    wait_dialog(&app, Some("agent-host-confirm-dialog"));
    app.click_text("Allow");
    wait_dialog(&app, None);
    app.get("agent-host-empty");
    app.get_text("Host access on: every path asks");

    press(&app, PAGE, "agent-host-browse");
    wait_text(&app, "agent-host-input", &docs);
    press(&app, PAGE, "agent-host-add");
    wait_text(&app, "agent-host-path", &docs);
    app.get_text("read only");
    app.get_text("Host access on: 1 allowed path, others ask");
    wait_tooltip(&app, "agent-settings-toggle", "Agent Settings · Read Only, 1 host path");

    press(&app, PAGE, "agent-host-path-write");
    wait_dialog(&app, Some("agent-host-confirm-dialog"));
    app.click_text("Cancel");
    wait_dialog(&app, None);
    app.get_text("read only");
    assert!(!active(&app, "agent-host-path-write"));
    press(&app, PAGE, "agent-host-path-write");
    wait_dialog(&app, Some("agent-host-confirm-dialog"));
    app.click_text("Allow");
    wait_dialog(&app, None);
    app.get_text("read and write");
    reach(&app, PAGE, "agent-host-path");
    app.screenshot("agent-host.png");
    // Less is given at once.
    press(&app, PAGE, "agent-host-path-write");
    app.get_text("read only");
    wait_dialog(&app, None);

    press(&app, PAGE, "agent-host-remove");
    app.gone("agent-host-path");
    app.get("agent-host-empty");

    // Off needs no question either.
    press(&app, PAGE, "agent-host-switch");
    wait_tooltip(&app, "agent-settings-toggle", "Agent Settings · Read Only");
    app.gone("agent-host-input");
}

/// Allow a folder with writing, then take it off the disk: nothing about it can
/// be stored any more.
#[test]
fn a_mode_that_cannot_be_stored_is_not_shown() {
    let setup = setup(&json!({}));
    let docs = setup.root().join("home/docs");
    fs::create_dir_all(&docs).unwrap();
    let docs = fs::canonicalize(docs).unwrap();
    let app = open(setup.picks(&[docs.display().to_string().as_str()]));
    settings(&app);
    let agree = || {
        wait_dialog(&app, Some("agent-host-confirm-dialog"));
        app.click_text("Allow");
        wait_dialog(&app, None);
    };
    let refused = |write: bool| {
        app.wait("the refusal", || app.find("agent-error")?.text().contains("docs").then_some(()));
        app.wait("the switch to go back", || (active(&app, "agent-host-path-write") == write).then_some(()));
        app.get_text(if write { "read and write" } else { "read only" });
    };
    press(&app, PAGE, "agent-host-switch");
    agree();
    press(&app, PAGE, "agent-host-browse");
    wait_text(&app, "agent-host-input", &docs.display().to_string());
    press(&app, PAGE, "agent-host-add");
    app.get_text("read only");

    fs::remove_dir(&docs).unwrap();
    press(&app, PAGE, "agent-host-path-write");
    agree();
    refused(false);

    fs::create_dir(&docs).unwrap();
    press(&app, PAGE, "agent-host-path-write");
    agree();
    app.get_text("read and write");
    app.gone("agent-error");
    fs::remove_dir(&docs).unwrap();
    // It still may write there, so the switch must not say otherwise.
    press(&app, PAGE, "agent-host-path-write");
    refused(true);
    press(&app, PAGE, "agent-host-path-write");
    refused(true);
}

#[test]
fn a_very_wide_folder_is_warned_about_and_a_private_one_refused() {
    let app = start(json!({}));
    settings(&app);
    press(&app, PAGE, "agent-host-switch");
    wait_dialog(&app, Some("agent-host-confirm-dialog"));
    app.click_text("Allow");
    wait_dialog(&app, None);
    let allow = |path: String| {
        press(&app, PAGE, "agent-host-input");
        app.type_text(&path);
        press(&app, PAGE, "agent-host-add");
    };
    allow(app.root().join("config/cerbo").display().to_string());
    app.wait("the refusal", || app.find("agent-error")?.text().starts_with("Cannot allow").then_some(()));
    assert!(app.find("agent-host-path").is_none());
    allow(app.root().join("home").display().to_string());
    app.wait("the warning", || {
        app.find("agent-host-warning")?.text().contains("covers your whole home folder").then_some(())
    });
    app.get("agent-host-path");
}

/// The person's own MCP servers of OpenCode.
fn with_servers() -> Setup {
    let setup = setup(&json!({}));
    let dir = setup.root().join("config/opencode");
    fs::create_dir_all(&dir).unwrap();
    let servers = json!({ "mcp": {
        "browse": { "type": "local", "command": ["/bin/true"], "enabled": true },
        "mcphub-with-a-rather-long-name-137": { "type": "remote", "url": "http://127.0.0.1:1/mcp", "enabled": true },
        "cerbo-other": { "type": "local", "command": ["/bin/true"], "enabled": true },
    } });
    fs::write(dir.join("opencode.json"), servers.to_string()).unwrap();
    setup
}

#[test]
fn an_mcp_server_is_switched_on_for_the_vault() {
    let app = open(with_servers());
    let file = app.vault().join("mcp.toml");
    settings(&app);
    wait_text(&app, "agent-mcp-summary", "All 2 off");
    app.get_text("OpenCode · stdio");
    app.get("agent-mcp-server-mcphub-with-a-rather-long-name-137");
    assert!(app.find("agent-mcp-server-cerbo-other").is_none());
    assert!(!file.exists());
    press(&app, PAGE, "agent-mcp-server-browse");
    wait_text(&app, "agent-mcp-summary", "1 of 2 on");
    app.get_text("Saved in the vault. New sessions get these.");
    // It has the room of its text, inside the page.
    let ([x, _, w, _], [px, _, pw, _]) = (app.get("agent-mcp-summary").bounds(), app.get(PAGE).bounds());
    assert!(w > 45.0 && x + w <= px + pw, "{w} wide at {x}");
    let written = || fs::read_to_string(&file).unwrap_or_default();
    assert!(written().contains("[servers.browse]") && written().contains("enabled = true"), "{}", written());
    app.screenshot("agent-mcp.png");
    press(&app, PAGE, "agent-mcp-server-browse");
    wait_text(&app, "agent-mcp-summary", "All 2 off");
    assert!(!written().contains("enabled = true"), "{}", written());
}

#[test]
fn a_broken_mcp_file_is_told() {
    let setup = with_servers();
    fs::write(setup.vault_path().join("mcp.toml"), "servers = [137").unwrap();
    let app = open(setup);
    settings(&app);
    app.wait("the error", || app.find("agent-mcp-error")?.text().contains("mcp.toml").then_some(()));
}

#[test]
fn an_mcp_switch_that_cannot_be_stored_goes_back() {
    let app = open(with_servers());
    let file = app.vault().join("mcp.toml");
    settings(&app);
    wait_text(&app, "agent-mcp-summary", "All 2 off");
    let broken = "servers = [137";
    fs::write(&file, broken).unwrap();
    press(&app, PAGE, "agent-mcp-server-browse");
    app.wait("the error", || app.find("agent-mcp-error")?.text().contains("mcp.toml").then_some(()));
    wait_on(&app, "agent-mcp-server-browse", false);
    assert_eq!(app.get("agent-mcp-summary").text(), "All 2 off");
    assert_eq!(fs::read_to_string(&file).unwrap(), broken, "the file is left as it is");
    // Once the file is good again, so is the switch.
    fs::remove_file(&file).unwrap();
    press(&app, PAGE, "agent-mcp-server-browse");
    wait_text(&app, "agent-mcp-summary", "1 of 2 on");
    wait_on(&app, "agent-mcp-server-browse", true);
    app.gone("agent-mcp-error");
}

/// OpenCode, Codex and Antigravity, each the scripted agent and signed in.
fn with_three() -> Setup {
    let setup = setup(&json!({}));
    let fake = fake();
    let fake = fake.display();
    setup.config(
        "agents.toml",
        &format!(
            "[agent]\nsandbox = \"none\"\nopencode = \"{fake}\"\nclaude = \"/nonexistent/claude\"\n\
             codex = \"{fake}\"\nantigravity = \"{fake}\"\nagilo = \"/nonexistent/agilo\"\n"
        ),
    );
    let home = setup.root().join("home");
    fs::create_dir_all(home.join(".codex")).unwrap();
    fs::write(home.join(".codex/auth.json"), "{}").unwrap();
    let token = home.join(".gemini/antigravity-cli");
    fs::create_dir_all(&token).unwrap();
    let login = json!({ "token": { "access_token": "e2e", "token_type": "Bearer", "expiry": "2099-01-01T00:00:00Z" } });
    fs::write(token.join("antigravity-oauth-token"), login.to_string()).unwrap();
    setup
}

#[test]
fn another_agent_starts_at_once_and_is_remembered() {
    let mut app = open(with_three());
    say(&app, "Hello OpenCode");
    wait_reply(&app, "echo:");
    wait_idle(&app);
    for (id, name) in [("codex", "Codex"), ("antigravity", "Antigravity")] {
        settings(&app);
        assert_eq!(texts(&app, "agent-current").len(), 1);
        press(&app, PAGE, &format!("agent-picker-option-{id}"));
        wait_text(&app, "agent-current", name);
        app.click("agent-settings-toggle");
        app.gone("agent-settings");
        app.wait("an empty chat", || all(&app, "agent-message").is_empty().then_some(()));
        say(&app, &format!("Hello {name}"));
        wait_reply(&app, "echo:");
        wait_idle(&app);
    }
    app.click("agent-sessions-toggle");
    app.wait("three sessions", || (sessions(&app).len() == 3).then_some(()));
    let about = texts(&app, "agent-session-about");
    assert!(about[0].starts_with("Antigravity · ") && about[1].starts_with("Codex · "), "{about:?}");
    app.click("agent-sessions-toggle");

    app.key("ctrl+q");
    assert!(app.wait_exit());
    app.reopen(&[]);
    show(&app);
    wait_text(&app, "agent-current", "Antigravity");
}

#[test]
fn an_agent_that_is_not_there_cannot_be_picked() {
    let app = start(json!({}));
    settings(&app);
    wait_active(&app, "agent-picker-option-opencode");
    let rows: Vec<Node> = app
        .tree()
        .into_iter()
        .filter(|n| n.name().starts_with("agent-picker-option-") && n.name().ends_with("-row"))
        .collect();
    assert_eq!(
        rows.iter().map(|r| (r.text(), r.enabled())).collect::<Vec<_>>(),
        [("OpenCode", true), ("Claude Agent", false), ("Agilo", false), ("Codex", false), ("Antigravity", false)]
    );
    assert!(inside(&app, "agent-picker-option-codex-row").contains("Not found"));
}

#[test]
fn the_settings_fit_a_phone() {
    let app = open(with_servers());
    phone(&app);
    settings(&app);
    press(&app, PAGE, "agent-host-switch");
    wait_dialog(&app, Some("agent-host-confirm-dialog"));
    for button in ["Cancel", "Allow"] {
        let [x, y, w, h] = app.get_text(button).bounds();
        assert!(x >= 0.0 && y >= 0.0 && x + w <= 390.0 && y + h <= 640.0, "{button} is out of reach");
    }
    app.screenshot("agent-host-question-phone.png");
    app.click_text("Allow");
    wait_dialog(&app, None);
    for name in [
        "agent-picker-option-opencode-row",
        "agent-permission-auto-row",
        "agent-host-input",
        "agent-host-add",
        "agent-mcp-server-mcphub-with-a-rather-long-name-137",
        "default-model",
        "default-effort",
    ] {
        reach(&app, PAGE, name);
        let [x, _, w, _] = app.get(name).bounds();
        assert!(x >= 0.0 && x + w <= 390.0, "{name} is wider than the screen");
    }
    reach(&app, PAGE, "agent-permission-auto-row");
    app.screenshot("agent-settings-phone.png");
}

#[test]
fn the_settings_are_readable_in_the_dark() {
    let app = open(with_servers().env("ADW_DEBUG_COLOR_SCHEME", "prefer-dark"));
    settings(&app);
    app.get("agent-mcp-server-browse");
    app.screenshot("agent-settings-dark.png");
}
