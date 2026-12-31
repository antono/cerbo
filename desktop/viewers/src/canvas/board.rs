//! The board: cards and labels are widgets, so their text, links and buttons
//! are GTK's; edges, dots and handles are drawn. One transform places all.

mod draw;
mod input;

use super::card::Card;
use super::geometry::{Curve, Side, edge_curve, frame_of, side_point};
use super::model::{Selection, Undo, draw_order};
use super::text::label_iri;
use crate::ToggleClass;
use crate::camera::{Camera, Frame, Point};
use adw::prelude::*;
use adw::subclass::prelude::*;
use cerbo_core::canvas::{Canvas, NodeType};
use gtk::{glib, graphene, gsk, pango};
use input::Drag;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

pub use super::card::Env;

/// The board's own zoom, not the interface's.
pub const ZOOM: (f64, f64) = (0.05, 4.0);
/// A handle in pixels of the window, to see and to hit.
const HANDLE: f64 = 5.0;
const REACH: f64 = 10.0;
/// Boards with more cards keep only those near the view as widgets.
const MANY: usize = 200;

/// What the viewer hears of the board.
#[derive(Debug, Clone, PartialEq)]
pub enum BoardEvent {
    /// The person changed the board.
    Changed,
    Selected,
    /// Asked to edit a card's text or an edge's label, by id.
    EditText(String),
    EditLabel(String),
    /// The first change of a drag, or its end.
    Dragging,
}

#[derive(Clone)]
struct EdgeLabel {
    label: gtk::Label,
    at: Point,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Board {
        pub now: RefCell<Canvas>,
        pub env: RefCell<Option<Rc<Env>>>,
        pub camera: Cell<Camera>,
        pub editable: Cell<bool>,
        pub selection: RefCell<Selection>,
        pub undo: RefCell<Undo>,
        pub cards: RefCell<HashMap<String, Card>>,
        pub(super) group_labels: RefCell<HashMap<String, gtk::Label>>,
        pub(super) edge_labels: RefCell<HashMap<String, EdgeLabel>>,
        pub(super) drag: RefCell<Option<Drag>>,
        pub pointer: Cell<Option<Point>>,
        /// The card under the pointer: it offers its handles.
        pub hover: RefCell<Option<String>>,
        /// Show everything as soon as the board has a size.
        pub fit_pending: Cell<bool>,
        pub sync_pending: Cell<bool>,
        pub motion: RefCell<Option<adw::TimedAnimation>>,
        pub on_event: OnceCell<Box<dyn Fn(BoardEvent)>>,
        /// The last thing pressed was a key: the focus moves by Tab.
        pub by_key: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Board {
        const NAME: &'static str = "CerboCanvasBoard";
        type Type = super::Board;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("canvasboard");
            class.set_accessible_role(gtk::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for Board {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().set_overflow(gtk::Overflow::Hidden);
            self.obj().listen();
        }

        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Board {
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let board = self.obj();
            if self.fit_pending.get() && width > 1 && height > 1 {
                self.fit_pending.set(false);
                self.camera.set(board.fit_camera((f64::from(width), f64::from(height))));
                board.sync_soon();
            }
            board.place();
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.obj().draw(snapshot);
        }
    }
}

glib::wrapper! {
    pub struct Board(ObjectSubclass<imp::Board>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Board {
    pub fn new(on_event: impl Fn(BoardEvent) + 'static) -> Self {
        let board: Self = glib::Object::builder()
            .property("name", "canvas-board")
            .property("hexpand", true)
            .property("vexpand", true)
            .property("focusable", true)
            .build();
        board.update_property(&[gtk::accessible::Property::Label("Canvas")]);
        let _ = board.imp().on_event.set(Box::new(on_event));
        board
    }

    fn emit(&self, event: BoardEvent) {
        if let Some(on_event) = self.imp().on_event.get() {
            on_event(event);
        }
    }

    /// The board on screen, which the last save may not have yet.
    pub fn canvas(&self) -> Canvas {
        self.imp().now.borrow().clone()
    }

    pub fn is_empty(&self) -> bool {
        self.imp().now.borrow().nodes.is_empty()
    }

    pub fn selection(&self) -> Selection {
        self.imp().selection.borrow().clone()
    }

    pub fn is_dragging(&self) -> bool {
        self.imp().drag.borrow().as_ref().is_some_and(Drag::changes)
    }

    /// Show a canvas for the first time: everything of it fits.
    pub fn open(&self, canvas: Canvas, env: Rc<Env>) {
        let i = self.imp();
        self.drop_children();
        i.drag.replace(None);
        i.env.replace(Some(env));
        i.now.replace(canvas);
        i.undo.borrow_mut().clear();
        i.selection.replace(Selection::default());
        i.fit_pending.set(true);
        self.queue_resize();
        self.sync();
        self.emit(BoardEvent::Selected);
    }

    /// Show what somebody else saved. View and selection stay; what was done
    /// before cannot be undone any more.
    pub fn replace(&self, canvas: Canvas) {
        let i = self.imp();
        i.drag.replace(None);
        i.undo.borrow_mut().clear();
        self.show(canvas);
    }

    fn show(&self, canvas: Canvas) {
        let i = self.imp();
        i.selection.borrow_mut().keep_on(&canvas);
        i.now.replace(canvas);
        self.sync();
        self.emit(BoardEvent::Selected);
    }

    /// Titles, texts or prefixes of the vault changed.
    pub fn refresh(&self, env: Rc<Env>) {
        let i = self.imp();
        i.env.replace(Some(env.clone()));
        let now = i.now.borrow();
        for (id, card) in &mut *i.cards.borrow_mut() {
            if let Some(node) = now.node(id) {
                card.refresh(node, &env);
            }
        }
        drop(now);
        self.sync();
    }

    /// Change the board as one step that can be undone.
    pub fn change(&self, change: impl FnOnce(&mut Canvas)) {
        let i = self.imp();
        let before = self.canvas();
        let mut after = before.clone();
        change(&mut after);
        if after == before {
            return;
        }
        i.undo.borrow_mut().push(before);
        self.show(after);
        self.emit(BoardEvent::Changed);
    }

    pub fn can_undo(&self) -> bool {
        self.imp().undo.borrow().can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.imp().undo.borrow().can_redo()
    }

    pub fn undo(&self) {
        self.step(Undo::undo);
    }

    pub fn redo(&self) {
        self.step(Undo::redo);
    }

    fn step(&self, step: impl FnOnce(&mut Undo, &Canvas) -> Option<Canvas>) {
        let i = self.imp();
        if !i.editable.get() || self.is_dragging() {
            return;
        }
        let to = step(&mut i.undo.borrow_mut(), &i.now.borrow());
        if let Some(to) = to {
            self.show(to);
            self.emit(BoardEvent::Changed);
        }
    }

    pub fn select(&self, selection: Selection) {
        let i = self.imp();
        if *i.selection.borrow() == selection {
            return;
        }
        i.selection.replace(selection);
        self.mark_selected();
        self.queue_draw();
        self.emit(BoardEvent::Selected);
    }

    /// In preview nothing can be selected or changed.
    pub fn set_editable(&self, editable: bool) {
        let i = self.imp();
        if i.editable.replace(editable) == editable {
            return;
        }
        if !editable {
            self.cancel_drag();
            self.select(Selection::default());
        }
        self.queue_draw();
    }

    pub fn is_editable(&self) -> bool {
        self.imp().editable.get()
    }

    // ── The view ───────────────────────────────────────────────────────────

    pub fn camera(&self) -> Camera {
        self.imp().camera.get()
    }

    fn set_camera(&self, camera: Camera) {
        self.imp().camera.set(camera);
        self.queue_allocate();
        self.sync_soon();
    }

    fn size(&self) -> (f64, f64) {
        (f64::from(self.width()), f64::from(self.height()))
    }

    /// The board's point in the middle of what is seen.
    pub fn middle(&self) -> Point {
        let (w, h) = self.size();
        self.camera().to_board((w / 2.0, h / 2.0))
    }

    fn fit_camera(&self, size: (f64, f64)) -> Camera {
        let now = self.imp().now.borrow();
        let frames = now.nodes.iter().map(|n| {
            let frame = frame_of(n);
            // A group's label stands above it.
            let label = if n.node_type == NodeType::Group { 24.0 } else { 0.0 };
            Frame::new(frame.x, frame.y - label, frame.w, frame.h + label)
        });
        match Frame::around(frames) {
            Some(all) => Camera::fitted(all, size, (size.0 * 0.05, size.1 * 0.05), (ZOOM.0, 1.0)),
            None => Camera::default().centred((0.0, 0.0), size),
        }
    }

    pub fn fit(&self) {
        self.glide(self.fit_camera(self.size()), 200);
    }

    pub fn zoom_by(&self, factor: f64) {
        let (w, h) = self.size();
        self.glide(self.camera().zoomed(factor, (w / 2.0, h / 2.0), ZOOM), 150);
    }

    /// Move the view there. Without animations of the desktop it jumps.
    fn glide(&self, to: Camera, milliseconds: u32) {
        let from = self.camera();
        let board = self.downgrade();
        let target = adw::CallbackAnimationTarget::new(move |t| {
            let Some(board) = board.upgrade() else { return };
            let mix = |a: f64, b: f64| a + (b - a) * t;
            board.set_camera(Camera { x: mix(from.x, to.x), y: mix(from.y, to.y), zoom: mix(from.zoom, to.zoom) });
        });
        self.stop_gliding();
        let motion = adw::TimedAnimation::new(self, 0.0, 1.0, milliseconds, target);
        motion.play();
        self.imp().motion.replace(Some(motion));
    }

    fn stop_gliding(&self) {
        if let Some(motion) = self.imp().motion.take() {
            motion.pause();
        }
    }

    // ── Children ───────────────────────────────────────────────────────────

    fn drop_children(&self) {
        let i = self.imp();
        i.cards.borrow_mut().clear();
        i.group_labels.borrow_mut().clear();
        i.edge_labels.borrow_mut().clear();
        while let Some(child) = self.first_child() {
            child.unparent();
        }
    }

    /// After the allocation, which must not make widgets.
    fn sync_soon(&self) {
        if self.imp().sync_pending.replace(true) {
            return;
        }
        let board = self.downgrade();
        glib::idle_add_local_once(move || {
            if let Some(board) = board.upgrade()
                && board.imp().sync_pending.get()
            {
                board.sync();
            }
        });
    }

    /// Make the widgets of what is near the view and bring them up to date.
    fn sync(&self) {
        let i = self.imp();
        i.sync_pending.set(false);
        let Some(env) = i.env.borrow().clone() else { return };
        let now = i.now.borrow();
        let (w, h) = self.size();
        let near = Frame::new(0.0, 0.0, w, h).grown(w.max(h) / 2.0);
        let camera = i.camera.get();
        let is_near = |frame: Frame| i.fit_pending.get() || near.meets(&camera.frame_to_view(frame));
        let many = now.nodes.len() > MANY;

        let mut cards = i.cards.borrow_mut();
        let gone = |id: &str| match now.node(id) {
            Some(node) => many && !is_near(frame_of(node)),
            None => true,
        };
        cards.retain(|id, card| {
            let stays = !gone(id) && card.root.has_css_class("group") == is_group(&now, id);
            if !stays {
                card.root.unparent();
            }
            stays
        });
        let mut before: Option<gtk::Widget> = None;
        let mut in_order = |widget: &gtk::Widget| {
            if widget.parent().is_none() || widget.prev_sibling() != before {
                widget.insert_after(self, before.as_ref());
            }
            before = Some(widget.clone());
        };
        let mut group_labels = i.group_labels.borrow_mut();
        group_labels.retain(|id, label| {
            let stays = now.node(id).is_some_and(|n| n.node_type == NodeType::Group && has_text(&n.label));
            if !stays {
                label.unparent();
            }
            stays
        });
        for index in draw_order(&now.nodes) {
            let node = &now.nodes[index];
            if let Some(card) = cards.get_mut(&node.id) {
                card.update(node, &env);
            } else if !i.fit_pending.get() && is_near(frame_of(node)) {
                let card = Card::new(node, &env);
                self.follow_focus(&card.root, &node.id);
                cards.insert(node.id.clone(), card);
            }
            if let Some(card) = cards.get(&node.id) {
                in_order(card.root.upcast_ref());
            }
            if node.node_type == NodeType::Group && has_text(&node.label) {
                let label =
                    group_labels.entry(node.id.clone()).or_insert_with(|| text_label("canvas-group-label", &node.id));
                label.set_label(node.label.as_deref().unwrap_or(""));
                in_order(label.upcast_ref());
            }
        }
        drop(cards);
        self.sync_edge_labels(&now, &env.context.prefixes.clone().unwrap_or_default(), &mut in_order);
        drop((group_labels, now));
        self.mark_selected();
        self.queue_allocate();
        self.queue_draw();
    }

    fn sync_edge_labels(
        &self,
        now: &Canvas,
        prefixes: &BTreeMap<String, String>,
        in_order: &mut impl FnMut(&gtk::Widget),
    ) {
        let mut labels = self.imp().edge_labels.borrow_mut();
        labels.retain(|id, shown| {
            let stays = now.edge(id).is_some_and(|e| has_text(&e.label));
            if !stays {
                shown.label.unparent();
            }
            stays
        });
        for edge in now.edges.iter().filter(|e| has_text(&e.label)) {
            let Some(curve) = edge_curve(now, edge) else { continue };
            let shown = labels
                .entry(edge.id.clone())
                .or_insert_with(|| EdgeLabel { label: text_label("canvas-edge-label", &edge.id), at: (0.0, 0.0) });
            shown.at = curve.at(0.5);
            let text = edge.label.as_deref().unwrap_or("");
            shown.label.set_label(text);
            let iri = label_iri(text, prefixes);
            shown.label.class_if("property", iri.is_some());
            shown.label.class_if("monospace", iri.is_some());
            shown.label.set_tooltip_text(Some(iri.as_deref().unwrap_or(text)));
            in_order(shown.label.upcast_ref());
        }
    }

    fn mark_selected(&self) {
        let i = self.imp();
        let selection = i.selection.borrow();
        for (id, card) in &*i.cards.borrow() {
            let selected = selection.cards.contains(id);
            card.root.class_if("selected", selected);
            card.root.update_state(&[gtk::accessible::State::Selected(Some(selected))]);
        }
        for (id, shown) in &*i.edge_labels.borrow() {
            shown.label.class_if("selected", selection.edges.contains(id));
        }
    }

    /// Give every child its place. Runs on every step of a pan or a zoom.
    fn place(&self) {
        let i = self.imp();
        let camera = i.camera.get();
        let (width, height) = self.size();
        let seen = Frame::new(0.0, 0.0, width, height);
        let now = i.now.borrow();
        let put = |widget: &gtk::Widget, (x, y): Point, w: i32, h: i32| {
            let zoom = camera.zoom as f32;
            // Whole pixels at the edges keep the text sharp.
            let (vx, vy) = camera.to_view((x, y));
            let transform = gsk::Transform::new()
                .translate(&graphene::Point::new(vx.round() as f32, vy.round() as f32))
                .scale(zoom, zoom);
            widget.allocate(w, h, -1, Some(transform));
        };
        let show = |widget: &gtk::Widget, frame: Frame| {
            let shown = seen.meets(&camera.frame_to_view(frame));
            widget.set_child_visible(shown);
            shown
        };
        for (id, card) in &*i.cards.borrow() {
            let Some(node) = now.node(id) else { continue };
            let widget = card.root.upcast_ref::<gtk::Widget>();
            if show(widget, frame_of(node)) {
                // GTK wants a child measured before it is placed.
                let least = widget.measure(gtk::Orientation::Horizontal, -1).0;
                let w = (node.width.round() as i32).max(least);
                let least = widget.measure(gtk::Orientation::Vertical, w).0;
                put(widget, (node.x, node.y), w, (node.height.round() as i32).max(least));
            }
        }
        let natural = |label: &gtk::Label| {
            let w = label.measure(gtk::Orientation::Horizontal, -1).1;
            (w, label.measure(gtk::Orientation::Vertical, w).1)
        };
        for (id, label) in &*i.group_labels.borrow() {
            let Some(node) = now.node(id) else { continue };
            let (w, h) = natural(label);
            let at = (node.x, node.y - f64::from(h) - 2.0);
            if show(label.upcast_ref(), Frame::new(at.0, at.1, f64::from(w), f64::from(h))) {
                put(label.upcast_ref(), at, w, h);
            }
        }
        for shown in i.edge_labels.borrow().values() {
            let (w, h) = natural(&shown.label);
            let at = (shown.at.0 - f64::from(w) / 2.0, shown.at.1 - f64::from(h) / 2.0);
            if show(shown.label.upcast_ref(), Frame::new(at.0, at.1, f64::from(w), f64::from(h))) {
                put(shown.label.upcast_ref(), at, w, h);
            }
        }
    }

    /// The label of an edge in the middle of its curve while a card moves.
    fn move_edge_labels(&self) {
        let i = self.imp();
        let now = i.now.borrow();
        for (id, shown) in &mut *i.edge_labels.borrow_mut() {
            if let Some(curve) = now.edge(id).and_then(|e| edge_curve(&now, e)) {
                shown.at = curve.at(0.5);
            }
        }
    }

    // ── What is where ──────────────────────────────────────────────────────

    /// The front card at a point of the window; a group only where no other is.
    fn card_at(&self, at: Point) -> Option<String> {
        let now = self.imp().now.borrow();
        let at = self.camera().to_board(at);
        let order = draw_order(&now.nodes);
        order.into_iter().rev().map(|n| &now.nodes[n]).find(|n| frame_of(n).has(at)).map(|n| n.id.clone())
    }

    fn is_group(&self, id: &str) -> bool {
        is_group(&self.imp().now.borrow(), id)
    }

    fn edge_at(&self, at: Point) -> Option<String> {
        let i = self.imp();
        let camera = i.camera.get();
        for (id, shown) in &*i.edge_labels.borrow() {
            let bounds = shown.label.compute_bounds(self);
            if shown.label.is_child_visible()
                && bounds.is_some_and(|b| b.contains_point(&graphene::Point::new(at.0 as f32, at.1 as f32)))
            {
                return Some(id.clone());
            }
        }
        let now = i.now.borrow();
        let at = camera.to_board(at);
        let near = |curve: Curve| {
            let distance = curve.frame().grown(REACH / camera.zoom).has(at).then(|| curve.distance(at))?;
            (distance * camera.zoom <= REACH).then_some(distance)
        };
        now.edges
            .iter()
            .filter_map(|e| Some((near(edge_curve(&now, e)?)?, e.id.clone())))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// The cards that offer handles to connect them.
    fn with_handles(&self) -> Vec<String> {
        let i = self.imp();
        if !i.editable.get() {
            return Vec::new();
        }
        let now = i.now.borrow();
        let connecting = matches!(*i.drag.borrow(), Some(Drag::Connect { .. }));
        let (hover, selection) = (i.hover.borrow(), i.selection.borrow());
        now.nodes
            .iter()
            .filter(|n| n.node_type != NodeType::Group)
            .filter(|n| connecting || hover.as_ref() == Some(&n.id) || selection.cards.contains(&n.id))
            .map(|n| n.id.clone())
            .collect()
    }

    fn handle_at(&self, at: Point) -> Option<(String, Side)> {
        let camera = self.camera();
        let now = self.imp().now.borrow();
        for id in self.with_handles().iter().rev() {
            let Some(node) = now.node(id) else { continue };
            for side in Side::ALL {
                let (x, y) = camera.to_view(side_point(frame_of(node), side));
                if (x - at.0).hypot(y - at.1) <= REACH {
                    return Some((id.clone(), side));
                }
            }
        }
        None
    }

    /// The corner of a selected card at a point: the card, and whether it is
    /// the right and the lower one.
    fn corner_at(&self, at: Point) -> Option<(String, bool, bool)> {
        let i = self.imp();
        if !i.editable.get() {
            return None;
        }
        let (camera, now) = (i.camera.get(), i.now.borrow());
        for id in &i.selection.borrow().cards {
            let Some(node) = now.node(id) else { continue };
            for (right, lower) in CORNERS {
                let (x, y) = camera.to_view(corner(frame_of(node), right, lower));
                if (x - at.0).hypot(y - at.1) <= REACH {
                    return Some((id.clone(), right, lower));
                }
            }
        }
        None
    }
}

const CORNERS: [(bool, bool); 4] = [(false, false), (true, false), (false, true), (true, true)];

fn corner(frame: Frame, right: bool, lower: bool) -> Point {
    (if right { frame.x + frame.w } else { frame.x }, if lower { frame.y + frame.h } else { frame.y })
}

fn is_group(canvas: &Canvas, id: &str) -> bool {
    canvas.node(id).is_some_and(|n| n.node_type == NodeType::Group)
}

fn has_text(text: &Option<String>) -> bool {
    text.as_ref().is_some_and(|t| !t.trim().is_empty())
}

fn text_label(kind: &str, id: &str) -> gtk::Label {
    let label = gtk::Label::builder()
        .name(format!("{kind}-{id}"))
        .ellipsize(pango::EllipsizeMode::End)
        .max_width_chars(28)
        .single_line_mode(true)
        .build();
    label.add_css_class(kind);
    label
}
