//! Messages lie over the page and over dialogs, so they take what is pressed on
//! them and leave the buttons of a dialog free.

use cerbruno_shell::{Confirm, Plugin, Shell, Viewer};
use cerbruno_testkit::{TestHome, Ui};
use rune::el;

/// How often the page was pressed.
struct Pressed(usize);

static UNDER: Plugin = Plugin {
    name: "under",
    init: |s| s.insert(Pressed(0)),
    viewers: &[Viewer {
        id: "page",
        fits: |s, t| s.doc_for(t).map(|_| 1),
        view: |_, _, _| {
            el().key("under-page")
                .w_full()
                .h_full()
                .on_press(|s: &mut Shell| s.get_mut::<Pressed>().0 += 1)
        },
        header: None,
        tabs: &[],
    }],
    ..Plugin::EMPTY
};

fn start(home: &TestHome) -> Ui {
    let vault = home.vault("notes");
    let page = vault.page("Page", "137");
    Ui::open_page(home, &vault, &page, &[&UNDER])
}

/// A message that is there to stay, and all of it on screen.
fn fail(ui: &mut Ui, why: &str) {
    let why = why.to_owned();
    ui.rt.update(move |s, _| s.fail("Could not sync", why));
    ui.frame(1.0);
    ui.frame(1.0);
}

fn ask(ui: &mut Ui, text: &str) {
    let ask = Confirm {
        title: "Go on?".into(),
        text: text.into(),
        yes: "Go on".into(),
        danger: false,
    };
    ui.rt.update(move |s, _| s.confirm(ask, |_, _| {}));
    ui.frame(1.0);
    ui.frame(1.0);
}

fn click_middle(ui: &mut Ui, key: &str) {
    let [x, y, w, h] = ui.look(key).rect;
    ui.click_at(x + w / 2.0, y + h / 2.0);
    ui.frame(1.0);
}

fn overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// The height of the text that has these words in it.
fn height_of(ui: &Ui, words: &str) -> f32 {
    let mut all = ui.rt.elements().into_iter().filter(|e| !e.exiting);
    let text = all.find(|e| e.text.as_ref().is_some_and(|t| t.contains(words)));
    text.expect("the words are there").rect[3]
}

#[test]
fn a_press_on_a_message_does_not_reach_the_page() {
    let home = TestHome::new();
    let mut ui = start(&home);
    fail(&mut ui, "137 times");
    assert!(overlap(ui.look("toast-1").rect, ui.look("under-page").rect));
    click_middle(&mut ui, "toast-1");
    assert_eq!(ui.shell().get::<Pressed>().0, 0);
    assert!(ui.shows("toast-1"));
    let [x, y, ..] = ui.look("under-page").rect;
    ui.click_at(x + 5.0, y + 5.0);
    assert_eq!(ui.shell().get::<Pressed>().0, 1);
}

#[test]
fn a_press_on_a_message_is_not_one_beside_the_dialog() {
    let home = TestHome::new();
    let mut ui = start(&home);
    fail(&mut ui, "137 times");
    ask(&mut ui, "");
    click_middle(&mut ui, "toast-1");
    assert!(ui.shell().dialog_open() && ui.shows("toast-1"));
    ui.click("button", "Close");
    ui.frame(1.0);
    assert!(!ui.shows("toast-1"));
    assert!(ui.shell().dialog_open(), "only the message closes");
    ui.keys("escape");
    assert!(!ui.shell().dialog_open());
}

#[test]
fn messages_leave_the_buttons_of_a_question_free() {
    let home = TestHome::new();
    let mut ui = start(&home);
    fail(&mut ui, "137 times");
    ask(&mut ui, "There are changes.");
    for (width, height) in [(1100.0, 760.0), (700.0, 600.0), (360.0, 700.0)] {
        ui.resize(width, height);
        ui.frame(1.0);
        ui.frame(1.0);
        let toast = ui.look("toast-1").rect;
        assert!(toast[0] >= 0.0 && toast[0] + toast[2] <= width, "{toast:?}");
        for button in ["confirm-no", "confirm-yes"] {
            let button = ui.look(button).rect;
            assert!(!overlap(toast, button), "{width}: {toast:?} {button:?}");
        }
    }
}

#[test]
fn a_long_name_is_broken_into_lines() {
    let home = TestHome::new();
    let mut ui = start(&home);
    let path = format!("/{}", "n".repeat(137));
    fail(&mut ui, &format!("Failed to write {path}"));
    assert!(height_of(&ui, &path) > 50.0, "in the message");
    ui.click("button", "Close");
    ui.frame(1.0);
    ask(&mut ui, &format!("Failed to write {path}"));
    assert!(height_of(&ui, &path) > 50.0, "in the question");
}

#[test]
fn the_same_message_stands_there_once() {
    let home = TestHome::new();
    let mut ui = start(&home);
    fail(&mut ui, "137 times");
    fail(&mut ui, "137 times");
    fail(&mut ui, "138 times");
    assert!(!ui.shows("toast-1"));
    assert!(ui.shows("toast-2") && ui.shows("toast-3"));
}
