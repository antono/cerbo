//! Reading mode: the open page, rendered.

use std::ops::Range;
use std::rc::Rc;

use cerbruno_shell::{Colors, DocState, Event, MarkdownSpec, Mode, Shell, Target, Viewer, widgets};
use rune::{
    Cx, El, Key, KeyEvent, PhysicalKeyCode, ScrollGlide, ScrollPos, ScrollSpec, Tx, col, row, text,
};
use rune_kit::{Button, ButtonVariant, Kit, KitCx};

use crate::look::{PAGE, look};
use crate::markdown::document;
use crate::syntax::Parsed;
use crate::{Read, changes, known, outline};

pub const VIEWER: Viewer = Viewer {
    id: "read",
    fits: |s, target| (s.doc_for(target).is_some() && s.mode() == Mode::Read).then_some(10),
    view,
    header: None,
    tabs: &["attachments", "links", "outline", "agent", "history"],
};

/// As wide as the page of Write mode.
pub const WIDTH: f32 = 720.0;
const TEXT: &str = "read-text";
/// The most lines one sees of the reason why the page is not saved. The half
/// one shows that there is more to scroll to.
const REASON_LINES: f32 = 4.5;
/// How far `j` and `k` go.
const LINE: f32 = 100.0;

fn page_key(uuid: &str) -> String {
    format!("read-page-{uuid}")
}

fn view(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let Some(doc) = s.doc() else {
        return col();
    };
    let spec = MarkdownSpec {
        key: TEXT,
        text: doc.text(),
        from: Some(doc.uuid()),
        tasks: true,
    };
    let width = cx.layout_size("read-column").map(|[width, _]| width);
    // Coming back from Write mode the page is most likely as wide as before.
    // Without that it would be laid out twice.
    let last = &s.get::<Read>().width;
    let width = width.unwrap_or(last.get());
    last.set(width);
    let (markdown, _) = document(s, &spec, &look(&k, PAGE), Some(width), &k);
    let markdown =
        markdown
            .windowed(true)
            .on_visible_blocks(|s: &mut Shell, blocks: Range<usize>| {
                s.get_mut::<Read>().top = blocks.start;
                find_heading(s)
            });
    col().w_full().h_full().children(notice(s, &k)).child(
        col()
            // A key per page, so each opens at its top.
            .key(page_key(doc.uuid()))
            .role("document")
            .label(s.objects().label(doc.uuid()).to_owned())
            .fill(k.ext::<Colors>().editor)
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .on_scroll_offset_state(|s: &mut Shell, pos: ScrollPos, tx: &mut Tx| {
                tx.live_only();
                outline::scrolled(s, pos.source);
            })
            // Links, buttons, boxes and table headers take their presses
            // themselves, so only the text and what is around it comes here.
            .on_double_press(|s: &mut Shell, tx: &mut Tx| s.set_mode(Mode::Write, tx))
            .child(
                col()
                    .w_full()
                    .center()
                    .px(widgets::page_side(s, &k))
                    .pt(32.0)
                    .pb(80.0)
                    .child(
                        col()
                            .key("read-column")
                            .w_full()
                            .max_w(WIDTH)
                            .child(markdown.build(&k)),
                    ),
            ),
    )
}

/// What keeps the page from being saved, and the ways out.
fn notice(s: &Shell, k: &Kit) -> Option<El> {
    let button = |key: &str, label: &str, act: fn(&mut Shell, &mut Tx)| {
        Button::new(label)
            .variant(ButtonVariant::Ghost)
            .on_press(act)
            .build(k)
            .key(key.to_owned())
    };
    let (what, buttons) = match s.doc()?.state() {
        // The dialog asks the same.
        DocState::ChangedOutside if changes::is_open(s) => return None,
        DocState::ChangedOutside => (
            "This page changed elsewhere. Your text is not saved.".to_owned(),
            vec![
                button(
                    "read-load-theirs",
                    "Load the other version",
                    Shell::doc_take_theirs,
                ),
                button("read-keep-mine", "Keep mine", Shell::doc_keep_mine),
            ],
        ),
        DocState::Failed(_) if is_deleted(s) => (
            "This page was deleted. Your text is not saved.".to_owned(),
            vec![
                // There it can be restored.
                button("read-edit", "Back to editing", |s, tx| {
                    s.set_mode(Mode::Write, tx);
                }),
                button("read-discard", "Discard changes", discard),
            ],
        ),
        DocState::Failed(why) => (
            format!("Not saved: {why}"),
            vec![
                button("read-retry", "Try again", Shell::doc_retry),
                button("read-discard", "Discard changes", discard),
            ],
        ),
        _ => return None,
    };
    let font = k.ty.text_small;
    let what = text(what).font(font).color(k.c.text_base);
    // An error with a long path in it leaves room for the page.
    let what = col()
        .key("read-notice-reason")
        .max_h(font.line_height * REASON_LINES)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(what.wrap_anywhere().w_full());
    Some(
        row()
            .key("read-notice")
            .w_full()
            .px(16.0)
            .py(8.0)
            .gap(8.0)
            .center_y()
            // In a narrow page the buttons go below the words. How long those
            // are does not count, or they would push the buttons out.
            .flex_wrap()
            .fill(k.c.layer_03)
            .child(what.grow(1.0).flex_basis(200.0).min_w(0.0))
            .children(buttons),
    )
}

/// Whether the open page is not in the vault any more.
fn is_deleted(s: &Shell) -> bool {
    s.doc()
        .is_some_and(|d| s.objects().entry(d.uuid()).is_none())
}

fn discard(s: &mut Shell, tx: &mut Tx) {
    let deleted = is_deleted(s);
    s.doc_discard(tx);
    if deleted {
        // Nothing holds back any more whoever leaves deleted pages.
        s.reload_objects();
    }
}

/// Tick or clear the task whose `[` is at `at`, and save at once.
pub fn toggle(s: &mut Shell, at: usize, done: bool, tx: &mut Tx) {
    if tx.press_point().is_some_and(|p| p.w > 1.5 * PAGE) {
        // The kit takes a press on the whole line for one on its box.
        return;
    }
    let mark = at + 1..at + 2;
    let is_task = s
        .doc()
        .is_some_and(|d| d.text().get(mark.clone()).is_some());
    if is_task {
        s.doc_replace(mark, if done { "x" } else { " " }, tx);
        s.after_flush(|_, _| {}, tx);
    }
}

/// Which heading the top of the view is under.
pub fn find_heading(s: &mut Shell) -> bool {
    if s.mode() != Mode::Read {
        return false;
    }
    let Some(parsed) = parsed(s) else {
        return false;
    };
    let top = s.get::<Read>().top;
    let heading = parsed.headings.iter().rposition(|h| h.block <= top);
    outline::set_current(s, heading)
}

/// Bring the heading that starts at `offset` to the top.
pub fn show_heading(s: &mut Shell, offset: usize, tx: &mut Tx) {
    let (Some(page), Some(parsed)) = (s.target().uuid().map(page_key), parsed(s)) else {
        return;
    };
    let heading = parsed.headings.iter().find(|h| h.offset == offset);
    if let Some(heading) = heading {
        let key = parsed.blocks[heading.block].key();
        tx.hold_key_at(page, key, 0.0);
    }
}

/// `#section-137`: to the heading of that name on the open page.
pub fn show_anchor(s: &mut Shell, anchor: &str, tx: &mut Tx) {
    let Some(parsed) = parsed(s) else { return };
    if let Some(index) = parsed.heading_at(anchor) {
        s.emit(Event::ScrollToHeading(index), tx);
    }
}

/// The open page as it was read last.
pub fn parsed(s: &mut Shell) -> Option<Rc<Parsed>> {
    let text = s.doc()?.text().to_owned();
    Some(s.get_mut::<Read>().texts.get_mut().read(TEXT, &text))
}

fn fetch_pictures(s: &mut Shell) {
    if s.mode() == Mode::Read
        && let Some(parsed) = parsed(s)
    {
        known::fetch_pictures(s, &parsed.pictures);
    }
}

pub fn on_event(s: &mut Shell, event: &Event, tx: &mut Tx) {
    match event {
        Event::Opened(_) | Event::ModeChanged(_) => {
            s.get_mut::<Read>().forget_orders(TEXT);
            s.get_mut::<Read>().top = 0;
            fetch_pictures(s);
        }
        // The block at the top stays there when text came or went above it.
        Event::DocChanged if s.mode() == Mode::Read => {
            let read = s.get_mut::<Read>();
            let top = read.top;
            let block = read
                .texts
                .get_mut()
                .get(TEXT)
                .and_then(|p| p.blocks.get(top));
            if let Some(key) = block.filter(|_| top > 0).map(|b| b.key()) {
                tx.keep_on_screen(format!("{TEXT}/vblocks/{key}"));
            }
            fetch_pictures(s);
        }
        _ => {}
    }
}

/// Go to the heading that a link to the page named. Once the outline is known.
pub fn go_to_place(s: &mut Shell, event: &Event, tx: &mut Tx) {
    if let Event::Opened(Target::Object { at: Some(at), .. }) = event {
        show_anchor(s, at, tx);
    }
}

/// `j`, `k` and the arrows, on whatever layout.
pub fn on_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let mods = ev.mods;
    let shown = s.mode() == Mode::Read && s.doc_for(s.target()).is_some();
    if !shown || mods.ctrl || mods.cmd || mods.alt || mods.shift {
        return false;
    }
    let by = match (tx.physical_key(), &ev.key) {
        (Some(PhysicalKeyCode::KeyJ), _) | (_, Key::Down) => LINE,
        (Some(PhysicalKeyCode::KeyK), _) | (_, Key::Up) => -LINE,
        (None, Key::Text(typed)) if typed == "j" => LINE,
        (None, Key::Text(typed)) if typed == "k" => -LINE,
        _ => return false,
    };
    let Some(page) = s.target().uuid().map(page_key) else {
        return false;
    };
    s.get_mut::<Read>().outline.let_go();
    tx.read_scroll_offset(page.clone(), move |_: &mut Shell, pos, tx| {
        let Some(pos) = pos else { return };
        // A second press goes on from where the first one leads.
        let from = pos.target.unwrap_or(pos.offset)[1];
        let to = (from + by).clamp(0.0, pos.max[1]);
        tx.scroll_to_glide(page, 0.0, to, ScrollGlide::new().pre_jump(false));
    });
    true
}
