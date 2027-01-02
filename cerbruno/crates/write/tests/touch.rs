//! Writing with fingers, in the window of a phone.

mod common;

use cerbo_core::object::object_delete;
use cerbruno_shell::{DocState, Event, Mode};
use cerbruno_testkit::{TestHome, Ui};
use common::*;

/// Wait so long that the next tap is not the second of two.
fn rest(ui: &mut Ui) {
    ui.frame(1.0);
    ui.frame(0.0);
}

fn tap_text(ui: &mut Ui, part: &str) {
    let at = text(ui).find(part).unwrap_or_else(|| panic!("no {part}"));
    let at = place(ui, at + 1);
    ui.tap_at(at);
    rest(ui);
}

fn tap_button(ui: &mut Ui, name: &str) {
    ui.tap("button", name);
    rest(ui);
}

#[test]
fn the_toolbar_has_what_only_keys_do_otherwise() {
    let before = "Words.\none two three\n";
    let (_home, _vault, _id, mut ui) = page(before);
    for name in ["Undo", "Redo", "Indent", "Outdent"] {
        assert!(!ui.has("button", name), "{name} with a mouse");
    }
    ui.phone();
    ui.fits_fingers("the editor");

    let two = before.find("two").unwrap();
    select(&mut ui, two, two + 3);
    tap_button(&mut ui, "Bold");
    let bold = "Words.\none **two** three\n";
    assert_eq!(text(&ui), bold);
    tap_button(&mut ui, "Undo");
    assert_eq!(text(&ui), before);
    tap_button(&mut ui, "Redo");
    assert_eq!(text(&ui), bold);
    // The caret is where the step ended.
    tap_text(&mut ui, "three");
    tap_button(&mut ui, "Indent");
    assert_eq!(text(&ui), "Words.\n  one **two** three\n");
    tap_button(&mut ui, "Outdent");
    assert_eq!(text(&ui), bold);
    assert!(ui.look(FIELD).focused, "one types on");
    ui.fits_fingers("the editor with something to undo");
}

#[test]
fn a_link_is_opened_from_the_toolbar() {
    let web = "https://example.com/137";
    let (_home, _vault, id, mut ui) = page(&format!("Words.\n\n[Web]({web})\n\nlast\n"));
    caret_at(&mut ui, "Web");
    assert!(!ui.has("button", "Open link"), "a mouse has Ctrl+click");
    caret(&mut ui, 0);
    ui.phone();
    assert!(!ui.has("button", "Open link"));
    tap_text(&mut ui, "Web");
    ui.fits_fingers("the editor in a link");
    let opened = |ui: &Ui| {
        ui.heard().iter().find_map(|e| match e {
            Event::OpenLink { href, from } => Some((href.clone(), from.clone())),
            _ => None,
        })
    };
    assert_eq!(opened(&ui), None, "a tap only places the caret");
    tap_button(&mut ui, "Open link");
    assert_eq!(opened(&ui), Some((web.to_owned(), Some(id))));
    tap_text(&mut ui, "last");
    assert!(!ui.has("button", "Open link"));
}

#[test]
fn a_suggestion_is_chosen_with_a_tap() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let berlin = vault.page("Berlin", "137 km");
    for n in 1..=9 {
        vault.page(&format!("Note {n}"), "");
    }
    let id = vault.page("Page", "See ");
    let mut ui = open(&home, &vault, &id);
    ui.phone();
    caret(&mut ui, "See ".len());
    typed(&mut ui, "[");
    ui.frame(0.5);
    ui.fits_fingers("the objects to link to");
    ui.tap("option", "Berlin");
    rest(&mut ui);
    let linked = format!("See [Berlin](cerbo:///{berlin})");
    assert_eq!(text(&ui), linked);
    typed(&mut ui, " :smi");
    ui.frame(0.5);
    ui.fits_fingers("the emoji");
    ui.tap("option", ":smile:");
    rest(&mut ui);
    assert_eq!(text(&ui), format!("{linked} :smile:"));
}

#[test]
fn the_ways_out_of_a_page_that_is_gone_can_be_tapped() {
    let (_home, vault, id, mut ui) = page("one\n");
    ui.phone();
    object_delete(vault.ctx(), &id).unwrap();
    typed(&mut ui, "137");
    ui.until("it cannot be saved", |s| {
        s.doc()
            .is_some_and(|d| matches!(d.state(), DocState::Failed(_)))
    });
    ui.until_said("This page was deleted. Your text is not saved.");
    ui.frame(0.5);
    for key in ["write-restore", "write-copy", "write-discard"] {
        let look = ui.look(key);
        assert_eq!(look.visible[2..], look.rect[2..], "{key}");
        assert!(look.rect[3] >= 40.0, "{key}");
    }
    ui.tap_key("write-copy");
    assert_eq!(ui.copied(), text(&ui));
}

#[test]
fn the_round_button_says_no_key_and_covers_no_text() {
    let lines: String = (1..=60).map(|n| format!("line {n}\n\n")).collect();
    let (_home, _vault, _id, mut ui) = page(&format!("{lines}the end"));
    ui.phone();
    for _ in 0..20 {
        ui.swipe((150.0, 500.0), (150.0, 200.0));
    }
    rest(&mut ui);
    let (_, y) = place(&ui, text(&ui).len() - 1);
    let button = ui.look("write-mode").rect;
    assert!(y + 12.0 <= button[1], "{y} {button:?}");
    assert!(y > 200.0, "{y}");
    tap_button(&mut ui, "Switch to preview");
    assert_eq!(ui.shell().mode(), Mode::Read);
    tap_button(&mut ui, "Switch to edit");
    assert_eq!(ui.shell().mode(), Mode::Write);
}

#[test]
fn what_is_drawn_in_the_text_takes_a_tap() {
    const PICTURE: &str = "c7000137-0000-4000-8000-000000000002";
    let home = TestHome::new();
    let vault = home.vault("notes");
    attach(&vault, PICTURE, "photo.png", POINTER);
    let picture = format!("![Photo](cerbo:///{PICTURE})");
    let before = format!(
        "first\n\n- [ ] task 137\n\n{picture}\n\n| Part | Price |\n|---|---|\n| Sink | 137 |\n"
    );
    let id = vault.page("Page", &before);
    home.git_identity();
    vault.git_init();
    let mut ui = open(&home, &vault, &id);
    caret(&mut ui, 0);
    ui.phone();
    ui.until_said("Photo: not downloaded");
    ui.frame(0.5);
    ui.fits_fingers("a task, a picture and a table");

    let boxed = place(&ui, before.find("[ ]").unwrap());
    ui.tap_at(boxed);
    rest(&mut ui);
    assert_eq!(text(&ui), before.replace("[ ]", "[x]"));

    let mut keys = ui.rt.elements().into_iter().filter_map(|e| e.key);
    let key = keys.find(|key| key.starts_with("write-picture-"));
    let key = key.expect("the picture");
    ui.tap_key(&key);
    rest(&mut ui);
    let (from, to) = selection(&ui);
    assert_eq!((from, to), (before.find(&picture).unwrap(), from));
}
