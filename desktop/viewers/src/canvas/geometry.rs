//! Where an edge runs between two cards.

use crate::camera::{Frame, Point};
use cerbo_core::canvas::{Canvas, Edge, Node};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Top, Side::Right, Side::Bottom, Side::Left];

    /// As JSON Canvas writes it.
    pub fn id(self) -> &'static str {
        match self {
            Side::Top => "top",
            Side::Right => "right",
            Side::Bottom => "bottom",
            Side::Left => "left",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }

    /// Away from the card.
    pub fn outwards(self) -> Point {
        match self {
            Side::Top => (0.0, -1.0),
            Side::Right => (1.0, 0.0),
            Side::Bottom => (0.0, 1.0),
            Side::Left => (-1.0, 0.0),
        }
    }
}

pub fn frame_of(node: &Node) -> Frame {
    Frame::new(node.x, node.y, node.width, node.height)
}

/// The sides that face each other, across the larger distance.
pub fn facing_sides(from: Frame, to: Frame) -> (Side, Side) {
    let ((fx, fy), (tx, ty)) = (from.middle(), to.middle());
    let (dx, dy) = (tx - fx, ty - fy);
    match (dx.abs() >= dy.abs(), dx >= 0.0, dy >= 0.0) {
        (true, true, _) => (Side::Right, Side::Left),
        (true, false, _) => (Side::Left, Side::Right),
        (false, _, true) => (Side::Bottom, Side::Top),
        (false, _, false) => (Side::Top, Side::Bottom),
    }
}

/// The middle of a side.
pub fn side_point(frame: Frame, side: Side) -> Point {
    let ((mx, my), (dx, dy)) = (frame.middle(), side.outwards());
    (mx + dx * frame.w / 2.0, my + dy * frame.h / 2.0)
}

/// A cubic Bézier curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curve {
    pub from: Point,
    pub leave: Point,
    pub arrive: Point,
    pub to: Point,
}

/// The curve leaves and arrives straight; the further apart, the wider.
pub fn curve(from: Point, from_side: Side, to: Point, to_side: Side) -> Curve {
    let pull = |at: Point, side: Side, other: Point| {
        let (ox, oy) = side.outwards();
        let distance = (other.0 - at.0) * ox + (other.1 - at.1) * oy;
        let by = if distance >= 0.0 { 0.5 * distance } else { 6.25 * (-distance).sqrt() };
        (at.0 + ox * by, at.1 + oy * by)
    };
    Curve { from, leave: pull(from, from_side, to), arrive: pull(to, to_side, from), to }
}

impl Curve {
    pub fn at(&self, t: f64) -> Point {
        let u = 1.0 - t;
        let mix =
            |a: f64, b: f64, c: f64, d: f64| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
        (
            mix(self.from.0, self.leave.0, self.arrive.0, self.to.0),
            mix(self.from.1, self.leave.1, self.arrive.1, self.to.1),
        )
    }

    /// About how far a point is from the curve.
    pub fn distance(&self, (x, y): Point) -> f64 {
        const STEPS: usize = 32;
        let points: Vec<Point> = (0..=STEPS).map(|i| self.at(i as f64 / STEPS as f64)).collect();
        points
            .windows(2)
            .map(|pair| {
                let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
                let (dx, dy) = (bx - ax, by - ay);
                let length = dx * dx + dy * dy;
                let t = if length == 0.0 { 0.0 } else { (((x - ax) * dx + (y - ay) * dy) / length).clamp(0.0, 1.0) };
                (ax + t * dx - x).hypot(ay + t * dy - y)
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// A box that holds the curve.
    pub fn frame(&self) -> Frame {
        Frame::around([Frame::between(self.from, self.leave), Frame::between(self.arrive, self.to)])
            .expect("two frames")
    }
}

/// The curve of an edge: its stored sides, or the ones that face each other.
pub fn edge_curve(board: &Canvas, edge: &Edge) -> Option<Curve> {
    let (from, to) = (frame_of(board.node(&edge.from_node)?), frame_of(board.node(&edge.to_node)?));
    let facing = facing_sides(from, to);
    let side = |stored: &Option<String>, other| stored.as_deref().and_then(Side::from_id).unwrap_or(other);
    let (a, b) = (side(&edge.from_side, facing.0), side(&edge.to_side, facing.1));
    Some(curve(side_point(from, a), a, side_point(to, b), b))
}

/// Which arrows an edge has: at its start, at its end.
pub fn arrows(edge: &Edge) -> (bool, bool) {
    (edge.from_end.as_deref() == Some("arrow"), edge.to_end.as_deref() != Some("none"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Frame = Frame { x: 0.0, y: 0.0, w: 100.0, h: 100.0 };

    #[test]
    fn an_edge_joins_the_sides_that_face_each_other() {
        let facing = |x, y| facing_sides(A, Frame::new(x, y, 100.0, 100.0));
        assert_eq!(facing(300.0, 20.0), (Side::Right, Side::Left));
        assert_eq!(facing(-300.0, 20.0), (Side::Left, Side::Right));
        assert_eq!(facing(20.0, 300.0), (Side::Bottom, Side::Top));
        assert_eq!(facing(20.0, -300.0), (Side::Top, Side::Bottom));
        assert_eq!(side_point(A, Side::Right), (100.0, 50.0));
        assert_eq!(side_point(A, Side::Top), (50.0, 0.0));
    }

    #[test]
    fn a_curve_leaves_and_arrives_straight() {
        let c = curve((100.0, 50.0), Side::Right, (300.0, 150.0), Side::Left);
        assert_eq!((c.leave, c.arrive), ((200.0, 50.0), (200.0, 150.0)));
        assert_eq!(c.at(0.5), (200.0, 100.0));
        assert!(c.distance((200.0, 100.0)) < 0.1 && c.distance((200.0, 140.0)) > 10.0);
        // The other card lies behind: the curve goes out first.
        let c = curve((100.0, 50.0), Side::Right, (0.0, 50.0), Side::Left);
        assert_eq!(c.leave.0, 162.5);
        assert!(c.frame().has((162.5, 50.0)));
    }

    #[test]
    fn stored_sides_win_and_ends_have_defaults() {
        let board: Canvas = serde_json::from_value(serde_json::json!({
            "nodes": [
                {"id": "a", "type": "group", "x": 0, "y": 0, "width": 100, "height": 100},
                {"id": "b", "type": "group", "x": 300, "y": 0, "width": 100, "height": 100},
            ],
            "edges": [
                {"id": "1", "fromNode": "a", "fromSide": "top", "toNode": "b"},
                {"id": "2", "fromNode": "a", "toNode": "b", "fromEnd": "arrow", "toEnd": "none"},
                {"id": "3", "fromNode": "a", "toNode": "gone"},
            ],
        }))
        .unwrap();
        let c = edge_curve(&board, &board.edges[0]).unwrap();
        assert_eq!((c.from, c.to), ((50.0, 0.0), (300.0, 50.0)));
        assert_eq!((arrows(&board.edges[0]), arrows(&board.edges[1])), ((false, true), (true, false)));
        assert_eq!(edge_curve(&board, &board.edges[2]), None);
    }
}
