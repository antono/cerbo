//! What the column dialog holds and the edits it sends.

use cerbo_core::database::{CLASS_TYPES, Column, Database, EnumOption, MULTIPLE_TYPES};
use cerbo_core::database_edit::DatabaseEdit;
use std::collections::BTreeSet;

/// One line of the options.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OptionRow {
    /// As it is stored; `None` for one added in the dialog.
    pub original: Option<EnumOption>,
    pub value: String,
    pub iri: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft {
    pub name: String,
    pub kind: String,
    pub references: Option<String>,
    pub multiple: bool,
    pub unit: String,
    pub unit_iri: String,
    pub property: String,
    pub class: String,
    pub options: Vec<OptionRow>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rename {
    pub from: String,
    pub to: String,
}

fn text(value: &Option<String>) -> String {
    value.clone().unwrap_or_default()
}

impl Draft {
    pub fn of(column: &Column) -> Self {
        let option =
            |o: &EnumOption| OptionRow { original: Some(o.clone()), value: o.value.clone(), iri: text(&o.iri) };
        Self {
            name: column.name.clone(),
            kind: column.column_type.clone(),
            references: column.references.clone(),
            multiple: column.multiple,
            unit: text(&column.unit),
            unit_iri: text(&column.unit_iri),
            property: text(&column.property),
            class: text(&column.class),
            options: column.options.iter().map(option).collect(),
        }
    }

    /// Blank lines do not count.
    pub fn options(&self) -> Vec<EnumOption> {
        let filled = self.options.iter().filter(|o| !o.value.trim().is_empty());
        let option = |o: &OptionRow| EnumOption {
            value: o.value.trim().into(),
            iri: Some(o.iri.trim().to_owned()).filter(|iri| !iri.is_empty()),
            // Keeps what this version does not know.
            ..o.original.clone().unwrap_or_default()
        };
        filled.map(option).collect()
    }

    /// Options with another value now: the cells that hold them follow.
    pub fn renames(&self) -> Vec<Rename> {
        let renamed = |o: &OptionRow| {
            let (from, to) = (o.original.as_ref()?.value.clone(), o.value.trim().to_owned());
            (!to.is_empty() && from != to).then_some(Rename { from, to })
        };
        self.options.iter().filter_map(renamed).collect()
    }

    /// What keeps the options from being saved.
    pub fn problem(&self) -> Option<String> {
        let mut seen = BTreeSet::new();
        for option in &self.options {
            let value = option.value.trim();
            if value.is_empty() {
                if !option.iri.trim().is_empty() {
                    return Some("An option needs a value.".into());
                }
            } else if !seen.insert(value) {
                return Some(format!("There are two options “{value}”."));
            }
        }
        None
    }

    /// Whether it says more than a column can be added with.
    fn needs_update(&self) -> bool {
        let texts = [&self.unit, &self.unit_iri, &self.property, &self.class];
        self.multiple || texts.iter().any(|t| !t.trim().is_empty()) || !self.options().is_empty()
    }

    fn table_it_points_to(&self) -> Option<String> {
        self.references.clone().filter(|_| self.kind == "ref")
    }

    /// Everything of the column; what its type does not have is cleared.
    pub fn update(&self, table: &str, column: &str) -> DatabaseEdit {
        let when = |on: bool, text: &str| Some(if on { text.trim().to_owned() } else { String::new() });
        let (number, kind) = (self.kind == "number", self.kind.as_str());
        DatabaseEdit::UpdateColumn {
            table: table.into(),
            column: column.into(),
            column_type: Some(self.kind.clone()),
            references: self.table_it_points_to(),
            multiple: Some(self.multiple && MULTIPLE_TYPES.contains(&kind)),
            unit: when(number, &self.unit),
            unit_iri: when(number, &self.unit_iri),
            property: when(true, &self.property),
            class: when(CLASS_TYPES.contains(&kind), &self.class),
            options: Some(if kind == "enum" { self.options() } else { Vec::new() }),
        }
    }

    /// To add the column: it, then what it has besides a type.
    pub fn add(&self, table: &str) -> Vec<DatabaseEdit> {
        let name = self.name.trim().to_owned();
        let more = self.needs_update().then(|| self.update(table, &name));
        let add = DatabaseEdit::AddColumn {
            table: table.into(),
            name,
            column_type: self.kind.clone(),
            references: self.table_it_points_to(),
        };
        std::iter::once(add).chain(more).collect()
    }
}

/// The renames in an order that core takes one by one: one waits until its new
/// name is free, and a circle goes through a name for the time between.
pub fn rename_steps(renames: Vec<Rename>, existing: &[String]) -> Vec<Rename> {
    let mut taken: BTreeSet<String> = existing.iter().cloned().collect();
    let (mut pending, mut steps) = (renames, Vec::new());
    while !pending.is_empty() {
        let step = match pending.iter().position(|r| !taken.contains(&r.to)) {
            Some(free) => pending.remove(free),
            None => {
                let circle = pending.remove(0);
                let used = |name: &str| taken.contains(name) || pending.iter().any(|r| r.to == name || r.from == name);
                let names = (1..).map(|n| match n {
                    1 => format!("{} (renaming)", circle.from),
                    n => format!("{} (renaming {n})", circle.from),
                });
                let between = names.into_iter().find(|name| !used(name)).unwrap_or_default();
                pending.push(Rename { from: between.clone(), to: circle.to });
                Rename { from: circle.from, to: between }
            }
        };
        taken.remove(&step.from);
        taken.insert(step.to.clone());
        steps.push(step);
    }
    steps
}

/// The renames still to make: one that an attempt before already made is not.
pub fn renames_to_make(draft: &Draft, now: &[String]) -> Vec<Rename> {
    let to_make = |r: &Rename| now.contains(&r.from) || !now.contains(&r.to);
    draft.renames().into_iter().filter(to_make).collect()
}

/// What core says does not resolve in a column, or in the table's class.
pub fn warnings_for(data: &Database, table: &str, column: Option<&str>) -> Vec<String> {
    let (head, only) = match column {
        Some(column) => (format!("table {table:?} column {column:?} "), ""),
        None => (format!("table {table:?} "), "class:"),
    };
    let own = data.warnings.iter().filter_map(|w| w.strip_prefix(&head)).filter(|w| w.starts_with(only));
    own.map(Into::into).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::values::tests::{column, library, plain};
    use serde_json::{Value, json};

    fn row(value: &str, iri: &str) -> OptionRow {
        OptionRow { original: None, value: value.into(), iri: iri.into() }
    }

    fn sent(edit: &DatabaseEdit) -> Value {
        serde_json::to_value(edit).unwrap()
    }

    #[test]
    fn options_start_from_the_column_and_mark_renames() {
        let options =
            json!({ "options": [{ "value": "RTX4090", "iri": "hw:RTX4090", "colour": "red" }, { "value": "low" }] });
        let mut draft = Draft::of(&column("GPU", "enum", options));
        draft.options[0].value = "RTX 4090".into();
        let now = serde_json::to_value(draft.options()).unwrap();
        // The colour is of a later version and stays.
        assert_eq!(now, json!([{ "value": "RTX 4090", "iri": "hw:RTX4090", "colour": "red" }, { "value": "low" }]));
        assert_eq!(draft.renames(), [Rename { from: "RTX4090".into(), to: "RTX 4090".into() }]);
    }

    #[test]
    fn blank_options_are_left_out_and_twins_are_named() {
        let with = |options| Draft { options, ..Draft::default() };
        let values: Vec<_> = with(vec![row("  low ", ""), row("   ", ""), row("high", "")])
            .options()
            .into_iter()
            .map(|o| o.value)
            .collect();
        assert_eq!(values, ["low", "high"]);
        assert!(with(vec![row("low", ""), row(" low", "")]).problem().unwrap().contains("“low”"));
        assert_eq!(with(vec![row("low", ""), row("", "")]).problem(), None);
        assert_eq!(with(vec![row("", "hw:X")]).problem().as_deref(), Some("An option needs a value."));
    }

    #[test]
    fn an_update_clears_what_the_type_does_not_have() {
        let draft = Draft {
            kind: "number".into(),
            unit: " GiB ".into(),
            multiple: true,
            class: "hw:GPU".into(),
            options: vec![row("x", "")],
            ..Draft::of(&plain("GPU", "enum"))
        };
        assert_eq!(
            sent(&draft.update("Hardware", "GPU")),
            json!({
                "kind": "updateColumn", "table": "Hardware", "column": "GPU", "type": "number", "ref": null,
                "multiple": false, "unit": "GiB", "unitIri": "", "property": "", "class": "", "options": []
            })
        );
        let tags = Draft {
            multiple: true,
            class: "hw:GPU".into(),
            property: "hw:gpu".into(),
            options: vec![row("a", "hw:A")],
            ..Draft::of(&plain("Tags", "enum"))
        };
        let edit = sent(&tags.update("T", "Tags"));
        assert_eq!(
            (&edit["multiple"], &edit["class"], &edit["property"]),
            (&json!(true), &json!("hw:GPU"), &json!("hw:gpu"))
        );
        assert_eq!(edit["options"], json!([{ "value": "a", "iri": "hw:A" }]));
    }

    #[test]
    fn a_plain_column_is_one_edit_and_an_annotated_one_two() {
        let kinds = |draft: &Draft| draft.add("T").iter().map(|e| sent(e)["kind"].clone()).collect::<Vec<_>>();
        assert_eq!(kinds(&Draft::of(&plain("Pages", "number"))), ["addColumn"]);
        let unit = Draft { unit: "GiB".into(), ..Draft::of(&plain("VRAM", "number")) };
        assert_eq!(kinds(&unit), ["addColumn", "updateColumn"]);
        let author = Draft::of(&column("author", "ref", json!({ "ref": "authors" })));
        assert_eq!(sent(&author.add("books")[0])["ref"], "authors");
    }

    /// Rename as core does: a name that is taken is refused.
    fn run(steps: &[Rename], start: &[&str]) -> Vec<String> {
        let mut now: Vec<String> = start.iter().map(|s| (*s).into()).collect();
        for Rename { from, to } in steps {
            assert!(!now.contains(to), "{to} is taken");
            let at = now.iter().position(|n| n == from).unwrap_or_else(|| panic!("no {from}"));
            now[at] = to.clone();
        }
        now
    }

    fn steps(renames: &[(&str, &str)], start: &[&str]) -> Vec<Rename> {
        let renames = renames.iter().map(|(from, to)| Rename { from: (*from).into(), to: (*to).into() }).collect();
        rename_steps(renames, &start.iter().map(|s| (*s).into()).collect::<Vec<_>>())
    }

    #[test]
    fn renames_wait_for_a_free_name_and_can_swap() {
        assert_eq!(steps(&[("a", "x")], &["a", "b"]).len(), 1);
        assert_eq!(run(&steps(&[("a", "b"), ("b", "c")], &["a", "b"]), &["a", "b"]), ["b", "c"]);
        let swap = steps(&[("A", "B"), ("B", "A")], &["A", "B"]);
        assert_eq!((swap.len(), run(&swap, &["A", "B"])), (3, vec!["B".into(), "A".into()]));
    }

    #[test]
    fn warnings_belong_to_a_column_or_the_table() {
        let mut data = library();
        data.warnings = [
            r#"table "books" column "GPU" property: unknown prefix "zz" in "zz:gpu""#,
            r#"table "books" column "GPU" option "RTX" iri: unknown prefix "yy" in "yy:rtx""#,
            r#"table "books" class: unknown prefix "xx" in "xx:Book""#,
            r#"table "books" column "Other" class: unknown prefix "ww" in "ww:C""#,
        ]
        .map(String::from)
        .into();
        assert_eq!(warnings_for(&data, "books", Some("GPU")).len(), 2);
        assert_eq!(warnings_for(&data, "books", None), [r#"class: unknown prefix "xx" in "xx:Book""#]);
    }
}
