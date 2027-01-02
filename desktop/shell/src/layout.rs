//! Which panes are shown and how wide they are. Rules only, no widgets.
//! Lengths are `sp`: they grow with the zoom, as the breakpoints do.

use cerbo_ui::WidthClass;

/// What the middle keeps; the panes beside it give way.
const CONTENT_MIN: f64 = 360.0;
pub const TREE: Limits = Limits { min: 200.0, max: 600.0, standard: 260.0 };
/// At least the tabs beside three buttons of the window.
pub const RIGHT: Limits = Limits { min: 320.0, max: 600.0, standard: 320.0 };
/// What stays visible beside a pane that covers the content.
const BESIDE_COVER: f64 = 48.0;

/// How wide a pane may be made.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub min: f64,
    pub max: f64,
    pub standard: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Tree,
    Right,
}

/// Which panes the person wants beside the content, and which one covers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Panes {
    pub width: WidthClass,
    /// Shown when it has room. Covering the content never changes these two.
    pub tree: bool,
    pub right: bool,
    pub over: Option<Pane>,
}

impl Default for Panes {
    fn default() -> Self {
        Self { width: WidthClass::Wide, tree: true, right: false, over: None }
    }
}

impl Panes {
    /// Whether the pane stands beside the content at this width.
    pub fn docks(&self, pane: Pane) -> bool {
        match self.width {
            WidthClass::Wide => true,
            WidthClass::Medium => pane == Pane::Tree,
            WidthClass::Narrow => false,
        }
    }

    pub fn shown(&self, pane: Pane) -> bool {
        match pane {
            _ if !self.docks(pane) => self.over == Some(pane),
            Pane::Tree => self.tree,
            Pane::Right => self.right,
        }
    }

    /// Show or hide it; `true` when that is a choice to remember.
    pub fn set(&mut self, pane: Pane, on: bool) -> bool {
        if !self.docks(pane) {
            if on {
                self.over = Some(pane);
            } else if self.over == Some(pane) {
                self.over = None;
            }
            return false;
        }
        self.over = None;
        let kept = match pane {
            Pane::Tree => &mut self.tree,
            Pane::Right => &mut self.right,
        };
        std::mem::replace(kept, on) != on
    }

    /// What covers the content closes when the window crosses a limit.
    pub fn resize(&mut self, width: WidthClass) {
        if self.width != width {
            (self.width, self.over) = (width, None);
        }
    }
}

/// The widths of the docked panes in a window: the right one gives way first,
/// then the tree, so that the content keeps its room. 0 is a pane that is not
/// docked; a window of 0 was not measured yet.
pub fn docked_widths(window: f64, tree: f64, right: f64) -> (f64, f64) {
    if window <= 0.0 {
        return (tree, right);
    }
    let room = window - CONTENT_MIN;
    let right = if tree + right > room && right > 0.0 { right.min(RIGHT.min).max(room - tree) } else { right };
    let tree = if tree + right > room && tree > 0.0 { tree.min(TREE.min).max(room - right) } else { tree };
    (tree, right)
}

/// The width of a pane that covers the content.
pub fn cover_width(window: f64, wanted: f64) -> f64 {
    if window <= 0.0 { wanted } else { wanted.min(window - BESIDE_COVER) }
}

/// A width the person drags a pane to; `other` is what the other docked pane
/// takes.
pub fn dragged_width(window: f64, other: f64, limits: Limits, wanted: f64) -> f64 {
    wanted.min(limits.max.min(window - other - CONTENT_MIN)).max(limits.min)
}

/// The right panel may take half of a large window.
pub fn right_limits(window: f64) -> Limits {
    Limits { max: RIGHT.max.max(window / 2.0), ..RIGHT }
}

/// A width from a settings file, or the standard one for junk.
pub fn stored_width(limits: Limits, stored: Option<f64>) -> f64 {
    stored.filter(|w| w.is_finite()).map_or(limits.standard, |w| w.clamp(limits.min, limits.max))
}

/// The hidden sidebar comes at the window's edge and stays until the pointer
/// has passed its other edge.
pub fn peeks(peeking: bool, x: f64, sidebar: f64) -> bool {
    const EDGE: f64 = 8.0;
    if peeking { x <= sidebar } else { x <= EDGE }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Panes {
        fn toggle(&mut self, pane: Pane) -> bool {
            self.set(pane, !self.shown(pane))
        }
    }

    fn panes(width: WidthClass) -> Panes {
        Panes { width, tree: true, right: true, over: None }
    }

    #[test]
    fn both_dock_when_wide_only_the_tree_when_medium_none_when_narrow() {
        let docks = |w| (panes(w).docks(Pane::Tree), panes(w).docks(Pane::Right));
        assert_eq!(docks(WidthClass::Wide), (true, true));
        assert_eq!(docks(WidthClass::Medium), (true, false));
        assert_eq!(docks(WidthClass::Narrow), (false, false));
        let mut p = panes(WidthClass::Wide);
        p.resize(WidthClass::Narrow);
        assert!(!p.shown(Pane::Tree) && !p.shown(Pane::Right), "narrow shows none until one is opened");
    }

    #[test]
    fn a_docked_pane_is_a_choice_to_remember() {
        let mut p = panes(WidthClass::Wide);
        assert!(p.toggle(Pane::Right));
        assert_eq!(p, Panes { right: false, ..panes(WidthClass::Wide) });
        assert!(!p.set(Pane::Right, false), "nothing changed");
        assert!(p.set(Pane::Right, true));
    }

    #[test]
    fn a_medium_window_floats_only_the_right_panel() {
        let mut p = Panes { right: false, ..panes(WidthClass::Medium) };
        assert!(!p.toggle(Pane::Right));
        assert!(p.shown(Pane::Right) && !p.right);
        assert!(p.toggle(Pane::Tree));
        assert_eq!((p.tree, p.over), (false, None));
    }

    #[test]
    fn one_pane_covers_the_content_at_a_time_and_the_choices_stay() {
        let mut p = Panes { tree: false, ..panes(WidthClass::Narrow) };
        for (pane, over) in [
            (Pane::Tree, Some(Pane::Tree)),
            (Pane::Right, Some(Pane::Right)),
            (Pane::Tree, Some(Pane::Tree)),
            (Pane::Tree, None),
            (Pane::Right, Some(Pane::Right)),
        ] {
            assert!(!p.toggle(pane));
            assert_eq!(p.over, over);
        }
        assert!(!p.set(Pane::Tree, false), "hiding the other one changes nothing");
        assert_eq!(p.over, Some(Pane::Right));
        assert_eq!((p.tree, p.right), (false, true));
    }

    #[test]
    fn crossing_a_limit_closes_what_covers_and_brings_back_what_was_docked() {
        let mut p = panes(WidthClass::Medium);
        p.toggle(Pane::Right);
        p.resize(WidthClass::Medium);
        assert_eq!(p.over, Some(Pane::Right), "the same width closes nothing");
        p.resize(WidthClass::Narrow);
        assert_eq!(p.over, None);
        p.resize(WidthClass::Wide);
        assert!(p.shown(Pane::Right) && p.shown(Pane::Tree));
    }

    #[test]
    fn docked_panes_give_way_the_right_one_first() {
        for (window, tree, right, expected) in [
            (1920.0, 600.0, 600.0, (600.0, 600.0)),
            (1280.0, 280.0, 300.0, (280.0, 300.0)),
            (1100.0, 600.0, 600.0, (420.0, 320.0)),
            (1100.0, 400.0, 600.0, (400.0, 340.0)),
            (1000.0, 600.0, 600.0, (320.0, 320.0)),
            // Never below the least.
            (500.0, 600.0, 600.0, (200.0, 320.0)),
            // Only one is docked.
            (700.0, 600.0, 0.0, (340.0, 0.0)),
            (1000.0, 0.0, 600.0, (0.0, 600.0)),
            (800.0, 0.0, 600.0, (0.0, 440.0)),
            // Not measured yet.
            (0.0, 600.0, 600.0, (600.0, 600.0)),
        ] {
            assert_eq!(docked_widths(window, tree, right), expected, "{window} {tree} {right}");
        }
        assert_eq!(cover_width(360.0, 420.0), 312.0);
        assert_eq!(cover_width(800.0, 280.0), 280.0);
    }

    #[test]
    fn a_pane_is_dragged_within_its_limits_and_leaves_the_content_its_room() {
        let tree = |window| dragged_width(window, 280.0, TREE, 9999.0);
        assert_eq!((tree(1000.0), tree(1600.0), tree(700.0)), (360.0, 600.0, 200.0));
        let right = |window| dragged_width(window, 280.0, right_limits(window), 9999.0);
        assert_eq!((right(1920.0), right(1280.0)), (960.0, 640.0));
        assert_eq!(right_limits(1000.0).max, 600.0);
        assert_eq!(dragged_width(1920.0, 0.0, RIGHT, 137.0), 320.0);
    }

    #[test]
    fn junk_in_the_settings_is_the_standard_width() {
        assert_eq!(stored_width(TREE, None), 260.0);
        assert_eq!(stored_width(TREE, Some(f64::NAN)), 260.0);
        assert_eq!(stored_width(TREE, Some(1370.0)), 600.0);
        assert_eq!(stored_width(TREE, Some(300.0)), 300.0);
    }

    #[test]
    fn the_sidebar_peeks_from_the_edge_until_the_pointer_has_passed_it() {
        assert!(peeks(false, 0.0, 260.0) && peeks(false, 8.0, 260.0));
        assert!(!peeks(false, 9.0, 260.0));
        assert!(peeks(true, 137.0, 260.0) && !peeks(true, 261.0, 260.0));
    }
}
