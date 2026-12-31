//! The open page is changed by another program.

mod common;

use cerbruno_shell::DocState;
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use common::{in_dark, scroll_offset, settle, writing};
use rune::Ime;

const TITLE: &str = "External changes detected";
const TEXT: &str =
    "This page changed on disk. Load the updated version or overwrite it with your current draft.";

/// A page with a draft that says "mine", while the disk says "theirs".
fn asked(home: &TestHome, vault: &TestVault) -> (Ui, String) {
    let page = vault.page("Plans", "The plan.\n");
    let mut ui = writing(home, vault, &page);
    in_dark(&mut ui, false);
    ui.type_text("write-field", "mine 137 ");
    vault.write(&page, "The plan is theirs.\n");
    ui.until_shown("group", TITLE);
    // The question takes no key before that.
    ui.frame(1.1);
    (ui, page)
}

/// Take one step back in the editor, and wait until the page is saved.
fn undo(ui: &mut Ui) {
    ui.frame(1.0);
    ui.click_key("write-field");
    ui.keys("ctrl+z");
    ui.until("it is saved", |s| {
        *s.doc().unwrap().state() == DocState::Clean
    });
    settle(ui);
}

fn draft(ui: &Ui) -> String {
    ui.shell().doc().expect("the page").text().to_owned()
}

fn is_asked(ui: &Ui) -> bool {
    ui.has("group", TITLE)
}

#[test]
fn a_draft_and_a_change_on_disk_ask() {
    covers!("editor-59");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let (mut ui, page) = asked(&home, &vault);
    assert!(ui.says(TITLE) && ui.says(TEXT));
    for name in ["Preview diff", "Load changes", "Overwrite"] {
        assert!(ui.has("button", name), "{name}");
    }
    // Nothing is saved while the question is open.
    settle(&mut ui);
    settle(&mut ui);
    assert_eq!(vault.read(&page), "The plan is theirs.\n");
    ui.click("button", "Load changes");
    ui.until("theirs is loaded", |s| {
        s.doc().unwrap().text() == "The plan is theirs.\n"
    });
    settle(&mut ui);
    assert!(!is_asked(&ui) && !ui.shows("read-notice"));
    assert_eq!(vault.read(&page), "The plan is theirs.\n");
}

#[test]
fn overwrite_writes_the_draft() {
    covers!("editor-59");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let (mut ui, page) = asked(&home, &vault);
    let mine = draft(&ui);
    assert!(mine.contains("mine 137"));
    ui.click("button", "Overwrite");
    ui.until("it is saved", |s| {
        *s.doc().unwrap().state() == DocState::Clean
    });
    settle(&mut ui);
    assert_eq!((vault.read(&page), draft(&ui)), (mine.clone(), mine));
    assert!(!is_asked(&ui));
}

#[test]
fn arrows_choose_and_enter_presses() {
    covers!("editor-59");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let after = |keys: &[&str]| {
        let (mut ui, page) = asked(&home, &vault);
        let mine = draft(&ui);
        keys.iter().for_each(|key| ui.keys(key));
        ui.keys("enter");
        settle(&mut ui);
        settle(&mut ui);
        let shows_diff = ui.shows("read-changes-diff");
        (shows_diff, vault.read(&page) == mine, draft(&ui) == mine)
    };
    assert_eq!(after(&[]), (true, false, true), "Preview diff");
    assert_eq!(after(&["right"]), (false, false, false), "Load changes");
    assert_eq!(after(&["right", "down"]), (false, true, true), "Overwrite");
    assert_eq!(
        after(&["left"]),
        (false, true, true),
        "round to the last one"
    );
    assert_eq!(after(&["left", "right"]), (true, false, true));
}

#[test]
fn typing_goes_on_under_the_question() {
    covers!("editor-59");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plans", "The plan.\n");
    let mut ui = writing(&home, &vault, &page);
    ui.type_text("write-field", "mine 137 ");
    vault.write(&page, "The plan is theirs.\n");
    ui.until_shown("group", TITLE);
    ui.frame(0.0);
    let at = ui.shell().doc().unwrap().edit().focus;
    let mut mine = draft(&ui);
    for key in [
        "p",
        "l",
        "enter",
        "space",
        "enter",
        "x",
        "backspace",
        "right",
    ] {
        ui.keys(key);
        // Longer than a second in all, but never one without a key.
        ui.frame(0.4);
    }
    mine.insert_str(at, "pl\n \n");
    assert_eq!(draft(&ui), mine, "no letter is lost");
    assert!(is_asked(&ui) && ui.has("button", "Preview diff"));
    assert_eq!(*ui.shell().doc().unwrap().state(), DocState::ChangedOutside);
    assert_eq!(vault.read(&page), "The plan is theirs.\n");
    // After a pause the keys are for the question.
    ui.frame(1.1);
    ui.keys("p");
    ui.until_said("theirs");
    assert_eq!(draft(&ui), mine);
}

#[test]
fn the_question_waits_for_an_input_method() {
    covers!("editor-59");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plans", "The plan.\n");
    let mut ui = writing(&home, &vault, &page);
    ui.type_text("write-field", "mine 137 ");
    let at = ui.shell().doc().unwrap().edit().focus;
    let mut mine = draft(&ui);
    ui.rt
        .ime(Ime::Preedit("ni".into(), Some((2, 2)), Vec::new()));
    ui.frame(0.0);
    vault.write(&page, "The plan is theirs.\n");
    ui.until_at_once("the change is seen", |s| {
        *s.doc().unwrap().state() == DocState::ChangedOutside
    });
    settle(&mut ui);
    settle(&mut ui);
    assert!(!is_asked(&ui), "in the middle of a word");
    ui.rt.ime(Ime::Commit("你".into()));
    ui.frame(0.0);
    ui.frame(0.5);
    assert!(!is_asked(&ui), "the next word may follow");
    mine.insert(at, '你');
    assert_eq!(draft(&ui), mine);
    ui.frame(1.1);
    ui.until_shown("group", TITLE);
    assert_eq!(draft(&ui), mine);
    assert_eq!(vault.read(&page), "The plan is theirs.\n");
}

#[test]
fn what_is_typed_while_the_other_version_loads_can_be_brought_back() {
    covers!("editor-59");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let (mut ui, page) = asked(&home, &vault);
    ui.keys("escape");
    ui.frame(1.0);
    ui.rt.update(|s, tx| {
        s.doc_take_theirs(tx);
        s.doc_replace(0..0, "late ", tx);
    });
    let mine = draft(&ui);
    assert!(mine.starts_with("late ") && mine.contains("mine 137"));
    ui.until("theirs is loaded", |s| {
        s.doc().unwrap().text() == "The plan is theirs.\n"
    });
    settle(&mut ui);
    undo(&mut ui);
    assert_eq!((draft(&ui), vault.read(&page)), (mine.clone(), mine));
}

#[test]
fn escape_leaves_the_question_at_once() {
    covers!("editor-59");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Plans", "The plan.\n");
    let mut ui = writing(&home, &vault, &page);
    ui.type_text("write-field", "mine 137 ");
    let mine = draft(&ui);
    vault.write(&page, "The plan is theirs.\n");
    ui.until_shown("group", TITLE);
    ui.frame(0.0);
    ui.keys("escape");
    settle(&mut ui);
    assert!(!is_asked(&ui));
    assert_eq!(draft(&ui), mine);
    assert_eq!(vault.read(&page), "The plan is theirs.\n");
}

#[test]
fn a_loaded_version_can_be_undone() {
    covers!("editor-59");
    let home = TestHome::new();
    let vault = home.vault("notes");
    type Load = fn(&mut Ui);
    let ways: [Load; 3] = [
        |ui| ui.click("button", "Load changes"),
        |ui| {
            ui.keys("p");
            ui.until_said("theirs");
            ui.click("button", "Load changes");
        },
        |ui| {
            ui.keys("escape");
            ui.frame(1.0);
            ui.keys("alt+r");
            ui.frame(1.0);
            ui.click("button", "Load the other version");
            settle(ui);
            ui.keys("alt+w");
        },
    ];
    for load in ways {
        let (mut ui, page) = asked(&home, &vault);
        let mine = draft(&ui);
        load(&mut ui);
        ui.until("theirs is loaded", |s| {
            s.doc().unwrap().text() == "The plan is theirs.\n"
        });
        settle(&mut ui);
        undo(&mut ui);
        assert_eq!((draft(&ui), vault.read(&page)), (mine.clone(), mine));
        assert!(!is_asked(&ui));
    }
}

#[test]
fn the_notice_fits_a_narrow_page() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let (mut ui, page) = asked(&home, &vault);
    ui.keys("escape");
    ui.frame(1.0);
    ui.keys("alt+r");
    for width in [1100.0, 900.0, 700.0] {
        ui.resize(width, 760.0);
        ui.frame(1.0);
        let [left, _, wide, _] = ui.look(&format!("read-page-{page}")).rect;
        for key in ["read-load-theirs", "read-keep-mine"] {
            let [x, _, w, _] = ui.look(key).rect;
            assert!(x >= left && x + w <= left + wide, "{key} at {width}");
        }
    }
}

#[test]
fn escape_and_a_click_beside_change_nothing() {
    covers!("editor-59");
    let home = TestHome::new();
    let vault = home.vault("notes");
    for leave in [
        |ui: &mut Ui| ui.keys("escape"),
        |ui: &mut Ui| ui.click_at(20.0, 400.0),
    ] {
        let (mut ui, page) = asked(&home, &vault);
        let mine = draft(&ui);
        leave(&mut ui);
        settle(&mut ui);
        settle(&mut ui);
        assert!(!is_asked(&ui), "it does not come back");
        assert_eq!(vault.read(&page), "The plan is theirs.\n");
        assert_eq!(draft(&ui), mine);
    }
}

#[test]
fn the_notice_still_lets_choose() {
    covers!("editor-59");
    let home = TestHome::new();
    let vault = home.vault("notes");
    for (button, key) in [("Load the other version", false), ("Keep mine", true)] {
        let (mut ui, page) = asked(&home, &vault);
        let mine = draft(&ui);
        ui.keys("escape");
        ui.frame(1.0);
        ui.keys("alt+r");
        ui.frame(1.0);
        assert!(ui.says("This page changed elsewhere. Your text is not saved."));
        ui.click("button", button);
        settle(&mut ui);
        settle(&mut ui);
        let kept = if key {
            mine
        } else {
            "The plan is theirs.\n".to_owned()
        };
        assert_eq!((vault.read(&page), draft(&ui)), (kept.clone(), kept));
        assert!(!ui.says("This page changed elsewhere."));
    }
}

#[test]
fn p_shows_the_diff_in_a_larger_dialog() {
    covers!("editor-62");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let (mut ui, page) = asked(&home, &vault);
    let small = ui.look("read-changes-body").rect[2];
    ui.keys("p");
    ui.until_said("theirs");
    ui.frame(1.0);
    assert!(ui.says("mine 137"));
    assert!(ui.look("read-changes-body").rect[2] > small + 200.0);
    assert!(!ui.has("button", "Preview diff"));
    assert!(ui.has("button", "Load changes") && ui.has("button", "Overwrite"));
    // The draft is the old text in red, the disk the new one in green.
    let red = common::draws(&mut ui, "read-changes-diff", 0xdc_2626);
    let green = common::draws(&mut ui, "read-changes-diff", 0x16_a34a);
    assert!(red && green, "red {red}, green {green}");
    assert_eq!(vault.read(&page), "The plan is theirs.\n");
}

#[test]
fn both_answers_work_from_the_diff() {
    covers!("editor-63");
    let home = TestHome::new();
    let vault = home.vault("notes");
    type Press = fn(&mut Ui);
    let ways: [(Press, bool); 4] = [
        (|ui| ui.click("button", "Load changes"), false),
        (|ui| ui.click("button", "Overwrite"), true),
        (
            |ui| {
                ui.keys("right");
                ui.keys("enter");
            },
            false,
        ),
        (
            |ui| {
                ui.keys("left");
                ui.keys("enter");
            },
            true,
        ),
    ];
    for (press, keeps_mine) in ways {
        let (mut ui, page) = asked(&home, &vault);
        let mine = draft(&ui);
        ui.click("button", "Preview diff");
        ui.until_said("theirs");
        ui.frame(1.0);
        press(&mut ui);
        settle(&mut ui);
        settle(&mut ui);
        let kept = if keeps_mine {
            mine
        } else {
            "The plan is theirs.\n".to_owned()
        };
        assert_eq!((vault.read(&page), draft(&ui)), (kept.clone(), kept));
        assert!(!is_asked(&ui));
    }
}

#[test]
fn enter_in_the_diff_changes_nothing() {
    covers!("editor-63");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let (mut ui, page) = asked(&home, &vault);
    let mine = draft(&ui);
    // The first one shows the diff, the second is for its first button.
    ui.keys("enter");
    ui.until_said("theirs");
    assert!(ui.has("button", "Decide later"));
    ui.keys("enter");
    settle(&mut ui);
    settle(&mut ui);
    assert!(!is_asked(&ui));
    assert_eq!(draft(&ui), mine);
    assert_eq!(vault.read(&page), "The plan is theirs.\n");
}

#[test]
fn the_diff_is_of_what_is_on_disk_now() {
    covers!("editor-64");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let (mut ui, page) = asked(&home, &vault);
    // Nobody looked at the disk since the question came.
    vault.write(&page, "The plan is newer.\n");
    ui.keys("p");
    ui.until_said("newer");
    assert!(!ui.says("theirs"));
    // And while it is shown.
    vault.write(&page, "The plan is newest.\n");
    ui.until_said("newest");
    ui.click("button", "Load changes");
    ui.until("the newest is loaded", |s| {
        s.doc().unwrap().text() == "The plan is newest.\n"
    });
}

#[test]
fn without_a_draft_the_editor_takes_it_silently() {
    covers!("editor-57");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let long = "A line of words.\n\n".repeat(60);
    let page = vault.page("Long", &format!("{long}The end.\n"));
    let mut ui = writing(&home, &vault, &page);
    let key = format!("write-page-{page}");
    ui.rt.pointer_move(500.0, 400.0);
    for _ in 0..5 {
        ui.scroll("document", "Editor", -100.0);
        ui.frame(0.2);
    }
    let before = scroll_offset(&ui, &key);
    assert!(before[1] > 100.0);
    ui.click_at(500.0, 300.0);
    let caret = ui.shell().doc().unwrap().edit().focus;
    assert!(caret > 0);

    vault.write(&page, &format!("{long}The end of theirs.\n"));
    ui.until("it is there", |s| {
        s.doc().unwrap().text().contains("theirs")
    });
    settle(&mut ui);
    assert!(!is_asked(&ui) && !ui.shell().dialog_open());
    assert_eq!(ui.shell().doc().unwrap().edit().focus, caret);
    assert_eq!(scroll_offset(&ui, &key), before);
    // It is no step to undo.
    ui.keys("ctrl+z");
    settle(&mut ui);
    assert!(draft(&ui).contains("theirs"));
    assert!(vault.read(&page).contains("theirs"));
}
