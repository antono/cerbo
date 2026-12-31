//! Which part of the board is shown.

use super::board::Rect;

const FURTHEST: f64 = 0.05;
const NEAREST: f64 = 4.0;

/// Where the origin of the board is in the window's area for it, and how large
/// the board is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

impl Default for Camera {
    fn default() -> Camera {
        Camera {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        }
    }
}

impl Camera {
    /// All of `content` in the middle of an area of this size, with a tenth of
    /// it free.
    pub fn around(content: Rect, [w, h]: [f64; 2]) -> Camera {
        let zoom = (w / content.w.max(1.0)).min(h / content.h.max(1.0)) / 1.1;
        let zoom = zoom.clamp(FURTHEST, NEAREST);
        let [x, y] = content.middle();
        Camera {
            x: w / 2.0 - x * zoom,
            y: h / 2.0 - y * zoom,
            zoom,
        }
    }

    /// `factor` times nearer, with what is at `at` staying there.
    pub fn zoomed(self, factor: f64, at: [f64; 2]) -> Camera {
        let zoom = (self.zoom * factor).clamp(FURTHEST, NEAREST);
        let by = zoom / self.zoom;
        Camera {
            x: at[0] - (at[0] - self.x) * by,
            y: at[1] - (at[1] - self.y) * by,
            zoom,
        }
    }

    pub fn to_board(self, [x, y]: [f64; 2]) -> [f64; 2] {
        [(x - self.x) / self.zoom, (y - self.y) / self.zoom]
    }

    pub fn to_screen(self, [x, y]: [f64; 2]) -> [f64; 2] {
        [x * self.zoom + self.x, y * self.zoom + self.y]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_board_fits() {
        let content = Rect {
            x: -40.0,
            y: -60.0,
            w: 800.0,
            h: 580.0,
        };
        let camera = Camera::around(content, [600.0, 400.0]);
        let from = camera.to_screen([content.x, content.y]);
        let to = camera.to_screen([content.x + content.w, content.y + content.h]);
        assert!(from[0] > 0.0 && from[1] > 0.0 && to[0] < 600.0 && to[1] < 400.0);
        assert!((from[1] - (400.0 - to[1])).abs() < 1e-6, "in the middle");
    }

    #[test]
    fn the_pointer_stays_on_its_place() {
        let camera = Camera::default().zoomed(1.5, [137.0, 60.0]);
        assert_eq!(
            (camera.zoom, camera.to_board([137.0, 60.0])),
            (1.5, [137.0, 60.0])
        );
        let far = camera.zoomed(1e-9, [137.0, 60.0]);
        assert_eq!((far.zoom, camera.zoomed(1e9, [0.0, 0.0]).zoom), (0.05, 4.0));
    }
}
