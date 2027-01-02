//! What the pointer and the keys do on the board. The whole board takes them
//! and looks itself what is under the pointer; only links and edge labels are
//! elements of their own.

use std::collections::HashMap;

use cerbo_core::canvas::{Canvas, Edge, Node};
use cerbruno_shell::Shell;
use rune::{Drag, Key, KeyEvent, MagnifyEvent, Mods, Phase, Tx, WheelEvent};

use super::board::{self, Curve, Picked, Rect, Side};
use super::camera::Camera;
use super::cards::new_id;
use super::{Canvases, dialogs, editing, state, state_mut, view};

/// So far a press may move and is no drag yet, in points on screen.
const STILL: f32 = 3.0;
/// How near to a handle or a line the pointer has to be, in points on screen.
const NEAR: f64 = 8.0;
/// The same for a finger, which covers what it points at.
const NEAR_FINGER: f64 = 22.0;
/// A finger that moves the board should seldom catch a line.
const NEAR_LINE: f64 = 12.0;
/// How near to the handle of another card a new edge has to end.
const CATCH: f64 = 20.0;

/// The side or corner of a card that is pulled: -1 for left and top, 1 for
/// right and bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grip {
    pub x: i8,
    pub y: i8,
}

impl Grip {
    pub const CORNERS: [Grip; 4] = [
        Grip { x: -1, y: -1 },
        Grip { x: 1, y: -1 },
        Grip { x: -1, y: 1 },
        Grip { x: 1, y: 1 },
    ];

    pub fn name(self) -> &'static str {
        match (self.x, self.y) {
            (-1, -1) => "top-left",
            (1, -1) => "top-right",
            (-1, 1) => "bottom-left",
            (1, 1) => "bottom-right",
            (-1, _) => "left",
            (1, _) => "right",
            (_, -1) => "top",
            _ => "bottom",
        }
    }

    /// The place of a corner.
    pub fn of(self, card: Rect) -> [f64; 2] {
        let along = |start: f64, length: f64, end: i8| start + if end > 0 { length } else { 0.0 };
        [along(card.x, card.w, self.x), along(card.y, card.h, self.y)]
    }
}

/// What a press on the board began.
pub struct Gesture {
    does: Does,
    /// The board and the view before it, to put them back.
    pub before: Canvas,
    camera: Camera,
    /// What was selected before a finger came down; none for a mouse.
    touch: Option<Picked>,
    /// The pointer went far enough for a drag.
    moved: bool,
}

pub enum Does {
    Pan,
    Move,
    Resize {
        card: String,
        grip: Grip,
    },
    /// A new edge from the side of a card to where the pointer is.
    Connect {
        from: String,
        side: Side,
        to: [f64; 2],
    },
    /// A box to select with, between two corners.
    Select {
        from: [f64; 2],
        to: [f64; 2],
    },
}

impl Canvases {
    pub fn does(&self) -> Option<&Does> {
        self.gesture.as_ref().map(|g| &g.does)
    }

    /// Whether the side handles of a card are shown.
    pub fn has_handles(&self, card: &Node) -> bool {
        let wanted = self.selected.cards.contains(&card.id)
            || self.hovered.as_ref() == Some(&card.id)
            || matches!(self.does(), Some(Does::Connect { .. }));
        wanted && !board::is_group(card)
    }
}

/// End the gesture as if it never was. When a second finger ends that of the
/// first, the view stays, or the board would jump under the fingers.
pub fn put_back(d: &mut Canvases) {
    let Some(gesture) = d.gesture.take() else {
        return;
    };
    d.board = gesture.before;
    match gesture.touch {
        Some(selected) => {
            d.selected = selected;
            d.selected.keep_in(&d.board);
        }
        None => d.camera = gesture.camera,
    }
}

pub fn on_drag(s: &mut Shell, drag: &mut Drag, tx: &mut Tx) {
    let at = [f64::from(drag.x), f64::from(drag.y)];
    match drag.phase {
        Phase::Down => {
            press(s, at, drag);
            // The keys are about what is selected here.
            tx.focus(view::KEY, false);
        }
        Phase::Move => {
            let far = drag.dx.abs().max(drag.dy.abs()) > STILL;
            let start = [f64::from(drag.start_x), f64::from(drag.start_y)];
            pull(state_mut(s), start, at, far);
        }
        Phase::Up if drag.cancelled() => put_back(state_mut(s)),
        Phase::Up => release(s, at, drag.clicks, tx),
    }
}

fn press(s: &mut Shell, at: [f64; 2], drag: &Drag) {
    let editing = editing(s);
    let d = state_mut(s);
    let place = d.camera.to_board(at);
    let touch = drag.touch().then(|| d.selected.clone());
    let does = if editing {
        let reach = Reach {
            zoom: d.camera.zoom,
            finger: drag.touch(),
        };
        begin(d, place, reach, drag.press_mods(), drag.clicks)
    } else {
        Does::Pan
    };
    d.gesture = Some(Gesture {
        does,
        before: d.board.clone(),
        camera: d.camera,
        touch,
        moved: false,
    });
}

/// How near to something a press has to be, on the board.
#[derive(Clone, Copy)]
struct Reach {
    zoom: f64,
    finger: bool,
}

impl Reach {
    /// To a handle or corner. The middle of a card stays free for a finger,
    /// however small the card is drawn.
    fn to_handle(self, card: Rect) -> f64 {
        let mouse = NEAR / self.zoom;
        if self.finger {
            (NEAR_FINGER / self.zoom).min((card.w.min(card.h) / 4.0).max(mouse))
        } else {
            mouse
        }
    }

    fn to_line(self) -> f64 {
        (if self.finger { NEAR_LINE } else { NEAR }) / self.zoom
    }
}

/// What a press at `at` begins in edit mode; it selects what is there.
fn begin(d: &mut Canvases, at: [f64; 2], reach: Reach, mods: Mods, clicks: u32) -> Does {
    let more = mods.shift || mods.cmd;
    // The cards from the top, each with its handles.
    let cards = d.board.nodes.iter().rev().filter(|n| !board::is_group(n));
    for card in cards {
        let rect = Rect::of(card);
        let near = reach.to_handle(rect);
        if let Some(grip) = grip_at(d, card, at, near) {
            let card = card.id.clone();
            return Does::Resize { card, grip };
        }
        // A finger has no hover that shows the handles before it comes down.
        let handles = if reach.finger {
            d.selected.cards.contains(&card.id)
        } else {
            d.has_handles(card)
        };
        if handles && let Some(side) = side_at(rect, at, near) {
            let from = card.id.clone();
            return Does::Connect { from, side, to: at };
        }
        if rect.holds(at, 0.0) {
            let id = card.id.clone();
            pick(d, Picked::card(&id), more, clicks);
            return Does::Move;
        }
    }
    let on =
        |edge: &&Edge| Curve::of(&d.board, edge).is_some_and(|c| c.distance(at) <= reach.to_line());
    if let Some(id) = d.board.edges.iter().rev().find(on).map(|e| e.id.clone()) {
        pick(d, Picked::edge(&id), more, clicks);
        return Does::Pan;
    }
    for group in board::groups(&d.board).into_iter().rev() {
        let near = reach.to_handle(Rect::of(group));
        if let Some(grip) = grip_at(d, group, at, near) {
            let card = group.id.clone();
            return Does::Resize { card, grip };
        }
        if Rect::of(group).holds(at, 0.0) {
            let id = group.id.clone();
            pick(d, Picked::card(&id), more, clicks);
            return Does::Move;
        }
    }
    if mods.shift {
        return Does::Select { from: at, to: at };
    }
    d.selected = Picked::default();
    Does::Pan
}

/// Select `one`; with `more` add it to the selection or take it out. A card of
/// several selected ones keeps them, so that they can be dragged together.
pub fn pick(d: &mut Canvases, one: Picked, more: bool, clicks: u32) {
    let has = d.selected.cards.is_superset(&one.cards) && d.selected.edges.is_superset(&one.edges);
    if !more {
        if !has || clicks > 1 {
            d.selected = one;
        }
    } else if has {
        d.selected.cards.retain(|id| !one.cards.contains(id));
        d.selected.edges.retain(|id| !one.edges.contains(id));
    } else {
        d.selected.cards.extend(one.cards);
        d.selected.edges.extend(one.edges);
    }
}

/// The corner or side of a selected card at `at`.
fn grip_at(d: &Canvases, card: &Node, at: [f64; 2], near: f64) -> Option<Grip> {
    let rect = Rect::of(card);
    if !d.selected.cards.contains(&card.id) || !rect.holds(at, near) {
        return None;
    }
    let end = |at: f64, start: f64, length: f64, near: f64| {
        if (at - start).abs() <= near {
            -1
        } else {
            i8::from((at - start - length).abs() <= near)
        }
    };
    let corner = Grip {
        x: end(at[0], rect.x, rect.w, near),
        y: end(at[1], rect.y, rect.h, near),
    };
    if corner.x != 0 && corner.y != 0 {
        return Some(corner);
    }
    // The line around the card is thinner, and its middle starts an edge.
    if d.has_handles(card) && side_at(rect, at, near).is_some() {
        return None;
    }
    let line = Grip {
        x: end(at[0], rect.x, rect.w, near / 2.0),
        y: end(at[1], rect.y, rect.h, near / 2.0),
    };
    (line.x != 0 || line.y != 0).then_some(line)
}

fn side_at(card: Rect, at: [f64; 2], near: f64) -> Option<Side> {
    let far = |side: Side| {
        let [x, y] = card.side(side);
        (at[0] - x).hypot(at[1] - y)
    };
    let nearest = Side::ALL
        .into_iter()
        .min_by(|a, b| far(*a).total_cmp(&far(*b)));
    nearest.filter(|side| far(*side) <= near)
}

/// The card and the side of it that an edge from `from` ends at when it is let
/// go at `at`: any place on a card, or near one of its handles.
pub fn target(board: &Canvas, from: &str, at: [f64; 2]) -> Option<(String, Side)> {
    let cards = || {
        let others = board.nodes.iter().rev();
        others.filter(|n| !board::is_group(n) && n.id != from)
    };
    let under = cards().find(|n| Rect::of(n).holds(at, 0.0));
    if let Some(card) = under {
        let side = side_at(Rect::of(card), at, f64::MAX)?;
        return Some((card.id.clone(), side));
    }
    cards().find_map(|n| Some((n.id.clone(), side_at(Rect::of(n), at, CATCH)?)))
}

fn pull(d: &mut Canvases, start: [f64; 2], at: [f64; 2], far: bool) {
    let Some(gesture) = &mut d.gesture else {
        return;
    };
    gesture.moved |= far;
    if !gesture.moved {
        return;
    }
    let by = [at[0] - start[0], at[1] - start[1]];
    let zoom = gesture.camera.zoom;
    let on_board = [by[0] / zoom, by[1] / zoom];
    match &mut gesture.does {
        Does::Pan => {
            d.camera.x = gesture.camera.x + by[0];
            d.camera.y = gesture.camera.y + by[1];
        }
        Does::Move => {
            move_cards(&mut d.board, &gesture.before, &d.selected, on_board);
        }
        Does::Resize { card, grip } => {
            let old = board::node(&gesture.before, card);
            let new = d.board.nodes.iter_mut().find(|n| n.id == *card);
            if let (Some(old), Some(new)) = (old, new) {
                resize(new, old, *grip, on_board);
            }
        }
        Does::Connect { to, .. } | Does::Select { to, .. } => *to = d.camera.to_board(at),
    }
}

/// Whole pixels; a card that did not move keeps what the file has.
fn moved(from: f64, by: f64) -> f64 {
    if by == 0.0 { from } else { (from + by).round() }
}

/// Put the selected cards, and what lies in the selected groups, `by` from
/// where they were.
fn move_cards(board: &mut Canvas, before: &Canvas, selected: &Picked, by: [f64; 2]) {
    let carried = board::carried(before, &selected.cards);
    // Another client may have added or deleted cards meanwhile.
    let old: HashMap<_, _> = before.nodes.iter().map(|n| (&n.id, n)).collect();
    for card in &mut board.nodes {
        if let Some(old) = old.get(&card.id).filter(|_| carried.contains(&card.id)) {
            card.x = moved(old.x, by[0]);
            card.y = moved(old.y, by[1]);
        }
    }
}

fn resize(card: &mut Node, old: &Node, grip: Grip, by: [f64; 2]) {
    let [narrowest, lowest] = if board::is_group(old) {
        [80.0, 60.0]
    } else {
        [40.0, 30.0]
    };
    let along = |start: f64, length: f64, end: i8, by: f64, least: f64| match end {
        0 => (start, length),
        1 => (start, moved(length, by).max(least)),
        _ => {
            let moved = moved(start, by).min(start + length - least);
            (moved, start + length - moved)
        }
    };
    (card.x, card.width) = along(old.x, old.width, grip.x, by[0], narrowest);
    (card.y, card.height) = along(old.y, old.height, grip.y, by[1], lowest);
}

fn release(s: &mut Shell, at: [f64; 2], clicks: u32, tx: &mut Tx) {
    let editing = editing(s);
    let d = state_mut(s);
    let Some(gesture) = d.gesture.take() else {
        return;
    };
    if !gesture.moved {
        if editing && clicks == 2 && d.selected.len() == 1 {
            dialogs::edit_selected(s, tx);
        }
        return;
    }
    match gesture.does {
        Does::Pan => {}
        Does::Move | Does::Resize { .. } => d.touched = true,
        Does::Connect { from, side, .. } => {
            let at = d.camera.to_board(at);
            let end = target(&d.board, &from, at);
            // The card may have been deleted elsewhere meanwhile.
            let end = end.filter(|_| board::node(&d.board, &from).is_some());
            if let Some((to, to_side)) = end {
                connect(d, (from, side), (to, to_side));
            }
        }
        Does::Select { from, to } => {
            let frame = Rect::between(from, to);
            let cards = d.board.nodes.iter();
            let cards = cards.filter(|n| Rect::of(n).meets(frame));
            d.selected = Picked {
                cards: cards.map(|n| n.id.clone()).collect(),
                ..Picked::default()
            };
        }
    }
}

fn connect(d: &mut Canvases, from: (String, Side), to: (String, Side)) {
    let edge = Edge {
        id: new_id(),
        from_node: from.0,
        from_side: Some(from.1.name().to_owned()),
        from_end: None,
        to_node: to.0,
        to_side: Some(to.1.name().to_owned()),
        to_end: None,
        color: None,
        label: None,
        extra: Default::default(),
    };
    let ends = |e: &Edge| {
        let sides = (e.from_side.clone(), e.to_side.clone());
        (e.from_node.clone(), e.to_node.clone(), sides)
    };
    if !d.board.edges.iter().any(|e| ends(e) == ends(&edge)) {
        d.board.edges.push(edge);
        d.touched = true;
    }
}

/// Scrolling moves the board.
pub fn on_wheel(s: &mut Shell, ev: WheelEvent, _: &mut Tx) -> bool {
    let d = state_mut(s);
    if d.gesture.is_none() {
        d.camera.x += f64::from(ev.dx);
        d.camera.y += f64::from(ev.dy);
    }
    true
}

/// A pinch, or the wheel with Ctrl, zooms toward the pointer.
pub fn on_magnify(s: &mut Shell, ev: MagnifyEvent, _: &mut Tx) -> bool {
    let d = state_mut(s);
    if d.gesture.is_none() {
        let at = [f64::from(ev.x), f64::from(ev.y)];
        d.camera = d.camera.zoomed(factor(&ev), at);
    }
    true
}

/// The same over the bar above the board.
pub fn on_magnify_above(s: &mut Shell, mut ev: MagnifyEvent, tx: &mut Tx) -> bool {
    ev.y = 0.0;
    on_magnify(s, ev, tx)
}

fn factor(ev: &MagnifyEvent) -> f64 {
    let delta = f64::from(ev.delta);
    let pixels = match ev.ticks {
        Some(ticks) => f64::from(ticks) * 100.0,
        // Rune divides the pixels of a touchpad by this.
        None if ev.wheel => delta * 200.0,
        None => return (1.0 + delta).max(0.1),
    };
    (pixels * 0.002).exp2()
}

/// Zoom around the middle of the board.
pub fn zoom(s: &mut Shell, factor: f64) {
    let d = state_mut(s);
    let [w, h] = d.area.unwrap_or_default();
    d.camera = d.camera.zoomed(factor, [w / 2.0, h / 2.0]);
}

pub fn delete_selected(s: &mut Shell) {
    let d = state_mut(s);
    if d.selected.len() > 0 {
        board::remove(&mut d.board, &std::mem::take(&mut d.selected));
        d.touched = true;
    }
}

/// The keys of what is selected on the board. With nothing selected they are
/// left to the commands of the app.
pub fn on_key(s: &mut Shell, ev: &KeyEvent, _: &mut Tx) -> bool {
    let nothing = state(s).selected.len() == 0;
    if !editing(s) || nothing || ev.mods.cmd || ev.mods.alt {
        return false;
    }
    if state(s).gesture.is_some() {
        // Not in the middle of a drag, and not for the whole canvas either.
        return matches!(ev.key, Key::Delete | Key::Backspace);
    }
    let step = if ev.mods.shift { 20.0 } else { 5.0 };
    let by = match ev.key {
        Key::Delete | Key::Backspace => {
            delete_selected(s);
            return true;
        }
        Key::Escape => {
            state_mut(s).selected = Picked::default();
            return true;
        }
        Key::Left => [-step, 0.0],
        Key::Right => [step, 0.0],
        Key::Up => [0.0, -step],
        Key::Down => [0.0, step],
        _ => return false,
    };
    let d = state_mut(s);
    let before = d.board.clone();
    move_cards(&mut d.board, &before, &d.selected, by);
    d.touched = true;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::cards::{New, new_card};

    fn card() -> Node {
        // 250 × 60 at 0, 0.
        new_card(New::Text("Idea".into()), [125.0, 30.0], "a".into())
    }

    #[test]
    fn a_card_is_pulled_at_its_corners() {
        let sized = |grip, by| {
            let mut now = card();
            resize(&mut now, &card(), grip, by);
            [now.x, now.y, now.width, now.height]
        };
        let [top_left, .., bottom_right] = Grip::CORNERS;
        assert_eq!(sized(bottom_right, [13.4, 7.0]), [0.0, 0.0, 263.0, 67.0]);
        assert_eq!(sized(top_left, [13.4, -7.0]), [13.0, -7.0, 237.0, 67.0]);
        // Not smaller than it can be read, and the other side stays.
        assert_eq!(
            sized(bottom_right, [-900.0, -900.0]),
            [0.0, 0.0, 40.0, 30.0]
        );
        assert_eq!(sized(top_left, [900.0, 900.0]), [210.0, 30.0, 40.0, 30.0]);
        assert_eq!(
            sized(Grip { x: 1, y: 0 }, [10.0, 10.0]),
            [0.0, 0.0, 260.0, 60.0]
        );
    }

    #[test]
    fn a_group_stays_larger() {
        let mut group = card();
        group.node_type = cerbo_core::canvas::NodeType::Group;
        let mut now = group.clone();
        resize(&mut now, &group, Grip::CORNERS[3], [-900.0, -900.0]);
        assert_eq!([now.width, now.height], [80.0, 60.0]);
    }

    #[test]
    fn the_wheel_zooms_by_its_pixels() {
        let mut ev = MagnifyEvent::new(0.2);
        (ev.wheel, ev.ticks) = (true, Some(1.0));
        assert!((factor(&ev) - 2f64.powf(0.2)).abs() < 1e-6);
        (ev.delta, ev.ticks) = (-0.5, None);
        assert!((factor(&ev) - 2f64.powf(-0.2)).abs() < 1e-6);
        assert!((factor(&MagnifyEvent::new(0.25)) - 1.25).abs() < 1e-6);
    }
}
