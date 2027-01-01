//! The app on a computer where the daemon does not run.

mod common;

use cerbruno::PLUGINS;
use cerbruno_shell::DocState;
use cerbruno_testkit::{TestHome, Ui};
use common::{FIELD, is, show_agent_tab, text, write_mode};
use serde_json::json;

#[test]
fn pages_are_written_without_the_daemon() {
    let home = TestHome::new();
    show_agent_tab(&home);
    home.agent(json!({ "turns": [] }));
    let vault = home.vault("notes");
    let id = vault.page("First", "one");
    vault.page("Second", "two");
    let mut ui = Ui::open_page(&home, &vault, &id, PLUGINS);
    ui.start_link();
    ui.until_said("The Cerbo daemon is not reachable");
    // Such as `toast-1`; the place where they appear is always there.
    let toast = |ui: &Ui| {
        let elements = ui.rt.elements().into_iter();
        let mut keys = elements.filter_map(|e| e.key);
        keys.find(|key| {
            let number = key.strip_prefix("toast-");
            number.is_some_and(|n| n.parse::<u64>().is_ok())
        })
    };
    assert_eq!(toast(&ui), None, "only the tab tells it");

    write_mode(&mut ui);
    ui.type_text(FIELD, "137 apples ");
    ui.until("the page is saved", |s| is(s, DocState::Clean));
    let saved = vault.read(&id);
    assert!(saved.contains("137 apples "), "{saved}");
    ui.click("treeitem", "Second");
    ui.until("the other page opens", |s| text(s) == Some("two"));
    ui.click("treeitem", "First");
    ui.until("the first one opens again", |s| {
        text(s) == Some(saved.as_str())
    });
    assert_eq!(toast(&ui), None);

    // Once there is a daemon, the same window goes on with it.
    ui.type_text(FIELD, "and pears ");
    home.daemon();
    ui.click("button", "Retry");
    ui.until_shown("textbox", "Message to the agent");
    ui.until("the page is saved", |s| is(s, DocState::Clean));
    let saved = vault.read(&id);
    assert!(saved.contains("and pears "), "{saved}");
}
