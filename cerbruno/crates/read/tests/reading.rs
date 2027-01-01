//! Reading mode: tasks, scrolling, the outline, a page that changes.

mod common;

use cerbruno_shell::{DocState, Event, Mode};
use cerbruno_testkit::{TestHome, Ui, covers};
use common::{PLUGINS, reading, scrolled, settle, top_of, until_open, writing};
use rune::{Key, KeyEvent, Mods, PhysicalInput, PhysicalKeyCode};

const TASKS: &str = "# List\n\n- [ ] Milk\n- [x] Bread [137]\n  - [ ] Rye\n\n```\n- [ ] in code\n```\n\n\
    1. [ ] Numbered\n\n- Not a task\n";

/// The box in front of these words.
fn task(ui: &Ui, words: &str) -> rune::ElementInfo {
    let found = ui.rt.find_all_by_role("checkbox", words);
    found
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no task {words}"))
}

/// Whether it is drawn as done, in the colour of the app.
fn is_done(ui: &mut Ui, words: &str) -> bool {
    ui.frame(1.0);
    let done = task(ui, "Bread [137]").fill;
    task(ui, words).fill == done
}

#[test]
fn the_page_is_read_and_an_unknown_one_says_so() {
    covers!("tree-56");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plans", "# My plans\n\nBuy 137 tiles.");
    let mut ui = reading(&home, &vault, &page);
    assert!(ui.has("heading", "My plans"));
    assert!(ui.says("Buy 137 tiles."));
    assert!(ui.has("document", "Plans"));
    assert_eq!(scrolled(&ui), 0.0);
    // Nothing of it was written.
    settle(&mut ui);
    assert_eq!(vault.read(&page), "# My plans\n\nBuy 137 tiles.");
    drop(ui);

    let nobody = "00000137-0000-4000-8000-000000000137";
    let mut ui = Ui::open_page(&home, &vault, nobody, PLUGINS);
    ui.until_said(nobody);
}

#[test]
fn a_box_is_ticked_and_saved_at_once() {
    covers!("editor-38", "editor-39");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("List", TASKS);
    let mut ui = reading(&home, &vault, &page);
    assert!(!is_done(&mut ui, "Milk"));
    ui.click("checkbox", "Milk");
    assert_eq!(
        ui.shell().doc().unwrap().text(),
        TASKS.replacen("[ ] Milk", "[x] Milk", 1)
    );
    assert!(is_done(&mut ui, "Milk"));
    // Without the pause of the editor, for the clock stands still.
    ui.until_at_once("it is saved", |s| {
        *s.doc().unwrap().state() == DocState::Clean
    });
    assert_eq!(vault.read(&page), TASKS.replacen("[ ] Milk", "[x] Milk", 1));

    // Nested, and after a task-like line in code.
    ui.click("checkbox", "Rye");
    ui.click("checkbox", "Numbered");
    ui.until_at_once("both are saved", |s| {
        *s.doc().unwrap().state() == DocState::Clean
    });
    let all = TASKS
        .replacen("[ ] Milk", "[x] Milk", 1)
        .replace("[ ] Rye", "[x] Rye")
        .replace("[ ] Numbered", "[x] Numbered");
    assert_eq!(vault.read(&page), all);

    // Space on the focused box takes it back.
    let milk = task(&ui, "Milk");
    assert!(
        milk.focused || task(&ui, "Numbered").focused,
        "a click focuses the box"
    );
    ui.keys("space");
    ui.until_at_once("it is saved", |s| {
        *s.doc().unwrap().state() == DocState::Clean
    });
    assert_eq!(
        vault.read(&page),
        all.replace("[x] Numbered", "[ ] Numbered")
    );
}

#[test]
fn a_deleted_page_says_so_and_shows_the_ways_out() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let failed = || {
        let page = vault.page("List", TASKS);
        let mut ui = reading(&home, &vault, &page);
        cerbo_core::object::object_delete(vault.ctx(), &page).unwrap();
        ui.click("checkbox", "Milk");
        ui.until("it cannot be saved", |s| {
            let state = s.doc().map(|d| d.state());
            matches!(state, Some(DocState::Failed(_)))
        });
        ui.rt.update(|s, _| s.reload_objects());
        ui.until_said("This page was deleted. Your text is not saved.");
        (ui, page)
    };
    let (mut ui, page) = failed();
    assert!(!ui.says("Not saved:"));
    for width in [1100.0, 700.0, 360.0] {
        ui.resize(width, 760.0);
        ui.frame(1.0);
        let [left, _, wide, _] = ui.look(&format!("read-page-{page}")).rect;
        for key in ["read-edit", "read-discard"] {
            let [x, _, w, _] = ui.look(key).rect;
            assert!(x >= left && x + w <= left + wide, "{key} at {width}");
        }
    }
    ui.click_key("read-edit");
    assert_eq!(ui.shell().mode(), Mode::Write);
    assert!(ui.shell().doc().unwrap().text().contains("[x] Milk"));

    drop(ui);

    let (mut ui, _) = failed();
    ui.click_key("read-discard");
    ui.frame(1.0);
    assert_eq!(ui.shell().doc().unwrap().text(), TASKS);
    assert!(!ui.shows("read-notice"));
}

#[test]
fn a_click_on_the_words_of_a_task_does_nothing() {
    covers!("editor-38");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("List", TASKS);
    let mut ui = reading(&home, &vault, &page);
    let [x, y, w, h] = task(&ui, "Milk").rect;
    for right in [20.0, 60.0, 400.0] {
        ui.click_at(x + w + right, y + h / 2.0);
    }
    settle(&mut ui);
    assert_eq!(vault.read(&page), TASKS);
    assert!(!is_done(&mut ui, "Milk"));
}

#[test]
fn ticking_far_down_does_not_move_the_page() {
    covers!("editor-38");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let long = "A line of words.\n\n".repeat(60);
    let page = vault.page(
        "List",
        &format!("{long}- [ ] Far down\n- [x] Bread [137]\n\n{long}"),
    );
    let mut ui = reading(&home, &vault, &page);
    while ui.rt.find_all_by_role("checkbox", "Far down").is_empty() {
        ui.scroll("document", "List", -300.0);
        ui.frame(0.5);
    }
    ui.scroll("document", "List", -300.0);
    settle(&mut ui);
    let (at, place) = (scrolled(&ui), task(&ui, "Far down").rect);
    ui.click("checkbox", "Far down");
    ui.until_at_once("it is saved", |s| {
        *s.doc().unwrap().state() == DocState::Clean
    });
    settle(&mut ui);
    assert!(vault.read(&page).contains("- [x] Far down"));
    assert_eq!((scrolled(&ui), task(&ui, "Far down").rect), (at, place));
}

#[test]
fn tasks_have_a_larger_box_and_no_bullet() {
    covers!("editor-40", "editor-41");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("List", TASKS);
    let ui = reading(&home, &vault, &page);
    let all = ui.rt.elements();
    let words = |words: &str| {
        let found = all.iter().find(|e| e.text.as_deref() == Some(words));
        found.unwrap_or_else(|| panic!("no words {words}")).clone()
    };
    let bullets = all.iter().filter(|e| e.text.as_deref() == Some("•"));
    let bullets: Vec<f32> = bullets.map(|e| e.rect[1]).collect();
    let line = |text: &str| words(text).rect[1];
    // Only the entry that is not a task may have one.
    assert!(
        bullets.iter().all(|y| (y - line("Not a task")).abs() < 4.0),
        "{bullets:?}"
    );
    for text in ["Milk", "Bread [137]", "Rye", "Numbered"] {
        let ([_, y, w, h], text) = (task(&ui, text).rect, words(text));
        assert!(
            (w - 1.1 * 16.8).abs() < 0.6 && (h - w).abs() < 0.1,
            "{w} x {h}"
        );
        // On the line of its words, which is as high as any other.
        let middle = text.rect[1] + text.rect[3] / 2.0;
        assert!((y + h / 2.0 - middle).abs() < 2.0);
        assert!((text.rect[3] - words("Not a task").rect[3]).abs() < 0.6);
    }
}

fn press(ui: &mut Ui, key: Key, code: PhysicalKeyCode) {
    let mods = Mods::NONE;
    let input = PhysicalInput::Key {
        key: code,
        mods,
        pressed: true,
        repeat: false,
        text: None,
        consumed_mods: mods,
    };
    ui.rt
        .physical_key_input(input, KeyEvent { key, mods }, None);
    ui.frame(0.0);
}

#[test]
fn j_and_k_scroll_the_page() {
    covers!("editor-44", "editor-45", "shell-26", "shell-27");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Long", &"A line of words.\n\n".repeat(100));
    let mut ui = reading(&home, &vault, &page);
    ui.keys("j");
    for _ in 0..3 {
        ui.frame(1.0 / 60.0);
    }
    let under_way = scrolled(&ui);
    assert!(
        under_way > 0.0 && under_way < 90.0,
        "it glides: {under_way}"
    );
    settle(&mut ui);
    assert_eq!(scrolled(&ui), 100.0);
    ui.keys("down");
    settle(&mut ui);
    assert_eq!(scrolled(&ui), 200.0);
    // The key at the place of J types something else on another layout.
    press(&mut ui, Key::Text("о".into()), PhysicalKeyCode::KeyJ);
    settle(&mut ui);
    assert_eq!(scrolled(&ui), 300.0);
    press(&mut ui, Key::Text("л".into()), PhysicalKeyCode::KeyK);
    settle(&mut ui);
    assert_eq!(scrolled(&ui), 200.0);
    ui.keys("up");
    ui.keys("k");
    settle(&mut ui);
    assert_eq!(scrolled(&ui), 0.0);
    ui.keys("k");
    settle(&mut ui);
    assert_eq!(scrolled(&ui), 0.0, "not above the top");

    // Not with a modifier.
    ui.keys("alt+j");
    ui.keys("shift+down");
    settle(&mut ui);
    assert_eq!(scrolled(&ui), 0.0);
}

#[test]
fn j_and_k_are_letters_while_writing() {
    covers!("editor-44", "shell-26");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let text = "A line of words.\n\n".repeat(100);
    let page = vault.page("Long", &text);
    let mut ui = writing(&home, &vault, &page);
    let key = format!("write-page-{page}");
    // No field has the focus.
    ui.keys("j");
    ui.keys("k");
    settle(&mut ui);
    assert_eq!(common::scroll_offset(&ui, &key), [0.0, 0.0]);
    assert_eq!(ui.shell().doc().unwrap().text(), text);

    ui.click_key("write-field");
    ui.rt.update(|s, _| {
        s.doc_edit().unwrap().set_caret(0);
    });
    ui.frame(0.0);
    ui.keys("j");
    ui.keys("k");
    settle(&mut ui);
    assert!(ui.shell().doc().unwrap().text().starts_with("jkA line"));
    assert_eq!(common::scroll_offset(&ui, &key), [0.0, 0.0]);
}

/// The middle of the first text with these words.
fn middle_of(ui: &Ui, words: &str) -> (f32, f32) {
    let mut all = ui.rt.elements().into_iter();
    let found = all.find(|e| !e.exiting && e.text.as_deref() == Some(words));
    middle(found.unwrap_or_else(|| panic!("no words {words}")).rect)
}

fn middle([x, y, w, h]: [f32; 4]) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

fn double_click_at(ui: &mut Ui, (x, y): (f32, f32)) {
    // So that it is no part of the clicks before.
    ui.frame(1.0);
    ui.click_at(x, y);
    ui.click_at(x, y);
    ui.frame(0.0);
}

#[test]
fn a_double_click_on_the_text_starts_writing() {
    covers!("editor-04");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let text = format!(
        "Plain words.\n\nTo [the web](https://example.com/137) go.\n\n\
         | Name | Age |\n|---|---|\n| Ann | 137 |\n\n{TASKS}"
    );
    let page = vault.page("Plans", &text);
    let plugins = &[&common::MODES, &common::EDITOR, &cerbruno_read::PLUGIN];
    let mut ui = Ui::open_page(&home, &vault, &page, plugins);
    ui.keys("alt+r");
    ui.frame(0.1);

    // What does something of its own does that, and no more.
    let web = common::link(&ui, "https://example.com/137");
    double_click_at(&mut ui, web);
    assert_eq!(ui.shell().mode(), Mode::Read, "a link");
    assert!(!ui.outside().addresses.is_empty());
    let header = ui.rt.find_all_by_role("button", "Sort by Name")[0].rect;
    double_click_at(&mut ui, middle(header));
    assert_eq!(ui.shell().mode(), Mode::Read, "a header of a table");
    let milk = task(&ui, "Milk").rect;
    double_click_at(&mut ui, middle(milk));
    assert_eq!(ui.shell().mode(), Mode::Read, "a box");
    ui.until_at_once("it is saved", |s| {
        *s.doc().unwrap().state() == DocState::Clean
    });
    assert_eq!(vault.read(&page), text, "ticked and cleared again");

    // One click is not enough, and neither are two slow ones.
    let words = middle_of(&ui, "Plain words.");
    ui.frame(1.0);
    ui.click_at(words.0, words.1);
    ui.frame(1.0);
    ui.click_at(words.0, words.1);
    assert_eq!(ui.shell().mode(), Mode::Read);

    let cell = middle_of(&ui, "Ann");
    let [x, y, _, _] = ui.look(&format!("read-page-{page}")).rect;
    for (place, what) in [
        (words, "words"),
        (cell, "a cell"),
        ((x + 8.0, y + 8.0), "the margin"),
    ] {
        double_click_at(&mut ui, place);
        assert_eq!(ui.shell().mode(), Mode::Write, "{what}");
        ui.keys("alt+r");
        ui.frame(0.1);
        assert_eq!(ui.shell().mode(), Mode::Read);
    }
}

#[test]
fn a_dialog_keeps_j_to_itself() {
    covers!("editor-44");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let guide = "b7000137-0000-4000-8000-000000000002";
    common::attach(&vault, guide, "Guide.pdf", b"%PDF-1.4");
    let words = "Words.\n\n".repeat(100);
    let page = vault.page("Long", &format!("[Guide](cerbo:///{guide})\n\n{words}"));
    let mut ui = reading(&home, &vault, &page);
    ui.until_shown("button", "Delete attachment");
    ui.click("button", "Delete attachment");
    ui.until_said("Delete attachment?");
    ui.keys("j");
    ui.keys("down");
    settle(&mut ui);
    assert_eq!(scrolled(&ui), 0.0);
}

const HEADINGS: &str = "---\n# not: this\n---\n\nUnderlined\n==========\n\n#### Deep *one*\n\n\
    ```\n# In code\n```\n\n<div>\n# In HTML\n</div>\n\n## Second\n";

fn open_outline(ui: &mut Ui) {
    ui.click("tab", "Outline");
    ui.frame(0.1);
}

/// The entries of the outline: their words, and how far they are indented.
fn outline(ui: &Ui) -> Vec<(String, f32)> {
    let count = ui.shell().facts().outline.len();
    let all = (0..count).map(|i| ui.look(&format!("read-outline-{i}")));
    let all = all.map(|e| {
        let label = e.label.clone().unwrap_or_default();
        let words = ui.rt.elements();
        let own = words
            .iter()
            .find(|w| w.text.as_deref() == Some(&label) && w.path.starts_with(&e.path));
        (label, own.expect("its words").rect[0] - e.rect[0])
    });
    all.collect()
}

#[test]
fn the_outline_lists_the_headings() {
    covers!("shell-106");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plans", HEADINGS);
    let bare = vault.page("Bare", "No headings here.");
    let mut ui = reading(&home, &vault, &page);
    open_outline(&mut ui);
    let shown = outline(&ui);
    let words: Vec<_> = shown.iter().map(|(words, _)| words.as_str()).collect();
    assert_eq!(words, ["Underlined", "Deep *one*", "Second"]);
    // By how they are nested, not by their level.
    assert!(shown[1].1 > shown[0].1 + 10.0);
    assert_eq!(shown[1].1, shown[2].1);
    drop(ui);

    let mut ui = reading(&home, &vault, &bare);
    open_outline(&mut ui);
    assert!(ui.says("This page has no headings."));
}

#[test]
fn the_outline_follows_a_change() {
    covers!("shell-107");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plans", "# One\n\n");
    let mut ui = writing(&home, &vault, &page);
    open_outline(&mut ui);
    ui.type_text("write-field", "## Two");
    ui.frame(0.0);
    let words: Vec<_> = outline(&ui).into_iter().map(|(words, _)| words).collect();
    assert_eq!(words, ["One", "Two"]);
    assert_eq!(vault.read(&page), "# One\n\n", "before it is saved");
}

#[test]
fn the_outline_works_while_writing() {
    covers!("shell-108", "shell-109");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let text = long_page();
    let page = vault.page("Long", &text);
    let mut ui = writing(&home, &vault, &page);
    open_outline(&mut ui);
    settle(&mut ui);
    ui.click("link", "Second");
    settle(&mut ui);
    let doc = ui.shell().doc().unwrap();
    assert_eq!(doc.edit().focus, text.find("## Second").unwrap());
    let key = format!("write-page-{page}");
    assert!(common::scroll_offset(&ui, &key)[1] > 500.0);
    let view = ui.look(&key).rect;
    let caret = ui
        .look("write-field")
        .caret
        .expect("the field has the focus");
    assert!(
        (caret[1] - view[1]).abs() < 10.0,
        "at the top: {caret:?} in {view:?}"
    );
    assert_eq!(marked(&ui).as_deref(), Some("Second"));

    for _ in 0..40 {
        ui.scroll("document", "Editor", 500.0);
        ui.frame(0.2);
    }
    settle(&mut ui);
    assert_eq!(marked(&ui).as_deref(), Some("First"));
}

const PART: usize = 40;

/// Three headings with much text under each.
fn long_page() -> String {
    let words = "A line of words.\n\n".repeat(PART);
    ["First", "Second", "Third"]
        .map(|h| format!("## {h}\n\n{words}"))
        .concat()
}

fn marked(ui: &Ui) -> Option<String> {
    let at = ui.shell().facts().heading?;
    let entry = ui.look(&format!("read-outline-{at}"));
    let words = ui
        .rt
        .elements()
        .into_iter()
        .find(|w| w.text.is_some() && w.path.starts_with(&entry.path));
    assert_eq!(words?.text_style?.weight, 600.0, "the current one is bold");
    entry.label
}

#[test]
fn the_outline_jumps_and_marks_the_current_heading() {
    covers!("shell-108", "shell-109");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Long", &long_page());
    let mut ui = reading(&home, &vault, &page);
    open_outline(&mut ui);
    settle(&mut ui);
    assert_eq!(marked(&ui).as_deref(), Some("First"));
    ui.click("link", "Second");
    settle(&mut ui);
    let at = top_of(&ui, "Second").expect("it is in view");
    assert!((0.0..60.0).contains(&at), "at the top, not at {at}");
    assert_eq!(marked(&ui).as_deref(), Some("Second"));
    // The last one cannot come to the top, yet it stays marked.
    ui.click("link", "Third");
    settle(&mut ui);
    assert_eq!(marked(&ui).as_deref(), Some("Third"));

    // The wheel takes over.
    for _ in 0..40 {
        ui.scroll("document", "Long", 500.0);
        ui.frame(0.2);
    }
    settle(&mut ui);
    assert_eq!(scrolled(&ui), 0.0);
    assert_eq!(marked(&ui).as_deref(), Some("First"));
    while top_of(&ui, "Second").is_none_or(|y| y > -100.0) {
        ui.scroll("document", "Long", -200.0);
        ui.frame(0.2);
    }
    settle(&mut ui);
    assert_eq!(marked(&ui).as_deref(), Some("Second"));
}

#[test]
fn the_outline_marks_the_heading_after_a_mode_switch() {
    covers!("shell-109");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Long", &long_page());
    let mut ui = writing(&home, &vault, &page);
    open_outline(&mut ui);
    settle(&mut ui);
    ui.click("link", "Second");
    settle(&mut ui);
    assert_eq!(marked(&ui).as_deref(), Some("Second"));
    ui.keys("alt+r");
    settle(&mut ui);
    assert_eq!(scrolled(&ui), 0.0);
    assert_eq!(marked(&ui).as_deref(), Some("First"));

    // Whatever Write mode was about to find out when it was left.
    for frames in 0..6 {
        ui.keys("alt+w");
        for _ in 0..frames {
            ui.frame(1.0 / 60.0);
        }
        ui.keys("alt+r");
        settle(&mut ui);
        assert_eq!(marked(&ui).as_deref(), Some("First"), "{frames} frames");
    }
}

#[test]
fn a_mode_switch_does_not_parse_again() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let large = vault.large_page();
    let mut ui = writing(&home, &vault, large);
    open_outline(&mut ui);
    settle(&mut ui);
    let parses = |ui: &Ui| cerbruno_read::parses(ui.shell());
    assert_eq!(parses(&ui), 1, "the outline and the page share it");
    for keys in ["alt+r", "alt+w", "alt+r", "alt+w"] {
        ui.keys(keys);
        settle(&mut ui);
        assert_eq!(parses(&ui), 1, "{keys}");
    }
    ui.rt.update(|s, tx| {
        s.doc_edit().unwrap().set_caret(0);
        tx.focus("write-field", false);
    });
    ui.frame(0.0);
    ui.keys("x");
    settle(&mut ui);
    assert!(ui.shell().doc().unwrap().text().starts_with('x'));
    assert_eq!(parses(&ui), 2, "one key, one time");
    ui.keys("alt+r");
    settle(&mut ui);
    assert_eq!(parses(&ui), 2);
}

#[test]
fn a_page_changed_by_another_program_is_shown_anew() {
    covers!("editor-57", "editor-58", "editor-61");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let long = "A line of words.\n\n".repeat(60);
    let text = format!("{long}The middle.\n\n{long}");
    let page = vault.page("Long", &text);
    let mut ui = reading(&home, &vault, &page);
    while top_of(&ui, "The middle.").is_none_or(|y| y > 300.0) {
        ui.scroll("document", "Long", -300.0);
        ui.frame(0.3);
    }
    settle(&mut ui);
    // Until it is the block at the top.
    while top_of(&ui, "The middle.").is_some_and(|y| y > 0.0) {
        ui.scroll("document", "Long", -20.0);
        ui.frame(0.3);
    }
    settle(&mut ui);
    let before = top_of(&ui, "The middle.").expect("it is in view");

    vault.write(&page, &format!("New at the top.\n\nAnd 137.\n\n{text}"));
    ui.until("the new text is there", |s| {
        s.doc()
            .is_some_and(|d| d.text().starts_with("New at the top."))
    });
    settle(&mut ui);
    let after = top_of(&ui, "The middle.").expect("still in view");
    assert!((after - before).abs() < 2.0, "from {before} to {after}");
    assert!(!ui.shell().dialog_open(), "nobody is asked");
    assert!(!ui.shows("read-notice"));

    // The same text once more is no change at all.
    let changes = |ui: &Ui| {
        let heard = ui.heard().iter();
        heard.filter(|e| matches!(e, Event::DocChanged)).count()
    };
    let noticed = |ui: &Ui| {
        let heard = ui.heard().iter();
        heard
            .filter(|e| matches!(e, Event::FilesChanged(_)))
            .count()
    };
    let (seen, files) = (changes(&ui), noticed(&ui));
    vault.write(&page, &vault.read(&page));
    while noticed(&ui) == files {
        settle(&mut ui);
    }
    settle(&mut ui);
    assert_eq!(changes(&ui), seen);
    assert!(!ui.shell().dialog_open());
    until_open(&mut ui, &page);
}
