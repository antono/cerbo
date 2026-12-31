//! Moving a row with the mouse. Not GTK's drag and drop: that is for data
//! between programs, and it cannot be cancelled when the drop would change
//! nothing, nor show the line between two rows.

use crate::list::{Finder, Place};
use crate::row::indent;
use crate::shown::{Shown, node_place};
use cerbo_services::model::page_tree::TreeRow;
use cerbo_services::model::tree_drag::{DropZone, drop_at_root, drop_placement, drop_zone};
use cerbo_services::model::view_tree::{drop_view_node, drop_view_node_at_root};
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::cell::RefCell;
use std::rc::Rc;

/// How far the pointer goes before a press is a drag.
const THRESHOLD: f64 = 4.0;
/// Near the ends of the list it scrolls by itself.
const EDGE: f64 = 24.0;

/// Where a row was dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Row {
        key: String,
        zone: DropZone,
    },
    /// Below the tree: last at the root.
    End,
}

/// The widgets of a drag. They lie over the list.
pub struct Parts {
    pub overlay: gtk::Overlay,
    /// Under the list, shown only while a row is dragged.
    pub strip: gtk::Label,
    line: gtk::Box,
    ghost: gtk::Label,
}

impl Parts {
    /// Put the list and the strip into an overlay.
    pub fn new(list: &impl IsA<gtk::Widget>) -> Self {
        let strip = gtk::Label::builder()
            .name("root-drop")
            .css_classes(["tree-root-drop", "dimmed", "caption"])
            .wrap(true)
            .justify(gtk::Justification::Center)
            .visible(false)
            .build();
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(list);
        content.append(&strip);
        let line = gtk::Box::builder()
            .name("tree-drop-line")
            .css_classes(["tree-drop-line"])
            .valign(gtk::Align::Start)
            .can_target(false)
            .visible(false)
            .build();
        let ghost = gtk::Label::builder()
            .name("tree-ghost")
            .css_classes(["tree-ghost"])
            .halign(gtk::Align::Start)
            .valign(gtk::Align::Start)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(28)
            .can_target(false)
            .visible(false)
            .build();
        let overlay = gtk::Overlay::builder().child(&content).build();
        overlay.add_overlay(&line);
        overlay.add_overlay(&ghost);
        Self { overlay, strip, line, ghost }
    }
}

struct Active {
    row: TreeRow,
    target: Option<Target>,
    /// In the list's view.
    pointer: (f64, f64),
    keys: gtk::EventControllerKey,
    window: Option<(gtk::Window, glib::SignalHandlerId)>,
    scroll: Option<gtk::TickCallbackId>,
}

struct Drag {
    parts: Parts,
    scroller: gtk::ScrolledWindow,
    finder: Finder,
    shown: Shown,
    gesture: gtk::GestureDrag,
    /// The row under the press, before it is a drag.
    pressed: RefCell<Option<String>>,
    active: RefCell<Option<Active>>,
    /// The folder that is highlighted.
    lit: RefCell<Option<gtk::Widget>>,
    dropped: Box<dyn Fn(TreeRow, Target)>,
}

/// Let rows be dragged; `dropped` hears of drops that change something.
pub fn install(
    parts: Parts,
    scroller: &gtk::ScrolledWindow,
    finder: Finder,
    shown: &Shown,
    dropped: impl Fn(TreeRow, Target) + 'static,
) {
    let Some(view) = finder.view() else { return };
    // hig: the reason stands at the top of this file
    let gesture = gtk::GestureDrag::builder().button(1).propagation_phase(gtk::PropagationPhase::Capture).build();
    let drag = Rc::new(Drag {
        parts,
        scroller: scroller.clone(),
        finder,
        shown: shown.clone(),
        gesture: gesture.clone(),
        pressed: RefCell::default(),
        active: RefCell::default(),
        lit: RefCell::default(),
        dropped: Box::new(dropped),
    });
    let d = drag.clone();
    gesture.connect_drag_begin(move |gesture, x, y| d.press(gesture, x, y));
    let d = drag.clone();
    gesture.connect_drag_update(move |gesture, dx, dy| {
        if let Some((x, y)) = gesture.start_point() {
            d.moved(gesture, (x + dx, y + dy), dx.hypot(dy));
        }
    });
    let d = drag.clone();
    gesture.connect_drag_end(move |_, _, _| d.release());
    gesture.connect_cancel(move |_, _| drag.end());
    view.add_controller(gesture);
}

/// Whether the press is on a button of the row, which keeps it.
fn on_button(view: &gtk::ListView, x: f64, y: f64) -> bool {
    let mut widget = view.pick(x, y, gtk::PickFlags::DEFAULT);
    while let Some(w) = widget.filter(|w| w != view) {
        if w.is::<gtk::Button>() {
            return true;
        }
        widget = w.parent();
    }
    false
}

impl Drag {
    fn press(&self, gesture: &gtk::GestureDrag, x: f64, y: f64) {
        // A finger scrolls the list.
        let touch = gesture.current_event_device().is_some_and(|d| d.source() == gdk::InputSource::Touchscreen);
        let row = self.finder.view().filter(|v| !touch && !on_button(v, x, y)).and_then(|_| self.finder.at(y));
        let row =
            row.filter(|p| self.shown.row(&p.key).is_some_and(|r| !self.shown.in_view() || node_place(&r).is_some()));
        if row.is_none() {
            gesture.set_state(gtk::EventSequenceState::Denied);
        }
        self.pressed.replace(row.map(|p| p.key));
    }

    fn moved(self: &Rc<Self>, gesture: &gtk::GestureDrag, pointer: (f64, f64), far: f64) {
        if self.active.borrow().is_none() {
            if far <= THRESHOLD {
                return;
            }
            let row = self.pressed.take().and_then(|key| self.shown.row(&key));
            let Some(row) = row else { return };
            // From here it is no click of the row.
            gesture.set_state(gtk::EventSequenceState::Claimed);
            self.begin(row, pointer);
        }
        if let Some(active) = &mut *self.active.borrow_mut() {
            active.pointer = pointer;
        }
        self.aim();
    }

    fn begin(self: &Rc<Self>, row: TreeRow, pointer: (f64, f64)) {
        let Some(view) = self.finder.view() else { return };
        self.shown.set_dragging(true);
        view.set_cursor_from_name(Some("grabbing"));
        for widget in self.finder.at(pointer.1).into_iter() {
            widget.widget.hide_buttons();
        }
        self.dim(&row.key(), true);
        let title = match &row {
            TreeRow::Folder(f) => &f.name,
            TreeRow::Object(o) => &o.title,
        };
        self.parts.ghost.set_label(title);
        self.parts.strip.set_label(match self.shown.in_view() {
            true => "Drop here to move to the end",
            false => "Drop here to move to the root",
        });
        self.parts.strip.set_visible(true);

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape
                && let Some(me) = me.upgrade()
            {
                me.gesture.reset();
                me.end();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        let window = view.root().and_downcast::<gtk::Window>().map(|window| {
            window.add_controller(keys.clone());
            let me = Rc::downgrade(self);
            let id = window.connect_is_active_notify(move |window| {
                if let Some(me) = me.upgrade().filter(|_| !window.is_active()) {
                    me.gesture.reset();
                    me.end();
                }
            });
            (window, id)
        });
        let me = Rc::downgrade(self);
        let scroll = view.add_tick_callback(move |view, _| {
            if let Some(me) = me.upgrade() {
                me.scroll(view);
            }
            glib::ControlFlow::Continue
        });
        self.active.replace(Some(Active { row, target: None, pointer, keys, window, scroll: Some(scroll) }));
    }

    fn dim(&self, key: &str, on: bool) {
        let Some(view) = self.finder.view() else { return };
        // The row may have been scrolled away and its widget given to another.
        let mut child = view.first_child();
        while let Some(item) = child {
            if let Some(row) = item.first_child() {
                let this = self.shown.row(key).is_some_and(|r| crate::row::row_name(&r) == row.widget_name());
                if on && this {
                    row.add_css_class("tree-dragged");
                } else {
                    row.remove_css_class("tree-dragged");
                }
            }
            child = item.next_sibling();
        }
    }

    fn scroll(self: &Rc<Self>, view: &gtk::ListView) {
        let Some((_, y)) = self.active.borrow().as_ref().map(|a| a.pointer) else { return };
        let height = f64::from(view.height());
        let speed = match y {
            y if y < EDGE => (y - EDGE).max(-EDGE),
            y if y > height - EDGE && y < height => y - (height - EDGE),
            _ => return,
        };
        let place = self.scroller.vadjustment();
        let before = place.value();
        place.set_value(before + speed / 2.0);
        if place.value() != before {
            let key = self.active.borrow().as_ref().map(|a| a.row.key());
            if let Some(key) = key {
                self.dim(&key, true);
            }
            self.aim();
        }
    }

    /// Find the target under the pointer and show it.
    fn aim(&self) {
        let Some(view) = self.finder.view() else { return };
        let Some((row, (x, y))) = self.active.borrow().as_ref().map(|a| (a.row.clone(), a.pointer)) else { return };
        let (width, height) = (f64::from(view.width()), f64::from(view.height()));
        let below = f64::from(self.parts.strip.height());
        let inside = (0.0..=width).contains(&x) && (0.0..height + below).contains(&y);
        let place = if inside && y < height { self.finder.at(y) } else { None };
        let found = match &place {
            Some(place) => self.on_row(&row, place, y).map(|zone| Target::Row { key: place.key.clone(), zone }),
            None if inside && self.at_end(&row) => Some(Target::End),
            None => None,
        };
        self.show(found.as_ref(), place.as_ref(), (x, y));
        if let Some(active) = &mut *self.active.borrow_mut() {
            active.target = found;
        }
    }

    /// The zone, when a drop there changes something.
    fn on_row(&self, row: &TreeRow, place: &Place, y: f64) -> Option<DropZone> {
        let target = self.shown.row(&place.key)?;
        let zone = drop_zone(&target, place.top, place.height, y);
        match self.shown.view() {
            None => self.shown.with_tree(|tree| drop_placement(tree, &row.item(), &target, zone)).map(|_| zone),
            Some(view) => drop_view_node(&view.nodes, node_place(row)?, node_place(&target)?, zone).map(|_| zone),
        }
    }

    fn at_end(&self, row: &TreeRow) -> bool {
        match self.shown.view() {
            None => self.shown.with_tree(|tree| drop_at_root(tree, &row.item())).is_some(),
            Some(view) => node_place(row).is_some_and(|at| drop_view_node_at_root(&view.nodes, at).is_some()),
        }
    }

    fn show(&self, target: Option<&Target>, place: Option<&Place>, (x, y): (f64, f64)) {
        let Some(view) = self.finder.view() else { return };
        let overlay = &self.parts.overlay;
        let origin = view.compute_point(overlay, &gtk::graphene::Point::zero());
        let (left, top) = origin.map_or((0.0, 0.0), |p| (f64::from(p.x()), f64::from(p.y())));

        let ghost = &self.parts.ghost;
        let most = |size: i32, own: i32| f64::from((size - own).max(0));
        ghost.set_margin_start((left + x + 12.0).clamp(0.0, most(overlay.width(), 60)) as i32);
        ghost.set_margin_top((top + y + 8.0).clamp(0.0, most(overlay.height(), 36)) as i32);
        ghost.set_visible(true);

        let (line, folder) = match (target, place) {
            (Some(Target::Row { zone, .. }), Some(place)) => match zone {
                DropZone::Before => (Some((place.top, place.depth)), None),
                DropZone::After => (Some((place.top + place.height, place.depth)), None),
                DropZone::InsideFirst => (Some((place.top + place.height, place.depth + 1)), None),
                DropZone::InsideLast => (None, place.widget.root.parent()),
            },
            _ => (None, None),
        };
        self.parts.line.set_visible(line.is_some());
        if let Some((at, depth)) = line {
            self.parts.line.set_margin_top((top + at - 1.0).max(0.0) as i32);
            self.parts.line.set_margin_start(left as i32 + 12 + indent(depth));
            self.parts.line.set_margin_end(12);
        }
        let old = self.lit.replace(folder.clone());
        if old != folder {
            if let Some(old) = old {
                old.remove_css_class("tree-drop-inside");
            }
            if let Some(new) = folder {
                new.add_css_class("tree-drop-inside");
            }
        }
        if target == Some(&Target::End) {
            self.parts.strip.add_css_class("tree-drop-inside");
        } else {
            self.parts.strip.remove_css_class("tree-drop-inside");
        }
    }

    fn release(&self) {
        let dropped = self.active.borrow_mut().as_mut().and_then(|a| Some((a.row.clone(), a.target.take()?)));
        self.end();
        if let Some((row, target)) = dropped {
            (self.dropped)(row, target);
        }
    }

    /// Take everything of the drag away. Nothing moves.
    fn end(&self) {
        self.pressed.replace(None);
        let Some(active) = self.active.take() else { return };
        if let Some(scroll) = active.scroll {
            scroll.remove();
        }
        if let Some((window, id)) = active.window {
            window.disconnect(id);
            window.remove_controller(&active.keys);
        }
        self.show(None, None, (0.0, 0.0));
        self.parts.ghost.set_visible(false);
        self.parts.strip.set_visible(false);
        self.dim("", false);
        self.shown.set_dragging(false);
        if let Some(view) = self.finder.view() {
            view.set_cursor(None);
        }
    }
}
