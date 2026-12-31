//! Where the caret goes when a page is edited again.

use cerbo_core::cursor_positions::CursorPosition;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scroll {
    /// This many pixels from the top.
    Top(f64),
    End,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub line: usize,
    /// In characters.
    pub column: usize,
    pub scroll: Scroll,
}

/// `lines` are the lengths of the lines in characters. A line that is still
/// there is used with its column and scroll. Without one the caret goes to
/// line 2, below the title; past the end, to the end.
pub fn restore(lines: &[usize], saved: Option<&CursorPosition>) -> Place {
    let last = lines.len().saturating_sub(1);
    let end = Place { line: last, column: lines.get(last).copied().unwrap_or(0), scroll: Scroll::End };
    let Some(saved) = saved.filter(|s| s.line >= 1) else {
        return if lines.len() < 2 { end } else { Place { line: 1, column: 0, scroll: Scroll::Top(0.0) } };
    };
    let line = saved.line as usize - 1;
    if line > last {
        return end;
    }
    let column = (saved.column.max(1) as usize - 1).min(lines[line]);
    let top = if saved.scroll_top.is_finite() { saved.scroll_top.max(0.0) } else { 0.0 };
    Place { line, column, scroll: Scroll::Top(top) }
}

/// The offset nearest to `top` that shows a row from `row` on, `height` high,
/// in a view `page` high.
pub fn showing(top: f64, page: f64, row: f64, height: f64) -> f64 {
    if row < top {
        row.max(0.0)
    } else if row + height > top + page {
        (row + height - page).max(0.0)
    } else {
        top
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(line: u32, column: u32, scroll_top: f64) -> CursorPosition {
        CursorPosition { line, column, scroll_top }
    }

    const PAGE: [usize; 3] = [7, 4, 4];

    #[test]
    fn a_kept_place_comes_back() {
        let place = restore(&PAGE, Some(&saved(3, 2, 137.0)));
        assert_eq!(place, Place { line: 2, column: 1, scroll: Scroll::Top(137.0) });
    }

    #[test]
    fn an_unknown_page_starts_below_its_title() {
        let start = Place { line: 1, column: 0, scroll: Scroll::Top(0.0) };
        assert_eq!(restore(&PAGE, None), start);
        assert_eq!(restore(&PAGE, Some(&saved(0, 4, 0.0))), start);
        assert_eq!(restore(&[7], None), Place { line: 0, column: 7, scroll: Scroll::End });
        assert_eq!(restore(&[], None), Place { line: 0, column: 0, scroll: Scroll::End });
    }

    #[test]
    fn a_page_that_got_shorter() {
        assert_eq!(restore(&PAGE, Some(&saved(137, 4, 2000.0))), Place { line: 2, column: 4, scroll: Scroll::End });
        assert_eq!(restore(&PAGE, Some(&saved(2, 137, 0.0))).column, 4);
    }

    #[test]
    fn a_broken_scroll_is_the_top() {
        for top in [-5.0, f64::INFINITY, f64::NAN] {
            assert_eq!(restore(&PAGE, Some(&saved(3, 1, top))).scroll, Scroll::Top(0.0));
        }
    }

    #[test]
    fn the_view_moves_only_as_far_as_the_caret_needs() {
        for row in [1500.0, 1370.0, 1750.0] {
            assert_eq!(showing(1370.0, 400.0, row, 20.0), 1370.0);
        }
        assert_eq!(showing(1370.0, 400.0, 137.0, 20.0), 137.0);
        assert_eq!(showing(0.0, 400.0, 1370.0, 20.0), 990.0);
        assert_eq!(showing(1370.0, 400.0, 1760.0, 20.0), 1380.0);
        assert_eq!(showing(137.0, 400.0, -5.0, 20.0), 0.0);
    }
}
