//! The agent settings: permission, files outside the vault and MCP servers.

mod common;

use cerbo_core::agent::{AgentPermission, get_permission};
use cerbruno_shell::Event;
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use serde_json::json;

use common::*;

fn settings(ui: &mut Ui) {
    emit(ui, Event::ShowAgentSettings);
    ui.until_shown("dialog", "Agent settings");
    ui.until_said("Agent may");
    ui.frame(0.3);
}

fn answer_question(ui: &mut Ui, title: &str, button: &str) {
    ui.until_said(title);
    ui.frame(0.3);
    ui.click("button", button);
    ui.frame(0.3);
}

/// Wait until the file says what `done` wants.
fn until_stored(ui: &mut Ui, done: impl Fn() -> bool) {
    for _ in 0..2000 {
        ui.frame(0.0);
        if done() {
            // The dialog reads it back.
            for _ in 0..5 {
                std::thread::sleep(std::time::Duration::from_millis(10));
                ui.frame(0.1);
            }
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("it was never stored");
}

#[test]
fn more_rights_are_asked_about_and_fewer_are_not() {
    covers!("agent-41");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = &vault.entry().id;
    let level = || get_permission(home.dirs(), id);
    let mut ui = open(&home, &vault);
    settings(&mut ui);
    assert!(is_on(&ui, "Read only"), "a new vault");
    for hint in [
        "The agent can read pages but not change them.",
        "The agent asks you before each change.",
        "The agent changes pages, runs commands and uses your tools without asking.",
    ] {
        assert!(ui.says(hint), "{hint}");
    }

    ui.click_key("vaults-agent-may-approve");
    ui.until_said("Let the agent do more?");
    assert!(ui.says("Read only to Ask first. The agent will be able to propose changes to pages. Each change waits for your approval."));
    answer_question(&mut ui, "Let the agent do more?", "Cancel");
    assert!(is_on(&ui, "Read only"));
    assert_eq!(level(), AgentPermission::Read);

    ui.click_key("vaults-agent-may-auto");
    ui.until_said("Read only to Auto. Edits, commands and calls of your own tools (ssh and your MCP servers included) will run without asking. You can review what happened afterwards in the feed.");
    assert_eq!(level(), AgentPermission::Read);
    answer_question(&mut ui, "Let the agent do more?", "Allow");
    until_stored(&mut ui, || level() == AgentPermission::Auto);
    assert!(is_on(&ui, "Auto"));

    // Down again, at once.
    ui.click_key("vaults-agent-may-approve");
    until_stored(&mut ui, || level() == AgentPermission::Approve);
    assert!(!ui.says("Let the agent do more?"));
    assert!(is_on(&ui, "Ask first"));

    // It is of this vault only.
    let other = home.vault("other");
    assert_eq!(
        get_permission(home.dirs(), &other.entry().id),
        AgentPermission::Read
    );
}

fn with_host_access(home: &TestHome, vault: &TestVault) {
    cerbo_core::agent::set_host_enabled(home.dirs(), &vault.entry().id, true).unwrap();
}

#[test]
fn files_outside_the_vault_are_closed_until_allowed() {
    covers!("agent-64");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let is_enabled = || cerbo_core::agent::get_host(home.dirs(), &vault.entry().id).enabled;
    let mut ui = open(&home, &vault);
    settings(&mut ui);
    const SWITCH: &str = "Let the agent use files outside the vault";
    assert!(!is_on(&ui, SWITCH));
    assert!(ui.says("Off: the agent can only reach this vault. Turn it on to let it read, and where you allow it write, files elsewhere."));
    assert!(!ui.shows("vaults-host-folder"));

    press(&mut ui, "vaults-host-switch");
    ui.until_said("Let the agent use files outside the vault?");
    assert!(
        ui.says("Paths on your list open without asking; any other path asks you for each action.")
    );
    assert!(ui.says("keep the list short."));
    answer_question(
        &mut ui,
        "Let the agent use files outside the vault?",
        "Cancel",
    );
    assert!(!is_enabled() && !is_on(&ui, SWITCH));

    press(&mut ui, "vaults-host-switch");
    answer_question(
        &mut ui,
        "Let the agent use files outside the vault?",
        "Allow",
    );
    until_stored(&mut ui, is_enabled);
    assert!(is_on(&ui, SWITCH));
    assert!(ui.says("Host access on: every path asks"));
    assert!(ui.says("No path is open: the agent asks you for every file."));

    press(&mut ui, "vaults-host-switch");
    until_stored(&mut ui, || !is_enabled());
    assert!(!ui.says("Let the agent use files outside the vault?"));
    assert!(ui.says("Off: the agent can only reach this vault."));
}

#[test]
fn folders_are_allowed_one_by_one() {
    covers!("agent-65", "agent-64", "agent-160");
    let home = TestHome::new();
    let vault = home.vault("notes");
    with_host_access(&home, &vault);
    let work = home.path().join("work");
    let shared = home.path().join("shared");
    std::fs::create_dir(&work).unwrap();
    std::fs::create_dir(&shared).unwrap();
    let paths = || host_paths(&home, &vault);
    let mut ui = open(&home, &vault);
    settings(&mut ui);
    assert_eq!(example(&ui, "Folder to allow"), "/path/to/folder");
    assert!(!enabled(&ui, "vaults-host-allow"));

    // Only to read: no question.
    press(&mut ui, "vaults-host-browse");
    let (_, options) = ui.rt.file_dialog().unwrap();
    assert_eq!(options.directory, std::env::home_dir());
    choose(&mut ui, Some(&work));
    assert_eq!(field(&ui, "vaults-host-folder"), work.to_str().unwrap());
    press(&mut ui, "vaults-host-allow");
    until_stored(&mut ui, || paths() == [(work.clone(), false)]);
    assert!(ui.says("Host access on: 1 allowed path, others ask"));
    assert!(ui.says("read only"));

    // To write: that is asked about.
    retype(&mut ui, "vaults-host-folder", shared.to_str().unwrap());
    press(&mut ui, "vaults-host-new-write");
    press(&mut ui, "vaults-host-allow");
    ui.until_said("Let the agent write files?");
    let words = format!(
        "The agent will be able to create and replace files under {} without asking.",
        shared.display()
    );
    assert!(ui.says(&words));
    assert_eq!(paths().len(), 1);
    answer_question(&mut ui, "Let the agent write files?", "Allow");
    until_stored(&mut ui, || paths().contains(&(shared.clone(), true)));
    assert!(ui.says("Host access on: 2 allowed paths, others ask"));
    press(&mut ui, "vaults-host-new-write");

    // A path that is never allowed says why.
    retype(
        &mut ui,
        "vaults-host-folder",
        vault.path().join("nothing").to_str().unwrap(),
    );
    press(&mut ui, "vaults-host-allow");
    let why = until_error(&mut ui);
    assert!(!why.is_empty());
    assert_eq!(paths().len(), 2);

    // A very wide one is taken, with a warning.
    retype(&mut ui, "vaults-host-folder", "/");
    press(&mut ui, "vaults-host-allow");
    for _ in 0..400 {
        if paths().len() == 3 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        ui.frame(0.0);
    }
    let warning = until_error(&mut ui);
    assert!(warning.contains('/'), "{warning}");
}

#[test]
fn an_allowed_folder_has_a_switch_and_a_trash() {
    covers!("agent-66");
    let home = TestHome::new();
    let vault = home.vault("notes");
    with_host_access(&home, &vault);
    let work = home.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let id = &vault.entry().id;
    let work_text = work.to_str().unwrap();
    cerbo_core::agent::add_host_path_checked(home.dirs(), id, work_text, false).unwrap();
    let paths = || host_paths(&home, &vault);
    let mut ui = open(&home, &vault);
    settings(&mut ui);
    let label = format!("Allow writing to {}", work.display());
    assert!(ui.has("listitem", &format!("{}, read only", work.display())));
    let shown = ui.rt.elements().into_iter();
    let mut shown = shown.filter(|e| e.text.as_deref() == Some(work_text) && e.truncate);
    assert_eq!(shown.next().unwrap().help.as_deref(), Some(work_text));
    assert!(!is_on(&ui, &label));

    press(&mut ui, "vaults-host-write-0");
    answer_question(&mut ui, "Let the agent write files?", "Cancel");
    assert_eq!(paths(), [(work.clone(), false)], "a cancel keeps it");
    assert!(!is_on(&ui, &label));
    press(&mut ui, "vaults-host-write-0");
    answer_question(&mut ui, "Let the agent write files?", "Allow");
    until_stored(&mut ui, || paths() == [(work.clone(), true)]);
    assert!(is_on(&ui, &label));
    assert!(ui.has("listitem", &format!("{}, read and write", work.display())));

    // Less, and nothing, at once.
    press(&mut ui, "vaults-host-write-0");
    until_stored(&mut ui, || paths() == [(work.clone(), false)]);
    assert!(!ui.says("Let the agent write files?"));
    ui.click("button", &format!("Stop allowing {}", work.display()));
    until_stored(&mut ui, || paths().is_empty());
    assert!(ui.says("No path is open: the agent asks you for every file."));
}

#[test]
fn mcp_servers_of_this_computer_are_switched_per_vault() {
    covers!("agent-77");
    let home = TestHome::new();
    let vault = home.vault("notes");
    home.opencode_settings(json!({"mcp": {
        "calendar": {"type": "local", "command": ["calendar-137"]},
        "weather": {"type": "remote", "url": "http://127.0.0.1:1/mcp"},
    }}));
    let file = vault.path().join("mcp.toml");
    let stored = || std::fs::read_to_string(&file).unwrap_or_default();
    let mut ui = open(&home, &vault);
    settings(&mut ui);
    assert!(ui.says("All 2 off"));
    assert!(ui.says("OpenCode · "));
    assert!(ui.says("Kept in the vault’s mcp.toml. New sessions get the ones that are on."));
    assert!(!is_on(&ui, "Give the agent calendar"));

    press(&mut ui, "vaults-mcp-switch-calendar");
    until_stored(&mut ui, || stored().contains("calendar"));
    assert!(is_on(&ui, "Give the agent calendar"));
    assert!(!is_on(&ui, "Give the agent weather"));
    assert!(ui.says("1 of 2 on"));
    assert!(ui.says("Saved in the vault. New sessions get these."));
    let on = stored();

    press(&mut ui, "vaults-mcp-switch-calendar");
    until_stored(&mut ui, || stored() != on);
    assert!(!is_on(&ui, "Give the agent calendar"));
    assert!(ui.says("All 2 off"));
}

#[test]
fn without_mcp_servers_it_says_so() {
    covers!("agent-77");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault);
    settings(&mut ui);
    assert!(ui.says("None in this computer’s setup"));
}
