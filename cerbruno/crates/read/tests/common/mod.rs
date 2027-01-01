//! What the tests of this crate share.
#![allow(dead_code, reason = "each test program uses a part")]

use std::cell::Cell;

use cerbruno_shell::{
    Action, Chord, DiffSource, Event, How, Mode, Plugin, Shell, Tab, Target, Viewer, icons,
};
use cerbruno_testkit::{TestHome, TestVault, Ui};
use rune::{ChordKey, Color, PaintCommand, ScrollSpec, TextStyle, col, el, text_input};

/// The command that switches to reading mode is part of the editor's crate, so
/// here is one of our own.
pub static MODES: Plugin = Plugin {
    name: "modes",
    actions: &[
        Action {
            id: "modes.read",
            keys: &[Chord::alt(ChordKey::Char('r'))],
            run: |s, tx| s.set_mode(Mode::Read, tx),
            ..Action::EMPTY
        },
        Action {
            id: "modes.write",
            keys: &[Chord::alt(ChordKey::Char('w'))],
            run: |s, tx| s.set_mode(Mode::Write, tx),
            ..Action::EMPTY
        },
    ],
    ..Plugin::EMPTY
};

pub static PLUGINS: &[&Plugin] = &[&MODES, &cerbruno_read::PLUGIN];

/// The page `uuid` in reading mode.
pub fn reading(home: &TestHome, vault: &TestVault, uuid: &str) -> Ui {
    let mut ui = Ui::open_page(home, vault, uuid, PLUGINS);
    ui.keys("alt+r");
    ui.until("the page is drawn", |s| s.mode() == Mode::Read);
    ui.frame(0.1);
    ui
}

/// The ids of the objects that were opened, in order.
pub fn opened(ui: &Ui) -> Vec<String> {
    let opened = ui.heard().iter().filter_map(|event| match event {
        Event::Opened(target) => target.uuid().map(str::to_owned),
        _ => None,
    });
    opened.collect()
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

/// The middle of the part one sees of the link to `address`.
pub fn link(ui: &Ui, address: &str) -> (f32, f32) {
    let shown = ui.rt.links(address);
    let shown = shown.iter().find(|l| l.id == address);
    let [x, y, w, h] = shown
        .unwrap_or_else(|| panic!("no link to {address}"))
        .lines[0];
    (x + w / 2.0, y + h / 2.0)
}

pub fn follow(ui: &mut Ui, address: &str) {
    // So that it is no double click together with the one before.
    ui.frame(1.0);
    let (x, y) = link(ui, address);
    ui.click_at(x, y);
}

/// Wait until the object `uuid` was opened last.
pub fn until_open(ui: &mut Ui, uuid: &str) {
    ui.until("it is open", |s| s.target().uuid() == Some(uuid));
}

/// Draw some frames, so that something that must not happen could.
pub fn settle(ui: &mut Ui) {
    for _ in 0..20 {
        ui.frame(0.05);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// How far the page in reading mode is scrolled.
pub fn scrolled(ui: &Ui) -> f32 {
    let page = ui.shell().target().uuid().expect("a page");
    scroll_offset(ui, &format!("read-page-{page}"))[1]
}

/// How far the scroll area is scrolled, over and down.
pub fn scroll_offset(ui: &Ui, key: &str) -> [f32; 2] {
    let (x, y) = ui.rt.scroll_offset_f64(key).expect("a scroll area");
    [x as f32, y as f32]
}

/// The top of the element with these words, below the top of the page.
pub fn top_of(ui: &Ui, words: &str) -> Option<f32> {
    let page = ui.shell().target().uuid().expect("a page");
    let page = ui.look(&format!("read-page-{page}")).rect[1];
    let all = ui.rt.elements().into_iter();
    let mut found = all.filter(|e| !e.exiting && e.text.as_deref() == Some(words));
    found.next().map(|e| e.rect[1] - page)
}

/// In place of the editor, which is another crate: the text in a field with
/// the same keys.
pub static EDITOR: Plugin = Plugin {
    name: "write",
    viewers: &[Viewer {
        id: "write",
        fits: |s, target| s.doc_for(target).map(|_| 1),
        view: |s, _, _| {
            let Some(doc) = s.doc() else {
                return col();
            };
            let field = text_input(doc.edit(), TextStyle::new(16.0, 400.0).lh(28.0))
                .label("Text")
                .key("write-field")
                .w_full()
                .wrap()
                .return_inserts_newline(true)
                .on_edit_opt(Shell::doc_edit)
                .on_input_change(Shell::doc_typed);
            col()
                .key(format!("write-page-{}", doc.uuid()))
                .role("document")
                .label("Editor")
                .w_full()
                .h_full()
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(col().w_full().padding(32.0).child(field))
        },
        header: None,
        tabs: &["attachments", "outline"],
    }],
    ..Plugin::EMPTY
};

/// The page `uuid` in the editor.
pub fn writing(home: &TestHome, vault: &TestVault, uuid: &str) -> Ui {
    let plugins = &[&MODES, &EDITOR, &cerbruno_read::PLUGIN];
    let mut ui = Ui::open_page(home, vault, uuid, plugins);
    // Pages open in reading mode.
    ui.keys("alt+w");
    ui.until("the text can be written", |s| s.mode() == Mode::Write);
    ui.frame(0.1);
    ui
}

/// Whether `color`, as `0xRRGGBB`, is drawn inside the element `key`. The
/// edges of letters are blended, so look for the colour of a stem.
pub fn draws(ui: &mut Ui, key: &str, color: u32) -> bool {
    draws_near(ui, key, color, 6)
}

/// The same for a colour that is off by up to `off` in each part.
pub fn draws_near(ui: &mut Ui, key: &str, color: u32, off: u8) -> bool {
    let pixels = ui.rt.capture_subtree_pixels(key).expect("pixels");
    let [_, red, green, blue] = color.to_be_bytes();
    let bytes = pixels.rgba();
    bytes.chunks(4).any(|p| {
        let near = |a: u8, b: u8| a.abs_diff(b) <= off;
        p[3] > 240 && near(p[0], red) && near(p[1], green) && near(p[2], blue)
    })
}

/// Drag over the first line of the text that starts with `words`, and tell the
/// colours the selection is drawn in.
pub fn select_line(ui: &mut Ui, words: &str) -> Vec<Color> {
    let mut all = ui.rt.elements().into_iter();
    let found = all.find(|e| !e.exiting && e.text.as_ref().is_some_and(|t| t.starts_with(words)));
    let [x, y, ..] = found.unwrap_or_else(|| panic!("no words {words}")).rect;
    ui.drag_at((x + 2.0, y + 8.0), (x + 80.0, y + 8.0));
    ui.frame(1.0);
    let drawn = ui.rt.frame_snapshot(0.0).snapshot.commands;
    let colors = drawn.iter().filter_map(|command| match command {
        PaintCommand::Fill {
            role: "selection",
            color,
            ..
        } => Some(*color),
        _ => None,
    });
    colors.collect()
}

/// Whether one sees these colours on a white page: they are blue.
pub fn are_blue(colors: &[Color]) -> bool {
    !colors.is_empty() && colors.iter().all(|c| c.a > 0.1 && c.b - c.r > 0.1)
}

/// Switch to the dark theme or the light one.
pub fn in_dark(ui: &mut Ui, dark: bool) {
    if ui.shell().is_dark() != dark {
        ui.keys("ctrl+t");
        ui.frame(1.0);
    }
    assert_eq!(ui.shell().is_dark(), dark);
}

/// Every text of the window, for a failed test.
pub fn texts(ui: &Ui) -> Vec<String> {
    let all = ui.rt.elements().into_iter().filter(|e| !e.exiting);
    all.filter_map(|e| e.text).collect()
}

/// Stands for the agent, whose panel stays beside a picture and a diff.
pub static AGENT: Plugin = Plugin {
    name: "agent",
    tabs: &[Tab {
        id: "agent",
        title: "Agent",
        icon: &icons::BOT,
        order: 4,
        badge: |_| None,
        view: |_, _, _| el(),
    }],
    ..Plugin::EMPTY
};

/// What the History tab and the agent do, which are other crates: show this
/// diff in the main area.
pub static DIFFS: Plugin = Plugin {
    name: "diffs",
    actions: &[Action {
        id: "diffs.open",
        keys: &[Chord::alt(ChordKey::Char('d'))],
        run: |s, tx| {
            let source = SOURCE.take().expect("a source");
            s.open(Target::Diff(source), How::Push, tx);
        },
        ..Action::EMPTY
    }],
    ..Plugin::EMPTY
};

thread_local! {
    static SOURCE: Cell<Option<DiffSource>> = const { Cell::new(None) };
}

pub fn open_diff(ui: &mut Ui, source: DiffSource) {
    SOURCE.set(Some(source));
    ui.keys("alt+d");
}
