//! What the tests of the sidebar share.
#![allow(dead_code)]

use cerbo_gtk_e2e::*;
use serde_json::json;

/// A vault with the notes Alpha and Beta at the root, Own in `notes`, and the
/// page Index of the fixture.
pub struct Small {
    pub app: App,
    pub alpha: String,
    pub beta: String,
    pub own: String,
}

pub fn small() -> Small {
    small_with(Setup::new().vault(), |_| {})
}

/// [`small`] with more in it before the app starts.
pub fn small_with(setup: Setup, more: impl FnOnce(&Setup)) -> Small {
    let add = |title: &str, folder| {
        add_page(setup.root(), &setup.vault_path(), title, folder, &format!("# {title}\n\nText of {title}.\n"))
    };
    let (alpha, beta, own) = (add("Alpha", None), add("Beta", None), add("Own", Some("notes")));
    more(&setup);
    let app = setup.start();
    ready(&app);
    Small { app, alpha, beta, own }
}

pub fn ready(app: &App) {
    app.wait("the lists", || (app.state("listsLoaded") == true).then_some(()));
    app.wait("an open page", || app.state("open").is_string().then_some(()));
    app.wait("the rows", || (!rows(app).is_empty()).then_some(()));
}

pub fn row(uuid: &str) -> String {
    format!("tree-row-{uuid}")
}

pub fn folder(path: &str) -> String {
    format!("tree-folder-{path}")
}

/// The rows from top to bottom: folders by their path with a slash, the others
/// by their title.
pub fn rows(app: &App) -> Vec<String> {
    let mut found: Vec<(f64, String)> = Vec::new();
    let mut row: Option<f64> = None;
    for node in app.tree() {
        let name = node.name();
        if let Some(path) = name.strip_prefix("tree-folder-") {
            if node.visible() {
                let label = if path.starts_with('~') { None } else { Some(format!("{path}/")) };
                match label {
                    Some(label) => found.push((node.bounds()[1], label)),
                    None => row = Some(node.bounds()[1]),
                }
            }
        } else if name.starts_with("tree-row-") && name.len() > 30 || name.starts_with("tree-node-") {
            row = node.visible().then(|| node.bounds()[1]);
        } else if node.0["type"] == "GtkLabel"
            && let Some(y) = row.take()
        {
            found.push((y, node.text().to_owned()));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, label)| label).collect()
}

pub fn expect_rows(app: &App, expected: &[&str]) {
    let mut last = Vec::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        last = rows(app);
        if last == expected {
            return;
        }
        app.settle();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the rows are {last:?}, expected {expected:?}\n{}", app.log());
}

/// The name of the row that has the keyboard.
pub fn focused(app: &App) -> Option<String> {
    let tree = app.tree();
    let item = tree.iter().position(|n| n.0["focus"] == true)?;
    tree[item..].iter().take(2).map(Node::name).find(|n| n.starts_with("tree-")).map(str::to_owned)
}

pub fn expect_focus(app: &App, name: &str) {
    let mut last = None;
    for _ in 0..200 {
        last = focused(app);
        if last.as_deref() == Some(name) {
            return;
        }
        app.settle();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the focus is on {last:?}, not {name}");
}

/// A point in the row at this part of its height.
pub fn at(app: &App, name: &str, part: f64) -> (f64, f64) {
    let [x, y, _, h] = app.get(name).bounds();
    (x + 40.0, y + h * part)
}

pub fn expect_open(app: &App, uuid: &str) {
    app.wait_state("open", &json!(uuid));
}

/// The menu entry of the row or button.
pub fn choose(app: &App, row: &str, entry: &str) {
    app.right_click(row);
    app.click_text(entry);
}

/// What `ui.toml` holds, once it holds `text`.
pub fn expect_settings(app: &App, text: &str) {
    let file = app.root().join("config/cerbo/ui.toml");
    app.wait(&format!("{text} in ui.toml"), || {
        std::fs::read_to_string(&file).unwrap_or_default().contains(text).then_some(())
    });
}

/// Wait until the field of this name has the keyboard, then type.
pub fn type_in(app: &App, field: &str, text: &str) {
    in_field(app, field);
    app.type_text(text);
}

pub fn in_field(app: &App, field: &str) {
    app.wait(&format!("the keyboard in {field}"), || {
        let tree = app.tree();
        let at = tree.iter().position(|n| n.name() == field && n.visible())?;
        tree[at..].iter().take(16).any(|n| n.0["focus"] == true).then_some(())
    });
    // All of the text is selected just after that.
    app.settle();
}

/// `ui.toml` as the app left it.
pub fn saved(app: &App) -> String {
    std::fs::read_to_string(app.root().join("config/cerbo/ui.toml")).unwrap()
}
