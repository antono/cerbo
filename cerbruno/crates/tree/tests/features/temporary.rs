//! Temporary objects, made through a real daemon as an agent makes them.

use cerbo_core::object::{ObjectType, object_create_typed};
use cerbo_core::rpc::Call;
use cerbo_core::temporary;
use cerbruno_shell::How;
use cerbruno_testkit::{Daemon, covers};
use rune::{Color, Shell as Request};

use super::*;

struct Agent {
    daemon: Daemon,
    vault: String,
}

impl Agent {
    fn page(&self, title: &str) -> Call {
        Call::PageCreate {
            vault: self.vault.clone(),
            title: title.into(),
            content: Some(format!("# {title}\n\n137 days\n")),
            path: None,
            temporary: true,
        }
    }

    /// Make a temporary object. The daemon takes it once the window is linked.
    fn make(&self, call: impl Fn() -> Call) -> String {
        let start = Instant::now();
        let made = loop {
            match self.daemon.call(call()) {
                Ok(made) => break made,
                Err(e) => assert!(start.elapsed().as_secs() < 20, "{}", e.message),
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let text = made.to_string();
        let words = text.split('"');
        let mut ids = words.filter(|w| uuid::Uuid::parse_str(w).is_ok());
        ids.find(|w| *w != self.vault).expect("a uuid").to_owned()
    }

    fn note(&self, title: &str) -> String {
        self.make(|| self.page(title))
    }

    fn database(&self, title: &str) -> String {
        self.make(|| Call::DatabaseCreate {
            vault: self.vault.clone(),
            title: title.into(),
            path: None,
            temporary: true,
        })
    }
}

fn app() -> (App, Agent) {
    let home = TestHome::new();
    let daemon = home.daemon();
    let app = App::at(home, |vault| {
        vault.page("Second", "text");
        vault.page("First", "text")
    });
    let vault = app.vault_id();
    (app, Agent { daemon, vault })
}

impl App {
    fn until_target(&mut self, uuid: &str) {
        self.until("it opens", |ui| target(ui).uuid() == Some(uuid));
        self.ui.frame(1.0);
    }

    fn text(&self) -> String {
        let doc = self.ui.shell().doc();
        doc.map(|d| d.edit().text.to_string()).unwrap_or_default()
    }

    /// The folder of a temporary object.
    fn stored(&self, uuid: &str) -> std::path::PathBuf {
        let root = temporary::root(&self.home.dirs().cache_dir, &self.vault_id());
        cerbo_core::layout::object_dir(&root, uuid)
    }

    /// The titles in the Temporary section.
    fn section(&self) -> Vec<String> {
        let elements = self.ui.rt.elements().into_iter();
        let row = |key: &str| {
            let id = key.strip_prefix("tree-temporary-");
            id.is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
        };
        elements
            .filter(|e| e.key.as_deref().is_some_and(row) && !e.exiting)
            .filter_map(|e| e.label)
            .collect()
    }

    fn menu_of(&mut self, title: &str, item: &str) {
        self.ui.click("button", &format!("Actions for {title}"));
        self.ui.until_shown("menuitem", item);
        assert_eq!(self.menu(), ["Open", "Save to Vault", "Discard"]);
        self.ui.click("menuitem", item);
    }
}

#[test]
fn what_an_agent_makes_opens_and_goes_back_to_the_page_before() {
    covers!("tree-45");
    let (mut app, agent) = app();
    let first = app.open().unwrap();
    app.until("the page is read", |ui| ui.shell().doc().is_some());
    app.ui.rt.update(|s, tx| s.doc_replace(0..0, "More ", tx));
    let draft = agent.note("Draft");
    app.until_target(&draft);
    // What was typed in the page before is saved.
    assert_eq!(app.vault.read(&first), "More text");
    app.until("its text", |ui| {
        ui.shell().doc().is_some_and(|d| d.uuid() == draft)
    });
    assert!(app.text().contains("137 days"));
    // Who asks learns that it is temporary.
    assert!(app.ui.shell().objects().is_temporary(&draft));
    assert_eq!(app.ui.shell().facts().temporary[0].uuid, draft);
    assert!(!app.ui.shell().objects().is_temporary(&first));

    // A later change of the agent shows.
    let edit = Call::PageEdit {
        vault: agent.vault.clone(),
        page: draft.clone(),
        content: "# Draft\n\n138 days\n".into(),
        base_version: None,
    };
    agent.daemon.call(edit).unwrap();
    app.until("the new text", |ui| {
        let doc = ui.shell().doc().unwrap();
        doc.edit().text.contains("138 days")
    });
    // What the person types goes to its own store.
    app.ui.rt.update(|s, tx| s.doc_replace(0..0, "Mine. ", tx));
    let file = app.stored(&draft).join("page.md");
    app.until("it is saved", |_| {
        std::fs::read_to_string(&file).is_ok_and(|t| t.starts_with("Mine. "))
    });
    app.ui.click_key("nav-back");
    app.until_target(&first);
    assert!(!app.ui.shows("tree-temporary-bar"));
}

#[test]
fn an_object_of_another_vault_does_not_open_here() {
    covers!("tree-45");
    let (mut app, agent) = app();
    let first = app.open().unwrap();
    let other = app.home.vault("other");
    let store = temporary::ctx(&app.home.dirs().cache_dir, &other.entry().id).unwrap();
    let none = |_: &str| Ok(Vec::new());
    let there = object_create_typed(&store, ObjectType::Note, "There", None, &none).unwrap();
    agent.daemon.call(Call::Ping).unwrap();
    app.ui.notify(cerbruno_backend::Notice::Daemon(Box::new(
        cerbo_core::rpc::Event::TemporaryChanged {
            vault: other.entry().id.clone(),
            object: there,
            change: cerbo_core::rpc::TemporaryChange::Created,
        },
    )));
    app.settle();
    assert_eq!(app.open(), Some(first));
    assert!(app.section().is_empty());
}

#[test]
fn a_bar_and_other_colours_mark_it_in_both_themes() {
    covers!("tree-46");
    let (mut app, agent) = app();
    let prices = agent.database("Prices");
    app.until_target(&prices);
    for words in [
        "Temporary database",
        "It is not in your vault and is deleted when Cerbo closes.",
    ] {
        assert!(app.ui.says(words), "{words}");
    }
    assert!(app.ui.has("button", "Discard") && app.ui.has("button", "Save to Vault"));
    for [ground, bar, border, text] in [
        [0x1a1508, 0x2b210a, 0x713f12, 0xfcd34d],
        [0xfffbeb, 0xfef3c7, 0xfcd34d, 0x92400e],
    ] {
        let look = app.ui.look("tree-temporary-bar");
        assert_eq!(look.fill, Color::srgb(bar));
        assert_eq!(look.border_color, Some(Color::srgb(border)));
        let below = app.ui.look("tree-temporary-ground");
        assert_eq!(below.fill, Color::srgb(ground));
        assert!(below.rect[3] > 600.0, "behind the whole object");
        let elements = app.ui.rt.elements();
        let title = |e: &&rune::ElementInfo| e.text.as_deref() == Some("Temporary database");
        let ink = elements.iter().find(title).unwrap().text_color;
        assert_eq!(ink, Some(Color::srgb(text)));
        app.ui.keys("ctrl+t");
        app.ui.frame(1.0);
    }
    let draft = agent.note("Draft");
    app.until_target(&draft);
    assert!(app.ui.says("Temporary note"));
}

#[test]
fn the_section_above_the_tree_lists_them_the_oldest_first() {
    covers!("tree-47");
    let (mut app, agent) = app();
    assert!(!app.ui.shows("tree-temporary"));
    let zoo = agent.note("Zoo");
    app.until_target(&zoo);
    std::thread::sleep(Duration::from_millis(1100));
    let ape = agent.note("Ape");
    app.until_target(&ape);
    assert_eq!(app.section(), ["Zoo", "Ape"]);
    assert_eq!(app.rows(), ["First", "Second"], "not in the tree");
    let (section, tree) = (app.ui.look("tree-temporary"), app.ui.look("tree"));
    assert!(section.rect[1] + section.rect[3] <= tree.rect[1]);

    app.ui.click("button", "Zoo");
    app.until_target(&zoo);
    app.menu_of("Ape", "Open");
    app.until_target(&ape);
    app.ui.right_click("button", "Zoo");
    app.ui.until_shown("menuitem", "Discard");
    assert_eq!(app.menu(), ["Open", "Save to Vault", "Discard"]);
    app.ui.click("menuitem", "Open");
    app.until_target(&zoo);
}

#[test]
fn a_click_on_one_makes_the_plain_keys_be_about_it() {
    covers!("tree-23");
    let (mut app, agent) = app();
    let ape = agent.note("Ape");
    app.until_target(&ape);
    app.ui.click("button", "Ape");
    app.ui.keys("r");
    app.ui.until("the dialog", |s| s.dialog_open());
    assert!(app.ui.shows("tree-dialog-field"));
}

#[test]
fn a_long_section_leaves_room_for_the_tree() {
    covers!("tree-47");
    let (mut app, agent) = app();
    let mut last = String::new();
    for i in 0..14 {
        last = agent.note(&format!("Draft {i:02}"));
    }
    app.until("all are listed", |ui| {
        ui.shell().facts().temporary.len() == 14
    });
    app.until_target(&last);
    let section = app.ui.look("tree-temporary").rect;
    assert!((section[3] - 0.4 * 760.0).abs() < 1.0, "{section:?}");
    assert!(app.ui.look("tree").rect[3] > 300.0);
    app.ui.scroll("button", "Draft 03", -2000.0);
    app.ui.frame(1.0);
    app.ui.click("button", "Draft 13");
}

#[test]
fn a_saved_one_is_an_object_of_the_vault_with_what_was_typed() {
    covers!("tree-48");
    let (mut app, agent) = app();
    let draft = agent.note("Draft");
    app.until_target(&draft);
    app.until("its text", |ui| {
        ui.shell().doc().is_some_and(|d| d.uuid() == draft)
    });
    app.ui.rt.update(|s, tx| s.doc_replace(0..0, "Mine. ", tx));
    app.ui.click("button", "Save to Vault");
    app.until("the tree has it", |ui| rows(ui).contains(&"Draft".into()));
    app.until("the bar is gone", |ui| !ui.shows("tree-temporary-bar"));
    assert!(app.vault.read(&draft).starts_with("Mine. "));
    assert!(!app.stored(&draft).exists());
    assert_eq!(app.open(), Some(draft.clone()));
    assert!(!app.ui.shows("tree-temporary"));
    assert!(!app.ui.shows("tree-temporary-ground"));
    assert!(!app.ui.shell().objects().is_temporary(&draft));
    assert!(app.ui.shell().facts().temporary.is_empty());

    // From its row, while another object is open.
    let prices = agent.database("Prices");
    app.until_target(&prices);
    app.ui.click("treeitem", "First");
    app.menu_of("Prices", "Save to Vault");
    app.until("the tree has it", |ui| {
        rows(ui).contains(&"Prices, Database".into())
    });
    assert_eq!(app.meta(&prices).object_type, ObjectType::Database);
}

#[test]
fn what_was_typed_last_is_saved_before_the_object_moves() {
    covers!("tree-48");
    let (mut app, agent) = app();
    let draft = agent.note("Draft");
    app.until_target(&draft);
    app.until("its text", |ui| {
        ui.shell().doc().is_some_and(|d| d.uuid() == draft)
    });
    app.ui.rt.update(|s, tx| s.doc_replace(0..0, "Mine. ", tx));
    app.ui.click("button", "Save to Vault");
    // The clock stands still, so it is not the pause in typing that saves.
    app.ui.until_at_once("it is in the vault", |s| {
        s.objects().entry(&draft).is_some() && !s.objects().is_temporary(&draft)
    });
    assert!(app.vault.read(&draft).starts_with("Mine. "));
}

#[test]
fn a_failure_leaves_it_temporary() {
    covers!("tree-48", "tree-49");
    let (mut app, agent) = app();
    let draft = agent.note("Draft");
    app.until_target(&draft);
    app.settle();
    // An object with this id is in the vault already.
    let there = app.vault.object(&draft);
    std::fs::create_dir_all(&there).unwrap();
    std::fs::write(there.join("other"), "137").unwrap();
    app.ui.click("button", "Save to Vault");
    app.ui.until_said("Could not save to the vault");
    assert!(app.stored(&draft).exists());
    assert_eq!(app.section(), ["Draft"]);
    assert!(app.ui.has("button", "Save to Vault"));

    // One that is gone cannot be discarded.
    std::fs::remove_dir_all(app.stored(&draft)).unwrap();
    app.ui.click("button", "Discard");
    app.yes();
    app.ui.until_said("Could not discard");
}

#[test]
fn discarding_asks_and_shows_what_was_open_before() {
    covers!("tree-49");
    let (mut app, agent) = app();
    app.ui.click("treeitem", "Second");
    let second = app.ui.shell().objects().by_title("Second")[0].uuid.clone();
    app.until_target(&second);
    let draft = agent.note("Draft");
    app.until_target(&draft);
    app.ui.click("button", "Discard");
    assert!(app.ui.says("Discard temporary object?"));
    let words = "“Draft” is deleted at once. It was never in your vault, \
                 so it cannot be restored.";
    assert!(app.ui.says(words));
    app.ui.click_key("confirm-no");
    app.settle();
    assert!(app.stored(&draft).exists());

    app.ui.click("button", "Discard");
    app.yes();
    app.until_target(&second);
    app.until("the row is gone", |ui| !ui.shows("tree-temporary"));
    app.until("the daemon told it", |ui| {
        let removed = |e: &Event| {
            let Event::Daemon(cerbo_core::rpc::Event::TemporaryChanged { change, .. }) = e else {
                return false;
            };
            *change == cerbo_core::rpc::TemporaryChange::Removed
        };
        ui.heard().iter().any(removed)
    });
    assert!(!app.ui.says("“Draft” is gone"), "the person did it");
    assert!(!app.stored(&draft).exists());
    assert_eq!(app.in_trash(&draft), 0);

    // Delete means the same here.
    let other = agent.note("Other");
    app.until_target(&other);
    app.ui.click("button", "More actions");
    app.ui.until_shown("menuitem", "Delete note");
    app.ui.click("menuitem", "Delete note");
    assert!(app.ui.says("Discard temporary object?"));
    app.yes();
    app.until_target(&second);
    assert_eq!(app.in_trash(&other), 0);
}

#[test]
fn quitting_lists_what_was_not_saved() {
    covers!("tree-50", "tree-51");
    let (mut app, agent) = app();
    let one = agent.note("One");
    app.until_target(&one);
    app.settle();
    assert!(!app.ui.close(), "it asks");
    app.ui
        .until_said("One temporary object was not saved and will be deleted:");
    app.ui.keys("escape");
    app.ui.frame(1.0);
    assert!(!app.ui.shows("tree-quit"));

    let two = agent.database("Two");
    app.until_target(&two);
    // Another vault has one as well.
    let other = app.home.vault("other");
    let store = temporary::ctx(&app.home.dirs().cache_dir, &other.entry().id).unwrap();
    let none = |_: &str| Ok(Vec::new());
    object_create_typed(&store, ObjectType::Canvas, "Three", None, &none).unwrap();
    // Read again with the next change.
    let four = agent.note("Four");
    app.until_target(&four);
    app.settle();
    assert!(!app.ui.close());
    app.ui.frame(1.0);
    app.ui
        .until_said("4 temporary objects were not saved and will be deleted:");
    for words in ["One", "Two", "Three", "Canvas · other", "Database"] {
        assert!(app.ui.says(words), "{words}");
    }
    // Tab walks over every button and comes round.
    let focused = |app: &App| {
        let elements = app.ui.rt.elements().into_iter();
        let mut on = elements.filter(|e| e.focused && e.role == "button");
        on.next().and_then(|e| e.key)
    };
    let mut seen = std::collections::HashSet::new();
    for _ in 0..10 {
        app.ui.keys("tab");
        seen.extend(focused(&app));
    }
    for key in [
        format!("tree-quit-save-{one}"),
        format!("tree-quit-save-{two}"),
        "quit-yes".into(),
        "quit-no".into(),
    ] {
        assert!(seen.contains(&key), "{key} is not in {seen:?}");
    }

    app.ui.click_key(&format!("tree-quit-save-{two}"));
    app.ui.until_said("Saved");
    app.ui
        .until_said("3 temporary objects were not saved and will be deleted:");
    assert!(!app.ui.shows(&format!("tree-quit-save-{two}")));
    assert!(app.vault.object(&two).exists());
    app.ui.click_key("quit-yes");
    app.settle();

    // Only the saved one is left.
    let app = app.restart();
    assert_eq!(app.rows(), ["First", "Second", "Two, Database"]);
    assert!(app.section().is_empty());
    assert!(!app.stored(&one).exists() && !app.stored(&four).exists());
    assert!(temporary::list(&store).unwrap().is_empty());
}

#[test]
fn quitting_waits_until_what_is_being_saved_is_in_the_vault() {
    covers!("tree-50");
    let (mut app, agent) = app();
    let draft = agent.note("Draft");
    app.until_target(&draft);
    app.settle();
    let daemon = app.block(Lane::Daemon, 4);
    assert!(!app.ui.close(), "it asks");
    app.ui.frame(1.0);
    app.ui.click_key(&format!("tree-quit-save-{draft}"));
    app.ui.until_said("Saving…");
    app.ui.click_key("quit-yes");
    app.settle();
    assert_ne!(app.ui.rt.take_shell_request(), Some(Request::Close));
    assert!(!app.vault.object(&draft).exists());

    drop(daemon);
    let start = Instant::now();
    while app.ui.rt.take_shell_request() != Some(Request::Close) {
        assert!(start.elapsed().as_secs() < 20, "it never closes");
        app.ui.frame(0.1);
        std::thread::sleep(Duration::from_millis(5));
    }
    let app = app.restart();
    assert!(app.rows().contains(&"Draft".to_owned()));
    assert!(app.vault.read(&draft).contains("137 days"));
}

#[test]
fn a_save_that_fails_on_the_way_out_asks_again() {
    covers!("tree-50");
    let (mut app, agent) = app();
    let draft = agent.note("Draft");
    app.until_target(&draft);
    app.settle();
    // An object with this id is in the vault already.
    let there = app.vault.object(&draft);
    std::fs::create_dir_all(&there).unwrap();
    std::fs::write(there.join("other"), "137").unwrap();
    let daemon = app.block(Lane::Daemon, 4);
    assert!(!app.ui.close(), "it asks");
    app.ui.frame(1.0);
    app.ui.click_key(&format!("tree-quit-save-{draft}"));
    app.ui.until_said("Saving…");
    app.ui.click_key("quit-yes");
    app.ui.frame(0.1);
    drop(daemon);
    app.ui.until_shown("button", "Quit anyway");
    assert!(app.ui.says("Not everything is saved: "));
    app.ui.click_key("confirm-no");
    assert_ne!(app.ui.rt.take_shell_request(), Some(Request::Close));
    assert!(app.stored(&draft).exists());
}

#[test]
fn what_is_typed_while_the_object_moves_is_saved_after_that() {
    covers!("tree-48");
    let (mut app, agent) = app();
    let draft = agent.note("Draft");
    app.until_target(&draft);
    app.until("its text", |ui| {
        ui.shell().doc().is_some_and(|d| d.uuid() == draft)
    });
    let daemon = app.block(Lane::Daemon, 4);
    app.ui.click("button", "Save to Vault");
    app.ui.until_said("Saving…");
    app.ui.rt.update(|s, tx| s.doc_replace(0..0, "Mine. ", tx));
    app.settle();
    let old = std::fs::read_to_string(app.stored(&draft).join("page.md")).unwrap();
    assert!(!old.contains("Mine. "), "it would be left behind");
    drop(daemon);
    let file = app.vault.object(&draft).join("page.md");
    app.until("it is in the vault", |_| {
        std::fs::read_to_string(&file).is_ok_and(|t| t.starts_with("Mine. "))
    });
    assert!(!app.stored(&draft).exists());
}

#[test]
fn a_long_list_scrolls_and_the_buttons_stay_in_the_window() {
    covers!("tree-50");
    let (mut app, agent) = app();
    for i in 0..14 {
        agent.note(&format!("Draft {i:02}"));
    }
    app.until("all are listed", |ui| {
        ui.shell().facts().temporary.len() == 14
    });
    app.ui.resize(700.0, 420.0);
    app.settle();
    assert!(!app.ui.close());
    app.ui.frame(1.0);
    for key in ["quit-yes", "quit-no"] {
        let look = app.ui.look(key);
        assert_eq!(look.rect, look.visible, "{key} is in the window");
    }
    let list = app.ui.look("tree-quit-list");
    assert!(list.scroll_axes[1] && list.rect[3] <= 240.0);
}

#[test]
fn a_finger_reaches_everything_about_them() {
    let (mut app, agent) = app();
    let draft = agent.note("Draft");
    app.until_target(&draft);
    app.ui.phone();
    app.fits("button", "Save to Vault");
    app.drawer();
    app.ui.fits_fingers("the section");
    app.ui.long_press("button", "Draft");
    app.fits("menuitem", "Discard");
    assert_eq!(app.menu(), ["Open", "Save to Vault", "Discard"]);
    app.ui.keys("escape");
    app.drawer();
    app.ui.tap("button", "Actions for Draft");
    app.fits("menuitem", "Discard");
    app.ui.tap("menuitem", "Discard");
    app.until("the question", |ui| ui.shows("confirm-no"));
    app.ui.frame(0.5);
    app.ui.fits_fingers("the question");
    app.ui.tap_key("confirm-no");
    app.ui.frame(0.5);
    assert!(!app.ui.close());
    app.ui.frame(0.5);
    app.ui.fits_fingers("the question before the end");
    app.ui.tap_key(&format!("tree-quit-save-{draft}"));
    app.until_rows(&["Draft", "First", "Second"]);
    assert!(app.vault.object(&draft).exists());
}

#[test]
fn nothing_is_left_after_a_crash() {
    covers!("tree-51");
    let (mut app, agent) = app();
    let draft = agent.note("Draft");
    app.until_target(&draft);
    let app = app.restart();
    assert!(!app.stored(&draft).exists());
    assert!(app.section().is_empty());
    assert_ne!(app.open(), Some(draft));
}

#[test]
fn a_link_to_one_that_is_gone_says_so_and_the_page_stays() {
    covers!("tree-52");
    let (mut app, agent) = app();
    let first = app.open().unwrap();
    let draft = agent.note("Draft");
    app.until_target(&draft);
    app.ui.click("button", "Discard");
    app.yes();
    app.until_target(&first);
    app.until("the row is gone", |ui| !ui.shows("tree-temporary"));
    let go = |app: &mut App, uuid: &str| {
        let target = Target::object(uuid);
        app.ui.rt.update(move |s, tx| s.open(target, How::Push, tx));
    };
    go(&mut app, &draft);
    app.ui
        .until_said("This temporary object is gone: it was deleted when Cerbo closed.");
    let unknown = "b7000137-0000-4000-8000-000000000137";
    go(&mut app, unknown);
    app.ui
        .until_said(&format!("Nothing in this vault has the id {unknown}."));
    assert_eq!(app.open(), Some(first));
}

#[test]
fn an_agent_makes_one_only_while_a_window_shows_the_vault() {
    covers!("tree-53");
    let home = TestHome::new();
    let daemon = home.daemon();
    let vault = home.vault("notes");
    let first = vault.page("First", "text");
    let agent = Agent {
        daemon,
        vault: vault.entry().id.clone(),
    };
    let refused = agent.daemon.call(agent.page("Draft")).unwrap_err();
    assert!(refused.message.contains("window"), "{}", refused.message);
    let ui = Ui::open_page(&home, &vault, &first, &[&PLUGIN, &VIEWERS]);
    let mut app = App { ui, vault, home };
    app.until_rows(&["First"]);
    let draft = agent.note("Draft");
    app.until_target(&draft);
}

#[test]
fn one_that_is_discarded_elsewhere_is_told_and_the_page_before_opens() {
    let (mut app, agent) = app();
    let first = app.open().unwrap();
    let draft = agent.note("Draft");
    app.until_target(&draft);
    let discard = Call::TemporaryDiscard {
        vault: agent.vault.clone(),
        object: draft,
    };
    agent.daemon.call(discard).unwrap();
    app.ui.until_said("“Draft” is gone");
    app.until_target(&first);
}

#[test]
fn typing_goes_on_after_a_temporary_note_is_renamed() {
    let (mut app, agent) = app();
    let draft = agent.note("Draft");
    app.until_target(&draft);
    app.until("its text", |ui| {
        ui.shell().doc().is_some_and(|d| d.uuid() == draft)
    });
    let rename = Event::RenameObject(draft.clone());
    app.ui.rt.update(move |s, tx| s.emit(rename, tx));
    app.until("the dialog", |ui| ui.shows("tree-dialog-field"));
    app.fill("Prices");
    app.ui.keys("enter");
    app.until("the dialog is closed", |ui| !ui.shows("tree-dialog-field"));
    app.ui.rt.update(|s, tx| {
        let end = s.doc().unwrap().edit().text.len();
        s.doc_replace(end..end, "More", tx);
    });
    let file = app.stored(&draft).join("page.md");
    app.settle();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.starts_with("# Prices\n") && text.ends_with("More"),
        "{text}"
    );
}
