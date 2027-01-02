//! The headings of the open page: the Outline tab, and which of them the
//! person is at.

use std::cell::Cell;
use std::rc::Rc;

use cerbruno_shell::{Badge, Event, Heading, Mode, Shell, Tab, icons, message, widgets};
use rune::text::Affinity;
use rune::{Color, Current, Cx, El, ScrollSource, TextStyle, Tx, col, row, text};
use rune_kit::{Kit, KitCx};

use crate::{Read, preview, syntax};

pub const TAB: Tab = Tab {
    id: "outline",
    title: "Outline",
    icon: &icons::LIST_TREE,
    order: 3,
    badge: |_| None::<Badge>,
    view: panel,
};

/// The text field of Write mode and what it scrolls in.
const FIELD: &str = "write-field";
/// More than this above the text is no padding of the editor.
const PADDING: f32 = 40.0;

fn write_page(uuid: &str) -> String {
    format!("write-page-{uuid}")
}

#[derive(Default)]
pub struct Outline {
    /// The heading a click went to: it stays the current one until the person
    /// scrolls or types.
    held: Option<usize>,
    /// How far down that click scrolls Write mode, and whether it is there.
    landing: Option<(f32, bool)>,
    /// The page of Write mode and how far it was scrolled, when the current
    /// heading was last looked for.
    seen: Option<(String, u64, f32)>,
}

impl Outline {
    pub fn let_go(&mut self) {
        self.held = None;
        self.landing = None;
    }

    /// Write mode is scrolled `down` now. Away from where the click went to
    /// means that the person scrolled.
    fn look_at_landing(&mut self, down: f32) {
        match &mut self.landing {
            Some((to, there)) if (*to - down).abs() < 1.0 => *there = true,
            Some((_, true)) => self.let_go(),
            _ => {}
        }
    }
}

pub fn on_event(s: &mut Shell, event: &Event, tx: &mut Tx) {
    match event {
        Event::Opened(_) | Event::DocChanged => {
            read_headings(s);
            release(s);
        }
        Event::ModeChanged(_) => {
            release(s);
            // Write mode looks by itself, once it is laid out.
            preview::find_heading(s);
        }
        Event::ScrollToHeading(index) => jump(s, *index, tx),
        _ => {}
    }
}

fn read_headings(s: &mut Shell) {
    let parsed = preview::parsed(s);
    let headings = parsed.iter().flat_map(|p| &p.headings);
    let headings = headings.map(|h| Heading {
        level: h.level,
        text: h.text.clone(),
        offset: h.offset,
    });
    s.facts_mut().outline = headings.collect();
    preview::find_heading(s);
}

fn release(s: &mut Shell) {
    let outline = &mut s.get_mut::<Read>().outline;
    outline.let_go();
    outline.seen = None;
}

/// The person is at this heading now. True when it changed.
pub fn set_current(s: &mut Shell, heading: Option<usize>) -> bool {
    let heading = s.get::<Read>().outline.held.or(heading);
    let changed = s.facts().heading != heading;
    s.facts_mut().heading = heading;
    changed
}

/// The person scrolled the page by hand.
pub fn scrolled(s: &mut Shell, source: ScrollSource) {
    if source == ScrollSource::Direct {
        s.get_mut::<Read>().outline.let_go();
    }
}

fn jump(s: &mut Shell, index: usize, tx: &mut Tx) {
    let Some(offset) = s.facts().outline.get(index).map(|h| h.offset) else {
        return;
    };
    s.get_mut::<Read>().outline.held = Some(index);
    s.facts_mut().heading = Some(index);
    match s.mode() {
        Mode::Read => preview::show_heading(s, offset, tx),
        Mode::Write => {
            if let Some(edit) = s.doc_edit() {
                edit.set_caret(offset);
            }
            tx.focus(FIELD, false);
            to_top(s, offset, tx);
        }
    }
}

/// Scroll the page of Write mode so that the line at `offset` is at its top.
fn to_top(s: &Shell, offset: usize, tx: &mut Tx) {
    let Some(page) = s.target().uuid().map(write_page) else {
        return;
    };
    let key = page.clone();
    tx.read_layout(page, move |_: &mut Shell, view, tx| {
        let Some([_, top, ..]) = view else { return };
        tx.text_caret_geometry(
            FIELD,
            offset,
            Affinity::Downstream,
            move |_: &mut Shell, line, tx| {
                let Some(line) = line else { return };
                tx.read_scroll_offset(key.clone(), move |s: &mut Shell, pos, tx| {
                    let Some(pos) = pos else { return };
                    let to = (pos.offset[1] + line.rect[1] - top).clamp(0.0, pos.max[1]);
                    s.get_mut::<Read>().outline.landing = Some((to, false));
                    tx.scroll_to_y(key, to);
                });
            },
        );
    });
}

/// Look where Write mode is scrolled to: nothing tells it.
pub fn tick(s: &mut Shell, tx: &mut Tx) {
    if s.mode() != Mode::Write || s.tab() != Some(TAB.id) {
        return;
    }
    let Some(doc) = s.doc() else { return };
    let (uuid, revision) = (doc.uuid().to_owned(), doc.revision());
    let page = write_page(&uuid);
    tx.read_layout(page.clone(), move |_: &mut Shell, view, tx| {
        tx.live_only();
        let Some([_, top, ..]) = view else { return };
        tx.read_scroll_offset(page, move |s: &mut Shell, pos, tx| {
            tx.live_only();
            // The answers come later than the questions: the person may be
            // reading by now.
            let Some(pos) = pos.filter(|_| s.mode() == Mode::Write) else {
                return;
            };
            let down = pos.offset[1];
            let seen = Some((uuid, revision, down));
            let outline = &mut s.get_mut::<Read>().outline;
            outline.look_at_landing(down);
            if outline.seen == seen {
                return;
            }
            outline.seen = seen;
            tx.text_caret_geometry(
                FIELD,
                0,
                Affinity::Downstream,
                move |s: &mut Shell, start, tx| {
                    tx.live_only();
                    if start.is_none() {
                        // It is not laid out yet: look again.
                        s.get_mut::<Read>().outline.seen = None;
                    }
                    // A heading at the very top of the text is below the padding.
                    let padding = start.map_or(0.0, |line| line.rect[1] + down - top);
                    find_in_write(s, top + padding.clamp(0.0, PADDING) + 4.0, tx);
                },
            );
        });
    });
}

/// The last heading at or above `edge`.
fn find_in_write(s: &Shell, edge: f32, tx: &mut Tx) {
    let found = Rc::new(Cell::new(None));
    let offsets: Vec<usize> = s.facts().outline.iter().map(|h| h.offset).collect();
    let last = offsets.len().saturating_sub(1);
    for (index, offset) in offsets.into_iter().enumerate() {
        let found = found.clone();
        tx.text_caret_geometry(
            FIELD,
            offset,
            Affinity::Downstream,
            move |s: &mut Shell, line, tx| {
                if line.is_some_and(|l| l.rect[1] <= edge) {
                    found.set(Some(index));
                }
                let is_late = s.mode() != Mode::Write;
                if index < last || is_late || !set_current(s, found.get()) {
                    tx.live_only();
                }
            },
        );
    }
}

fn panel(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let facts = s.facts();
    if facts.outline.is_empty() {
        return message(&k, "This page has no headings.", "");
    }
    let depths = syntax::depths(facts.outline.iter().map(|h| h.level));
    let items = facts.outline.iter().zip(depths).enumerate();
    col()
        .w_full()
        .py(8.0)
        .role("list")
        .label("Outline")
        .children(items.map(|(i, (heading, depth))| {
            let current = facts.heading == Some(i);
            item(i, &heading.text, depth, current, &k)
        }))
}

fn item(index: usize, heading: &str, depth: usize, current: bool, k: &Kit) -> El {
    let primary = k.c.bg_contrast;
    let font = k.ty.text_small;
    let depth = u16::try_from(depth).unwrap_or(u16::MAX);
    let line = row()
        .key(format!("read-outline-{index}"))
        .role("link")
        .label(heading.to_owned())
        .help(heading.to_owned())
        .w_full()
        .min_h(widgets::target(k, 0.0))
        .center_y()
        .py(4.0)
        .pr(8.0)
        .focusable(true)
        .hover_fill(k.c.layer_02)
        .border_sides(
            [0.0, 0.0, 0.0, 2.0],
            if current { primary } else { Color::TRANSPARENT },
        )
        .pl(9.6 + 14.4 * f32::from(depth))
        .on_press(move |s: &mut Shell, tx: &mut Tx| jump(s, index, tx))
        .child(
            text(heading.to_owned())
                .font(if current {
                    TextStyle {
                        weight: 600.0,
                        ..font
                    }
                } else {
                    font
                })
                .color(if current { primary } else { k.c.text_base })
                .truncate(),
        );
    match current {
        true => line.current(Current::True),
        false => line,
    }
}
