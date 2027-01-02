//! What a sync could not merge, and the ways to resolve it.

mod common;

use std::time::Duration;

use cerbo_core::agent::{AgentPermission, set_permission};
use cerbo_core::page;
use cerbo_core::rpc::Call;
use cerbruno_git::PLUGIN;
use cerbruno_shell::{Plugin, Shell, Viewer};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use common::{Synced, alert, bring, in_reach, open, run, settle, synced, until, until_said};
use rune::{TextEdit, TextStyle, text_input};
use serde_json::json;

/// Berlin with an end that both sides change, and a middle nobody does.
fn long(first: &str, last: &str) -> String {
    let middle: String = (1..=20).map(|i| format!("line {i}\n\n")).collect();
    format!("{first}\n\n{middle}{last}\n")
}

/// Both sides commit something about Berlin; the other one is pushed.
fn apart(
    home: &TestHome,
    before: &str,
    here: impl FnOnce(&TestVault, &str),
    there: impl FnOnce(&TestVault, &str),
) -> Synced {
    home.git_identity();
    let notes = synced(home);
    notes.vault.page("Rome", "137\n");
    notes.vault.write(&notes.berlin, before);
    notes.vault.commit("Before");
    notes.vault.push();
    let laptop = notes.remote.laptop();
    there(&laptop, &notes.berlin);
    laptop.commit("Theirs");
    laptop.push();
    here(&notes.vault, &notes.berlin);
    notes.vault.commit("Mine");
    notes
}

fn texts(home: &TestHome, before: &str, here: &str, there: &str) -> Synced {
    let write = |text: String| move |v: &TestVault, page: &str| v.write(page, &text);
    apart(home, before, write(here.into()), write(there.into()))
}

/// The app after a sync that stopped.
fn stopped(home: &TestHome, notes: &Synced) -> Ui {
    let mut ui = open(home, &notes.vault);
    run(&mut ui, "git.sync");
    until(&mut ui, "the dialog", |ui| {
        ui.has("dialog", "Sync conflicts") && ui.has("button", "Abort sync…")
    });
    settle(&mut ui);
    ui
}

/// The list of pages in the README may be in conflict, too.
fn take_my_readme(ui: &mut Ui) {
    until(ui, "only the README is left", |ui| {
        ui.says("README.md") || !ui.shell().dialog_open()
    });
    if ui.says("README.md") {
        until(ui, "the button", |ui| {
            !ui.look("git-ours-text-README.md").disabled
        });
        ui.click_key("git-ours-text-README.md");
    }
}

fn until_synced(ui: &mut Ui, notes: &Synced) {
    until_said(ui, "merged and pushed.");
    assert!(!ui.shell().dialog_open(), "the dialog closes by itself");
    assert_eq!(notes.remote.head(), notes.vault.head());
    let parents = notes.vault.git(&["log", "-1", "--format=%P"]);
    assert_eq!(parents.split_whitespace().count(), 2, "a merge commit");
}

#[test]
fn a_text_is_decided_place_by_place() {
    covers!("git-09");
    let home = TestHome::new();
    let notes = texts(
        &home,
        &long("first", "last"),
        &long("my first", "my last"),
        &long("their first", "their last"),
    );
    let pushed = notes.remote.head();
    let mut ui = stopped(&home, &notes);
    until_said(
        &mut ui,
        "The remote’s commit could not be merged into main by itself.",
    );
    assert!(ui.says("Text conflict"));
    assert!(ui.says("0 of 2 decided"));
    assert!(ui.says("this machine’s") && ui.says("the remote’s"));
    assert!(ui.says("Conflict 1 of 2") && ui.says("Conflict 2 of 2"));
    assert!(ui.says("unchanged lines"));
    assert!(ui.says("Decide every conflict to use the text."));
    let berlin = notes.berlin.clone();
    let key = |what: &str| format!("git-{what}-{berlin}");
    assert!(ui.look(&key("use")).disabled);
    assert_eq!(
        ui.look(&key("accept-0")).help.unwrap(),
        "Take the remote’s text here"
    );

    ui.click_key(&key("accept-0"));
    assert!(ui.says("Accepted: the remote’s text"));
    assert!(ui.says("1 of 2 decided"));
    ui.click_key(&key("undo-0"));
    assert!(ui.says("0 of 2 decided"));
    ui.click_key(&key("reject-0"));
    assert!(ui.says("Rejected: this machine’s text kept"));
    assert!(ui.look(&key("use")).disabled);
    scroll_to(&mut ui, &key("keep-both-1"));
    ui.click_key(&key("keep-both-1"));
    assert!(ui.says("Both kept"));
    assert!(!ui.says("Decide every conflict"));

    // The list is read again now and then: what was decided stays.
    for _ in 0..40 {
        ui.frame(0.1);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(ui.says("2 of 2 decided"));
    assert_eq!(notes.remote.head(), pushed);
    scroll_to(&mut ui, &key("use"));
    ui.click_key(&key("use"));
    until_synced(&mut ui, &notes);
    let text = notes.vault.read(&notes.berlin);
    assert!(text.starts_with("my first\n"), "{text}");
    assert!(text.ends_with("my last\ntheir last\n"), "{text}");
    assert_eq!(notes.remote.read(&notes.berlin), text);
}

/// Bring something in the dialog on screen.
fn scroll_to(ui: &mut Ui, key: &str) {
    let key = key.to_owned();
    ui.rt.update(move |_, tx| tx.scroll_into_view(key));
    settle(ui);
}

/// Where a person writes while a sync runs.
#[derive(Default)]
struct Words(TextEdit);

/// Stands for the feature that edits a page.
static WRITER: Plugin = Plugin {
    name: "writer",
    init: |s| s.insert(Words::default()),
    viewers: &[Viewer {
        id: "page",
        fits: |_, target| target.about().map(|_| 1),
        view: |s, _, _| {
            text_input(&s.get::<Words>().0, TextStyle::new(15.0, 400.0))
                .key("writer-field")
                .label("Text")
                .w_full()
                .on_edit(|s: &mut Shell| &mut s.get_mut::<Words>().0)
        },
        header: None,
        tabs: &[],
    }],
    ..Plugin::EMPTY
};

#[test]
fn a_conflict_does_not_disturb_who_is_typing() {
    covers!("git-09");
    let home = TestHome::new();
    let notes = texts(&home, "day\n", "my day\n", "their day\n");
    home.install_daemon();
    let mut ui = Ui::open_page(&home, &notes.vault, &notes.berlin, &[&PLUGIN, &WRITER]);
    ui.until("the git status", |s| s.facts().git.is_some());
    ui.type_text("writer-field", "word1");
    run(&mut ui, "git.sync");
    until_said(&mut ui, "Sync stopped on 1 conflict");
    settle(&mut ui);
    for key in ["space", "w", "o", "space", "2"] {
        ui.keys(key);
    }
    settle(&mut ui);
    assert!(!ui.shell().dialog_open(), "only the card tells it");
    let field = ui.look("writer-field");
    assert!(field.focused);
    assert_eq!(field.text.as_deref(), Some("word1 wo 2"));

    // The card leads to the conflict.
    ui.click("button", "Resolve conflicts");
    until_said(&mut ui, "Text conflict");
    assert!(ui.has("dialog", "Sync conflicts"));
}

#[test]
fn several_commits_are_counted() {
    let home = TestHome::new();
    let here = |vault: &TestVault, page: &str| vault.write(page, "my day\n");
    let there = |vault: &TestVault, page: &str| {
        vault.write(page, "their day\n");
        vault.commit("A day");
        vault.page("Oslo", "137\n");
    };
    let notes = apart(&home, "day\n", here, there);
    let mut ui = stopped(&home, &notes);
    until_said(
        &mut ui,
        "The remote’s 2 commits could not be merged into main by themselves.",
    );
}

#[test]
fn a_side_is_taken_as_a_whole() {
    covers!("git-09");
    let home = TestHome::new();
    let notes = texts(&home, "day\n", "my day\n", "their day\n");
    let mut ui = stopped(&home, &notes);
    until_said(&mut ui, "Text conflict");
    ui.click("button", "Take theirs");
    until_synced(&mut ui, &notes);
    assert_eq!(notes.vault.read(&notes.berlin), "their day\n");
    let message = notes.vault.git(&["log", "-1", "--format=%B"]);
    let resolved = format!("Cerbo-Resolved: {} text theirs by user", notes.berlin);
    assert!(message.contains(&resolved), "{message}");
}

#[test]
fn two_titles_are_a_conflict() {
    covers!("git-09");
    let home = TestHome::new();
    let rename = |title: &'static str| {
        move |v: &TestVault, page: &str| {
            page::page_update_title(v.ctx(), page.into(), title.into()).expect("a new title");
        }
    };
    let notes = apart(&home, "day\n", rename("Mine"), rename("Theirs"));
    let mut ui = stopped(&home, &notes);
    until_said(&mut ui, "Title conflict");
    let title = format!("git-ours-title-{}", notes.berlin);
    ui.click_key(&title);
    until(&mut ui, "the title is decided", |ui| !ui.shows(&title));
    take_my_readme(&mut ui);
    until_synced(&mut ui, &notes);
    let berlin = notes.berlin.clone();
    ui.until("the title", |s| s.objects().label(&berlin) == "Mine");
}

#[test]
fn a_page_deleted_there_can_be_kept() {
    covers!("git-09");
    let home = TestHome::new();
    let notes = apart(
        &home,
        "day\n",
        |v, page| v.write(page, "my day\n"),
        |v, page| page::page_delete(v.ctx(), page.into()).expect("deleted"),
    );
    let mut ui = stopped(&home, &notes);
    until_said(&mut ui, "Deleted on the remote, edited here");
    assert!(ui.has("button", "Trash it"));
    ui.click("button", "Keep the edited page");
    until_synced(&mut ui, &notes);
    assert_eq!(notes.vault.read(&notes.berlin), "my day\n");
}

#[test]
fn a_page_deleted_here_can_stay_deleted() {
    covers!("git-09");
    let home = TestHome::new();
    let notes = apart(
        &home,
        "day\n",
        |v, page| page::page_delete(v.ctx(), page.into()).expect("deleted"),
        |v, page| v.write(page, "their day\n"),
    );
    let mut ui = stopped(&home, &notes);
    until_said(&mut ui, "Deleted here, edited on the remote");
    assert!(ui.has("button", "Keep the edited page"));
    ui.click("button", "Trash it");
    until_synced(&mut ui, &notes);
    assert!(!notes.vault.object(&notes.berlin).join("page.md").exists());
}

#[test]
fn an_abort_puts_everything_back() {
    covers!("git-09");
    let home = TestHome::new();
    let notes = texts(&home, "day\n", "my day\n", "their day\n");
    let before = notes.vault.head();
    let mut ui = stopped(&home, &notes);
    ui.click("button", "Abort sync…");
    assert!(ui.says("Put the vault back as it was before this sync?"));
    // Escape takes back the question first.
    ui.keys("escape");
    settle(&mut ui);
    assert!(!ui.says("Put the vault back"));
    assert!(ui.has("dialog", "Sync conflicts"));
    ui.click("button", "Abort sync…");
    ui.click("button", "Keep");
    assert!(!ui.says("Put the vault back"));
    ui.click("button", "Abort sync…");
    ui.click("button", "Abort sync");
    until_said(&mut ui, "Sync aborted: the vault is as it was before.");
    settle(&mut ui);
    assert!(!ui.shell().dialog_open());
    assert_eq!(notes.vault.head(), before);
    assert_eq!(notes.vault.read(&notes.berlin), "my day\n");
    assert!(!ui.shell().facts().git.as_ref().unwrap().conflict);
}

#[test]
fn a_closed_dialog_leaves_the_sync_stopped() {
    covers!("git-09", "git-07");
    let home = TestHome::new();
    let notes = texts(&home, "day\n", "my day\n", "their day\n");
    let mut ui = stopped(&home, &notes);
    ui.keys("escape");
    settle(&mut ui);
    assert!(!ui.shell().dialog_open());
    assert!(ui.says("Sync stopped on 1 conflict"));
    assert!(ui.shell().facts().git.as_ref().unwrap().conflict);
    ui.click("button", "Resolve conflicts");
    until_said(&mut ui, "Text conflict");
    // Another program resolves it: the list notices.
    let resolved = home.daemon().call(Call::GitAbort {
        vault: notes.vault.entry().id.clone(),
    });
    resolved.expect("an abort");
    until_said(&mut ui, "No sync is stopped on conflicts.");
    assert!(!ui.has("button", "Abort sync…"));
    ui.click("button", "Close");
    settle(&mut ui);
    assert!(!ui.says("Sync stopped"));
}

#[test]
fn a_push_that_fails_can_be_finished() {
    covers!("git-09");
    let home = TestHome::new();
    let notes = texts(&home, "day\n", "my day\n", "their day\n");
    let mut ui = stopped(&home, &notes);
    until_said(&mut ui, "Text conflict");
    let url = notes.remote.url().to_owned();
    let gone = format!("{url}.gone");
    std::fs::rename(&url, &gone).unwrap();
    ui.click("button", "Take mine");
    ui.until_shown("button", "Finish sync");
    assert!(ui.says("Every conflict is resolved."));
    assert!(alert(&ui).is_some(), "the reason is told");
    // It is still stopped, and the card leads back to it.
    ui.keys("escape");
    settle(&mut ui);
    assert!(!ui.shell().dialog_open());
    assert!(ui.says("Sync stopped on 1 conflict"));
    std::fs::rename(&gone, &url).unwrap();
    ui.click("button", "Resolve conflicts");
    ui.until_shown("button", "Finish sync");
    settle(&mut ui);
    ui.click("button", "Finish sync");
    ui.until("the dialog closes", |s| !s.dialog_open());
    assert_eq!(notes.remote.head(), notes.vault.head());
    assert_eq!(notes.remote.read(&notes.berlin), "my day\n");
}

#[test]
fn an_agent_merges_with_the_words_of_the_person() {
    covers!("git-09");
    let home = TestHome::new();
    let notes = texts(&home, "day\n", "my day\n", "their day\n");
    home.agent(json!({ "turns": [[
        { "do": "mcp_call", "tool": "git_resolve",
          "arguments": { "object": notes.berlin, "resolution": "ours" } },
        { "do": "text", "text": "Kept your day." },
    ]] }));
    let id = notes.vault.entry().id.clone();
    set_permission(home.dirs(), &id, AgentPermission::Auto).expect("allowed");
    let mut ui = stopped(&home, &notes);
    ui.until_shown("button", "Merge with agent…");
    ui.click("button", "Merge with agent…");
    until_said(
        &mut ui,
        "Comment for the agent (optional): how should it merge this conflict?",
    );
    assert!(!ui.has("button", "Merge with agent…"));
    // Escape leaves the comment and not the dialog.
    ui.keys("escape");
    settle(&mut ui);
    assert!(!ui.says("Comment for the agent"));
    assert!(ui.has("dialog", "Sync conflicts"));

    ui.click("button", "Merge with agent…");
    settle(&mut ui);
    scroll_to(&mut ui, "git-conflicts-comment-text");
    ui.type_text("git-conflicts-comment-text", "keep my ending 137");
    ui.keys("ctrl+enter");
    until(&mut ui, "the merge of the agent", |ui| {
        ui.has("button", "Finish sync")
    });
    ui.click("button", "Finish sync");
    until_synced(&mut ui, &notes);
    assert_eq!(notes.remote.read(&notes.berlin), "my day\n");

    // It got the list, the words of the person, and the page.
    let daemon = home.daemon();
    let vault = Some(id);
    let sessions = daemon.call(Call::SessionList { vault }).unwrap();
    let session = sessions[0]["id"].as_str().expect("a session").to_owned();
    let events = daemon.call(Call::SessionEvents {
        session,
        after_seq: None,
        limit: 137,
    });
    let events = events.unwrap().to_string();
    assert!(
        events.contains("A sync of this vault stopped on 1 conflict."),
        "{events}"
    );
    assert!(events.contains("My instructions for this merge:"));
    assert!(events.contains("keep my ending 137"));
    assert!(events.contains(&notes.berlin));
}

#[test]
fn without_an_agent_the_person_decides() {
    covers!("git-09");
    let home = TestHome::new();
    let notes = texts(&home, "day\n", "my day\n", "their day\n");
    let mut ui = stopped(&home, &notes);
    for _ in 0..30 {
        ui.frame(0.1);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!ui.has("button", "Merge with agent…"));
}

#[test]
fn a_finger_decides_every_place() {
    let home = TestHome::new();
    home.agent(json!({}));
    let notes = texts(
        &home,
        &long("first", "last"),
        &long("my first", "my last"),
        &long("their first", "their last"),
    );
    let mut ui = stopped(&home, &notes);
    ui.until_shown("button", "Merge with agent…");
    ui.phone();
    settle(&mut ui);
    ui.fits_fingers("the conflicts");
    for key in ["abort", "agent", "close"] {
        in_reach(&ui, &format!("git-conflicts-{key}"), 640.0);
    }

    ui.tap("button", "Abort sync…");
    settle(&mut ui);
    ui.fits_fingers("the question");
    for key in ["abort-yes", "keep", "close"] {
        in_reach(&ui, &format!("git-conflicts-{key}"), 640.0);
    }
    ui.tap("button", "Keep");
    settle(&mut ui);

    ui.tap("button", "Merge with agent…");
    settle(&mut ui);
    ui.fits_fingers("the comment");
    bring(&mut ui, "git-conflicts-agent-cancel");
    ui.tap_key("git-conflicts-agent-cancel");
    settle(&mut ui);
    assert!(!ui.says("Comment for the agent"));

    let key = |what: &str| format!("git-{what}-{}", notes.berlin);
    for (button, said) in [
        ("accept-0", "1 of 2 decided"),
        ("reject-1", "2 of 2 decided"),
    ] {
        bring(&mut ui, &key(button));
        ui.tap_key(&key(button));
        settle(&mut ui);
        assert!(ui.says(said));
    }
    ui.fits_fingers("what is decided");
    bring(&mut ui, &key("use"));
    ui.tap_key(&key("use"));
    take_my_readme(&mut ui);
    until_synced(&mut ui, &notes);
    assert_eq!(
        notes.remote.read(&notes.berlin),
        long("their first", "my last")
    );
}
