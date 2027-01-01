//! The text field of the composer: plain text in which a page can be named.
//! A named page is one pill, a widget at an anchor of the buffer, so the caret
//! and Backspace take it as one character.

use super::comment::grow;
use crate::logic::compose::{self, Mention, PILL, Segment, Trigger};
use cerbo_ui::clipboard::may_hold;
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::cell::RefCell;
use std::rc::Rc;

/// Above and below a line of text, at least.
const EDGE: i32 = 9;

struct Inner {
    root: gtk::Overlay,
    hint: gtk::Label,
    view: gtk::TextView,
    buffer: gtk::TextBuffer,
    pills: RefCell<Vec<(gtk::TextChildAnchor, Mention)>>,
}

#[derive(Clone)]
pub struct Field(Rc<Inner>);

fn pill(title: &str) -> gtk::Label {
    let pill = gtk::Label::builder()
        .name("agent-input-pill")
        .label(title)
        .tooltip_text(title)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(28)
        .build();
    pill.add_css_class("agent-pill");
    pill
}

impl Field {
    /// `files` is called for a paste that may bring files or a picture.
    pub fn new(files: impl Fn(&gdk::Clipboard) + 'static) -> Self {
        let view = gtk::TextView::builder()
            .name("agent-input")
            .wrap_mode(gtk::WrapMode::WordChar)
            .top_margin(EDGE)
            .bottom_margin(EDGE)
            .left_margin(9)
            .right_margin(6)
            // Tab moves on to the buttons.
            .accepts_tab(false)
            .build();
        view.add_css_class("agent-input");
        // Short: beside the buttons there is room for no more. The empty chat
        // tells about `@`.
        const PLACEHOLDER: &str = "Ask the agent…";
        view.update_property(&[
            gtk::accessible::Property::Label("Message to the agent"),
            gtk::accessible::Property::Placeholder(PLACEHOLDER),
            gtk::accessible::Property::MultiLine(true),
        ]);
        let buffer = view.buffer();
        let scroll = gtk::ScrolledWindow::builder().name("agent-input-scroll").child(&view).build();
        let (_, text_height) = view.create_pango_layout(Some("X")).pixel_size();
        let least = text_height + 2 * EDGE;
        let most = move |window: i32| (window / 2).max(60).max(least);
        grow(&scroll, least, most(0));
        // Up to half of the window, then it scrolls.
        scroll.connect_map(move |scroll| {
            let Some(surface) = scroll.native().and_then(|n| n.surface()) else { return };
            scroll.set_max_content_height(most(surface.height()));
            let weak = scroll.downgrade();
            let on = surface.connect_height_notify(move |surface| {
                let (weak, height) = (weak.clone(), surface.height());
                // Not while the window is being laid out.
                glib::idle_add_local_once(move || {
                    if let Some(scroll) = weak.upgrade() {
                        scroll.set_max_content_height(most(height));
                    }
                });
            });
            let on = RefCell::new(Some(on));
            scroll.connect_unmap(move |_| {
                if let Some(on) = on.take() {
                    surface.disconnect(on);
                }
            });
        });
        let hint = super::line("agent-input-placeholder", PLACEHOLDER, &["dimmed"]);
        hint.set_can_target(false);
        hint.set_valign(gtk::Align::Start);
        hint.set_margin_top(EDGE);
        hint.set_margin_start(9);
        hint.set_accessible_role(gtk::AccessibleRole::Presentation);
        let root = gtk::Overlay::builder().child(&scroll).hexpand(true).build();
        root.add_overlay(&hint);
        let shown = hint.clone();
        buffer.connect_changed(move |b| shown.set_visible(b.char_count() == 0));
        let me = Self(Rc::new(Inner { root, hint, view, buffer, pills: RefCell::default() }));
        me.connect(files);
        me
    }

    fn connect(&self, files: impl Fn(&gdk::Clipboard) + 'static) {
        let me = Rc::downgrade(&self.0);
        self.0.view.connect_paste_clipboard(move |view| {
            view.stop_signal_emission_by_name("paste-clipboard");
            let Some(me) = me.upgrade() else { return };
            let clipboard = view.clipboard();
            if may_hold(&clipboard) {
                files(&clipboard);
            } else {
                Field(me).paste_text(&clipboard);
            }
        });
        for (signal, cut) in [("copy-clipboard", false), ("cut-clipboard", true)] {
            let me = Rc::downgrade(&self.0);
            self.0.view.connect_local(signal, false, move |values| {
                let view = values[0].get::<gtk::TextView>().ok()?;
                let me = Field(me.upgrade()?);
                view.stop_signal_emission_by_name(signal);
                let (start, end) = me.0.buffer.selection_bounds()?;
                view.clipboard().set_text(&me.read(&start, &end, |m| m.title.clone()));
                if cut {
                    me.0.buffer.delete_selection(true, true);
                }
                None
            });
        }
        // Undo brings back the character of a pill, but not the pill.
        for signal in ["undo", "redo"] {
            let me = Rc::downgrade(&self.0);
            self.0.buffer.connect_local(signal, true, move |_| {
                let me = me.clone();
                glib::idle_add_local_once(move || {
                    if let Some(me) = me.upgrade() {
                        Field(me).drop_orphans();
                    }
                });
                None
            });
        }
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.0.root.upcast_ref()
    }

    /// Keep `buttons` in the middle of a line of text, as far from the end of
    /// the field as from its edges; of several lines it is the last one. The
    /// height of a line changes with the size of the text.
    pub fn align(&self, buttons: &gtk::Box) {
        let (me, buttons) = (Rc::downgrade(&self.0), buttons.downgrade());
        let fit = move || {
            let (Some(me), Some(buttons)) = (me.upgrade(), buttons.upgrade()) else { return };
            let (_, line) = me.view.create_pango_layout(Some("X")).pixel_size();
            let button = buttons.first_child().map_or(0, |b| b.measure(gtk::Orientation::Vertical, -1).1);
            let edge = EDGE.max((button - line + 1) / 2);
            me.view.set_top_margin(edge);
            me.view.set_bottom_margin(edge);
            me.hint.set_margin_top(edge);
            let height = line + 2 * edge;
            buttons.set_height_request(height);
            buttons.set_margin_end((height - button) / 2);
        };
        fit();
        // Not while the window is being laid out.
        let later = move |_: &gtk::Adjustment| {
            glib::idle_add_local_once(fit.clone());
        };
        if let Some(adjustment) = self.0.view.vadjustment() {
            adjustment.connect_upper_notify(later);
        }
    }

    pub fn view(&self) -> &gtk::TextView {
        &self.0.view
    }

    pub fn buffer(&self) -> &gtk::TextBuffer {
        &self.0.buffer
    }

    /// Paste what the clipboard has as text, without its looks.
    pub fn paste_text(&self, clipboard: &gdk::Clipboard) {
        let (me, clipboard) = (Rc::downgrade(&self.0), clipboard.clone());
        relm4::spawn_local(async move {
            // Nothing to paste, or not a text.
            let Ok(Some(text)) = clipboard.read_text_future().await else { return };
            if let Some(me) = me.upgrade() {
                Field(me).insert(&text);
            }
        });
    }

    /// Put plain text in the place of the selection.
    pub fn insert(&self, text: &str) {
        let buffer = &self.0.buffer;
        buffer.begin_user_action();
        buffer.delete_selection(true, true);
        buffer.insert_at_cursor(&text.replace("\r\n", "\n").replace(PILL, ""));
        buffer.end_user_action();
        self.0.view.scroll_mark_onscreen(&buffer.get_insert());
    }

    fn mention_at(&self, at: &gtk::TextIter) -> Option<Mention> {
        let anchor = at.child_anchor()?;
        self.0.pills.borrow().iter().find(|(a, _)| *a == anchor).map(|(_, m)| m.clone())
    }

    fn read(&self, start: &gtk::TextIter, end: &gtk::TextIter, pill: impl Fn(&Mention) -> String) -> String {
        let mut out = String::new();
        let mut at = *start;
        while at < *end {
            match at.char() {
                PILL => out.extend(self.mention_at(&at).map(|m| pill(&m))),
                c => out.push(c),
            }
            if !at.forward_char() {
                break;
            }
        }
        out
    }

    /// The message as it is sent: each pill is a link.
    pub fn text(&self) -> String {
        self.read(&self.0.buffer.start_iter(), &self.0.buffer.end_iter(), Mention::link)
    }

    pub fn set_text(&self, text: &str) {
        let buffer = &self.0.buffer;
        buffer.begin_irreversible_action();
        buffer.set_text("");
        self.0.pills.borrow_mut().clear();
        for segment in compose::segments(text) {
            match segment {
                Segment::Text(text) => buffer.insert(&mut buffer.end_iter(), &text),
                Segment::Mention(m) => self.add_pill(&mut buffer.end_iter(), m),
            }
        }
        buffer.end_irreversible_action();
        buffer.place_cursor(&buffer.end_iter());
        self.0.view.scroll_mark_onscreen(&buffer.get_insert());
    }

    /// Turn the pages into their titles: they are of a vault that was left.
    pub fn forget_pages(&self) {
        if !self.0.pills.borrow().is_empty() {
            self.set_text(&compose::plain(&self.text()));
        }
    }

    fn add_pill(&self, at: &mut gtk::TextIter, mention: Mention) {
        let anchor = self.0.buffer.create_child_anchor(at);
        self.0.view.add_child_at_anchor(&pill(&mention.title), &anchor);
        self.0.pills.borrow_mut().push((anchor, mention));
    }

    /// Put the page in the place of the `@` and what was typed after it.
    pub fn choose(&self, trigger: &Trigger, mention: Mention) {
        let buffer = &self.0.buffer;
        let (mut start, mut end) = (buffer.iter_at_offset(trigger.start as i32), self.caret());
        // An undo could not bring the pill back.
        buffer.begin_irreversible_action();
        buffer.delete(&mut start, &mut end);
        let mut at = self.caret();
        self.add_pill(&mut at, mention);
        let mut at = self.caret();
        if at.char() == ' ' {
            at.forward_char();
            buffer.place_cursor(&at);
        } else {
            buffer.insert(&mut at, " ");
        }
        buffer.end_irreversible_action();
    }

    fn drop_orphans(&self) {
        let buffer = &self.0.buffer;
        let mut at = buffer.start_iter();
        while !at.is_end() {
            if at.char() == PILL && self.mention_at(&at).is_none() {
                let mut end = at;
                end.forward_char();
                buffer.delete(&mut at, &mut end);
            } else {
                at.forward_char();
            }
        }
    }

    fn caret(&self) -> gtk::TextIter {
        self.0.buffer.iter_at_mark(&self.0.buffer.get_insert())
    }

    /// The `@` the caret is in.
    pub fn trigger(&self) -> Option<Trigger> {
        if self.0.buffer.has_selection() {
            return None;
        }
        compose::trigger(&self.0.buffer.slice(&self.0.buffer.start_iter(), &self.caret(), true))
    }

    /// Where a character is, in the coordinates of the text view.
    pub fn place(&self, offset: usize) -> gdk::Rectangle {
        let view = &self.0.view;
        let (at, _) = view.cursor_locations(Some(&self.0.buffer.iter_at_offset(offset as i32)));
        let (x, y) = view.buffer_to_window_coords(gtk::TextWindowType::Widget, at.x(), at.y());
        gdk::Rectangle::new(x, y, at.width().max(1), at.height())
    }

    pub fn focus(&self) {
        self.0.view.grab_focus();
    }
}
