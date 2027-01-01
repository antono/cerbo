//! What a page of 137 KB costs, and that it works like a small one. The times
//! are always printed.

mod common;

use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use cerbruno_shell::{DocState, How, Lane, Mode, Target};
use cerbruno_testkit::{TestHome, Ui, covers};
use cerbruno_write::parses;
use common::*;
use rune::Ime;

const KEYS: usize = 137;

/// Whether a time is good enough. Nobody is told of a slow one unless `asked`:
/// the budgets are for a release build on the reference machine.
fn kept(took: Duration, most_ms: u64, asked: bool) -> bool {
    !asked || took <= Duration::from_millis(most_ms)
}

/// Print how long `what` took. With `CERBRUNO_BUDGETS=1` a time over the budget
/// stops the test.
fn budget(what: &str, took: Duration, most_ms: u64) {
    let asked = std::env::var("CERBRUNO_BUDGETS").is_ok_and(|v| v == "1");
    let ms = took.as_secs_f64() * 1e3;
    println!("{what}: {ms:.1} ms, at most {most_ms} ms");
    assert!(kept(took, most_ms, asked), "{what} took {ms:.1} ms");
}

#[test]
fn a_budget_stops_a_test_only_when_asked() {
    covers!("editor-74");
    let took = Duration::from_millis(137);
    assert!(kept(took, 137, true));
    assert!(!kept(took, 136, true));
    assert!(kept(took, 136, false));
}

/// Type one letter after the other, each with its frame. Gives the letters and
/// the time that 95 of 100 stay under.
fn type_letters(ui: &mut Ui) -> (String, Duration) {
    let letters: String = ('a'..='z').cycle().take(KEYS).collect();
    let mut times: Vec<Duration> = letters
        .chars()
        .map(|letter| {
            let start = Instant::now();
            ui.rt.ime(Ime::Commit(letter.to_string()));
            ui.rt.frame(0.0);
            start.elapsed()
        })
        .collect();
    times.sort();
    (letters, times[KEYS * 95 / 100])
}

#[test]
fn no_key_is_lost_on_a_large_page() {
    covers!("editor-68");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let small = vault.page("Small", "# Small\n\nParagraph 1 has little.\n");
    let large = vault.large_page();
    for (name, uuid) in [("small", small.as_str()), ("large", large)] {
        let before = vault.read(uuid);
        let mut ui = open(&home, &vault, uuid);
        caret_at(&mut ui, " has ");
        let at = selection(&ui).0;
        let (letters, slowest) = type_letters(&mut ui);
        budget(&format!("a key on the {name} page"), slowest, 16);
        let mut after = before;
        after.insert_str(at, &letters);
        assert!(text(&ui) == after, "{name}: a letter is missing");
        saved(&mut ui);
        assert!(vault.read(uuid) == after, "{name}: not what was typed");
    }
}

#[test]
fn keys_do_not_wait_for_slow_work() {
    covers!("editor-69");
    let (_home, vault, id, mut ui) = page("# Page\nBody\n");
    // The disk takes its time.
    let (go, wait) = channel::<()>();
    ui.rt
        .update(move |s, _| s.spawn(Lane::Files, move |_| wait.recv().ok(), |_, _, _| {}));
    caret_at(&mut ui, "Body");
    typed(&mut ui, "one ");
    ui.frame(2.0);
    assert_eq!(*ui.shell().doc().unwrap().state(), DocState::Saving);
    typed(&mut ui, "two ");
    assert_eq!(seen(&ui, "Body"), "one two Body");
    assert_eq!(vault.read(&id), "# Page\nBody\n");
    go.send(()).unwrap();
    saved(&mut ui);
    assert_eq!(vault.read(&id), "# Page\none two Body\n");
}

/// Ask for the page `uuid` and draw frames, `clock` seconds of them after the
/// page is there. Gives how long the page took, and the longest frame.
fn switch(ui: &mut Ui, uuid: &str, clock: f64) -> (Duration, Duration) {
    const FRAME: f64 = 0.05;
    let start = Instant::now();
    let to = Target::object(uuid);
    ui.rt.update(|s, tx| s.open(to, How::Push, tx));
    let mut longest = start.elapsed();
    let mut shown = None;
    let mut left = clock;
    while left > 0.0 {
        assert!(start.elapsed() < Duration::from_secs(60), "no page {uuid}");
        let frame = Instant::now();
        // The clock stands still until then, so that no save runs by itself.
        ui.rt.frame(if shown.is_some() { FRAME } else { 0.0 });
        longest = longest.max(frame.elapsed());
        if shown.is_some() {
            left -= FRAME;
        } else if ui.shell().target().uuid() == Some(uuid) {
            // The page is on the screen with the next frame at the latest.
            let frame = Instant::now();
            ui.rt.frame(0.0);
            longest = longest.max(frame.elapsed());
            shown = Some(start.elapsed());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    (shown.expect("the page"), longest)
}

#[test]
fn a_large_page_opens_and_closes_at_once() {
    covers!("editor-70", "editor-71", "editor-72");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let small = vault.page("Small", "# Small\nBody\n");
    let large = vault.large_page();
    let mut ui = open(&home, &vault, &small);

    let (shown, longest) = switch(&mut ui, large, 3.0);
    budget("opening the large page", shown, 300);
    budget("the longest frame meanwhile", longest, 200);
    assert!(text(&ui).starts_with("# Large Page\n"));
    assert!(ui.rt.text_line(FIELD, 2).is_some(), "its text is laid out");
    assert_eq!(seen(&ui, "Large Page"), "Large Page");

    typed(&mut ui, "Zebra");
    assert!(!vault.read(large).contains("Zebra"));
    let (shown, _) = switch(&mut ui, &small, 0.05);
    budget("leaving the large page", shown, 100);
    assert_eq!(text(&ui), "# Small\nBody\n");
    // The clock stood still: leaving has saved it.
    assert!(vault.read(large).starts_with("# Large Page\nZebra\n"));
}

#[test]
fn the_editor_rests_while_one_reads() {
    covers!("editor-73");
    let (_home, _vault, _id, mut ui) = page("# Page\n\nSome **bold** words\n");
    ui.keys("ctrl+e");
    settle(&mut ui);
    assert_eq!(ui.shell().mode(), Mode::Read);
    assert!(!ui.shows(FIELD));
    let before = parses(ui.shell());
    // Such as a task box that is ticked in the preview.
    ui.rt.update(|s, tx| s.doc_replace(0..0, "137\n", tx));
    settle(&mut ui);
    assert_eq!(parses(ui.shell()), before, "nobody sees it");
    ui.keys("ctrl+e");
    settle(&mut ui);
    assert_eq!(parses(ui.shell()), before + 1);
    assert_eq!(seen(&ui, "bold"), "Some bold words");
}

#[test]
fn a_large_page_changes_its_mode_at_once() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let mut ui = open(&home, &vault, vault.large_page());
    let before = parses(ui.shell());
    for mode in [Mode::Read, Mode::Write, Mode::Read, Mode::Write] {
        let start = Instant::now();
        ui.keys("ctrl+e");
        budget(&format!("the large page in {mode:?}"), start.elapsed(), 300);
        assert_eq!(ui.shell().mode(), mode);
        settle(&mut ui);
    }
    assert_eq!(parses(ui.shell()), before, "the text is the same");
}

#[test]
fn a_text_is_parsed_once() {
    covers!("editor-75");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let first = vault.page("First", "# First\nBody\n");
    let second = vault.page(
        "Second",
        "# Second\n\nSome **bold** words\n\n```ts\nlet a;\n```\n",
    );
    let mut ui = open(&home, &vault, &first);
    assert_eq!(parses(ui.shell()), 1);
    switch(&mut ui, &second, 1.0);
    settle(&mut ui);
    assert_eq!(parses(ui.shell()), 2);

    // What only looks different is drawn again and not parsed.
    caret_at(&mut ui, "bold");
    ui.keys("right");
    ui.resize(900.0, 500.0);
    ui.keys("ctrl+t");
    ui.rt.update(|s, _| s.reload_objects());
    settle(&mut ui);
    assert_eq!(parses(ui.shell()), 2);

    typed(&mut ui, "x");
    assert_eq!(parses(ui.shell()), 3, "one key, one time");
    saved(&mut ui);
    settle(&mut ui);
    assert_eq!(parses(ui.shell()), 3, "the save changes nothing");
}

#[test]
fn a_large_page_works_like_a_small_one() {
    covers!("editor-10");
    let home = TestHome::new();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "137 km\n");
    let large = vault.large_page();
    let before = vault.read(large);
    let mut ui = open(&home, &vault, large);
    let line = "Paragraph 1 has bold, italic, inline code and a link.";
    assert_eq!(seen(&ui, "Paragraph 1 has"), line);
    caret_at(&mut ui, "**bold**");
    assert_eq!(seen(&ui, "Section 1\n"), "Section 1");
    let line = "Paragraph 1 has **bold**, italic, inline code and a link.";
    assert_eq!(seen(&ui, "Paragraph 1 has"), line);

    let end = text(&ui).find(" as well").unwrap() + " as well".len();
    caret(&mut ui, end);
    typed(&mut ui, " [ber");
    assert!(ui.shows("write-picker-content"));
    ui.keys("enter");
    ui.frame(0.0);
    let link = format!("[Berlin](cerbo:///{berlin})");
    assert!(text(&ui).contains(&link));
    ui.keys("ctrl+z");
    assert!(!text(&ui).contains(&link), "it is one step back");
    for _ in 0.." [ber".len() {
        if text(&ui) != before {
            ui.keys("ctrl+z");
        }
    }
    assert!(text(&ui) == before, "everything can be undone");
}
