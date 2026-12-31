//! Which rows of a table the grid shows, and in what order. The files keep
//! theirs: sorting and filtering are only for the eye.

use super::around::Around;
use super::values::cell_view;
use cerbo_core::database::{Column, Database, Table};
use std::cmp::Ordering;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Order {
    /// The column's name, and whether the largest comes first.
    pub sort: Option<(String, bool)>,
    /// What a cell must contain.
    pub text: String,
    /// The column it must be in; none is any.
    pub within: Option<String>,
}

fn compare(column: &Column, a: (&str, &str), b: (&str, &str)) -> Ordering {
    match column.column_type.as_str() {
        "number" => match (a.0.parse::<f64>(), b.0.parse::<f64>()) {
            (Ok(a), Ok(b)) => a.total_cmp(&b),
            // What is no number stands after the numbers.
            (a, b) => b.is_ok().cmp(&a.is_ok()),
        },
        "enum" if !column.multiple => {
            let place = |value: &str| column.options.iter().position(|o| o.value == value).unwrap_or(usize::MAX);
            place(a.0).cmp(&place(b.0))
        }
        _ => a.1.to_lowercase().cmp(&b.1.to_lowercase()),
    }
}

/// The positions of the rows to show.
pub fn shown(table: &Table, data: &Database, around: &Around, order: &Order) -> Vec<usize> {
    let text = |row: usize, col: usize| cell_view(&table.columns[col], &table.rows[row][col], data, around).text;
    let wanted = order.text.trim().to_lowercase();
    let column = |name: &String| table.columns.iter().position(|c| c.name == *name);
    let within = order.within.as_ref().and_then(column);
    let mut rows: Vec<usize> = (0..table.rows.len())
        .filter(|row| {
            let mut columns = (0..table.columns.len()).filter(|col| within.is_none_or(|only| only == *col));
            wanted.is_empty() || columns.any(|col| text(*row, col).to_lowercase().contains(&wanted))
        })
        .collect();
    if let Some((col, down)) = order.sort.as_ref().and_then(|(name, down)| Some((column(name)?, *down))) {
        let keys: Vec<String> = (0..table.rows.len()).map(|row| text(row, col)).collect();
        rows.sort_by(|a, b| {
            let key = |row: usize| (table.rows[row][col].as_str(), keys[row].as_str());
            let (a, b) = (key(*a), key(*b));
            // Empty cells are last both ways.
            let empty = a.0.is_empty().cmp(&b.0.is_empty());
            let order = compare(&table.columns[col], a, b);
            empty.then(if down { order.reverse() } else { order })
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::values::tests::{column, plain};
    use serde_json::json;

    fn rows(order: Order) -> Vec<usize> {
        let level = column("level", "enum", json!({ "options": [{ "value": "low" }, { "value": "high" }] }));
        let cells = [["Dune", "412", "high"], ["eden", "", "low"], ["Contact", "1370", ""], ["Solaris", "90", "low"]];
        let table = Table {
            name: "books".into(),
            class: None,
            extra: Default::default(),
            columns: vec![plain("title", "string"), plain("pages", "number"), level],
            ids: vec![String::new(); 4],
            rows: cells.iter().map(|r| r.iter().map(|v| (*v).into()).collect()).collect(),
        };
        let data = Database { uuid: "db".into(), title: "L".into(), tables: vec![], warnings: vec![] };
        shown(&table, &data, &Around::default(), &order)
    }

    fn sorted(name: &str, down: bool) -> Vec<usize> {
        rows(Order { sort: Some((name.into(), down)), ..Order::default() })
    }

    #[test]
    fn each_type_sorts_in_its_own_way_and_empty_cells_are_last() {
        assert_eq!(rows(Order::default()), [0, 1, 2, 3]);
        assert_eq!(sorted("title", false), [2, 0, 1, 3]);
        assert_eq!(sorted("pages", false), [3, 0, 2, 1]);
        assert_eq!(sorted("pages", true), [2, 0, 3, 1]);
        assert_eq!(sorted("level", false), [1, 3, 0, 2]);
        assert_eq!(sorted("gone", false), [0, 1, 2, 3]);
    }

    #[test]
    fn a_filter_looks_at_what_is_shown() {
        let filter = |text: &str, within: Option<&str>| {
            rows(Order { text: text.into(), within: within.map(Into::into), ..Order::default() })
        };
        assert_eq!(filter("DUN", None), [0]);
        assert_eq!(filter("low", None), [1, 3]);
        assert_eq!(filter("137", Some("title")), [] as [usize; 0]);
        assert_eq!(filter("137", Some("pages")), [2]);
    }
}
