//! What keys do in the grid, and the edits it sends.

use cerbo_core::database::Table;
use cerbo_core::database_edit::DatabaseEdit;
use gtk::gdk::{Key, ModifierType};

/// A place in the grid as it is shown: sorted and filtered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub row: usize,
    pub col: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GridKey {
    Move(Place),
    /// Edit, starting with this text instead of the value.
    Edit(Option<char>),
    Toggle,
    /// Follow the link of the cell.
    Open,
    Clear,
    None,
}

/// The cell after `at`, or before it, across rows.
pub fn next(at: Place, rows: usize, cols: usize, backwards: bool) -> Option<Place> {
    let index = at.row * cols + at.col;
    let index = if backwards { index.checked_sub(1)? } else { index + 1 };
    (cols > 0 && index < rows * cols).then(|| Place { row: index / cols, col: index % cols })
}

/// Edited in a list or a calendar: a typed letter starts no text.
const PICKED: [&str; 5] = ["ref", "page", "enum", "file", "datetime"];

pub fn grid_key(key: Key, state: ModifierType, at: Place, (rows, cols): (usize, usize), kind: &str) -> GridKey {
    let ctrl = state.contains(ModifierType::CONTROL_MASK);
    let other = state.intersects(ModifierType::ALT_MASK | ModifierType::SUPER_MASK | ModifierType::META_MASK);
    let to = |row: usize, col: usize| {
        GridKey::Move(Place { row: row.min(rows.saturating_sub(1)), col: col.min(cols.saturating_sub(1)) })
    };
    let is_bool = kind == "bool";
    if other {
        return GridKey::None;
    }
    match key {
        Key::Up | Key::KP_Up => to(at.row.saturating_sub(1), at.col),
        Key::Down | Key::KP_Down => to(at.row + 1, at.col),
        Key::Left | Key::KP_Left => to(at.row, at.col.saturating_sub(1)),
        Key::Right | Key::KP_Right => to(at.row, at.col + 1),
        Key::Page_Up | Key::KP_Page_Up if !ctrl => to(at.row.saturating_sub(10), at.col),
        Key::Page_Down | Key::KP_Page_Down if !ctrl => to(at.row + 10, at.col),
        Key::Home | Key::KP_Home => to(if ctrl { 0 } else { at.row }, 0),
        Key::End | Key::KP_End => to(if ctrl { rows } else { at.row }, cols),
        Key::Tab | Key::ISO_Left_Tab if !ctrl => {
            let backwards = key == Key::ISO_Left_Tab || state.contains(ModifierType::SHIFT_MASK);
            next(at, rows, cols, backwards).map_or(GridKey::None, GridKey::Move)
        }
        Key::Return | Key::KP_Enter if ctrl => GridKey::Open,
        Key::Return | Key::KP_Enter | Key::F2 | Key::space if is_bool => GridKey::Toggle,
        Key::Return | Key::KP_Enter | Key::F2 => GridKey::Edit(None),
        Key::Delete | Key::KP_Delete | Key::BackSpace if !ctrl => GridKey::Clear,
        _ => match key.to_unicode().filter(|c| !ctrl && !is_bool && !c.is_control()) {
            Some(typed) => GridKey::Edit((!PICKED.contains(&kind)).then_some(typed)),
            None => GridKey::None,
        },
    }
}

pub fn toggled(value: &str) -> &'static str {
    if value == "true" { "false" } else { "true" }
}

/// A table written by hand has no row ids; it gets them before its first edit.
pub fn needs_ids(table: &Table) -> bool {
    table.ids.iter().any(String::is_empty)
}

pub fn cell_edit(table: &Table, row: usize, col: usize, value: String) -> DatabaseEdit {
    DatabaseEdit::UpdateRow {
        table: table.name.clone(),
        id: table.ids[row].clone(),
        cells: [(table.columns[col].name.clone(), value)].into(),
    }
}

/// Only the cells a row form changed; none when there are none. Without `row`
/// it is a new one.
pub fn form_edit(table: &Table, row: Option<usize>, values: &[String]) -> Option<DatabaseEdit> {
    let before = |i: usize| row.map_or("", |r| &table.rows[r][i]);
    let changed = table.columns.iter().zip(values).enumerate().filter(|(i, (_, v))| before(*i) != v.as_str());
    let cells: std::collections::BTreeMap<_, _> = changed.map(|(_, (c, v))| (c.name.clone(), v.clone())).collect();
    let name = table.name.clone();
    match row {
        None => Some(DatabaseEdit::AddRow { table: name, cells }),
        Some(_) if cells.is_empty() => None,
        Some(row) => Some(DatabaseEdit::UpdateRow { table: name, id: table.ids[row].clone(), cells }),
    }
}

/// Core says that somebody deleted the row: the grid is old.
pub fn row_is_gone(error: &str) -> bool {
    error.contains("no longer exists")
}

/// What core refused, as a sentence: it answers programs as well, with lower
/// case, straight quotes and `1 cells`.
pub fn sentence(refusal: &str) -> String {
    let text = refusal
        .replace(": 1 cells use it", ": 1 cell uses it")
        .replace(": 1 cells do not fit", ": 1 cell does not fit");
    let mut out = String::new();
    let (mut open, mut chars) = (false, text.chars().peekable());
    while let Some(c) = chars.next() {
        match c {
            // Inside of quotes these two have a backslash before them.
            '\\' if open && matches!(chars.peek(), Some('"' | '\\')) => out.extend(chars.next()),
            '"' => {
                out.push(if open { '”' } else { '“' });
                open = !open;
            }
            c => out.push(c),
        }
    }
    if open {
        // These quotes were no pairs.
        out = text;
    }
    // A path stays as it is.
    let is_word = out.split_whitespace().next().is_some_and(|w| w.chars().all(char::is_alphabetic));
    if let Some(first) = out.chars().next().filter(|_| is_word) {
        out.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
    }
    if out.ends_with(|c: char| c.is_alphanumeric() || c == '”') {
        out.push('.');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::values::tests::plain;

    fn books() -> Table {
        Table {
            name: "books".into(),
            class: None,
            extra: Default::default(),
            columns: vec![plain("title", "string"), plain("pages", "number"), plain("read", "bool")],
            ids: vec!["b1".into(), "b2".into()],
            rows: vec![vec!["Dune".into(), "412".into(), "true".into()], vec!["Eden".into(), "".into(), "".into()]],
        }
    }

    fn at(row: usize, col: usize) -> Place {
        Place { row, col }
    }

    fn press(key: Key, at: Place, kind: &str) -> GridKey {
        grid_key(key, ModifierType::empty(), at, (2, 3), kind)
    }

    #[test]
    fn arrows_home_and_end_stay_inside() {
        assert_eq!(press(Key::Down, at(0, 0), "string"), GridKey::Move(at(1, 0)));
        assert_eq!(press(Key::Down, at(1, 0), "string"), GridKey::Move(at(1, 0)));
        assert_eq!(press(Key::Left, at(0, 0), "string"), GridKey::Move(at(0, 0)));
        assert_eq!(press(Key::End, at(0, 0), "string"), GridKey::Move(at(0, 2)));
    }

    #[test]
    fn tab_goes_across_rows() {
        assert_eq!(press(Key::Tab, at(0, 2), "bool"), GridKey::Move(at(1, 0)));
        assert_eq!(press(Key::ISO_Left_Tab, at(1, 0), "string"), GridKey::Move(at(0, 2)));
        assert_eq!(press(Key::Tab, at(1, 2), "bool"), GridKey::None);
        assert_eq!(next(at(0, 0), 0, 3, false), None);
    }

    #[test]
    fn typing_edits_and_a_yes_or_no_toggles() {
        assert_eq!(press(Key::Return, at(0, 0), "string"), GridKey::Edit(None));
        assert_eq!(press(Key::F2, at(0, 1), "number"), GridKey::Edit(None));
        assert_eq!(press(Key::_7, at(0, 1), "number"), GridKey::Edit(Some('7')));
        for kind in ["ref", "enum", "file", "datetime"] {
            assert_eq!(press(Key::a, at(0, 0), kind), GridKey::Edit(None));
        }
        assert_eq!(grid_key(Key::n, ModifierType::CONTROL_MASK, at(0, 0), (2, 3), "string"), GridKey::None);
        assert_eq!(press(Key::space, at(0, 2), "bool"), GridKey::Toggle);
        assert_eq!(press(Key::Return, at(0, 2), "bool"), GridKey::Toggle);
        assert_eq!(press(Key::x, at(0, 2), "bool"), GridKey::None);
        assert_eq!([toggled("true"), toggled("false"), toggled("")], ["false", "true", "true"]);
    }

    #[test]
    fn an_edit_names_the_row_and_the_column() {
        let edit = cell_edit(&books(), 1, 1, "137".into());
        let cells = [("pages".to_owned(), "137".to_owned())].into();
        assert_eq!(edit, DatabaseEdit::UpdateRow { table: "books".into(), id: "b2".into(), cells });
    }

    #[test]
    fn a_form_saves_what_it_changed() {
        let values = |v: [&str; 3]| v.map(String::from);
        let edit = form_edit(&books(), Some(0), &values(["Dune", "413", "true"]));
        let cells = [("pages".to_owned(), "413".to_owned())].into();
        assert_eq!(edit, Some(DatabaseEdit::UpdateRow { table: "books".into(), id: "b1".into(), cells }));
        assert_eq!(form_edit(&books(), Some(0), &values(["Dune", "412", "true"])), None);
        let cells = [("title".to_owned(), "Solaris".to_owned())].into();
        let added = form_edit(&books(), None, &values(["Solaris", "", ""]));
        assert_eq!(added, Some(DatabaseEdit::AddRow { table: "books".into(), cells }));
    }

    #[test]
    fn a_refusal_of_core_becomes_a_sentence() {
        for (core, said) in [
            (
                r#"option "wanted" cannot be deleted: 1 cells use it"#,
                "Option “wanted” cannot be deleted: 1 cell uses it.",
            ),
            (r#"option "a" cannot be deleted: 21 cells use it"#, "Option “a” cannot be deleted: 21 cells use it."),
            (
                r#"column "title" keeps its type: 1 cells do not fit a number, starting with "5\" disk""#,
                "Column “title” keeps its type: 1 cell does not fit a number, starting with “5\" disk”.",
            ),
            (r#"tables/books.csv: a stray " here"#, r#"tables/books.csv: a stray " here."#),
            ("Already a sentence.", "Already a sentence."),
            ("", ""),
        ] {
            assert_eq!(sentence(core), said);
        }
    }

    #[test]
    fn ids_and_gone_rows_are_known() {
        assert!(!needs_ids(&books()));
        assert!(needs_ids(&Table { ids: vec!["".into(), "".into()], ..books() }));
        assert!(row_is_gone("the row no longer exists in table \"books\""));
    }
}
