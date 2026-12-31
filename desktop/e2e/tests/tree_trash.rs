//! The trash: its button and count, the list, restoring and emptying.
mod tree_support;

use cerbo_core::object::object_delete;
use cerbo_gtk_e2e::*;
use serde_json::json;
use tree_support::*;

/// Alpha and Beta are in the trash, Beta since later.
fn two_deleted(setup: Setup) -> Small {
    let small = small_with(setup, |setup| {
        let ctx = vault_ctx(setup.root(), &setup.vault_path());
        let all = cerbo_core::object::object_list(&ctx).unwrap();
        for title in ["Alpha", "Beta"] {
            object_delete(&ctx, &all.iter().find(|o| o.title == title).unwrap().uuid).unwrap();
        }
    });
    small.app.wait("the count", || small.app.find("trash-count").filter(|n| n.text() == "2"));
    small
}

/// The titles in the trash from top to bottom.
fn listed(app: &App) -> Vec<String> {
    let entries = app.tree().into_iter().filter(|n| n.name().starts_with("trash-entry-") && n.visible());
    let mut found: Vec<(f64, String)> = entries.map(|n| (n.bounds()[1], n.text().to_owned())).collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, title)| title).collect()
}

fn expect_listed(app: &App, titles: &[&str]) {
    app.wait(&format!("{titles:?} in the trash, not {:?}", listed(app)), || (listed(app) == titles).then_some(()));
}

/// Whether the row of this object looks like the open one.
fn marked(app: &App, uuid: &str) -> bool {
    let tree = app.tree();
    let at = tree.iter().position(|n| n.name() == row(uuid) && n.visible()).expect("the row");
    tree[at - 1].0["selected"] == true
}

fn entry_dir(app: &App, uuid: &str) -> std::path::PathBuf {
    let list = cerbo_core::trash::list(&ctx(app)).unwrap();
    let entry = list.as_array().unwrap().iter().find(|e| e["uuid"] == *uuid).unwrap();
    app.vault().join("trash").join(entry["entry"].as_str().unwrap())
}

#[test]
fn the_trash_lists_what_was_deleted_and_gives_it_back() {
    let Small { app, alpha, beta, own } = two_deleted(Setup::new().vault());
    assert_eq!(app.get("trash-button").0["tooltip"], json!("Trash: 2 objects"));
    app.click("trash-button");
    app.wait_state("mainView", &json!("trash"));
    expect_listed(&app, &["Beta", "Alpha"]);
    app.get_text("Note, deleted just now");
    app.screenshot("trash.png");
    app.click(&format!("trash-restore-{alpha}"));
    expect_listed(&app, &["Beta"]);
    expect_rows(&app, &["notes/", "Own", "Alpha", "Index"]);
    assert_eq!(app.state("mainView"), json!("trash"), "it stays open for the next one");
    assert_eq!(app.get("trash-button").0["tooltip"], json!("Trash: 1 object"));
    // What another program deletes appears, the newest first.
    object_delete(&ctx(&app), &alpha).unwrap();
    expect_listed(&app, &["Alpha", "Beta"]);
    // Only what is shown is marked in the sidebar.
    assert!(!marked(&app, TEST_PAGE));
    // The button, Close, and opening something all leave it.
    app.click("trash-button");
    app.wait_state("mainView", &json!("preview"));
    app.wait("the mark of the open page", || marked(&app, TEST_PAGE).then_some(()));
    app.click("trash-button");
    app.click("trash-close");
    app.wait_state("mainView", &json!("preview"));
    app.click("trash-button");
    app.wait_state("mainView", &json!("trash"));
    app.click(&row(&own));
    app.wait_state("mainView", &json!("preview"));
    assert!(object(&app, &beta).is_none());
}

#[test]
fn only_the_newest_copy_comes_back_and_never_over_a_live_object() {
    let Small { app, alpha, .. } = two_deleted(Setup::new().vault());
    // Restored by hand and deleted again: two copies of one object.
    let (first, live) = (entry_dir(&app, &alpha), app.vault().join("vault").join(&alpha));
    copy_dir(&first, &live);
    object_delete(&ctx(&app), &alpha).unwrap();
    app.click("trash-button");
    expect_listed(&app, &["Alpha", "Beta", "Alpha"]);
    let older = app.get_text("Older copy");
    assert_eq!(older.0["tooltip"], json!("Restore brings back the newest copy of an object"));
    // Now it is in the vault again, which Restore must not overwrite.
    copy_dir(&first, &live);
    app.click(&format!("trash-restore-{alpha}"));
    app.wait("the reason", || {
        app.find("trash-error").filter(|n| n.text() == "“Alpha” already exists in the vault; nothing was restored")
    });
    expect_listed(&app, &["Alpha", "Beta", "Alpha"]);
    app.screenshot("trash-refused.png");
}

#[test]
fn emptying_asks_first_and_enter_does_not_empty() {
    let setup = Setup::new().vault();
    let vault = setup.vault_path();
    commit_all(&vault);
    let Small { app, .. } = two_deleted(setup);
    app.click("trash-button");
    expect_listed(&app, &["Beta", "Alpha"]);
    app.click("trash-empty");
    app.get("empty-trash-dialog");
    app.get_text("Empty the Trash?");
    app.wait("the history in the question", || {
        app.tree().into_iter().find(|n| {
            n.visible()
                && n.text().starts_with("2 objects will be removed from the trash for good.")
                && n.text().ends_with("Versions already committed stay in the vault’s history.")
        })
    });
    app.screenshot("trash-question.png");
    app.key("Return");
    app.gone("empty-trash-dialog");
    app.settle();
    expect_listed(&app, &["Beta", "Alpha"]);
    app.click("trash-empty");
    app.get("empty-trash-dialog");
    app.click_text("Empty Trash");
    app.gone("empty-trash-dialog");
    app.get_text("The Trash Is Empty");
    app.gone("trash-count");
    assert_eq!(app.get("trash-button").0["tooltip"], json!("Trash is empty"));
    assert_eq!(cerbo_core::trash::list(&ctx(&app)).unwrap(), json!([]));
    app.screenshot("trash-empty.png");
    app.click("trash-close");
    app.wait_state("mainView", &json!("preview"));
}

#[test]
fn the_trash_on_a_phone_and_in_the_dark() {
    let Small { app, alpha, .. } = two_deleted(Setup::new().vault().env("ADW_DEBUG_COLOR_SCHEME", "prefer-dark"));
    app.as_phone();
    app.wait_state("treeShown", &json!(false));
    app.key("ctrl+\\");
    app.wait_state("treeShown", &json!(true));
    app.expect_on_screen("trash-button");
    app.click("trash-button");
    app.wait_state("treeShown", &json!(false));
    // While it slides out, a press beside it only closes it.
    app.gone("sidebar");
    for name in ["trash-empty", "trash-close", &format!("trash-restore-{alpha}")] {
        app.expect_on_screen(name);
    }
    app.screenshot("trash-phone-dark.png");
    app.click("trash-empty");
    app.get("empty-trash-dialog");
    for text in ["Cancel", "Empty Trash"] {
        let [x, y, w, h] = app.get_text(text).bounds();
        assert!(x >= 0.0 && y >= 0.0 && x + w <= 390.0 && y + h <= 640.0, "{text} is out of reach");
    }
}
