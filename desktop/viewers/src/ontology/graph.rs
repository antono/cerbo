//! The schema as a graph. The classes and the names of properties are widgets;
//! the lines between them are drawn.

use super::layout::{Bow, bow, ends, lay_out};
use super::model::Schema;
use crate::ToggleClass;
use crate::camera::{Camera, Frame, Point, wheel_factor};
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::gdk::{self, Key, ModifierType};
use gtk::{glib, graphene, gsk};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

const ZOOM: (f64, f64) = (0.1, 3.0);
/// Left free around the whole schema.
const MARGIN: f64 = 24.0;
/// With more classes in view their names cannot be read: boxes are drawn.
const MANY: usize = 300;
/// A notch of the wheel in pixels.
const NOTCH: f64 = 60.0;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Graph {
        pub schema: RefCell<Schema>,
        pub frames: RefCell<Vec<Frame>>,
        /// One for each edge of the schema.
        pub bows: RefCell<Vec<Bow>>,
        /// By place in the schema.
        pub nodes: RefCell<HashMap<usize, gtk::Label>>,
        pub names: RefCell<HashMap<usize, gtk::Label>>,
        /// Too many classes are in view for widgets.
        pub plain: Cell<bool>,
        pub selected: RefCell<Option<String>>,
        pub camera: Cell<Camera>,
        pub pointer: Cell<Option<Point>>,
        pub fit_pending: Cell<bool>,
        pub sync_pending: Cell<bool>,
        pub motion: RefCell<Option<adw::TimedAnimation>>,
        pub on_pick: OnceCell<Box<dyn Fn(&str)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Graph {
        const NAME: &'static str = "CerboOntologyGraph";
        type Type = super::Graph;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("ontologygraph");
            class.set_accessible_role(gtk::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for Graph {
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

    impl WidgetImpl for Graph {
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let graph = self.obj();
            if self.fit_pending.get() && width > 1 && height > 1 {
                self.fit_pending.set(false);
                self.camera.set(graph.fit_camera((f64::from(width), f64::from(height))));
            }
            // A larger window may show classes that have no widget yet.
            graph.sync_soon();
            graph.place();
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.obj().draw(snapshot);
        }
    }
}

glib::wrapper! {
    pub struct Graph(ObjectSubclass<imp::Graph>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

fn point((x, y): Point) -> graphene::Point {
    graphene::Point::new(x as f32, y as f32)
}

/// `size` pixels before the end of a line, and as far to its side.
fn before_end(line: &Bow, size: f64, aside: f64) -> Point {
    let (dx, dy) = (line.to.0 - line.pull.0, line.to.1 - line.pull.1);
    let length = dx.hypot(dy).max(0.001);
    let (dx, dy) = (dx / length, dy / length);
    (line.to.0 - dx * size - dy * aside, line.to.1 - dy * size + dx * aside)
}

fn path(points: &[Point], closed: bool) -> gsk::Path {
    let path = gsk::PathBuilder::new();
    for (n, (x, y)) in points.iter().enumerate() {
        if n == 0 { path.move_to(*x as f32, *y as f32) } else { path.line_to(*x as f32, *y as f32) }
    }
    if closed {
        path.close();
    }
    path.to_path()
}

impl Graph {
    /// `on_pick` hears the IRI of the class that was clicked.
    pub fn new(on_pick: impl Fn(&str) + 'static) -> Self {
        let graph: Self = glib::Object::builder()
            .property("name", "ontology-graph")
            .property("hexpand", true)
            .property("vexpand", true)
            .property("focusable", true)
            .build();
        graph.update_property(&[gtk::accessible::Property::Label("Schema")]);
        let _ = graph.imp().on_pick.set(Box::new(on_pick));
        graph
    }

    /// Show a schema: all of it with `fit`, else the view stays.
    pub fn show(&self, schema: Schema, fit: bool) {
        let i = self.imp();
        self.stop_gliding();
        i.nodes.borrow_mut().drain().for_each(|(_, label)| label.unparent());
        i.names.borrow_mut().drain().for_each(|(_, label)| label.unparent());
        let sizes: Vec<(f64, f64)> = schema
            .nodes
            .iter()
            .map(|node| {
                let (w, h) = self.create_pango_layout(Some(&node.label)).pixel_size();
                // The padding and the border of `.ontology-node`.
                (f64::from(w) + 26.0, f64::from(h) + 14.0)
            })
            .collect();
        let frames = lay_out(&schema, &sizes);
        let mut between: HashMap<(usize, usize), usize> = HashMap::new();
        let lines = schema.edges.iter().zip(ends(&schema)).map(|(edge, (from, to))| {
            let nth = edge.property.is_some().then(|| {
                let count = between.entry((from, to)).or_default();
                *count += 1;
                *count - 1
            });
            bow(frames[from], frames[to], nth)
        });
        let bows = lines.collect();
        i.bows.replace(bows);
        i.frames.replace(frames);
        i.schema.replace(schema);
        if fit {
            i.fit_pending.set(true);
        }
        self.queue_allocate();
        self.sync_soon();
        self.queue_draw();
    }

    /// The names have another size.
    pub fn measure_again(&self) {
        let schema = self.imp().schema.borrow().clone();
        self.show(schema, false);
    }

    pub fn select(&self, iri: Option<&str>) {
        self.imp().selected.replace(iri.map(str::to_owned));
        self.mark_selected();
        self.queue_draw();
    }

    /// Bring a class into the middle.
    pub fn reveal(&self, iri: &str) {
        let i = self.imp();
        if i.fit_pending.get() {
            return;
        }
        let place = i.schema.borrow().nodes.iter().position(|n| n.iri == iri);
        let frame = place.and_then(|n| i.frames.borrow().get(n).copied());
        if let Some(frame) = frame {
            self.glide(self.camera().centred(frame.middle(), self.size()));
        }
    }

    // ── The view ───────────────────────────────────────────────────────────

    fn camera(&self) -> Camera {
        self.imp().camera.get()
    }

    fn set_camera(&self, camera: Camera) {
        self.imp().camera.set(camera);
        self.queue_allocate();
        self.queue_draw();
    }

    fn size(&self) -> (f64, f64) {
        (f64::from(self.width()), f64::from(self.height()))
    }

    fn fit_camera(&self, size: (f64, f64)) -> Camera {
        let i = self.imp();
        let all = Frame::around(i.frames.borrow().iter().copied().chain(i.bows.borrow().iter().map(Bow::frame)));
        match all {
            Some(all) => Camera::fitted(all, size, (MARGIN, MARGIN), (ZOOM.0, 1.0)),
            None => Camera::default(),
        }
    }

    pub fn fit(&self) {
        self.glide(self.fit_camera(self.size()));
    }

    pub fn zoom_by(&self, factor: f64) {
        let (w, h) = self.size();
        self.glide(self.camera().zoomed(factor, (w / 2.0, h / 2.0), ZOOM));
    }

    /// Move the view there. Without animations of the desktop it jumps.
    fn glide(&self, to: Camera) {
        let from = self.camera();
        let graph = self.downgrade();
        let target = adw::CallbackAnimationTarget::new(move |t| {
            let Some(graph) = graph.upgrade() else { return };
            let mix = |a: f64, b: f64| a + (b - a) * t;
            graph.set_camera(Camera { x: mix(from.x, to.x), y: mix(from.y, to.y), zoom: mix(from.zoom, to.zoom) });
        });
        self.stop_gliding();
        let motion = adw::TimedAnimation::new(self, 0.0, 1.0, 200, target);
        motion.play();
        self.imp().motion.replace(Some(motion));
    }

    fn stop_gliding(&self) {
        if let Some(motion) = self.imp().motion.take() {
            motion.pause();
        }
    }

    // ── Children ───────────────────────────────────────────────────────────

    /// After the allocation, which must not make widgets.
    fn sync_soon(&self) {
        if self.imp().sync_pending.replace(true) {
            return;
        }
        let graph = self.downgrade();
        glib::idle_add_local_once(move || {
            if let Some(graph) = graph.upgrade() {
                graph.sync();
            }
        });
    }

    /// Make the widgets of what is near the view, drop the others.
    fn sync(&self) {
        let i = self.imp();
        i.sync_pending.set(false);
        let (w, h) = self.size();
        if i.fit_pending.get() || w <= 1.0 {
            return;
        }
        let schema = i.schema.borrow();
        let frames = i.frames.borrow();
        let camera = self.camera();
        let near = Frame::new(0.0, 0.0, w, h).grown(w.max(h) / 4.0);
        let is_near = |frame: Frame| near.meets(&camera.frame_to_view(frame));
        let wanted: Vec<usize> = (0..frames.len()).filter(|n| is_near(frames[*n])).collect();
        let plain = wanted.len() > MANY;
        i.plain.set(plain);

        let mut changed = false;
        let mut nodes = i.nodes.borrow_mut();
        nodes.retain(|n, label| {
            let stays = !plain && is_near(frames[*n]);
            if !stays {
                label.unparent();
                changed = true;
            }
            stays
        });
        for n in wanted.into_iter().filter(|_| !plain) {
            if nodes.contains_key(&n) {
                continue;
            }
            let node = &schema.nodes[n];
            let label = gtk::Label::builder()
                .name(format!("ontology-node-{}", node.name))
                .label(node.label.as_str())
                .can_target(false)
                .focusable(true)
                .accessible_role(gtk::AccessibleRole::Button)
                .build();
            label.update_property(&[gtk::accessible::Property::Label(&node.label)]);
            label.add_css_class("ontology-node");
            label.class_if("external", node.external);
            label.set_parent(self);
            nodes.insert(n, label);
            changed = true;
        }
        drop(nodes);

        let bows = i.bows.borrow();
        let mut names = i.names.borrow_mut();
        names.retain(|n, label| {
            let stays = !plain && is_near(bows[*n].frame());
            if !stays {
                label.unparent();
                changed = true;
            }
            stays
        });
        for (n, edge) in schema.edges.iter().enumerate().filter(|_| !plain) {
            let Some(property) = &edge.property else { continue };
            if names.contains_key(&n) || !is_near(bows[n].frame()) {
                continue;
            }
            let label = gtk::Label::builder()
                .name(format!("ontology-edge-{property}"))
                .label(property.as_str())
                .can_target(false)
                .build();
            label.add_css_class("ontology-edge");
            label.add_css_class("caption");
            label.set_parent(self);
            names.insert(n, label);
            changed = true;
        }
        drop(names);
        // Only then, or this and the allocation would call each other forever.
        if changed {
            self.mark_selected();
            self.queue_allocate();
            self.queue_draw();
        }
    }

    fn mark_selected(&self) {
        let i = self.imp();
        let (schema, selected) = (i.schema.borrow(), i.selected.borrow());
        for (n, label) in &*i.nodes.borrow() {
            let is_selected = selected.as_deref() == schema.nodes.get(*n).map(|node| node.iri.as_str());
            label.class_if("selected", is_selected);
            label.update_state(&[gtk::accessible::State::Selected(Some(is_selected))]);
        }
    }

    /// Give every child its place. Runs on every step of a pan or a zoom.
    fn place(&self) {
        let i = self.imp();
        let camera = self.camera();
        let (width, height) = self.size();
        let seen = Frame::new(0.0, 0.0, width, height);
        let put = |label: &gtk::Label, frame: Frame| {
            let shown = seen.meets(&camera.frame_to_view(frame));
            label.set_child_visible(shown);
            if !shown {
                return;
            }
            // GTK wants a child measured before it is placed.
            let w = (frame.w as i32).max(label.measure(gtk::Orientation::Horizontal, -1).0);
            let h = (frame.h as i32).max(label.measure(gtk::Orientation::Vertical, w).0);
            let (x, y) = camera.to_view((frame.x, frame.y));
            // Whole pixels at the edges keep the text sharp.
            let transform = gsk::Transform::new()
                .translate(&graphene::Point::new(x.round() as f32, y.round() as f32))
                .scale(camera.zoom as f32, camera.zoom as f32);
            label.allocate(w, h, -1, Some(transform));
        };
        let frames = i.frames.borrow();
        for (n, label) in &*i.nodes.borrow() {
            put(label, frames[*n]);
        }
        let bows = i.bows.borrow();
        for (n, label) in &*i.names.borrow() {
            let w = f64::from(label.measure(gtk::Orientation::Horizontal, -1).1);
            let h = f64::from(label.measure(gtk::Orientation::Vertical, -1).1);
            let (x, y) = bows[*n].at(0.5);
            put(label, Frame::new(x - w / 2.0, y - h / 2.0, w, h));
        }
    }

    fn draw(&self, snapshot: &gtk::Snapshot) {
        let i = self.imp();
        let camera = self.camera();
        let (width, height) = self.size();
        let seen = Frame::new(0.0, 0.0, width, height);
        let ink = self.color();
        let accent = adw::StyleManager::default().accent_color_rgba();
        let (schema, frames) = (i.schema.borrow(), i.frames.borrow());
        let selected = i.selected.borrow();
        let is_selected = |iri: &str| selected.as_deref() == Some(iri);

        snapshot.save();
        snapshot.translate(&point((camera.x, camera.y)));
        snapshot.scale(camera.zoom as f32, camera.zoom as f32);
        for (edge, line) in schema.edges.iter().zip(&*i.bows.borrow()) {
            if !seen.meets(&camera.frame_to_view(line.frame().grown(12.0))) {
                continue;
            }
            let colour = if is_selected(&edge.from) || is_selected(&edge.to) { accent } else { ink.with_alpha(0.55) };
            let stroke = gsk::Stroke::new(1.5);
            if edge.property.is_some() {
                let curve = gsk::PathBuilder::new();
                curve.move_to(line.from.0 as f32, line.from.1 as f32);
                curve.quad_to(line.pull.0 as f32, line.pull.1 as f32, line.to.0 as f32, line.to.1 as f32);
                let dashed = gsk::Stroke::new(1.5);
                dashed.set_dash(&[6.0, 4.0]);
                snapshot.append_stroke(&curve.to_path(), &dashed, &colour);
                let arrow = [before_end(line, 9.0, -5.0), line.to, before_end(line, 9.0, 5.0)];
                snapshot.append_stroke(&path(&arrow, false), &stroke, &colour);
            } else {
                // The hollow triangle of a class diagram stands at the parent.
                snapshot.append_stroke(&path(&[line.from, before_end(line, 12.0, 0.0)], false), &stroke, &colour);
                let triangle = [line.to, before_end(line, 12.0, -7.0), before_end(line, 12.0, 7.0)];
                snapshot.append_stroke(&path(&triangle, true), &stroke, &colour);
            }
        }
        if i.plain.get() {
            for (node, frame) in schema.nodes.iter().zip(&*frames) {
                if seen.meets(&camera.frame_to_view(*frame)) {
                    let colour = if is_selected(&node.iri) { accent } else { ink.with_alpha(0.3) };
                    let area = graphene::Rect::new(frame.x as f32, frame.y as f32, frame.w as f32, frame.h as f32);
                    snapshot.append_color(&colour, &area);
                }
            }
        }
        snapshot.restore();
        i.names.borrow().values().for_each(|label| self.snapshot_child(label, snapshot));
        i.nodes.borrow().values().for_each(|label| self.snapshot_child(label, snapshot));
    }

    // ── Mouse, touch and keys ──────────────────────────────────────────────

    fn node_at(&self, at: Point) -> Option<usize> {
        let at = self.camera().to_board(at);
        self.imp().frames.borrow().iter().position(|f| f.has(at))
    }

    fn pick(&self, node: usize) {
        let i = self.imp();
        let iri = i.schema.borrow().nodes.get(node).map(|n| n.iri.clone());
        if let (Some(iri), Some(on_pick)) = (iri, i.on_pick.get()) {
            on_pick(&iri);
        }
    }

    fn listen(&self) {
        self.listen_to_pointer();
        self.listen_to_pinch();
        self.listen_to_keys();
    }

    fn listen_to_pointer(&self) {
        let motion = gtk::EventControllerMotion::new();
        let graph = self.downgrade();
        motion.connect_motion(move |_, x, y| graph.upgrade().iter().for_each(|g| g.imp().pointer.set(Some((x, y)))));
        let graph = self.downgrade();
        motion.connect_leave(move |_| graph.upgrade().iter().for_each(|g| g.imp().pointer.set(None)));
        self.add_controller(motion);

        // A press pans when it moves and picks a class when it does not.
        let drag = gtk::GestureDrag::new();
        let start = Rc::new(Cell::new((Camera::default(), false)));
        let (graph, s) = (self.downgrade(), start.clone());
        drag.connect_drag_begin(move |_, _, _| {
            let Some(graph) = graph.upgrade() else { return };
            graph.stop_gliding();
            graph.grab_focus();
            s.set((graph.camera(), false));
        });
        let (graph, s) = (self.downgrade(), start.clone());
        drag.connect_drag_update(move |gesture, dx, dy| {
            let Some(graph) = graph.upgrade() else { return };
            let (from, moving) = s.get();
            if !moving && dx.hypot(dy) < 4.0 {
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
            s.set((from, true));
            graph.set_camera(Camera { x: from.x + dx, y: from.y + dy, ..from });
        });
        let graph = self.downgrade();
        drag.connect_drag_end(move |gesture, _, _| {
            let (Some(graph), Some(at)) = (graph.upgrade(), gesture.start_point()) else { return };
            if !start.get().1
                && let Some(node) = graph.node_at(at)
            {
                graph.pick(node);
            }
        });
        self.add_controller(drag);

        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        let graph = self.downgrade();
        wheel.connect_scroll(move |wheel, dx, dy| {
            let Some(graph) = graph.upgrade() else { return glib::Propagation::Proceed };
            let unit = if wheel.unit() == gdk::ScrollUnit::Wheel { NOTCH } else { 1.0 };
            let (dx, dy) = (dx * unit, dy * unit);
            let state = wheel.current_event_state();
            let camera = graph.camera();
            graph.stop_gliding();
            if state.contains(ModifierType::CONTROL_MASK) {
                let (w, h) = graph.size();
                let at = graph.imp().pointer.get().unwrap_or((w / 2.0, h / 2.0));
                graph.set_camera(camera.zoomed(wheel_factor(dy), at, ZOOM));
            } else {
                let (dx, dy) = if state.contains(ModifierType::SHIFT_MASK) && dx == 0.0 { (dy, 0.0) } else { (dx, dy) };
                graph.set_camera(Camera { x: camera.x - dx, y: camera.y - dy, ..camera });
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
        let (graph, s) = (self.downgrade(), start.clone());
        pinch.connect_begin(move |gesture, _| {
            if let Some(graph) = graph.upgrade() {
                graph.stop_gliding();
                s.set(graph.camera());
                gesture.set_state(gtk::EventSequenceState::Claimed);
            }
        });
        let graph = self.downgrade();
        pinch.connect_scale_changed(move |gesture, scale| {
            if let (Some(graph), Some(at)) = (graph.upgrade(), gesture.bounding_box_center()) {
                graph.set_camera(start.get().zoomed(scale, at, ZOOM));
            }
        });
        self.add_controller(pinch);
    }

    fn listen_to_keys(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let graph = self.downgrade();
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(graph) = graph.upgrade() else { return glib::Propagation::Proceed };
            let with = ModifierType::CONTROL_MASK | ModifierType::ALT_MASK | ModifierType::META_MASK;
            if !state.intersects(with) && graph.key(key) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
        self.add_controller(keys);
    }

    fn key(&self, key: Key) -> bool {
        const STEP: f64 = 40.0;
        let pan = |dx: f64, dy: f64| {
            let camera = self.camera();
            self.set_camera(Camera { x: camera.x + dx, y: camera.y + dy, ..camera });
            true
        };
        match key {
            Key::Left | Key::KP_Left => pan(STEP, 0.0),
            Key::Right | Key::KP_Right => pan(-STEP, 0.0),
            Key::Up | Key::KP_Up => pan(0.0, STEP),
            Key::Down | Key::KP_Down => pan(0.0, -STEP),
            Key::Return | Key::KP_Enter | Key::space | Key::KP_Space => {
                let focus = self.focus_child();
                let nodes = self.imp().nodes.borrow();
                let node =
                    nodes.iter().find(|(_, l)| focus.as_ref() == Some(l.upcast_ref::<gtk::Widget>())).map(|(n, _)| *n);
                drop(nodes);
                node.into_iter().for_each(|n| self.pick(n));
                node.is_some()
            }
            _ => false,
        }
    }
}
