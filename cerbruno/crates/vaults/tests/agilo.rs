//! Setting up Agilo, the agent built into Cerbo.

mod common;

use std::cell::RefCell;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;

use cerbo_core::agilo;
use cerbruno_shell::{Event, Side};
use cerbruno_testkit::{ModelServer, TestHome, Ui, covers};

use common::*;

const KEY: &str = "sk-or-v1-137137137137137137";

/// A home where OpenRouter is a server of this test.
fn home() -> (TestHome, ModelServer) {
    let server = ModelServer::start(KEY);
    let url = server.url();
    let home = TestHome::with_env(&[("CERBO_TEST_OPENROUTER_URL", &url)]);
    (home, server)
}

fn tab(ui: &mut Ui) {
    ui.rt.update(|s, _| {
        s.show_panel(Side::Right, true);
        s.show_tab(Some("agent"));
    });
    ui.frame(0.3);
    assert!(ui.shows("vaults-agilo-tab"));
}

fn settings(ui: &mut Ui) {
    emit(ui, Event::ShowAgentSettings);
    ui.until_said("Agent may");
    ui.frame(0.3);
}

/// A hidden field takes keys only.
fn secret(ui: &mut Ui, field: &str, text: &str) {
    press(ui, field);
    for letter in text.chars() {
        ui.keys(&letter.to_string());
    }
}

fn stored(home: &TestHome) -> agilo::AgiloSettingsView {
    agilo::view(&home.dirs().config_dir).unwrap()
}

/// The stored settings cannot be read until the returned function runs, so
/// that a save is seen while it runs.
fn hold_settings(home: &TestHome) -> impl FnOnce() + use<> {
    let file = agilo::path(&home.dirs().config_dir);
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    let made = Command::new("mkfifo").arg(&file).status();
    assert!(made.unwrap().success());
    move || {
        // This waits for the reader. Who reads again finds a file.
        let mut pipe = OpenOptions::new().write(true).open(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        std::fs::write(&file, &text).unwrap();
        pipe.write_all(text.as_bytes()).unwrap();
    }
}

const SAVED: &str = "Saved. New sessions use these settings.";

#[test]
fn a_pasted_openrouter_key_is_all_it_needs() {
    covers!("agent-81", "agent-84", "agent-85");
    let (home, server) = home();
    let vault = home.vault("notes");
    let page = vault.page("Plan", "one");
    let mut ui = open_page(&home, &vault, &page);
    tab(&mut ui);
    assert!(ui.says("Set up Agilo"));
    assert!(ui.says("Agilo is the agent built into Cerbo."));
    assert!(!ui.says("not signed in"));
    assert!(is_on(&ui, "OpenRouter") && !is_on(&ui, "Other API"));
    let left = |part: &str| ui.look(&format!("vaults-agilo-tab-{part}")).rect[0];
    assert!(left("openrouter") < left("other"), "it comes first");
    assert!(!ui.shows("vaults-agilo-tab-url") && !ui.shows("vaults-agilo-tab-model"));
    assert_eq!(example(&ui, "API key"), "sk-or-…");
    ui.click_key("vaults-agilo-tab-keys");
    ui.until_outside("the page with the keys", |o| {
        o.addresses == ["https://openrouter.ai/keys"]
    });

    ui.click_key("vaults-agilo-tab-save");
    assert!(ui.says("Paste your OpenRouter API key"));
    assert_eq!(server.lists(), 0);

    ui.rt.update(|_, tx| tx.copy(KEY));
    ui.frame(0.0);
    ui.click_key("vaults-agilo-tab-key");
    ui.keys("ctrl+v");
    // The clock stands still, so it did not wait for a pause.
    ui.until_said(SAVED);
    let now = stored(&home);
    assert!(now.configured && now.has_key);
    assert_eq!(now.model, "openrouter/auto");
    assert_eq!(now.base_url, server.url());
    assert_eq!(server.lists(), 1, "it was checked");
    assert!(server.chats().is_empty(), "without a token spent");
    assert!(
        !ui.shows("vaults-agilo-tab-save"),
        "nothing is left to save"
    );
}

#[test]
fn a_typed_key_is_checked_after_a_pause() {
    covers!("agent-85", "agent-84");
    let (home, server) = home();
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault);
    tab(&mut ui);
    secret(&mut ui, "vaults-agilo-tab-key", &KEY[..12]);
    for _ in 0..20 {
        ui.frame(0.1);
    }
    assert!(
        !ui.says("Checking the key…") && server.lists() == 0,
        "too short"
    );
    secret(&mut ui, "vaults-agilo-tab-key", &KEY[12..]);
    ui.frame(0.4);
    ui.frame(0.3);
    assert_eq!(server.lists(), 0, "the person may still type");
    assert!(!ui.says("Checking the key…"));
    ui.frame(0.2);
    ui.until_said(SAVED);
    assert!(stored(&home).has_key);
}

#[test]
fn a_key_is_stored_only_after_the_check() {
    covers!("agent-84");
    // An API that takes its time.
    let api = TcpListener::bind("127.0.0.1:0").unwrap();
    api.set_nonblocking(true).unwrap();
    let url = format!("http://{}/v1", api.local_addr().unwrap());
    let home = TestHome::with_env(&[("CERBO_TEST_OPENROUTER_URL", url.as_str())]);
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault);
    tab(&mut ui);
    secret(&mut ui, "vaults-agilo-tab-key", KEY);
    ui.keys("enter");
    assert!(ui.says("Checking the key…"));
    let request = RefCell::new(None);
    ui.until("the API is asked", |_| {
        let Ok((stream, _)) = api.accept() else {
            return false;
        };
        *request.borrow_mut() = Some(stream);
        true
    });
    for _ in 0..5 {
        ui.frame(0.1);
    }
    assert!(ui.says("Checking the key…") && !ui.says(SAVED));
    assert!(!enabled(&ui, "vaults-agilo-tab-save"));
    assert!(!stored(&home).configured, "nothing is stored yet");

    let mut request = request.take().unwrap();
    let mut head = [0; 1024];
    let length = request.read(&mut head).unwrap();
    let head = String::from_utf8_lossy(&head[..length]);
    assert!(head.starts_with("GET /v1/models "), "it runs no model");
    let answer = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
    request.write_all(answer.as_bytes()).unwrap();
    ui.until_said(SAVED);
    assert!(stored(&home).has_key);
}

#[test]
fn a_refused_key_is_not_stored() {
    covers!("agent-84");
    let (home, server) = home();
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault);
    tab(&mut ui);
    secret(&mut ui, "vaults-agilo-tab-key", "sk-or-wrong");
    ui.keys("enter");
    let why = until_error(&mut ui);
    assert!(!why.is_empty());
    assert!(!stored(&home).configured && !stored(&home).has_key);
    assert_eq!(server.lists(), 1);
    let file = home.dirs().config_dir.join("agilo.toml");
    let text = std::fs::read_to_string(file).unwrap_or_default();
    assert!(!text.contains("sk-or-wrong"));
    assert!(!ui.says("sk-or-wrong"), "the field hides it");
}

#[test]
fn another_api_has_an_address_and_a_model() {
    covers!("agent-82", "agent-86", "agent-84");
    let home = TestHome::new();
    let server = ModelServer::start("sk-137");
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault);
    settings(&mut ui);
    assert!(ui.has("heading", "Agilo"));
    assert!(ui.says("The key is stored on this computer only, readable by you alone. A new key is checked with the API first, without using tokens."));
    // The pair is walked with the arrow keys.
    press(&mut ui, "vaults-agilo-settings-openrouter");
    ui.keys("right");
    assert!(is_on(&ui, "Other API") && !is_on(&ui, "OpenRouter"));
    assert_eq!(
        field(&ui, "vaults-agilo-settings-url"),
        "https://api.openai.com/v1"
    );
    assert_eq!(example(&ui, "Model"), "gpt-4.1-mini");
    assert_eq!(example(&ui, "API key"), "sk-…  (empty for a local server)");

    retype(&mut ui, "vaults-agilo-settings-url", "ftp://example.org");
    press(&mut ui, "vaults-agilo-settings-save");
    assert!(ui.says("The base URL must start with https:// or http://"));
    retype(&mut ui, "vaults-agilo-settings-url", &server.url());
    press(&mut ui, "vaults-agilo-settings-save");
    assert!(ui.says("Enter the model name"));
    assert!(!stored(&home).configured);

    retype(&mut ui, "vaults-agilo-settings-model", "m137");
    secret(&mut ui, "vaults-agilo-settings-key", "sk-137");
    ui.keys("enter");
    ui.until_said(SAVED);
    let now = stored(&home);
    assert_eq!((now.model.as_str(), now.base_url), ("m137", server.url()));
    assert_eq!(server.lists(), 1);

    // The same key is not checked again.
    retype(&mut ui, "vaults-agilo-settings-model", "m1370");
    let release = hold_settings(&home);
    ui.keys("enter");
    ui.frame(0.1);
    assert!(ui.says("Saving…") && !ui.says("Checking the key…"));
    release();
    ui.until_said(SAVED);
    assert_eq!(stored(&home).model, "m1370");
    assert!(stored(&home).has_key, "it is kept");
    assert_eq!(server.lists(), 1);
}

#[test]
fn a_stored_key_is_masked_and_can_go() {
    covers!("agent-83", "agent-86");
    let (home, server) = home();
    let vault = home.vault("notes");
    let config = &home.dirs().config_dir;
    agilo::save(config, &server.url(), "maker/model-137", Some(KEY), false).unwrap();
    let mut ui = open(&home, &vault);
    settings(&mut ui);
    let hint = text_of(&ui, "vaults-agilo-settings-hint");
    assert_eq!(Some(&hint), stored(&home).key_hint.as_ref());
    assert!(!ui.says(KEY) && hint.len() < KEY.len());
    assert!(!ui.shows("vaults-agilo-settings-key"));
    assert!(!ui.shows("vaults-agilo-settings-save"));

    // For another API the key of OpenRouter does not count.
    press(&mut ui, "vaults-agilo-settings-other");
    assert!(!ui.shows("vaults-agilo-settings-hint"));
    assert_eq!(
        example(&ui, "API key"),
        "sk-…  (the stored key is for another API)"
    );
    press(&mut ui, "vaults-agilo-settings-openrouter");

    press(&mut ui, "vaults-agilo-settings-remove");
    assert!(ui.says("Remove the key?"));
    ui.click("button", "Keep");
    assert!(!ui.says("Remove the key?") && stored(&home).has_key);
    press(&mut ui, "vaults-agilo-settings-remove");
    press(&mut ui, "vaults-agilo-settings-remove-yes");
    ui.until_said("Paste an API key from openrouter.ai/keys.");
    assert!(!stored(&home).has_key);
    assert_eq!(stored(&home).model, "maker/model-137", "the rest stays");
    assert_eq!(server.lists(), 0);
}

#[test]
fn a_stored_key_goes_to_no_other_server() {
    let (home, _openrouter) = home();
    let vault = home.vault("notes");
    let config = &home.dirs().config_dir;
    let openrouter = "https://openrouter.ai/api/v1";
    agilo::save(config, openrouter, "m137", Some(KEY), false).unwrap();
    let before = stored(&home);
    let other = ModelServer::start("sk-137");
    let mut ui = open(&home, &vault);
    settings(&mut ui);
    press(&mut ui, "vaults-agilo-settings-other");
    retype(&mut ui, "vaults-agilo-settings-url", &other.url());
    retype(&mut ui, "vaults-agilo-settings-model", "m1370");
    press(&mut ui, "vaults-agilo-settings-save");
    let why = until_error(&mut ui);
    let words = format!("The stored key is for {openrouter}. Enter a key for this API");
    assert!(why.contains(&words), "{why}");
    assert_eq!(stored(&home), before, "nothing is stored");
    assert_eq!(other.lists(), 0);

    // With a key of its own it is stored.
    secret(&mut ui, "vaults-agilo-settings-key", "sk-137");
    ui.keys("enter");
    ui.until_said(SAVED);
    assert_eq!(stored(&home).base_url, other.url());
    assert_eq!(other.lists(), 1);

    // The key of one server is not for the next one either.
    let before = stored(&home);
    let third = ModelServer::start("sk-1370");
    assert!(ui.shows("vaults-agilo-settings-hint"));
    retype(&mut ui, "vaults-agilo-settings-url", &third.url());
    assert!(!ui.shows("vaults-agilo-settings-hint"));
    press(&mut ui, "vaults-agilo-settings-save");
    let why = until_error(&mut ui);
    assert!(why.contains(&other.url()), "{why}");
    assert_eq!(stored(&home), before);
    assert_eq!(third.lists(), 0);
}
