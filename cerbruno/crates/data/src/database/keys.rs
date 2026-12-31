//! What the keyboard does on a selected cell, as in a spreadsheet.

use cerbo_core::database::{Column, Table};
use rune::{Key, KeyEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub row: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    Go(Cell),
    /// Edit the cell, with the typed text in place of its value.
    Edit(Option<String>),
    /// Yes becomes no.
    Toggle,
    /// Empty the cell.
    Clear,
}

/// The cell after `at`, or before it, across the rows. None past the ends.
pub fn next(at: Cell, table: &Table, back: bool) -> Option<Cell> {
    let columns = table.columns.len();
    let index = at.row * columns + at.column;
    let index = if back {
        index.checked_sub(1)?
    } else {
        index + 1
    };
    (index < table.rows.len() * columns).then(|| Cell {
        row: index / columns,
        column: index % columns,
    })
}

/// Whether the key empties a cell. Outside the grid it deletes the database.
pub fn erases(ev: &KeyEvent) -> bool {
    matches!(ev.key, Key::Delete | Key::Backspace) && is_plain(ev)
}

fn is_plain(ev: &KeyEvent) -> bool {
    !(ev.mods.ctrl || ev.mods.cmd || ev.mods.alt)
}

pub fn act(ev: &KeyEvent, at: Cell, table: &Table) -> Option<Act> {
    let last = Cell {
        row: table.rows.len().checked_sub(1)?,
        column: table.columns.len().checked_sub(1)?,
    };
    let column = &table.columns[at.column.min(last.column)];
    let go = |row: usize, column: usize| {
        Some(Act::Go(Cell {
            row: row.min(last.row),
            column: column.min(last.column),
        }))
    };
    match &ev.key {
        Key::Up => go(at.row.saturating_sub(1), at.column),
        Key::Down => go(at.row + 1, at.column),
        Key::Left => go(at.row, at.column.saturating_sub(1)),
        Key::Right => go(at.row, at.column + 1),
        Key::Home => go(at.row, 0),
        Key::End => go(at.row, last.column),
        Key::Tab => next(at, table, ev.mods.shift).map(Act::Go),
        Key::Enter | Key::Function(2) => Some(edit(column, None)),
        _ if erases(ev) => Some(Act::Clear),
        Key::Text(typed) if is_bool(column) => (typed == " ").then_some(Act::Toggle),
        Key::Text(typed) if is_plain(ev) => Some(edit(column, Some(typed.clone()))),
        _ => None,
    }
}

fn edit(column: &Column, typed: Option<String>) -> Act {
    if is_bool(column) {
        Act::Toggle
    } else if column.column_type == "datetime" {
        // Its editor has no text to start with.
        Act::Edit(None)
    } else {
        Act::Edit(typed)
    }
}

pub fn is_bool(column: &Column) -> bool {
    column.column_type == "bool"
}

pub fn toggled(value: &str) -> &'static str {
    if value == "true" { "false" } else { "true" }
}

#[cfg(test)]
mod tests {
    use rune::Mods;

    use super::*;
    use crate::database::tests::table;

    fn cell(row: usize, column: usize) -> Cell {
        Cell { row, column }
    }

    #[test]
    fn moving_stops_at_the_edges_and_tab_goes_on_in_the_next_row() {
        let t = table("t", &["a", "b"], &[("1", &["", ""]), ("2", &["", ""])]);
        let press = |key, at| {
            let mods = Mods::NONE;
            act(&KeyEvent { key, mods }, at, &t)
        };
        assert_eq!(press(Key::Up, cell(0, 1)), Some(Act::Go(cell(0, 1))));
        assert_eq!(press(Key::Down, cell(0, 1)), Some(Act::Go(cell(1, 1))));
        assert_eq!(press(Key::Right, cell(0, 1)), Some(Act::Go(cell(0, 1))));
        assert_eq!(press(Key::Home, cell(1, 1)), Some(Act::Go(cell(1, 0))));
        assert_eq!(press(Key::End, cell(1, 0)), Some(Act::Go(cell(1, 1))));
        assert_eq!(press(Key::Tab, cell(0, 1)), Some(Act::Go(cell(1, 0))));
        assert_eq!(press(Key::Tab, cell(1, 1)), None);
        assert_eq!(next(cell(1, 0), &t, true), Some(cell(0, 1)));
        assert_eq!(next(cell(0, 0), &t, true), None);
    }

    #[test]
    fn typing_starts_the_editor_that_can_take_it() {
        let mut t = table("t", &["a"], &[("1", &[""])]);
        let mut press = |kind: &str, key| {
            t.columns[0].column_type = kind.to_owned();
            let mods = Mods::NONE;
            act(&KeyEvent { key, mods }, cell(0, 0), &t)
        };
        let typed = || Key::Text("3".into());
        assert_eq!(press("number", typed()), Some(Act::Edit(Some("3".into()))));
        // A list is searched for it.
        for kind in ["ref", "page", "enum", "file"] {
            assert_eq!(press(kind, typed()), Some(Act::Edit(Some("3".into()))));
        }
        assert_eq!(press("datetime", typed()), Some(Act::Edit(None)));
        assert_eq!(press("bool", typed()), None);
        assert_eq!(press("bool", Key::Text(" ".into())), Some(Act::Toggle));
        assert_eq!(press("bool", Key::Enter), Some(Act::Toggle));
        assert_eq!(press("string", Key::Function(2)), Some(Act::Edit(None)));
        assert_eq!(press("string", Key::Escape), None);
        for kind in ["string", "bool", "ref"] {
            assert_eq!(press(kind, Key::Delete), Some(Act::Clear));
            assert_eq!(press(kind, Key::Backspace), Some(Act::Clear));
        }
    }
}
