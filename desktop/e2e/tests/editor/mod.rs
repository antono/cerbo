//! What the tests of write mode share.
#![allow(dead_code)]

pub mod outside;

use cerbo_gtk_e2e::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub const PAGE: &str = "page-editor-input";

/// The editor alone, on a copy of the fixture vault, with a page "Trip" of this
/// text open. It has no preview, and nothing asks before a page is left.
pub fn reading(text: &str) -> (App, String) {
    reading_with(text, |_| {})
}

fn reading_with(text: &str, fill: impl FnOnce(&Setup)) -> (App, String) {
    let (setup, uuid) = with_page(text);
    fill(&setup);
    let vault = setup.vault_path();
    let app = setup.program(Program::Example("editor")).arg(vault.display().to_string()).start();
    app.wait("the lists", || (app.state("listsLoaded") == true).then_some(()));
    app.probe("open", json!(uuid));
    app.wait_state("open", &json!(uuid));
    (app, uuid)
}

/// [`writing`] in a vault that got more first.
pub fn writing_with(text: &str, fill: impl FnOnce(&Setup)) -> (App, String) {
    let (app, uuid) = reading_with(text, fill);
    write(&app);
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

/// Wait until something on screen says this, among other words.
pub fn wait_said(app: &App, words: &str) {
    app.wait(words, || said(app, words).then_some(()));
}

pub fn said(app: &App, words: &str) -> bool {
    app.tree().iter().any(|n| n.visible() && n.text().contains(words))
}

pub fn dialog(app: &App) -> Value {
    app.probe("dialog", Value::Null)
}

pub fn wait_dialog(app: &App, name: &str) {
    app.wait(name, || (dialog(app) == name).then_some(()));
    app.settle();
}

/// Wait for the question about an outside change, until it takes keys.
pub fn wait_question(app: &App) {
    wait_dialog(app, "external-change-dialog");
    app.wait("a button with the focus", || {
        app.tree().iter().any(|n| n.0["focus"] == true && n.0["type"] == "GtkButton").then_some(())
    });
}

/// The caret at the end of the third line, which the pages of many tests keep
/// for typing.
pub fn third_line(app: &App) {
    app.key("ctrl+Home");
    app.key("Down");
    app.key("Down");
    app.key("End");
}

/// Write a file as other programs do: whole, under another name first.
pub fn replace_file(path: &Path, text: &str) {
    let new = path.with_extension("new");
    std::fs::write(&new, text).unwrap();
    std::fs::rename(new, path).unwrap();
}

/// The colour of a pixel of a screenshot.
pub fn pixel(shot: &Path, (x, y): (f64, f64)) -> [u8; 3] {
    pixels(shot, [x, y, 1.0, 1.0])[0]
}

/// The colours of a part of a picture.
pub fn pixels(shot: &Path, [x, y, w, h]: [f64; 4]) -> Vec<[u8; 3]> {
    let file = std::io::BufReader::new(std::fs::File::open(shot).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    let line = |y: usize| (x as usize..(x + w) as usize).map(move |x| (y * info.width as usize + x) * 3);
    let points = (y as usize..(y + h) as usize).flat_map(line);
    points.map(|at| [data[at], data[at + 1], data[at + 2]]).collect()
}

/// A picture, its left half blue.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let pixels: Vec<u8> =
        (0..width * height).flat_map(|i| if i % width < width / 2 { [20, 60, 220, 255] } else { [0; 4] }).collect();
    encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
    out
}

/// Put an attachment into a vault.
pub fn attach(vault: &Path, uuid: &str, name: &str, bytes: &[u8]) {
    let folder = vault.join("vault").join(uuid);
    std::fs::create_dir_all(&folder).unwrap();
    let meta = format!(
        "@prefix schema: <https://schema.org/> .\n<cerbo:///{uuid}> a schema:MediaObject ;\n\tschema:name \"{name}\" ;\n\tschema:encodingFormat \"image/png\" .\n"
    );
    std::fs::write(folder.join("meta.ttl"), meta).unwrap();
    std::fs::write(folder.join(name), bytes).unwrap();
}

/// A note of about 137 KB.
pub fn large_page() -> String {
    let line = "Some **bold** text with a [link](https://example.com/137) and `code` in a line of usual length.\n\n";
    let mut text = String::from("# Large\n\n");
    for n in 1.. {
        if text.len() >= 137 * 1024 {
            break;
        }
        text += &format!("## Section {n}\n\n{}- one\n- two\n\n", line.repeat(4));
    }
    text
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
