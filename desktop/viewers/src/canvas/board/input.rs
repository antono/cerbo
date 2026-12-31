//! Mouse, touch and keys on the board. The board sees them before its cards:
//! a drag that begins on a card's text moves the card, a click on a link in
//! it still opens the link.

use super::*;
use crate::camera::wheel_factor;
use crate::canvas::geometry::Side;
use crate::canvas::model::{new_edge, with_contents, without};
use gtk::gdk::{Key, ModifierType};
use std::collections::BTreeSet;

/// A notch of the wheel in pixels.
const NOTCH: f64 = 60.0;
/// The smallest card and the smallest group.
const LEAST_CARD: Point = (40.0, 30.0);
const LEAST_GROUP: Point = (80.0, 60.0);

#[derive(Debug, Clone, PartialEq)]
pub enum Drag {
    /// The view, from this camera.
    Pan(Camera),
    /// These cards; the board as it was.
    Move {
        cards: BTreeSet<String>,
        before: Box<Canvas>,
    },
    Resize {
        card: String,
        right: bool,
        lower: bool,
        before: Box<Canvas>,
    },
    /// A new edge from a handle to a point of the window.
    Connect {
        card: String,
        side: Side,
        to: Point,
    },
    /// A box over what is to be selected.
    Select {
        from: Point,
        to: Point,
        with: Selection,
    },
}

impl Drag {
    /// Whether it changes the canvas when it ends.
    pub fn changes(&self) -> bool {
        !matches!(self, Drag::Pan(_) | Drag::Select { .. })
    }
}

/// What a press may become once the pointer moves.
#[derive(Debug, Clone, Default)]
struct Press {
    drag: Option<Drag>,
    /// Pressed on one of several selected cards: a click selects it alone.
    alone: Option<String>,
    moving: bool,
}

impl Board {
    pub(super) fn listen(&self) {
        self.listen_to_pointer();
        self.listen_to_drags();
        self.listen_to_wheel();
        self.listen_to_pinch();
        self.listen_to_keys();
    }

    fn listen_to_pointer(&self) {
        let motion = gtk::EventControllerMotion::new();
        motion.set_propagation_phase(gtk::PropagationPhase::Capture);
        let moved = |board: &Board, at: Option<Point>| {
            let i = board.imp();
            i.pointer.set(at);
            let hover = at.filter(|_| i.editable.get()).and_then(|at| board.hovered(at));
            if *i.hover.borrow() != hover {
                i.hover.replace(hover);
                board.queue_draw();
            }
            let cursor = at.and_then(|at| {
                if board.handle_at(at).is_some() {
                    return Some("crosshair");
                }
                board.corner_at(at).map(|(_, right, lower)| if right == lower { "nwse-resize" } else { "nesw-resize" })
            });
            board.set_cursor_from_name(cursor);
        };
        let board = self.downgrade();
        motion.connect_motion(move |_, x, y| board.upgrade().iter().for_each(|b| moved(b, Some((x, y)))));
        let board = self.downgrade();
        motion.connect_leave(move |_| board.upgrade().iter().for_each(|b| moved(b, None)));
        self.add_controller(motion);
    }

    /// The card whose handles show: also a little outside it, where half of
    /// each handle is.
    fn hovered(&self, at: Point) -> Option<String> {
        if let Some((card, _)) = self.handle_at(at) {
            return Some(card);
        }
        self.card_at(at).filter(|id| !self.is_group(id))
    }

    fn listen_to_drags(&self) {
        let press = Rc::new(RefCell::new(Press::default()));
        let drag = gtk::GestureDrag::new();
        drag.set_button(0);
        drag.set_propagation_phase(gtk::PropagationPhase::Capture);

        let (board, p) = (self.downgrade(), press.clone());
        drag.connect_drag_begin(move |gesture, x, y| {
            let Some(board) = board.upgrade() else { return };
            p.replace(Press::default());
            board.imp().by_key.set(false);
            board.stop_gliding();
            let middle = gesture.current_button() == gtk::gdk::BUTTON_MIDDLE;
            if !middle && gesture.current_button() > 1 {
                gesture.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            let state = gesture.current_event_state();
            let started = if middle {
                Press { drag: Some(Drag::Pan(board.camera())), ..Press::default() }
            } else {
                board.press((x, y), state)
            };
            // A widget in the card that wants the focus takes it after this.
            board.grab_focus();
            p.replace(started);
        });
        let (board, p) = (self.downgrade(), press.clone());
        drag.connect_drag_update(move |gesture, dx, dy| {
            let (Some(board), Some(start)) = (board.upgrade(), gesture.start_point()) else { return };
            let mut press = p.borrow_mut();
            if !press.moving {
                if dx.hypot(dy) < 4.0 {
                    return;
                }
                press.moving = true;
                let Some(drag) = press.drag.take() else { return };
                gesture.set_state(gtk::EventSequenceState::Claimed);
                board.imp().drag.replace(Some(drag));
                board.emit(BoardEvent::Dragging);
            }
            board.dragged(start, (dx, dy));
        });
        let board = self.downgrade();
        drag.connect_drag_end(move |gesture, dx, dy| {
            let (Some(board), Some(start)) = (board.upgrade(), gesture.start_point()) else { return };
            let ended = press.take();
            if ended.moving {
                board.dropped((start.0 + dx, start.1 + dy));
            } else if let Some(card) = ended.alone {
                board.select(Selection::card(&card));
            }
        });
        let board = self.downgrade();
        drag.connect_cancel(move |_, _| board.upgrade().iter().for_each(Board::cancel_drag));
        self.add_controller(drag);

        let click = gtk::GestureClick::new();
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let board = self.downgrade();
        click.connect_pressed(move |gesture, presses, x, y| {
            let Some(board) = board.upgrade().filter(|b| b.imp().editable.get()) else { return };
            if presses != 2 || board.handle_at((x, y)).is_some() || board.corner_at((x, y)).is_some() {
                return;
            }
            let i = board.imp();
            let card = board.card_at((x, y)).filter(|id| !board.is_group(id));
            let event = match card {
                Some(id) => {
                    let is_text = i.now.borrow().node(&id).is_some_and(|n| n.node_type == NodeType::Text);
                    is_text.then_some(BoardEvent::EditText(id))
                }
                None => board.edge_at((x, y)).map(BoardEvent::EditLabel),
            };
            if let Some(event) = event {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                board.emit(event);
            }
        });
        self.add_controller(click);
    }

    /// Select what is pressed and say what a drag would do from here.
    fn press(&self, at: Point, state: ModifierType) -> Press {
        let i = self.imp();
        let of = |drag| Press { drag: Some(drag), ..Press::default() };
        if !i.editable.get() {
            return of(Drag::Pan(self.camera()));
        }
        let before = || Box::new(self.canvas());
        if let Some((card, right, lower)) = self.corner_at(at) {
            return of(Drag::Resize { card, right, lower, before: before() });
        }
        if let Some((card, side)) = self.handle_at(at) {
            return of(Drag::Connect { card, side, to: at });
        }
        let adding = state.intersects(ModifierType::CONTROL_MASK | ModifierType::META_MASK);
        let card = self.card_at(at);
        let edge = self.edge_at(at);
        // An edge lies over a group, under any other card.
        let on_card = card.filter(|id| edge.is_none() || !self.is_group(id));
        let mut selection = self.selection();
        let boxed = state.contains(ModifierType::SHIFT_MASK) && on_card.as_ref().is_none_or(|id| self.is_group(id));
        if boxed {
            return of(Drag::Select { from: at, to: at, with: selection });
        }
        if let Some(id) = on_card {
            let mut alone = None;
            if adding || state.contains(ModifierType::SHIFT_MASK) {
                if !selection.cards.remove(&id) {
                    selection.cards.insert(id.clone());
                }
            } else if !selection.cards.contains(&id) {
                selection = Selection::card(&id);
            } else if selection.cards.len() + selection.edges.len() > 1 {
                alone = Some(id.clone());
            }
            let cards = with_contents(&i.now.borrow().nodes, &selection.cards);
            let drag = selection.cards.contains(&id).then(|| Drag::Move { cards, before: before() });
            self.select(selection);
            return Press { drag, alone, moving: false };
        }
        if let Some(id) = edge {
            if !adding {
                selection = Selection::edge(&id);
            } else if !selection.edges.remove(&id) {
                selection.edges.insert(id);
            }
            self.select(selection);
            return Press::default();
        }
        if !adding {
            self.select(Selection::default());
        }
        of(Drag::Pan(self.camera()))
    }

    fn dragged(&self, start: Point, (dx, dy): Point) {
        let i = self.imp();
        let zoom = self.camera().zoom;
        let (bx, by) = (dx / zoom, dy / zoom);
        let mut drag = i.drag.borrow_mut();
        match &mut *drag {
            None => return,
            Some(Drag::Pan(from)) => {
                let to = Camera { x: from.x + dx, y: from.y + dy, ..*from };
                drop(drag);
                return self.set_camera(to);
            }
            Some(Drag::Move { cards, before }) => {
                let mut now = i.now.borrow_mut();
                for (node, was) in now.nodes.iter_mut().zip(&before.nodes).filter(|(n, _)| cards.contains(&n.id)) {
                    // Whole pixels, the same for all, so that nothing shifts inside a group.
                    (node.x, node.y) = (was.x + bx.round(), was.y + by.round());
                }
            }
            Some(Drag::Resize { card, right, lower, before }) => {
                let mut now = i.now.borrow_mut();
                let (Some(was), Some(node)) = (before.node(card), now.nodes.iter_mut().find(|n| n.id == *card)) else {
                    return;
                };
                let least = if was.node_type == NodeType::Group { LEAST_GROUP } else { LEAST_CARD };
                (node.x, node.width) = resized(was.x, was.width, bx.round(), *right, least.0);
                (node.y, node.height) = resized(was.y, was.height, by.round(), *lower, least.1);
            }
            Some(Drag::Connect { to, .. }) => *to = (start.0 + dx, start.1 + dy),
            Some(Drag::Select { from, to, with }) => {
                *to = (start.0 + dx, start.1 + dy);
                let camera = self.camera();
                let area = Frame::between(camera.to_board(*from), camera.to_board(*to));
                let mut selection = with.clone();
                let now = i.now.borrow();
                let inside = now.nodes.iter().filter(|n| match n.node_type {
                    // A group is easily touched by accident: all of it.
                    NodeType::Group => {
                        let f = frame_of(n);
                        area.has((f.x, f.y)) && area.has((f.x + f.w, f.y + f.h))
                    }
                    _ => area.meets(&frame_of(n)),
                });
                selection.cards.extend(inside.map(|n| n.id.clone()));
                drop((now, drag));
                self.select(selection);
                return self.queue_draw();
            }
        }
        drop(drag);
        self.move_edge_labels();
        self.queue_allocate();
        self.queue_draw();
    }

    fn dropped(&self, at: Point) {
        let i = self.imp();
        // The target's handles show only while the drag lasts.
        let target = self.handle_at(at);
        let Some(drag) = i.drag.take() else { return };
        match drag {
            Drag::Move { before, .. } | Drag::Resize { before, .. } => {
                if *before != *i.now.borrow() {
                    i.undo.borrow_mut().push(*before);
                    self.sync();
                    self.emit(BoardEvent::Changed);
                }
            }
            Drag::Connect { card, side, .. } => {
                if let Some((to, to_side)) = target.filter(|(to, _)| *to != card) {
                    let edge = new_edge((&card, side.id()), (&to, to_side.id()));
                    let selected = Selection::edge(&edge.id);
                    self.change(|canvas| canvas.edges.push(edge));
                    self.select(selected);
                }
            }
            Drag::Pan(_) | Drag::Select { .. } => {}
        }
        self.queue_draw();
        self.emit(BoardEvent::Dragging);
    }

    /// Put everything back where the drag took it from.
    pub(super) fn cancel_drag(&self) {
        let i = self.imp();
        let Some(drag) = i.drag.take() else { return };
        if let Drag::Move { before, .. } | Drag::Resize { before, .. } = drag {
            i.now.replace(*before);
            self.move_edge_labels();
        }
        self.queue_allocate();
        self.queue_draw();
        self.emit(BoardEvent::Dragging);
    }

    fn listen_to_wheel(&self) {
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        let board = self.downgrade();
        wheel.connect_scroll(move |wheel, dx, dy| {
            let Some(board) = board.upgrade() else { return glib::Propagation::Proceed };
            let unit = if wheel.unit() == gtk::gdk::ScrollUnit::Wheel { NOTCH } else { 1.0 };
            let (dx, dy) = (dx * unit, dy * unit);
            let state = wheel.current_event_state();
            let camera = board.camera();
            board.stop_gliding();
            if state.contains(ModifierType::CONTROL_MASK) {
                let (w, h) = board.size();
                let at = board.imp().pointer.get().unwrap_or((w / 2.0, h / 2.0));
                board.set_camera(camera.zoomed(wheel_factor(dy), at, ZOOM));
            } else {
                let (dx, dy) = if state.contains(ModifierType::SHIFT_MASK) && dx == 0.0 { (dy, 0.0) } else { (dx, dy) };
                board.set_camera(Camera { x: camera.x - dx, y: camera.y - dy, ..camera });
            }
            // Also at its limits: the interface's zoom must not take over.
            glib::Propagation::Stop
        });
        self.add_controller(wheel);
    }

    fn listen_to_pinch(&self) {
        let pinch = gtk::GestureZoom::new();
        pinch.set_propagation_phase(gtk::PropagationPhase::Capture);
        let start = Rc::new(Cell::new(Camera::default()));
        let (board, s) = (self.downgrade(), start.clone());
        pinch.connect_begin(move |gesture, _| {
            if let Some(board) = board.upgrade() {
                board.cancel_drag();
                s.set(board.camera());
                gesture.set_state(gtk::EventSequenceState::Claimed);
            }
        });
        let board = self.downgrade();
        pinch.connect_scale_changed(move |gesture, scale| {
            if let (Some(board), Some(at)) = (board.upgrade(), gesture.bounding_box_center()) {
                board.set_camera(start.get().zoomed(scale, at, ZOOM));
            }
        });
        self.add_controller(pinch);
    }

    fn listen_to_keys(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let board = self.downgrade();
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(board) = board.upgrade() else { return glib::Propagation::Proceed };
            board.imp().by_key.set(true);
            if board.key(key, state) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
        self.add_controller(keys);
    }

    fn key(&self, key: Key, state: ModifierType) -> bool {
        let i = self.imp();
        let (ctrl, shift) = (state.contains(ModifierType::CONTROL_MASK), state.contains(ModifierType::SHIFT_MASK));
        if state.intersects(ModifierType::ALT_MASK | ModifierType::META_MASK) {
            return false;
        }
        let far = if shift { 20.0 } else { 5.0 };
        let arrow = match key {
            Key::Left | Key::KP_Left => Some((-far, 0.0)),
            Key::Right | Key::KP_Right => Some((far, 0.0)),
            Key::Up | Key::KP_Up => Some((0.0, -far)),
            Key::Down | Key::KP_Down => Some((0.0, far)),
            _ => None,
        };
        let selection = self.selection();
        if let Some((dx, dy)) = arrow.filter(|_| !ctrl) {
            if selection.cards.is_empty() || !i.editable.get() {
                let camera = self.camera();
                self.set_camera(Camera { x: camera.x - dx * 8.0, y: camera.y - dy * 8.0, ..camera });
            } else {
                let cards = with_contents(&i.now.borrow().nodes, &selection.cards);
                self.change(|canvas| {
                    for node in canvas.nodes.iter_mut().filter(|n| cards.contains(&n.id)) {
                        (node.x, node.y) = (node.x + dx, node.y + dy);
                    }
                });
            }
            return true;
        }
        if !i.editable.get() {
            return false;
        }
        match key {
            Key::Delete | Key::KP_Delete | Key::BackSpace if !ctrl && !selection.is_empty() => self.delete_selected(),
            Key::Escape if i.drag.borrow().is_some() => self.cancel_drag(),
            Key::Escape if !selection.is_empty() => self.select(Selection::default()),
            Key::a | Key::A if ctrl && !shift => {
                let now = i.now.borrow();
                let all = Selection {
                    cards: now.nodes.iter().map(|n| n.id.clone()).collect(),
                    edges: now.edges.iter().map(|e| e.id.clone()).collect(),
                };
                drop(now);
                self.select(all);
            }
            Key::z | Key::Z if ctrl && shift => self.redo(),
            Key::z if ctrl => self.undo(),
            Key::y if ctrl => self.redo(),
            Key::F2 => self.edit_selected(),
            // Only from the board itself: Enter on a link or button is theirs.
            Key::Return | Key::KP_Enter if self.has_focus() => self.edit_selected(),
            _ => return false,
        }
        true
    }

    pub fn delete_selected(&self) {
        let gone = self.selection();
        self.change(|canvas| *canvas = without(canvas, &gone));
        self.grab_focus();
    }

    /// The text of the one selected card, or the label of the one edge.
    pub fn edit_selected(&self) {
        let selection = self.selection();
        if let Some(id) = selection.only_edge() {
            self.emit(BoardEvent::EditLabel(id.into()));
        } else if let Some(id) = selection.only_card()
            && self.imp().now.borrow().node(id).is_some_and(|n| n.node_type == NodeType::Text)
        {
            self.emit(BoardEvent::EditText(id.into()));
        }
    }

    /// Tab goes from card to card: the one that has the focus is selected.
    pub(super) fn follow_focus(&self, card: &gtk::Box, id: &str) {
        let focus = gtk::EventControllerFocus::new();
        let (board, id) = (self.downgrade(), id.to_owned());
        focus.connect_enter(move |_| {
            let Some(board) = board.upgrade() else { return };
            let i = board.imp();
            if i.by_key.get() && i.editable.get() && !i.selection.borrow().cards.contains(&id) {
                board.select(Selection::card(&id));
            }
        });
        card.add_controller(focus);
    }
}

/// One direction of a resize: where the card begins and how long it is.
fn resized(at: f64, size: f64, by: f64, far_side: bool, least: f64) -> (f64, f64) {
    if far_side {
        return (at, (size + by).max(least));
    }
    let size_now = (size - by).max(least);
    (at + size - size_now, size_now)
}

#[cfg(test)]
mod tests {
    use super::resized;

    #[test]
    fn a_resize_keeps_the_other_side_and_a_least_size() {
        assert_eq!(resized(137.0, 100.0, 20.0, true, 40.0), (137.0, 120.0));
        assert_eq!(resized(137.0, 100.0, 20.0, false, 40.0), (157.0, 80.0));
        assert_eq!(resized(137.0, 100.0, -200.0, true, 40.0), (137.0, 40.0));
        assert_eq!(resized(137.0, 100.0, 200.0, false, 40.0), (197.0, 40.0));
    }
}
