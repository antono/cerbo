//! Which panels are on screen and how wide they are.

/// How much room the window has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Width {
    /// Both side panels stand beside the main area.
    #[default]
    Wide,
    /// The right panel floats over it.
    Medium,
    /// Both float: the tree from the left, the right panel from below.
    Narrow,
}

impl Width {
    pub(crate) fn of(points: f32) -> Width {
        if points >= 1000.0 {
            Width::Wide
        } else if points >= 700.0 {
            Width::Medium
        } else {
            Width::Narrow
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Tree,
    Right,
}

impl Side {
    /// Whether the panel stands beside the main area in this window.
    pub(crate) fn is_docked(self, width: Width) -> bool {
        match self {
            Side::Tree => width != Width::Narrow,
            Side::Right => width == Width::Wide,
        }
    }
}

pub(crate) const TREE_WIDTH: f32 = 260.0;
pub(crate) const RIGHT_WIDTH: f32 = 280.0;
/// What the panels leave for the main area.
const MAIN_MIN: f32 = 360.0;
const TREE_MIN: f32 = 200.0;
const RIGHT_MIN: f32 = 250.0;
const PANEL_MAX: f32 = 600.0;

/// The widths of the docked panels, 0 for one that is not there. The right one
/// gives way first; the stored widths stay, so a wider window gets them back.
pub(crate) fn docked(window: f32, tree: f32, right: f32) -> (f32, f32) {
    let room = window - MAIN_MIN;
    let (mut t, mut r) = (tree, right);
    if t + r > room && r > 0.0 {
        r = (room - t).max(r.min(RIGHT_MIN));
    }
    if t + r > room && t > 0.0 {
        t = (room - r).max(t.min(TREE_MIN));
    }
    (t, r)
}

/// `points` within what the panel may be dragged to. `other` is the width of
/// the other docked panel.
pub(crate) fn dragged(side: Side, points: f32, window: f32, other: f32) -> f32 {
    let (min, max) = match side {
        Side::Tree => (TREE_MIN, PANEL_MAX),
        Side::Right => (RIGHT_MIN, PANEL_MAX.max((window / 2.0).floor())),
    };
    let max = max.min(window - other - MAIN_MIN).max(min);
    points.clamp(min, max)
}

/// The steps of the interface zoom.
const ZOOMS: [f64; 11] = [0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];

/// The stored zoom, or 1 when it makes no sense.
pub(crate) fn zoom(stored: Option<f64>) -> f64 {
    match stored {
        Some(z) if z.is_finite() && z > 0.0 => z.clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]),
        _ => 1.0,
    }
}

pub(crate) fn zoomed_in(from: f64) -> f64 {
    let next = ZOOMS.into_iter().find(|z| *z > from + 0.001);
    next.unwrap_or(from)
}

pub(crate) fn zoomed_out(from: f64) -> f64 {
    let next = ZOOMS.into_iter().rev().find(|z| *z < from - 0.001);
    next.unwrap_or(from)
}

/// Which of the tabs `offered` is drawn as the selected one: the remembered
/// one, or else the agent, or else the first. The remembered one stays
/// remembered for the next object that has it.
pub(crate) fn shown_tab(
    remembered: Option<&str>,
    offered: &[&'static str],
) -> Option<&'static str> {
    let find = |id: &str| offered.iter().copied().find(|t| *t == id);
    find(remembered.unwrap_or("links"))
        .or_else(|| find("agent"))
        .or_else(|| offered.first().copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_decides_what_is_docked() {
        assert_eq!(Width::of(1000.0), Width::Wide);
        assert_eq!(Width::of(999.0), Width::Medium);
        assert_eq!(Width::of(700.0), Width::Medium);
        assert_eq!(Width::of(699.0), Width::Narrow);
        let docked = |side: Side| {
            [Width::Wide, Width::Medium, Width::Narrow].map(|width| side.is_docked(width))
        };
        assert_eq!(docked(Side::Tree), [true, true, false]);
        assert_eq!(docked(Side::Right), [true, false, false]);
    }

    #[test]
    fn the_right_panel_gives_way_first() {
        assert_eq!(docked(1100.0, 260.0, 280.0), (260.0, 280.0));
        assert_eq!(docked(1000.0, 260.0, 600.0), (260.0, 380.0));
        assert_eq!(docked(1000.0, 500.0, 600.0), (390.0, 250.0));
        assert_eq!(docked(700.0, 500.0, 0.0), (340.0, 0.0));
        assert_eq!(docked(1000.0, 0.0, 0.0), (0.0, 0.0));
    }

    #[test]
    fn a_dragged_panel_leaves_room_for_the_page() {
        assert_eq!(dragged(Side::Tree, 137.0, 1400.0, 280.0), 200.0);
        assert_eq!(dragged(Side::Tree, 900.0, 1400.0, 280.0), 600.0);
        assert_eq!(dragged(Side::Tree, 900.0, 1000.0, 280.0), 360.0);
        assert_eq!(dragged(Side::Right, 900.0, 2000.0, 260.0), 900.0);
        assert_eq!(dragged(Side::Right, 1100.0, 2000.0, 260.0), 1000.0);
        assert_eq!(dragged(Side::Right, 137.0, 2000.0, 260.0), 250.0);
    }

    #[test]
    fn zoom_goes_through_its_steps() {
        for bad in [None, Some(f64::NAN), Some(-1.0), Some(0.0)] {
            assert_eq!(zoom(bad), 1.0);
        }
        assert_eq!((zoom(Some(0.1)), zoom(Some(137.0))), (0.5, 2.0));
        assert_eq!((zoomed_in(1.0), zoomed_out(1.0)), (1.1, 0.9));
        assert_eq!((zoomed_in(1.2), zoomed_out(1.2)), (1.25, 1.1));
        assert_eq!((zoomed_in(2.0), zoomed_out(0.5)), (2.0, 0.5));
    }

    #[test]
    fn the_remembered_tab_wins_where_it_exists() {
        let page = ["attachments", "links", "outline", "agent"];
        assert_eq!(shown_tab(None, &page), Some("links"));
        assert_eq!(shown_tab(Some("outline"), &page), Some("outline"));
        assert_eq!(
            shown_tab(Some("outline"), &["links", "agent"]),
            Some("agent")
        );
        assert_eq!(shown_tab(Some("137"), &["links"]), Some("links"));
        assert_eq!(shown_tab(None, &[]), None);
    }
}
