//! A comment on selected text: the bubble beside the selection, and the dialog
//! that asks for the words.

use super::{column, line, row, selectable};
use crate::logic::compose;
use adw::prelude::*;
use cerbo_core::rpc::PageRef;
use cerbo_ui::widgets::icon_button;
use cerbo_ui::{AppMsg, AreaCx, TextSelection, TextSource, icons};
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// The quote of a selection.
pub fn quote_of(selection: &TextSelection) -> Option<PageRef> {
    match &selection.source {
        TextSource::Object { uuid, title } => compose::quote(&selection.text, uuid, title),
        TextSource::Chat => compose::quote(&selection.text, "", compose::CHAT),
    }
}

/// How long a selection must stay before the bubble comes.
const PAUSE: Duration = Duration::from_millis(250);

struct Inner {
    cx: AreaCx,
    popover: gtk::Popover,
    /// Grows with every change of the selection.
    turn: Cell<u64>,
    /// Ends the bubble when the widget it is on goes or is hidden.
    gone: RefCell<Vec<(gtk::Widget, glib::SignalHandlerId)>>,
}

/// "Comment" beside the selected text, wherever it is.
#[derive(Clone)]
pub struct Bubble(Rc<Inner>);

impl Bubble {
    pub fn new(cx: &AreaCx) -> Self {
        let content = adw::ButtonContent::builder().icon_name(icons::COMMENT).label("Comment").build();
        // It must not take the focus: the selection would fade.
        let button = gtk::Button::builder().name("selection-comment").child(&content).can_focus(false).build();
        button.add_css_class("flat");
        let popover = gtk::Popover::builder()
            .name("selection-bubble")
            .autohide(false)
            .can_focus(false)
            .position(gtk::PositionType::Top)
            .child(&button)
            .build();
        popover.add_css_class("agent-bubble");
        let me = Self(Rc::new(Inner { cx: cx.clone(), popover, turn: Cell::new(0), gone: RefCell::default() }));
        let weak = Rc::downgrade(&me.0);
        button.connect_clicked(move |_| {
            if let Some(me) = weak.upgrade() {
                me.hide();
                me.cx.send(AppMsg::CommentSelection);
            }
        });
        me
    }

    /// The selection changed: show the bubble once it stays as it is.
    pub fn update(&self) {
        self.0.hide();
        let turn = self.0.turn.get() + 1;
        self.0.turn.set(turn);
        self.0.wait(turn);
    }

    pub fn hide(&self) {
        self.0.turn.set(self.0.turn.get() + 1);
        self.0.hide();
    }
}

impl Inner {
    fn wait(self: &Rc<Self>, turn: u64) {
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(PAUSE, move || {
            let Some(me) = weak.upgrade().filter(|me| me.turn.get() == turn) else { return };
            let Some(selection) = me.cx.selections.current() else { return };
            if me.cx.dialogs.is_open() {
                return;
            }
            // While the button of the mouse is down, more may be selected.
            let pointer = selection.anchor.display().default_seat().and_then(|s| s.pointer());
            if pointer.is_some_and(|p| p.modifier_state().contains(gdk::ModifierType::BUTTON1_MASK)) {
                return me.wait(turn);
            }
            me.show(&selection);
        });
    }

    fn show(self: &Rc<Self>, selection: &TextSelection) {
        // On the scroller around the text, which clips nothing and lives longer:
        // a text view waits for its own children when it goes.
        let anchor = &selection.anchor;
        let Some(place) = anchor.ancestor(gtk::ScrolledWindow::static_type()) else { return };
        let area = &selection.area;
        let Some((x, y)) = super::feed::translate(anchor, &place, area.x(), area.y()) else { return };
        if y + area.height() < 0 || y > place.height() {
            return;
        }
        self.popover.set_parent(&place);
        self.popover.set_pointing_to(Some(&gdk::Rectangle::new(x, y, area.width(), area.height())));
        let weak = Rc::downgrade(self);
        let on_unmap = place.connect_unmap(move |_| {
            let weak = weak.clone();
            glib::idle_add_local_once(move || {
                if let Some(me) = weak.upgrade() {
                    me.hide();
                }
            });
        });
        self.gone.borrow_mut().push((place.clone(), on_unmap));
        if let Some(scroll) = place.downcast_ref::<gtk::ScrolledWindow>() {
            let (weak, v) = (Rc::downgrade(self), scroll.vadjustment());
            let on_scroll = v.connect_value_changed(move |_| {
                let weak = weak.clone();
                glib::idle_add_local_once(move || {
                    if let Some(me) = weak.upgrade() {
                        me.hide();
                    }
                });
            });
            let v = v.downgrade();
            let on_scroll = Cell::new(Some(on_scroll));
            self.popover.connect_parent_notify(move |_| {
                if let (Some(v), Some(on)) = (v.upgrade(), on_scroll.take()) {
                    v.disconnect(on);
                }
            });
        }
        self.popover.popup();
    }

    fn hide(&self) {
        for (widget, on) in self.gone.take() {
            widget.disconnect(on);
        }
        if self.popover.parent().is_some() {
            self.popover.popdown();
            self.popover.unparent();
        }
    }
}

const LINES: i32 = 4;

/// As high as what is in it, from `least` up to `most`; then it scrolls. The
/// most may be changed later (`set_max_content_height`).
///
/// A scroller that may show a scrollbar is never lower than one, which is more
/// than two lines of text. So it may only when there is something to scroll.
pub fn grow(scroll: &gtk::ScrolledWindow, least: i32, most: i32) {
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::External);
    scroll.set_propagate_natural_height(true);
    scroll.set_max_content_height(most);
    scroll.set_min_content_height(least);
    let weak = scroll.downgrade();
    let fit = move || {
        let weak = weak.clone();
        // Not while it is being laid out.
        glib::idle_add_local_once(move || {
            let Some(scroll) = weak.upgrade() else { return };
            let v = scroll.vadjustment();
            let more = v.upper() > f64::from(scroll.max_content_height());
            let policy = if more { gtk::PolicyType::Automatic } else { gtk::PolicyType::External };
            if scroll.vscrollbar_policy() != policy {
                scroll.set_vscrollbar_policy(policy);
            }
            // A dialog that is open gives its content the least height it needs
            // and no more, so that has to grow with the text.
            if let Some(child) = scroll.child().filter(|c| c.width() > 0) {
                let (_, text, ..) = child.measure(gtk::Orientation::Vertical, child.width());
                let height = text.clamp(least, scroll.max_content_height().max(least));
                if scroll.min_content_height() != height {
                    scroll.set_min_content_height(height);
                }
            }
            // A text view scrolls to the caret before it has grown, and would
            // stay there with its first line cut.
            if !more && v.value() > 0.0 {
                v.set_value(0.0);
            }
        });
    };
    let (changed, moved) = (fit.clone(), fit.clone());
    scroll.vadjustment().connect_changed(move |_| changed());
    scroll.vadjustment().connect_value_changed(move |_| moved());
    // Text that got shorter does not change the adjustment.
    if let Some(view) = scroll.child().and_downcast::<gtk::TextView>() {
        view.buffer().connect_changed(move |_| fit());
    }
}

/// Ask for a comment on `quote`; `add` gets the quote with it.
pub fn ask(cx: &AreaCx, quote: PageRef, add: impl Fn(PageRef) + 'static) {
    let body = column("comment-body", 12);
    for set in [gtk::Box::set_margin_start, gtk::Box::set_margin_end, gtk::Box::set_margin_bottom] {
        set(&body, 12);
    }
    let source = if quote.path.is_empty() { "The agent chat".into() } else { format!("“{}”", quote.title) };
    body.append(&line("comment-source", &source, &["caption-heading", "dimmed"]));
    let passage = selectable("comment-quote", quote.quote.as_deref().unwrap_or(""), &["agent-quote"]);
    let (_, text_height) = passage.create_pango_layout(Some("X")).pixel_size();
    let scroll = gtk::ScrolledWindow::builder().child(&passage).build();
    grow(&scroll, text_height + 12, 180);
    body.append(&scroll);

    // One line stands in the middle beside the button.
    const EDGE: i32 = 9;
    let view = gtk::TextView::builder()
        .name("comment-input")
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .top_margin(EDGE)
        .bottom_margin(EDGE)
        .left_margin(9)
        .right_margin(9)
        .build();
    view.add_css_class("agent-input");
    const PLACEHOLDER: &str = "Comment for the agent… (Enter sends)";
    view.update_property(&[
        gtk::accessible::Property::Label("Comment for the agent"),
        gtk::accessible::Property::Placeholder(PLACEHOLDER),
    ]);
    let (_, text_height) = view.create_pango_layout(Some("X")).pixel_size();
    let field = gtk::ScrolledWindow::builder().name("comment-input-scroll").child(&view).build();
    grow(&field, text_height + 2 * EDGE, text_height * LINES + 2 * EDGE);
    let hint = line("comment-placeholder", PLACEHOLDER, &["dimmed"]);
    hint.set_can_target(false);
    hint.set_valign(gtk::Align::Start);
    hint.set_margin_top(EDGE);
    hint.set_margin_start(9);
    let over = gtk::Overlay::builder().child(&field).hexpand(true).build();
    over.add_overlay(&hint);
    let send = icon_button("comment-add", icons::SEND, "Add to Chat Context");
    send.remove_css_class("flat");
    send.add_css_class("suggested-action");
    send.set_valign(gtk::Align::End);
    send.set_margin_end(3);
    send.set_margin_bottom(3);
    send.set_sensitive(false);
    let frame = row("comment-field", 0);
    frame.add_css_class("agent-field");
    frame.append(&over);
    frame.append(&send);
    body.append(&frame);

    let bar = adw::HeaderBar::builder().show_end_title_buttons(false).show_start_title_buttons(false).build();
    let cancel = gtk::Button::builder().name("comment-cancel").label("_Cancel").use_underline(true).build();
    bar.pack_start(&cancel);
    let all = adw::ToolbarView::builder().content(&body).build();
    all.add_top_bar(&bar);
    let dialog = adw::Dialog::builder().title("Comment").content_width(420).child(&all).build();
    let weak = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.close();
        }
    });
    let buffer = view.buffer();
    let words = |b: &gtk::TextBuffer| b.text(&b.start_iter(), &b.end_iter(), false).trim().to_owned();
    let button = send.clone();
    buffer.connect_changed(move |b| {
        hint.set_visible(b.char_count() == 0);
        button.set_sensitive(!words(b).is_empty());
    });
    let weak = dialog.downgrade();
    let done = Rc::new(move || {
        let comment = words(&buffer);
        let Some(dialog) = weak.upgrade().filter(|_| !comment.is_empty()) else { return };
        dialog.close();
        add(PageRef { comment: Some(comment), ..quote.clone() });
    });
    let on = done.clone();
    send.connect_clicked(move |_| on());
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = view.downgrade();
    keys.connect_key_pressed(move |keys, key, _, state| {
        let enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter);
        if !enter || state.contains(gdk::ModifierType::SHIFT_MASK) {
            return glib::Propagation::Proceed;
        }
        let composing =
            keys.current_event().zip(weak.upgrade()).is_some_and(|(e, view)| view.im_context_filter_keypress(&e));
        if !composing {
            done();
        }
        glib::Propagation::Stop
    });
    view.add_controller(keys);
    dialog.set_focus(Some(&view));
    cx.dialogs.present("comment-dialog", &dialog);
}
