//! The text of a commit, asked for as the commit dialog does.

use cerbruno_shell::Event;
use cerbruno_testkit::covers;
use serde_json::{Value, json};

use crate::home::{App, home, open_vault};

/// A vault in git with one page that changed, and an agent with this turn.
fn changed(turn: Value) -> App {
    let home = home();
    home.agent(json!({ "turns": [turn] }));
    let vault = home.vault("notes");
    let page = vault.page("Bread", "137 loaves\n");
    vault.git_init();
    vault.write(&page, "138 loaves and a roll\n");
    open_vault(home, vault)
}

fn draft(app: &mut App) -> Result<String, String> {
    app.ui.rt.update(|s, tx| s.emit(Event::DraftCommit, tx));
    app.ui
        .until("the draft", |s| s.facts().commit_draft.is_some());
    let draft = app.ui.shell().facts().commit_draft.clone();
    draft.expect("just seen")
}

#[test]
fn the_agent_describes_what_changed_and_leaves_no_session() {
    covers!("git-03");
    let mut app = changed(json!([{ "do": "echo" }]));
    let words = draft(&mut app).expect("a draft");
    // It repeats what it was asked.
    assert!(
        words.contains("the body of a git commit message"),
        "{words}"
    );
    assert!(words.contains("Bread"), "{words}");
    assert!(
        words.contains("-137 loaves") && words.contains("+138 loaves and a roll"),
        "{words}"
    );
    assert!(app.sessions().is_empty());
}

#[test]
fn a_draft_that_used_tools_can_be_looked_at() {
    covers!("git-03");
    let mut app = changed(json!([
        { "do": "tool_call", "id": "a", "title": "rm bread", "kind": "execute",
          "status": "completed" },
        { "do": "text", "text": " One more loaf.\n" },
    ]));
    assert_eq!(draft(&mut app).as_deref(), Ok("One more loaf."));
    assert_eq!(app.sessions().len(), 1);
}

#[test]
fn an_agent_that_fails_leaves_the_reason_and_no_session() {
    covers!("git-03");
    let mut app = changed(json!([{ "do": "crash", "stderr": "gone", "code": 3 }]));
    let why = draft(&mut app).expect_err("it stopped");
    assert!(!why.is_empty());
    assert!(app.sessions().is_empty());
}
