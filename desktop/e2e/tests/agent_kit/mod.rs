//! What the tests of the agent panel share: the whole app with an own daemon,
//! whose OpenCode is the scripted agent.
#![allow(dead_code)]

use cerbo_gtk_e2e::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The scripted agent, built beside the daemon.
pub fn fake() -> PathBuf {
    let daemon = PathBuf::from(std::env::var_os("CERBOID_BIN").expect("CERBOID_BIN (desktop/test.sh sets it)"));
    daemon.with_file_name("fake-acp-agent")
}

/// What the agent `name` does in the sessions that start from now on.
pub fn script(root: &Path, name: &str, script: &Value) {
    let home = root.join("data/cerbo/agents").join(name).join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("fake-acp-script.json"), script.to_string()).unwrap();
}

/// The fixture vault, with OpenCode as the scripted agent.
pub fn setup(what: &Value) -> Setup {
    let setup = Setup::new().vault();
    let fake = fake();
    setup.config(
        "agents.toml",
        &format!(
            "[agent]\nsandbox = \"none\"\nopencode = \"{}\"\nclaude = \"/nonexistent/claude\"\n\
             codex = \"/nonexistent/codex\"\nantigravity = \"/nonexistent/agy\"\nagilo = \"/nonexistent/agilo\"\n",
            fake.display()
        ),
    );
    let login = setup.root().join("data/opencode");
    std::fs::create_dir_all(&login).unwrap();
    std::fs::write(login.join("auth.json"), "{}").unwrap();
    script(setup.root(), "opencode", what);
    setup
}

/// Start, show the panel and wait for the agent.
pub fn open(setup: Setup) -> App {
    let app = setup.start();
    app.wait_state("open", &json!(TEST_PAGE));
    show(&app);
    app.wait("the agent to be ready", || app.find("agent-composer"));
    app
}

pub fn start(what: Value) -> App {
    open(setup(&what))
}

/// The page the tests of this area work on; `turns` gets its uuid.
pub const VENDORS: &str = "# Vendors\n\nAlpha costs 100.\n\nBeta costs less.\n";

/// [`start`] with the page "Vendors" open.
pub fn start_at_vendors(turns: impl FnOnce(&str) -> Value) -> (App, String) {
    let setup = setup(&json!({}));
    let page = add_page(setup.root(), &setup.vault_path(), "Vendors", None, VENDORS);
    script(setup.root(), "opencode", &turns(&page));
    let app = setup.arg(format!("cerbo:///{page}")).start();
    app.wait_state("open", &json!(page));
    show(&app);
    app.get("agent-composer");
    (app, page)
}

/// Bring the tab to the front.
pub fn show(app: &App) {
    if app.find("right-tab-agent").is_none() {
        app.click("header-right-panel");
    }
    app.click("right-tab-agent");
    app.get("area-agent-agent");
}

/// Type a message and send it with Enter.
pub fn say(app: &App, text: &str) {
    write(app, text);
    app.key("Return");
}

pub fn write(app: &App, text: &str) {
    app.click("agent-input");
    app.type_text(text);
}

pub fn all(app: &App, name: &str) -> Vec<Node> {
    app.tree().into_iter().filter(|n| n.name() == name && n.visible()).collect()
}

pub fn texts(app: &App, name: &str) -> Vec<String> {
    all(app, name).iter().map(|n| n.text().trim().to_owned()).collect()
}

pub fn wait_texts(app: &App, name: &str, wanted: &[&str]) {
    app.wait(&format!("{name} = {wanted:?}, not {:?}", texts(app, name)), || {
        (texts(app, name) == wanted).then_some(())
    });
}

/// Every text of the replies together.
pub fn replies(app: &App) -> String {
    texts(app, "agent-message-text").join("\n")
}

pub fn wait_reply(app: &App, part: &str) {
    app.wait(&format!("“{part}” in the chat"), || replies(app).contains(part).then_some(()));
}

/// Until the turn is over.
pub fn wait_idle(app: &App) {
    app.gone("agent-cancel");
}

pub fn answer(app: &App, ok: bool) {
    app.click(if ok { "agent-approve" } else { "agent-reject" });
}

/// Leave what was there and begin with an empty chat.
pub fn new_session(app: &App) {
    app.click("agent-new-session");
    app.wait("an empty chat", || {
        (all(app, "agent-message").is_empty() && app.find("agent-feed-empty").is_some()).then_some(())
    });
}

/// The sessions in the list, from the top.
pub fn sessions(app: &App) -> Vec<Node> {
    app.tree().into_iter().filter(|n| n.name().starts_with("agent-session-item-") && n.visible()).collect()
}

pub fn settings(app: &App) {
    if app.find("agent-settings").is_none() {
        app.click("agent-settings-toggle");
        app.get("agent-settings");
        app.settle();
    }
}

/// Scroll a widget of the settings into view and press it.
pub fn press(app: &App, page: &str, name: &str) {
    reach(app, page, name);
    app.click(name);
}

/// Scroll until the middle of a widget is on the screen, wherever it is in
/// `page`.
pub fn reach(app: &App, page: &str, name: &str) {
    app.get(name);
    for _ in 0..60 {
        let area = app.get(page).bounds();
        let (_, y) = app.get(name).center();
        let bottom = (area[1] + area[3]).min(app.find("agent-composer").map_or(f64::MAX, |c| c.bounds()[1]));
        if y > area[1] + 20.0 && y < bottom - 20.0 {
            app.settle();
            return;
        }
        app.wheel(page, if y > area[1] + 20.0 { 1 } else { -1 });
        app.settle();
    }
    panic!("{name} cannot be scrolled into view");
}

/// Set what the agent may do, and say yes to the question if one comes.
pub fn permit(app: &App, level: &str) {
    settings(app);
    let row = format!("agent-permission-{level}");
    let before = app.get(&row).0["active"] == true;
    press(app, "agent-settings", &row);
    if level != "read" && !before {
        wait_dialog(app, Some("agent-permission-confirm-dialog"));
        app.click_text("Allow");
        wait_dialog(app, None);
    }
    app.wait("the permission", || (app.get(&row).0["active"] == true).then_some(()));
    app.click("agent-settings-toggle");
    app.gone("agent-settings");
}

pub fn page_file(app: &App, uuid: &str) -> String {
    std::fs::read_to_string(app.vault().join("vault").join(uuid).join("page.md")).unwrap_or_default()
}

/// Open the panel over a narrow window.
pub fn phone(app: &App) {
    app.as_phone();
    app.wait_state("width", &json!("Narrow"));
    app.wait_state("rightShown", &json!(false));
    app.click("header-right-panel");
    app.get("area-agent-agent");
    app.expect_on_screen("agent-composer");
}

/// The middle of `text` in the text view `widget`, once it rests there.
pub fn place_of(app: &App, widget: &str, text: &str) -> (f64, f64) {
    let [x, y, w, h] = box_of(app, widget, text);
    (x + w / 2.0, y + h / 2.0)
}

/// `x, y, width, height` of `text` in the text view `widget`, once it rests.
pub fn box_of(app: &App, widget: &str, text: &str) -> [f64; 4] {
    let read = || {
        let place = app.probe("text.place", json!({ "widget": widget, "text": text }));
        place.as_array().map(|p| std::array::from_fn::<f64, 4, _>(|i| p[i].as_f64().unwrap()))
    };
    app.wait(&format!("“{text}” to rest in {widget}"), || {
        let before = read()?;
        app.settle();
        (read() == Some(before)).then_some(before)
    })
}

/// Select `text` in the text view `widget` with the mouse.
pub fn select(app: &App, widget: &str, text: &str) {
    let [x, y, w, h] = box_of(app, widget, text);
    app.drag((x + 1.0, y + h / 2.0), (x + w - 1.0, y + h / 2.0));
    app.settle();
}

/// Go on once the front dialog is `name`, or none for `None`.
pub fn wait_dialog(app: &App, name: Option<&str>) {
    app.wait(&format!("the dialog {name:?}"), || (app.probe("dialog", Value::Null).as_str() == name).then_some(()));
    if let Some(name) = name {
        // It is in front before the first step of its opening shows its content.
        let below = format!("/{name}/");
        let is_in = |n: &Node| n.0["type"] == "GtkButton" && n.0["path"].as_str().is_some_and(|p| p.contains(&below));
        let button = || app.tree().iter().find(|n| n.visible() && is_in(n)).map(Node::bounds);
        app.wait(&format!("the content of {name}"), || {
            let before = button()?;
            app.settle();
            (button() == Some(before)).then_some(())
        });
    }
    app.settle();
}

/// Click the one at `index` of the widgets with this name, once it rests.
pub fn press_nth(app: &App, name: &str, index: usize) {
    let at = app.wait(&format!("{name} {index} to rest"), || {
        let before = all(app, name).get(index)?.bounds();
        app.settle();
        let now = all(app, name).get(index)?.clone();
        (now.enabled() && now.bounds() == before).then(|| now.center())
    });
    app.press_at(1, at);
}

/// The texts below a widget, in one string.
pub fn inside(app: &App, name: &str) -> String {
    let (own, below) = (format!("/{name}"), format!("/{name}/"));
    let is_in = |n: &Node| n.0["path"].as_str().is_some_and(|p| p.ends_with(&own) || p.contains(&below));
    app.tree().iter().filter(|n| n.visible() && is_in(n)).map(Node::text).collect::<Vec<_>>().join("\n")
}

/// Whether the switch in the row `name` is on.
pub fn is_on(app: &App, name: &str) -> bool {
    let below = format!("/{name}/");
    app.wait(&format!("the switch of {name}"), || {
        let switch = |n: &Node| n.0["type"] == "GtkSwitch" && n.0["path"].as_str().is_some_and(|p| p.contains(&below));
        app.tree().iter().find(|n| switch(n)).map(|n| n.0["active"] == true)
    })
}

pub fn wait_on(app: &App, name: &str, on: bool) {
    app.wait(&format!("{name} on = {on}"), || (is_on(app, name) == on).then_some(()));
}

pub fn wait_text(app: &App, name: &str, wanted: &str) {
    app.wait(&format!("{name} = {wanted:?}"), || (app.find(name)?.text() == wanted).then_some(()));
}

pub fn wait_tooltip(app: &App, name: &str, wanted: &str) {
    app.wait(&format!("{name} with the tooltip {wanted:?}"), || {
        all(app, name).iter().any(|n| n.0["tooltip"] == wanted).then_some(())
    });
}

/// Every text the agent said, whole, as the daemon stored it: what the `echo`
/// step answers is the prompt the agent got.
pub fn stored(app: &App) -> Vec<String> {
    fn files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => files(&path, out),
                Ok(_) if path.extension().is_some_and(|e| e == "jsonl") => out.push(path),
                _ => {}
            }
        }
    }
    fn echoes(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::String(s) if s.starts_with("echo: ") => out.push(s.clone()),
            Value::Array(all) => all.iter().for_each(|v| echoes(v, out)),
            Value::Object(all) => all.values().for_each(|v| echoes(v, out)),
            _ => {}
        }
    }
    let (mut logs, mut out) = (Vec::new(), Vec::new());
    for dir in ["cache", "data", "state"] {
        files(&app.root().join(dir), &mut logs);
    }
    for log in logs {
        let text = std::fs::read_to_string(log).unwrap_or_default();
        text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).for_each(|v| echoes(&v, &mut out));
    }
    out
}

/// The prompt that has `part` in it, once the agent got it.
pub fn wait_prompt(app: &App, part: &str) -> String {
    app.wait(&format!("a prompt with {part:?}"), || stored(app).into_iter().find(|t| t.contains(part)))
}

pub fn png(size: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, size, size);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let pixels: Vec<u8> = (0..size * size).flat_map(|_| [20, 60, 220]).collect();
    encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
    out
}
