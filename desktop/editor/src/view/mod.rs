//! Markdown in a `GtkSourceView` that shows it as it will read.
//!
//! The buffer holds exactly the text of the file. What is shown is tags
//! (sizes, hidden marks) and widgets laid over the text (pictures, tables,
//! boxes), so saving, undo and copying need no translation. After a change the
//! text is read again as a whole, a few milliseconds for 137 KB, but only
//! lines that must look different get new tags: those cost GTK a new layout.

mod blocks;
mod caret;
mod doc;
mod holder;
mod keys;
mod looks;
mod scroll;
mod text;

pub use doc::Doc;

use crate::text::edit::{Edit, middle};
use adw::prelude::*;
use blocks::Blocks;
use cerbo_ui_markdown::{
    Context, Enlarge, LinkTarget, Live, Look, OverlayKind, Overlays, ViewEvent, code_spans, highlight, highlighted,
};
use gtk::{gdk, gio, glib, pango};
use looks::Tags;
use sourceview5::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ops::Range;
use std::rc::{Rc, Weak};
use std::time::Instant;
use text::{Marks, Owner, WriteText};

/// The platform's text size in pixels, 11 pt.
const NORMAL_EM: f64 = 44.0 / 3.0;
/// Lines around the visible ones that get the colours of code.
const AHEAD: usize = 60;
/// Code up to this length is coloured at once while it is edited.
const SMALL_CODE: usize = 4096;

/// What the person did, or what the text needs.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The text changed; `typed` by the person's keys.
    Text {
        typed: bool,
    },
    /// The caret or the selection moved.
    Caret,
    Link(LinkTarget),
    Enlarge(Enlarge),
    /// A picture of an object the lists do not have.
    UnknownObject(String),
    /// The clipboard may hold files or a picture.
    Paste,
    /// Escape, with nothing else to close.
    Leave,
    Focus(bool),
    Scrolled,
}

/// How long the last keys took until their frame was painted, and what the
/// styling took of it, in microseconds.
#[derive(Default)]
pub struct Times {
    pub keys: Vec<u64>,
    pub refresh: Vec<u64>,
    /// How often the vault's lists were read.
    pub lists: usize,
}

type OnKey = Box<dyn Fn(gdk::Key, gdk::ModifierType) -> bool>;

pub struct Inner {
    me: Weak<Inner>,
    text: WriteText,
    scroller: gtk::ScrolledWindow,
    tags: Tags,
    doc: RefCell<Rc<Doc>>,
    context: RefCell<Rc<Context>>,
    /// The ids that a link may name; `None` until the lists were read.
    known: RefCell<Option<Rc<HashSet<String>>>>,
    overlays: Overlays,
    blocks: Blocks,
    marks: RefCell<Rc<Marks>>,
    /// What gets a card or bars behind it: the range, and 0 for a card or the
    /// depth of a quote.
    behind: RefCell<Vec<(Range<usize>, u8)>>,
    /// The selection that decides which marks are shown.
    revealed: RefCell<Range<usize>>,
    /// The pointer is pressed: the text must not move under it.
    held: Cell<bool>,
    composing: Cell<bool>,
    /// The change being made does not come from the person's keys.
    quiet: Cell<bool>,
    /// Lines with colours for code.
    coloured: RefCell<Range<usize>>,
    scheduled: Cell<bool>,
    asked: RefCell<HashSet<(bool, String, String)>>,
    em: Cell<f64>,
    drop_at: Cell<Option<usize>>,
    /// What the find bar found, and which one is selected.
    found: RefCell<(Vec<Range<usize>>, Option<usize>)>,
    found_tags: [gtk::TextTag; 2],
    scroll: scroll::Scroll,
    on_key: RefCell<Option<OnKey>>,
    on: Box<dyn Fn(Event)>,
    key_at: Cell<Option<Instant>>,
    pub times: RefCell<Times>,
}

/// The write view. Clones are the same view.
#[derive(Clone)]
pub struct Editor(Rc<Inner>);

impl Editor {
    pub fn new(on: impl Fn(Event) + 'static) -> Self {
        let text = WriteText::new("page-editor-input");
        text.add_css_class("editor-text");
        text.set_show_line_numbers(false);
        // GTK 4.24 aborts when the pointer is in the space below the text of a
        // line that hides some: `gtk_text_layout_get_iter_at_position` counts
        // the hidden bytes too, and runs into the next line. So every space
        // is above a line (`fit`). The last line has some below, but nothing
        // invisible (`Tags::in_line`).
        text.set_has_tooltip(true);
        text.update_property(&[gtk::accessible::Property::Label("Page text")]);
        // GtkSourceView has entries of its own there.
        let menu = gio::Menu::new();
        if let Some(own) = text.extra_menu() {
            menu.append_section(None, &own);
        }
        menu.append_section(None, &cerbo_ui::chat_menu());
        text.set_extra_menu(Some(&menu));
        let scroller = gtk::ScrolledWindow::builder()
            .name("page-editor-scroller")
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&text)
            .hexpand(true)
            .vexpand(true)
            .build();
        let tags = Tags::new();
        let found_tags = [0.25, 0.6].map(|alpha| tags.found(alpha));
        let context = Rc::new(Context::default());
        let doc = Doc::new(&tags, "", &context);
        text.set_buffer(Some(&doc.buffer));
        let me = Rc::new_cyclic(|weak: &Weak<Inner>| {
            let me = weak.clone();
            let weak = weak.clone();
            Inner {
                me,
                text,
                scroller,
                tags,
                doc: RefCell::new(doc),
                context: RefCell::new(context),
                known: RefCell::default(),
                overlays: Overlays::new(move |event| {
                    let Some(me) = weak.upgrade() else { return };
                    match event {
                        ViewEvent::Link(target) => (me.on)(Event::Link(target)),
                        ViewEvent::Enlarge(what) => (me.on)(Event::Enlarge(what)),
                        ViewEvent::UnknownObject(uuid) => (me.on)(Event::UnknownObject(uuid)),
                        _ => {}
                    }
                }),
                blocks: Blocks::default(),
                marks: RefCell::default(),
                behind: RefCell::default(),
                revealed: RefCell::new(0..0),
                held: Cell::new(false),
                composing: Cell::new(false),
                quiet: Cell::new(false),
                coloured: RefCell::new(0..0),
                scheduled: Cell::new(false),
                asked: RefCell::default(),
                em: Cell::new(0.0),
                drop_at: Cell::new(None),
                found: RefCell::default(),
                found_tags,
                scroll: Default::default(),
                on_key: RefCell::default(),
                on: Box::new(on),
                key_at: Cell::new(None),
                times: RefCell::default(),
            }
        });
        let owner: Rc<dyn Owner> = me.clone();
        me.text.set_owner(Rc::downgrade(&owner));
        me.watch(&me.doc.borrow());
        me.connect();
        Self(me)
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.0.scroller.upcast_ref()
    }

    pub fn text_view(&self) -> &gtk::TextView {
        self.0.text.upcast_ref()
    }

    pub fn doc(&self) -> Rc<Doc> {
        self.0.doc.borrow().clone()
    }

    pub fn text(&self) -> Rc<str> {
        self.doc().text()
    }

    /// A page's text, to be shown with [`Self::show`] now or later.
    pub fn make(&self, text: &str) -> Rc<Doc> {
        let doc = Doc::new(&self.0.tags, text, &self.0.context.borrow());
        self.0.watch(&doc);
        doc
    }

    pub fn show(&self, doc: &Rc<Doc>) {
        let me = &self.0;
        me.scroll.stop();
        me.blocks.clear();
        me.coloured.replace(0..0);
        me.held.set(false);
        doc.set_context(&me.context.borrow());
        me.doc.replace(doc.clone());
        // Styled before the view lays it out.
        me.text.set_buffer(None::<&gtk::TextBuffer>);
        me.refresh();
        me.text.set_buffer(Some(&doc.buffer));
        me.text.set_editable(doc.exact);
        me.schedule();
    }

    /// What the vault knows changed. `known` are the ids of all its objects.
    pub fn set_context(&self, context: Rc<Context>, known: Option<Rc<HashSet<String>>>) {
        let same = **self.0.context.borrow() == *context && *self.0.known.borrow() == known;
        if same {
            return;
        }
        self.0.context.replace(context.clone());
        self.0.known.replace(known);
        self.0.doc.borrow().set_context(&context);
        // A table shows links and annotations of its own.
        self.0.blocks.clear();
        self.0.schedule();
    }

    /// The first look at the keys, before the text gets them.
    pub fn on_key(&self, f: impl Fn(gdk::Key, gdk::ModifierType) -> bool + 'static) {
        self.0.on_key.replace(Some(Box::new(f)));
    }

    /// Colours changed.
    pub fn recolour(&self) {
        self.0.asked.borrow_mut().clear();
        self.0.tags.renew(self.0.text.left_margin(), self.0.factor());
        self.0.schedule();
    }

    /// The interface zoom or the size changed.
    pub fn resize(&self) {
        self.0.fit();
    }

    /// One change of the person's, one step to undo.
    pub fn apply(&self, edit: &Edit) {
        self.0.apply(edit);
    }

    /// Take a text from outside: only the part that differs, not to be undone.
    pub fn replace_outside(&self, doc: &Rc<Doc>, text: &str) {
        let Some((range, new)) = middle(&doc.text(), text) else { return };
        self.0.quiet.set(true);
        let mut from = doc.iter_at(range.start);
        let mut to = doc.iter_at(range.end);
        doc.buffer.begin_irreversible_action();
        doc.buffer.delete(&mut from, &mut to);
        doc.buffer.insert(&mut from, &new);
        doc.buffer.end_irreversible_action();
        self.0.schedule();
    }

    /// Mark what the find bar found.
    pub fn set_found(&self, found: Vec<Range<usize>>, current: Option<usize>) {
        if *self.0.found.borrow() == (Vec::new(), None) && found.is_empty() {
            return;
        }
        self.0.found.replace((found, current));
        self.0.mark_found(&self.doc());
    }

    /// Select a range and bring it into sight.
    pub fn select(&self, range: Range<usize>) {
        self.0.scroll.stop();
        self.doc().select(range);
        self.0.refresh();
        self.show_caret();
    }

    /// Whether the person may type now.
    pub fn set_editable(&self, editable: bool) {
        self.0.text.set_editable(editable && self.doc().exact);
    }

    /// Style and tell now instead of before the next frame.
    pub fn refresh(&self) {
        self.0.refresh();
    }

    /// Where a drop at this place of the view would go.
    pub fn byte_at(&self, x: f64, y: f64) -> usize {
        self.0.doc.borrow().byte_of(&self.0.iter_near(x, y))
    }

    pub fn show_drop(&self, at: Option<usize>) {
        if self.0.drop_at.replace(at) != at {
            self.0.text.queue_draw();
        }
    }

    /// The rectangle of a byte, in coordinates of [`Self::text_view`].
    pub fn rect_of(&self, byte: usize) -> gdk::Rectangle {
        self.0.rect_of(byte)
    }

    pub fn times(&self) -> std::cell::RefMut<'_, Times> {
        self.0.times.borrow_mut()
    }

    /// The text without what is hidden, for tests.
    pub fn shown_text(&self) -> String {
        let buffer = self.0.doc.borrow().buffer.clone();
        let mut at = buffer.end_iter();
        at.set_line_offset(0);
        let mut shown: String = buffer.text(&buffer.start_iter(), &at, false).into();
        while !at.is_end() {
            if !self.0.tags.hides(&at) {
                shown.push(at.char());
            }
            at.forward_char();
        }
        shown
    }

    /// The names of the looks at a byte, for tests.
    pub fn looks_at(&self, byte: usize) -> Vec<String> {
        let me = &self.0;
        let wanted = me.decorations(&me.doc.borrow().live());
        wanted.into_iter().filter(|(r, _)| r.contains(&byte)).map(|(_, l)| format!("{l:?}")).collect()
    }
}

impl Inner {
    fn watch(self: &Rc<Self>, doc: &Rc<Doc>) {
        let weak = Rc::downgrade(self);
        let mine = Rc::downgrade(doc);
        let is_shown = move |me: &Rc<Inner>| mine.upgrade().is_some_and(|d| Rc::ptr_eq(&d, &me.doc.borrow()));
        let (w, shown) = (weak.clone(), is_shown.clone());
        doc.buffer.connect_changed(move |_| {
            let Some(me) = w.upgrade().filter(|me| shown(me)) else { return };
            me.schedule();
        });
        let (w, shown) = (weak.clone(), is_shown.clone());
        doc.buffer.connect_mark_set(move |buffer, _, mark| {
            let Some(me) = w.upgrade().filter(|me| shown(me)) else { return };
            if *mark == buffer.get_insert() || *mark == buffer.selection_bound() {
                me.schedule();
            }
        });
        for signal in ["undo", "redo"] {
            let (w, shown) = (weak.clone(), is_shown.clone());
            doc.buffer.connect_local(signal, false, move |_| {
                let me = w.upgrade().filter(|me| shown(me))?;
                me.quiet.set(true);
                None
            });
        }
    }

    fn apply(self: &Rc<Self>, edit: &Edit) {
        let doc = self.doc.borrow().clone();
        doc.live();
        let places: Vec<_> = edit
            .changes
            .iter()
            .map(|(range, new)| {
                let mark = |b| doc.buffer.create_mark(None, &doc.iter_at(b), true);
                (mark(range.start), mark(range.end), new)
            })
            .collect();
        self.quiet.set(true);
        doc.buffer.begin_user_action();
        // From the end, so that two at one place keep their order.
        for (from, to, new) in places.iter().rev() {
            let (mut a, mut b) = (doc.buffer.iter_at_mark(from), doc.buffer.iter_at_mark(to));
            if a != b {
                doc.buffer.delete(&mut a, &mut b);
            }
            if !new.is_empty() {
                doc.buffer.insert(&mut a, new);
            }
        }
        doc.buffer.end_user_action();
        for (from, to, _) in &places {
            doc.buffer.delete_mark(from);
            doc.buffer.delete_mark(to);
        }
        doc.select(edit.select.clone());
        self.refresh();
        self.text.scroll_mark_onscreen(&doc.buffer.get_insert());
    }

    fn factor(&self) -> f64 {
        if self.em.get() > 0.0 { self.em.get() / NORMAL_EM } else { 1.0 }
    }

    /// Measure the text size and the column again.
    fn fit(self: &Rc<Self>) {
        let context = self.text.pango_context();
        let Some(font) = context.font_description() else { return };
        let size = font.size() as f64 / pango::SCALE as f64;
        let em = if font.is_size_absolute() { size } else { size * 4.0 / 3.0 };
        let width = self.text.width();
        if em <= 0.0 || width <= 1 {
            return;
        }
        let zoomed = self.em.replace(em) != em;
        let factor = self.factor();
        let narrow = f64::from(width) < 600.0 * factor;
        let px = |n: f64| (n * factor).round() as i32;
        let side = px(if narrow { 18.0 } else { 48.0 });
        if self.text.left_margin() != side || zoomed {
            self.text.set_left_margin(side);
            self.text.set_right_margin(side);
            self.text.set_pixels_above_lines(self.plain());
            self.text.set_pixels_inside_wrap(self.plain());
            self.text.set_top_margin(px(if narrow { 18.0 } else { 36.0 }));
            self.text.set_bottom_margin(px(80.0));
            self.tags.renew(side, factor);
        }
        if self.overlays.set_room(width - 2 * side, (factor * 100.0).round() / 100.0) {
            self.blocks.forget_sizes();
        }
        self.schedule();
        self.text.queue_resize();
    }

    /// Style before the next frame: GDK paints at `HIGH_IDLE + 20`.
    fn schedule(self: &Rc<Self>) {
        if self.scheduled.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
            if let Some(me) = weak.upgrade()
                && me.scheduled.get()
            {
                me.refresh();
            }
            glib::ControlFlow::Break
        });
    }

    fn visible_lines(&self) -> Range<usize> {
        let r = self.text.visible_rect();
        let line = |y| self.text.line_at_y(y).0.line() as usize;
        line(r.y())..line(r.y() + r.height()) + 1
    }

    /// Bring the tags in line with the text and the caret, and tell what
    /// changed.
    fn refresh(self: &Rc<Self>) {
        self.scheduled.set(false);
        // An input method keeps its unfinished text in the view: wait for it.
        if self.composing.get() {
            return;
        }
        let begun = Instant::now();
        let doc = self.doc.borrow().clone();
        let changed = doc.is_stale();
        let live = doc.live();
        let selection = doc.selection();
        if !self.held.get() || changed {
            self.revealed.replace(selection.clone());
        }
        self.style(&doc, &live);
        let mut times = self.times.borrow_mut();
        if times.refresh.len() < 10_000 {
            times.refresh.push(begun.elapsed().as_micros() as u64);
        }
        drop(times);
        self.text.queue_draw();
        let typed = !self.quiet.replace(false);
        if doc.is_news() {
            (self.on)(Event::Text { typed });
        }
        (self.on)(Event::Caret);
    }

    /// Everything the text wears for the selection as it is now.
    fn decorations(&self, live: &Live) -> Vec<(Range<usize>, Look)> {
        let selection = self.revealed.borrow().clone();
        let all = 0..live.text().len() + 1;
        let mut wanted = live.decorations(&selection, &all);
        if let Some(known) = &*self.known.borrow() {
            let broken: HashSet<usize> = live
                .links
                .iter()
                .filter(|l| matches!(&l.target, LinkTarget::Object { uuid, .. } if !known.contains(uuid)))
                .map(|l| l.range.start)
                .collect();
            for (range, look) in &mut wanted {
                if *look == Look::Link && broken.contains(&range.start) {
                    *look = Look::BrokenLink;
                }
            }
        }
        for o in live.overlays(&selection, &all) {
            if matches!(o.what, OverlayKind::Task(_)) {
                // Wide enough for the box that lies over it.
                wanted.push((o.range.clone(), Look::Table));
            }
        }
        wanted.extend(self.blocks.rooms(live, &selection, self));
        self.colours(live, &mut wanted);
        wanted
    }

    fn style(self: &Rc<Self>, doc: &Rc<Doc>, live: &Rc<Live>) {
        let wanted = self.decorations(live);
        self.behind.replace(
            wanted
                .iter()
                .filter_map(|(range, look)| match look {
                    Look::CodeBlock => Some((range.clone(), 0)),
                    Look::Quote(depth) => Some((range.clone(), *depth)),
                    _ => None,
                })
                .collect(),
        );
        let looks = live.looks(wanted);
        let mut applied = doc.applied.borrow_mut();
        debug_assert_eq!(applied.len(), live.lines.len(), "a text buffer counts lines in another way");
        let buffer = &doc.buffer;
        for (line, hash) in looks.hashes.iter().enumerate() {
            if applied[line] == *hash {
                continue;
            }
            let Some(start) = buffer.iter_at_line(line as i32) else { break };
            let mut end = start;
            if !end.forward_line() {
                end = buffer.end_iter();
            }
            let last = line + 1 == live.lines.len();
            // Slow on a page as a whole, so not for lines that have none.
            if applied[line] != 0 {
                buffer.remove_all_tags(&start, &end);
            }
            let length = live.lines.get(line + 1).copied().unwrap_or(live.text().len()) - live.lines[line];
            for piece in looks.line(line) {
                let at = |index: u32| {
                    if index as usize >= length {
                        return end;
                    }
                    let mut iter = start;
                    iter.set_line_index(index as i32);
                    iter
                };
                buffer.apply_tag(&self.tags.in_line(piece.look, last), &at(piece.start), &at(piece.end));
            }
            applied[line] = *hash;
        }
        drop(applied);
        if !self.found.borrow().0.is_empty() {
            self.mark_found(doc);
        }
    }

    /// Lay the marks of the find bar over everything else.
    fn mark_found(&self, doc: &Rc<Doc>) {
        let (buffer, length) = (&doc.buffer, doc.text().len());
        for tag in &self.found_tags {
            buffer.remove_tag(tag, &buffer.start_iter(), &buffer.end_iter());
        }
        let (found, current) = &*self.found.borrow();
        for (n, range) in found.iter().enumerate().filter(|(_, r)| r.end <= length) {
            let tag = &self.found_tags[usize::from(*current == Some(n))];
            buffer.apply_tag(tag, &doc.iter_at(range.start), &doc.iter_at(range.end));
        }
    }

    /// The colours of code near the visible lines, as far as they are known;
    /// the rest is asked for.
    fn colours(&self, live: &Live, wanted: &mut Vec<(Range<usize>, Look)>) {
        let dark = adw::StyleManager::default().is_dark();
        let visible = self.visible_lines();
        let near = visible.start.saturating_sub(AHEAD)..visible.end + AHEAD;
        self.coloured.replace(near.clone());
        for code in live.codes.iter().filter(|c| !c.lang.is_empty() && !c.body.is_empty()) {
            let (first, last) = (live.line_of(code.body.start), live.line_of(code.body.end));
            if last < near.start || first > near.end {
                continue;
            }
            let text = &live.text()[code.body.clone()];
            let spans = match highlighted(text, &code.lang, dark) {
                Some(spans) => spans,
                None => {
                    self.ask_colours(text, &code.lang, dark);
                    // The languages are loaded: no flicker while one types.
                    let quick = text.len() <= SMALL_CODE && self.blocks.languages.get();
                    if !quick {
                        continue;
                    }
                    Rc::new(code_spans(text, &code.lang, dark))
                }
            };
            for span in spans.iter() {
                let range = code.body.start + span.range.start..code.body.start + span.range.end;
                if span.bold {
                    wanted.push((range.clone(), Look::Bold));
                }
                wanted.push((range, Look::Color(span.color)));
            }
        }
    }

    fn ask_colours(&self, text: &str, lang: &str, dark: bool) {
        let key = (dark, lang.to_string(), text.to_string());
        if !self.asked.borrow_mut().insert(key.clone()) {
            return;
        }
        let me = self.me.clone();
        glib::spawn_future_local(async move {
            highlight(key.2.clone(), key.1.clone(), dark).await;
            let Some(me) = me.upgrade() else { return };
            me.asked.borrow_mut().remove(&key);
            me.blocks.languages.set(true);
            me.schedule();
        });
    }

    fn rect_of(&self, byte: usize) -> gdk::Rectangle {
        let at = self.doc.borrow().iter_at(byte);
        // `iter_location` gives a wrong x behind hidden text (GTK 4.24).
        let r = self.text.cursor_locations(Some(&at)).0;
        let (x, y) = self.text.buffer_to_window_coords(gtk::TextWindowType::Widget, r.x(), r.y());
        gdk::Rectangle::new(x, y, r.width().max(1), r.height())
    }

    /// The place in the text nearest to a point of the view.
    fn iter_near(&self, x: f64, y: f64) -> gtk::TextIter {
        let (x, y) = self.text.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        self.text.iter_at_location(x, y).unwrap_or_else(|| {
            let (mut line, _) = self.text.line_at_y(y);
            if x > self.text.left_margin() && !line.ends_line() {
                line.forward_to_line_end();
            }
            line
        })
    }

    /// The byte under a point, if there is text.
    fn byte_under(&self, x: f64, y: f64) -> Option<usize> {
        let (x, y) = self.text.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let at = self.text.iter_at_location(x, y)?;
        Some(self.doc.borrow().byte_of(&at))
    }

    /// The card and bars behind the visible lines, and the dots of its lists.
    fn draw_marks(&self, live: &Live, within: &Range<usize>, dots: &[Range<usize>]) {
        let doc = self.doc.borrow().clone();
        let zoom = self.factor();
        let px = |n: f64| (n * zoom).round() as i32;
        let left = self.text.left_margin();
        let span = |range: &Range<usize>| {
            let last = range.end.max(range.start + 1) - 1;
            let (top, _) = self.text.line_yrange(&doc.iter_at(range.start));
            let (y, height) = self.text.line_yrange(&doc.iter_at(last.min(live.text().len())));
            (top, y + height - top)
        };
        let mut marks = Marks { zoom, ..Default::default() };
        for (range, depth) in self.behind.borrow().iter() {
            if range.start > within.end || range.end < within.start {
                continue;
            }
            let (y, height) = span(range);
            if *depth == 0 {
                let width = self.text.width() - left - self.text.right_margin();
                marks.cards.push(gdk::Rectangle::new(left, y, width, height));
            }
            for n in 0..*depth {
                marks.bars.push(gdk::Rectangle::new(left + px(16.0 * n as f64), y, px(3.0), height));
            }
        }
        for dot in dots {
            let (a, b) = (doc.iter_at(dot.start), doc.iter_at(dot.end));
            let (a, b) = (self.text.cursor_locations(Some(&a)).0, self.text.cursor_locations(Some(&b)).0);
            let size = px(5.0).max(3);
            let x = a.x() + (b.x() - a.x() - size) / 2;
            marks.bullets.push(gdk::Rectangle::new(x, a.y() + (a.height() - size) / 2, size, size));
        }
        self.marks.replace(Rc::new(marks));
    }
}

impl Owner for Inner {
    fn resized(&self, _width: i32) {
        // Not while GTK gives the sizes out.
        let me = self.me.clone();
        glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
            if let Some(me) = me.upgrade() {
                me.fit();
            }
            glib::ControlFlow::Break
        });
    }

    fn before_paint(&self) {
        let Some(me) = self.me.upgrade() else { return };
        me.place();
    }

    fn marks(&self) -> Rc<Marks> {
        self.marks.borrow().clone()
    }

    fn drop_line(&self) -> Option<gdk::Rectangle> {
        let at = self.doc.borrow().iter_at(self.drop_at.get()?);
        let r = self.text.cursor_locations(Some(&at)).0;
        Some(gdk::Rectangle::new(r.x() - 1, r.y(), 2, r.height()))
    }

    fn move_caret(&self, step: gtk::MovementStep, count: i32, extend: bool) -> bool {
        self.me.upgrade().is_some_and(|me| me.step(step, count, extend))
    }

    fn delete(&self, kind: gtk::DeleteType, count: i32) -> bool {
        self.delete_words(kind, count)
    }

    fn copy(&self, cut: bool) -> bool {
        let doc = self.doc.borrow().clone();
        let range = doc.selection();
        if range.is_empty() {
            return true;
        }
        // The exact text, also of what is hidden in it.
        self.text.clipboard().set_text(&doc.text()[range]);
        if cut && self.text.is_editable() {
            self.quiet.set(true);
            doc.buffer.begin_user_action();
            doc.buffer.delete_selection(true, true);
            doc.buffer.end_user_action();
            self.text.scroll_mark_onscreen(&doc.buffer.get_insert());
        }
        true
    }

    fn paste(&self) -> bool {
        if !self.text.is_editable() {
            return true;
        }
        if cerbo_ui::clipboard::may_hold(&self.text.clipboard()) {
            (self.on)(Event::Paste);
            return true;
        }
        self.paste_text();
        true
    }
}

impl Editor {
    /// Paste the clipboard as plain text.
    pub fn paste_text(&self) {
        self.0.paste_text();
    }
}

impl Inner {
    fn paste_text(&self) {
        let me = self.me.clone();
        let (clipboard, doc) = (self.text.clipboard(), self.doc.borrow().clone());
        glib::spawn_future_local(async move {
            let Ok(Some(text)) = clipboard.read_text_future().await else { return };
            let Some(me) = me.upgrade().filter(|me| Rc::ptr_eq(&me.doc.borrow(), &doc)) else { return };
            let text = text.replace("\r\n", "\n").replace('\0', "");
            let at = doc.selection();
            let caret = at.start + text.len();
            me.apply(&Edit::one(at, text, caret));
        });
    }
}
