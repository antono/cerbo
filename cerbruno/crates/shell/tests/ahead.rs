//! What the person types right after asking for a new page goes into that page,
//! however slow the disk is, and never into the one that was open before.

use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use cerbo_core::page;
use cerbruno_shell::{Flush, How, Lane, Mode, Plugin, Shell, Target, Viewer};
use cerbruno_testkit::{TestHome, TestVault, Ui};
use rune::{Ime, QuitReason, TextStyle, Tx, el, text_input};

/// The key of the text in the feature `write`.
const FIELD: &str = "write-field";
const OTHER: &str = "write-other";

struct Other(rune::TextEdit);

static WRITE: Plugin = Plugin {
    name: "write",
    init: |s| s.insert(Other(rune::TextEdit::new(String::new()))),
    viewers: &[Viewer {
        id: "page",
        fits: |s, t| s.doc_for(t).map(|_| 1),
        view: |s, _, _| {
            let font = TextStyle::new(15.0, 400.0);
            let page = match s.mode() {
                Mode::Read => el().key("write-nothing"),
                Mode::Write => {
                    let doc = s.doc().expect("it fits only a page");
                    text_input(doc.edit(), font)
                        .key(FIELD)
                        .w_full()
                        .on_edit_opt(Shell::doc_edit)
                        .on_input_change(Shell::doc_typed)
                }
            };
            let other = text_input(&s.get::<Other>().0, font)
                .key(OTHER)
                .w_full()
                .on_edit(|s: &mut Shell| &mut s.get_mut::<Other>().0);
            rune::col().w_full().child(other).child(page)
        },
        header: None,
        tabs: &[],
    }],
    ..Plugin::EMPTY
};

/// Whether a feature cannot save what it has.
struct Full(bool);

static FULL: Plugin = Plugin {
    name: "full",
    init: |s| s.insert(Full(false)),
    flush: Some(|s, _| {
        if s.get::<Full>().0 {
            Flush::Failed("no space".to_owned())
        } else {
            Flush::Clean
        }
    }),
    ..Plugin::EMPTY
};

fn start(home: &TestHome) -> (TestVault, String, Ui) {
    let vault = home.vault("notes");
    let old = vault.page("Old", "old text");
    let ui = Ui::open_page(home, &vault, &old, &[&WRITE, &FULL]);
    (vault, old, ui)
}

/// Write in the open page, which has the focus from then on.
fn write(ui: &mut Ui) {
    ui.rt.update(|s, tx| s.set_mode(Mode::Write, tx));
    ui.frame(0.0);
    ui.click_key(FIELD);
    assert!(ui.look(FIELD).focused);
}

/// A disk that does nothing until the sender is dropped.
fn slow(ui: &mut Ui) -> Sender<()> {
    let (release, wait) = channel();
    let job = move |_: &_| {
        wait.recv().ok();
    };
    ui.rt.state.spawn(Lane::Files, job, |_, (), _| {});
    release
}

/// Make a page as the features do. One without a title cannot be made.
fn create(ui: &mut Ui, title: Option<&'static str>) {
    ui.rt.update(move |s, tx| {
        let typing = s.hold_typing(tx);
        s.spawn_vault(
            Lane::Files,
            move |_, vault| match title {
                Some(title) => page::page_create(&vault.ctx(), title.to_owned()),
                None => Err("no space".to_owned()),
            },
            move |s: &mut Shell, made, tx: &mut Tx| {
                let _typing = typing;
                match made {
                    Ok(uuid) => s.open_in(Target::object(uuid), How::Push, Mode::Write, tx),
                    Err(e) => s.fail("Could not create the page", e),
                }
            },
        );
    });
    ui.frame(0.0);
}

fn type_keys(ui: &mut Ui, letters: &str) {
    for letter in letters.chars() {
        ui.keys(&letter.to_string());
    }
}

fn text(s: &Shell) -> &str {
    s.doc().map_or("", |d| d.text())
}

/// The text of the page with this first line, as it is on the disk.
fn stored(vault: &TestVault, heading: &str) -> String {
    let folders = std::fs::read_dir(vault.path().join("vault")).unwrap();
    let pages = folders.map(|f| f.unwrap().path().join("page.md"));
    let mut texts = pages.filter_map(|page| std::fs::read_to_string(page).ok());
    texts
        .find(|text| text.lines().next() == Some(heading))
        .unwrap_or_else(|| panic!("no page {heading}"))
}

/// Wait until the open page is another one than `old` and has `words`.
fn until_typed(ui: &mut Ui, old: &str, words: &'static str) -> String {
    let old = old.to_owned();
    ui.until("the new page has the words", move |s| {
        s.doc().is_some_and(|d| d.uuid() != old) && text(s).contains(words)
    });
    ui.shell().doc().unwrap().uuid().to_owned()
}

#[test]
fn what_is_typed_while_a_page_is_made_goes_into_it() {
    let home = TestHome::new();
    let (vault, old, mut ui) = start(&home);
    write(&mut ui);
    let release = slow(&mut ui);
    create(&mut ui, Some("New"));
    type_keys(&mut ui, "abc");
    assert_eq!(text(ui.shell()), "old text");
    drop(release);
    let new = until_typed(&mut ui, &old, "abc");
    // The keys do not pass each other by.
    type_keys(&mut ui, "def");
    until_typed(&mut ui, &old, "abcdef");
    ui.until("it is saved", |s| !s.is_saving());
    let saved = vault.read(&new);
    assert!(saved.starts_with("# New"), "{saved}");
    assert!(saved.contains("abcdef"), "{saved}");
    assert_eq!(vault.read(&old), "old text");
}

#[test]
fn what_an_input_method_writes_meanwhile_goes_there_too() {
    let home = TestHome::new();
    let (vault, old, mut ui) = start(&home);
    write(&mut ui);
    let release = slow(&mut ui);
    create(&mut ui, Some("New"));
    ui.frame(0.0);
    ui.rt.ime(Ime::Commit("日本".into()));
    ui.frame(0.0);
    drop(release);
    until_typed(&mut ui, &old, "日本");
    assert_eq!(vault.read(&old), "old text");
}

#[test]
fn the_mode_changes_only_when_the_page_is_open() {
    let home = TestHome::new();
    let (vault, old, mut ui) = start(&home);
    let new = vault.page("New", "# New\n");
    ui.until("the page is known", |s| s.objects().entry(&new).is_some());
    ui.rt.update(|s, tx| s.set_mode(Mode::Read, tx));
    let release = slow(&mut ui);
    let target = Target::object(&new);
    ui.rt
        .update(move |s, tx| s.open_in(target, How::Push, Mode::Write, tx));
    ui.frame(0.0);
    type_keys(&mut ui, "abc");
    assert_eq!(ui.shell().mode(), Mode::Read, "the old page stays as it is");
    drop(release);
    assert_eq!(until_typed(&mut ui, &old, "abc"), new);
    assert_eq!(ui.shell().mode(), Mode::Write);
    assert_eq!(text(ui.shell()), "# New\nabc");
    assert_eq!(vault.read(&old), "old text");
}

#[test]
fn what_was_typed_for_a_page_that_is_not_made_is_shown() {
    let home = TestHome::new();
    let (vault, old, mut ui) = start(&home);
    write(&mut ui);
    let release = slow(&mut ui);
    create(&mut ui, None);
    type_keys(&mut ui, "abc");
    drop(release);
    ui.until_said("What you typed is in no page");
    assert!(ui.says("abc") && ui.says("Could not create the page"));
    assert_eq!(text(ui.shell()), "old text");
    // Typing goes on where the person clicks.
    ui.frame(1.0);
    ui.click_key(FIELD);
    type_keys(&mut ui, "x");
    assert!(text(ui.shell()).contains('x'));
    assert_eq!(ui.shell().doc().unwrap().uuid(), old);
    assert_eq!(vault.read(&old), "old text", "not saved yet");
}

#[test]
fn what_was_typed_does_not_go_into_a_page_opened_instead() {
    let home = TestHome::new();
    let (vault, _, mut ui) = start(&home);
    let new = vault.page("New", "# New\n");
    let next = vault.page("Next", "next text");
    ui.until("the pages are known", |s| {
        s.objects().entry(&new).is_some() && s.objects().entry(&next).is_some()
    });
    write(&mut ui);
    let release = slow(&mut ui);
    let target = Target::object(&new);
    ui.rt
        .update(move |s, tx| s.open_in(target, How::Push, Mode::Write, tx));
    ui.frame(0.0);
    type_keys(&mut ui, "abc");
    let target = Target::object(&next);
    ui.rt.update(move |s, tx| s.open(target, How::Push, tx));
    drop(release);
    ui.until_at_once("the other page opens", |s| text(s) == "next text");
    ui.until_said("What you typed is in no page");
    for _ in 0..20 {
        ui.frame(0.1);
    }
    assert_eq!(text(ui.shell()), "next text");
    assert_eq!(vault.read(&new), "# New\n");
}

#[test]
fn another_field_keeps_its_keys_meanwhile() {
    let home = TestHome::new();
    let (_, old, mut ui) = start(&home);
    write(&mut ui);
    let release = slow(&mut ui);
    create(&mut ui, Some("New"));
    for _ in 0..3 {
        ui.frame(0.0);
    }
    // This is for the new page still.
    type_keys(&mut ui, "x");
    ui.click_key(OTHER);
    type_keys(&mut ui, "abc");
    assert_eq!(ui.shell().get::<Other>().0.text, "abc");
    drop(release);
    until_typed(&mut ui, &old, "x");
    assert!(!text(ui.shell()).contains("abc"));
    // The new page does not take the focus from there.
    for _ in 0..20 {
        ui.frame(0.1);
    }
    assert!(ui.look(OTHER).focused);
    type_keys(&mut ui, "d");
    assert_eq!(ui.shell().get::<Other>().0.text, "abcd");
    assert_eq!(text(ui.shell()).matches('x').count(), 1);
}

#[test]
fn a_page_that_opens_for_reading_takes_no_keys() {
    let home = TestHome::new();
    let (vault, old, mut ui) = start(&home);
    let new = vault.page("New", "# New\n");
    ui.until("the page is known", |s| s.objects().entry(&new).is_some());
    write(&mut ui);
    let release = slow(&mut ui);
    let target = Target::object(&new);
    ui.rt
        .update(move |s, tx| s.open_in(target, How::Push, Mode::Read, tx));
    ui.frame(0.0);
    type_keys(&mut ui, "abc");
    // The old page is on the screen still, and stays as it is.
    assert_eq!(text(ui.shell()), "old text");
    assert!(ui.says("old text"));
    drop(release);
    ui.until("the page opens", |s| text(s) == "# New\n");
    for _ in 0..20 {
        ui.frame(0.1);
    }
    assert_eq!(vault.read(&old), "old text");
    assert_eq!(vault.read(&new), "# New\n");
    assert!(!ui.says("What you typed is in no page"));
}

#[test]
fn what_is_typed_ahead_is_saved_before_the_window_closes() {
    let home = TestHome::new();
    let (vault, old, mut ui) = start(&home);
    write(&mut ui);
    let release = slow(&mut ui);
    create(&mut ui, Some("New"));
    type_keys(&mut ui, "abc");
    assert!(!ui.close(), "the words are in no page yet");
    drop(release);
    let mut closed = false;
    for _ in 0..2000 {
        closed = ui.rt.take_shell_request() == Some(rune::Shell::Close);
        if closed {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
        ui.frame(0.02);
    }
    assert!(closed, "the window stays open");
    let saved = stored(&vault, "# New");
    assert!(saved.contains("abc"), "{saved}");
    assert_eq!(vault.read(&old), "old text");
}

#[test]
fn what_is_typed_ahead_is_saved_when_the_session_ends() {
    let home = TestHome::new();
    let (vault, old, mut ui) = start(&home);
    write(&mut ui);
    let release = slow(&mut ui);
    create(&mut ui, Some("New"));
    type_keys(&mut ui, "abc");
    // No frame comes after this, and the disk gets going only meanwhile.
    let disk = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(release);
    });
    ui.rt.request_quit(QuitReason::SessionEnd);
    disk.join().unwrap();
    let saved = stored(&vault, "# New");
    assert!(saved.contains("abc"), "{saved}");
    assert_eq!(vault.read(&old), "old text");
}

#[test]
fn quitting_names_the_words_that_no_page_can_take() {
    let home = TestHome::new();
    let (_, _, mut ui) = start(&home);
    write(&mut ui);
    let release = slow(&mut ui);
    create(&mut ui, None);
    type_keys(&mut ui, "abc");
    assert!(!ui.close());
    drop(release);
    ui.until_said("Quit without saving?");
    assert!(ui.says("What you typed is in no page: “abc”"));
    let request = ui.rt.take_shell_request();
    assert_ne!(request, Some(rune::Shell::Close));
}

#[test]
fn a_save_that_fails_while_the_page_opens_gives_the_keyboard_back() {
    let home = TestHome::new();
    let (vault, old, mut ui) = start(&home);
    write(&mut ui);
    let release = slow(&mut ui);
    // So new that the window does not know it.
    let new = vault.page("New", "# New\n");
    let target = Target::object(&new);
    ui.rt
        .update(move |s, tx| s.open_in(target, How::Push, Mode::Write, tx));
    ui.frame(0.0);
    type_keys(&mut ui, "abc");
    // The first save was fine, the one before the page shows is not.
    ui.rt.state.get_mut::<Full>().0 = true;
    drop(release);
    ui.until_said("What you typed is in no page");
    assert!(ui.says("abc"));
    ui.frame(1.0);
    ui.click("button", "Copy");
    assert_eq!(ui.copied(), "abc");

    ui.frame(1.0);
    ui.click_key(FIELD);
    type_keys(&mut ui, "z");
    assert_eq!(ui.shell().doc().unwrap().uuid(), old);
    assert!(text(ui.shell()).contains('z'), "the old page takes letters");
}
