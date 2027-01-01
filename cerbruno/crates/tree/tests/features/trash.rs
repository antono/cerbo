//! The trash: its count, its view, and what comes back or goes for good.

use cerbo_core::object::object_delete;
use cerbruno_shell::{GitFacts, How};
use cerbruno_testkit::covers;

use super::*;

impl App {
    fn trash_says(&mut self, words: &str) {
        self.until(words, |ui| ui.has("button", words));
    }

    fn open_trash(&mut self) {
        self.ui.click_key("tree-trash");
        self.until("the trash", |ui| ui.shows("tree-trash-view"));
        self.ui.frame(1.0);
    }

    /// The names and what the rows of the trash say, from top to bottom.
    fn entries(&self) -> Vec<String> {
        let elements = self.ui.rt.elements().into_iter();
        elements
            .filter(|e| e.role == "listitem" && !e.exiting)
            .filter_map(|e| e.label)
            .collect()
    }
}

#[test]
fn the_button_counts_what_was_deleted_by_anybody() {
    covers!("tree-41");
    let mut app = App::with(&["First", "Second", "Third"]);
    app.trash_says("Trash is empty");
    let (second, third) = (uuid(&app, "Second"), uuid(&app, "Third"));
    object_delete(app.vault.ctx(), &second).unwrap();
    app.trash_says("Trash: 1 object");
    assert_eq!(app.ui.look("tree-trash").help.unwrap(), "Trash: 1 object");
    assert_eq!(app.ui.shell().facts().trash, 1);
    object_delete(app.vault.ctx(), &third).unwrap();
    app.trash_says("Trash: 2 objects");
    // Emptied elsewhere, which no list tells: seen when the window comes back.
    app.settle();
    std::fs::remove_dir_all(app.vault.path().join("trash")).unwrap();
    app.settle();
    assert_eq!(app.ui.shell().facts().trash, 2);
    app.ui.rt.window_focus(false);
    app.ui.frame(0.1);
    app.ui.rt.window_focus(true);
    app.trash_says("Trash is empty");
}

fn uuid(app: &App, title: &str) -> String {
    app.ui.shell().objects().by_title(title)[0].uuid.clone()
}

#[test]
fn the_button_opens_the_trash_and_leaves_it() {
    covers!("tree-41", "tree-42");
    let mut app = App::with(&["First", "Second"]);
    let first = app.open();
    let fill = |app: &App| app.ui.look("tree-trash").fill;
    app.ui.rt.pointer_move(600.0, 400.0);
    app.ui.frame(1.0);
    let quiet = fill(&app);
    app.open_trash();
    app.ui.rt.pointer_move(600.0, 400.0);
    app.ui.frame(1.0);
    assert_ne!(fill(&app), quiet, "it looks pressed");
    assert!(app.ui.says("The trash is empty."));
    assert!(!app.ui.has("button", "Empty trash"));
    app.ui.click_key("tree-trash");
    app.until("it is left", |ui| !ui.shows("tree-trash-view"));
    assert_eq!(app.open(), first);
    app.open_trash();
    app.ui.click("button", "Close");
    app.until("it is left", |ui| !ui.shows("tree-trash-view"));
    assert_eq!(app.open(), first);
    app.open_trash();
    app.ui.click("treeitem", "Second");
    app.until("it is left", |ui| !ui.shows("tree-trash-view"));
    assert_eq!(app.open(), Some(uuid(&app, "Second")));
    app.open_trash();
    app.ui
        .rt
        .update(|s, tx| s.open(Target::History, How::Push, tx));
    app.until("it is left", |ui| !ui.shows("tree-trash-view"));
}

/// Put a copy of the newest entry of an object into the trash, as if it had
/// been deleted before.
fn older_copy(app: &App, uuid: &str) -> String {
    let trash = app.vault.path().join("trash");
    let entries = std::fs::read_dir(&trash).unwrap().flatten();
    let mut names = entries.map(|e| e.file_name().into_string().unwrap());
    let newest = names.find(|n| n.ends_with(uuid)).unwrap();
    let name = format!("20200107T101112.000000Z-{uuid}");
    std::fs::create_dir(trash.join(&name)).unwrap();
    for file in ["meta.ttl", "page.md"] {
        let from = trash.join(&newest).join(file);
        std::fs::copy(from, trash.join(&name).join(file)).unwrap();
    }
    std::fs::write(trash.join(&name).join("page.md"), "older").unwrap();
    name
}

#[test]
fn the_trash_lists_the_newest_first_and_restores_it() {
    covers!("tree-42", "tree-43");
    let mut library = String::new();
    let mut app = App::new(|vault| {
        library = vault.library().database.to_owned();
        vault.page("First", "text")
    });
    let reading = uuid(&app, "Reading");
    object_delete(app.vault.ctx(), &reading).unwrap();
    std::thread::sleep(Duration::from_millis(5));
    object_delete(app.vault.ctx(), &library).unwrap();
    let older = older_copy(&app, &reading);
    app.trash_says("Trash: 3 objects");
    app.until_rows(&["First"]);
    app.open_trash();
    assert_eq!(
        app.entries(),
        ["Library, Database", "Reading, Note", "Reading, Note"]
    );
    assert!(app.ui.says("deleted just now"));
    assert!(app.ui.says("deleted 2020-01-07"));
    // Only the newest copy can come back.
    assert!(app.ui.says("older copy"));
    let of_entry = |e: &&rune::ElementInfo| e.text.as_deref() == Some("older copy");
    let elements = app.ui.rt.elements();
    let help = elements.iter().find(of_entry).unwrap().help.clone();
    let words = "Restore brings back the newest copy of an object";
    assert_eq!(help.as_deref(), Some(words));
    let buttons = app.ui.rt.find_all_by_role("button", "Restore");
    assert_eq!(buttons.len(), 2);

    let [x, y, w, h] = buttons[1].rect;
    app.ui.click_at(x + w / 2.0, y + h / 2.0);
    assert!(!app.ui.shows("confirm-yes"), "without a question");
    app.until_rows(&["First", "Reading"]);
    app.trash_says("Trash: 2 objects");
    let text = app.vault.read(&reading);
    assert!(text.contains("My books"), "the newest copy: {text}");
    assert_eq!(app.in_trash(&reading), 1);
    assert!(app.vault.path().join("trash").join(&older).exists());
    assert!(app.ui.shows("tree-trash-view"), "it stays open");

    // The copy that is left is the newest one now, but the page is there.
    app.ui.frame(1.0);
    let buttons = app.ui.rt.find_all_by_role("button", "Restore");
    let [x, y, w, h] = buttons[1].rect;
    app.ui.click_at(x + w / 2.0, y + h / 2.0);
    app.ui
        .until_said("already exists in the vault; nothing was restored");
    assert_eq!(app.vault.read(&reading), text);
}

#[test]
fn the_trash_is_emptied_only_after_a_yes() {
    covers!("tree-44");
    let home = TestHome::new();
    let _daemon = home.daemon();
    let mut app = App::at(home, |vault| {
        let first = vault.page("First", "text");
        for title in ["Old", "Older"] {
            let page = vault.page(title, "text");
            object_delete(vault.ctx(), &page).unwrap();
        }
        first
    });
    app.trash_says("Trash: 2 objects");
    app.open_trash();
    app.ui.click("button", "Empty trash");
    assert!(app.ui.says("Empty the trash?"));
    let words = "2 objects will be removed from the trash for good. \
                 This cannot be undone from Cerbo.";
    assert!(app.ui.says(words));
    assert!(!app.ui.says("Versions already committed"));
    app.ui.click_key("confirm-no");
    app.settle();
    let trash = app.vault.path().join("trash");
    let left = |trash: &std::path::Path| std::fs::read_dir(trash).unwrap().count();
    assert_eq!(left(&trash), 2);

    // With git there is more to say.
    app.ui.rt.update(|s, _| {
        s.facts_mut().git = Some(GitFacts::default());
    });
    app.ui.frame(0.0);
    app.ui.click("button", "Empty trash");
    let more = " Versions already committed stay in the vault's history.";
    assert!(app.ui.says(more));
    app.yes();
    app.ui.until_said("The trash is empty.");
    assert_eq!(left(&trash), 0);
    app.trash_says("Trash is empty");
    assert!(!app.ui.has("button", "Empty trash"));
    assert_eq!(app.rows(), ["First"]);
}
