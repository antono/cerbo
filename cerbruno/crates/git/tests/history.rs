//! What became of the pages: the History tab and the history of the vault.

mod common;

use cerbo_core::page;
use cerbruno_git::PLUGIN;
use cerbruno_shell::{DiffSource, How, Plugin, Target, Viewer};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers, fixtures};
use common::{bring, changes, open_page, settle, synced, type_on, until, until_said};
use rune::el;

/// Stands for the views of the objects, which decide about the tabs.
static VIEWS: Plugin = Plugin {
    name: "views",
    viewers: &[Viewer {
        id: "object",
        fits: |_, t| t.about().map(|_| 1),
        view: |s, _, _| el().key(format!("view-{}", s.target().uuid().unwrap_or_default())),
        header: None,
        tabs: &["history"],
    }],
    ..Plugin::EMPTY
};

/// The app with the History tab of an object.
fn open_tab(home: &TestHome, vault: &TestVault, object: &str) -> Ui {
    home.install_daemon();
    let mut ui = Ui::open(home, vault, &[&PLUGIN, &VIEWS]);
    ui.until("the vault", |s| s.objects().iter().next().is_some());
    show(&mut ui, object);
    ui.rt.update(|s, _| s.show_tab(Some("history")));
    ui.until("the tab", |s| s.tab() == Some("history"));
    ui
}

fn show(ui: &mut Ui, object: &str) {
    let target = Target::object(object);
    ui.rt.update(move |s, tx| s.open(target, How::Push, tx));
    let object = object.to_owned();
    ui.until("the object", |s| s.target().uuid() == Some(&object));
}

/// The subjects on screen, from the first.
fn subjects(ui: &Ui) -> Vec<String> {
    let elements = ui.rt.elements().into_iter();
    elements
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|k| k.starts_with("git-commit-"))
        })
        .filter_map(|e| e.label)
        .collect()
}

fn diff(ui: &Ui) -> (String, Vec<(String, String, String)>) {
    let Target::Diff(DiffSource::Given { title, files, .. }) = ui.shell().target() else {
        panic!("no comparison: {:?}", ui.shell().target());
    };
    let files = files.iter();
    let files = files.map(|f| (f.path.clone(), f.before.clone(), f.after.clone()));
    (title.clone(), files.collect())
}

fn until_diff(ui: &mut Ui) {
    ui.until("the comparison", |s| matches!(s.target(), Target::Diff(_)));
}

fn write_and_commit(vault: &TestVault, page: &str, text: &str, message: &str) -> String {
    vault.write(page, text);
    vault.commit(message)
}

#[test]
fn the_tab_lists_the_commits_of_the_object() {
    covers!("git-10");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    write_and_commit(
        vault,
        &notes.berlin,
        "day two\n",
        "Second day\n\nIt rained.",
    );
    let rome = vault.page("Rome", "137\n");
    vault.commit("Rome is new");
    page::page_update_title(vault.ctx(), notes.berlin.clone(), "Berlin 2".into()).unwrap();
    let renamed = vault.commit("A better title");
    let mut ui = open_tab(&home, vault, &notes.berlin);
    until_said(&mut ui, "A better title");
    let shown = subjects(&ui);
    assert_eq!(shown.len(), 3, "{shown:?}");
    assert_eq!(shown[..2], ["A better title", "Second day"]);
    assert!(ui.says("Somebody · just now"));
    assert!(
        ui.look(&format!("git-commit-{renamed}"))
            .help
            .unwrap()
            .starts_with(&renamed[..7])
    );
    assert!(!ui.says("It rained."));

    // Several are open at once.
    ui.click("button", "Second day");
    ui.click("button", "A better title");
    assert!(ui.says("It rained."));
    assert!(ui.says(&renamed[..10]));
    let previews = ui.rt.find_all_by_role("button", "Preview");
    assert_eq!(previews.len(), 2);
    ui.click("button", "A better title");
    assert!(!ui.says(&renamed[..10]) && ui.says("It rained."));

    // What is not committed is on top, and new commits come by themselves.
    vault.write(&notes.berlin, "day three\n");
    until_said(&mut ui, "Uncommitted: edited");
    vault.commit("Third day");
    until_said(&mut ui, "Third day");
    until(&mut ui, "nothing uncommitted", |ui| {
        !ui.says("Uncommitted:")
    });

    show(&mut ui, &rome);
    until_said(&mut ui, "Rome is new");
    assert_eq!(subjects(&ui), ["Rome is new"]);
    let new = vault.page("Oslo", "137\n");
    ui.until("the page", |s| s.objects().entry(&new).is_some());
    show(&mut ui, &new);
    until_said(&mut ui, "No commits have changed this note yet.");
    until_said(&mut ui, "Uncommitted: created");
}

#[test]
fn a_rename_shows_both_titles() {
    covers!("git-10");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    page::page_update_title(vault.ctx(), notes.berlin.clone(), "Berlin 2".into()).unwrap();
    // Only a message of Cerbo tells about it.
    let commit = home.daemon().call(cerbo_core::rpc::Call::GitCommit {
        vault: vault.entry().id.clone(),
        body: None,
        exit: false,
        expected: None,
        deadline_ms: None,
    });
    assert_eq!(commit.unwrap()["committed"], true);
    let mut ui = open_tab(&home, vault, &notes.berlin);
    until_said(&mut ui, "Berlin → Berlin 2");
}

#[test]
fn a_preview_compares_the_commit_with_the_one_before() {
    covers!("git-10");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let commit = write_and_commit(vault, &notes.berlin, "day two\n", "Second day");
    write_and_commit(vault, &notes.berlin, "day three\n", "Third day");
    let mut ui = open_tab(&home, vault, &notes.berlin);
    until_said(&mut ui, "Second day");
    ui.click("button", "Second day");
    settle(&mut ui);
    ui.click("button", "Preview");
    until_diff(&mut ui);
    let (title, files) = diff(&ui);
    assert_eq!(title, format!("Changes in {} · Second day", &commit[..7]));
    assert_eq!(files[0].0, "page.md");
    assert_eq!(files[0].1, "day one\n");
    assert_eq!(files[0].2, "day two\n");
    assert!(ui.shell().can_go_back());

    // The list stays beside it, for the next commit.
    settle(&mut ui);
    assert_eq!(ui.shell().target().about(), Some(notes.berlin.as_str()));
    assert_eq!(ui.shell().tab(), Some("history"));
    assert_eq!(subjects(&ui)[..2], ["Third day", "Second day"]);
    assert!(ui.has("button", "Restore"), "the commit is still open");
    ui.click("button", "Second day");
    ui.click("button", "Third day");
    settle(&mut ui);
    ui.click("button", "Preview");
    ui.until("the next comparison", |s| {
        let Target::Diff(DiffSource::Given { title, .. }) = s.target() else {
            return false;
        };
        title.ends_with("Third day")
    });
}

#[test]
fn an_attachment_can_only_be_restored() {
    covers!("git-10", "git-12");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let files = notes.vault.attachments();
    notes.vault.commit("Files");
    let mut ui = open_tab(&home, &notes.vault, files.image);
    until_said(&mut ui, "Files");
    ui.click("button", "Files");
    assert!(ui.has("button", "Restore") && !ui.has("button", "Preview"));
}

#[test]
fn an_older_attachment_comes_back() {
    covers!("git-12");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let files = vault.attachments();
    let old = vault.commit("Files");
    let dot = vault.object(files.image).join("dot.png");
    std::fs::write(&dot, b"137 other bytes").unwrap();
    let newest = vault.commit("Another dot");
    let mut ui = open_tab(&home, vault, files.image);
    until_said(&mut ui, "Another dot");
    ui.click("button", "Files");
    settle(&mut ui);
    ui.click_key(&format!("git-restore-{old}"));
    until(&mut ui, "a third commit", |ui| subjects(ui).len() == 3);
    assert_eq!(std::fs::read(&dot).unwrap(), fixtures::PNG);
    assert_eq!(vault.git(&["rev-parse", "HEAD^"]).trim(), newest);
    until(&mut ui, "a clean vault", |ui| changes(ui) == 0);
}

#[test]
fn an_older_database_comes_back_with_all_its_files() {
    covers!("git-10", "git-12");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let library = vault.library();
    let old = vault.commit("The library");
    let file = |name: &str| vault.object(library.database).join(name);
    let known = ["schema.toml", "tables/authors.csv", "tables/books.csv"];
    let read = |name: &str| std::fs::read_to_string(file(name)).unwrap();
    let before = known.map(read);
    for (name, text) in known.iter().zip(&before) {
        let more = match *name {
            "schema.toml" => {
                "\n[[table]]\nname = \"loans\"\n[[table.column]]\nname = \"id\"\n\
                 [[table.column]]\nname = \"who\"\n"
            }
            "tables/authors.csv" => "a137,Somebody\n",
            _ => "b137,Fiasco,a1,137,\n",
        };
        std::fs::write(file(name), format!("{text}{more}")).unwrap();
    }
    std::fs::write(file("tables/loans.csv"), "id,who\nl1,Ann\n").unwrap();
    let newest = vault.commit("Loans");

    let mut ui = open_tab(&home, vault, library.database);
    until_said(&mut ui, "Loans");
    ui.click("button", "The library");
    settle(&mut ui);
    ui.click_key(&format!("git-restore-{old}"));
    until(&mut ui, "a third commit", |ui| subjects(ui).len() == 3);
    assert_eq!(known.map(read), before);
    assert!(!file("tables/loans.csv").exists(), "it was not there then");
    assert_eq!(vault.git(&["rev-parse", "HEAD^"]).trim(), newest);
    until(&mut ui, "a clean vault", |ui| changes(ui) == 0);

    // The version that was replaced is still there to look at.
    ui.click("button", "The library");
    ui.click("button", "Loans");
    settle(&mut ui);
    ui.click("button", "Preview");
    until_diff(&mut ui);
    let (title, files) = diff(&ui);
    assert_eq!(title, format!("Changes in {} · Loans", &newest[..7]));
    let paths: Vec<&str> = files.iter().map(|(path, ..)| path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "schema.toml",
            "tables/authors.csv",
            "tables/books.csv",
            "tables/loans.csv"
        ]
    );
    assert!(files[2].2.contains("Fiasco") && !files[2].1.contains("Fiasco"));
    assert_eq!(files[3].1, "");
}

#[test]
fn without_git_there_is_no_history() {
    covers!("git-10");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "137\n");
    let mut ui = open_tab(&home, &vault, &berlin);
    until_said(&mut ui, "This vault is not in git, so it keeps no history.");
}

#[test]
fn an_older_version_comes_back_as_a_new_commit() {
    covers!("git-12");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let old = write_and_commit(vault, &notes.berlin, "day two\n", "Second day");
    let newest = write_and_commit(vault, &notes.berlin, "day three\n", "Third day");
    let mut ui = open_tab(&home, vault, &notes.berlin);
    until_said(&mut ui, "Second day");
    ui.click("button", "Second day");
    settle(&mut ui);
    ui.click("button", "Restore");
    until(&mut ui, "a third commit", |ui| subjects(ui).len() == 4);
    assert_eq!(vault.read(&notes.berlin), "day two\n");
    let parent = vault.git(&["rev-parse", "HEAD^"]);
    assert_eq!(parent.trim(), newest, "history stays");
    ui.until("the open text", |s| {
        s.doc().is_some_and(|d| d.text() == "day two\n")
    });

    // Changes that are not committed would be lost, so it asks.
    type_on(&mut ui, "and more\n");
    let before = vault.head();
    ui.click_key(&format!("git-restore-{old}"));
    until_said(&mut ui, "Restore this version?");
    let words = format!(
        "The note has uncommitted changes. Restoring {} replaces them with the note as that \
         commit left it, and commits it as a new commit. Committed history stays.",
        &old[..7]
    );
    assert!(ui.says(&words));
    ui.click_key("confirm-no");
    settle(&mut ui);
    assert_eq!(vault.head(), before);
    assert_eq!(vault.read(&notes.berlin), "day two\nand more\n");

    write_and_commit(vault, &notes.berlin, "day four\n", "Fourth day");
    until_said(&mut ui, "Fourth day");
    ui.until("the text of the commit", |s| {
        s.doc().is_some_and(|d| d.text() == "day four\n")
    });
    type_on(&mut ui, "and more\n");
    ui.click_key(&format!("git-restore-{old}"));
    until(&mut ui, "the question", |ui| {
        ui.has("button", "Replace and restore")
    });
    ui.click("button", "Replace and restore");
    ui.until("the old text", |s| {
        s.doc().is_some_and(|d| d.text() == "day two\n")
    });
    assert_eq!(vault.read(&notes.berlin), "day two\n");
    until(&mut ui, "a clean vault", |ui| changes(ui) == 0);
}

/// The last known status says that nothing changed, but nobody can confirm it.
#[test]
fn a_restore_asks_when_git_does_not_answer() {
    covers!("git-12");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let old = write_and_commit(vault, &notes.berlin, "day two\n", "Second day");
    write_and_commit(vault, &notes.berlin, "day three\n", "Third day");
    let mut ui = open_tab(&home, vault, &notes.berlin);
    until_said(&mut ui, "Second day");
    ui.click("button", "Second day");
    settle(&mut ui);
    assert_eq!(changes(&ui), 0);

    std::fs::remove_file(home.path().join("cerboid")).unwrap();
    home.daemon_if_any().stop();
    type_on(&mut ui, "and more\n");
    ui.click_key(&format!("git-restore-{old}"));
    until_said(&mut ui, "Restore this version?");
    assert!(ui.says("Cerbo could not find out whether the note has uncommitted changes."));
    ui.click_key("confirm-no");
    settle(&mut ui);
    assert_eq!(vault.read(&notes.berlin), "day three\nand more\n");
}

fn open_history(ui: &mut Ui) {
    ui.click("button", "Vault history");
    ui.until("the history", |s| *s.target() == Target::History);
    until_said(ui, "Commits");
}

#[test]
fn the_toolbar_opens_and_closes_the_history() {
    covers!("git-13");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let mut ui = open_page(&home, &notes.vault, &notes.berlin);
    let berlin = notes.berlin.clone();
    let calm = ui.look("git-vault-history-button").fill;
    open_history(&mut ui);
    settle(&mut ui);
    ui.rt.pointer_move(500.0, 500.0);
    settle(&mut ui);
    assert_ne!(
        ui.look("git-vault-history-button").fill,
        calm,
        "it looks pressed"
    );
    assert!(ui.has("heading", "Vault history"));
    assert!(ui.says("No uncommitted changes."));
    ui.click("button", "Close");
    ui.until("the page", |s| s.target().uuid() == Some(&berlin));

    open_history(&mut ui);
    ui.click("button", "Vault history");
    ui.until("the page again", |s| s.target().uuid() == Some(&berlin));

    // An object takes its place.
    open_history(&mut ui);
    show(&mut ui, &berlin);
    ui.frame(0.0);
    assert!(!ui.shows("git-vault-history"));
}

#[test]
fn uncommitted_changes_are_on_top_and_can_be_compared() {
    covers!("git-14", "git-15");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let mut ui = open_page(&home, vault, &notes.berlin);
    vault.page("Rome", "137\n");
    let gone = vault.page("Oslo", "137\n");
    page::page_delete(vault.ctx(), gone.clone()).unwrap();
    std::fs::write(vault.path().join("README.md"), "137\n").unwrap();
    open_history(&mut ui);
    until(&mut ui, "all of them", |ui| {
        ui.has("listitem", "Note Berlin: edited") || ui.has("listitem", "Note Rome: created")
    });
    assert!(ui.has("listitem", "File README.md: edited"));
    assert!(!ui.has("listitem", "Note Berlin: edited"));

    // Typed but not saved: it is saved for the comparison.
    ui.click("button", "Close");
    let berlin = notes.berlin.clone();
    ui.until("the page", |s| s.doc().is_some_and(|d| d.uuid() == berlin));
    type_on(&mut ui, "day two\n");
    open_history(&mut ui);
    let row = format!("git-diff-{berlin}");
    until(&mut ui, "the row", |ui| ui.shows(&row));
    ui.click_key(&row);
    until_diff(&mut ui);
    let (title, files) = diff(&ui);
    assert_eq!(title, "Uncommitted changes · Berlin");
    assert_eq!(files[0].1, "day one\n");
    assert_eq!(files[0].2, "day one\nday two\n");
    ui.rt.update(|s, tx| s.go_back(tx));
    ui.until("the history again", |s| *s.target() == Target::History);
}

#[test]
fn a_change_is_discarded_only_after_a_yes() {
    covers!("git-16");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let mut ui = open_page(&home, vault, &notes.berlin);
    let berlin = notes.berlin.clone();
    // The first save makes the file of the annotations, which git does not
    // know, so a discard leaves it.
    type_on(&mut ui, "day one and a half\n");
    ui.until("the save", |s| !s.is_saving());
    vault.write(&berlin, "day one\n");
    vault.commit("Annotations");
    ui.until("the text", |s| {
        s.doc().is_some_and(|d| d.text() == "day one\n")
    });
    let before = vault.head();
    type_on(&mut ui, "day two\n");
    open_history(&mut ui);
    let row = format!("git-discard-{berlin}");
    until(&mut ui, "the row", |ui| ui.shows(&row));
    ui.click_key(&row);
    settle(&mut ui);
    assert!(ui.says("Discard changes to “Berlin”?"));
    assert!(ui.says("The note will go back to the last commit."));
    ui.click_key("confirm-no");
    settle(&mut ui);
    assert_eq!(vault.read(&berlin), "day one\nday two\n");
    ui.click_key(&row);
    settle(&mut ui);
    ui.click_key("confirm-yes");
    until_said(&mut ui, "No uncommitted changes.");
    assert_eq!(vault.read(&berlin), "day one\n");
    assert_eq!(vault.head(), before, "no commit is made");
    ui.click("button", "Close");
    ui.until("the old text", |s| {
        s.doc().is_some_and(|d| d.text() == "day one\n")
    });
}

#[test]
fn a_new_page_goes_to_the_trash_and_a_deleted_one_comes_back() {
    covers!("git-16", "git-14");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let rome = vault.page("Rome", "137\n");
    let mut ui = open_page(&home, vault, &rome);
    open_history(&mut ui);
    let row = format!("git-discard-{rome}");
    until(&mut ui, "the row", |ui| ui.shows(&row));
    ui.click_key(&row);
    settle(&mut ui);
    assert!(ui.says("It will be moved to the trash, where it can be restored."));
    ui.click("button", "Move to trash");
    ui.until("the page is gone", |s| s.objects().entry(&rome).is_none());
    assert!(!vault.object(&rome).exists());
    until(&mut ui, "the row says it", |ui| {
        ui.has("listitem", "Note Rome: created, trashed")
    });
    assert!(!ui.shows(&row), "there is nothing to go back to");
    // Its place in the past is gone too: another page opens.
    ui.click("button", "Close");
    let berlin = notes.berlin.clone();
    ui.until("another page", |s| s.target().uuid() == Some(&berlin));

    page::page_delete(vault.ctx(), berlin.clone()).unwrap();
    open_history(&mut ui);
    let row = format!("git-discard-{berlin}");
    until(&mut ui, "the row", |ui| ui.shows(&row));
    assert!(!ui.shows(&format!("git-diff-{berlin}")));
    ui.click_key(&row);
    settle(&mut ui);
    ui.click("button", "Bring back");
    ui.until("the page is back", |s| s.objects().entry(&berlin).is_some());
    assert_eq!(vault.read(&berlin), "day one\n");
}

#[test]
fn commits_are_listed_in_pages() {
    covers!("git-17");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let agent = "claude <claude@agents.cerbo.invalid>";
    for i in 1..=60 {
        vault.write(&notes.berlin, &format!("day {i}\n"));
        let message = format!("Day {i}\n\nCo-authored-by: {agent}");
        vault.git(&["commit", "-qam", &message]);
    }
    let mut ui = open_page(&home, vault, &notes.berlin);
    open_history(&mut ui);
    until_said(&mut ui, "Day 60");
    let shown = subjects(&ui);
    assert_eq!(shown.len(), 50);
    assert_eq!(shown[0], "Day 60");
    assert!(ui.says(" with agent claude · just now"));
    let head = vault.head();
    let help = ui.look(&format!("git-commit-{head}")).help.unwrap();
    assert!(help.starts_with(&format!("{} · 20", &head[..7])), "{help}");
    ui.rt
        .update(|_, tx| tx.scroll_into_view("git-vault-history-more"));
    settle(&mut ui);
    ui.click("button", "Show more");
    until(&mut ui, "all of them", |ui| subjects(ui).len() == 61);
    assert!(!ui.has("button", "Show more"));

    // A new one is there without asking.
    vault.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "--allow-empty-message",
        "-m",
        "",
    ]);
    ui.rt
        .update(|s, tx| s.emit(cerbruno_shell::Event::Focused(true), tx));
    until(&mut ui, "the newest", |ui| {
        subjects(ui)[0] == "(no message)"
    });
}

#[test]
fn an_open_commit_shows_its_objects() {
    covers!("git-18");
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let rome = vault.page("Rome", "137\n");
    vault.write(&notes.berlin, "day two\n");
    let two = vault.commit("Two pages\n\nWhy not.");
    vault.git(&["commit", "-q", "--allow-empty", "-m", "Nothing"]);
    page::page_delete(vault.ctx(), rome.clone()).unwrap();
    vault.commit("Without Rome");
    let mut ui = open_page(&home, vault, &notes.berlin);
    let berlin = notes.berlin.clone();
    open_history(&mut ui);
    until_said(&mut ui, "Two pages");
    ui.click("button", "Nothing");
    until_said(&mut ui, "This commit changed no vault objects.");
    ui.click("button", "Two pages");
    until(&mut ui, "its objects", |ui| {
        ui.has("listitem", "Note Rome: created")
    });
    assert!(
        !ui.says("This commit changed no vault objects."),
        "one is open at a time"
    );
    assert!(ui.says("Why not.") && ui.says(&two[..10]));
    assert!(ui.has("listitem", "Note Berlin: edited"));
    assert!(!ui.has("button", "Restore"));
    // Rome is in the trash, so its title leads nowhere.
    assert!(ui.has("button", "Berlin") && !ui.has("button", "Rome"));

    ui.click_key(&format!("git-preview-{two}-{berlin}"));
    until_diff(&mut ui);
    let (title, files) = diff(&ui);
    assert_eq!(title, format!("Berlin in {} · Two pages", &two[..7]));
    assert_eq!(files[0].1, "day one\n");
    ui.rt.update(|s, tx| s.go_back(tx));
    ui.until("the history", |s| *s.target() == Target::History);
    ui.frame(0.0);
    assert!(ui.says("Why not."), "the commit is still open");
    ui.click("button", "Berlin");
    ui.until("the page", |s| s.target().uuid() == Some(&berlin));
}

#[test]
fn a_finger_opens_a_commit_in_the_tab() {
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    write_and_commit(&notes.vault, &notes.berlin, "day two\n", "Second day");
    let mut ui = open_tab(&home, &notes.vault, &notes.berlin);
    ui.phone();
    // The panel that was beside the page is over it now.
    ui.rt.update(|s, _| s.show_tab(Some("history")));
    until_said(&mut ui, "Second day");
    settle(&mut ui);
    ui.tap("button", "Second day");
    settle(&mut ui);
    assert!(ui.has("button", "Restore"));
    ui.fits_fingers("the tab");
    bring(&mut ui, &format!("git-preview-{}", notes.vault.head()));
    ui.tap("button", "Preview");
    until_diff(&mut ui);
}

#[test]
fn a_finger_uses_the_history_of_the_vault() {
    let home = TestHome::new();
    home.git_identity();
    let notes = synced(&home);
    let vault = &notes.vault;
    let long = "A page with a name that is far too long for the window of a phone";
    let rome = vault.page(long, "137\n");
    vault.write(&notes.berlin, "day two\n");
    let two = vault.commit("Two pages");
    vault.write(&notes.berlin, "day three\n");
    let berlin = notes.berlin.clone();
    let mut ui = open_page(&home, vault, &rome);
    ui.phone();
    ui.tap_key("git-vault-history-button");
    let discard = format!("git-discard-{berlin}");
    until(&mut ui, "the rows", |ui| {
        ui.shows(&discard) && ui.says("Two pages")
    });
    settle(&mut ui);
    ui.fits_fingers("the history");

    bring(&mut ui, &discard);
    ui.tap_key(&discard);
    settle(&mut ui);
    ui.fits_fingers("the question");
    ui.tap_key("confirm-no");
    settle(&mut ui);

    bring(&mut ui, &format!("git-commit-{two}"));
    ui.tap("button", "Two pages");
    let link = format!("git-open-{two}-{berlin}");
    until(&mut ui, "its objects", |ui| ui.shows(&link));
    settle(&mut ui);
    ui.fits_fingers("an open commit");
    bring(&mut ui, &link);
    ui.tap_key(&link);
    ui.until("the page", |s| s.target().uuid() == Some(&berlin));
}
