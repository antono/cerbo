//! Keys, clicks and tips of the text.

use super::{Event, Inner};
use crate::text::edit::Edit;
use crate::text::format;
use cerbo_ui::actions::KeyPress;
use cerbo_ui_markdown::LinkTarget;
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::rc::Rc;
use std::time::Instant;

const HELD: gdk::ModifierType = gdk::ModifierType::CONTROL_MASK
    .union(gdk::ModifierType::ALT_MASK)
    .union(gdk::ModifierType::SHIFT_MASK)
    .union(gdk::ModifierType::SUPER_MASK);

/// What a link is called in its tip.
pub fn address_of(target: &LinkTarget) -> Option<String> {
    Some(match target {
        LinkTarget::Object { uuid, not_downloaded: false } => cerbo_core::uri::local(uuid),
        LinkTarget::Object { .. } => cerbo_ui_markdown::NOT_DOWNLOADED.into(),
        LinkTarget::Foreign { vault, uuid } => cerbo_core::uri::absolute(vault, uuid),
        LinkTarget::Web(url) | LinkTarget::Dead(url) => url.clone(),
        LinkTarget::Heading(id) => format!("#{id}"),
    })
    .filter(|a| !a.is_empty())
}

impl Inner {
    pub fn connect(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, code, state| {
            let Some(me) = weak.upgrade() else { return glib::Propagation::Proceed };
            me.key_at.set(Some(Instant::now()));
            if me.key(key, code, state) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
        self.text.add_controller(keys);

        let weak = Rc::downgrade(self);
        self.text.connect_realize(move |view| {
            let (weak, clock) = (weak.clone(), view.frame_clock());
            let Some(clock) = clock else { return };
            clock.connect_after_paint(move |_| {
                let Some(me) = weak.upgrade() else { return };
                if let Some(at) = me.key_at.take() {
                    let mut times = me.times.borrow_mut();
                    if times.keys.len() < 10_000 {
                        times.keys.push(at.elapsed().as_micros() as u64);
                    }
                }
            });
        });

        let weak = Rc::downgrade(self);
        self.text.connect_preedit_changed(move |_, unfinished| {
            let Some(me) = weak.upgrade() else { return };
            let now = !unfinished.is_empty();
            if me.composing.replace(now) && !now {
                me.schedule();
            }
        });

        // Claimed gestures end others, so look at the events themselves.
        let presses = gtk::EventControllerLegacy::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        let weak = Rc::downgrade(self);
        presses.connect_event(move |_, event| {
            let Some(me) = weak.upgrade() else { return glib::Propagation::Proceed };
            match event.event_type() {
                gdk::EventType::ButtonPress | gdk::EventType::TouchBegin => {
                    me.scroll.stop();
                    me.held.set(true);
                }
                gdk::EventType::ButtonRelease | gdk::EventType::TouchEnd | gdk::EventType::TouchCancel => {
                    me.held.set(false);
                    me.schedule();
                }
                gdk::EventType::Scroll => me.scroll.stop(),
                _ => {}
            }
            glib::Propagation::Proceed
        });
        self.text.add_controller(presses);

        let click = gtk::GestureClick::builder().button(1).propagation_phase(gtk::PropagationPhase::Capture).build();
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |click, _, x, y| {
            let Some(me) = weak.upgrade() else { return };
            if !click.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
                return;
            }
            let doc = me.doc.borrow().clone();
            let Some(at) = me.byte_under(x, y) else { return };
            if let Some(link) = doc.live().link_at(at) {
                click.set_state(gtk::EventSequenceState::Claimed);
                (me.on)(Event::Link(link.target.clone()));
            }
        });
        self.text.add_controller(click);

        let weak = Rc::downgrade(self);
        self.text.connect_query_tooltip(move |_, x, y, keyboard, tip| {
            let Some(me) = weak.upgrade().filter(|_| !keyboard) else { return false };
            let doc = me.doc.borrow().clone();
            let Some(at) = me.byte_under(x.into(), y.into()) else { return false };
            let live = doc.live();
            let text = match live.mention_at(at) {
                Some(mention) => Some(mention.tip.clone()),
                None => live.link_at(at).and_then(|l| address_of(&l.target)),
            };
            tip.set_text(text.as_deref());
            text.is_some()
        });

        let focus = gtk::EventControllerFocus::new();
        for has in [true, false] {
            let weak = Rc::downgrade(self);
            let tell = move |_: &gtk::EventControllerFocus| {
                if let Some(me) = weak.upgrade() {
                    (me.on)(Event::Focus(has));
                }
            };
            if has {
                focus.connect_enter(tell);
            } else {
                focus.connect_leave(tell);
            }
        }
        self.text.add_controller(focus);

        let v = self.scroller.vadjustment();
        let weak = Rc::downgrade(self);
        v.connect_value_changed(move |_| {
            let Some(me) = weak.upgrade() else { return };
            // The widgets follow with the next layout.
            me.text.queue_allocate();
            (me.on)(Event::Scrolled);
        });
    }

    /// Whether the key was used up.
    fn key(self: &Rc<Self>, key: gdk::Key, code: u32, state: gdk::ModifierType) -> bool {
        // The input method comes first while it writes.
        if self.composing.get() || is_modifier(key) {
            return false;
        }
        self.scroll.stop();
        if self.scheduled.get() {
            self.refresh();
        }
        if self.on_key.borrow().as_ref().is_some_and(|f| f(key, state)) {
            return true;
        }
        let doc = self.doc.borrow().clone();
        let sel = doc.selection();
        let held = state & HELD;
        let press = KeyPress::new(key, code, state);
        if held == gdk::ModifierType::CONTROL_MASK && self.text.is_editable() {
            let mark = match press.name.as_str() {
                "b" => "**",
                "i" => "*",
                _ => return false,
            };
            self.apply(&format::toggle_wrap(&doc.text(), sel, mark));
            return true;
        }
        if key == gdk::Key::Escape && held.is_empty() {
            (self.on)(Event::Leave);
            return true;
        }
        if !self.text.is_editable() {
            return false;
        }
        let text = doc.text();
        let edit: Option<Edit> = match key {
            gdk::Key::Tab | gdk::Key::KP_Tab if held.is_empty() => Some(format::indent(&text, sel)),
            gdk::Key::ISO_Left_Tab | gdk::Key::Tab if held == gdk::ModifierType::SHIFT_MASK => {
                // Nothing to take away is no reason to leave the text.
                format::outdent(&text, sel).or(Some(Edit { changes: Vec::new(), select: doc.selection() }))
            }
            gdk::Key::Return | gdk::Key::KP_Enter if held.is_empty() && sel.is_empty() && !doc.in_code(sel.start) => {
                format::enter(&text, sel.start)
            }
            gdk::Key::BackSpace if held.is_empty() && sel.is_empty() && !doc.in_code(sel.start) => {
                format::backspace(&text, sel.start)
            }
            _ => None,
        };
        match edit {
            Some(edit) if edit.changes.is_empty() => true,
            Some(edit) => {
                self.apply(&edit);
                true
            }
            None => false,
        }
    }
}

fn is_modifier(key: gdk::Key) -> bool {
    use gdk::Key as K;
    matches!(
        key,
        K::Shift_L
            | K::Shift_R
            | K::Control_L
            | K::Control_R
            | K::Alt_L
            | K::Alt_R
            | K::Super_L
            | K::Super_R
            | K::ISO_Level3_Shift
    )
}
