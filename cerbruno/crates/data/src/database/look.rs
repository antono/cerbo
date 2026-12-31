//! How a stored cell looks: its text, what it opens, and what is wrong with
//! it.

use std::collections::{HashMap, HashSet};

use cerbo_core::database::{Column, Database, Table, expected_value, page_link_uuid};
use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbruno_shell::Objects;

use super::cells;

/// The pages of a class, as far as the index knows them.
#[derive(Debug, Default)]
pub struct ClassPages {
    pub uuids: HashSet<String>,
    /// Why all pages are listed.
    pub note: Option<String>,
    pub narrowed: bool,
}

/// What is around a cell: the other tables, the objects of the vault and the
/// pages of each class that a column names.
#[derive(Clone, Copy)]
pub struct Around<'a> {
    pub data: &'a Database,
    pub objects: &'a Objects,
    pub classes: &'a HashMap<String, ClassPages>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Good,
    /// Not of the column's type.
    Invalid,
    /// The row, the page or the attachment is not there.
    Missing,
    /// A page of another class, which may still be saved.
    OtherClass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opens {
    Page(String),
    Address(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellLook {
    pub text: String,
    pub fit: Fit,
    pub opens: Option<Opens>,
    /// The values of a column with several.
    pub items: Vec<CellLook>,
}

impl CellLook {
    fn new(text: impl Into<String>, fit: Fit) -> CellLook {
        CellLook {
            text: text.into(),
            fit,
            opens: None,
            items: Vec::new(),
        }
    }

    fn opens(mut self, what: Opens) -> CellLook {
        self.opens = Some(what);
        self
    }
}

pub fn look(column: &Column, value: &str, around: Around) -> CellLook {
    if value.is_empty() {
        CellLook::new("", Fit::Good)
    } else if !column.fits(value) {
        CellLook::new(value, Fit::Invalid)
    } else if column.multiple {
        let values = column.values(value).into_iter();
        let items: Vec<_> = values.map(|v| look_of_one(column, v, around)).collect();
        let worst = [Fit::Missing, Fit::OtherClass]
            .into_iter()
            .find(|fit| items.iter().any(|i| i.fit == *fit));
        let texts: Vec<_> = items.iter().map(|i| i.text.as_str()).collect();
        CellLook {
            items: items.clone(),
            ..CellLook::new(texts.join(", "), worst.unwrap_or(Fit::Good))
        }
    } else {
        look_of_one(column, value, around)
    }
}

/// One value that has the form of the column's type.
pub fn look_of_one(column: &Column, value: &str, around: Around) -> CellLook {
    let missing = || CellLook::new(value, Fit::Missing);
    match column.column_type.as_str() {
        "ref" => match target(column, around.data).and_then(|t| row_label(t, value)) {
            Some(label) => CellLook::new(label, Fit::Good),
            None => missing(),
        },
        "page" => match linked(value, around.objects).filter(|e| is_page(e, around.objects)) {
            Some(page) => {
                let class = column.class.as_ref().and_then(|c| around.classes.get(c));
                let other = class.is_some_and(|c| c.narrowed && !c.uuids.contains(&page.uuid));
                let fit = if other { Fit::OtherClass } else { Fit::Good };
                CellLook::new(title(page), fit).opens(Opens::Page(page.uuid.clone()))
            }
            None => missing(),
        },
        "file" => match linked(value, around.objects).filter(|e| is_file(e)) {
            Some(file) => CellLook::new(title(file), Fit::Good),
            None => missing(),
        },
        "url" => CellLook::new(value, Fit::Good).opens(Opens::Address(value.to_owned())),
        "email" => CellLook::new(value, Fit::Good).opens(Opens::Address(format!("mailto:{value}"))),
        _ => CellLook::new(cells::words(column, value), Fit::Good),
    }
}

/// What a marked cell says besides its text.
pub fn note(column: &Column, fit: Fit) -> Option<String> {
    match fit {
        Fit::Good => None,
        Fit::Invalid => {
            let expected = expected_value(&column.column_type);
            Some(format!("does not fit: expected {expected}"))
        }
        Fit::Missing => Some(
            match column.column_type.as_str() {
                "page" => "page not found",
                "file" => "attachment not found",
                _ => "row not found",
            }
            .to_owned(),
        ),
        Fit::OtherClass => {
            let class = column.class.as_deref().unwrap_or_default();
            Some(format!("not a {class}"))
        }
    }
}

/// Why `value` cannot be saved in `column`.
pub fn refusal(column: &Column, value: &str, around: Around) -> Option<String> {
    let fit = look(column, value, around).fit;
    matches!(fit, Fit::Invalid | Fit::Missing).then(|| refusal_of(column))
}

pub fn refusal_of(column: &Column) -> String {
    let expected = expected_value(&column.column_type);
    format!("{}: expected {expected}", column.name)
}

/// The table the rows of a `ref` column are from.
pub fn target<'a>(column: &Column, data: &'a Database) -> Option<&'a Table> {
    let name = column.references.as_deref()?;
    data.tables.iter().find(|t| t.name == name)
}

/// The first value of the row that says something.
pub fn label_of(row: &[String]) -> &str {
    let first = row.iter().find(|v| !v.is_empty());
    first.map_or("(empty row)", |v| v.as_str())
}

fn row_label<'a>(table: &'a Table, id: &str) -> Option<&'a str> {
    let row = table.ids.iter().position(|i| i == id)?;
    Some(label_of(&table.rows[row]))
}

fn linked<'a>(value: &str, objects: &'a Objects) -> Option<&'a ObjectEntry> {
    objects.entry(&page_link_uuid(value)?)
}

pub fn title(entry: &ObjectEntry) -> &str {
    if entry.title.is_empty() {
        "Untitled"
    } else {
        &entry.title
    }
}

/// What a `page` cell can link: not a memory, and nothing that is not kept.
pub fn is_page(entry: &ObjectEntry, objects: &Objects) -> bool {
    entry.has_page && entry.object_type != ObjectType::Memory && !objects.is_temporary(&entry.uuid)
}

pub fn is_file(entry: &ObjectEntry) -> bool {
    entry.object_type == ObjectType::Attachment
}

/// What the column dialog calls each type, in the order it offers them.
pub const TYPES: [(&str, &str); 12] = [
    ("string", "Text"),
    ("number", "Number"),
    ("bool", "Yes / no"),
    ("date", "Date"),
    ("datetime", "Date and time"),
    ("duration", "Duration"),
    ("url", "URL"),
    ("email", "Email"),
    ("enum", "Choice"),
    ("ref", "Row of a table"),
    ("page", "Page"),
    ("file", "File"),
];

/// The type under the name of a column.
pub fn type_label(column: &Column) -> String {
    let kind = column.column_type.as_str();
    let known = TYPES.iter().find(|(id, _)| *id == kind);
    let base = match &column.references {
        Some(table) if kind == "ref" => format!("→ {table}"),
        _ => known.map_or(kind, |(_, label)| label).to_owned(),
    };
    if column.multiple {
        format!("{base} (several)")
    } else {
        base
    }
}

/// Chosen from a list, not typed.
pub fn is_picked(column: &Column) -> bool {
    ["ref", "page", "enum", "file"].contains(&column.column_type.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::tests::{column, table};

    #[test]
    fn the_types_are_those_of_core() {
        let mut ours = TYPES.map(|(id, _)| id);
        let mut core = cerbo_core::database::COLUMN_TYPES;
        ours.sort_unstable();
        core.sort_unstable();
        assert_eq!(ours, core);
    }

    #[test]
    fn a_ref_shows_the_first_value_of_its_row() {
        let mut author = column("author", "ref");
        author.references = Some("authors".into());
        let data = Database {
            uuid: String::new(),
            title: String::new(),
            tables: vec![table(
                "authors",
                &["name", "born"],
                &[("a1", &["", "1921"]), ("a2", &["", ""])],
            )],
            warnings: Vec::new(),
        };
        let around = Around {
            data: &data,
            objects: &Objects::default(),
            classes: &HashMap::new(),
        };
        let text = |id| look(&author, id, around);
        assert_eq!(text("a1"), CellLook::new("1921", Fit::Good));
        assert_eq!(text("a2"), CellLook::new("(empty row)", Fit::Good));
        assert_eq!(text("a137"), CellLook::new("a137", Fit::Missing));
        author.multiple = true;
        let both = look(&author, "a1\na137", around);
        assert_eq!((both.text.as_str(), both.fit), ("1921, a137", Fit::Missing));
        assert_eq!(
            refusal(&author, "a1\na137", around).as_deref(),
            Some("author: expected a row of the referenced table")
        );
        assert_eq!(look(&author, "a1\na1", around).fit, Fit::Invalid);
    }
}
