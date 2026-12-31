//! A rendered page: one read-only text view, so that text can be selected
//! across blocks, with widgets in the text for what text cannot show.
//!
//! The page is a list of [`Unit`]s. A new text replaces only the units that
//! differ. Widgets are made when the reader comes near them.

mod text;

use crate::context::Context;
use crate::doc::{self, Doc, Task};
use crate::outline::Heading;
use crate::unit::{self, Look, Slot, Unit, UnitLink};
use crate::widgets::*;
use adw::prelude::*;
use gtk::{gdk, gio, glib, pango};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};
use text::{Address, Owner, PageText};

/// Where the page is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewKind {
    /// Scrolls, in a column of readable width.
    Page,
    /// As high as its text, in something that scrolls: a canvas card.
    Card,
    /// As `Card`, for the agent's messages: no page stands behind them, so
    /// tasks cannot be ticked and Cerbo's own syntax stays text.
    Chat,
}

/// What is laid out before the first frame; the rest follows in slices.
const FIRST_SOURCE: usize = 12_000;
/// After a jump sizes may still change for this long.
const SETTLED: Duration = Duration::from_millis(700);
const SLICE: Duration = Duration::from_millis(8);
/// The platform's normal text size in pixels, which lengths are made for.
const NORMAL_EM: f64 = 44.0 / 3.0;

#[derive(Clone)]
pub struct MarkdownView(Rc<Inner>);

enum Shown {
    Task {
        check: gtk::CheckButton,
        task: Rc<Cell<(usize, bool)>>,
    },
    Code(CodeCard),
    Diagram(adw::Bin, String),
    /// Its headers sort only while it is kept.
    Table(TableGrid),
    Other,
}

struct Child {
    holder: Fit,
    shown: Shown,
}

/// A link under the pointer.
#[derive(Debug, Clone, PartialEq)]
enum Pointed {
    /// Its unit and its number there.
    Text((usize, usize)),
    Table(TableLink),
}

/// One unit that is in the buffer.
#[derive(Default)]
struct Row {
    /// By slot; `None` until the reader comes near.
    children: Vec<Option<Child>>,
}

struct Inner {
    /// Itself, for the signals of widgets that are made later.
    me: Weak<Self>,
    kind: ViewKind,
    root: gtk::Widget,
    view: PageText,
    buffer: gtk::TextBuffer,
    scroller: Option<gtk::ScrolledWindow>,
    env: Rc<Env>,
    cx: RefCell<Rc<Context>>,
    source: RefCell<String>,
    doc: RefCell<Doc>,
    units: RefCell<Vec<Unit>>,
    /// Of the units that are in the buffer so far, the first ones.
    rows: RefCell<Vec<Row>>,
    /// The first character of every unit, and the end.
    starts: RefCell<Vec<usize>>,
    tags: RefCell<HashMap<Look, gtk::TextTag>>,
    /// Room kept for widgets that are not there yet, by height.
    room: RefCell<HashMap<i32, gtk::TextTag>>,
    focus_tag: gtk::TextTag,
    filling: RefCell<Option<glib::SourceId>>,
    /// Widgets may be missing where the reader is.
    stale: Cell<bool>,
    /// The colours of the tags are those of the theme before.
    faded: Cell<bool>,
    /// The focused link: its unit and its number there.
    focus: Cell<Option<(usize, usize)>>,
    heading: Cell<Option<usize>>,
    /// After a jump its target is the current heading until the reader
    /// scrolls, even if the page is too short to bring it to the top.
    held: Cell<Option<usize>>,
    /// Where a jump went. The text above it gets its true height only later,
    /// so it is put in its place again until that ends.
    target: RefCell<Option<(gtk::TextMark, Instant)>>,
    address: Address,
    address_text: gtk::Label,
    /// The link under the pointer.
    hover: RefCell<Option<Pointed>>,
    /// Frames until the address of the focused link in a table is shown: the
    /// focus still scrolls the table.
    soon: Cell<u8>,
    updating: Cell<bool>,
    theme: RefCell<Vec<glib::SignalHandlerId>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        let style = adw::StyleManager::default();
        for id in self.theme.take() {
            style.disconnect(id);
        }
        if let Some(id) = self.filling.take() {
            id.remove();
        }
        // A text view that is disposed waits forever for children that it did
        // not add itself.
        self.address.unparent();
        // GTK 4.24 never frees a text view: it holds a reference to itself
        // until it is disposed. The chat makes one for every message.
        fn free(view: &PageText) {
            if view.parent().is_none() {
                // SAFETY: it is in no widget, its owner is gone, and the
                // properties of a disposed text view may still be read.
                unsafe { view.run_dispose() };
            }
        }
        self.view.connect_parent_notify(|view| {
            let view = view.downgrade();
            glib::idle_add_local_once(move || view.upgrade().iter().for_each(free));
        });
        let view = self.view.downgrade();
        glib::idle_add_local_once(move || view.upgrade().iter().for_each(free));
    }
}

fn slot_name(slot: &Slot) -> &'static str {
    match slot {
        Slot::Task { .. } => "task",
        Slot::Code { .. } => "code",
        Slot::Diagram(_) => "diagram",
        Slot::Table(_) => "table",
        Slot::Image { .. } => "image",
        Slot::Rule => "rule",
    }
}

pub(crate) fn add_style() {
    thread_local!(static ADDED: Cell<bool> = const { Cell::new(false) });
    if !ADDED.replace(true) {
        cerbo_ui::style::add(include_str!("../style.css"));
    }
}

impl MarkdownView {
    /// `name` is the widget name of the text, for tests: `page-preview`.
    pub fn new(name: &str, kind: ViewKind, on: impl Fn(ViewEvent) + 'static) -> Self {
        add_style();
        let view = PageText::new(name);
        let buffer = view.buffer();
        let focus_tag = gtk::TextTag::builder().build();
        buffer.tag_table().add(&focus_tag);
        let (root, scroller) = if kind == ViewKind::Page {
            for set in [gtk::TextView::set_top_margin, gtk::TextView::set_bottom_margin] {
                set(view.upcast_ref(), 24);
            }
            view.set_left_margin(24);
            view.set_right_margin(24);
            let clamp = adw::ClampScrollable::builder()
                .maximum_size(800)
                .tightening_threshold(600)
                .unit(adw::LengthUnit::Sp)
                .child(&view)
                .build();
            let scroller = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .css_classes(["markdown-page"])
                .child(&clamp)
                .hexpand(true)
                .vexpand(true)
                .build();
            (scroller.clone().upcast(), Some(scroller))
        } else {
            (view.clone().upcast(), None)
        };
        let mut env = Env::new(Rc::new(on), 0, kind == ViewKind::Chat);
        env.addresses = true;
        let address_text = gtk::Label::builder()
            .css_classes(["caption"])
            .ellipsize(pango::EllipsizeMode::Middle)
            .max_width_chars(64)
            .build();
        // No tooltip: it must be there for the keyboard's focus too.
        let address = Address::new("link-href-popover", &address_text);
        address.set_position(gtk::PositionType::Bottom);
        address.set_offset(0, 6);
        address.set_parent(&view);
        let me = Rc::new_cyclic(|me| Inner {
            me: me.clone(),
            kind,
            root,
            view,
            buffer,
            scroller,
            env: Rc::new(env),
            cx: RefCell::default(),
            source: RefCell::default(),
            doc: RefCell::default(),
            units: RefCell::default(),
            rows: RefCell::default(),
            starts: RefCell::new(vec![0]),
            tags: RefCell::default(),
            room: RefCell::default(),
            focus_tag,
            filling: RefCell::default(),
            stale: Cell::new(false),
            faded: Cell::new(false),
            focus: Cell::new(None),
            heading: Cell::new(None),
            held: Cell::new(None),
            target: RefCell::default(),
            address,
            address_text,
            hover: RefCell::default(),
            soon: Cell::new(0),
            updating: Cell::new(false),
            theme: RefCell::default(),
        });
        me.view.set_owner(me.me.clone());
        me.recolor();
        me.connect();
        Self(me)
    }

    pub fn widget(&self) -> &gtk::Widget {
        &self.0.root
    }

    /// The text itself, for focus and tests.
    pub fn text_view(&self) -> &gtk::TextView {
        self.0.view.upcast_ref()
    }

    pub fn scroller(&self) -> Option<&gtk::ScrolledWindow> {
        self.0.scroller.as_ref()
    }

    /// The vault the links are looked up in. What looks different is drawn
    /// again.
    pub fn set_context(&self, cx: Rc<Context>) {
        if **self.0.cx.borrow() == *cx {
            return;
        }
        self.0.cx.replace(cx);
        self.0.update();
    }

    /// Show this text. Blocks that stay the same keep their widgets and their
    /// place on the screen.
    pub fn set_text(&self, text: &str) {
        if *self.0.source.borrow() == text {
            return;
        }
        self.0.source.replace(text.into());
        self.0.update();
    }

    /// Show another page, from its beginning.
    pub fn open(&self, text: &str) {
        let me = &self.0;
        me.clear();
        me.source.replace(text.into());
        me.update();
        if let Some(scroller) = &me.scroller {
            scroller.vadjustment().set_value(0.0);
        }
    }

    pub fn source(&self) -> String {
        self.0.source.borrow().clone()
    }

    pub fn headings(&self) -> Vec<Heading> {
        self.0.doc.borrow().headings.clone()
    }

    /// Bring a heading to the top and make it the current one. False if the
    /// page has none with this id.
    pub fn scroll_to_heading(&self, slug: &str) -> bool {
        let me = &self.0;
        let Some(index) = me.doc.borrow().headings.iter().position(|h| h.slug == slug) else { return false };
        let place = me
            .units
            .borrow()
            .iter()
            .enumerate()
            .find_map(|(n, u)| u.headings.iter().find(|h| h.1 == index).map(|h| (n, h.0)));
        let Some((unit, at)) = place else { return false };
        me.scroll_to(unit, at);
        me.held.set(Some(index));
        me.tell_heading();
        true
    }

    /// The byte of the source at the top of what is visible.
    pub fn source_at_top(&self) -> usize {
        let me = &self.0;
        let rect = me.view.visible_rect();
        me.char_at(0, rect.y() + 1).map_or(0, |at| me.source_of(at))
    }

    /// Bring this byte of the source to the top.
    pub fn scroll_to_source(&self, at: usize) {
        let me = &self.0;
        let place = {
            let units = me.units.borrow();
            let n = units.partition_point(|u| u.source.end <= at).min(units.len().saturating_sub(1));
            units.get(n).map(|u| (n, u.char_of(at).min(u.chars)))
        };
        if let Some((unit, at)) = place {
            me.scroll_to(unit, at);
        }
    }

    /// The reader moves on, by a key or a button outside the text: the target of
    /// the last jump is no longer held. Call it before scrolling.
    pub fn let_go(&self) {
        self.0.let_go();
    }

    pub fn has_selection(&self) -> bool {
        self.0.buffer.has_selection()
    }

    /// The selected text as it reads, with what tables and code blocks show.
    pub fn selected_text(&self) -> String {
        let me = &self.0;
        let units = me.units.borrow();
        me.selected().map(|(n, r)| units[n].plain(r)).collect::<Vec<_>>().join("\n")
    }

    /// The Markdown of the selected text.
    pub fn selected_markdown(&self) -> String {
        self.0.selected_markdown()
    }

    /// Where the selection is, in the text view, to show something next to it.
    pub fn selection_rect(&self) -> Option<gdk::Rectangle> {
        let me = &self.0;
        let (a, b) = me.buffer.selection_bounds()?;
        let (a, b) = (me.view.iter_location(&a), me.view.iter_location(&b));
        let rect = if a.y() == b.y() { a.union(&b) } else { b };
        Some(me.in_widget(&rect))
    }

    /// Whether all of the page is in the view; a long one takes some frames.
    pub fn is_filled(&self) -> bool {
        self.0.rows.borrow().len() == self.0.units.borrow().len()
    }

    /// For tests and measurements.
    pub fn stats(&self) -> ViewStats {
        let me = &self.0;
        let rows = me.rows.borrow();
        let units = me.units.borrow();
        let shown = rows.iter().zip(units.iter()).flat_map(|(r, u)| {
            r.children.iter().zip(&u.slots).filter(|(c, _)| c.is_some()).map(|(_, s)| slot_name(&s.1))
        });
        let mut widgets = std::collections::BTreeMap::new();
        for kind in shown {
            *widgets.entry(kind).or_default() += 1;
        }
        ViewStats { units: units.len(), filled: rows.len(), widgets }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewStats {
    pub units: usize,
    pub filled: usize,
    /// How many of each kind were made so far.
    pub widgets: std::collections::BTreeMap<&'static str, usize>,
}

impl Inner {
    fn connect(&self) {
        let view = &self.view;
        let style = adw::StyleManager::default();
        let redraw = |me: Weak<Self>| {
            move |_: &adw::StyleManager| {
                // The new colours are there only when the frame is made.
                if let Some(me) = me.upgrade() {
                    me.faded.set(true);
                    me.view.queue_allocate();
                }
            }
        };
        self.theme.borrow_mut().push(style.connect_dark_notify(redraw(self.me.clone())));
        self.theme.borrow_mut().push(style.connect_accent_color_notify(redraw(self.me.clone())));
        self.theme.borrow_mut().push(style.connect_high_contrast_notify(redraw(self.me.clone())));

        // The view's own gestures select text; this one only looks on.
        let click = gtk::GestureClick::builder().button(gdk::BUTTON_PRIMARY).build();
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let press = Rc::new(Cell::new((0.0, 0.0, 0)));
        let (at, me) = (press.clone(), self.me.clone());
        let last = Cell::new(None);
        click.connect_pressed(move |click, n, x, y| {
            // The text view's own gestures end this one after a press, and GTK
            // then counts from one again.
            let time = click.current_event_time();
            let wait = me.upgrade().map_or(400, |me| me.view.settings().gtk_double_click_time()) as u32;
            let twice = last.take().is_some_and(|(t, bx, by): (u32, f64, f64)| {
                time.wrapping_sub(t) < wait && (x - bx).abs() < 5.0 && (y - by).abs() < 5.0
            });
            let n = if twice { 2 } else { n };
            if n == 1 {
                last.set(Some((time, x, y)));
            }
            at.set((x, y, n));
            if let Some(me) = me.upgrade() {
                me.view.set_pressed_child(!me.is_on_text(x, y));
                me.unfocus_link();
                me.address.popdown();
                // Now, not at the release: with its second press the text view
                // takes the gesture to select a word.
                if n == 2 {
                    me.edit_at(x, y);
                }
            }
        });
        let me = self.me.clone();
        click.connect_released(move |_, _, x, y| {
            let (px, py, n) = press.get();
            let Some(me) = me.upgrade().filter(|_| (x - px).abs() < 4.0 && (y - py).abs() < 4.0) else { return };
            if let Some(link) = me.link_at(x, y).filter(|_| n == 1 && me.is_on_text(x, y)) {
                me.open_link(link);
            }
        });
        view.add_controller(click);

        // The wheel's button opens links as well, as in a browser.
        // The text view takes this button to paste, so claim it first.
        let middle = gtk::GestureClick::builder().button(gdk::BUTTON_MIDDLE).build();
        middle.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = self.me.clone();
        middle.connect_pressed(move |middle, _, x, y| {
            if me.upgrade().is_some_and(|me| me.link_at(x, y).is_some()) {
                middle.set_state(gtk::EventSequenceState::Claimed);
            }
        });
        let me = self.me.clone();
        middle.connect_released(move |_, _, x, y| {
            if let Some(me) = me.upgrade()
                && let Some(link) = me.link_at(x, y)
            {
                me.open_link(link);
            }
        });
        view.add_controller(middle);

        let motion = gtk::EventControllerMotion::new();
        let me = self.me.clone();
        motion.connect_motion(move |_, x, y| {
            if let Some(me) = me.upgrade() {
                me.point_at(Some((x, y)));
            }
        });
        let me = self.me.clone();
        motion.connect_leave(move |_| {
            if let Some(me) = me.upgrade() {
                me.point_at(None);
            }
        });
        view.add_controller(motion);

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = self.me.clone();
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(me) = me.upgrade() else { return glib::Propagation::Proceed };
            me.let_go();
            let plain = !state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK);
            match key {
                gdk::Key::Return | gdk::Key::KP_Enter if plain && me.view.has_focus() => {
                    if let Some(link) = me.focus.get() {
                        me.open_link(link);
                        return glib::Propagation::Stop;
                    }
                }
                gdk::Key::space if plain && me.view.has_focus() && me.scroller.is_some() => {
                    let by = if state.contains(gdk::ModifierType::SHIFT_MASK) { -1.0 } else { 1.0 };
                    if let Some(v) = me.view.vadjustment() {
                        v.set_value(v.value() + by * v.page_increment());
                    }
                    return glib::Propagation::Stop;
                }
                gdk::Key::Escape if me.address.is_visible() => me.address.popdown(),
                _ => {}
            }
            glib::Propagation::Proceed
        });
        view.add_controller(keys);

        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = self.me.clone();
        wheel.connect_scroll(move |_, _, _| {
            if let Some(me) = me.upgrade() {
                me.let_go();
            }
            glib::Propagation::Proceed
        });
        self.root.add_controller(wheel);
        // On the scrollbar too.
        let press = gtk::GestureClick::builder().button(0).build();
        press.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = self.me.clone();
        press.connect_pressed(move |_, _, _, _| {
            if let Some(me) = me.upgrade() {
                me.let_go();
            }
        });
        self.root.add_controller(press);

        let me = self.me.clone();
        view.connect_has_focus_notify(move |view| {
            if let Some(me) = me.upgrade().filter(|_| !view.has_focus()) {
                me.unfocus_link();
            }
        });

        // The focus left a link in a table.
        let inside = gtk::EventControllerFocus::new();
        let me = self.me.clone();
        inside.connect_contains_focus_notify(move |inside| {
            if let Some(me) = me.upgrade().filter(|_| !inside.contains_focus()) {
                me.address.popdown();
                me.each_table(TableGrid::left);
            }
        });
        view.add_controller(inside);

        view.set_has_tooltip(true);
        let me = self.me.clone();
        view.connect_query_tooltip(move |view, x, y, keyboard, tooltip| {
            let Some(me) = me.upgrade().filter(|_| !keyboard) else { return false };
            let (x, y) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, x, y);
            let Some((unit, at)) = me.char_at(x, y).and_then(|at| me.place_of(at)) else { return false };
            let units = me.units.borrow();
            let tip = units[unit].tips.iter().find(|t| t.0.contains(&at)).map(|t| t.1.as_str());
            tooltip.set_text(tip);
            tip.is_some()
        });

        let me = self.me.clone();
        view.connect_copy_clipboard(move |view| {
            let Some(me) = me.upgrade().filter(|me| me.buffer.has_selection()) else { return };
            view.stop_signal_emission_by_name("copy-clipboard");
            view.clipboard().set_text(&MarkdownView(me).selected_text());
        });
        let group = gio::SimpleActionGroup::new();
        let as_markdown = gio::SimpleAction::new("copy-markdown", None);
        let me = self.me.clone();
        as_markdown.connect_activate(move |_, _| {
            if let Some(me) = me.upgrade().filter(|me| me.buffer.has_selection()) {
                me.view.clipboard().set_text(&me.selected_markdown());
            }
        });
        as_markdown.set_enabled(false);
        group.add_action(&as_markdown);
        view.insert_action_group("markdown", Some(&group));
        let menu = gio::Menu::new();
        menu.append(Some("Copy as Markdown"), Some("markdown.copy-markdown"));
        // The chat has a menu of its own for this.
        if self.kind == ViewKind::Page {
            menu.append_section(None, &cerbo_ui::chat_menu());
        }
        view.set_extra_menu(Some(&menu));

        let me = self.me.clone();
        let pending = Rc::new(Cell::new(false));
        let changed = move || {
            let Some(me) = me.upgrade().filter(|me| !me.updating.get()) else { return };
            as_markdown.set_enabled(me.buffer.has_selection());
            if pending.replace(true) {
                return;
            }
            let (pending, me) = (pending.clone(), Rc::downgrade(&me));
            glib::idle_add_local_once(move || {
                pending.set(false);
                if let Some(me) = me.upgrade() {
                    (me.env.on)(ViewEvent::SelectionChanged);
                }
            });
        };
        let (a, b) = (changed.clone(), changed);
        let marks = [self.buffer.get_insert(), self.buffer.selection_bound()];
        self.buffer.connect_mark_set(move |buffer, _, mark| {
            if marks.contains(mark) && (buffer.has_selection() || marks[0] == *mark) {
                a();
            }
        });
        self.buffer.connect_has_selection_notify(move |_| b());

        if let Some(scroller) = &self.scroller {
            let me = self.me.clone();
            scroller.vadjustment().connect_value_changed(move |_| {
                if let Some(me) = me.upgrade() {
                    me.stale.set(true);
                    me.address.popdown();
                    me.view.queue_allocate();
                }
            });
        }
    }

    // ── From the source to the buffer ──────────────────────────────────────

    fn update(&self) {
        let source = self.source.borrow().clone();
        let doc = doc::parse(&source, self.kind != ViewKind::Chat);
        let new = unit::units(&doc, &source, &self.cx.borrow());
        self.doc.replace(doc);
        self.updating.set(true);
        self.unfocus_link();
        self.hover.replace(None);
        self.address.popdown();

        let old = self.units.replace(new);
        let filled = self.rows.borrow().len();
        {
            let new = self.units.borrow();
            // Compare what the buffer has. What follows is filled in later.
            let before = &old[..filled];
            let whole = filled == old.len();
            let head = before.iter().zip(new.iter()).take_while(|(a, b)| a == b).count();
            let most = (before.len() - head).min(new.len() - head);
            let tail = if whole {
                before[head..].iter().rev().zip(new[head..].iter().rev()).take(most).take_while(|(a, b)| a == b).count()
            } else {
                0
            };
            let old_middle = head..before.len() - tail;
            let new_middle = head..if whole { new.len() - tail } else { new.len().min(before.len()) };
            if whole && tail == 0 {
                // Text that grew at its end: the rest may take its time.
                let grown = new_middle.start + old_middle.len();
                self.replace(old_middle, new_middle.start..new_middle.end.min(grown), &old, &new);
            } else {
                self.replace(old_middle, new_middle, &old, &new);
            }
        }
        self.count_starts();
        self.updating.set(false);
        self.fill_first();
        self.stale.set(true);
        self.view.queue_allocate();
        self.tell_heading();
    }

    fn clear(&self) {
        if let Some(id) = self.filling.take() {
            id.remove();
        }
        self.updating.set(true);
        for row in self.rows.take() {
            self.drop_children(row);
        }
        self.buffer.set_text("");
        self.units.replace(Vec::new());
        self.starts.replace(vec![0]);
        self.let_go();
        self.heading.set(None);
        self.updating.set(false);
    }

    fn count_starts(&self) {
        let mut at = 0;
        let mut starts = Vec::with_capacity(self.units.borrow().len() + 1);
        for u in self.units.borrow().iter() {
            starts.push(at);
            at += u.chars + 1;
        }
        starts.push(at);
        self.starts.replace(starts);
    }

    /// Put `new[there]` in the place of `old[here]`. The units before `here`
    /// are the same in both.
    fn replace(&self, here: Range<usize>, there: Range<usize>, old: &[Unit], new: &[Unit]) {
        let mut at: usize = old[..here.start].iter().map(|u| u.chars + 1).sum();
        if here.len() == there.len() {
            for (o, n) in here.zip(there) {
                if old[o] == new[n] {
                } else if old[o].same_shape(&new[n]) {
                    self.refresh(n, &old[o], &new[n]);
                } else {
                    let row = std::mem::take(&mut self.rows.borrow_mut()[n]);
                    self.drop_children(row);
                    let mut from = self.buffer.iter_at_offset(at as i32);
                    let mut to = self.buffer.iter_at_offset((at + old[o].chars) as i32);
                    self.buffer.delete(&mut from, &mut to);
                    self.rows.borrow_mut()[n] = self.insert(at, &new[n], true);
                }
                at += new[n].chars + 1;
            }
            return;
        }
        if !here.is_empty() {
            let gone: Vec<Row> = self.rows.borrow_mut().drain(here.clone()).collect();
            for row in gone {
                self.drop_children(row);
            }
            let chars: usize = old[here.clone()].iter().map(|u| u.chars + 1).sum();
            // With the line end before it, or after it for the first ones.
            let from = at.saturating_sub(1);
            let end = self.buffer.char_count() as usize;
            let to = (from + chars).min(end);
            self.buffer
                .delete(&mut self.buffer.iter_at_offset(from as i32), &mut self.buffer.iter_at_offset(to as i32));
        }
        for n in there {
            let is_first = n == 0;
            let more = n < self.rows.borrow().len();
            if !is_first {
                self.buffer.insert(&mut self.buffer.iter_at_offset(at as i32 - 1), "\n");
            } else if more {
                self.buffer.insert(&mut self.buffer.start_iter(), "\n");
            }
            let row = self.insert(at, &new[n], more);
            self.rows.borrow_mut().insert(n, row);
            at += new[n].chars + 1;
        }
    }

    /// Text of one unit at `at`. Next to other text (`inside`) it must not
    /// take over their tags.
    fn insert(&self, at: usize, unit: &Unit, inside: bool) -> Row {
        let mut iter = self.buffer.iter_at_offset(at as i32);
        for (n, piece) in unit.text.split(unit::SLOT).enumerate() {
            if n > 0 {
                self.buffer.create_child_anchor(&mut iter);
            }
            self.buffer.insert(&mut iter, piece);
        }
        let place = |n: usize| self.buffer.iter_at_offset((at + n) as i32);
        if inside {
            self.buffer.remove_all_tags(&place(0), &place(unit.chars));
        }
        for (range, look) in &unit.looks {
            self.buffer.apply_tag(&self.tag(*look), &place(range.start), &place(range.end));
        }
        for (n, slot) in &unit.slots {
            let height = slot.height();
            if height > 0 {
                self.buffer.apply_tag(&self.room_tag(height), &place(*n), &place(n + 1));
            }
        }
        Row { children: unit.slots.iter().map(|_| None).collect() }
    }

    fn drop_children(&self, row: Row) {
        for child in row.children.into_iter().flatten() {
            self.view.remove(&child.holder);
        }
    }

    /// Give the widgets of a unit their new content.
    fn refresh(&self, n: usize, old: &Unit, new: &Unit) {
        let rows = self.rows.borrow();
        for ((child, (_, was)), (_, slot)) in rows[n].children.iter().zip(&old.slots).zip(&new.slots) {
            let Some(child) = child.as_ref().filter(|_| was != slot) else { continue };
            match (&child.shown, slot) {
                (Shown::Task { check, task }, Slot::Task { at, done, label }) => {
                    task.set((*at, *done));
                    check.set_active(*done);
                    label_of(check, label);
                }
                (Shown::Code(card), Slot::Code { lang, text }) => card.set(text, lang),
                _ => {}
            }
        }
    }

    fn fill_first(&self) {
        if self.rows.borrow().len() == self.units.borrow().len() {
            return;
        }
        self.fill(|unit| unit.source.start > FIRST_SOURCE);
        if self.rows.borrow().len() == self.units.borrow().len() || self.filling.borrow().is_some() {
            return;
        }
        let me = self.me.clone();
        let id = glib::idle_add_local(move || {
            let Some(me) = me.upgrade() else { return glib::ControlFlow::Break };
            let start = Instant::now();
            me.fill(|_| start.elapsed() > SLICE);
            if me.rows.borrow().len() < me.units.borrow().len() {
                return glib::ControlFlow::Continue;
            }
            me.filling.take();
            me.stale.set(true);
            me.view.queue_allocate();
            glib::ControlFlow::Break
        });
        self.filling.replace(Some(id));
    }

    /// Add units at the end until all are there or `enough` says so.
    fn fill(&self, enough: impl Fn(&Unit) -> bool) {
        let units = self.units.borrow();
        self.updating.set(true);
        loop {
            let n = self.rows.borrow().len();
            let Some(unit) = units.get(n) else { break };
            if n > 0 && enough(unit) {
                break;
            }
            if n > 0 {
                self.buffer.insert(&mut self.buffer.end_iter(), "\n");
            }
            let row = self.insert(self.starts.borrow()[n], unit, false);
            self.rows.borrow_mut().push(row);
        }
        self.updating.set(false);
    }

    // ── Tags ───────────────────────────────────────────────────────────────

    fn tag(&self, look: Look) -> gtk::TextTag {
        if let Some(tag) = self.tags.borrow().get(&look) {
            return tag.clone();
        }
        let tag = gtk::TextTag::new(None);
        self.set_look(&tag, look);
        self.buffer.tag_table().add(&tag);
        self.tags.borrow_mut().insert(look, tag.clone());
        tag
    }

    fn room_tag(&self, height: i32) -> gtk::TextTag {
        let make = || {
            let tag = gtk::TextTag::builder().pixels_below_lines(self.env.px(height)).build();
            self.buffer.tag_table().add(&tag);
            tag
        };
        self.room.borrow_mut().entry(height).or_insert_with(make).clone()
    }

    fn set_look(&self, tag: &gtk::TextTag, look: Look) {
        let px = |n: u16| self.env.px(n);
        let faint = |alpha: f32| {
            let color = self.view.color();
            color.with_alpha(color.alpha() * alpha)
        };
        match look {
            Look::Layout { left, hang, above, tall } => {
                // A tag's margin replaces the one of the view.
                tag.set_left_margin(self.view.left_margin() + px(left));
                tag.set_indent(-px(hang));
                tag.set_pixels_above_lines(px(above));
                if tall {
                    tag.set_line_height(1.2);
                }
                if hang > 0 {
                    let mut tabs = pango::TabArray::new(1, true);
                    tabs.set_tab(0, pango::TabAlign::Left, px(hang));
                    tag.set_tabs(Some(&tabs));
                }
            }
            Look::Heading(level) => {
                // The sizes of libadwaita's title-1, title-2 and title-4.
                let (scale, weight) = match level {
                    1 => (1.81, 800),
                    2 => (1.36, 800),
                    3 => (1.18, 700),
                    _ => (1.0, 700),
                };
                tag.set_scale(scale);
                tag.set_weight(weight);
            }
            Look::Bold => tag.set_weight(700),
            Look::Italic => tag.set_style(pango::Style::Italic),
            Look::Strike => tag.set_strikethrough(true),
            Look::Code => {
                tag.set_family(Some("monospace"));
                tag.set_background_rgba(Some(&faint(0.1)));
            }
            Look::Link => {
                tag.set_foreground_rgba(Some(&class_color("accent")));
                tag.set_underline(pango::Underline::Single);
            }
            Look::DeadLink => {
                tag.set_foreground_rgba(Some(&faint(0.7)));
                tag.set_underline(pango::Underline::Low);
            }
            Look::Mention => {
                let accent = class_color("accent");
                tag.set_foreground_rgba(Some(&accent));
                tag.set_background_rgba(Some(&accent.with_alpha(0.12)));
            }
            Look::UnknownMention => {
                tag.set_foreground_rgba(Some(&class_color("warning")));
                tag.set_underline(pango::Underline::Error);
            }
            Look::Quiet => tag.set_foreground_rgba(Some(&faint(0.7))),
        }
    }

    /// After a change of theme, accent, contrast or text size.
    fn recolor(&self) {
        for (look, tag) in self.tags.borrow().iter() {
            self.set_look(tag, *look);
        }
        self.focus_tag.set_background_rgba(Some(&class_color("accent").with_alpha(0.3)));
        self.focus_tag.set_priority(self.buffer.tag_table().size() - 1);
        for row in self.rows.borrow().iter() {
            for child in row.children.iter().flatten() {
                match &child.shown {
                    Shown::Code(card) => card.color(),
                    Shown::Diagram(holder, source) => diagram_view(&self.env, holder, source),
                    _ => {}
                }
            }
        }
    }

    /// The text size may have changed: a zoom, or the system's setting.
    fn restyled(&self) {
        let context = self.view.pango_context();
        let Some(font) = context.font_description() else { return };
        let size = font.size() as f64 / pango::SCALE as f64;
        let em = if font.is_size_absolute() { size } else { size * 4.0 / 3.0 };
        let factor = (em / NORMAL_EM * 100.0).round() / 100.0;
        if em <= 0.0 || factor == self.env.factor.get() {
            return;
        }
        self.env.set_factor(factor);
        for (height, tag) in self.room.borrow().iter() {
            tag.set_pixels_below_lines(self.env.px(*height));
        }
        for (look, tag) in self.tags.borrow().iter() {
            self.set_look(tag, *look);
        }
        for row in self.rows.borrow().iter() {
            for child in row.children.iter().flatten() {
                if let Shown::Diagram(holder, source) = &child.shown {
                    diagram_view(&self.env, holder, source);
                }
            }
        }
    }

    // ── Widgets ────────────────────────────────────────────────────────────

    /// Make the widgets around what is visible: that, and as much again above
    /// and below it.
    fn place(&self) {
        let rect = self.view.visible_rect();
        if rect.height() <= 1 || rect.width() <= 1 || !self.stale.replace(false) {
            return;
        }
        let Some(top) = self.char_at(0, rect.y()) else { return };
        let missing: Vec<usize> = {
            let (units, rows, starts) = (self.units.borrow(), self.rows.borrow(), self.starts.borrow());
            let first = starts.partition_point(|s| *s <= top).max(1) - 1;
            // Guessed heights: the text further down was not laid out yet.
            let height = |n: usize| {
                let slots: i32 = units[n].slots.iter().map(|s| s.1.height()).sum();
                self.env.px(24 + slots)
            };
            let reach = |list: &mut dyn Iterator<Item = usize>, mut room: i32| {
                let mut found = Vec::new();
                for n in list {
                    found.push(n);
                    room -= height(n);
                    if room < 0 {
                        break;
                    }
                }
                found
            };
            let below = reach(&mut (first..rows.len()), rect.height() * 5 / 2);
            let above = reach(&mut (0..first).rev(), rect.height());
            below.into_iter().chain(above).filter(|n| rows[*n].children.iter().any(Option::is_none)).collect()
        };
        for n in missing {
            self.attach(n);
        }
    }

    fn attach(&self, n: usize) {
        let units = self.units.borrow();
        let start = self.starts.borrow()[n];
        for (i, (at, slot)) in units[n].slots.iter().enumerate() {
            if self.rows.borrow()[n].children[i].is_some() {
                continue;
            }
            let mut iter = self.buffer.iter_at_offset((start + at) as i32);
            let Some(anchor) = iter.child_anchor() else { continue };
            let left = units[n].looks.iter().find_map(|(r, l)| match l {
                Look::Layout { left, hang, .. } if r.contains(at) => Some(left + hang),
                _ => None,
            });
            // A picture that is a paragraph of its own stands in the middle.
            let alone = units[n].text.trim() == "\u{fffc}";
            let child = self.make(slot, left.unwrap_or(0), alone);
            let from = iter;
            iter.forward_char();
            if let Some(tag) = self.room.borrow().get(&slot.height()) {
                self.buffer.remove_tag(tag, &from, &iter);
            }
            self.view.add_child_at_anchor(&child.holder, &anchor);
            self.rows.borrow_mut()[n].children[i] = Some(child);
        }
    }

    fn make(&self, slot: &Slot, left: u16, alone: bool) -> Child {
        let env = &self.env;
        match slot {
            Slot::Task { at, done, label } => {
                let check = gtk::CheckButton::builder()
                    .name("task-box")
                    .css_classes(["markdown-task"])
                    .active(*done)
                    .sensitive(self.kind != ViewKind::Chat)
                    .build();
                label_of(&check, label);
                let task = Rc::new(Cell::new((*at, *done)));
                let holder = Fit::new(env, left, Width::Own, &check);
                // Its middle on the middle of the letters.
                holder.hang(5);
                let (me, now) = (self.me.clone(), task.clone());
                let place = holder.clone().downgrade();
                check.connect_toggled(move |check| {
                    let (at, done) = now.get();
                    // Also comes when the text says so.
                    let Some(me) = me.upgrade().filter(|_| check.is_active() != done) else { return };
                    let unit = {
                        let rows = me.rows.borrow();
                        let holds =
                            |r: &Row| r.children.iter().flatten().any(|c| Some(&c.holder) == place.upgrade().as_ref());
                        rows.iter().position(holds)
                    };
                    let start = unit.map(|n| me.units.borrow()[n].source.start);
                    // The box follows the text: if that is not changed, it
                    // goes back.
                    let start = start.unwrap_or_default();
                    (me.env.on)(ViewEvent::Task(Task { at: start + at, done }));
                    check.set_active(now.get().1);
                });
                Child { holder, shown: Shown::Task { check, task } }
            }
            Slot::Code { lang, text } => {
                let card = CodeCard::new(env, text, lang);
                Child { holder: Fit::new(env, left, Width::Fill, card.widget()), shown: Shown::Code(card) }
            }
            Slot::Diagram(source) => {
                let bin = adw::Bin::new();
                diagram_view(env, &bin, source);
                Child { holder: Fit::new(env, left, Width::Fill, &bin), shown: Shown::Diagram(bin, source.clone()) }
            }
            Slot::Table(model) => {
                let table = TableGrid::in_page(env, model);
                let me = self.me.clone();
                table.on_scroll(move || {
                    if let Some(me) = me.upgrade() {
                        me.address.popdown();
                        me.show_table_link_soon();
                    }
                });
                Child { holder: Fit::new(env, left, Width::Own, table.widget()), shown: Shown::Table(table) }
            }
            Slot::Image { source, alt, title, link } => {
                let picture = picture_view(env, source, alt, title, link.clone());
                let width = if alone { Width::Fill } else { Width::Own };
                Child { holder: Fit::new(env, left, width, &picture), shown: Shown::Other }
            }
            Slot::Rule => {
                let line = gtk::Separator::new(gtk::Orientation::Horizontal);
                Child { holder: Fit::new(env, left, Width::Fill, &line), shown: Shown::Other }
            }
        }
    }

    // ── Places ─────────────────────────────────────────────────────────────

    /// The character at a point of the buffer, or the nearest.
    fn char_at(&self, x: i32, y: i32) -> Option<usize> {
        let nearest = || self.view.line_at_y(y).0;
        Some(self.view.iter_at_location(x, y).unwrap_or_else(nearest).offset() as usize)
    }

    /// The unit that holds a character of the buffer, and the place in it.
    fn place_of(&self, at: usize) -> Option<(usize, usize)> {
        let starts = self.starts.borrow();
        let n = starts.partition_point(|s| *s <= at).checked_sub(1)?;
        (n < self.units.borrow().len()).then(|| (n, at - starts[n]))
    }

    fn source_of(&self, at: usize) -> usize {
        self.place_of(at).map_or(0, |(n, at)| self.units.borrow()[n].source_of(at))
    }

    fn in_widget(&self, r: &gdk::Rectangle) -> gdk::Rectangle {
        let (x, y) = self.view.buffer_to_window_coords(gtk::TextWindowType::Widget, r.x(), r.y());
        gdk::Rectangle::new(x, y, r.width().max(1), r.height())
    }

    fn scroll_to(&self, unit: usize, at: usize) {
        if self.rows.borrow().len() <= unit {
            // A little more than it, or it could not get to the top.
            let end = self.units.borrow()[unit].source.end + FIRST_SOURCE;
            let there = self.units.borrow()[unit].source.start;
            self.fill(|u| u.source.start > there && u.source.start > end);
        }
        let at = self.starts.borrow()[unit] + at;
        self.let_go();
        let mark = self.buffer.create_mark(None, &self.buffer.iter_at_offset(at as i32), true);
        self.view.scroll_to_mark(&mark, 0.0, true, 0.0, 0.0);
        self.target.replace(Some((mark, Instant::now())));
        self.stale.set(true);
        self.view.queue_allocate();
    }

    /// The reader moves on from the target of the last jump.
    fn let_go(&self) {
        self.held.set(None);
        if let Some((mark, _)) = self.target.take() {
            self.buffer.delete_mark(&mark);
        }
    }

    fn keep_target(&self) {
        let target = self.target.borrow().clone();
        let Some((mark, since)) = target else { return };
        let Some(v) = self.view.vadjustment().filter(|_| self.scroller.is_some()) else { return };
        let (y, _) = self.view.line_yrange(&self.buffer.iter_at_mark(&mark));
        // The first line of the page may keep its margin.
        let off = y + self.view.top_margin() - v.value() as i32;
        let at_end = v.value() + v.page_size() >= v.upper() - 1.0;
        if off.abs() > self.view.top_margin() + 1 && !(at_end && off > 0) {
            self.view.scroll_to_mark(&mark, 0.0, true, 0.0, 0.0);
        } else if since.elapsed() > SETTLED && self.rows.borrow().len() == self.units.borrow().len() {
            self.target.replace(None);
            self.buffer.delete_mark(&mark);
        }
    }

    /// The parts of the units that are selected.
    fn selected(&self) -> impl Iterator<Item = (usize, Range<usize>)> {
        let bounds = self.buffer.selection_bounds().map(|(a, b)| (a.offset() as usize, b.offset() as usize));
        let mut parts = Vec::new();
        if let Some((from, to)) = bounds {
            let (starts, units) = (self.starts.borrow(), self.units.borrow());
            for (n, unit) in units.iter().enumerate() {
                let start = starts[n];
                if start < to && start + unit.chars >= from {
                    parts.push((n, from.saturating_sub(start)..(to - start).min(unit.chars)));
                }
            }
        }
        parts.into_iter().filter(|p| !p.1.is_empty())
    }

    fn selected_markdown(&self) -> String {
        let parts: Vec<_> = self.selected().collect();
        let (Some((first, from)), Some((last, to))) = (parts.first(), parts.last()) else { return String::new() };
        let units = self.units.borrow();
        let (a, b) = (&units[*first], &units[*last]);
        // A block that is selected from its start to its end, or beyond it,
        // keeps its own mark: `## `, `- `, `> `.
        let whole = |n: usize| parts.iter().any(|p| p.0 == n && p.1 == (0..units[n].chars));
        let past = from.start == 0 && last > first;
        let start = if whole(*first) || past { a.source.start } else { a.source_of(from.start) };
        let end = if whole(*last) { b.source.end } else { b.source_of(to.end - 1) };
        let source = self.source.borrow();
        let end = if whole(*last) { end } else { end + source[end..].chars().next().map_or(0, char::len_utf8) };
        unit::markdown_slice(&source, &self.doc.borrow(), start..end.max(start)).trim_end_matches(['\n', '\r']).into()
    }

    // ── Headings ───────────────────────────────────────────────────────────

    fn tell_heading(&self) {
        let now = self.held.get().or_else(|| {
            let rect = self.view.visible_rect();
            let at = self.char_at(0, rect.y() + self.env.px(36)).filter(|_| rect.height() > 1)?;
            let (n, at) = self.place_of(at)?;
            let units = self.units.borrow();
            let here = units[n].headings.iter().rev().find(|h| h.0 <= at);
            here.or_else(|| units[..n].iter().rev().find_map(|u| u.headings.last())).map(|h| h.1)
        });
        if self.heading.replace(now) != now {
            (self.env.on)(ViewEvent::Heading(now));
        }
    }

    // ── Links ──────────────────────────────────────────────────────────────

    fn link(&self, (unit, n): (usize, usize)) -> Option<(Range<usize>, UnitLink)> {
        let units = self.units.borrow();
        let (range, link) = units.get(unit)?.links.get(n)?;
        let start = self.starts.borrow()[unit];
        Some((start + range.start..start + range.end, link.clone()))
    }

    /// The link at a point of the widget.
    fn link_at(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        let (x, y) = self.view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let mut iter = self.view.iter_at_location(x, y)?;
        let mut at = self.view.iter_location(&iter);
        // In the right half of a letter GTK gives the next one.
        if x < at.x() && iter.backward_char() {
            at = self.view.iter_location(&iter);
        }
        // Beside the end of a line the nearest character is given too.
        if x < at.x() - 2 || x > at.x() + at.width() + 2 {
            return None;
        }
        let (unit, at) = self.place_of(iter.offset() as usize)?;
        let n = self.units.borrow()[unit].links.iter().position(|l| l.0.contains(&at))?;
        Some((unit, n))
    }

    /// Not on a widget in the text, whose click it is.
    fn is_on_text(&self, x: f64, y: f64) -> bool {
        self.view.pick(x, y, gtk::PickFlags::DEFAULT).is_some_and(|w| w == *self.view.upcast_ref::<gtk::Widget>())
    }

    fn edit_at(&self, x: f64, y: f64) {
        if !self.is_on_text(x, y) || self.link_at(x, y).is_some() {
            return;
        }
        let (bx, by) = self.view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let Some(at) = self.char_at(bx, by) else { return };
        // The text view selects the word after this; nobody wants it.
        let buffer = self.buffer.clone();
        glib::idle_add_local_once(move || buffer.place_cursor(&buffer.iter_at_mark(&buffer.get_insert())));
        (self.env.on)(ViewEvent::Edit(self.source_of(at)));
    }

    fn open_link(&self, link: (usize, usize)) {
        self.address.popdown();
        if let Some((_, link)) = self.link(link) {
            (self.env.on)(ViewEvent::Link(link.target));
        }
    }

    fn point_at(&self, at: Option<(f64, f64)>) {
        let link = at.and_then(|(x, y)| {
            let in_table = self.table_link_at(x, y).map(Pointed::Table);
            in_table.or_else(|| self.link_at(x, y).map(Pointed::Text))
        });
        if *self.hover.borrow() == link {
            return;
        }
        self.hover.replace(link.clone());
        // A label in a table has a pointer of its own.
        self.view.set_cursor_from_name(matches!(link, Some(Pointed::Text(_))).then_some("pointer"));
        let focused = || {
            let in_text = self.focus.get().map(Pointed::Text);
            in_text.or_else(|| self.table(TableGrid::focused_link).map(Pointed::Table))
        };
        match link.or_else(focused) {
            Some(Pointed::Text(link)) => self.show_address(link),
            Some(Pointed::Table(link)) => self.show_table_address(&link),
            None => self.address.popdown(),
        }
    }

    /// What the first table answers.
    fn table<T>(&self, ask: impl Fn(&TableGrid) -> Option<T>) -> Option<T> {
        let rows = self.rows.borrow();
        rows.iter().flat_map(|r| r.children.iter().flatten()).find_map(|c| match &c.shown {
            Shown::Table(table) => ask(table),
            _ => None,
        })
    }

    fn each_table(&self, tell: impl Fn(&TableGrid)) {
        self.table(|t| {
            tell(t);
            None::<()>
        });
    }

    /// The focus moved to another part of a widget, or into one.
    fn stepped(&self, back: bool) {
        self.each_table(|t| t.stepped(back));
        self.address.popdown();
        self.show_table_link_soon();
    }

    fn table_link_at(&self, x: f64, y: f64) -> Option<TableLink> {
        let label = self.view.pick(x, y, gtk::PickFlags::DEFAULT)?.downcast::<gtk::Label>().ok()?;
        let at = self.view.compute_point(&label, &gtk::graphene::Point::new(x as f32, y as f32))?;
        self.table(|t| t.link_at(&label, &at))
    }

    fn show_table_address(&self, link: &TableLink) {
        match (link.link.address(), link.rect(&self.view)) {
            (Some(text), Some(rect)) => self.say(&text, &rect),
            _ => self.address.popdown(),
        }
    }

    /// Show the address of the link in a table that has the focus, once the
    /// table has scrolled to it.
    fn show_table_link_soon(&self) {
        if self.soon.replace(3) > 0 {
            return;
        }
        let me = self.me.clone();
        self.view.add_tick_callback(move |_, _| {
            let Some(me) = me.upgrade() else { return glib::ControlFlow::Break };
            me.soon.set(me.soon.get().saturating_sub(1));
            if me.soon.get() > 0 {
                return glib::ControlFlow::Continue;
            }
            if let Some(link) = me.table(TableGrid::focused_link) {
                me.show_table_address(&link);
            }
            glib::ControlFlow::Break
        });
    }

    fn say(&self, text: &str, below: &gdk::Rectangle) {
        self.address_text.set_text(text);
        self.address.set_pointing_to(Some(below));
        self.address.popup();
    }

    fn show_address(&self, link: (usize, usize)) {
        let Some((range, link)) = self.link(link) else { return };
        let Some(text) = link.address() else { return self.address.popdown() };
        let place = |at: usize| self.view.iter_location(&self.buffer.iter_at_offset(at as i32));
        let (a, b) = (place(range.start), place(range.end - 1));
        // Over two lines: below the last one.
        let rect = if a.y() == b.y() { a.union(&b) } else { b };
        self.say(&text, &self.in_widget(&rect));
    }

    fn unfocus_link(&self) {
        if self.focus.take().is_some() {
            let (a, b) = self.buffer.bounds();
            self.buffer.remove_tag(&self.focus_tag, &a, &b);
            self.address.popdown();
        }
    }

    fn focus_link(&self, link: (usize, usize)) {
        let Some((range, _)) = self.link(link) else { return };
        self.unfocus_link();
        self.view.grab_focus();
        self.focus.set(Some(link));
        let place = |at: usize| self.buffer.iter_at_offset(at as i32);
        self.buffer.apply_tag(&self.focus_tag, &place(range.start), &place(range.end));
        self.view.scroll_to_iter(&mut place(range.start), 0.1, false, 0.0, 0.0);
        self.show_address(link);
    }
}

impl Owner for Inner {
    fn resized(&self, width: i32) -> bool {
        self.stale.set(true);
        self.env.width.replace(width) != width
    }

    fn before_paint(&self) {
        self.restyled();
        if self.faded.replace(false) {
            self.recolor();
        }
        if self.stale.get() {
            self.place();
            self.tell_heading();
        }
        self.keep_target();
    }

    fn step(&self, back: bool) -> bool {
        // Inside a widget its own parts come first.
        let focus = self.view.focus_child();
        let direction = if back { gtk::DirectionType::TabBackward } else { gtk::DirectionType::TabForward };
        if focus.as_ref().is_some_and(|c| c.child_focus(direction)) {
            self.stepped(back);
            return true;
        }
        enum Stop {
            Link(usize, usize),
            Widget(gtk::Widget),
        }
        let mut stops: Vec<(usize, Stop)> = Vec::new();
        let mut now = None;
        {
            let (units, rows, starts) = (self.units.borrow(), self.rows.borrow(), self.starts.borrow());
            for (n, row) in rows.iter().enumerate() {
                for (i, link) in units[n].links.iter().enumerate() {
                    stops.push((starts[n] + link.0.start, Stop::Link(n, i)));
                }
                for (child, slot) in row.children.iter().zip(&units[n].slots) {
                    if let Some(child) = child {
                        let widget: gtk::Widget = child.holder.clone().upcast();
                        if Some(&widget) == focus.as_ref() {
                            now = Some(starts[n] + slot.0);
                        }
                        stops.push((starts[n] + slot.0, Stop::Widget(widget)));
                    }
                }
            }
        }
        stops.sort_by_key(|s| s.0);
        if let Some((range, _)) = self.focus.get().and_then(|l| self.link(l)) {
            now = Some(range.start);
        }
        // The first step goes to what the reader sees.
        let rect = self.view.visible_rect();
        let from = now.or_else(|| self.char_at(0, if back { rect.y() + rect.height() } else { rect.y() }));
        let from = from.unwrap_or(0);
        let next: Vec<Stop> = if back {
            stops.into_iter().rev().filter(|s| s.0 < from).map(|s| s.1).collect()
        } else {
            let after = |at: usize| if now.is_some() { at > from } else { at >= from };
            stops.into_iter().filter(|s| after(s.0)).map(|s| s.1).collect()
        };
        for stop in next {
            match stop {
                Stop::Link(unit, n) => {
                    self.focus_link((unit, n));
                    return true;
                }
                Stop::Widget(widget) => {
                    if widget.child_focus(direction) {
                        self.unfocus_link();
                        self.stepped(back);
                        return true;
                    }
                }
            }
        }
        self.unfocus_link();
        false
    }

    fn bars(&self) -> Vec<gdk::Rectangle> {
        let rect = self.view.visible_rect();
        let (Some(from), Some(to)) = (self.char_at(0, rect.y()), self.char_at(0, rect.y() + rect.height())) else {
            return Vec::new();
        };
        let (units, starts) = (self.units.borrow(), self.starts.borrow());
        let first = starts.partition_point(|s| *s <= from).max(1) - 1;
        let filled = self.rows.borrow().len();
        let mut bars = Vec::new();
        for n in (first..filled).take_while(|n| starts[*n] <= to) {
            for (range, left) in &units[n].bars {
                let line = |at: usize| self.view.line_yrange(&self.buffer.iter_at_offset((starts[n] + at) as i32));
                let above = units[n].looks.iter().find_map(|(r, l)| match l {
                    Look::Layout { above, .. } if r.start == range.start => Some(self.env.px(*above)),
                    _ => None,
                });
                let top = line(range.start).0 + above.unwrap_or(0);
                let (y, height) = line(range.end.saturating_sub(1));
                let x = self.view.left_margin() + self.env.px(*left);
                bars.push(gdk::Rectangle::new(x, top, self.env.px(3).max(2), y + height - top));
            }
        }
        bars
    }

    fn scrolls(&self) -> bool {
        self.scroller.is_some()
    }
}
