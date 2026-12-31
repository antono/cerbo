//! The hidden sidebar comes back while the pointer is at the window's edge.

use crate::layout::peeks;
use cerbo_ui::Dialogs;
use gtk::prelude::*;
use gtk::gdk;
use std::cell::Cell;
use std::rc::Rc;

/// What the pointer needs to know at each move.
#[derive(Default)]
pub struct Peek {
    /// The sidebar is hidden and there is room to show it beside the content.
    pub possible: Cell<bool>,
    pub on: Cell<bool>,
    /// The sidebar's width in pixels.
    pub width: Cell<f64>,
}

/// Call `changed` when the sidebar must come or go. A touch screen has no
/// pointer that rests at an edge.
pub fn watch(whole: &impl IsA<gtk::Widget>, peek: &Rc<Peek>, dialogs: Dialogs, changed: impl Fn() + 'static) {
    let motion = gtk::EventControllerMotion::new();
    motion.set_propagation_phase(gtk::PropagationPhase::Capture);
    let changed = Rc::new(changed);
    let turn = {
        let (peek, changed) = (Rc::clone(peek), Rc::clone(&changed));
        move |on: bool| {
            if peek.on.replace(on) != on {
                changed();
            }
        }
    };
    let (p, set) = (Rc::clone(peek), turn.clone());
    motion.connect_motion(move |motion, x, _| {
        let touch = motion.current_event_device().is_some_and(|d| d.source() == gdk::InputSource::Touchscreen);
        if p.possible.get() && !touch && !dialogs.is_open() {
            set(peeks(p.on.get(), x, p.width.get()));
        }
    });
    let whole_ = whole.clone().upcast::<gtk::Widget>().downgrade();
    motion.connect_leave(move |_| {
        // A menu of the sidebar is a surface of its own: going into it is
        // leaving the window too.
        let in_menu = whole_
            .upgrade()
            .and_then(|w| w.root())
            .and_then(|r| r.focus())
            .is_some_and(|f| f.ancestor(gtk::Popover::static_type()).is_some());
        if !in_menu {
            turn(false);
        }
    });
    whole.add_controller(motion);
}
