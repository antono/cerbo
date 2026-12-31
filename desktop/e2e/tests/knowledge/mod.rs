//! What the tests of the knowledge area share.
#![allow(dead_code)]
use cerbo_core::memory::{MemoryInput, memory_write};
use cerbo_core::semantic::{IndexLocation, IndexLock};
use cerbo_core::view::{ViewNode, view_create};
pub use cerbo_gtk_e2e::*;
pub use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};

/// The fixture vault with the page `Index`.
pub fn setup() -> Setup {
    let setup = Setup::new().vault();
    if std::env::var_os("KNOWLEDGE_ALONE").is_some() {
        let vault = setup.vault_path().display().to_string();
        return setup.program(Program::Example("knowledge")).arg(vault);
    }
    setup
}

pub fn page(setup: &Setup, title: &str, text: &str) -> String {
    add_page(setup.root(), &setup.vault_path(), title, None, text)
}

pub fn memory(setup: &Setup, title: &str, body: &str) -> String {
    let ctx = vault_ctx(setup.root(), &setup.vault_path());
    let input = MemoryInput {
        uuid: None,
        title: title.into(),
        description: "What the test remembers".into(),
        kind: "project".into(),
        body: body.into(),
    };
    memory_write(&ctx, &input).unwrap()
}

pub fn database(setup: &Setup, title: &str) -> String {
    let ctx = vault_ctx(setup.root(), &setup.vault_path());
    cerbo_core::database_edit::database_create(&ctx, title, None).unwrap()
}

pub fn view(setup: &Setup, title: &str, pages: &[&str]) -> String {
    let ctx = vault_ctx(setup.root(), &setup.vault_path());
    let nodes: Vec<_> = pages.iter().map(|uuid| ViewNode::Object { uuid: (*uuid).into() }).collect();
    view_create(&ctx, title, &nodes, &|_| Ok(Vec::new())).unwrap()
}

pub fn attachment(setup: &Setup, name: &str, bytes: &[u8]) -> String {
    let ctx = vault_ctx(setup.root(), &setup.vault_path());
    cerbo_core::object::attachment_add_bytes(&ctx, name, bytes).unwrap()
}

/// Hold the index as another program does, until the answer is dropped.
pub fn hold_index(root: &Path, vault: &Path) -> IndexLock {
    let place = IndexLocation::for_vault(&root.join("cache/cerbo"), vault).unwrap();
    std::fs::create_dir_all(&place.dir).unwrap();
    IndexLock::acquire(&place.lock_path(), Duration::from_secs(20)).unwrap()
}

/// [`App::wait`] for what comes only after the app waited for the index: five
/// seconds for each question before it.
pub fn wait_long<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(it) = ready() {
            return it;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The widget's text, as soon as it contains this.
pub fn wait_long_text(app: &App, name: &str, part: &str) -> String {
    wait_long(&format!("{part:?} in {name}"), || {
        app.find(name).map(|n| n.text().to_owned()).filter(|t| t.contains(part))
    })
}

/// The shown texts inside a widget, parents first.
pub fn texts_in(app: &App, name: &str) -> Vec<String> {
    let inside = format!("/{name}/");
    let shown = |n: &Node| n.visible() && !n.text().is_empty() && n.0["path"].as_str().unwrap_or("").contains(&inside);
    app.tree().iter().filter(|n| shown(n)).map(|n| n.text().to_owned()).collect()
}

/// Open the Links tab with its hotkey.
pub fn show_links(app: &App) {
    app.key("ctrl+alt+2");
    app.wait_state("panel", &json!("links"));
    app.wait_state("rightShown", &json!(true));
    app.get("backlinks-section");
}

/// Wait for the app to know the vault's objects.
pub fn ready(app: &App) {
    app.wait_state("listsLoaded", &json!(true));
}

pub fn wait_dialog(app: &App, name: Option<&str>) {
    app.wait(&format!("the dialog {name:?}"), || (app.probe("dialog", Value::Null) == json!(name)).then_some(()));
}

pub fn has_focus(app: &App, name: &str) -> bool {
    // An entry gives the focus to the text inside it.
    app.tree().iter().any(|n| n.0["focus"] == true && n.0["path"].as_str().unwrap_or("").contains(&format!("/{name}")))
}

pub fn wait_focus(app: &App, name: &str) {
    app.wait(&format!("the focus on {name}"), || has_focus(app, name).then_some(()));
}

pub fn wait_text(app: &App, name: &str, text: &str) {
    app.wait(&format!("{name} to say {text:?}"), || app.find(name).is_some_and(|n| n.text() == text).then_some(()));
}

/// The labels whose names start so, from top to bottom.
pub fn column(app: &App, start: &str) -> Vec<String> {
    let mut found: Vec<Node> = app.tree().into_iter().filter(|n| n.visible() && n.name().starts_with(start)).collect();
    found.sort_by(|a, b| a.bounds()[1].total_cmp(&b.bounds()[1]));
    found.iter().map(|n| n.text().to_owned()).collect()
}

/// Turn search by meaning on in the Links tab, which is shown.
pub fn enable_meaning(app: &App) {
    app.click("similar-enable");
    app.gone("similar-enable");
    app.gone("similar-progress");
}

/// Let animations end before a picture.
pub fn picture(app: &App, file: &str) {
    std::thread::sleep(Duration::from_millis(400));
    app.screenshot(file);
}

pub const STYLES: [(&str, &str); 2] = [("light", "prefer-light"), ("dark", "prefer-dark")];
