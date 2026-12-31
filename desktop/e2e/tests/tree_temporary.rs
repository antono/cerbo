//! Temporary objects: what an agent shows without putting it into the vault.
mod agent_kit;
mod tree_support;

use cerbo_core::{page, temporary};
use cerbo_gtk_e2e::*;
use serde_json::json;
use tree_support::*;

/// What an agent does with `page_create` and "temporary", without the agent.
fn add_temporary(app: &App, title: &str) -> String {
    let ctx = temporary::ctx(&app.root().join("cache/cerbo"), VAULT_ID).unwrap();
    let uuid = page::page_create_with_metadata(&ctx, title.into(), None, None).unwrap();
    page::page_write(&ctx, uuid.clone(), format!("# {title}\n\n137 words.\n")).unwrap();
    uuid
}

/// The small vault with temporary notes of these titles in the sidebar.
fn with_temporary(titles: &[&str]) -> (Small, Vec<String>) {
    let small = small();
    let app = &small.app;
    app.wait_state("daemon", &json!("Connected"));
    let made = titles.iter().map(|title| add_temporary(app, title)).collect();
    // Only the daemon tells of temporary objects; any change of the vault
    // makes the app ask it for them.
    cerbo_core::object::object_rename(&ctx(app), &small.beta, "Bravo").unwrap();
    app.wait_state("temporary", &json!(titles.len()));
    (small, made)
}

fn listed(app: &App) -> Vec<String> {
    let tree = app.tree();
    let mut found = Vec::new();
    for (i, node) in tree.iter().enumerate() {
        if node.name().starts_with("temporary-row-") && node.visible() {
            let title = tree[i..].iter().find(|n| n.0["type"] == "GtkLabel").unwrap();
            found.push((node.bounds()[1], title.text().to_owned()));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, title)| title).collect()
}

fn entry(uuid: &str) -> String {
    format!("temporary-row-{uuid}")
}

fn bar_says(app: &App, title: &str) {
    app.wait(title, || app.find("temporary-title").filter(|n| n.text() == title));
}

/// Whether the main area has the background of what is not in the vault.
fn tinted(app: &App) -> bool {
    app.tree().iter().any(|n| n.0["type"] == "AdwToolbarView" && n.has_class("temporary") && n.visible())
}

fn stored(app: &App, uuid: &str) -> std::path::PathBuf {
    temporary::root(&app.root().join("cache/cerbo"), VAULT_ID).join("vault").join(uuid)
}

#[test]
fn what_an_agent_makes_opens_at_once_and_follows_its_edits() {
    let make = json!([[
        { "do": "mcp_call", "tool": "page_create",
          "arguments": { "title": "Q4 report", "content": "# Q4 report\n\nFirst 137.\n", "temporary": true } },
        { "do": "mcp_call", "tool": "database_create", "arguments": { "title": "Costs", "temporary": true } },
        { "do": "text", "text": "Made it" },
    ]]);
    let setup = agent_kit::setup(&json!({ "turns": make }));
    let app = agent_kit::open(setup);
    agent_kit::permit(&app, "auto");
    agent_kit::say(&app, "Report");
    agent_kit::wait_reply(&app, "Made it");
    // The database was made last.
    app.wait_state("mainView", &json!("database"));
    bar_says(&app, "Temporary database");
    app.wait("both in the section", || (listed(&app) == ["Q4 report", "Costs"]).then_some(()));
    assert!(tinted(&app));
    assert!(!rows(&app).iter().any(|r| r == "Q4 report" || r == "Costs"), "they are not in the tree");
    app.screenshot("temporary-database.png");

    let tree = app.tree();
    let note = tree.iter().find_map(|n| n.name().strip_prefix("temporary-row-")).unwrap().to_owned();
    app.click(&entry(&note));
    expect_open(&app, &note);
    bar_says(&app, "Temporary note");
    app.wait("its text", || app.state("text").as_str().is_some_and(|t| t.contains("First 137")).then_some(()));
    app.screenshot("temporary-note.png");
    let edit = json!([[
        { "do": "mcp_call", "tool": "page_update",
          "arguments": { "page": note, "content": "# Q4 report\n\nSecond 137.\n" } },
        { "do": "text", "text": "Changed it" },
    ]]);
    agent_kit::script(app.root(), "opencode", &json!({ "turns": edit }));
    agent_kit::new_session(&app);
    agent_kit::say(&app, "Again");
    agent_kit::wait_reply(&app, "Changed it");
    app.wait("the new text", || app.state("text").as_str().is_some_and(|t| t.contains("Second 137")).then_some(()));
    assert!(object(&app, &note).is_none(), "never in the vault");
}

#[test]
fn a_temporary_note_is_edited_and_saved_to_the_vault() {
    let (Small { app, .. }, made) = with_temporary(&["Answer"]);
    let answer = &made[0];
    app.get("temporary-section");
    expect_rows(&app, &["notes/", "Own", "Alpha", "Bravo", "Index"]);
    app.click(&entry(answer));
    expect_open(&app, answer);
    bar_says(&app, "Temporary note");
    app.get_text("It is not in your vault and is deleted when Cerbo closes.");
    app.key("ctrl+e");
    app.wait_state("mode", &json!("Write"));
    app.key("ctrl+End");
    app.type_text("typed here");
    app.wait("the edit on the disk", || {
        std::fs::read_to_string(stored(&app, answer).join("page.md")).ok().filter(|t| t.contains("typed here"))
    });
    assert!(object(&app, answer).is_none());
    assert!(tinted(&app));
    app.screenshot("temporary-write.png");

    app.click("temporary-save");
    app.gone("temporary-bar");
    app.gone("temporary-section");
    expect_open(&app, answer);
    assert!(!tinted(&app));
    expect_rows(&app, &["notes/", "Own", "Alpha", "Answer", "Bravo", "Index"]);
    let text = std::fs::read_to_string(app.vault().join("vault").join(answer).join("page.md")).unwrap();
    assert!(text.contains("typed here"));
    assert!(!stored(&app, answer).exists());
}

#[test]
fn discarding_asks_and_goes_back_to_what_was_open() {
    let (Small { app, alpha, .. }, made) = with_temporary(&["First", "Second"]);
    app.wait("the oldest first", || (listed(&app) == ["First", "Second"]).then_some(()));
    app.click(&row(&alpha));
    expect_open(&app, &alpha);
    // The menu of a row, by its button and by a right click.
    let more = app.get(&format!("temporary-more-{}", made[0]));
    assert_eq!(more.0["tooltip"], json!("Actions for First"));
    app.click(&format!("temporary-more-{}", made[0]));
    let menu = format!("temporary-more-{}-menu", made[0]);
    assert_eq!(labels(&entries(&app, &menu)), ["Open", "Save to Vault", "Discard…"]);
    app.key("Escape");
    app.gone(&menu);
    app.right_click(&entry(&made[0]));
    app.get("temporary-menu");
    app.click_text("Open");
    expect_open(&app, &made[0]);

    app.click("temporary-discard");
    app.get("discard-temporary-dialog");
    app.get_text("“First” is deleted at once. It was never in your vault, so it cannot be restored.");
    app.screenshot("temporary-discard.png");
    // Enter is Cancel.
    app.key("Return");
    app.gone("discard-temporary-dialog");
    app.settle();
    assert!(stored(&app, &made[0]).exists());
    app.click("temporary-discard");
    app.get("discard-temporary-dialog");
    app.click_text("Discard");
    app.gone("discard-temporary-dialog");
    expect_open(&app, &alpha);
    app.gone("temporary-bar");
    app.wait("the other one", || (listed(&app) == ["Second"]).then_some(()));
    assert!(!stored(&app, &made[0]).exists());
    // One that is not open goes without changing the page.
    app.right_click(&entry(&made[1]));
    app.get("temporary-menu");
    app.click_text("Discard…");
    app.get("discard-temporary-dialog");
    app.click_text("Discard");
    app.gone("temporary-section");
    assert_eq!(app.state("open"), json!(alpha));
}

#[test]
fn nothing_temporary_is_left_after_the_end_and_the_last_page_is_of_the_vault() {
    let (Small { mut app, alpha, .. }, made) = with_temporary(&["Answer"]);
    app.click(&row(&alpha));
    expect_open(&app, &alpha);
    app.click(&entry(&made[0]));
    expect_open(&app, &made[0]);
    app.key("ctrl+q");
    app.get("quit-dialog");
    app.click_text("Quit");
    assert!(app.wait_exit());
    assert!(!stored(&app, &made[0]).exists());
    // As after a crash: the next start clears what is there.
    let left = add_temporary(&app, "Left");
    app.reopen(&[]);
    ready(&app);
    expect_open(&app, &alpha);
    app.wait_state("daemon", &json!("Connected"));
    app.settle();
    assert!(!stored(&app, &left).exists());
    assert_eq!(app.state("temporary"), json!(0));
}

#[test]
fn many_reports_leave_room_for_the_tree_also_on_a_phone() {
    let titles: Vec<String> = (1..=20).map(|i| format!("Report {i:02}")).collect();
    let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
    let (Small { app, .. }, made) = with_temporary(&titles);
    let fits = |app: &App, window: f64| {
        app.wait("a section that is not too high", || {
            let height = app.find("temporary-rows").map(|_| app.get("temporary-section").bounds()[3])?;
            (height > 60.0 && height < window * 0.4 + 60.0).then_some(())
        });
    };
    fits(&app, 760.0);
    app.get(&folder("notes"));
    app.screenshot("temporary-many.png");
    app.as_phone();
    app.wait_state("treeShown", &json!(false));
    app.key("ctrl+\\");
    app.wait_state("treeShown", &json!(true));
    fits(&app, 640.0);
    app.expect_on_screen(&folder("notes"));
    app.expect_on_screen(&entry(&made[0]));
    app.screenshot("temporary-phone-sidebar.png");
    app.click(&entry(&made[0]));
    expect_open(&app, &made[0]);
    app.wait_state("treeShown", &json!(false));
    for name in ["temporary-bar", "temporary-save", "temporary-discard"] {
        app.expect_on_screen(name);
    }
    app.screenshot("temporary-phone.png");
    app.click("temporary-discard");
    app.get("discard-temporary-dialog");
    for text in ["Cancel", "Discard"] {
        let [x, y, w, h] = app.get_text(text).bounds();
        assert!(x >= 0.0 && y >= 0.0 && x + w <= 390.0 && y + h <= 640.0, "{text} is out of reach");
    }
}
