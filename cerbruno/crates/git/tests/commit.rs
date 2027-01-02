//! The indicator in the toolbar, the dialog that commits, and the commit
//! before the app ends.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::rpc::{PROTOCOL_VERSION, ServerMessage};
use cerbruno_git::PLUGIN;
use cerbruno_shell::{Event, Plugin};
use cerbruno_testkit::{TestHome, Ui, covers};
use common::{
    bring, changes, has_caret, in_reach, open, open_page, run, settle, synced, tap_and_type,
    type_on, typed, until, until_closed,
};
use rune::Color;
use serde_json::{Value, json};

const BODY: &str = "git-commit-body";

/// Stands for the Agent tab, which drafts the description.
static WRITER: Plugin = Plugin {
    name: "writer",
    ..Plugin::EMPTY
};

fn draft(ui: &mut Ui, draft: Result<&str, &str>) {
    let draft = draft.map(str::to_owned).map_err(str::to_owned);
    ui.rt
        .update(|s, _| s.facts_mut().commit_draft = Some(draft));
    ui.frame(0.0);
}

fn asked_for_draft(ui: &Ui) -> usize {
    let events = ui.heard().iter();
    events.filter(|e| matches!(e, Event::DraftCommit)).count()
}

#[test]
fn the_button_shows_what_git_says() {
    covers!("git-01");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let mut ui = open_page(&home, vault, &notes.berlin);
    let button = ui.look("git-status");
    let label = button.label.unwrap();
    assert!(
        label.starts_with("Git: no changes to commit, on main, up to date with the remote"),
        "{label}"
    );
    assert!(!ui.shows("git-status-count"));

    // A save is seen soon after it, long before the next look.
    type_on(&mut ui, "day two\n");
    ui.until("the change", |s| {
        s.facts().git.as_ref().is_some_and(|g| g.changes == 1)
    });
    ui.frame(0.0);
    assert!(ui.shows("git-status-count"));
    let label = ui.look("git-status").label.unwrap();
    assert!(
        label.starts_with("Git: 1 change to commit, on main"),
        "{label}"
    );

    // Commits of another program count when the window comes to the front.
    vault.page("Rome", "137\n");
    vault.commit("Two pages");
    ui.rt.update(|s, tx| s.emit(Event::Focused(true), tx));
    ui.until("the commit", |s| {
        let git = s.facts().git.as_ref();
        git.is_some_and(|g| g.changes == 0 && g.ahead == Some(1))
    });
    ui.frame(0.0);
    assert!(ui.says("↑1") && !ui.says("↓"));
    assert!(ui.look("git-status").label.unwrap().contains("1 to push"));

    ui.click_key("git-status");
    ui.until_shown("dialog", "Sync");
    ui.keys("escape");
    ui.until("it closes", |s| !s.dialog_open());
}

#[test]
fn the_button_opens_and_closes_the_dialog() {
    covers!("git-01");
    let home = TestHome::new();
    let notes = synced(&home);
    let mut ui = open(&home, &notes.vault);
    run(&mut ui, "git.credentials");
    ui.until_shown("dialog", "Git credentials");
    run(&mut ui, "git.commit");
    ui.until_shown("dialog", "Sync");
    settle(&mut ui);
    assert!(!ui.has("dialog", "Git credentials"));
    ui.keys("escape");
    settle(&mut ui);

    ui.click_key("git-status");
    settle(&mut ui);
    assert!(ui.has("dialog", "Sync"));
    assert_eq!(ui.look("git-status").expanded, Some(true));
    ui.click_key("git-status");
    settle(&mut ui);
    assert!(!ui.shell().dialog_open());
}

#[test]
fn a_vault_without_git_has_no_button() {
    covers!("git-01", "git-04", "git-13");
    let home = TestHome::new();
    let vault = home.vault("notes");
    vault.page("Berlin", "137\n");
    home.install_daemon();
    let mut ui = Ui::open(&home, &vault, &[&PLUGIN]);
    ui.until("the link", |s| {
        matches!(s.link(), cerbruno_shell::LinkStatus::Connected { .. })
    });
    for _ in 0..50 {
        ui.frame(0.1);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(ui.shell().facts().git.is_none());
    assert!(!ui.shows("git-status"));
    assert!(!ui.shows("git-vault-history-button"));
    let there = |id: &str| {
        let action = ui.shell().actions().find(|a| a.id == id).unwrap();
        (action.when)(ui.shell())
    };
    assert!(!there("git.commit") && !there("git.sync") && !there("git.history"));
    assert!(there("git.identity") && there("git.credentials"));
}

#[test]
fn the_identity_is_found_by_the_word_email() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let ui = Ui::open(&home, &vault, &[&PLUGIN]);
    let mut actions = ui.shell().actions();
    let identity = actions.find(|a| a.id == "git.identity").unwrap();
    assert!(identity.synonyms.contains(&"email"));
}

#[test]
fn changes_are_committed_with_words() {
    covers!("git-02", "git-04");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let mut ui = open_page(&home, vault, &notes.berlin);
    let pushed = notes.remote.head();
    // Not saved yet when the command runs: it belongs to the commit.
    type_on(&mut ui, "day two\n");
    run(&mut ui, "git.commit");
    ui.until_shown("dialog", "Commit & sync");
    ui.until_shown("button", "Commit only");
    assert!(ui.says("Sync moves commits, not loose edits"));
    assert!(ui.says("ctrl+enter commit & sync · esc to close"));
    let subject = ui.look("git-commit-subject").text.unwrap();
    assert!(subject.contains("Berlin"), "{subject}");
    ui.until_shown("listitem", "Berlin: edited");
    assert!(
        ui.look("git-commit-status")
            .text
            .unwrap()
            .starts_with("main · up to date")
    );

    ui.type_text(BODY, "Two days now.");
    ui.keys("enter");
    ui.type_text(BODY, "Cerbo-Trigger: nonsense");
    ui.click("button", "Commit only");
    ui.until("the commit", |s| !s.dialog_open());
    let message = vault.git(&["log", "-1", "--format=%B"]);
    assert!(message.starts_with(&subject), "{message}");
    assert!(message.contains("\n\nTwo days now.\n"), "{message}");
    assert!(message.contains("Cerbo-Trigger: user"), "{message}");
    assert!(!message.contains("nonsense"), "{message}");
    let page = vault.git(&["show", &format!("HEAD:vault/{}/page.md", notes.berlin)]);
    assert_eq!(page.trim_end(), "day one\nday two");
    assert_eq!(notes.remote.head(), pushed, "nothing is pushed");
    ui.until("the count", |s| {
        s.facts().git.as_ref().unwrap().changes == 0
    });
}

#[test]
fn commit_and_sync_pushes() {
    covers!("git-02", "git-06");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    notes.vault.write(&notes.berlin, "day one\nday two\n");
    let mut ui = open(&home, &notes.vault);
    ui.click_key("git-status");
    ui.until_shown("button", "Commit only");
    ui.type_text(BODY, "Two days now.");
    ui.keys("ctrl+enter");
    ui.until_said("Synced: local commits pushed.");
    assert!(!ui.shell().dialog_open());
    assert_eq!(notes.remote.head(), notes.vault.head());
    assert_eq!(notes.remote.read(&notes.berlin), "day one\nday two\n");
}

#[test]
fn without_changes_there_is_only_sync() {
    covers!("git-02");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let mut ui = open(&home, &notes.vault);
    ui.click_key("git-status");
    ui.until_said("Nothing to commit.");
    assert!(ui.says("Sync pulls new commits from the remote and pushes yours."));
    assert!(ui.has("dialog", "Sync") && !ui.has("button", "Commit only"));
    ui.click_key("git-commit-sync");
    ui.until_said("Already up to date.");
    assert!(!ui.shell().dialog_open());
}

#[test]
fn without_a_remote_it_only_commits() {
    covers!("git-02");
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "day one\n");
    vault.git_init();
    let mut ui = open(&home, &vault);
    assert!(ui.look("git-status").label.unwrap().ends_with("no remote"));
    ui.click_key("git-status");
    ui.until_said("To sync with another device, ");
    ui.click("button", "add a remote in Vault info");
    ui.until("vault info", |s| !s.dialog_open());
    let id = vault.entry().id.clone();
    let asked = |e: &Event| matches!(e, Event::ShowVaultInfo(vault) if *vault == id);
    assert!(ui.heard().iter().any(asked));

    vault.write(&berlin, "day one\nday two\n");
    ui.until("the change", |s| {
        s.facts().git.as_ref().unwrap().changes == 1
    });
    ui.click_key("git-status");
    ui.until_shown("button", "Commit without description");
    assert!(ui.has("dialog", "Commit"));
    ui.type_text(BODY, "137");
    assert!(ui.has("button", "Commit"));
    ui.click_key("git-commit-yes");
    ui.until("the commit", |s| !s.dialog_open());
    assert!(
        vault
            .git(&["log", "-1", "--format=%B"])
            .contains("\n\n137\n")
    );
}

#[test]
fn what_changed_meanwhile_is_shown_before_it_is_committed() {
    covers!("git-02");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    vault.write(&notes.berlin, "day one\nday two\n");
    let mut ui = open(&home, vault);
    let before = vault.head();
    ui.click_key("git-status");
    ui.until_shown("button", "Commit only");
    ui.type_text(BODY, "Two days now.");
    vault.page("Rome", "137\n");
    ui.click("button", "Commit only");
    ui.until_said("The vault changed while this dialog was open (");
    assert!(ui.says("new or different change"));
    assert!(ui.says("Nothing was committed."));
    assert_eq!(vault.head(), before);
    assert_eq!(typed(&ui, BODY), "Two days now.");
    ui.until_shown("listitem", "Rome: created");
    ui.click("button", "Commit only");
    ui.until("the commit", |s| !s.dialog_open());
    assert_ne!(vault.head(), before);

    // Somebody else committed everything.
    vault.write(&notes.berlin, "137\n");
    ui.until("the change", |s| {
        s.facts().git.as_ref().unwrap().changes == 1
    });
    ui.click_key("git-status");
    ui.until_shown("button", "Commit only");
    let theirs = vault.commit("From a terminal");
    ui.click("button", "Commit only");
    ui.until_said("The changes were committed or undone meanwhile");
    assert_eq!(vault.head(), theirs);
}

#[test]
fn a_commit_goes_on_when_its_dialog_closes() {
    covers!("git-02");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    notes.vault.write(&notes.berlin, "day one\nday two\n");
    let mut ui = open(&home, &notes.vault);
    let before = notes.vault.head();
    ui.click_key("git-status");
    ui.until_shown("button", "Commit only");
    ui.type_text(BODY, "Two days now.");
    ui.click("button", "Commit only");
    ui.keys("escape");
    assert!(!ui.shell().dialog_open());
    until(&mut ui, "the commit", |ui| changes(ui) == 0);
    assert_ne!(notes.vault.head(), before);
    let message = notes.vault.git(&["log", "-1", "--format=%b"]);
    assert!(message.starts_with("Two days now.\n"), "{message}");
}

#[test]
fn the_dialog_closes_with_its_vault() {
    let home = TestHome::new();
    let notes = synced(&home);
    notes.vault.write(&notes.berlin, "day one\nday two\n");
    let other = home.vault("work");
    other.page("Plans", "137\n");
    let mut ui = open(&home, &notes.vault);
    ui.click_key("git-status");
    ui.until_shown("button", "Commit only");
    let id = other.entry().id.clone();
    ui.rt.update(move |s, tx| s.open_vault(id, None, tx));
    ui.until("the other vault", |s| {
        s.vault().is_some_and(|v| v.name == "work")
    });
    assert!(!ui.shell().dialog_open());
}

#[test]
fn an_agent_drafts_the_description() {
    covers!("git-03");
    let home = TestHome::new();
    home.git_identity();
    home.agent(json!({}));
    let notes = synced(&home);
    notes.vault.write(&notes.berlin, "day one\nday two\n");
    home.install_daemon();
    let mut ui = Ui::open(&home, &notes.vault, &[&PLUGIN, &WRITER]);
    ui.until("the git status", |s| s.facts().git.is_some());
    ui.click_key("git-status");
    ui.until_said("The agent is drafting a description…");
    until(&mut ui, "the wish for a draft", |ui| {
        asked_for_draft(ui) == 1
    });
    let text = "```\nTwo days in Berlin.\nCo-authored-by: x <x@example.com>\n```";
    draft(&mut ui, Ok(text));
    ui.frame(0.0);
    assert_eq!(typed(&ui, BODY), "Two days in Berlin.");
    assert!(ui.says("Drafted by the agent. Edit it as you like."));
    ui.click("button", "Commit only");
    ui.until("the commit", |s| !s.dialog_open());
    let message = notes.vault.git(&["log", "-1", "--format=%b"]);
    assert!(message.starts_with("Two days in Berlin.\n"), "{message}");
}

#[test]
fn the_draft_leaves_the_caret_in_the_description() {
    let home = TestHome::new();
    home.agent(json!({}));
    let notes = synced(&home);
    notes.vault.write(&notes.berlin, "day one\nday two\n");
    home.install_daemon();
    let mut ui = Ui::open(&home, &notes.vault, &[&PLUGIN, &WRITER]);
    ui.until("the git status", |s| s.facts().git.is_some());
    ui.click_key("git-status");
    ui.until_said("The agent is drafting a description…");
    settle(&mut ui);
    assert!(has_caret(&ui, BODY), "the dialog starts in the description");
    draft(&mut ui, Ok("Two days."));
    settle(&mut ui);
    assert_eq!(typed(&ui, BODY), "Two days.");
    assert!(has_caret(&ui, BODY));
    for key in ["o", "k", "space"] {
        ui.keys(key);
    }
    assert!(ui.shell().dialog_open(), "no button was pressed");
    assert_eq!(typed(&ui, BODY), "Two days.ok ");
}

#[test]
fn a_late_draft_does_not_replace_what_was_typed() {
    covers!("git-03");
    let home = TestHome::new();
    home.agent(json!({}));
    let notes = synced(&home);
    notes.vault.write(&notes.berlin, "day one\nday two\n");
    let mut ui = open(&home, &notes.vault);
    ui.click_key("git-status");
    ui.until_said("The agent is drafting a description…");
    ui.type_text(BODY, "My own words.");
    draft(&mut ui, Ok("Words of the agent."));
    ui.frame(0.0);
    assert!(ui.says("The agent’s draft came after you started writing."));
    assert_eq!(typed(&ui, BODY), "My own words.");
    ui.click("button", "Use the draft");
    ui.frame(0.0);
    assert_eq!(typed(&ui, BODY), "Words of the agent.");
    assert!(has_caret(&ui, BODY), "the button is gone");
    assert!(!ui.has("button", "Use the draft"));
}

#[test]
fn without_a_draft_the_person_writes() {
    covers!("git-03");
    let home = TestHome::new();
    home.agent(json!({}));
    let notes = synced(&home);
    notes.vault.write(&notes.berlin, "day one\nday two\n");
    let mut ui = open(&home, &notes.vault);
    ui.click_key("git-status");
    ui.until_said("The agent is drafting a description…");
    draft(&mut ui, Err("it is tired"));
    ui.frame(0.0);
    assert!(ui.says("The agent could not draft a description (it is tired)."));
    ui.keys("escape");
    ui.until("it closes", |s| !s.dialog_open());

    ui.click_key("git-status");
    ui.until_said("The agent is drafting a description…");
    ui.frame(29.0);
    assert!(ui.says("The agent is drafting a description…"));
    ui.frame(2.0);
    ui.frame(0.0);
    assert!(ui.says("The agent did not answer within 30 seconds."));
    assert!(!ui.look("git-commit-only").disabled);
}

#[test]
fn without_an_agent_nobody_waits() {
    covers!("git-03");
    let home = TestHome::new();
    let notes = synced(&home);
    notes.vault.write(&notes.berlin, "day one\nday two\n");
    let mut ui = open(&home, &notes.vault);
    ui.click_key("git-status");
    ui.until_said("No agent is available. Describe the change yourself");
    assert_eq!(asked_for_draft(&ui), 0);
}

#[test]
fn quitting_commits_first() {
    covers!("git-19");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let pushed = notes.remote.head();
    let mut ui = open_page(&home, vault, &notes.berlin);
    type_on(&mut ui, "day two\n");
    assert!(!ui.close(), "it asks first");
    ui.until_said("Quit Application?");
    assert!(ui.says("The vault’s uncommitted changes are committed first."));
    ui.click_key("quit-yes");
    ui.until_said("Committing the vault’s uncommitted changes…");
    assert!(!ui.says("Quit Application?"), "that was answered");
    assert!(ui.look("git-exit-wait").disabled);
    ui.keys("escape");
    assert!(ui.shell().dialog_open(), "it cannot be closed");
    until_closed(&mut ui);
    let message = vault.git(&["log", "-1", "--format=%B"]);
    assert!(message.contains("Cerbo-Trigger: exit"), "{message}");
    let page = vault.git(&["show", &format!("HEAD:vault/{}/page.md", notes.berlin)]);
    assert_eq!(page.trim_end(), "day one\nday two");
    assert_eq!(notes.remote.head(), pushed, "nothing is pushed");
}

#[test]
fn a_clean_vault_closes_at_once() {
    covers!("git-19");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let mut ui = open(&home, &notes.vault);
    let before = notes.vault.head();
    assert!(ui.close());
    assert_eq!(notes.vault.head(), before);
}

/// How many pixels are free at the left and the right of a text.
fn margins(ui: &mut Ui, key: &str) -> (usize, usize) {
    let drawn = ui.rt.capture_subtree_pixels(key).expect("pixels");
    let (width, bytes) = (drawn.size().0 as usize, drawn.rgba());
    let columns = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, pixel)| pixel[3] > 60)
        .map(|(at, _)| at % width);
    let first = columns.clone().min().expect("some text");
    let last = columns.max().expect("some text");
    (first, width - 1 - last)
}

#[test]
fn what_another_feature_wrote_is_committed_before_the_end() {
    covers!("git-19");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let mut ui = open(&home, &notes.vault);
    notes.vault.write(&notes.berlin, "day one\nday two\n");
    ui.rt.update(|s, tx| s.emit(Event::VaultWritten, tx));
    assert!(!ui.close(), "there may be something to commit");
    ui.until_said("The vault’s uncommitted changes are committed first.");
    settle(&mut ui);
    let (left, right) = margins(&mut ui, "git-quit-note");
    assert!(
        left.abs_diff(right) <= 4,
        "it is centred: {left} and {right}"
    );
}

#[test]
fn quitting_commits_what_no_status_has_seen() {
    covers!("git-19");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let mut ui = open(&home, vault);
    let before = vault.head();
    ui.keys("ctrl+q");
    ui.until_said("Quit Application?");
    assert_eq!(changes(&ui), 0);
    vault.write(&notes.berlin, "day one\nday two\n");
    ui.click_key("quit-yes");
    until_closed(&mut ui);
    assert_ne!(vault.head(), before);
    let page = vault.git(&["show", &format!("HEAD:vault/{}/page.md", notes.berlin)]);
    assert_eq!(page.trim_end(), "day one\nday two");
}

fn send(out: &mut UnixStream, message: &ServerMessage) {
    let line = serde_json::to_string(message).unwrap();
    // The app may be gone already.
    writeln!(out, "{line}").ok();
}

/// Stands for a daemon that sees one change in every vault. `commit` answers
/// the call to commit it; without an answer the daemon goes away.
fn stand_in(home: &TestHome, commit: impl Fn(&Value) -> Option<Value> + Clone + Send + 'static) {
    let paths = DaemonPaths::for_user(&home.dirs().cache_dir);
    paths.prepare_dir().unwrap();
    let listener = UnixListener::bind(&paths.socket).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            let commit = commit.clone();
            std::thread::spawn(move || {
                let mut out = stream.try_clone().unwrap();
                let mut lines = BufReader::new(stream).lines().map_while(Result::ok);
                lines.next().expect("the greeting");
                let welcome = ServerMessage::Welcome {
                    protocol: PROTOCOL_VERSION,
                    daemon_version: "stand-in".into(),
                    pid: std::process::id(),
                };
                send(&mut out, &welcome);
                for line in lines {
                    let call: Value = serde_json::from_str(&line).unwrap();
                    let answer = match call["method"].as_str() {
                        Some("git_commit") => match commit(&call) {
                            Some(answer) => answer,
                            None => return,
                        },
                        Some("git_status") => json!({
                            "branch": "main",
                            "files": [{"path": "README.md", "change": "edited"}],
                        }),
                        _ => Value::Null,
                    };
                    let id = call["id"].as_u64().unwrap();
                    send(&mut out, &ServerMessage::ok(id, answer));
                }
            });
        }
    });
}

#[test]
fn the_app_ends_although_another_vault_opened_meanwhile() {
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    vault.page("Berlin", "day one\n");
    vault.git_init();
    let other = home.vault("work");
    other.page("Plans", "137\n");
    let asked = Arc::new(Mutex::new(Vec::new()));
    let go_on = Arc::new(AtomicBool::new(false));
    let (asked_of, released) = (asked.clone(), go_on.clone());
    stand_in(&home, move |call| {
        asked_of
            .lock()
            .unwrap()
            .push(call["params"]["vault"].clone());
        while !released.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        Some(json!({}))
    });
    let mut ui = Ui::open(&home, &vault, &[&PLUGIN]);
    ui.start_link();
    until(&mut ui, "the change", |ui| changes(ui) == 1);
    let id = other.entry().id.clone();
    ui.rt.update(move |s, tx| {
        let quit = s.services().quit;
        quit(s, tx);
        s.open_vault(id, None, tx);
    });
    until(&mut ui, "the other vault", |ui| {
        ui.shell().vault().is_some_and(|v| v.name == "work")
    });
    until(&mut ui, "the commit", |_| !asked.lock().unwrap().is_empty());
    go_on.store(true, Ordering::SeqCst);
    until_closed(&mut ui);
    let asked = asked.lock().unwrap();
    assert_eq!(
        *asked,
        [json!(vault.entry().id)],
        "of the vault that was open"
    );
}

#[test]
fn a_commit_without_an_answer_is_not_called_failed() {
    covers!("git-19");
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    vault.page("Berlin", "day one\n");
    vault.git_init();
    stand_in(&home, |_| None);
    let mut ui = Ui::open(&home, &vault, &[&PLUGIN]);
    ui.start_link();
    until(&mut ui, "the change", |ui| changes(ui) == 1);
    ui.keys("ctrl+q");
    ui.until_said("Quit Application?");
    ui.click_key("quit-yes");
    ui.until_shown("dialog", "Commit not confirmed");
    assert!(ui.says("Cerbo could not confirm the commit of the vault’s changes: "));
    assert!(ui.says("Cancel to see the vault’s git status before quitting."));
    assert!(!ui.says("They stay uncommitted"), "nobody knows that");
    assert!(ui.has("button", "Quit anyway"));
    ui.click_key("git-exit-cancel");
    ui.until("the app goes on", |s| !s.dialog_open());
}

#[test]
fn changes_that_cannot_be_committed_are_told() {
    covers!("git-19");
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "day one\n");
    vault.git_init_detached();
    vault.write(&berlin, "day one\nday two\n");
    let mut ui = open(&home, &vault);
    let before = vault.head();
    assert_eq!(changes(&ui), 1);
    ui.keys("ctrl+q");
    ui.until_said("Quit Application?");
    ui.click_key("quit-yes");
    ui.until_shown("dialog", "Changes not committed");
    assert!(ui.says("Cerbo could not commit the vault’s changes: "));
    assert!(ui.says("They stay uncommitted in the vault."));
    ui.click_key("git-exit-cancel");
    ui.until("the app goes on", |s| !s.dialog_open());

    ui.keys("ctrl+q");
    ui.until_said("Quit Application?");
    ui.click_key("quit-yes");
    ui.until_shown("button", "Quit anyway");
    ui.click_key("git-exit-anyway");
    until_closed(&mut ui);
    assert_eq!(vault.head(), before);
}

#[test]
fn without_the_daemon_quitting_says_that_nothing_is_committed() {
    covers!("git-19");
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "day one\n");
    vault.git_init();
    vault.write(&berlin, "day one\nday two\n");
    let before = vault.head();
    let mut ui = Ui::open(&home, &vault, &[&PLUGIN]);
    // Nobody can say what changed, only that the vault is in git.
    until(&mut ui, "the look at the vault", |ui| {
        ui.shows("git-vault-history-button")
    });
    assert!(ui.shell().facts().git.is_none());
    assert!(!ui.close(), "it asks first");
    ui.until_said("Quit Application?");
    ui.click_key("quit-yes");
    ui.until_shown("dialog", "Changes not committed");
    ui.click_key("git-exit-anyway");
    until_closed(&mut ui);
    assert_eq!(vault.head(), before);
}

/// Colours are the only sign that something waits to be pushed.
#[test]
fn commits_to_push_stand_out() {
    covers!("git-01");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    notes.vault.write(&notes.berlin, "137\n");
    notes.vault.commit("One more");
    let ui = open(&home, &notes.vault);
    let mut elements = ui.rt.elements().into_iter();
    let arrow = elements.find(|e| e.text.as_deref() == Some("↑1"));
    let ink = arrow.expect("the arrow").text_color;
    let accent = if ui.shell().is_dark() {
        0x93c5fd
    } else {
        0x2563eb
    };
    assert_eq!(ink, Some(Color::srgb(accent)));
}

/// How many marks over a selection are drawn: the translucent blue ones.
fn selections(ui: &Ui) -> usize {
    let is_one =
        |[red, _, blue, alpha]: [f32; 4]| (0.25..0.35).contains(&alpha) && blue > 1.2 * red;
    let drawn = ui.rt.instances.iter();
    drawn.filter(|drawn| is_one(drawn.fill)).count()
}

#[test]
fn selected_words_can_be_seen() {
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    notes.vault.write(&notes.berlin, "day two\n");
    let mut ui = open(&home, &notes.vault);
    run(&mut ui, "git.commit");
    ui.until_shown("button", "Commit only");
    settle(&mut ui);
    let before = selections(&ui);
    let [x, y, _, height] = ui.look("git-commit-subject").rect;
    for _ in 0..2 {
        ui.click_at(x + 10.0, y + height / 2.0);
    }
    let selected = ui.rt.text_selection().map(|(_, range)| range.len());
    assert!(selected.is_some_and(|len| len > 0));
    ui.frame(0.0);
    assert!(selections(&ui) > before);
}

#[test]
fn a_finger_commits() {
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    notes.vault.write(&notes.berlin, "day two\n");
    let mut ui = open(&home, &notes.vault);
    ui.phone();
    ui.fits_fingers("the toolbar");
    ui.tap_key("git-status");
    ui.until_said("No agent is available.");
    settle(&mut ui);
    ui.fits_fingers("the dialog");
    assert!(!ui.says("esc to close"), "there are no keys");
    for key in ["git-commit-cancel", "git-commit-only", "git-commit-sync"] {
        in_reach(&ui, key, 640.0);
    }
    tap_and_type(&mut ui, BODY, "From the phone.");
    assert_eq!(typed(&ui, BODY), "From the phone.");
    ui.tap_key("git-commit-only");
    ui.until("the commit", |s| {
        !s.dialog_open() && s.facts().git.as_ref().is_some_and(|g| g.changes == 0)
    });
    let message = notes.vault.git(&["log", "-1", "--format=%B"]);
    assert!(message.contains("From the phone."), "{message}");

    ui.tap_key("git-status");
    ui.until_said("Nothing to commit.");
    settle(&mut ui);
    ui.fits_fingers("nothing to commit");
}

#[test]
fn a_late_draft_and_the_way_to_a_remote_fit_a_phone() {
    let home = TestHome::new();
    home.agent(json!({}));
    home.git_identity();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "day one\n");
    vault.git_init();
    let mut ui = open(&home, &vault);
    ui.phone();
    ui.tap_key("git-status");
    ui.until_shown("button", "add a remote in Vault info");
    settle(&mut ui);
    ui.fits_fingers("no remote");
    ui.tap_key("git-commit-cancel");
    settle(&mut ui);

    vault.write(&berlin, "day two\n");
    until(&mut ui, "the change", |ui| changes(ui) == 1);
    ui.tap_key("git-status");
    ui.until_said("The agent is drafting a description…");
    settle(&mut ui);
    tap_and_type(&mut ui, BODY, "My own words.");
    draft(&mut ui, Ok("Words of the agent."));
    settle(&mut ui);
    ui.fits_fingers("the late draft");
    bring(&mut ui, "git-commit-use-draft");
    ui.tap_key("git-commit-use-draft");
    ui.frame(0.0);
    assert_eq!(typed(&ui, BODY), "Words of the agent.");
}

#[test]
fn a_failed_commit_at_the_end_fits_a_phone() {
    let home = TestHome::new();
    home.git_identity();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "day one\n");
    vault.git_init_detached();
    vault.write(&berlin, "day two\n");
    let mut ui = open(&home, &vault);
    ui.phone();
    ui.keys("ctrl+q");
    ui.until_said("Quit Application?");
    settle(&mut ui);
    ui.fits_fingers("the question");
    ui.tap_key("quit-yes");
    ui.until_shown("dialog", "Changes not committed");
    settle(&mut ui);
    ui.fits_fingers("the failure");
    in_reach(&ui, "git-exit-anyway", 640.0);
    ui.tap_key("git-exit-cancel");
    ui.until("the app goes on", |s| !s.dialog_open());
}
