//! The sockets, tried with a plugin of the test (design section 3).

use std::time::Duration;

use cerbruno_backend::Notice;
use cerbruno_shell::{
    Action, Chord, Confirm, DocState, Event, Flush, How, Lane, Part, Place, Plugin, QuitCheck,
    SaveHold, Shell, Tab, Target, ToolbarSpot, View, Viewer, icons,
};
use cerbruno_testkit::{TestHome, TestVault, Ui, covers};
use rune::{ChordKey, PhysicalKeyCode, QuitReason, TextStyle, el, text_input};

#[derive(Default)]
struct Probe {
    runs: usize,
    keys: usize,
    passes_keys_on: bool,
    answer: Option<usize>,
    flush: Option<Flush>,
    hold: Option<SaveHold>,
}

const ACTION: Action = Action {
    label: |_| "Count".to_owned(),
    run: |s, _| s.get_mut::<Probe>().runs += 1,
    ..Action::EMPTY
};

static PROBE: Plugin = Plugin {
    name: "probe",
    init: |s| {
        s.insert(Probe::default());
        s.services_mut().quit_checks.push(QuitCheck {
            applies: |s| s.get::<Probe>().runs == 137,
            view: |_, _| el().key("probe-quit"),
        });
    },
    actions: &[
        Action {
            id: "probe.count",
            keys: &[Chord::ctrl_shift('u')],
            place: Some(ToolbarSpot::Start(1)),
            ..ACTION
        },
        Action {
            id: "probe.over",
            keys: &[Chord::ctrl('u')],
            over_dialogs: true,
            ..ACTION
        },
        Action {
            id: "probe.never",
            keys: &[Chord::ctrl('l')],
            when: |_| false,
            ..ACTION
        },
        Action {
            id: "probe.ask",
            keys: &[Chord::ctrl('m')],
            run: |s, _| {
                let ask = Confirm {
                    title: "Sure?".into(),
                    yes: "Yes".into(),
                    ..Confirm::default()
                };
                s.confirm(ask, |s, _| s.get_mut::<Probe>().answer = Some(137));
            },
            ..ACTION
        },
        Action {
            id: "probe.open",
            keys: &[Chord::ctrl('i')],
            run: |s, tx| s.open(Target::Trash, How::Push, tx),
            ..ACTION
        },
        Action {
            id: "probe.back",
            keys: &[Chord::ctrl('b')],
            run: |s, tx| s.go_back(tx),
            ..ACTION
        },
        Action {
            id: "probe.job",
            keys: &[Chord::ctrl('j')],
            run: |s, _| {
                s.spawn_vault(
                    Lane::Index,
                    |_, vault| vault.objects().map_or(0, |o| o.vault.len()),
                    |s, count, _| s.get_mut::<Probe>().answer = Some(count),
                );
            },
            ..ACTION
        },
        Action {
            id: "probe.hold",
            keys: &[Chord::ctrl('h')],
            run: |s, _| {
                let hold = s.hold_saves("a test");
                s.get_mut::<Probe>().hold = Some(hold);
            },
            ..ACTION
        },
        Action {
            id: "probe.place",
            keys: &[Chord::ctrl_place(PhysicalKeyCode::Slash)],
            ..ACTION
        },
        Action {
            id: "probe.plain",
            keys: &[Chord::key(ChordKey::Delete)],
            outside_text: true,
            ..ACTION
        },
        Action {
            id: "probe.replace",
            keys: &[Chord::ctrl('r')],
            run: |s, tx| s.doc_replace(0..3, "137", tx),
            ..ACTION
        },
    ],
    parts: &[
        part(Place::ToolbarEnd, |_, _, _| el().key("at-toolbar")),
        part(Place::Sidebar, |_, _, _| el().key("at-sidebar")),
        part(Place::SidebarFoot, |_, _, _| el().key("at-foot")),
        part(Place::AboveMain, |_, _, _| el().key("at-above")),
        part(Place::OverMain, |_, _, _| el().key("at-over")),
        part(Place::RightPanelHead, |_, _, _| el().key("at-panel")),
        Part {
            when: |_| false,
            ..part(Place::Sidebar, |_, _, _| el().key("at-never"))
        },
    ],
    viewers: &[
        Viewer {
            id: "page",
            fits: |s, t| s.doc_for(t).map(|_| 2),
            view: |s, _, _| {
                let doc = s.doc().expect("it fits only a page");
                text_input(doc.edit(), TextStyle::new(15.0, 400.0))
                    .key("probe-field")
                    .w_full()
                    .on_edit_opt(Shell::doc_edit)
                    .on_input_change(Shell::doc_typed)
            },
            header: Some(|_, _, _| el().key("probe-header")),
            tabs: &["probe"],
        },
        Viewer {
            id: "worse",
            fits: |_, _| Some(1),
            view: |_, _, _| el().key("probe-worse"),
            header: None,
            tabs: &[],
        },
    ],
    tabs: &[Tab {
        id: "probe",
        title: "Probe",
        icon: &icons::NOTE,
        order: 1,
        badge: |_| None,
        view: |_, _, _| el().key("probe-tab"),
    }],
    overlay: Some(|_, _, layer| layer.push(el().key("probe-overlay"))),
    on_key: Some(|s, _, _| {
        let probe = s.get_mut::<Probe>();
        probe.keys += 1;
        !probe.passes_keys_on
    }),
    flush: Some(|s, _| s.get::<Probe>().flush.clone().unwrap_or(Flush::Clean)),
    ..Plugin::EMPTY
};

const fn part(place: Place, view: View) -> Part {
    Part {
        place,
        order: 0,
        when: |_| true,
        view,
    }
}

fn probe(ui: &Ui) -> &Probe {
    ui.shell().get()
}

fn start(home: &TestHome) -> (TestVault, String, Ui) {
    let vault = home.vault("notes");
    let id = vault.page("Page", "one two");
    let ui = Ui::open_page(home, &vault, &id, &[&PROBE]);
    (vault, id, ui)
}

#[test]
fn every_part_is_drawn_in_its_place() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    let shown = [
        "at-toolbar",
        "action-probe.count",
        "at-sidebar",
        "at-foot",
        "at-above",
        "at-over",
        "probe-overlay",
        "probe-header",
        "probe-field",
        "at-panel",
        "probe-tab",
    ];
    for key in shown {
        assert!(ui.shows(key), "{key}");
    }
    for key in ["at-never", "probe-worse"] {
        assert!(!ui.shows(key), "{key}");
    }
    ui.click_key("action-probe.count");
    assert_eq!(probe(&ui).runs, 1);
}

#[test]
fn keys_run_actions_but_not_below_a_dialog() {
    covers!("shell-02", "shell-03", "shell-113");
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    ui.keys("ctrl+shift+u");
    ui.keys("ctrl+l");
    assert_eq!(probe(&ui).runs, 1);
    ui.rt.state.modal(true);
    ui.keys("ctrl+shift+u");
    assert_eq!(probe(&ui).runs, 1, "the dialog keeps it");
    ui.keys("ctrl+u");
    assert_eq!(probe(&ui).runs, 2, "it works over dialogs");
    ui.rt.state.modal(false);
    ui.rt.state.blocking_modal(true);
    ui.keys("ctrl+u");
    ui.rt.state.blocking_modal(false);
    ui.keys("ctrl+m");
    assert!(ui.shows("confirm-yes"));
    ui.keys("ctrl+u");
    ui.keys("ctrl+t");
    assert_eq!(probe(&ui).runs, 2, "nothing runs behind a question");
    assert!(ui.shell().is_dark());
    ui.click_key("confirm-no");
    assert_eq!(probe(&ui).answer, None);
    ui.keys("ctrl+m");
    ui.click_key("confirm-yes");
    assert_eq!(probe(&ui).answer, Some(137));
    assert!(!ui.shell().dialog_open());
}

#[test]
fn other_keys_reach_plugins_only_outside_text() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    ui.keys("j");
    assert_eq!(probe(&ui).keys, 1);
    ui.click_key("probe-field");
    ui.keys("j");
    assert_eq!(probe(&ui).keys, 1);
}

#[test]
fn a_plain_key_is_for_an_action_only_when_nobody_else_wants_it() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    ui.keys("delete");
    assert_eq!(
        (probe(&ui).keys, probe(&ui).runs),
        (1, 0),
        "a plugin took it"
    );
    ui.rt.state.get_mut::<Probe>().passes_keys_on = true;
    ui.keys("delete");
    assert_eq!((probe(&ui).keys, probe(&ui).runs), (2, 1));
    ui.rt.state.blocking_modal(true);
    ui.keys("delete");
    ui.rt.state.blocking_modal(false);
    assert_eq!(probe(&ui).runs, 1, "a dialog that blocks keeps it");
}

#[test]
fn a_plain_key_is_for_an_action_only_where_nothing_has_the_focus() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    ui.rt.state.get_mut::<Probe>().passes_keys_on = true;
    ui.rt.update(|_, tx| tx.focus("quit-button", true));
    ui.frame(0.0);
    assert!(ui.look("quit-button").focused);
    ui.keys("delete");
    assert_eq!(probe(&ui).runs, 0, "on a button");
    ui.click("button", "More actions");
    ui.frame(1.0);
    ui.keys("delete");
    assert_eq!(probe(&ui).runs, 0, "in a menu");
    ui.keys("escape");
    ui.frame(1.0);
    ui.rt.update(|_, tx| tx.blur());
    ui.frame(0.0);
    ui.keys("delete");
    assert_eq!(probe(&ui).runs, 1);
}

#[test]
fn a_job_answers_on_the_window_thread() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    ui.keys("ctrl+j");
    ui.until_at_once("the answer comes", |s| {
        s.get::<Probe>().answer.is_some_and(|n| n > 0)
    });
}

#[test]
fn opening_something_saves_first_and_back_returns() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    ui.type_text("probe-field", "X");
    ui.keys("ctrl+i");
    assert!(ui.shell().is_saving(), "it waits for the save");
    ui.until_at_once("the trash opens", |s| *s.target() == Target::Trash);
    assert!(vault.read(&id).contains('X'));
    assert!(ui.shows("probe-worse"), "the only viewer left");
    ui.keys("ctrl+b");
    ui.until_at_once("the page is back", |s| s.doc().is_some());
    let saved = |e: &Event| matches!(e, Event::DocSaved(uuid) if *uuid == id);
    assert!(ui.heard().iter().any(saved));
    // The undo history of the page came back with it.
    ui.rt.state.doc_edit().unwrap().undo();
    assert_eq!(ui.shell().doc().unwrap().text(), "one two");
}

#[test]
fn a_feature_that_cannot_save_stops_leaving() {
    let home = TestHome::new();
    let (_, id, mut ui) = start(&home);
    ui.rt.state.get_mut::<Probe>().flush = Some(Flush::Failed("no space".into()));
    ui.keys("ctrl+i");
    assert_eq!(ui.shell().target().uuid(), Some(id.as_str()));
    assert!(ui.shows("toast-1"));
}

#[test]
fn held_saves_run_when_the_hold_ends() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    ui.keys("ctrl+h");
    ui.type_text("probe-field", "X");
    for _ in 0..20 {
        ui.rt.frame(0.1);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(vault.read(&id), "one two");
    ui.rt.state.get_mut::<Probe>().hold = None;
    ui.until("the page is saved", |s| !s.is_saving());
    assert!(vault.read(&id).contains('X'));
}

#[test]
fn a_change_without_the_keyboard_is_saved_too() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    ui.keys("ctrl+r");
    assert_eq!(ui.shell().doc().unwrap().revision(), 1);
    ui.until("the page is saved", |s| !s.is_saving());
    assert_eq!(vault.read(&id), "137 two");
}

#[test]
fn a_page_written_outside_is_read_again_unless_it_was_edited() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    let changed = || Notice::FilesChanged {
        vault: vault.entry().id.clone(),
        uuids: vec![id.clone()],
    };
    vault.write(&id, "theirs");
    ui.notify(changed());
    ui.until_at_once("the new text shows", |s| {
        s.doc().is_some_and(|d| d.text() == "theirs")
    });
    ui.type_text("probe-field", "X");
    vault.write(&id, "theirs again");
    ui.notify(changed());
    ui.until_at_once("the question shows", |s| {
        s.doc()
            .is_some_and(|d| *d.state() == DocState::ChangedOutside)
    });
    assert!(ui.shell().doc().unwrap().text().contains('X'));
    assert_eq!(vault.read(&id), "theirs again");
}

#[test]
fn an_unknown_object_is_looked_for_once_more() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let ui = Ui::open_page(&home, &vault, "137", &[&PROBE]);
    assert!(matches!(ui.shell().target(), Target::Failed(_)));
    let reloads = ui
        .heard()
        .iter()
        .filter(|e| matches!(e, Event::ObjectsChanged));
    assert_eq!(reloads.count(), 1);
}

#[test]
fn a_key_can_be_meant_by_its_place() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    // What this place types on a German keyboard.
    ui.key_at("ctrl", PhysicalKeyCode::Slash, '-');
    assert_eq!(probe(&ui).runs, 1);
    ui.key_at("ctrl+alt", PhysicalKeyCode::Slash, '-');
    ui.key_at("ctrl+shift", PhysicalKeyCode::Slash, '-');
    assert_eq!(probe(&ui).runs, 1, "other keys");
}

#[test]
fn closing_asks_when_a_feature_has_something_to_say() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    ui.rt.state.get_mut::<Probe>().runs = 137;
    assert!(!ui.close());
    assert!(ui.shows("probe-quit"));
    ui.click_key("quit-no");
    assert!(!ui.shows("probe-quit"));
    assert!(!ui.close(), "it asks again");
    ui.click_key("quit-yes");
    assert!(!ui.shell().dialog_open());
}

#[test]
fn the_arrows_choose_the_answer_when_a_feature_has_something_to_say() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    ui.rt.state.get_mut::<Probe>().runs = 137;
    ui.keys("ctrl+q");
    ui.frame(0.0);
    assert!(ui.shows("probe-quit"));
    assert!(ui.look("quit-no").focused, "one answer is marked");
    for (key, answer) in [
        ("right", "quit-yes"),
        ("left", "quit-no"),
        ("down", "quit-yes"),
    ] {
        ui.keys(key);
        assert!(ui.look(answer).focused, "{key}");
    }
    ui.keys("enter");
    assert!(!ui.shell().dialog_open());
    let mut closed = false;
    for _ in 0..1000 {
        closed = ui.rt.take_shell_request() == Some(rune::Shell::Close);
        if closed {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
        ui.frame(0.0);
    }
    assert!(closed, "that was the way out");
}

#[test]
fn everybody_hears_of_a_vocabulary_that_comes_or_changes() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    let told = |ui: &Ui| {
        let heard = ui.heard().iter();
        heard
            .filter(|e| matches!(e, Event::PrefixesChanged))
            .count()
    };
    assert_eq!(told(&ui), 0);
    let made = vault.ontologies();
    ui.until("the vocabulary is known", |s| {
        s.objects().entry(made.kitchen).is_some()
    });
    let before = told(&ui);
    assert!(before > 0, "it came");
    let changed = |uuid: &str| Notice::FilesChanged {
        vault: vault.entry().id.clone(),
        uuids: vec![uuid.to_owned()],
    };
    ui.notify(changed(made.kitchen));
    ui.frame(0.0);
    assert!(told(&ui) > before, "its file changed");
    let before = told(&ui);
    ui.notify(changed(&id));
    ui.frame(0.0);
    assert_eq!(told(&ui), before, "a page is no vocabulary");
}

#[test]
fn what_cannot_be_edited_is_forgotten_with_the_next_object() {
    let home = TestHome::new();
    let (vault, _, mut ui) = start(&home);
    let next = vault.page("Next", "137");
    ui.until("the new page is known", |s| {
        s.objects().entry(&next).is_some()
    });
    assert!(ui.shell().can_edit());
    ui.rt.state.set_uneditable(true);
    assert!(!ui.shell().can_edit());
    let target = Target::object(&next);
    ui.rt.update(move |s, tx| s.open(target, How::Push, tx));
    ui.until_at_once("the next page opens", |s| {
        s.doc().is_some_and(|d| d.uuid() == next)
    });
    assert!(ui.shell().can_edit());
}

#[test]
fn a_session_that_ends_without_asking_still_saves() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    ui.type_text("probe-field", "X");
    ui.rt.request_quit(QuitReason::SessionEnd);
    assert!(vault.read(&id).contains('X'));
}

#[test]
fn another_vault_opens_after_the_page_is_saved() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    let other = home.vault("other");
    let there = other.page("There", "137");
    ui.type_text("probe-field", "X");
    ui.rt.update(move |s, tx| {
        s.open_vault(other.entry().id.clone(), Some(Target::object(there)), tx);
    });
    ui.until_at_once("the other page opens", |s| {
        s.doc().is_some_and(|d| d.text() == "137")
    });
    assert!(vault.read(&id).contains('X'));
    assert_eq!(ui.shell().vault().unwrap().name, "other");
}
