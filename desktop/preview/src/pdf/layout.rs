//! Which pages of a PDF are near the view, and how large they are.

/// Steps of the zoom, where 1 is as wide as the view.
const ZOOM_STEPS: [f64; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0];

/// Free at the sides, together.
const SIDES: f64 = 40.0;
/// Between two pages, and above the first.
pub const GAP: f64 = 16.0;

/// The next step up (`1`) or down (`-1`).
pub fn step_zoom(zoom: f64, way: i32) -> f64 {
    let (first, last) = (ZOOM_STEPS[0], ZOOM_STEPS[ZOOM_STEPS.len() - 1]);
    if way > 0 {
        ZOOM_STEPS.into_iter().find(|z| *z > zoom + 1e-9).unwrap_or(last)
    } else {
        ZOOM_STEPS.into_iter().rev().find(|z| *z < zoom - 1e-9).unwrap_or(first)
    }
}

pub fn can_step(zoom: f64, way: i32) -> bool {
    step_zoom(zoom, way) != zoom
}

/// The scale at which a page of this width fills a view of `room`, times
/// `zoom`.
pub fn fit_scale(room: f64, page_width: f64, zoom: f64) -> f64 {
    let room = room - SIDES;
    if room <= 0.0 || page_width <= 0.0 { zoom } else { room / page_width * zoom }
}

/// The pages between `from` and `to` in the column, by their heights.
pub fn pages_between(heights: impl IntoIterator<Item = f64>, from: f64, to: f64) -> Vec<usize> {
    let mut top = GAP;
    let mut near = Vec::new();
    for (index, height) in heights.into_iter().enumerate() {
        if top > to {
            break;
        }
        if top + height >= from {
            near.push(index);
        }
        top += height + GAP;
    }
    near
}

pub fn count(pages: usize) -> String {
    if pages == 1 { "1 page".into() } else { format!("{pages} pages") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_have_ends() {
        assert_eq!(step_zoom(1.0, 1), 1.25);
        assert_eq!(step_zoom(1.0, -1), 0.75);
        assert_eq!(step_zoom(1.37, 1), 1.5);
        assert_eq!(step_zoom(1.37, -1), 1.25);
        assert_eq!((step_zoom(3.0, 1), step_zoom(0.5, -1)), (3.0, 0.5));
        assert!(!can_step(3.0, 1) && can_step(3.0, -1) && !can_step(0.5, -1));
    }

    #[test]
    fn a_page_fills_the_width() {
        assert_eq!(fit_scale(640.0, 300.0, 1.0), 2.0);
        assert_eq!(fit_scale(640.0, 300.0, 1.5), 3.0);
        assert_eq!(fit_scale(0.0, 300.0, 0.5), 0.5);
        assert_eq!(fit_scale(640.0, 0.0, 2.0), 2.0);
    }

    #[test]
    fn only_near_pages_are_drawn() {
        let heights = || std::iter::repeat_n(100.0, 137);
        assert_eq!(pages_between(heights(), 0.0, 50.0), [0]);
        assert_eq!(pages_between(heights(), 0.0, 140.0), [0, 1]);
        assert_eq!(pages_between(heights(), 1160.0, 1300.0), [9, 10, 11]);
        assert_eq!(pages_between(heights(), 1e6, 2e6), [0usize; 0]);
        assert_eq!((count(1), count(137)), ("1 page".into(), "137 pages".into()));
    }
}
