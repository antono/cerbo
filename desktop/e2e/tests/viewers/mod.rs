//! What the tests of the viewers share: their vaults and how to open them.
#![allow(dead_code)]

use cerbo_core::CerboContext;
use cerbo_gtk_e2e::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const PREFIXES: &str = "@prefix schema: <https://schema.org/> .\n@prefix cerbo: <cerbo://system/ontology/> .\n";

/// Write an object folder as a vault has it.
pub fn object(vault: &Path, uuid: &str, meta: &str, files: &[(&str, &str)]) {
    let dir = vault.join("vault").join(uuid);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("meta.ttl"), format!("{PREFIXES}<cerbo:///{uuid}> {meta} .\n")).unwrap();
    for (name, text) in files {
        let file = dir.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
}

pub fn note(vault: &Path, uuid: &str, title: &str, text: &str) {
    let meta = format!(
        "a schema:NoteDigitalDocument ;\n\tschema:name \"{title}\" ;\n\tcerbo:slug \"{}\"",
        title.to_lowercase().replace(' ', "-")
    );
    object(vault, uuid, &meta, &[("page.md", text)]);
}

/// The viewers alone, on a copy of the fixture vault, with `uuid` open.
pub fn alone(fill: fn(&Path), uuid: &str) -> App {
    alone_with(Setup::new().vault(), fill, uuid)
}

pub fn alone_with(setup: Setup, fill: fn(&Path), uuid: &str) -> App {
    let vault = setup.vault_path();
    fill(&vault);
    let app = setup.program(Program::Example("viewers")).arg(vault.display().to_string()).start();
    app.wait("the lists", || (app.state("listsLoaded") == true).then_some(()));
    app.probe("open", json!(uuid));
    app.wait_state("open", &json!(uuid));
    app
}

/// The whole program with `uuid` open.
pub fn whole(fill: fn(&Path), uuid: &str) -> App {
    whole_with(Setup::new().vault(), fill, uuid)
}

pub fn whole_with(setup: Setup, fill: fn(&Path), uuid: &str) -> App {
    fill(&setup.vault_path());
    let app = setup.arg(format!("cerbo:///{uuid}")).start();
    app.wait_state("open", &json!(uuid));
    app
}

/// The vault the program works on: the example makes a copy of its own.
pub fn folder(app: &App) -> PathBuf {
    let own = app.root().join("app.log");
    debug_assert!(own.exists());
    match app.tree().iter().any(|n| n.name() == "header-sidebar") {
        true => app.vault(),
        false => match app.probe("folder", Value::Null) {
            Value::String(path) => path.into(),
            other => panic!("no vault: {other}"),
        },
    }
}

/// To read and change the vault as another program does.
pub fn ctx(app: &App) -> CerboContext {
    vault_ctx(app.root(), &folder(app))
}

pub fn write_mode(app: &App) {
    app.key("ctrl+e");
    app.wait_state("mode", &json!("Write"));
}

/// Wait until what is typed goes into this field: a dialog gives the focus to
/// its field a moment after it is on screen.
pub fn focused(app: &App, name: &str) {
    let inside = |n: &Node| {
        let path = n.0["path"].as_str().unwrap_or("");
        n.0["focus"] == true && (path.ends_with(&format!("/{name}")) || path.contains(&format!("/{name}/")))
    };
    app.wait(&format!("the focus on {name}"), || app.tree().iter().any(inside).then_some(()));
}

/// Where the first element of the canvas's page that matches is on screen.
pub fn in_page(app: &App, selector: &str) -> (f64, f64) {
    let page = app.get("canvas-page").bounds();
    let find = format!(
        "const r = document.querySelector({})?.getBoundingClientRect();
        return r && [(r.left + r.width / 2) / innerWidth, (r.top + r.height / 2) / innerHeight];",
        json!(selector)
    );
    app.wait(selector, || {
        let at = app.probe("canvas.page", json!(find));
        Some((page[0] + at[0].as_f64()? * page[2], page[1] + at[1].as_f64()? * page[3]))
    })
}

pub fn near(a: f64, b: f64, by: f64) -> bool {
    (a - b).abs() <= by
}

/// All text shown inside a widget, which itself may have none.
pub fn text_in(app: &App, name: &str) -> String {
    let [x, y, w, h] = app.get(name).bounds();
    let inside = |n: &Node| {
        let (cx, cy) = n.center();
        n.visible() && !n.text().is_empty() && cx >= x && cx <= x + w && cy >= y && cy <= y + h
    };
    let mut texts: Vec<String> = Vec::new();
    for text in app.tree().iter().filter(|n| inside(n)).map(|n| n.text().to_owned()) {
        // A button says what its label says.
        if texts.last() != Some(&text) {
            texts.push(text);
        }
    }
    texts.join(" ")
}

pub fn shows(app: &App, name: &str, text: &str) {
    app.wait(&format!("{name} to show {text:?}"), || text_in(app, name).contains(text).then_some(()));
}

/// Click a switch and wait until it has turned: GTK moves its knob first and
/// only then changes its value, so a button pressed at once sends the old one.
pub fn turn(app: &App, name: &str, on: bool) {
    app.click(name);
    let inside = format!("/{name}/");
    app.wait(&format!("{name} to be {}", if on { "on" } else { "off" }), || {
        let knob = |n: &Node| n.0["type"] == "GtkSwitch" && n.0["path"].as_str().is_some_and(|p| p.contains(&inside));
        app.tree().iter().find(|n| knob(n)).filter(|n| n.0["active"] == on).map(|_| ())
    });
}

/// Turn the wheel until the widget is in the visible part of what scrolls it.
pub fn reveal(app: &App, name: &str) {
    app.wait(&format!("{name} to be scrolled into view"), || {
        app.settle();
        let node = app.find(name)?;
        let path = node.0["path"].as_str()?.to_owned();
        let above = |n: &Node| {
            let at = n.0["path"].as_str().unwrap_or("-");
            n.0["type"] == "GtkScrolledWindow" && path.starts_with(&format!("{at}/"))
        };
        let scroll = app.tree().into_iter().filter(above).next_back()?;
        let ([_, y, _, h], [_, top, _, height]) = (node.bounds(), scroll.bounds());
        if y >= top && y + h <= top + height {
            return Some(());
        }
        let (x, middle) = scroll.center();
        app.move_to(x, middle);
        let button = if y < top { 4 } else { 5 };
        app.button(button, true);
        app.button(button, false);
        None
    });
}
