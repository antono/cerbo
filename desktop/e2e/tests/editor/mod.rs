//! What the tests of write mode share.
#![allow(dead_code)]

use cerbo_gtk_e2e::*;
use serde_json::{Value, json};
use std::path::PathBuf;

pub const PAGE: &str = "page-editor-input";

/// The editor alone, on a copy of the fixture vault, with a page "Trip" of this
/// text open. It has no preview, and nothing asks before a page is left.
pub fn reading(text: &str) -> (App, String) {
    let (setup, uuid) = with_page(text);
    let vault = setup.vault_path();
    let app = setup.program(Program::Example("editor")).arg(vault.display().to_string()).start();
    app.wait("the lists", || (app.state("listsLoaded") == true).then_some(()));
    app.probe("open", json!(uuid));
    app.wait_state("open", &json!(uuid));
    (app, uuid)
}

fn with_page(text: &str) -> (Setup, String) {
    let setup = Setup::new().vault();
    let uuid = add_page(setup.root(), &setup.vault_path(), "Trip", None, text);
    (setup, uuid)
}

/// The whole program with that page open in the preview.
pub fn whole(text: &str) -> (App, String) {
    whole_with(text, |_| {})
}

pub fn whole_with(text: &str, fill: impl FnOnce(&Setup)) -> (App, String) {
    let (setup, uuid) = with_page(text);
    fill(&setup);
    let app = setup.arg(format!("cerbo:///{uuid}")).start();
    app.wait_state("open", &json!(uuid));
    app.wait("the lists", || (app.state("listsLoaded") == true).then_some(()));
    (app, uuid)
}

/// The same in write mode, with the caret back in its place.
pub fn writing(text: &str) -> (App, String) {
    let (app, uuid) = reading(text);
    write(&app);
    (app, uuid)
}

pub fn write(app: &App) {
    app.key("ctrl+e");
    ready(app);
}

/// Wait until the text is on screen, and the caret where it was left.
pub fn ready(app: &App) {
    app.wait_state("mode", &json!("Write"));
    app.get(PAGE);
    app.wait("the caret", || (ed(app)["restoring"] == false).then_some(()));
    app.settle();
}

/// What the editor tells about itself.
pub fn ed(app: &App) -> Value {
    app.probe("editor", json!({}))
}

pub fn at(app: &App, byte: usize) -> Value {
    app.probe("editor", json!({ "at": byte }))
}

pub fn looks(app: &App, byte: usize) -> String {
    at(app, byte)["looks"].to_string()
}

pub fn caret(app: &App) -> usize {
    ed(app)["caret"].as_u64().unwrap() as usize
}

pub fn wait_caret(app: &App, at: usize) {
    app.wait(&format!("the caret at {at}, not {}", caret(app)), || (caret(app) == at).then_some(()));
}

/// The Markdown in the editor.
pub fn text(app: &App) -> String {
    app.get(PAGE).text().to_owned()
}

pub fn wait_text(app: &App, wanted: &str) {
    let last = std::cell::RefCell::new(String::new());
    app.wait("the text", || {
        last.replace(text(app));
        (*last.borrow() == wanted).then_some(())
    });
}

/// The text as it is shown.
pub fn shown(app: &App) -> String {
    ed(app)["shown"].as_str().unwrap().to_owned()
}

/// The vault the program works on: the example makes a copy of its own.
pub fn folder(app: &App) -> PathBuf {
    if app.tree().iter().any(|n| n.name() == "header-sidebar") {
        return app.vault();
    }
    app.probe("folder", Value::Null).as_str().expect("a vault").into()
}

pub fn path(app: &App, uuid: &str) -> PathBuf {
    folder(app).join("vault").join(uuid).join("page.md")
}

pub fn file(app: &App, uuid: &str) -> String {
    std::fs::read_to_string(path(app, uuid)).unwrap()
}

pub fn wait_file(app: &App, uuid: &str, wanted: &str) {
    app.wait(&format!("the file with {wanted:?}"), || (file(app, uuid) == wanted).then_some(()));
}

/// Where the byte is on screen.
pub fn place(app: &App, byte: usize) -> (f64, f64) {
    let [x, y, ..] = app.get(PAGE).bounds();
    let rect = at(app, byte)["rect"].clone();
    let n = |i: usize| rect[i].as_f64().unwrap();
    (x + n(0) + 2.0, y + n(1) + n(3) / 2.0)
}

/// Put the caret at a byte with the mouse.
pub fn click_at(app: &App, byte: usize) {
    app.press_at(1, place(app, byte));
    app.settle();
}

/// Take a picture to look at; the harness says where they go.
pub fn shot(app: &App, name: &str) {
    app.screenshot(&format!("{name}.png"));
}
