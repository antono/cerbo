//! The order of table rows after a click on a header. Only what is shown is
//! sorted, never the text of the page.

use std::cmp::Ordering;
use std::sync::LazyLock;

use regex::Regex;
use rune_kit::natural_cmp;

use crate::syntax::{Edit, Parsed, Table};

/// A number, maybe with a currency, a percent sign or separators.
static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([-+−]?)[$€£¥₽₴]?\s*(\d[\d\s\u{a0}\u{202f}',.]*)\s*[$€£¥₽₴%]?$")
        .expect("a valid pattern")
});
static THOUSANDS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{1,3}(,\d{3})+$").expect("a valid pattern"));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Order {
    pub column: usize,
    pub descending: bool,
}

impl Order {
    /// What a click on the header of `column` makes of the order so far.
    pub fn after_click(before: Option<Order>, column: usize) -> Order {
        Order {
            column,
            descending: before.is_some_and(|o| o.column == column && !o.descending),
        }
    }
}

fn number(cell: &str) -> Option<f64> {
    let found = NUMBER.captures(cell.trim())?;
    let is_space = |c: char| c.is_whitespace() || c == '\'';
    let digits = found[2].replace(is_space, "");
    let digits = match (digits.rfind(','), digits.rfind('.')) {
        // The later one separates the fraction.
        (Some(comma), Some(dot)) if comma > dot => digits.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => digits.replace(',', ""),
        (Some(_), None) if THOUSANDS.is_match(&digits) => digits.replace(',', ""),
        _ => digits.replace(',', "."),
    };
    let value: f64 = digits.parse().ok()?;
    Some(if matches!(&found[1], "-" | "−") {
        -value
    } else {
        value
    })
}

/// Numbers by value, text in natural order.
fn compare(a: &str, b: &str) -> Ordering {
    match (number(a), number(b)) {
        (Some(a), Some(b)) => a.total_cmp(&b),
        _ => natural_cmp(a, b),
    }
}

/// The rows of `table` in the `order`. Empty cells come last, whatever it is.
fn sorted(table: &Table, order: Order) -> Vec<usize> {
    let cell = |row: &usize| {
        let cells = &table.rows[*row].cells;
        cells.get(order.column).map_or("", |c| c.trim())
    };
    let mut rows: Vec<usize> = (0..table.rows.len()).collect();
    rows.sort_by(|a, b| {
        let (a, b) = (cell(a), cell(b));
        a.is_empty().cmp(&b.is_empty()).then_with(|| {
            let ascending = compare(a, b);
            match order.descending {
                true => ascending.reverse(),
                false => ascending,
            }
        })
    });
    rows
}

/// The edits of the text, with the rows of each table in its order.
pub fn edits(parsed: &Parsed, order: impl Fn(&Table) -> Option<Order>) -> Vec<Edit> {
    let mut edits = parsed.edits.clone();
    for table in &parsed.tables {
        let (Some(order), [first, .., last]) = (order(table), table.rows.as_slice()) else {
            continue;
        };
        let body = first.range.start..last.range.end;
        edits.retain(|(range, _)| range.end <= body.start || range.start >= body.end);
        let rows = table.rows.iter().zip(sorted(table, order));
        edits.extend(rows.map(|(place, row)| {
            let from = table.rows[row].range.clone();
            (place.range.clone(), parsed.edited(from))
        }));
    }
    edits.sort_by_key(|(range, _)| range.start);
    edits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_people_write_them() {
        for (text, value) in [
            ("137", 137.0),
            ("$1,137.50", 1137.5),
            ("1.137,50 €", 1137.5),
            ("1 137", 1137.0),
            ("1'137", 1137.0),
            ("1,137", 1137.0),
            ("1,5", 1.5),
            ("−12 %", -12.0),
        ] {
            assert_eq!(number(text), Some(value), "{text}");
        }
        for text in ["", "v137", "137 km", "2026-12-15"] {
            assert_eq!(number(text), None, "{text}");
        }
    }

    #[test]
    fn rows_move_with_their_edits_and_empty_cells_stay_last() {
        let text = "| a |\n|---|\n| x10 |\n| |\n| X9 |\n| [P]{my:T} |\n";
        let parsed = Parsed::new(text);
        let shown = |descending| {
            let order = Order {
                column: 0,
                descending,
            };
            let mut out = text.to_owned();
            for (range, with) in edits(&parsed, |_| Some(order)).into_iter().rev() {
                out.replace_range(range, &with);
            }
            out.lines().skip(2).map(str::to_owned).collect::<Vec<_>>()
        };
        let mention = "| \u{2063}&#91;P&#93;&#123;my&#58;T&#125; |";
        assert_eq!(shown(false), [mention, "| X9 |", "| x10 |", "| |"]);
        assert_eq!(shown(true), ["| x10 |", "| X9 |", mention, "| |"]);
    }

    #[test]
    fn the_second_click_turns_the_order_round() {
        let first = Order::after_click(None, 1);
        assert!(!first.descending);
        let second = Order::after_click(Some(first), 1);
        assert!(second.descending);
        assert!(!Order::after_click(Some(second), 1).descending);
        assert!(!Order::after_click(Some(first), 0).descending);
    }
}
