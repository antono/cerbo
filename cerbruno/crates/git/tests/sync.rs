//! Sync with a remote, and what the app says about changes there.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use cerbo_core::git::lfs::is_not_downloaded;
use cerbo_core::rpc::Call;
use cerbruno_git::PLUGIN;
use cerbruno_shell::{Event, Plugin, Shell, Viewer};
use cerbruno_testkit::{GitRemote, TestHome, Ui, covers, fixtures};
use common::{
    Synced, alert, changes, in_reach, open, open_page, run, settle, synced, synced_with, type_on,
    until, until_said,
};
use rune::{Tx, el};

/// The daemon looks at remotes every second instead of every few minutes.
const OFTEN: &[(&str, &str)] = &[("CERBO_TEST_FETCH_INTERVAL_MS", "1000")];

/// Commits of another computer, each a new page, pushed.
fn pages_elsewhere(notes: &Synced, titles: &[&str]) -> Vec<String> {
    let laptop = notes.remote.laptop();
    let page = |title: &&str| {
        let page = laptop.page(title, "137\n");
        laptop.commit(&format!("Add {title}"));
        page
    };
    let pages = titles.iter().map(page).collect();
    laptop.push();
    pages
}

fn focus(ui: &mut Ui, focused: bool) {
    ui.rt
        .update(move |s, tx| s.emit(Event::Focused(focused), tx));
    ui.frame(0.0);
}

fn card(ui: &Ui, vault: &str) -> String {
    ui.look(&format!("git-card-{vault}"))
        .label
        .unwrap_or_default()
}

#[test]
fn sync_brings_what_others_wrote() {
    covers!("git-06", "git-04");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let mut ui = open(&home, &notes.vault);
    run(&mut ui, "git.sync");
    until_said(&mut ui, "Already up to date.");

    let pages = pages_elsewhere(&notes, &["Rome"]);
    run(&mut ui, "git.sync");
    until_said(&mut ui, "Synced: 1 new commit pulled.");
    assert_eq!(notes.vault.read(&pages[0]), "137\n");
    let rome = pages[0].clone();
    ui.until("the page is in the list", |s| {
        s.objects().entry(&rome).is_some()
    });
    assert_eq!(notes.vault.head(), notes.remote.head());
}

#[test]
fn both_sides_are_merged_and_pushed() {
    covers!("git-06");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let laptop = notes.remote.laptop();
    let rome = laptop.page("Rome", "137\n");
    laptop.commit("Add Rome");
    laptop.push();
    notes.vault.write(&notes.berlin, "day one\nday two\n");
    notes.vault.commit("Edit Berlin");
    let mut ui = open(&home, &notes.vault);
    run(&mut ui, "git.sync");
    until_said(&mut ui, "Synced: 1 new commit merged and pushed.");
    assert_eq!(notes.remote.head(), notes.vault.head());
    assert_eq!(notes.remote.read(&notes.berlin), "day one\nday two\n");
    assert_eq!(notes.vault.read(&rome), "137\n");
}

#[test]
fn changes_are_committed_before_a_sync() {
    covers!("git-06");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let before = notes.remote.head();
    let mut ui = open_page(&home, &notes.vault, &notes.berlin);
    // Not even saved yet.
    type_on(&mut ui, "day two\n");
    run(&mut ui, "git.sync");
    ui.until_shown("dialog", "Commit & sync");
    ui.until_shown("button", "Commit only");
    assert_eq!(notes.remote.head(), before);
    ui.keys("ctrl+enter");
    until_said(&mut ui, "Synced: local commits pushed.");
    assert_eq!(notes.remote.read(&notes.berlin), "day one\nday two\n");
}

#[test]
fn an_attachment_that_is_missing_comes_with_the_next_sync() {
    covers!("git-06", "git-33");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let laptop = notes.remote.laptop();
    let files = laptop.attachments();
    laptop.commit("Add files");
    laptop.push();
    // The remote has the commit, but lost what is in the files.
    let stored = std::path::Path::new(notes.remote.url()).join("lfs");
    let lost = stored.with_extension("lost");
    std::fs::rename(&stored, &lost).unwrap();

    let mut ui = open(&home, &notes.vault);
    run(&mut ui, "git.sync");
    until_said(
        &mut ui,
        "Synced: 1 new commit pulled. 2 attachments are not downloaded yet; the next sync tries \
         again.",
    );
    let dot = notes.vault.object(files.image).join("dot.png");
    let paper = notes.vault.object(files.pdf).join("paper.pdf");
    assert!(is_not_downloaded(&dot) && is_not_downloaded(&paper));
    settle(&mut ui);
    assert_eq!(changes(&ui), 0, "nothing to commit");

    std::fs::rename(&lost, &stored).unwrap();
    let reloads = |ui: &Ui| {
        let heard = ui.heard().iter();
        heard.filter(|e| matches!(e, Event::ObjectsChanged)).count()
    };
    let before = reloads(&ui);
    run(&mut ui, "git.sync");
    until_said(&mut ui, "Already up to date.");
    assert!(!ui.says("not downloaded"));
    assert_eq!(std::fs::read(&dot).unwrap(), fixtures::PNG);
    assert!(std::fs::read(&paper).unwrap().starts_with(b"%PDF"));
    until(&mut ui, "a look at the files", |ui| reloads(ui) > before);
    settle(&mut ui);
    assert_eq!(changes(&ui), 0);
}

#[test]
fn a_sync_is_a_look_at_the_remote_too() {
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    // The daemon does not look by itself.
    let file = notes.vault.path().join("cerbo.toml");
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("\n[git]\nfetch_interval_minutes = 0\n");
    std::fs::write(&file, text).unwrap();
    notes.vault.git(&["commit", "-qam", "No fetches"]);
    let mut ui = open(&home, &notes.vault);
    let help = |ui: &Ui| ui.look("git-status").help.unwrap_or_default();
    assert!(help(&ui).ends_with("last fetch never"), "{}", help(&ui));
    run(&mut ui, "git.sync");
    until_said(&mut ui, "Synced: local commits pushed.");
    until(&mut ui, "the time of the sync", |ui| {
        help(ui).ends_with("last fetch just now")
    });
}

#[test]
fn a_sync_without_a_name_does_not_run() {
    covers!("git-05", "git-06");
    let home = TestHome::new();
    let notes = synced(&home);
    pages_elsewhere(&notes, &["Rome"]);
    let before = notes.vault.head();
    let mut ui = open(&home, &notes.vault);
    // Twice at once is one question.
    run(&mut ui, "git.sync");
    run(&mut ui, "git.sync");
    ui.until_shown("button", "Save and sync");
    settle(&mut ui);
    assert!(ui.says("Before the sync, give the name and email"));
    ui.click_key("git-identity-cancel");
    settle(&mut ui);
    assert!(!ui.shell().dialog_open());
    assert!(ui.shell().facts().git.as_ref().is_some_and(|g| !g.syncing));
    assert_eq!(notes.vault.head(), before);
}

#[test]
fn a_failed_sync_can_be_tried_again() {
    covers!("git-06", "git-07");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let mut ui = open(&home, &notes.vault);
    let url = notes.remote.url().to_owned();
    let gone = format!("{url}.gone");
    std::fs::rename(&url, &gone).unwrap();
    run(&mut ui, "git.sync");
    ui.until_shown("button", "Try again");
    assert!(alert(&ui).is_some(), "the error is read aloud");
    // The round button of a page is below it, 44 high and 16 from the edge.
    ui.resize(1100.0, 760.0);
    let [_, y, _, height] = ui.look("git-cards").rect;
    assert!(y + height <= 760.0 - 60.0, "{y} + {height}");
    std::fs::rename(&gone, &url).unwrap();
    ui.click("button", "Try again");
    until_said(&mut ui, "Already up to date.");
    assert!(!ui.has("button", "Try again"));
    ui.click("button", "Later");
    ui.frame(0.0);
    assert!(!ui.shows("git-cards"));
}

#[test]
fn only_good_news_goes_away_by_itself() {
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let mut ui = open(&home, &notes.vault);
    run(&mut ui, "git.sync");
    until_said(&mut ui, "Already up to date.");
    ui.frame(5.0);
    assert!(ui.says("Already up to date."), "there is time to read it");
    ui.frame(4.0);
    settle(&mut ui);
    assert!(!ui.shows("git-cards"));

    std::fs::rename(notes.remote.url(), format!("{}.gone", notes.remote.url())).unwrap();
    run(&mut ui, "git.sync");
    ui.until_shown("button", "Try again");
    ui.frame(60.0);
    settle(&mut ui);
    assert!(ui.has("button", "Try again"));
}

/// How often the page under the cards was pressed.
static PRESSES: AtomicUsize = AtomicUsize::new(0);

/// A page that is one large button.
static PAGE: Plugin = Plugin {
    name: "page",
    viewers: &[Viewer {
        id: "object",
        fits: |_, t| t.about().map(|_| 1),
        view: |_, _, _| {
            let press = |_: &mut Shell, _: &mut Tx| {
                PRESSES.fetch_add(1, Ordering::SeqCst);
            };
            el().key("under").w_full().h_full().on_press(press)
        },
        header: None,
        tabs: &[],
    }],
    ..Plugin::EMPTY
};

#[test]
fn a_click_on_a_card_does_not_reach_the_page_under_it() {
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    home.install_daemon();
    let mut ui = Ui::open_page(&home, &notes.vault, &notes.berlin, &[&PLUGIN, &PAGE]);
    ui.until("the git status", |s| s.facts().git.is_some());
    run(&mut ui, "git.sync");
    until_said(&mut ui, "Already up to date.");
    let id = &notes.vault.entry().id;
    let [x, y, width, height] = ui.look(&format!("git-card-{id}")).rect;
    let place = (x + width / 2.0, y + height - 5.0);
    ui.click_at(place.0, place.1);
    // Its edges and its words too, but not "Later" at the top right.
    for across in [0.02, 0.05, 0.5, 0.8] {
        for down in [0.05, 0.3, 0.5, 0.7, 0.95] {
            ui.click_at(x + width * across, y + height * down);
            assert_eq!(PRESSES.load(Ordering::SeqCst), 0, "{across} {down}");
        }
    }
    assert!(ui.says("Already up to date."), "a click does not close it");
    ui.click("button", "Later");
    settle(&mut ui);
    ui.click_at(place.0, place.1);
    assert_eq!(PRESSES.load(Ordering::SeqCst), 1, "the page is there");
}

#[test]
fn a_failed_sync_is_told_above_a_dialog() {
    let home = TestHome::new();
    home.git_identity();
    let notes = synced_with(&home, GitRemote::over_http);
    let id = notes.vault.entry().id.clone();
    let mut ui = open(&home, &notes.vault);
    fail_under_a_dialog(&mut ui, &notes);
    assert!(ui.says("There is no repository at this address, or you may not see it."));
    assert!(ui.has("dialog", "Git credentials"));

    // It can be closed, and the dialog stays.
    settle(&mut ui);
    ui.click_key(&format!("git-failure-close-{id}"));
    settle(&mut ui);
    assert!(!ui.says("Could not sync"));
    assert!(ui.has("dialog", "Git credentials"));
}

/// A sync that fails while the dialog of the credentials hides its card. Then
/// the address of the remote is right again.
fn fail_under_a_dialog(ui: &mut Ui, notes: &Synced) {
    let right = notes.remote.url();
    let wrong = right.replace("notes", "recipes");
    assert_ne!(right, wrong);
    notes
        .vault
        .git(&["remote", "set-url", "origin", wrong.as_str()]);
    let id = &notes.vault.entry().id;
    let busy = notes.remote.busy();
    run(ui, "git.sync");
    until(ui, "the sync", |ui| ui.shows(&format!("git-card-{id}")));
    assert_eq!(card(ui, id), "Syncing…");
    run(ui, "git.credentials");
    ui.until_shown("dialog", "Git credentials");
    drop(busy);
    until_said(ui, "Could not sync");
    notes.vault.git(&["remote", "set-url", "origin", right]);
}

#[test]
fn the_message_above_a_dialog_goes_with_it() {
    covers!("git-07");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced_with(&home, GitRemote::over_http);
    let mut ui = open(&home, &notes.vault);
    fail_under_a_dialog(&mut ui, &notes);
    ui.keys("escape");
    settle(&mut ui);
    assert!(!ui.shell().dialog_open());
    assert!(!ui.says("Could not sync"), "the card says it now");
    assert!(ui.has("button", "Try again"));

    // Another dialog does not bring it back.
    run(&mut ui, "git.credentials");
    settle(&mut ui);
    assert!(!ui.says("Could not sync"));
    ui.keys("escape");
    settle(&mut ui);
    ui.click("button", "Try again");
    until_said(&mut ui, "Already up to date.");
    assert!(!ui.says("Could not sync"));
}

#[test]
fn new_commits_on_the_remote_are_announced_once() {
    covers!("git-07");
    let home = TestHome::with_env(OFTEN);
    home.git_identity();
    let notes = synced(&home);
    let id = notes.vault.entry().id.clone();
    let mut ui = open(&home, &notes.vault);
    let titles = ["One", "Two", "Three", "Four", "Five", "Six", "Seven"];
    let pages = pages_elsewhere(&notes, &titles);
    until_said(&mut ui, "7 new commits on main");
    assert_eq!(card(&ui, &id), "7 new commits on main");
    assert!(ui.says("• Add Seven") && ui.says("• Add Three"));
    assert!(!ui.says("• Add Two"));
    assert!(ui.says("and 2 more"));
    ui.until("the button", |s| {
        s.facts().git.as_ref().unwrap().behind == Some(7)
    });

    // The same head is not told again.
    ui.click("button", "Later");
    ui.frame(0.0);
    assert!(!ui.shows("git-cards"));
    for _ in 0..30 {
        ui.frame(0.1);
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!ui.shows("git-cards"), "it was told already");
    }

    // A newer one is.
    edit_elsewhere(&notes, "one more\n");
    until_said(&mut ui, "8 new commits on main");
    ui.click("button", "Sync");
    until_said(&mut ui, "Synced: 8 new commits pulled.");
    assert!(!ui.says("new commits on main"));
    assert_eq!(notes.vault.read(&pages[0]), "137\n");
    assert_eq!(notes.vault.read(&notes.berlin), "one more\n");
}

/// One more commit from the computer that has a clone already: "Berlin" with
/// another text.
fn edit_elsewhere(notes: &Synced, text: &str) {
    let work = std::path::Path::new(notes.remote.url());
    let clone = work.ancestors().nth(2).unwrap().join("laptop");
    let folder = std::fs::read_dir(clone)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "cerbo"));
    let folder = folder.expect("the clone");
    let page = notes.vault.object(&notes.berlin);
    let page = page.strip_prefix(notes.vault.path()).expect("in the vault");
    std::fs::write(folder.join(page).join("page.md"), text).unwrap();
    for args in [&["commit", "-qam", "One more"][..], &["push", "-q"][..]] {
        let done = std::process::Command::new("git")
            .args(["-c", "user.name=Bo", "-c", "user.email=bo@example.com"])
            .args(args)
            .current_dir(&folder)
            .status();
        assert!(done.unwrap().success());
    }
}

#[test]
fn a_vault_that_is_not_open_is_named() {
    covers!("git-07");
    let home = TestHome::with_env(OFTEN);
    home.git_identity();
    let notes = synced(&home);
    let id = notes.vault.entry().id.clone();
    let other = home.vault("work");
    other.page("Plans", "137\n");
    other.git_init();
    let mut ui = open(&home, &other);
    let pages = pages_elsewhere(&notes, &["Rome"]);
    until_said(&mut ui, "notes: 1 new commit on main");
    ui.click("button", "Sync");
    until_said(&mut ui, "Synced: 1 new commit pulled.");
    assert_eq!(card(&ui, &id), "notes: Sync");
    assert_eq!(notes.vault.read(&pages[0]), "137\n");
    assert_eq!(ui.shell().vault().unwrap().name, "work");
}

#[test]
fn changes_of_a_vault_that_is_not_open_stay_uncommitted() {
    covers!("git-07");
    let home = TestHome::with_env(OFTEN);
    home.git_identity();
    let notes = synced(&home);
    notes.vault.write(&notes.berlin, "day one\nday two\n");
    let other = home.vault("work");
    other.page("Plans", "137\n");
    other.git_init();
    let mut ui = open(&home, &other);
    pages_elsewhere(&notes, &["Rome"]);
    until_said(&mut ui, "notes: 1 new commit on main");
    let before = notes.vault.head();
    ui.click("button", "Sync");
    until(&mut ui, "the refusal", |ui| alert(ui).is_some());
    assert!(!ui.has("button", "Commit first…"), "that vault is not open");
    assert!(!ui.shell().dialog_open());
    assert_eq!(notes.vault.head(), before);

    // Once it is open, the card leads to the commit it needs.
    let id = notes.vault.entry().id.clone();
    ui.rt.update(move |s, tx| s.open_vault(id, None, tx));
    ui.until("the vault and its status", |s| {
        s.vault().is_some_and(|v| v.name == "notes") && s.facts().git.is_some()
    });
    settle(&mut ui);
    ui.click("button", "Commit first…");
    ui.until_shown("dialog", "Commit & sync");
    ui.until_shown("listitem", "Berlin: edited");
    assert!(!ui.shows("git-cards"), "the dialog takes its place");
    assert_eq!(notes.vault.head(), before, "nothing without a yes");
}

#[test]
fn a_card_shows_that_it_works() {
    covers!("git-07", "git-01");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let id = notes.vault.entry().id.clone();
    let mut ui = open(&home, &notes.vault);
    run(&mut ui, "git.sync");
    until(&mut ui, "the sync", |ui| {
        ui.shows(&format!("git-card-{id}"))
    });
    assert_eq!(card(&ui, &id), "Syncing…");
    assert!(ui.look(&format!("git-later-{id}")).disabled);
    assert!(ui.shell().facts().git.as_ref().unwrap().syncing);
    until_said(&mut ui, "Already up to date.");
    assert!(!ui.look(&format!("git-later-{id}")).disabled);
    assert!(!ui.shell().facts().git.as_ref().unwrap().syncing);
}

#[test]
fn the_desktop_tells_when_the_window_is_away() {
    covers!("git-08");
    let home = TestHome::with_env(OFTEN);
    let desktop = home.desktop();
    home.git_identity();
    let notes = synced(&home);
    let mut ui = open(&home, &notes.vault);
    focus(&mut ui, false);
    pages_elsewhere(&notes, &["One", "Two", "Three", "Four"]);
    until(&mut ui, "a notification", |_| {
        !desktop.notifications().is_empty()
    });
    let first = desktop.notifications().remove(0);
    assert_eq!(first.title, "notes: 4 new commits on main");
    let text = "• Add Four\n• Add Three\n• Add Two\nand 1 more\nOpen Cerbo to sync.";
    assert_eq!(first.text, text);

    // A newer head changes the same notification.
    edit_elsewhere(&notes, "one more\n");
    let newest = |title: &str| {
        let last = desktop.notifications().pop();
        last.filter(|n| n.title == title).map(|n| n.id)
    };
    until(&mut ui, "the change", |_| {
        newest("notes: 5 new commits on main").is_some()
    });
    assert_eq!(newest("notes: 5 new commits on main"), Some(first.id));

    // Whoever looks at the window has read it: the next one is new.
    focus(&mut ui, true);
    focus(&mut ui, false);
    edit_elsewhere(&notes, "yet more\n");
    until(&mut ui, "a new one", |_| {
        newest("notes: 6 new commits on main").is_some()
    });
    assert_ne!(newest("notes: 6 new commits on main"), Some(first.id));
}

#[test]
fn a_focused_window_is_enough() {
    covers!("git-08");
    let home = TestHome::with_env(OFTEN);
    let desktop = home.desktop();
    home.git_identity();
    let notes = synced(&home);
    let mut ui = open(&home, &notes.vault);
    pages_elsewhere(&notes, &["One"]);
    until_said(&mut ui, "1 new commit on main");
    for _ in 0..20 {
        ui.frame(0.1);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(desktop.notifications().is_empty());
}

#[test]
fn a_sync_stopped_before_the_start_is_shown() {
    covers!("git-09");
    let home = TestHome::with_env(OFTEN);
    home.git_identity();
    let notes = synced(&home);
    let laptop = notes.remote.laptop();
    laptop.write(&notes.berlin, "their day\n");
    laptop.commit("Theirs");
    laptop.push();
    notes.vault.write(&notes.berlin, "my day\n");
    notes.vault.commit("Mine");
    let report = home.daemon().call(Call::GitSync {
        vault: notes.vault.entry().id.clone(),
        merge_only: false,
        start: None,
        auth: None,
        ssh: None,
    });
    assert_eq!(report.unwrap()["status"], "conflicts");
    let mut ui = open(&home, &notes.vault);
    until_said(&mut ui, "Sync stopped on 1 conflict");
    assert!(ui.shell().facts().git.as_ref().unwrap().conflict);
    until(&mut ui, "the button", |ui| {
        ui.has("button", "Resolve conflicts")
    });
    settle(&mut ui);
    ui.click("button", "Resolve conflicts");
    until_said(&mut ui, "Text conflict");
}

#[test]
fn a_finger_closes_a_message_and_tries_again() {
    let home = TestHome::new();
    home.git_identity();
    let notes = synced_with(&home, GitRemote::over_http);
    let id = notes.vault.entry().id.clone();
    let mut ui = open(&home, &notes.vault);
    fail_under_a_dialog(&mut ui, &notes);
    ui.phone();
    settle(&mut ui);
    ui.fits_fingers("the message");
    let bar = ui.look("toolbar").rect;
    let message = ui.look("git-failures").rect;
    assert_eq!(
        message[1],
        bar[1] + bar[3] + 16.0,
        "it is below the toolbar"
    );
    ui.tap_key(&format!("git-failure-close-{id}"));
    settle(&mut ui);
    assert!(!ui.says("Could not sync"));
    ui.tap("button", "Done");
    settle(&mut ui);
    assert!(!ui.shell().dialog_open());

    ui.fits_fingers("the card");
    // The round button of a page is below it.
    in_reach(&ui, &format!("git-card-sync-{id}"), 640.0 - 60.0);
    ui.tap("button", "Try again");
    until_said(&mut ui, "Already up to date.");
    settle(&mut ui);
    ui.tap("button", "Later");
    settle(&mut ui);
    assert!(!ui.shows("git-cards"));
}
