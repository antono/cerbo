//! The driver of the window, tried on a plugin with one of everything.

use cerbruno_shell::{Part, Place, Plugin, Shell};
use cerbruno_testkit::{Outside, TestHome, Ui};
use rune::{El, FileDialogKind, FileDialogOptions, ScrollSpec, Tx, col, el, text};

#[derive(Default)]
struct Probe {
    log: Vec<String>,
    twice: bool,
    dragged: (f32, f32),
}

fn log(s: &mut Shell, what: impl Into<String>) {
    s.get_mut::<Probe>().log.push(what.into());
}

fn button(name: &'static str) -> El {
    el().key(name).role("button").label(name).size(120.0, 24.0)
}

static PROBE: Plugin = Plugin {
    name: "probe",
    init: |s| s.insert(Probe::default()),
    parts: &[Part {
        place: Place::Sidebar,
        order: 0,
        when: |_| true,
        view: |s, _, _| {
            let twice = s.get::<Probe>().twice;
            col().key("probe").children([
                button("Press")
                    .on_press(|s: &mut Shell| log(s, "press"))
                    .on_secondary_press(|s: &mut Shell, _, _| log(s, "menu")),
                text("137 words").key("words").selectable(true),
                button("Site").on_press(|_: &mut Shell, tx: &mut Tx| {
                    tx.open_url("https://example.com/137")
                        .expect("a good address");
                }),
                button("Files").on_press(|_: &mut Shell, tx: &mut Tx| {
                    tx.open_path("/tmp/137.pdf").expect("a path");
                    tx.reveal_path("/tmp/138.pdf").expect("a path");
                }),
                button("Copy").on_press(|_: &mut Shell, tx: &mut Tx| tx.copy("137 apples")),
                button("Choose").on_press(|_: &mut Shell, tx: &mut Tx| {
                    tx.open_folder(FileDialogOptions::default(), |s: &mut Shell, path, _| {
                        log(s, format!("{path:?}"));
                    });
                }),
                button("Card")
                    .on_hover(|s: &mut Shell| log(s, "hover"))
                    .on_drag(|s: &mut Shell, drag, _| {
                        s.get_mut::<Probe>().dragged = (drag.dx, drag.dy);
                    })
                    .on_drop_files(|s: &mut Shell, files, _| log(s, format!("{files:?}"))),
                col()
                    .key("list")
                    .role("list")
                    .label("Long")
                    .size(120.0, 50.0)
                    .scroll(ScrollSpec::default())
                    .children(["One", "Two", "Three", "Four"].map(button)),
                button("Twice").on_press(|s: &mut Shell| s.get_mut::<Probe>().twice = true),
                el().key("a").children(twice.then(|| button("probe-same"))),
                el().key("b").children(twice.then(|| button("probe-same"))),
            ])
        },
    }],
    ..Plugin::EMPTY
};

fn open(home: &TestHome) -> Ui {
    let vault = home.vault("notes");
    let mut ui = Ui::open(home, &vault, &[&PROBE]);
    ui.until("the vault is open", |s| s.vault().is_some());
    ui
}

fn logged(ui: &Ui) -> &[String] {
    &ui.shell().get::<Probe>().log
}

#[test]
fn both_buttons_of_the_mouse() {
    let home = TestHome::new();
    let mut ui = open(&home);
    ui.click("button", "Press");
    ui.right_click("button", "Press");
    ui.double_click("button", "Press");
    assert_eq!(logged(&ui), ["press", "menu", "press", "press"]);
}

/// Rune opens a menu of the system over a text and waits for its end.
#[test]
fn the_pointer_works_on_after_a_right_click_on_a_text() {
    let home = TestHome::new();
    let mut ui = open(&home);
    let [x, y, w, h] = ui.look("words").visible;
    ui.right_click_at(x + w / 2.0, y + h / 2.0);
    assert!(ui.rt.popup_menu().is_none());
    ui.click("button", "Press");
    assert_eq!(logged(&ui), ["press"]);
}

#[test]
fn moving_dragging_dropping_and_scrolling() {
    let home = TestHome::new();
    let mut ui = open(&home);
    ui.hover("button", "Card");
    let file = home.path().join("137.pdf");
    ui.drop_files(std::slice::from_ref(&file), "button", "Card");
    assert_eq!(logged(&ui), ["hover".to_owned(), format!("{:?}", [file])]);

    let top = |ui: &Ui, name: &str| ui.rt.find_all_by_role("button", name)[0].rect[1];
    let way = top(&ui, "Press") - top(&ui, "Card");
    ui.drag(("button", "Card"), ("button", "Press"));
    assert_eq!(ui.shell().get::<Probe>().dragged, (0.0, way));

    let before = top(&ui, "One");
    ui.scroll("list", "Long", -30.0);
    for _ in 0..60 {
        ui.frame(0.05);
    }
    assert!(top(&ui, "One") < before);
}

#[test]
fn the_window_can_be_resized() {
    let home = TestHome::new();
    let mut ui = open(&home);
    ui.resize(600.0, 500.0);
    let root = ui
        .rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("kit-root"));
    assert_eq!(root.expect("a root").rect, [0.0, 0.0, 600.0, 500.0]);
}

#[test]
fn what_is_opened_outside_is_only_noted() {
    let home = TestHome::new();
    let mut ui = open(&home);
    assert_eq!(*ui.outside(), Outside::default());
    ui.click("button", "Site");
    ui.click("button", "Files");
    let expected = Outside {
        addresses: vec!["https://example.com/137".into()],
        opened: vec!["/tmp/137.pdf".into()],
        revealed: vec!["/tmp/138.pdf".into()],
    };
    assert_eq!(*ui.outside(), expected);
    assert_eq!(*ui.outside(), expected, "asking does not forget");
}

#[test]
fn the_clipboard_is_the_tests_own() {
    let home = TestHome::new();
    let mut ui = open(&home);
    assert_eq!(ui.copied(), "");
    ui.click("button", "Copy");
    assert_eq!(ui.copied(), "137 apples");
}

#[test]
fn a_file_dialog_is_answered() {
    let home = TestHome::new();
    let mut ui = open(&home);
    ui.click("button", "Choose");
    ui.answer_file_dialog(FileDialogKind::Folder, &[home.path().into()]);
    ui.click("button", "Choose");
    ui.answer_file_dialog(FileDialogKind::Folder, &[]);
    let chosen = format!("Ok({:?})", Some(home.path()));
    assert_eq!(logged(&ui), [chosen, "Ok(None)".to_owned()]);
}

#[test]
#[should_panic(expected = "two elements have the key probe-same")]
fn a_key_used_twice_stops_the_test() {
    let home = TestHome::new();
    open(&home).click("button", "Twice");
}

#[test]
fn a_notification_is_shown_and_clicked() {
    let home = TestHome::new();
    let desktop = home.desktop();
    let shown = notify_rust::Notification::new()
        .summary("Agent")
        .body("137 done")
        .action("default", "Show")
        .show()
        .expect("a shown notification");
    let [one] = &desktop.notifications()[..] else {
        panic!("{:?}", desktop.notifications());
    };
    assert_eq!((&*one.title, &*one.text), ("Agent", "137 done"));
    assert_eq!(one.actions, ["default"]);

    let waiting = std::thread::spawn(move || {
        let mut clicked = String::new();
        shown.wait_for_action(|action| clicked = action.to_owned());
        clicked
    });
    // It listens some time after the thread has started.
    while !waiting.is_finished() {
        desktop.click(one.id, "default");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(waiting.join().expect("no panic"), "default");
}

#[test]
fn without_a_desktop_nothing_reaches_the_person() {
    let _home = TestHome::new();
    let result = notify_rust::Notification::new().summary("137").show();
    assert!(result.is_err());
}
