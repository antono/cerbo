//! The maths of the zoom viewer. A view is the scale of the content and where
//! its upper left corner is in the stage.

pub const MIN_SCALE: f64 = 0.1;
pub const MAX_SCALE: f64 = 10.0;
/// One press of a button or key: this much larger or smaller.
pub const STEP: f64 = 1.25;
const MARGIN: f64 = 16.0;

pub type Size = (f64, f64);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub scale: f64,
    pub x: f64,
    pub y: f64,
}

/// In the middle of the stage at `scale`.
pub fn centred(content: Size, stage: Size, scale: f64) -> View {
    let scale = scale.clamp(MIN_SCALE, MAX_SCALE);
    View { scale, x: (stage.0 - content.0 * scale) / 2.0, y: (stage.1 - content.1 * scale) / 2.0 }
}

/// All of it with a margin, never larger than it is.
pub fn fit(content: Size, stage: Size) -> View {
    if content.0 <= 0.0 || content.1 <= 0.0 {
        return View { scale: 1.0, x: 0.0, y: 0.0 };
    }
    let room = |side: f64| (side - 2.0 * MARGIN).max(1.0);
    centred(content, stage, (room(stage.0) / content.0).min(room(stage.1) / content.1).min(1.0))
}

/// `factor` times larger; what is at `at` in the stage stays there.
pub fn zoom_at(view: View, factor: f64, at: (f64, f64)) -> View {
    let scale = (view.scale * factor).clamp(MIN_SCALE, MAX_SCALE);
    let k = scale / view.scale;
    View { scale, x: at.0 - (at.0 - view.x) * k, y: at.1 - (at.1 - view.y) * k }
}

/// Two fingers: `factor` times larger around `from`, the point between them,
/// which then moves with them to `to`.
pub fn pinched(view: View, factor: f64, from: (f64, f64), to: (f64, f64)) -> View {
    let view = zoom_at(view, factor, from);
    View { x: view.x + to.0 - from.0, y: view.y + to.1 - from.1, ..view }
}

/// The wheel's factor for a way in pixels; down makes it smaller.
pub fn wheel_factor(pixels: f64) -> f64 {
    (-pixels * 0.002).exp()
}

/// `137%`.
pub fn percent(scale: f64) -> String {
    format!("{}%", (scale * 100.0).round())
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAGE: Size = (1000.0, 600.0);

    #[test]
    fn a_small_picture_keeps_its_size_and_a_large_one_fits() {
        assert_eq!(fit((100.0, 50.0), STAGE), View { scale: 1.0, x: 450.0, y: 275.0 });
        let view = fit((2000.0, 600.0), STAGE);
        assert_eq!(view.scale, 968.0 / 2000.0);
        assert_eq!(view.x, MARGIN);
        assert!(view.y > MARGIN);
        assert_eq!(fit((0.0, 10.0), STAGE), View { scale: 1.0, x: 0.0, y: 0.0 });
        assert_eq!(fit((10.0, 10.0), (0.0, 0.0)).scale, MIN_SCALE);
    }

    #[test]
    fn the_point_under_the_pointer_stays() {
        let view = View { scale: 1.0, x: 100.0, y: 50.0 };
        let at = (300.0, 200.0);
        let content = |v: View| ((at.0 - v.x) / v.scale, (at.1 - v.y) / v.scale);
        for factor in [STEP, 1.0 / STEP, 3.7] {
            let (a, b) = (content(view), content(zoom_at(view, factor, at)));
            assert!((a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
        }
    }

    #[test]
    fn two_fingers_keep_what_is_between_them() {
        let view = View { scale: 1.0, x: 100.0, y: 50.0 };
        let (from, to) = ((300.0, 200.0), (337.0, 180.0));
        let pinched = pinched(view, 1.37, from, to);
        assert_eq!(pinched.scale, 1.37);
        let content = |v: View, at: (f64, f64)| ((at.0 - v.x) / v.scale, (at.1 - v.y) / v.scale);
        let (a, b) = (content(view, from), content(pinched, to));
        assert!((a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9, "{a:?} {b:?}");
    }

    #[test]
    fn the_scale_has_ends() {
        let view = View { scale: 9.0, x: 0.0, y: 0.0 };
        assert_eq!(zoom_at(view, 100.0, (0.0, 0.0)).scale, MAX_SCALE);
        assert_eq!(zoom_at(view, 0.001, (0.0, 0.0)).scale, MIN_SCALE);
        // At the end nothing moves either.
        let end = View { scale: MAX_SCALE, x: 5.0, y: 7.0 };
        assert_eq!(zoom_at(end, STEP, (300.0, 200.0)), end);
        assert_eq!(centred((10.0, 10.0), STAGE, 137.0).scale, MAX_SCALE);
    }

    #[test]
    fn the_wheel_is_smooth_and_goes_both_ways() {
        assert_eq!(wheel_factor(0.0), 1.0);
        assert!(wheel_factor(-100.0) > 1.0 && wheel_factor(100.0) < 1.0);
        assert!((wheel_factor(50.0) * wheel_factor(-50.0) - 1.0).abs() < 1e-12);
        assert_eq!(percent(1.3725), "137%");
    }
}
