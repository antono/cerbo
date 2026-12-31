//! What the person typed survives leaving: another page, another vault, the end
//! of the window, and changes of other programs meanwhile.

use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use cerbo_core::object::ObjectType;
use cerbo_core::vault_move;
use cerbruno_shell::{
    DocState, Event, Flush, How, Lane, Plugin, SaveHold, Shell, Target, Viewer, object_header,
};
use cerbruno_testkit::{TestHome, TestVault, Ui};
use rune::{QuitReason, TextStyle, Tx, el, text_input};

#[derive(Default)]
struct Probe {
    flush: Option<Flush>,
    hold: Option<SaveHold>,
    quits: usize,
}

const FIELD: &str = "probe-field";

static PROBE: Plugin = Plugin {
    name: "probe",
    init: |s| s.insert(Probe::default()),
    viewers: &[
        Viewer {
            id: "page",
            fits: |s, t| s.doc_for(t).map(|_| 1),
            view: |s, _, _| {
                let doc = s.doc().expect("it fits only a page");
                text_input(doc.edit(), TextStyle::new(15.0, 400.0))
                    .key(FIELD)
                    .w_full()
                    .on_edit_opt(Shell::doc_edit)
                    .on_input_change(Shell::doc_typed)
            },
            header: None,
            tabs: &[],
        },
        Viewer {
            id: "database",
            fits: |s, t| {
                let entry = s.objects().entry(t.uuid()?)?;
                (entry.object_type == ObjectType::Database).then_some(1)
            },
            view: |_, _, _| el().key("probe-database"),
            header: Some(|s, cx, _| object_header(s, cx, Vec::new())),
            tabs: &[],
        },
    ],
    flush: Some(|s, _| s.get::<Probe>().flush.clone().unwrap_or(Flush::Clean)),
    ..Plugin::EMPTY
};

/// A feature with changes left, which it saves one after the other.
#[derive(Default)]
struct Slow {
    left: usize,
    running: bool,
}

static SLOW: Plugin = Plugin {
    name: "slow",
    init: |s| s.insert(Slow::default()),
    flush: Some(|s, _| {
        let slow = s.get_mut::<Slow>();
        if slow.left == 0 {
            return Flush::Clean;
        }
        if !std::mem::replace(&mut slow.running, true) {
            let save = |_: &_| std::thread::sleep(Duration::from_millis(50));
            s.spawn(Lane::Files, save, |s, (), _| {
                let slow = s.get_mut::<Slow>();
                slow.left -= 1;
                slow.running = false;
            });
        }
        Flush::Saving
    }),
    ..Plugin::EMPTY
};

fn start(home: &TestHome) -> (TestVault, String, Ui) {
    let vault = home.vault("notes");
    let id = vault.page("Page", "one two");
    let ui = Ui::open_page(home, &vault, &id, &[&PROBE]);
    (vault, id, ui)
}

fn open(ui: &mut Ui, uuid: &str) {
    let target = Target::object(uuid);
    ui.rt.update(move |s, tx| s.open(target, How::Push, tx));
    ui.frame(0.0);
}

/// Keep the `Files` lane busy until the sender is dropped, as an import does.
fn busy(ui: &mut Ui) -> Sender<()> {
    let (release, wait) = channel();
    let job = move |_: &_| {
        wait.recv().ok();
    };
    ui.rt.state.spawn(Lane::Files, job, |_, (), _| {});
    release
}

/// Wait until the `Files` lane did everything it was given before.
fn until_files_are_done(ui: &mut Ui) {
    struct Done(bool);
    ui.rt.state.insert(Done(false));
    let done = |s: &mut Shell, (), _: &mut Tx| s.insert(Done(true));
    ui.rt.state.spawn(Lane::Files, |_| (), done);
    ui.until_at_once("the lane is empty", |s| s.get::<Done>().0);
}

fn state(s: &Shell) -> Option<&DocState> {
    s.doc().map(|d| d.state())
}

#[test]
fn what_is_typed_while_another_page_loads_is_saved() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    let next = vault.page("Next", "137");
    ui.until("the new page is known", |s| {
        s.objects().entry(&next).is_some()
    });
    let release = busy(&mut ui);
    open(&mut ui, &next);
    ui.type_text(FIELD, "X");
    drop(release);
    ui.until_at_once("the next page opens", |s| {
        s.doc().is_some_and(|d| d.text() == "137")
    });
    assert!(vault.read(&id).contains('X'), "{}", vault.read(&id));
}

#[test]
fn what_is_typed_while_another_vault_loads_is_saved() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    let other = home.vault("other");
    other.page("There", "137");
    let release = busy(&mut ui);
    let there = other.entry().id.clone();
    ui.rt.update(move |s, tx| s.open_vault(there, None, tx));
    ui.type_text(FIELD, "X");
    drop(release);
    ui.until_at_once("the other vault opens", |s| {
        s.vault().is_some_and(|v| v.name == "other")
    });
    assert!(vault.read(&id).contains('X'), "{}", vault.read(&id));
}

#[test]
fn what_changes_in_a_vault_before_it_shows_is_seen() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    let other = home.vault("other");
    other.page("There", "137");
    let there = other.entry().id.clone();
    ui.rt.update(move |s, tx| s.open_vault(there, None, tx));
    // It is read already, but the old vault still saves.
    ui.rt.state.get_mut::<Probe>().flush = Some(Flush::Saving);
    let pass = |ui: &mut Ui| {
        for _ in 0..50 {
            ui.rt.frame(0.02);
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    pass(&mut ui);
    assert_eq!(ui.shell().vault().unwrap().name, "notes");
    let late = other.page("Late", "late");
    pass(&mut ui);
    ui.rt.state.get_mut::<Probe>().flush = None;
    ui.until("the late page is known", |s| {
        s.objects().entry(&late).is_some()
    });
}

#[test]
fn an_answer_about_the_old_vault_is_dropped() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    let other = home.vault("other");
    let (release, wait) = channel::<()>();
    let slow = move |_: &_, _: &_| {
        wait.recv().ok();
    };
    let shell = &mut ui.rt.state;
    shell.spawn_vault(Lane::Index, slow, |s, (), _| {
        s.get_mut::<Probe>().quits = 137;
    });
    let there = other.entry().id.clone();
    ui.rt.update(move |s, tx| s.open_vault(there, None, tx));
    ui.until_at_once("the other vault opens", |s| {
        s.vault().is_some_and(|v| v.name == "other")
    });
    drop(release);
    let shell = &mut ui.rt.state;
    shell.spawn_vault(
        Lane::Index,
        |_, _| (),
        |s, (), _| {
            s.get_mut::<Probe>().quits += 1;
        },
    );
    ui.until_at_once("the next answer is there", |s| s.get::<Probe>().quits > 0);
    assert_eq!(ui.shell().get::<Probe>().quits, 1);
}

#[test]
fn leaving_waits_for_a_short_git_operation() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    let next = vault.page("Next", "137");
    ui.until("the new page is known", |s| {
        s.objects().entry(&next).is_some()
    });
    let hold = ui.rt.state.hold_saves("a test");
    ui.type_text(FIELD, "X");
    open(&mut ui, &next);
    for _ in 0..20 {
        ui.rt.frame(0.1);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(vault.read(&id), "one two", "git is still at work");
    drop(hold);
    ui.until_at_once("the next page opens", |s| {
        s.doc().is_some_and(|d| d.uuid() == next)
    });
    assert!(vault.read(&id).contains('X'));
}

#[test]
fn a_session_that_ends_during_a_git_operation_still_saves() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    let hold = ui.rt.state.hold_saves("a test");
    ui.rt.state.get_mut::<Probe>().hold = Some(hold);
    ui.type_text(FIELD, "X");
    ui.rt.request_quit(QuitReason::SessionEnd);
    assert!(vault.read(&id).contains('X'));
}

#[test]
fn a_long_git_operation_does_not_keep_the_person_on_the_page() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    let next = vault.page("Next", "137");
    let hold = ui.rt.state.hold_saves("a test");
    ui.rt.state.get_mut::<Probe>().hold = Some(hold);
    ui.type_text(FIELD, "X");
    open(&mut ui, &next);
    ui.until_at_once("the next page opens", |s| {
        s.doc().is_some_and(|d| d.text() == "137")
    });
    assert!(vault.read(&id).contains('X'));
}

#[test]
fn a_save_that_failed_is_tried_again_at_the_end() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    let folder = vault.path().join("vault").join(&id);
    let away = vault.path().join("away");
    std::fs::rename(&folder, &away).unwrap();
    ui.type_text(FIELD, "X");
    ui.until("the save fails", |s| {
        matches!(state(s), Some(DocState::Failed(_)))
    });
    std::fs::rename(&away, &folder).unwrap();
    ui.rt.request_quit(QuitReason::SessionEnd);
    assert!(vault.read(&id).contains('X'));
}

#[test]
fn closing_with_a_text_that_cannot_be_saved_asks() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    ui.type_text(FIELD, "X");
    vault.write(&id, "theirs");
    ui.until("the page changed elsewhere", |s| {
        state(s) == Some(&DocState::ChangedOutside)
    });
    assert!(!ui.close(), "the text would be lost without a word");
    ui.until_shown("button", "Quit anyway");
    assert!(ui.says("Quit without saving?"));
    ui.click_key("confirm-no");
    assert!(ui.shell().doc().unwrap().text().contains('X'));
    assert_eq!(vault.read(&id), "theirs");
}

#[test]
fn a_page_that_is_gone_can_be_left() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    let next = vault.page("Next", "137");
    std::fs::remove_dir_all(vault.path().join("vault").join(&id)).unwrap();
    ui.type_text(FIELD, "X");
    ui.until("the save fails", |s| {
        matches!(state(s), Some(DocState::Failed(_)))
    });
    ui.rt.update(|s, tx| s.doc_discard(tx));
    assert_eq!(state(ui.shell()), Some(&DocState::Clean));
    ui.rt.state.doc_edit().unwrap().undo();
    assert!(ui.shell().doc().unwrap().text().contains('X'), "undo works");
    ui.rt.state.doc_edit().unwrap().redo();
    open(&mut ui, &next);
    ui.until_at_once("the next page opens", |s| {
        s.doc().is_some_and(|d| d.text() == "137")
    });
}

#[test]
fn what_is_typed_while_a_new_object_is_looked_for_is_saved() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    let release = busy(&mut ui);
    // So new that the window does not know it.
    let books = vault.library().database;
    open(&mut ui, books);
    ui.type_text(FIELD, "X");
    drop(release);
    ui.until_at_once("it opens", |s| s.target().uuid() == Some(books));
    assert!(vault.read(&id).contains('X'), "{}", vault.read(&id));
}

#[test]
fn quitting_goes_through_the_step_of_git() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    ui.rt.state.services_mut().quit = |s, _| s.get_mut::<Probe>().quits += 1;
    ui.type_text(FIELD, "X");
    ui.keys("ctrl+q");
    ui.click_key("quit-yes");
    ui.until_at_once("it is asked", |s| s.get::<Probe>().quits > 0);
    assert!(vault.read(&id).contains('X'), "after the last save");
    assert_eq!(ui.shell().get::<Probe>().quits, 1);
}

#[test]
fn closing_the_window_goes_through_the_step_of_git_too() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    ui.rt.state.services_mut().quit = |s, _| s.get_mut::<Probe>().quits += 1;
    ui.type_text(FIELD, "X");
    assert!(!ui.close(), "it is saved first");
    ui.until_at_once("git has its turn", |s| s.get::<Probe>().quits > 0);
    assert!(vault.read(&id).contains('X'), "after the last save");
}

#[test]
fn closing_the_window_while_it_asks_means_quit() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    ui.rt.state.services_mut().quit = |s, _| s.get_mut::<Probe>().quits += 1;
    ui.keys("ctrl+q");
    assert!(ui.shows("quit-yes"));
    assert!(!ui.close());
    ui.until_at_once("git has its turn", |s| s.get::<Probe>().quits > 0);
    assert!(!ui.shell().dialog_open());
}

#[test]
fn the_window_can_be_without_a_vault() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    ui.type_text(FIELD, "X");
    ui.rt.update(|s, tx| s.close_vault(tx));
    ui.until_at_once("the vault is closed", |s| s.vault().is_none());
    assert!(vault.read(&id).contains('X'));
    assert!(ui.says("No vault is open"));
    assert!(ui.shell().doc().is_none() && ui.shell().objects().iter().next().is_none());
    let last = |e: &Event| matches!(e, Event::Opened(Target::Nothing));
    assert!(ui.heard().iter().any(|e| matches!(e, Event::VaultClosing)));
    assert!(ui.heard().last().is_some_and(last));

    let (vault, page) = (vault.entry().id.clone(), Target::object(&id));
    ui.rt
        .update(move |s, tx| s.open_vault(vault, Some(page), tx));
    ui.until_at_once("it opens again", |s| {
        s.doc().is_some_and(|d| d.uuid() == id)
    });
}

#[test]
fn a_link_into_a_vault_that_must_be_asked_about_is_not_forgotten() {
    let home = TestHome::new();
    let (_, id, mut ui) = start(&home);
    let other = home.unsuffixed_vault("other");
    let there = other.page("There", "137");
    let name = other.entry().id.clone();
    // Where it opens without a link.
    let last = other.page("Last", "last");
    let backend = home.backend();
    backend.remember_page(&name, Some(&last)).unwrap();
    let (vault, page) = (name.clone(), Target::object(&there));
    ui.rt
        .update(move |s, tx| s.open_vault(vault, Some(page), tx));
    ui.until_at_once("the question is there", |s| s.gate().is_some());
    assert!(ui.shell().doc().is_some_and(|d| d.uuid() == id));
    assert!(!ui.shows("toast-1"), "the question of `vaults` says it all");

    vault_move::move_vault(home.dirs(), &name, None, |_, _| Ok(())).unwrap();
    ui.rt.update(move |s, tx| s.open_vault(name, None, tx));
    ui.until_at_once("the page of the link opens", |s| {
        s.doc().is_some_and(|d| d.uuid() == there)
    });
    assert!(ui.shell().gate().is_none());
}

#[test]
fn a_feature_that_never_saves_does_not_keep_the_window_open_for_ever() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    ui.rt.state.get_mut::<Probe>().flush = Some(Flush::Failed("no space".into()));
    assert!(!ui.close());
    assert!(ui.says("Not everything is saved: no space"));
    ui.click_key("confirm-yes");
    assert_eq!(ui.rt.take_shell_request(), Some(rune::Shell::Close));
}

#[test]
fn a_vault_that_still_loads_does_not_open_while_the_app_quits() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    let other = home.vault("other");
    other.page("There", "137");
    // The commit before the end takes a while.
    ui.rt.state.services_mut().quit = |s, _| s.get_mut::<Probe>().quits += 1;
    let release = busy(&mut ui);
    let there = other.entry().id.clone();
    ui.rt.update(move |s, tx| s.open_vault(there, None, tx));
    ui.keys("ctrl+q");
    ui.click_key("quit-yes");
    ui.until_at_once("git has its turn", |s| s.get::<Probe>().quits > 0);
    drop(release);
    until_files_are_done(&mut ui);
    ui.frame(0.0);
    assert_eq!(ui.shell().vault().unwrap().name, "notes");
}

#[test]
fn a_vault_that_waits_for_the_last_save_does_not_open_before_the_end() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    let other = home.vault("other");
    other.page("There", "137");
    ui.rt.state.services_mut().quit = |s, _| s.get_mut::<Probe>().quits += 1;
    let there = other.entry().id.clone();
    ui.rt.update(move |s, tx| s.open_vault(there, None, tx));
    // It is read already, but the old vault still saves.
    ui.rt.state.get_mut::<Probe>().flush = Some(Flush::Saving);
    until_files_are_done(&mut ui);
    assert!(!ui.close());
    ui.rt.state.get_mut::<Probe>().flush = None;
    ui.until("git has its turn", |s| s.get::<Probe>().quits > 0);
    assert_eq!(ui.shell().vault().unwrap().name, "notes");
}

#[test]
fn a_page_that_cannot_be_left_says_so_once() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    let next = vault.page("Next", "137");
    ui.until("the new page is known", |s| {
        s.objects().entry(&next).is_some()
    });
    ui.type_text(FIELD, "X");
    vault.write(&id, "theirs");
    ui.until("the page changed elsewhere", |s| {
        state(s) == Some(&DocState::ChangedOutside)
    });
    for _ in 0..2 {
        open(&mut ui, &next);
        ui.until_said("This page is not saved");
        ui.frame(1.0);
        ui.frame(0.0);
    }
    let all = ui.rt.elements().into_iter().filter(|e| !e.exiting);
    let told = all.filter(|e| e.text.as_deref() == Some("This page is not saved"));
    assert_eq!(told.count(), 1);
    assert!(ui.shell().doc().is_some_and(|d| d.uuid() == id));
}

#[test]
fn a_page_can_be_read_from_disk_at_once() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    vault.write(&id, "# Renamed\n137");
    ui.rt.update(|s, tx| s.doc_look_at_disk(tx));
    until_files_are_done(&mut ui);
    // The watcher waits for a pause first.
    assert_eq!(ui.shell().doc().unwrap().text(), "# Renamed\n137");
}

#[test]
fn going_back_twice_at_once_leaves_no_step_out() {
    let home = TestHome::new();
    let (vault, a, mut ui) = start(&home);
    let b = vault.page("B", "b");
    let c = vault.page("C", "c");
    ui.until("the pages are known", |s| s.objects().entry(&c).is_some());
    for page in [&b, &c] {
        open(&mut ui, page);
        ui.until_at_once("it opens", |s| s.doc().is_some_and(|d| d.uuid() == page));
    }
    let release = busy(&mut ui);
    ui.rt.update(|s, tx| s.go_back(tx));
    ui.rt.update(|s, tx| s.go_back(tx));
    drop(release);
    ui.until_at_once("the first page is back", |s| {
        s.doc().is_some_and(|d| d.uuid() == a)
    });
    ui.rt.update(|s, tx| s.go_forward(tx));
    ui.until_at_once("the second page is next", |s| {
        s.doc().is_some_and(|d| d.uuid() == b)
    });
}

#[test]
fn one_of_two_steps_follows_a_save() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    let ask = |ui: &mut Ui| {
        ui.rt.update(|s, tx| {
            let saved = |s: &mut Shell, _: &mut Tx| s.get_mut::<Probe>().quits += 1;
            let failed = |s: &mut Shell, _: &mut Tx| s.get_mut::<Probe>().quits += 100;
            s.after_flush_or(saved, failed, tx);
        });
        ui.shell().get::<Probe>().quits
    };
    assert_eq!(ask(&mut ui), 1);
    ui.rt.state.get_mut::<Probe>().flush = Some(Flush::Failed("no space".into()));
    assert_eq!(ask(&mut ui), 101);
    // The app closes meanwhile, so the person is asked. They stay.
    ui.rt.state.get_mut::<Probe>().flush = Some(Flush::Saving);
    assert_eq!(ask(&mut ui), 101, "not yet");
    assert!(!ui.close());
    ui.rt.state.get_mut::<Probe>().flush = Some(Flush::Failed("no space".into()));
    ui.until_shown("button", "Quit anyway");
    ui.click_key("confirm-no");
    assert_eq!(ui.shell().get::<Probe>().quits, 201);
}

#[test]
fn a_problem_of_one_feature_does_not_end_the_last_save_of_another() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "one two");
    let mut ui = Ui::open_page(&home, &vault, &id, &[&PROBE, &SLOW]);
    ui.rt.state.get_mut::<Probe>().flush = Some(Flush::Failed("no space".into()));
    ui.rt.state.get_mut::<Slow>().left = 3;
    ui.rt.request_quit(QuitReason::SessionEnd);
    assert_eq!(ui.shell().get::<Slow>().left, 0);
}

/// Draw frames for a while, with time passing.
fn pass(ui: &mut Ui) {
    for _ in 0..20 {
        ui.rt.frame(0.1);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_title_waits_for_the_end_of_a_git_operation() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Page", "137");
    let books = vault.library().database;
    let mut ui = Ui::open_page(&home, &vault, books, &[&PROBE]);
    let meta = vault.object(books).join("meta.ttl");
    let stored = || {
        std::fs::read_to_string(&meta)
            .unwrap()
            .contains("Shelf 137")
    };
    let written = |ui: &Ui| {
        let mut heard = ui.heard().iter();
        heard.any(|e| matches!(e, Event::VaultWritten))
    };
    let hold = ui.rt.state.hold_saves("a test");
    ui.click_key("object-title");
    ui.rt.ime(rune::Ime::Commit("Shelf 137".into()));
    ui.keys("enter");
    assert!(ui.has("button", "Shelf 137"), "the new title shows");
    open(&mut ui, &page);
    pass(&mut ui);
    assert!(!stored() && !written(&ui), "git is still at work");
    assert_eq!(ui.shell().target().uuid(), Some(books), "it waits too");
    drop(hold);
    ui.until_at_once("the page opens", |s| s.doc().is_some());
    assert!(stored() && written(&ui));
}

#[test]
fn a_title_is_not_lost_when_the_session_ends_during_a_git_operation() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let books = vault.library().database;
    let mut ui = Ui::open_page(&home, &vault, books, &[&PROBE]);
    let hold = ui.rt.state.hold_saves("a test");
    ui.rt.state.get_mut::<Probe>().hold = Some(hold);
    ui.click_key("object-title");
    ui.rt.ime(rune::Ime::Commit("Shelf 137".into()));
    ui.keys("enter");
    ui.rt.request_quit(QuitReason::SessionEnd);
    let meta = std::fs::read_to_string(vault.object(books).join("meta.ttl")).unwrap();
    assert!(meta.contains("Shelf 137"), "{meta}");
}

/// The open page with "X" typed into it and another text on disk, while git
/// works. The person wants to keep theirs.
fn keep_mine_during_git(ui: &mut Ui, vault: &TestVault, id: &str) -> SaveHold {
    ui.type_text(FIELD, "X");
    vault.write(id, "theirs");
    ui.until("the page changed elsewhere", |s| {
        state(s) == Some(&DocState::ChangedOutside)
    });
    let hold = ui.rt.state.hold_saves("a test");
    ui.rt.update(|s, tx| s.doc_keep_mine(tx));
    ui.until("the text waits", |s| state(s) == Some(&DocState::Edited));
    pass(ui);
    assert_eq!(state(ui.shell()), Some(&DocState::Edited));
    assert_eq!(vault.read(id), "theirs", "git is still at work");
    hold
}

#[test]
fn keeping_my_text_waits_for_the_end_of_a_git_operation() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    let hold = keep_mine_during_git(&mut ui, &vault, &id);
    drop(hold);
    ui.until_at_once("mine is saved", |s| state(s) == Some(&DocState::Clean));
    assert!(vault.read(&id).contains('X'));
}

#[test]
fn keeping_my_text_does_not_cost_what_git_writes_after_that() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    let hold = keep_mine_during_git(&mut ui, &vault, &id);
    vault.write(&id, "merged");
    drop(hold);
    ui.until("it asks again", |s| {
        state(s) == Some(&DocState::ChangedOutside)
    });
    pass(&mut ui);
    assert_eq!(vault.read(&id), "merged");
    assert!(ui.shell().doc().unwrap().text().contains('X'));
}

#[test]
fn a_step_that_writes_once_waits_for_the_end_of_a_git_operation() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    let count = |s: &mut Shell, _: &mut Tx| s.get_mut::<Probe>().quits += 1;
    ui.rt.update(move |s, tx| s.after_hold(count, tx));
    assert_eq!(ui.shell().get::<Probe>().quits, 1, "nothing to wait for");
    let hold = ui.rt.state.hold_saves("a test");
    ui.rt.update(move |s, tx| s.after_hold(count, tx));
    pass(&mut ui);
    assert_eq!(ui.shell().get::<Probe>().quits, 1);
    drop(hold);
    ui.until_at_once("it runs", |s| s.get::<Probe>().quits == 2);
}

#[test]
fn a_title_that_is_being_typed_is_kept_when_a_shortcut_leaves_it() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let page = vault.page("Page", "137");
    let books = vault.library().database;
    let mut ui = Ui::open_page(&home, &vault, books, &[&PROBE]);
    ui.click_key("object-title");
    ui.rt.ime(rune::Ime::Commit("Shelf 137".into()));
    ui.frame(0.0);
    open(&mut ui, &page);
    ui.until_at_once("the page opens", |s| s.doc().is_some());
    ui.until("the new title is stored", |s| {
        s.objects().label(books) == "Shelf 137"
    });
}

#[test]
fn undo_does_not_put_an_old_text_over_the_work_of_another_program() {
    let home = TestHome::new();
    let (vault, id, mut ui) = start(&home);
    ui.rt.state.doc_edit().unwrap().set_caret(5);
    vault.write(&id, "zero one two");
    ui.until("the new text shows", |s| {
        s.doc().is_some_and(|d| d.text() == "zero one two")
    });
    assert_eq!(ui.shell().doc().unwrap().edit().range(), (10, 10));
    ui.rt.state.doc_edit().unwrap().undo();
    assert_eq!(ui.shell().doc().unwrap().text(), "zero one two");
}

#[test]
fn a_vault_on_its_way_opens_when_the_person_stays() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    let other = home.vault("other");
    other.page("There", "137");
    let release = busy(&mut ui);
    let there = other.entry().id.clone();
    ui.rt.update(move |s, tx| s.open_vault(there, None, tx));
    ui.rt.state.get_mut::<Probe>().flush = Some(Flush::Failed("no space".into()));
    ui.keys("ctrl+q");
    ui.click_key("quit-yes");
    ui.until_shown("button", "Quit anyway");
    ui.click_key("confirm-no");
    ui.rt.state.get_mut::<Probe>().flush = None;
    drop(release);
    ui.until_at_once("the other vault opens", |s| {
        s.vault().is_some_and(|v| v.name == "other")
    });
}

#[test]
fn a_vault_on_its_way_opens_when_the_last_commit_is_given_up() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    let other = home.vault("other");
    other.page("There", "137");
    // The commit fails, and a dialog of git says why.
    ui.rt.state.services_mut().quit = |s, _| {
        s.get_mut::<Probe>().quits += 1;
        s.blocking_modal(true);
    };
    let release = busy(&mut ui);
    let there = other.entry().id.clone();
    ui.rt.update(move |s, tx| s.open_vault(there, None, tx));
    ui.keys("ctrl+q");
    ui.click_key("quit-yes");
    ui.until_at_once("git has its turn", |s| s.get::<Probe>().quits > 0);
    drop(release);
    until_files_are_done(&mut ui);
    assert_eq!(ui.shell().vault().unwrap().name, "notes", "not before");
    // "Cancel" there.
    ui.rt.state.blocking_modal(false);
    ui.until_at_once("the other vault opens", |s| {
        s.vault().is_some_and(|v| v.name == "other")
    });
}
