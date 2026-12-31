//! What is drawn between and over the widgets.

use super::*;
use crate::canvas::colour;
use crate::canvas::geometry::{arrows, curve, facing_sides};
use gtk::gdk;

/// Between two dots of the background.
const GRID: f64 = 24.0;

fn point((x, y): Point) -> graphene::Point {
    graphene::Point::new(x as f32, y as f32)
}

fn faded(colour: &gdk::RGBA, by: f32) -> gdk::RGBA {
    colour.with_alpha(colour.alpha() * by)
}

pub fn circle((x, y): Point, radius: f64) -> gsk::Path {
    let path = gsk::PathBuilder::new();
    path.add_circle(&point((x, y)), radius as f32);
    path.to_path()
}

fn path_of(c: &Curve) -> gsk::Path {
    let path = gsk::PathBuilder::new();
    path.move_to(c.from.0 as f32, c.from.1 as f32);
    let [x1, y1, x2, y2, x3, y3] = [c.leave.0, c.leave.1, c.arrive.0, c.arrive.1, c.to.0, c.to.1].map(|v| v as f32);
    path.cubic_to(x1, y1, x2, y2, x3, y3);
    path.to_path()
}

/// A filled arrow with its tip at `tip`, coming from `from`.
pub fn arrow(tip: Point, from: Point, size: f64) -> gsk::Path {
    let (dx, dy) = (tip.0 - from.0, tip.1 - from.1);
    let length = dx.hypot(dy).max(0.001);
    let (dx, dy) = (dx / length * size, dy / length * size);
    let path = gsk::PathBuilder::new();
    path.move_to(tip.0 as f32, tip.1 as f32);
    path.line_to((tip.0 - dx - dy * 0.5) as f32, (tip.1 - dy + dx * 0.5) as f32);
    path.line_to((tip.0 - dx + dy * 0.5) as f32, (tip.1 - dy - dx * 0.5) as f32);
    path.close();
    path.to_path()
}

impl Board {
    pub(super) fn draw(&self, snapshot: &gtk::Snapshot) {
        let i = self.imp();
        let ink = self.color();
        let accent = adw::StyleManager::default().accent_color_rgba();
        self.draw_dots(snapshot, &faded(&ink, 0.15));
        let now = i.now.borrow();
        let cards = i.cards.borrow();
        let order = draw_order(&now.nodes);
        let card = |snapshot: &gtk::Snapshot, group: bool| {
            for node in order.iter().map(|n| &now.nodes[*n]).filter(|n| (n.node_type == NodeType::Group) == group) {
                if let Some(card) = cards.get(&node.id) {
                    self.snapshot_child(&card.root, snapshot);
                }
            }
        };
        card(snapshot, true);
        for label in i.group_labels.borrow().values() {
            self.snapshot_child(label, snapshot);
        }
        self.draw_edges(snapshot, &now, &ink, &accent);
        card(snapshot, false);
        for shown in i.edge_labels.borrow().values() {
            self.snapshot_child(&shown.label, snapshot);
        }
        drop(cards);
        self.draw_handles(snapshot, &now, &accent);
        if let Some(Drag::Select { from, to, .. }) = &*i.drag.borrow() {
            let f = Frame::between(*from, *to);
            let area = graphene::Rect::new(f.x as f32, f.y as f32, f.w as f32, f.h as f32);
            snapshot.append_color(&faded(&accent, 0.15), &area);
            snapshot.append_border(&gsk::RoundedRect::from_rect(area, 0.0), &[1.0; 4], &[accent; 4]);
        }
    }

    fn draw_dots(&self, snapshot: &gtk::Snapshot, colour: &gdk::RGBA) {
        let (width, height) = self.size();
        let camera = self.camera();
        // Far out the dots would be a grey area.
        let mut step = GRID * camera.zoom;
        while step < 12.0 {
            step *= 2.0;
        }
        let (w, h, tile) = (width as f32, height as f32, step as f32);
        let (x, y) = (camera.x.rem_euclid(step) as f32 - tile, camera.y.rem_euclid(step) as f32 - tile);
        let radius = (camera.zoom.clamp(0.6, 1.5)) as f32;
        snapshot.push_repeat(
            &graphene::Rect::new(0.0, 0.0, w, h),
            Some(&graphene::Rect::new(x, y, tile, tile)),
        );
        let dot = graphene::Rect::new(x + tile / 2.0 - radius, y + tile / 2.0 - radius, radius * 2.0, radius * 2.0);
        snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(dot, radius));
        snapshot.append_color(colour, &dot);
        snapshot.pop();
        snapshot.pop();
    }

    fn draw_edges(&self, snapshot: &gtk::Snapshot, now: &Canvas, ink: &gdk::RGBA, accent: &gdk::RGBA) {
        let i = self.imp();
        let camera = self.camera();
        let (width, height) = self.size();
        let seen = Frame::new(0.0, 0.0, width, height);
        let dark = adw::StyleManager::default().is_dark();
        let selection = i.selection.borrow();
        snapshot.save();
        snapshot.translate(&point((camera.x, camera.y)));
        snapshot.scale(camera.zoom as f32, camera.zoom as f32);
        for edge in &now.edges {
            let Some(c) = edge_curve(now, edge) else { continue };
            if !seen.meets(&camera.frame_to_view(c.frame().grown(12.0))) {
                continue;
            }
            let selected = selection.edges.contains(&edge.id);
            let stored = colour::rgba(edge.color.as_deref(), dark);
            let paint = if selected { *accent } else { stored.unwrap_or_else(|| faded(ink, 0.55)) };
            let stroke = gsk::Stroke::new(if selected { 2.5 } else { 1.75 });
            snapshot.append_stroke(&path_of(&c), &stroke, &paint);
            let (start, end) = arrows(edge);
            if end {
                snapshot.append_fill(&arrow(c.to, c.at(0.97), 12.0), gsk::FillRule::Winding, &paint);
            }
            if start {
                snapshot.append_fill(&arrow(c.from, c.at(0.03), 12.0), gsk::FillRule::Winding, &paint);
            }
        }
        if let Some(Drag::Connect { card, side, to }) = &*i.drag.borrow()
            && let Some(node) = now.node(card)
        {
            let from = side_point(frame_of(node), *side);
            let to = camera.to_board(*to);
            let facing = facing_sides(Frame::new(from.0, from.1, 0.0, 0.0), Frame::new(to.0, to.1, 0.0, 0.0)).1;
            let c = curve(from, *side, to, facing);
            snapshot.append_stroke(&path_of(&c), &gsk::Stroke::new(1.75), accent);
        }
        snapshot.restore();
    }

    fn draw_handles(&self, snapshot: &gtk::Snapshot, now: &Canvas, accent: &gdk::RGBA) {
        let i = self.imp();
        if !i.editable.get() {
            return;
        }
        let camera = self.camera();
        let knob = |at: Point, radius: f64| {
            snapshot.append_fill(&circle(at, radius), gsk::FillRule::Winding, accent);
        };
        for id in self.with_handles() {
            let Some(node) = now.node(&id) else { continue };
            for side in Side::ALL {
                knob(camera.to_view(side_point(frame_of(node), side)), HANDLE);
            }
        }
        for id in &i.selection.borrow().cards {
            let Some(node) = now.node(id) else { continue };
            for (right, lower) in CORNERS {
                let (x, y) = camera.to_view(corner(frame_of(node), right, lower));
                let half = HANDLE - 1.0;
                let square = graphene::Rect::new((x - half) as f32, (y - half) as f32, half as f32 * 2.0, half as f32 * 2.0);
                snapshot.append_color(accent, &square);
            }
        }
    }
}
