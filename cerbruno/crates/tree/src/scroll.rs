//! How far the tree is scrolled. It outlives the tree, which leaves the screen
//! with a hidden sidebar and in a narrow window.

use std::cell::Cell;

use cerbruno_shell::{Shell, Side, Width};
use rune::{ScrollPos, Tx};

use crate::reveal;
use crate::rows::HEIGHT;
use crate::state::{ROWS, Tree};

/// Where the window has the tree. In each place it is another scroll area,
/// which starts at the top.
#[derive(Clone, Copy, PartialEq)]
pub enum Stand {
    /// Beside the page.
    Docked,
    /// Over the page of a narrow window.
    Drawer,
    /// Out at the left edge, while the pointer is over it.
    Out,
}

pub fn stand(s: &Shell) -> Option<Stand> {
    if s.panel_shown(Side::Tree) {
        let narrow = s.width() == Width::Narrow;
        Some(if narrow { Stand::Drawer } else { Stand::Docked })
    } else {
        reveal::is_out(s).then_some(Stand::Out)
    }
}

pub struct Scroll {
    /// The place whose rows are laid out and scrolled to `y`.
    at: Cell<Option<Stand>>,
    y: f32,
    /// How high the rows were when they were scrolled to `y`.
    row_then: f32,
    /// How high they are drawn now.
    row: Cell<f32>,
}

impl Default for Scroll {
    fn default() -> Scroll {
        Scroll {
            at: Cell::default(),
            y: 0.0,
            row_then: HEIGHT,
            row: Cell::new(HEIGHT),
        }
    }
}

/// The rows are drawn this high: more for a finger than for the mouse.
pub fn rows_are(s: &Shell, height: f32) {
    s.get::<Scroll>().row.set(height);
}

/// Whether there are rows to scroll now.
pub fn is_ready(s: &Shell) -> bool {
    let now = stand(s);
    now.is_some() && s.get::<Scroll>().at.get() == now
}

/// Each frame is drawn: a tree that is not in it has to come back later.
pub fn drawn(s: &Shell) {
    if stand(s).is_none() {
        s.get::<Scroll>().at.set(None);
    }
}

/// Another vault: its tree starts at the top.
pub fn reset(s: &mut Shell) {
    if !is_ready(s) {
        s.get_mut::<Scroll>().y = 0.0;
    }
}

/// The rows moved, or came on screen: then they go to where they were, and on
/// to the row that was asked for meanwhile.
pub fn moved(s: &mut Shell, pos: ScrollPos, tx: &mut Tx) {
    tx.live_only();
    let now = stand(s);
    if now.is_none() {
        return;
    }
    let scroll = s.get_mut::<Scroll>();
    let height = scroll.row.get();
    if scroll.at.replace(now) == now {
        scroll.y = pos.offset[1];
        scroll.row_then = height;
        return;
    }
    // The same rows, also when they have another height by now.
    let mut y = scroll.y * (height / scroll.row_then);
    if let Some(row) = s.get_mut::<Tree>().take_reveal() {
        y = with_row(y, pos.viewport[1], row, height);
    }
    tx.scroll_to_instant(ROWS, 0.0, y);
}

/// The smallest move from `y` that shows the whole row in `view` points, where
/// each row has `height`.
fn with_row(y: f32, view: f32, row: usize, height: f32) -> f32 {
    let top = row as f32 * height;
    y.max(top + height - view).min(top)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_shown_by_the_smallest_move() {
        assert_eq!(with_row(0.0, 280.0, 9, 28.0), 0.0);
        assert_eq!(with_row(0.0, 280.0, 10, 28.0), 28.0);
        assert_eq!(with_row(280.0, 280.0, 5, 28.0), 140.0);
        assert_eq!(with_row(280.0, 280.0, 137, 28.0), 3584.0);
        assert_eq!(with_row(0.0, 440.0, 10, 44.0), 44.0);
    }
}
