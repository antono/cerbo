//! The end: temporary objects, the commit, the question.
use cerbo_core::{page, temporary};
use cerbo_gtk_e2e::*;
use serde_json::json;
use std::path::PathBuf;

const OTHER: &str = "00000000-0000-4000-8000-000000000138";

/// What an agent does with `page_create` and "temporary".
fn add_temporary(app: &App, vault: &str, title: &str) -> String {
    let ctx = temporary::ctx(&app.root().join("cache/cerbo"), vault).unwrap();
    let uuid = page::page_create_with_metadata(&ctx, title.into(), None, None).unwrap();
    page::page_write(&ctx, uuid.clone(), format!("# {title}\n\n137\n")).unwrap();
    uuid
}

fn connected(app: &App) {
    // The state in `AppState` is the agent area's; the probe needs none.
    let lock = app.root().join("run/cerbo/cerboid.sock");
    app.wait("the daemon", || lock.exists().then_some(()));
}

fn page_dir(app: &App, uuid: &str) -> PathBuf {
    app.vault().join("vault").join(uuid)
}

#[test]
fn quitting_lists_what_is_not_saved_and_saves_it_from_there() {
    let setup = Setup::new().vault();
    setup.other_vault(OTHER, "Other");
    let mut app = setup.start();
    app.wait_state("open", &json!(TEST_PAGE));
    connected(&app);
    let kept = add_temporary(&app, VAULT_ID, "Answer to Keep");
    let lost = add_temporary(&app, VAULT_ID, "Answer to Lose");
    let elsewhere = add_temporary(&app, OTHER, "Answer Elsewhere");

    app.key("ctrl+q");
    app.get("quit-dialog");
    assert_eq!(app.get("quit-temporary-note").text(), "3 temporary objects were not saved and will be deleted:");
    app.get_text("Note · Other");
    app.get(&format!("quit-temporary-row-{elsewhere}"));
    app.screenshot("quit.png");
    // No hotkey works behind the question.
    app.key("ctrl+\\");
    app.key("ctrl+n");
    app.settle();
    assert_eq!((app.state("treeShown"), app.state("open")), (json!(true), json!(TEST_PAGE)));

    app.key("Escape");
    app.gone("quit-dialog");
    app.as_phone();
    app.key("ctrl+q");
    app.get("quit-dialog");
    for text in ["Cancel", "Quit"] {
        let [x, y, w, h] = app.get_text(text).bounds();
        assert!(x >= 0.0 && y >= 0.0 && x + w <= 390.0 && y + h <= 640.0, "{text} is out of reach");
    }
    app.screenshot("quit-phone.png");
    app.click(&format!("quit-temporary-save-{kept}"));
    app.get_text("Saved");
    app.wait("the note", || app.get("quit-temporary-note").text().starts_with("2 temporary").then_some(()));
    assert!(page_dir(&app, &kept).exists());
    app.click_text("Quit");
    assert!(app.wait_exit());
    assert!(!page_dir(&app, &lost).exists());
    assert!(!app.root().join("cache/cerbo/temporary").join(VAULT_ID).join("vault").join(&lost).exists());
}

#[test]
fn enter_cancels_the_question_and_tab_reaches_every_button() {
    let app = Setup::new().vault().start();
    app.wait_state("open", &json!(TEST_PAGE));
    connected(&app);
    let uuid = add_temporary(&app, VAULT_ID, "Answer");
    let focused = || app.tree().into_iter().find(|n| n.0["focus"] == true).map(|n| n.text().replace('_', ""));
    let ask = || {
        app.key("ctrl+q");
        app.get("quit-dialog");
        app.wait("the focus on Cancel", || (focused().as_deref() == Some("Cancel")).then_some(()));
    };
    ask();
    app.key("Return");
    app.gone("quit-dialog");
    app.settle();
    assert!(!page_dir(&app, &uuid).exists(), "Enter saved it");
    assert_eq!(app.state("open"), json!(TEST_PAGE), "the app goes on");

    ask();
    let mut seen = Vec::new();
    for _ in 0..8 {
        app.key("Tab");
        seen.extend(focused());
    }
    for text in ["Save to Vault", "Cancel", "Quit"] {
        assert!(seen.iter().any(|t| t == text), "Tab does not reach {text}: {seen:?}");
    }
    // Enter presses the button that has the focus.
    for _ in 0..8 {
        if focused().as_deref() == Some("Save to Vault") {
            break;
        }
        app.key("Tab");
    }
    app.key("Return");
    app.get_text("Saved");
    assert!(page_dir(&app, &uuid).exists());
    app.get("quit-dialog");
}

#[test]
fn nothing_is_asked_when_nothing_is_lost() {
    let mut app = Setup::new().vault().start();
    app.wait_state("open", &json!(TEST_PAGE));
    connected(&app);
    app.key("ctrl+w");
    assert!(app.wait_exit());
}
