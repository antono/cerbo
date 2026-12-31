//! The editor with no other feature.

mod common;

use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;

use cerbo_core::cursor_positions::{CursorPosition, load_cursor_position, save_cursor_position};
use cerbo_core::object::{ObjectMeta, object_delete};
use cerbruno_shell::{Action, ChatItem, DocState, Event, How, Mode, Plugin, Target};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use cerbruno_write::PLUGIN;
use common::*;
use rune::Color;

const TO_READ: &str = "Switch to preview (Ctrl+E)";
const TO_WRITE: &str = "Switch to edit (Ctrl+E)";

/// The caret is in the text, and what one types goes there.
fn writing(ui: &Ui) -> bool {
    ui.shell().mode() == Mode::Write && ui.shows(FIELD) && ui.look(FIELD).focused
}

fn go(ui: &mut Ui, uuid: &str) {
    let to = Target::object(uuid);
    ui.rt.update(|s, tx| s.open(to, How::Push, tx));
    ui.until_at_once("it opens", |s| s.target().uuid() == Some(uuid));
    settle(ui);
}

#[test]
fn typing_is_saved_and_can_be_undone() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let mut ui = Ui::open_page(&home, &vault, &id, &[&PLUGIN]);
    ui.type_text(FIELD, "137");
    ui.until("it is saved", |s| {
        *s.doc().unwrap().state() == DocState::Clean
    });
    assert!(vault.read(&id).contains("137"));
    ui.keys("ctrl+z");
    ui.until("the old text is saved", |s| {
        *s.doc().unwrap().state() == DocState::Clean
    });
    assert_eq!(vault.read(&id), "one");
}

#[test]
fn a_pause_ends_the_step_that_undo_takes_back() {
    let (_home, _vault, _id, mut ui) = page("# Page\nBody\n");
    caret_at(&mut ui, "Body");
    typed(&mut ui, "one ");
    ui.frame(0.6);
    typed(&mut ui, "two");
    // Too short for a pause.
    ui.frame(0.3);
    typed(&mut ui, " 137 ");
    assert_eq!(text(&ui), "# Page\none two 137 Body\n");
    ui.keys("ctrl+z");
    assert_eq!(text(&ui), "# Page\none Body\n");
    ui.keys("ctrl+z");
    assert_eq!(text(&ui), "# Page\nBody\n");
}

#[test]
fn a_page_changed_elsewhere_asks_which_text_to_keep() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let mut ui = Ui::open_page(&home, &vault, &id, &[&PLUGIN]);
    ui.type_text(FIELD, "mine");
    vault.write(&id, "theirs");
    ui.until("the question shows", |s| {
        *s.doc().unwrap().state() == DocState::ChangedOutside
    });
    assert!(ui.shows("write-notice"));
    // Not while a dialog, such as the question about it, is open.
    ui.rt.update(|s, tx| s.ask_quit(tx));
    ui.frame(1.0);
    assert!(!ui.shows("write-notice"));
    ui.keys("escape");
    ui.frame(1.0);
    for width in [1100.0, 900.0, 700.0] {
        ui.resize(width, 760.0);
        ui.frame(1.0);
        let [left, _, wide, _] = ui.look(&format!("write-page-{id}")).rect;
        for key in ["write-load-theirs", "write-keep-mine"] {
            let [x, _, w, _] = ui.look(key).rect;
            assert!(x >= left && x + w <= left + wide, "{key} at {width}");
        }
    }
    ui.click_key("write-keep-mine");
    ui.until_at_once("mine is saved", |s| {
        *s.doc().unwrap().state() == DocState::Clean
    });
    assert!(vault.read(&id).contains("mine"));
}

#[test]
fn the_editor_follows_the_theme_at_once() {
    covers!("shell-134", "shell-135");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let mut ui = Ui::open_page(&home, &vault, &id, &[&PLUGIN]);
    let page = format!("write-page-{id}");
    assert_eq!(ui.look(&page).fill, Color::srgb(0x000000));
    ui.click_key(FIELD);
    ui.keys("ctrl+t");
    ui.frame(1.0);
    assert_eq!(ui.look(&page).fill, Color::srgb(0xffffff));
    assert_eq!(ui.look(FIELD).text_color, Some(Color::srgb(0x1a1a1a)));
}

#[test]
fn a_click_below_a_short_text_goes_on_at_its_end() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one");
    let mut ui = Ui::open_page(&home, &vault, &id, &[&PLUGIN]);
    let [x, y, w, h] = ui.look(&format!("write-page-{id}")).rect;
    ui.click_at(x + w / 2.0, y + h - 60.0);
    ui.frame(0.0);
    ui.rt.ime(rune::Ime::Commit(" two".into()));
    ui.frame(0.0);
    ui.until("it is saved", |s| {
        *s.doc().unwrap().state() == DocState::Clean
    });
    assert_eq!(vault.read(&id), "one two");
}

#[test]
fn a_long_text_scrolls_to_its_end() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let text = "line\n".repeat(137);
    let id = vault.page("Page", &text);
    let ui = Ui::open_page(&home, &vault, &id, &[&PLUGIN]);
    // 137 lines of 24 px, and the empty one after the last break.
    let height = ui.look(FIELD).rect[3];
    assert!(height >= 138.0 * 24.0, "{height}");
}

#[test]
fn a_text_that_cannot_be_saved_can_be_given_up() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("First", "one\n");
    let mut ui = Ui::open_page(&home, &vault, &id, &[&PLUGIN]);
    std::fs::remove_dir_all(vault.path().join("vault").join(&id)).unwrap();
    ui.type_text(FIELD, "X");
    ui.until("the notice is there", |s| {
        s.doc()
            .is_some_and(|d| matches!(d.state(), DocState::Failed(_)))
    });
    ui.click("button", "Discard changes");
    let doc = ui.shell().doc().unwrap();
    assert_eq!((doc.text(), doc.state()), ("one\n", &DocState::Clean));
    assert!(!ui.has("button", "Discard changes"));
}

fn until_failed(ui: &mut Ui) {
    ui.until("it cannot be saved", |s| {
        s.doc()
            .is_some_and(|d| matches!(d.state(), DocState::Failed(_)))
    });
}

#[test]
fn a_page_deleted_elsewhere_comes_back_with_what_was_typed() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("First", "one\n");
    let mut ui = Ui::open_page(&home, &vault, &id, &[&PLUGIN]);
    object_delete(vault.ctx(), &id).unwrap();
    ui.type_text(FIELD, "137");
    until_failed(&mut ui);
    ui.until_said("This page was deleted. Your text is not saved.");
    assert!(!ui.says("Not saved:"));
    ui.click_key("write-copy");
    let typed = text(&ui).to_owned();
    assert!(typed.contains("137"));
    assert_eq!(ui.copied(), typed);
    ui.click_key("write-restore");
    saved(&mut ui);
    assert_eq!(vault.read(&id), typed);
    ui.until("it is known again", |s| s.objects().entry(&id).is_some());
    assert!(!ui.shows("write-notice"));
}

#[test]
fn who_leaves_a_deleted_page_is_told_that_it_was_deleted() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let (id, other) = (vault.page("First", "one\n"), vault.page("Second", "two\n"));
    let mut ui = Ui::open_page(&home, &vault, &id, &[&PLUGIN]);
    object_delete(vault.ctx(), &id).unwrap();
    ui.type_text(FIELD, "137");
    until_failed(&mut ui);
    ui.rt
        .update(|s, tx| s.open(Target::object(&other), How::Push, tx));
    ui.until_said("It stays open until you choose one of these.");
    let elements = ui.rt.elements().into_iter().filter(|e| !e.exiting);
    let said: Vec<String> = elements.filter_map(|e| e.text).collect();
    // The message about leaving, and not the error of the system.
    let why = "This page was deleted.";
    assert!(said.iter().any(|text| text == why), "{said:?}");
    assert_eq!(ui.shell().doc().unwrap().uuid(), id);
}

#[test]
fn the_ways_out_stay_on_the_screen_under_a_long_error() {
    let home = TestHome::new();
    let part = "a-folder-with-a-rather-long-name-137-".repeat(2);
    let folder = home.path().join(&part).join(&part).join(&part);
    let vault = home.vault_in(&folder, "notes");
    let (id, other) = (vault.page("First", "one\n"), vault.page("Second", "two\n"));
    let mut ui = Ui::open_page(&home, &vault, &id, &[&PLUGIN]);
    let allow = |mode| {
        std::fs::set_permissions(vault.object(&id), Permissions::from_mode(mode)).unwrap();
    };
    allow(0o555);
    ui.type_text(FIELD, "137");
    until_failed(&mut ui);
    assert!(ui.says("Not saved:") && ui.says(&part));
    // Whoever wants to leave sees why the page stays.
    let stays = "It stays open until you choose one of these.";
    assert!(!ui.says(stays));
    ui.rt
        .update(|s, tx| s.open(Target::object(&other), How::Push, tx));
    ui.until_said(stays);
    assert_eq!(ui.shell().doc().unwrap().uuid(), id);
    for width in [1100.0, 700.0, 360.0] {
        ui.resize(width, 760.0);
        ui.frame(1.0);
        let [left, _, wide, _] = ui.look(&format!("write-page-{id}")).rect;
        for key in ["write-retry", "write-discard"] {
            let [x, _, w, h] = ui.look(key).rect;
            assert!(x >= left && x + w <= left + wide, "{key} at {width}");
            assert_eq!(ui.look(key).visible[2..], [w, h], "{key} at {width}");
        }
        // The bar leaves room for the page, and no tooltip with the reason
        // covers the ways out.
        let [x, y, w, h] = ui.look("write-notice-reason").rect;
        assert!(h < 100.0, "{h} at {width}");
        ui.rt.pointer_move(x + w / 2.0, y + h / 2.0);
        for _ in 0..4 {
            ui.frame(0.5);
        }
        assert_eq!(ui.rt.help_tooltip(), None, "at {width}");
    }
    allow(0o755);
    ui.click_key("write-retry");
    saved(&mut ui);
    assert!(vault.read(&id).contains("137"));
    assert!(!ui.shows("write-notice"));
}

#[test]
fn keys_and_a_round_button_change_the_mode() {
    covers!("shell-46", "tree-55");
    let (_home, vault, id, mut ui) = page("# Page\nBody\n");
    assert!(writing(&ui), "a page opens ready to type");
    ui.rt.ime(rune::Ime::Commit("137".into()));
    ui.frame(0.0);
    saved(&mut ui);
    let typed = "# Page\n137Body\n";
    assert_eq!(vault.read(&id), typed);

    let button = ui.look("write-mode");
    let [x, y, w, h] = button.rect;
    let [left, top, width, height] = ui.look("main").rect;
    assert_eq!((w, h, button.radius), (44.0, 44.0, 22.0));
    assert!((left + width - x - w - 16.0).abs() < 0.5, "{x}");
    assert!((top + height - y - h - 16.0).abs() < 0.5, "{y}");

    let named = |ui: &Ui, name: &str| {
        let button = ui.look("write-mode");
        assert_eq!(button.accessible_name.as_deref(), Some(name));
        assert_eq!(button.help.as_deref(), Some(name));
    };
    for (leave, back) in [("escape", "i"), ("escape", "ctrl+i"), ("ctrl+e", "ctrl+e")] {
        named(&ui, TO_READ);
        ui.keys(leave);
        ui.frame(0.0);
        assert_eq!(ui.shell().mode(), Mode::Read, "{leave}");
        assert!(!ui.shows(FIELD));
        named(&ui, TO_WRITE);
        ui.keys(back);
        settle(&mut ui);
        assert!(writing(&ui), "{back}");
        assert_eq!(text(&ui), typed, "{back} is not typed");
    }
    ui.click("button", TO_READ);
    ui.frame(0.0);
    assert_eq!(ui.shell().mode(), Mode::Read);
    ui.click("button", TO_WRITE);
    settle(&mut ui);
    assert!(writing(&ui));

    ui.keys("ctrl+z");
    assert_eq!(
        text(&ui),
        "# Page\nBody\n",
        "what was typed before can be undone"
    );
}

#[test]
fn a_canvas_has_the_two_modes_too() {
    covers!("shell-16");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let canvas = vault.board().canvas;
    let ontology = vault.mixed().ontology;
    let mut ui = Ui::open_page(&home, &vault, canvas, &[&PLUGIN]);
    assert_eq!(ui.shell().target().uuid(), Some(canvas));
    let mode = |ui: &Ui| -> &'static Action {
        let mut actions = ui.shell().actions();
        actions.find(|a| a.id == "page.mode").expect("the action")
    };
    assert!((mode(&ui).when)(ui.shell()));
    assert_eq!((mode(&ui).label)(ui.shell()), "Switch to preview");
    ui.keys("ctrl+e");
    assert_eq!(ui.shell().mode(), Mode::Read);
    assert_eq!((mode(&ui).label)(ui.shell()), "Switch to edit");
    ui.click("button", TO_WRITE);
    assert_eq!(ui.shell().mode(), Mode::Write);

    go(&mut ui, ontology);
    assert!(!(mode(&ui).when)(ui.shell()));
    assert!(!ui.shows("write-mode"));
    ui.keys("ctrl+e");
    assert_eq!(ui.shell().mode(), Mode::Write, "an ontology has one mode");
}

#[test]
fn what_cannot_be_edited_has_no_modes() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let canvas = vault.board().canvas;
    let mut ui = Ui::open_page(&home, &vault, canvas, &[&PLUGIN]);
    assert!(ui.shows("write-mode"));
    ui.rt.update(|s, _| s.set_uneditable(true));
    ui.frame(1.0);
    assert!(!ui.shows("write-mode"));
    ui.keys("ctrl+e");
    assert_eq!(ui.shell().mode(), Mode::Write);
    ui.rt.update(|s, _| s.set_uneditable(false));
    ui.frame(1.0);
    ui.click("button", TO_READ);
    assert_eq!(ui.shell().mode(), Mode::Read);
}

#[test]
fn the_format_toolbar_marks_the_selection() {
    let before = "Words.\none two three\nlast\n";
    let (_home, _vault, _id, mut ui) = page(before);
    let formats = [
        ("Bold", "one **two** three"),
        ("Italic", "one *two* three"),
        ("Strikethrough", "one ~~two~~ three"),
        ("Inline code", "one `two` three"),
        ("Link", "one [two]() three"),
        ("Bulleted list", "- one two three"),
        ("Quote", "> one two three"),
    ];
    assert!(ui.has("toolbar", "Formatting"));
    let places = formats.map(|(name, _)| ui.rt.find_all_by_role("button", name)[0].rect[0]);
    assert!(places.is_sorted(), "{places:?}");

    let two = before.find("two").unwrap();
    for (name, line) in formats {
        select(&mut ui, two, two + 3);
        ui.click("button", name);
        ui.frame(1.0);
        let after = before.replace("one two three", line);
        assert_eq!(text(&ui), after, "{name}");
        assert!(writing(&ui), "{name}: one types on");
        if name == "Link" {
            let inside = after.find("()").unwrap() + 1;
            assert_eq!(selection(&ui), (inside, inside));
        } else {
            ui.click("button", name);
            ui.frame(1.0);
            assert_eq!(text(&ui), before, "{name} again takes the mark away");
            ui.keys("ctrl+z");
            assert_eq!(text(&ui), after, "{name}");
        }
        ui.keys("ctrl+z");
        assert_eq!(text(&ui), before, "{name} is one step");
    }
    for (keys, line) in [("ctrl+b", formats[0].1), ("ctrl+i", formats[1].1)] {
        select(&mut ui, two, two + 3);
        ui.keys(keys);
        assert_eq!(text(&ui), before.replace("one two three", line));
        ui.keys("ctrl+z");
        assert_eq!(text(&ui), before);
    }

    ui.keys("ctrl+e");
    ui.frame(0.0);
    assert!(
        !ui.has("toolbar", "Formatting"),
        "there is nothing to format"
    );
}

#[test]
fn the_first_heading_names_the_page() {
    covers!("tree-32");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Old", "# Old\nBody\n");
    let other = vault.page("Other", "# Another heading\n");
    let mut ui = open(&home, &vault, &id);
    let title = |uuid: &str| {
        let meta = ObjectMeta::read_from_file(&vault.object(uuid).join("meta.ttl"));
        meta.expect("what the object is").title
    };
    let opened = |ui: &Ui| {
        let this = |e: &&Event| matches!(e, Event::Opened(t) if t.uuid() == Some(id.as_str()));
        ui.heard().iter().filter(this).count()
    };
    let before = opened(&ui);
    let listed = |ui: &mut Ui, name: &str| {
        ui.until_at_once("the list has the title", |s| {
            s.objects().entry(&id).is_some_and(|e| e.title == name)
        });
    };

    select(&mut ui, 2, 5);
    typed(&mut ui, "Berlin");
    assert_eq!(title(&id), "Old", "not before the page is saved");
    saved(&mut ui);
    listed(&mut ui, "Berlin");
    assert_eq!(title(&id), "Berlin");
    assert_eq!(vault.read(&id), "# Berlin\nBody\n");

    // Also when the person leaves at once. The page does not come back.
    select(&mut ui, 2, 8);
    typed(&mut ui, "Paris");
    go(&mut ui, &other);
    listed(&mut ui, "Paris");
    assert_eq!(title(&id), "Paris");
    assert_eq!(ui.shell().target().uuid(), Some(other.as_str()));
    assert_eq!(opened(&ui), before);

    // Only a save names a page, and the list never has the heading.
    ui.frame(2.0);
    settle(&mut ui);
    assert_eq!(title(&other), "Other");
    assert_eq!(ui.shell().objects().entry(&other).unwrap().title, "Other");
}

#[test]
fn a_dot_shows_that_the_text_is_not_saved() {
    covers!("shell-41");
    let (_home, vault, id, mut ui) = page("one\n");
    assert!(!ui.shows("save-dot"));
    assert!(ui.has("button", "More actions"));
    caret(&mut ui, 0);
    typed(&mut ui, "137 ");
    assert_eq!(vault.read(&id), "one\n");
    let dot = ui.look("save-dot");
    assert_eq!(dot.rect[2..], [6.0, 6.0]);
    assert!(is_color(dot.fill, 0x60a5fa), "{:?}", dot.fill);
    let unsaved = "More actions (unsaved changes)";
    let menu = ui.rt.find_all_by_role("button", unsaved).remove(0);
    assert_eq!(menu.help.as_deref(), Some(unsaved));

    saved(&mut ui);
    ui.frame(1.0);
    assert_eq!(vault.read(&id), "137 one\n");
    assert!(!ui.shows("save-dot"));
    let menu = ui.rt.find_all_by_role("button", "More actions").remove(0);
    assert_eq!(menu.help.as_deref(), Some("More actions"));
    assert!(!ui.says("Saved"));
}

fn page_key(uuid: &str) -> String {
    format!("write-page-{uuid}")
}

fn scrolled(ui: &Ui, uuid: &str) -> f64 {
    let offset = ui.rt.scroll_offset_f64(&page_key(uuid));
    offset.expect("a page that scrolls").1
}

/// What is stored of the place in the page.
fn stored(home: &TestHome, vault: &TestVault, uuid: &str) -> Option<CursorPosition> {
    load_cursor_position(home.dirs(), &vault.entry().id, uuid).expect("a readable file")
}

/// Opens the objects links lead to, in the place of the feature that reads
/// pages.
static OPENER: Plugin = Plugin {
    name: "opener",
    on_event: Some(|s, event, tx| {
        if let Event::OpenLink { href, .. } = event
            && let Some(uuid) = href.strip_prefix("cerbo:///")
        {
            s.open(Target::object(uuid), How::Push, tx);
        }
    }),
    ..Plugin::EMPTY
};

/// The links that were followed, and the pages they are in.
fn followed(ui: &Ui) -> Vec<(String, Option<String>)> {
    let links = ui.heard().iter().filter_map(|e| match e {
        Event::OpenLink { href, from } => Some((href.clone(), from.clone())),
        _ => None,
    });
    links.collect()
}

#[test]
fn a_link_is_followed_with_ctrl_after_the_page_is_saved() {
    covers!("editor-25", "tree-57");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let town = vault.page("Town", "Of the town.");
    let gone = "99999999-0000-4000-8000-000000000137";
    let web = "https://example.com/137";
    let before = format!(
        "Words.\n\n[Harbour](cerbo:///{town})\n\n[Ghost](cerbo:///{gone})\n\n[Web]({web})\n"
    );
    let id = vault.page("Start", &before);
    let mut ui = Ui::open_page(&home, &vault, &id, &[&PLUGIN, &OPENER]);
    settle(&mut ui);
    let over = |ui: &Ui, word: &str| place(ui, text(ui).find(word).unwrap() + 1);

    // A click only places the caret.
    for word in ["Harbour", "Ghost", "Web"] {
        caret(&mut ui, 0);
        let at = text(&ui).find(word).unwrap();
        let (x, y) = over(&ui, word);
        ui.click_at(x, y);
        settle(&mut ui);
        let (from, to) = selection(&ui);
        assert!(from == to && (at..=at + word.len()).contains(&to), "{word}");
    }
    // Nothing is there to open.
    caret(&mut ui, 0);
    let (x, y) = over(&ui, "Ghost");
    ctrl_click(&mut ui, x, y);
    settle(&mut ui);
    assert!(followed(&ui).is_empty());
    assert_eq!(ui.shell().target().uuid(), Some(id.as_str()));

    caret(&mut ui, 0);
    let (x, y) = over(&ui, "Web");
    ctrl_click(&mut ui, x, y);
    let from = Some(id.clone());
    assert_eq!(followed(&ui), [(web.to_owned(), from.clone())]);

    caret(&mut ui, 0);
    typed(&mut ui, "137 ");
    let (x, y) = over(&ui, "Harbour");
    assert_eq!(vault.read(&id), before, "not saved yet");
    ctrl_click(&mut ui, x, y);
    assert_eq!(followed(&ui)[1..], [(format!("cerbo:///{town}"), from)]);
    ui.until_at_once("the other page opens", |s| {
        s.doc().is_some_and(|d| d.uuid() == town)
    });
    assert_eq!(vault.read(&id), format!("137 {before}"));
    assert_eq!(vault.read(&town), "Of the town.");
}

#[test]
fn the_others_learn_what_is_selected() {
    covers!("agent-19");
    let (_home, _vault, id, mut ui) = page("One two three\n");
    let selected = |ui: &Ui| ui.shell().facts().selection.clone();
    caret_at(&mut ui, " two");
    assert_eq!(selected(&ui), None);
    for _ in 0..5 {
        ui.keys("shift+right");
    }
    assert_eq!(selection(&ui), (3, 8));
    // Without the spaces around it.
    let two = ChatItem {
        uuid: Some(id),
        title: "Page".into(),
        quote: Some("two".into()),
        comment: None,
    };
    assert_eq!(selected(&ui), Some(two.clone()));
    ui.keys("right");
    assert_eq!(selected(&ui), None, "nothing is selected any more");

    ui.keys("shift+left");
    assert_eq!(selection(&ui), (7, 8));
    assert_eq!(selected(&ui), None, "a space is no passage");
    for _ in 0..3 {
        ui.keys("shift+left");
    }
    assert_eq!(selected(&ui), Some(two));
    ui.keys("ctrl+e");
    assert_eq!(ui.shell().mode(), Mode::Read);
    assert_eq!(selected(&ui), None, "the page is only read now");
}

#[test]
fn the_title_waits_until_git_is_done() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Old", "# Berlin 137\n");
    let mut ui = open(&home, &vault, &id);
    let title = || {
        let meta = ObjectMeta::read_from_file(&vault.object(&id).join("meta.ttl"));
        meta.expect("what the object is").title
    };
    let written = |ui: &Ui| ui.heard().iter().any(|e| matches!(e, Event::VaultWritten));
    let hold = ui.rt.state.hold_saves("a test");
    // A save that was on its way when git began.
    let saved = Event::DocSaved(id.clone());
    ui.rt.update(|s, tx| s.emit(saved, tx));
    settle(&mut ui);
    assert_eq!(title(), "Old", "git is still at work");
    assert!(!written(&ui));

    drop(hold);
    ui.until_at_once("the list has the title", |s| {
        let entry = s.objects().entry(&id);
        entry.is_some_and(|e| e.title == "Berlin 137")
    });
    assert_eq!(title(), "Berlin 137");
    assert!(written(&ui), "git looks again");
}

#[test]
fn the_end_of_a_page_is_in_the_window() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Long", &lines(200));
    let mut ui = open(&home, &vault, &id);
    let bottom = |ui: &Ui, key: &str| {
        let [_, y, _, h] = ui.look(key).rect;
        y + h
    };
    let (page, main) = (bottom(&ui, &page_key(&id)), bottom(&ui, "main"));
    assert!((page - main).abs() < 0.5, "{page}, not {main}");
    ui.keys("ctrl+end");
    settle(&mut ui);
    let end = text(&ui).len();
    assert_eq!(selection(&ui), (end, end));
    let [_, y, _, h] = ui.rt.text_line(FIELD, end).expect("a row").rect;
    assert!(y + h <= main + 0.5, "{} is below {main}", y + h);
}

/// Lines that say which they are.
fn lines(count: usize) -> String {
    let lines: Vec<String> = (1..=count).map(|i| format!("line {i}")).collect();
    lines.join("\n")
}

/// Whether the row of the caret is on the screen.
fn sees_caret(ui: &Ui, uuid: &str) -> bool {
    let [_, top, _, height] = ui.look(&page_key(uuid)).rect;
    let row = ui.rt.text_line(FIELD, selection(ui).0).expect("a row").rect;
    row[1] >= top - 0.5 && row[1] + row[3] <= top + height + 0.5
}

#[test]
fn the_caret_and_the_scroll_come_back() {
    covers!("editor-11", "editor-12", "shell-16");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Long", &lines(200));
    let other = vault.page("Other", &lines(3));
    let read = vault.page("Read", &lines(3));
    let mut ui = open(&home, &vault, &id);
    let at = text(&ui).find("line 137").unwrap() + 2;
    caret(&mut ui, at);
    typed(&mut ui, "X");
    let key = page_key(&id);
    ui.rt.update(|_, tx| tx.scroll_to_instant(key, 0.0, 3100.0));
    settle(&mut ui);
    let left = scrolled(&ui, &id);
    assert!((left - 3100.0).abs() < 1.0, "{left}");
    // A pause after the last edit is enough.
    ui.until("the place is stored", |_| {
        stored(&home, &vault, &id).is_some()
    });
    let place = stored(&home, &vault, &id).unwrap();
    assert_eq!((place.line, place.column), (137, 4));
    assert!((place.scroll_top - left).abs() <= 2.0, "{place:?}");
    assert!(
        !vault.path().join("cursor.toml").exists(),
        "no part of the vault"
    );

    let same = |ui: &Ui, how: &str| {
        assert_eq!(selection(ui), (at + 1, at + 1), "{how}");
        let now = scrolled(ui, &id);
        assert!((now - left).abs() <= 2.0, "{how}: {now}, not {left}");
        assert!(writing(ui), "{how}");
    };
    same(&ui, "nothing happened");
    for (leave, back) in [("ctrl+e", "ctrl+e"), ("escape", "i")] {
        ui.keys(leave);
        settle(&mut ui);
        assert_eq!(ui.shell().mode(), Mode::Read);
        ui.keys(back);
        settle(&mut ui);
        same(&ui, back);
    }
    go(&mut ui, &other);
    go(&mut ui, &id);
    same(&ui, "another page");

    // A page that is only read has no place.
    ui.keys("ctrl+e");
    go(&mut ui, &read);
    go(&mut ui, &id);
    assert_eq!(stored(&home, &vault, &read), None);
    ui.keys("ctrl+e");
    settle(&mut ui);
    same(&ui, "reading another page");

    // Leaving stores a place nobody typed at.
    caret_at(&mut ui, "line 60\n");
    ui.keys("escape");
    ui.until_at_once("the new place is stored", |_| {
        stored(&home, &vault, &id).is_some_and(|p| (p.line, p.column) == (60, 1))
    });
    ui.keys("i");
    settle(&mut ui);
    caret(&mut ui, at + 1);
    let key = page_key(&id);
    ui.rt.update(|_, tx| tx.scroll_to_instant(key, 0.0, 3100.0));
    settle(&mut ui);
    // So does closing the app.
    ui.close();
    ui.until_at_once("the last place is stored", |_| {
        stored(&home, &vault, &id).is_some_and(|p| (p.line, p.column) == (137, 4))
    });
    let place = stored(&home, &vault, &id).unwrap();
    assert!((place.scroll_top - left).abs() <= 2.0, "{place:?}");
    drop(ui);
    let ui = open(&home, &vault, &id);
    same(&ui, "a restart");
}

#[test]
fn a_restored_caret_can_be_seen() {
    covers!("editor-12");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Long", &lines(200));
    let vault_id = &vault.entry().id;
    // As the old app left it, whose lines have another height.
    let place = CursorPosition {
        line: 137,
        column: 4000,
        scroll_top: 0.0,
    };
    save_cursor_position(home.dirs(), vault_id, &id, place, |_| true).unwrap();
    let ui = open(&home, &vault, &id);
    let end = text(&ui).find("line 137").unwrap() + "line 137".len();
    assert_eq!(selection(&ui), (end, end), "the column ends with the line");
    assert!(scrolled(&ui, &id) > 0.0);
    assert!(sees_caret(&ui, &id));
}

#[test]
fn a_page_that_became_shorter_does_not_hold_the_person() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Long", &lines(100));
    let place = CursorPosition {
        line: 90,
        column: 1,
        scroll_top: 13700.0,
    };
    save_cursor_position(home.dirs(), &vault.entry().id, &id, place, |_| true).unwrap();
    let mut ui = open(&home, &vault, &id);
    let max = ui.rt.scroll_max_f64(&page_key(&id)).unwrap().1;
    assert!((scrolled(&ui, &id) - max).abs() < 1.0, "as far as it goes");
    ui.scroll("textbox", "Text of Long", 300.0);
    ui.frame(1.0);
    settle(&mut ui);
    let there = scrolled(&ui, &id);
    assert!(there < max - 100.0, "{there} of {max}");
    // Another layout does not take the page back.
    ui.resize(1100.0, 700.0);
    settle(&mut ui);
    let now = scrolled(&ui, &id);
    assert!((now - there).abs() < 1.0, "{now}, not {there}");
}

#[test]
fn a_page_without_a_usable_place_has_a_default() {
    covers!("editor-13");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let new = vault.page("New", &lines(200));
    let short = vault.page("Short", "one line");
    let cut = vault.page("Cut", &lines(200));
    let place = CursorPosition {
        line: 1370,
        column: 1,
        scroll_top: 137.0,
    };
    save_cursor_position(home.dirs(), &vault.entry().id, &cut, place, |_| true).unwrap();
    let mut ui = open(&home, &vault, &new);
    let second = "line 1\n".len();
    assert_eq!(selection(&ui), (second, second));
    assert_eq!(scrolled(&ui, &new), 0.0);

    go(&mut ui, &short);
    assert_eq!(selection(&ui), (8, 8));

    go(&mut ui, &cut);
    let end = text(&ui).len();
    assert_eq!(selection(&ui), (end, end));
    let max = ui.rt.scroll_max_f64(&page_key(&cut)).unwrap().1;
    assert!(max > 0.0);
    assert!((scrolled(&ui, &cut) - max).abs() < 1.0);
    assert!(sees_caret(&ui, &cut));
}
