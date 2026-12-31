//! The view onto a board that is larger than its window: the canvas and the
//! ontology graph.

pub type Point = (f64, f64);

/// A box on the board.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Frame {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    /// From one corner to the other, in any order.
    pub fn between(a: Point, b: Point) -> Self {
        Self::new(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
    }

    pub fn middle(&self) -> Point {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn has(&self, (x, y): Point) -> bool {
        x >= self.x && y >= self.y && x <= self.x + self.w && y <= self.y + self.h
    }

    pub fn meets(&self, other: &Frame) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }

    pub fn grown(&self, by: f64) -> Self {
        Self::new(self.x - by, self.y - by, self.w + 2.0 * by, self.h + 2.0 * by)
    }

    /// The smallest box around all of them.
    pub fn around(all: impl IntoIterator<Item = Frame>) -> Option<Self> {
        all.into_iter().reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            Self::new(x, y, (a.x + a.w).max(b.x + b.w) - x, (a.y + a.h).max(b.y + b.h) - y)
        })
    }
}

/// `view = board * zoom + (x, y)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0, zoom: 1.0 }
    }
}

impl Camera {
    pub fn to_view(&self, (x, y): Point) -> Point {
        (x * self.zoom + self.x, y * self.zoom + self.y)
    }

    pub fn to_board(&self, (x, y): Point) -> Point {
        ((x - self.x) / self.zoom, (y - self.y) / self.zoom)
    }

    pub fn frame_to_view(&self, f: Frame) -> Frame {
        let (x, y) = self.to_view((f.x, f.y));
        Frame::new(x, y, f.w * self.zoom, f.h * self.zoom)
    }

    /// Zoom so that the board's point at `at` stays under it.
    pub fn zoomed(&self, factor: f64, at: Point, limits: (f64, f64)) -> Self {
        let zoom = (self.zoom * factor).clamp(limits.0, limits.1);
        let k = zoom / self.zoom;
        Self { x: at.0 - (at.0 - self.x) * k, y: at.1 - (at.1 - self.y) * k, zoom }
    }

    /// Everything of `what` in a view of this size, with `margin` pixels left
    /// around it, never larger than `limits.1`.
    pub fn fitted(what: Frame, size: (f64, f64), margin: (f64, f64), limits: (f64, f64)) -> Self {
        let room = ((size.0 - 2.0 * margin.0).max(1.0), (size.1 - 2.0 * margin.1).max(1.0));
        let zoom = (room.0 / what.w.max(1.0)).min(room.1 / what.h.max(1.0)).clamp(limits.0, limits.1);
        Self { zoom, ..Self::default() }.centred(what.middle(), size)
    }

    pub fn centred(&self, on: Point, size: (f64, f64)) -> Self {
        Self { x: size.0 / 2.0 - on.0 * self.zoom, y: size.1 / 2.0 - on.1 * self.zoom, ..*self }
    }
}

/// How much a pinch of the touchpad or Ctrl with the wheel zooms.
pub fn wheel_factor(pixels: f64) -> f64 {
    2f64.powf(-pixels * 0.002)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: (f64, f64) = (0.05, 4.0);

    #[test]
    fn the_point_under_the_pointer_stays_there() {
        let camera = Camera { x: 20.0, y: -10.0, zoom: 1.0 };
        let at = (137.0, 70.0);
        let next = camera.zoomed(2.0, at, LIMITS);
        assert_eq!(next.zoom, 2.0);
        assert_eq!(next.to_view(camera.to_board(at)), at);
        assert_eq!(camera.zoomed(1000.0, at, LIMITS).zoom, 4.0);
        assert_eq!(camera.zoomed(0.00001, at, LIMITS).zoom, 0.05);
    }

    #[test]
    fn the_wheel_zooms_both_ways() {
        assert!(wheel_factor(-100.0) > 1.0 && wheel_factor(100.0) < 1.0);
        assert_eq!(wheel_factor(0.0), 1.0);
    }

    #[test]
    fn fitting_shows_all_of_it_in_the_middle() {
        let what = Frame::new(-40.0, -60.0, 800.0, 580.0);
        let camera = Camera::fitted(what, (1000.0, 600.0), (50.0, 30.0), (0.05, 1.0));
        let seen = camera.frame_to_view(what);
        assert!(seen.x >= 50.0 && seen.y >= 29.9 && seen.y + seen.h <= 570.1, "{seen:?}");
        assert!((seen.middle().0 - 500.0).abs() < 1e-9);
        assert_eq!(
            Camera::fitted(Frame::new(0.0, 0.0, 10.0, 10.0), (1000.0, 600.0), (0.0, 0.0), (0.05, 1.0)).zoom,
            1.0
        );
    }

    #[test]
    fn frames_meet_and_join() {
        let a = Frame::between((10.0, 10.0), (0.0, 0.0));
        assert!(a.has((10.0, 5.0)) && !a.has((11.0, 5.0)));
        assert!(!a.meets(&Frame::new(10.0, 0.0, 5.0, 5.0)) && a.grown(1.0).meets(&Frame::new(10.0, 0.0, 5.0, 5.0)));
        assert_eq!(Frame::around([a, Frame::new(20.0, -5.0, 1.0, 1.0)]), Some(Frame::new(0.0, -5.0, 21.0, 15.0)));
        assert_eq!(Frame::around([]), None);
    }
}
