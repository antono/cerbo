//! What the tests of this crate share.
#![allow(dead_code, reason = "each test program uses a part")]

use cerbruno_shell::DocState;
use cerbruno_testkit::{TestHome, TestVault, Ui};
use cerbruno_write::PLUGIN;
use rune::{Color, DecorationStyle, PaintCommand};

pub const FIELD: &str = "write-field";

/// The page `uuid`, open for writing.
pub fn open(home: &TestHome, vault: &TestVault, uuid: &str) -> Ui {
    let mut ui = Ui::open_page(home, vault, uuid, &[&PLUGIN]);
    settle(&mut ui);
    ui
}

/// A page of its own vault, open for writing.
pub fn page(text: &str) -> (TestHome, TestVault, String, Ui) {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", text);
    let ui = open(&home, &vault, &id);
    (home, vault, id, ui)
}

/// Draw some frames, so that slower work ends and its result is shown.
pub fn settle(ui: &mut Ui) {
    for _ in 0..12 {
        ui.frame(0.05);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// The text of the open page.
pub fn text(ui: &Ui) -> &str {
    ui.shell().doc().expect("an open page").text()
}

/// The selection in the text of the open page.
pub fn selection(ui: &Ui) -> (usize, usize) {
    ui.shell().doc().expect("an open page").edit().range()
}

/// Put the caret before the first `part` of the text, with the keyboard focus.
pub fn caret_at(ui: &mut Ui, part: &str) {
    let at = text(ui).find(part).unwrap_or_else(|| panic!("no {part}"));
    caret(ui, at);
}

pub fn caret(ui: &mut Ui, at: usize) {
    select(ui, at, at);
}

pub fn select(ui: &mut Ui, from: usize, to: usize) {
    ui.rt.update(|s, tx| {
        let edit = s.doc_edit().expect("an open page");
        edit.set_selection(from, to);
        tx.focus(FIELD, false);
    });
    ui.frame(0.0);
    ui.frame(0.0);
}

pub fn typed(ui: &mut Ui, text: &str) {
    for c in text.chars() {
        ui.rt.ime(rune::Ime::Commit(c.to_string()));
        ui.frame(0.0);
    }
    ui.frame(0.0);
}

/// Wait until the page is on disk.
pub fn saved(ui: &mut Ui) {
    ui.until("the page is saved", |s| {
        *s.doc().expect("an open page").state() == DocState::Clean
    });
}

/// The middle of the character at `at` as it is drawn.
pub fn place(ui: &Ui, at: usize) -> (f32, f32) {
    let rects = ui.rt.text_range_rects(FIELD, at..at + 1);
    let [x, y, w, h] = rects.first().copied().expect("a character that is shown");
    (x + w / 2.0, y + h / 2.0)
}

/// A picture of `w` × `h` points: red on the left, blue on the right.
pub fn picture(w: u32, h: u32) -> Vec<u8> {
    let row = (w * 3).next_multiple_of(4);
    let size = 54 + row * h;
    let mut bytes = b"BM".to_vec();
    for number in [size, 0, 54, 40, w, h, 1 | 24 << 16, 0, row * h, 0, 0, 0, 0] {
        bytes.extend(number.to_le_bytes());
    }
    for _ in 0..h {
        let from = bytes.len();
        for x in 0..w {
            bytes.extend(if x < w / 2 {
                [40, 40, 220]
            } else {
                [200, 90, 40]
            });
        }
        bytes.resize(from + row as usize, 0);
    }
    bytes
}

/// An attachment of the vault.
pub fn attach(vault: &TestVault, uuid: &str, title: &str, bytes: &[u8]) {
    let meta =
        format!("a schema:MediaObject ;\n\tschema:name \"{title}\" ;\n\tcerbo:virtualPath \"\"");
    vault.write_object(uuid, &meta, &[(title, bytes)]);
}

/// What stands in the place of a file whose bytes were not downloaded.
pub const POINTER: &[u8] = b"version https://git-lfs.github.com/spec/v1\n\
    oid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393\nsize 137137\n";

/// The characters `from..to` of the text that one sees: not the hidden syntax,
/// nor what something is drawn instead of.
pub fn seen_in(ui: &Ui, from: usize, to: usize) -> String {
    let text = text(ui);
    let shown = text[from..to].char_indices().filter(|(i, c)| {
        let at = from + i;
        let rects = ui.rt.text_range_rects(FIELD, at..at + c.len_utf8());
        *c == '\n' || rects.iter().any(|[_, _, w, _]| *w > 0.0)
    });
    shown.map(|(_, c)| c).collect()
}

/// The characters one sees of the line that has `part`.
pub fn seen(ui: &Ui, part: &str) -> String {
    let text = text(ui);
    let at = text.find(part).unwrap_or_else(|| panic!("no {part}"));
    let from = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let to = text[at..].find('\n').map_or(text.len(), |i| at + i);
    seen_in(ui, from, to)
}

/// The colour `part` is drawn in, where it is first on the screen, and how it is
/// underlined.
pub fn ink(ui: &mut Ui, part: &str) -> (Color, Option<DecorationStyle>) {
    let drawn = ui.rt.frame_snapshot(0.0).snapshot.commands;
    let mut runs = drawn.iter().filter_map(|command| match command {
        PaintCommand::Text(run) if run.key.as_deref() == Some(FIELD) => Some(run),
        _ => None,
    });
    let run = runs.find(|run| run.display[run.bytes.clone()].contains(part));
    let run = run.unwrap_or_else(|| panic!("{part} is not on the screen"));
    (run.color, run.underline)
}

/// Whether the colour on the screen is `0xRRGGBB`, but for rounding.
pub fn is_color(color: Color, rgb: u32) -> bool {
    let wanted = Color::srgb(rgb);
    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
    near(color.r, wanted.r) && near(color.g, wanted.g) && near(color.b, wanted.b)
}

/// Draw frames until `part` has the colour `0xRRGGBB`.
pub fn until_ink(ui: &mut Ui, part: &str, rgb: u32) {
    for _ in 0..500 {
        if is_color(ink(ui, part).0, rgb) {
            return;
        }
        ui.frame(0.05);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!(
        "{part} never got the colour {rgb:06x}, but {:?}",
        ink(ui, part).0
    );
}

pub fn ctrl_click(ui: &mut Ui, x: f32, y: f32) {
    let hold = |ui: &mut Ui, mods| ui.rt.physical_input(rune::PhysicalInput::Modifiers(mods));
    hold(ui, rune::Mods::CMD);
    ui.click_at(x, y);
    hold(ui, rune::Mods::NONE);
    ui.frame(0.0);
}
