//! Coming back to a place. GTK learns the heights of far lines only little by
//! little, so a place far down is reached in steps.

use super::{Doc, Editor, Inner};
use crate::text::restore::{self, Place};
use cerbo_core::cursor_positions::CursorPosition;
use gtk::glib;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// After this a page that is still being measured stays where it is.
const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Scroll {
    /// Changes with every new goal; an older one gives up.
    turn: Cell<u32>,
    going: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl Scroll {
    /// Give up the goal, because the person scrolls or another page opens.
    pub fn stop(&self) {
        self.turn.set(self.turn.get() + 1);
        if let Some(done) = self.going.take() {
            done();
        }
    }

    pub fn is_going(&self) -> bool {
        self.going.borrow().is_some()
    }
}

/// Where the view should be.
#[derive(Clone, Copy)]
enum Goal {
    /// Where a page was left, with the caret in sight.
    Place(restore::Scroll),
    /// This byte at the upper edge.
    Top(usize),
}

impl Editor {
    /// Put the caret where the page was left, and call `done` when the view
    /// is there too.
    pub fn restore(&self, saved: Option<&CursorPosition>, done: impl FnOnce() + 'static) {
        let place = self.place(saved);
        self.0.refresh();
        self.0.go(Goal::Place(place.scroll), done);
    }

    /// Only the caret.
    pub fn place(&self, saved: Option<&CursorPosition>) -> Place {
        let doc = self.doc();
        let place = self.place_of(&doc, saved);
        let mut at = doc.buffer.start_iter();
        at.set_line(place.line as i32);
        at.set_line_offset(place.column as i32);
        doc.buffer.place_cursor(&at);
        place
    }

    fn place_of(&self, doc: &Doc, saved: Option<&CursorPosition>) -> Place {
        let live = doc.live();
        let lines: Vec<usize> =
            (0..live.lines.len()).map(|l| live.text()[live.line_range(l)].chars().count()).collect();
        restore::restore(&lines, saved)
    }

    /// The caret and the scroll offset, to be kept.
    pub fn position(&self) -> CursorPosition {
        let at = self.doc().caret_iter();
        CursorPosition {
            line: at.line() as u32 + 1,
            column: at.line_offset() as u32 + 1,
            scroll_top: self.0.scroller.vadjustment().value(),
        }
    }

    /// The caret at this byte, and its line at the top.
    pub fn jump(&self, byte: usize) {
        let doc = self.doc();
        doc.select(byte..byte);
        self.0.refresh();
        self.0.go(Goal::Top(byte), || {});
    }

    /// Show the caret with as little scrolling as possible.
    pub fn show_caret(&self) {
        self.0.text.scroll_mark_onscreen(&self.doc().buffer.get_insert());
    }

    /// Give up coming back to a place.
    pub fn stay(&self) {
        self.0.scroll.stop();
    }

    pub fn is_restoring(&self) -> bool {
        self.0.scroll.is_going()
    }

    /// The byte at the upper edge of what is visible.
    pub fn top(&self) -> usize {
        let y = self.0.text.visible_rect().y();
        let (mut line, top) = self.0.text.line_at_y(y + 2);
        // The line that is mostly gone does not count.
        let (_, height) = self.0.text.line_yrange(&line);
        if y > top + height / 2 {
            line.forward_line();
        }
        self.doc().byte_of(&line)
    }
}

impl Inner {
    /// Scroll to the goal, again in every frame until the page was measured
    /// that far.
    fn go(self: &Rc<Self>, goal: Goal, done: impl FnOnce() + 'static) {
        self.scroll.stop();
        let turn = self.scroll.turn.get();
        self.scroll.going.replace(Some(Box::new(done)));
        let (begun, steady) = (Instant::now(), Cell::new((0.0, 0)));
        let weak = Rc::downgrade(self);
        self.text.add_tick_callback(move |view, _| {
            let Some(me) = weak.upgrade().filter(|me| me.scroll.turn.get() == turn) else {
                return glib::ControlFlow::Break;
            };
            let v = me.scroller.vadjustment();
            if !view.is_mapped() || v.page_size() <= 1.0 || me.em.get() == 0.0 {
                return if begun.elapsed() < PATIENCE { glib::ControlFlow::Continue } else { me.arrived() };
            }
            let to = me.offset(goal, v.page_size(), v.upper());
            v.set_value(to);
            // The heights above are known when nothing moves any more.
            let (upper, times) = steady.get();
            let times = if (v.upper() - upper).abs() < 0.5 && (v.value() - to).abs() < 1.0 { times + 1 } else { 0 };
            steady.set((v.upper(), times));
            if times >= 3 || begun.elapsed() > PATIENCE { me.arrived() } else { glib::ControlFlow::Continue }
        });
    }

    fn arrived(&self) -> glib::ControlFlow {
        if let Some(done) = self.scroll.going.take() {
            done();
        }
        glib::ControlFlow::Break
    }

    fn offset(&self, goal: Goal, page: f64, upper: f64) -> f64 {
        let doc = self.doc.borrow().clone();
        let margin = f64::from(self.text.top_margin());
        let row = |at: &gtk::TextIter| {
            let r = self.text.cursor_locations(Some(at)).0;
            (f64::from(r.y()) + margin, f64::from(r.height()))
        };
        match goal {
            Goal::Place(restore::Scroll::End) => (upper - page).max(0.0),
            Goal::Place(restore::Scroll::Top(top)) => {
                let (y, height) = row(&doc.caret_iter());
                restore::showing(top.min((upper - page).max(0.0)).max(0.0), page, y, height)
            }
            Goal::Top(byte) => {
                let (y, _) = self.text.line_yrange(&doc.iter_at(byte));
                (f64::from(y) + margin - 6.0).clamp(0.0, (upper - page).max(0.0))
            }
        }
    }
}
