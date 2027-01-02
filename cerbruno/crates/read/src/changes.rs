//! The question when another program changed the open page while it has edits
//! that are not saved.

use cerbo_core::rpc::FileTexts;
use cerbruno_shell::{Colors, DiffSpec, DocState, Event, Lane, Mode, Shell, widgets};
use rune::{
    Align, Cx, El, Ime, Key, KeyEvent, ScrollSpec, TextEdit, TextStyle, Tx, col, row, text,
};
use rune_kit::{Dialog, Kit, KitCx};

const TITLE: &str = "External changes detected";
const TEXT: &str =
    "This page changed on disk. Load the updated version or overwrite it with your current draft.";

/// The question comes while the person types. It takes no key before none was
/// pressed for this long, in seconds.
const QUIET: f64 = 1.0;
/// Who typed this short before the question came is typing still. Longer than
/// the pause after which the page is saved, for that save finds the change.
const TYPING: f64 = 2.0;

#[derive(Default)]
pub struct Changes {
    /// The page that was asked about. It stays when the question is closed, so
    /// that it does not come back by itself.
    asked: Option<String>,
    open: bool,
    /// Which button Enter presses. The first one changes nothing.
    marked: usize,
    diff: Diff,
    /// Until when keys are not meant for the question, on the window's clock.
    quiet_at: Option<f64>,
    /// What is typed until then goes on into the draft.
    typing: bool,
}

/// What is kept of a draft beside the question.
#[derive(Default)]
pub struct Draft {
    /// When the person typed last, on the window's clock.
    typed_at: Option<f64>,
    /// When an input method, such as one for Chinese, was last in the middle
    /// of a word.
    composed_at: Option<f64>,
    /// The page, its revision and its text with what can be undone, while it
    /// has two versions.
    kept: Option<(String, u64, TextEdit)>,
}

#[derive(Default)]
enum Diff {
    #[default]
    Hidden,
    Loading,
    Shown(FileTexts),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Preview,
    Later,
    Load,
    Overwrite,
}

impl Changes {
    fn answers(&self) -> &'static [Answer] {
        match self.diff {
            Diff::Hidden => &[Answer::Preview, Answer::Load, Answer::Overwrite],
            Diff::Loading | Diff::Shown(_) => &[Answer::Later, Answer::Load, Answer::Overwrite],
        }
    }
}

/// Nothing tells that the page has two versions now, so look. True redraws.
pub fn tick(s: &mut Shell, tx: &mut Tx) -> bool {
    keep_draft(s);
    let now = tx.clock();
    if s.doc().is_some_and(|d| d.edit().preedit().is_some()) {
        s.get_mut::<Draft>().composed_at = Some(now);
    }
    let changed = s.doc().filter(|d| *d.state() == DocState::ChangedOutside);
    let changed = changed.map(|d| d.uuid().to_owned());
    if s.get::<Changes>().asked == changed {
        return false;
    }
    if changed.is_none() {
        close(s);
        s.insert(Changes::default());
        return true;
    }
    // The person answers one question at a time.
    if s.dialog_open() {
        return false;
    }
    // An input method writes only into a field that has the focus, so the
    // question waits for a pause.
    let composed_at = s.get::<Draft>().composed_at;
    if let Some(pause) = composed_at.map(|at| at + QUIET).filter(|at| now < *at) {
        tx.wake_at(pause);
        return false;
    }
    s.close_dialogs(tx);
    s.blocking_modal(true);
    let typed_at = s.get::<Draft>().typed_at;
    s.insert(Changes {
        asked: changed,
        open: true,
        quiet_at: Some(now + QUIET),
        typing: s.mode() == Mode::Write && typed_at.is_some_and(|at| now - at < TYPING),
        ..Changes::default()
    });
    true
}

/// Whether the question is on the screen.
pub fn is_open(s: &Shell) -> bool {
    s.get::<Changes>().open
}

/// Remember the draft of a page with two versions: loading the other one
/// drops the draft and its history.
fn keep_draft(s: &mut Shell) {
    let Some(doc) = s.doc().filter(|d| *d.state() == DocState::ChangedOutside) else {
        return;
    };
    let kept = s.get::<Draft>().kept.as_ref();
    if kept.is_some_and(|(uuid, revision, _)| uuid == doc.uuid() && *revision == doc.revision()) {
        return;
    }
    let kept = (doc.uuid().to_owned(), doc.revision(), doc.edit().clone());
    s.get_mut::<Draft>().kept = Some(kept);
}

/// The other version was loaded over the draft: make that a step to undo.
fn keep_undo(s: &mut Shell) {
    let clean = s.doc().filter(|d| *d.state() == DocState::Clean);
    let Some(uuid) = clean.map(|d| d.uuid().to_owned()) else {
        return;
    };
    let Some((page, _, mut draft)) = s.get_mut::<Draft>().kept.take() else {
        return;
    };
    let Some(edit) = s.doc_edit().filter(|_| page == uuid) else {
        return;
    };
    if draft.text == edit.text {
        return;
    }
    // It may have been kept in the middle of a word of an input method.
    draft.cancel_composition();
    draft.replace_text_recorded(edit.text.clone());
    draft.set_selection(edit.anchor, edit.focus);
    draft.focused = edit.focused;
    *edit = draft;
}

/// Leave both versions as they are.
fn close(s: &mut Shell) {
    let changes = s.get_mut::<Changes>();
    if std::mem::take(&mut changes.open) {
        changes.diff = Diff::Hidden;
        s.blocking_modal(false);
    }
}

pub fn on_event(s: &mut Shell, event: &Event, tx: &mut Tx) {
    match event {
        Event::CloseDialogs | Event::VaultClosing => close(s),
        Event::DocChanged => {
            keep_draft(s);
            keep_undo(s);
            if s.doc().is_some_and(|d| *d.state() != DocState::Clean) {
                s.get_mut::<Draft>().typed_at = Some(tx.clock());
            }
        }
        // The draft is on disk, or another page is open.
        Event::DocSaved(_) => s.get_mut::<Draft>().kept = None,
        Event::Opened(_) => s.insert(Draft::default()),
        Event::FilesChanged(_) if !matches!(s.get::<Changes>().diff, Diff::Hidden) => preview(s),
        _ => {}
    }
}

/// Read the file again, for it may have changed once more.
fn preview(s: &mut Shell) {
    let Some(uuid) = s.doc().map(|d| d.uuid().to_owned()) else {
        return;
    };
    let changes = s.get_mut::<Changes>();
    if matches!(changes.diff, Diff::Hidden) {
        changes.diff = Diff::Loading;
        changes.marked = 0;
    }
    s.spawn_vault(
        Lane::Files,
        move |_, vault| vault.read(&uuid),
        |s, read, _| {
            let Some(before) = s.doc().map(|d| d.text().to_owned()) else {
                return;
            };
            match read {
                Ok(after) if s.get::<Changes>().open => {
                    s.get_mut::<Changes>().diff = Diff::Shown(FileTexts {
                        path: "page.md".into(),
                        before,
                        after,
                    });
                }
                Ok(_) => {}
                Err(e) => s.fail("Could not read the page", e),
            }
        },
    );
}

fn answer(s: &mut Shell, answer: Answer, tx: &mut Tx) {
    match answer {
        Answer::Preview => preview(s),
        Answer::Later => close(s),
        Answer::Load => {
            close(s);
            s.doc_take_theirs(tx);
        }
        Answer::Overwrite => {
            close(s);
            s.doc_keep_mine(tx);
        }
    }
}

fn on_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // The dialog closes itself.
    if ev.key == Key::Escape {
        return false;
    }
    let now = tx.clock();
    let changes = s.get_mut::<Changes>();
    if changes.quiet_at.is_some_and(|at| now < at) {
        changes.quiet_at = Some(now + QUIET);
        if changes.typing {
            type_on(s, ev, tx);
        }
        return true;
    }
    changes.quiet_at = None;
    let answers = changes.answers();
    let count = answers.len();
    match &ev.key {
        Key::Right | Key::Down => changes.marked = (changes.marked + 1) % count,
        Key::Left | Key::Up => changes.marked = (changes.marked + count - 1) % count,
        Key::Enter => {
            let marked = answers[changes.marked];
            answer(s, marked, tx);
        }
        Key::Text(typed)
            if typed.eq_ignore_ascii_case("p") && answers.contains(&Answer::Preview) =>
        {
            preview(s)
        }
        _ => {}
    }
    true
}

/// A key that was meant for the text the question came over.
fn type_on(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) {
    if ev.mods.cmd || ev.mods.alt {
        return;
    }
    let Some(edit) = s.doc_edit() else { return };
    match ev.key {
        Key::Text(_) | Key::Backspace | Key::Delete => {
            edit.key(ev, None);
        }
        // Enter alone would send the text away.
        Key::Enter => {
            edit.ime(&Ime::Commit("\n".into()));
        }
        _ => return,
    }
    s.doc_typed(tx);
}

pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let changes = s.get::<Changes>();
    if !changes.open {
        return;
    }
    let k = cx.kit();
    let (w, h) = widgets::room(cx);
    let asks = matches!(changes.diff, Diff::Hidden);
    let body = match asks {
        true => col()
            .w_full()
            .items_center()
            .gap(8.0)
            .child(mark(&k))
            .child(title(&k).align(Align::Center))
            .child(
                text(TEXT)
                    .font(k.ty.ui.lh(20.0))
                    .color(k.c.text_muted)
                    .wrap()
                    .align(Align::Center)
                    .w_full(),
            ),
        false => col()
            .w_full()
            .gap(12.0)
            .child(row().gap(12.0).center_y().child(mark(&k)).child(title(&k)))
            .child(diff(s, &changes.diff, (h * 0.6).min(560.0), cx, &k)),
    };
    let body = body
        .key("read-changes-body")
        .role("group")
        .label(TITLE)
        // The keys go here, not to a button.
        .focusable(true)
        .autofocus()
        .no_focus_ring();
    let buttons = changes.answers().iter().enumerate();
    let buttons = buttons.map(|(i, which)| button(*which, i == changes.marked, &k));
    Dialog::alert("read-changes", TITLE)
        .open(true)
        .fit()
        .width(if asks { 460.0 } else { (w - 32.0).min(1200.0) })
        .header(false)
        .click_outside(true)
        // Above the keyboard of a phone there is little room.
        .body_scrollable(true)
        .child(
            col()
                .w_full()
                .padding(20.0)
                .gap(16.0)
                .child(body)
                // In a narrow window they take two lines.
                .child(row().w_full().flex_wrap().gap(8.0).children(buttons)),
        )
        .on_close(close)
        .on_key(on_key)
        .build(&k, layer);
}

fn mark(k: &Kit) -> El {
    let danger = k.ext::<Colors>().destructive;
    row()
        .size(40.0, 40.0)
        .center()
        .radius(20.0)
        .fill(danger.alpha(0.12))
        .child(
            text("!")
                .font(TextStyle::new(20.0, 700.0).lh(24.0))
                .color(danger),
        )
        .a11y_hidden()
}

fn title(k: &Kit) -> El {
    text(TITLE)
        .font(TextStyle::new(16.0, 600.0).lh(24.0))
        .color(k.c.text_base)
}

fn diff(s: &Shell, diff: &Diff, height: f32, cx: &mut Cx<Shell>, k: &Kit) -> El {
    let body = match diff {
        Diff::Shown(texts) => {
            let spec = DiffSpec {
                key: "read-changes-diff",
                files: std::slice::from_ref(texts),
            };
            (s.services().diff)(s, &spec, cx)
        }
        _ => text("Loading...").font(k.ty.ui).color(k.c.text_muted),
    };
    col()
        .key("read-changes-scroll")
        .w_full()
        .max_h(height)
        .padding(12.0)
        .radius(k.radius.md)
        .border(1.0, k.c.border_base)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(body)
}

fn button(which: Answer, marked: bool, k: &Kit) -> El {
    let (button, key) = match which {
        Answer::Preview => (widgets::secondary("Preview diff"), "read-changes-preview"),
        Answer::Later => (widgets::secondary("Decide later"), "read-changes-later"),
        Answer::Load => (widgets::secondary("Load changes"), "read-changes-load"),
        Answer::Overwrite => (widgets::danger(k, "Overwrite"), "read-changes-overwrite"),
    };
    let button = button
        .on_press(move |s: &mut Shell, tx: &mut Tx| answer(s, which, tx))
        .build(k)
        .key(key)
        .grow(1.0)
        .no_focus_ring();
    match marked {
        true => button.outline(2.0, 0.0, k.c.border_focus),
        false => button,
    }
}
