//! What the column dialog edits, and the edits it sends to core.

use cerbo_core::database::{CLASS_TYPES, Column, EnumOption, MULTIPLE_TYPES};
use cerbo_core::database_edit::DatabaseEdit;

/// One line of the options.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OptionLine {
    /// The value when the dialog opened; none for a line added there.
    pub before: Option<String>,
    pub value: String,
    pub iri: String,
}

/// The column as the dialog has it. What does not apply to its type is left
/// out when it is saved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    pub name: String,
    pub kind: String,
    pub table: Option<String>,
    pub multiple: bool,
    pub unit: String,
    pub unit_iri: String,
    pub property: String,
    pub class: String,
    pub options: Vec<OptionLine>,
}

pub fn has_several(kind: &str) -> bool {
    MULTIPLE_TYPES.contains(&kind)
}

pub fn has_class(kind: &str) -> bool {
    CLASS_TYPES.contains(&kind)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rename {
    pub from: String,
    pub to: String,
}

impl Draft {
    /// Why it cannot be saved. `new` columns also need a name.
    pub fn problem(&self, new: bool) -> Option<String> {
        let name = self.name.trim();
        if new && name.is_empty() {
            return Some("name must not be empty".into());
        }
        if new && name == "id" {
            return Some("\"id\" is reserved for the row ids".into());
        }
        if self.kind == "ref" && self.table.is_none() {
            return Some("choose the table it points to".into());
        }
        if self.kind == "enum" {
            return self.option_problem();
        }
        None
    }

    fn option_problem(&self) -> Option<String> {
        let mut seen = Vec::new();
        for line in &self.options {
            let value = line.value.trim();
            if value.is_empty() {
                if !line.iri.trim().is_empty() {
                    return Some("an option needs a value".into());
                }
            } else if seen.contains(&value) {
                return Some(format!("duplicate option \"{value}\""));
            } else {
                seen.push(value);
            }
        }
        None
    }

    fn filled(&self) -> impl Iterator<Item = &OptionLine> {
        let lines = if self.kind == "enum" {
            self.options.as_slice()
        } else {
            &[]
        };
        lines.iter().filter(|l| !l.value.trim().is_empty())
    }

    fn renames(&self) -> Vec<Rename> {
        let renamed = |line: &OptionLine| {
            let from = line.before.clone()?;
            let to = line.value.trim().to_owned();
            (from != to).then_some(Rename { from, to })
        };
        self.filled().filter_map(renamed).collect()
    }

    /// Gives `column` the type and the attributes of the draft.
    pub fn update(&self, table: &str, column: &str) -> DatabaseEdit {
        let if_number = |text: &str| {
            let text = if self.kind == "number" { text } else { "" };
            text.trim().to_owned()
        };
        let class = if has_class(&self.kind) {
            self.class.trim()
        } else {
            ""
        };
        let options = self.filled().map(|line| EnumOption {
            value: line.value.trim().to_owned(),
            iri: Some(line.iri.trim().to_owned()).filter(|iri| !iri.is_empty()),
            ..EnumOption::default()
        });
        DatabaseEdit::UpdateColumn {
            table: table.to_owned(),
            column: column.to_owned(),
            column_type: Some(self.kind.clone()),
            references: self.points_to(),
            multiple: Some(has_several(&self.kind) && self.multiple),
            unit: Some(if_number(&self.unit)),
            unit_iri: Some(if_number(&self.unit_iri)),
            property: Some(self.property.trim().to_owned()),
            class: Some(class.to_owned()),
            options: Some(options.collect()),
        }
    }

    fn points_to(&self) -> Option<String> {
        self.table.clone().filter(|_| self.kind == "ref")
    }

    /// Adds the column; what `AddColumn` cannot say comes in a second edit.
    pub fn add(&self, table: &str) -> (DatabaseEdit, Option<DatabaseEdit>) {
        let name = self.name.trim();
        let add = DatabaseEdit::AddColumn {
            table: table.to_owned(),
            name: name.to_owned(),
            column_type: self.kind.clone(),
            references: self.points_to(),
        };
        let update = self.update(table, name);
        let says_more = matches!(
            &update,
            DatabaseEdit::UpdateColumn { multiple, unit, unit_iri, property, class, options, .. }
                if *multiple == Some(true)
                    || [unit, unit_iri, property, class].iter().any(|t| t.as_deref() != Some(""))
                    || options.as_ref().is_some_and(|o| !o.is_empty())
        );
        (add, says_more.then_some(update))
    }

    /// The renames of options still to do in `column`, in an order core takes
    /// one by one. One that a half saved attempt made is not made twice.
    pub fn rename_steps(&self, column: &Column) -> Vec<Rename> {
        let now: Vec<&str> = column.options.iter().map(|o| o.value.as_str()).collect();
        let mut renames = self.renames();
        renames.retain(|r| now.contains(&r.from.as_str()) || !now.contains(&r.to.as_str()));
        in_order(renames, &now)
    }
}

/// What `column` has now.
impl From<&Column> for Draft {
    fn from(column: &Column) -> Draft {
        let text = |text: &Option<String>| text.clone().unwrap_or_default();
        Draft {
            name: column.name.clone(),
            kind: column.column_type.clone(),
            table: column.references.clone(),
            multiple: column.multiple,
            unit: text(&column.unit),
            unit_iri: text(&column.unit_iri),
            property: text(&column.property),
            class: text(&column.class),
            options: column
                .options
                .iter()
                .map(|o| OptionLine {
                    before: Some(o.value.clone()),
                    value: o.value.clone(),
                    iri: text(&o.iri),
                })
                .collect(),
        }
    }
}

/// A rename to a name that another option still has waits until that one moved;
/// a circle goes through a name for the time being.
fn in_order(mut waiting: Vec<Rename>, now: &[&str]) -> Vec<Rename> {
    let mut taken: Vec<String> = now.iter().map(|v| (*v).to_owned()).collect();
    let mut steps = Vec::new();
    let mut step = |taken: &mut Vec<String>, rename: Rename| {
        taken.retain(|v| *v != rename.from);
        taken.push(rename.to.clone());
        steps.push(rename);
    };
    while !waiting.is_empty() {
        if let Some(free) = waiting.iter().position(|r| !taken.contains(&r.to)) {
            let rename = waiting.remove(free);
            step(&mut taken, rename);
            continue;
        }
        let Rename { from, to } = waiting.remove(0);
        let used = |name: &String| {
            taken.contains(name) || waiting.iter().any(|r| r.to == *name || r.from == *name)
        };
        let between = (1..)
            .map(|n| match n {
                1 => format!("{from} (renaming)"),
                n => format!("{from} (renaming {n})"),
            })
            .find(|name| !used(name))
            .expect("one of endless names is free");
        waiting.push(Rename {
            from: between.clone(),
            to,
        });
        step(&mut taken, Rename { from, to: between });
    }
    steps
}

/// What core warns about in the names of one column, or in the class of the
/// table without one: `table "t" column "c" property: unknown prefix ...`.
pub fn warnings_for(warnings: &[String], table: &str, column: Option<&str>) -> Vec<String> {
    let table = format!("table {table:?} ");
    let own = |warning: &String| match column {
        Some(column) => {
            let rest = warning.strip_prefix(&table)?;
            rest.strip_prefix(&format!("column {column:?} "))
                .map(str::to_owned)
        }
        None => {
            let rest = warning.strip_prefix(&table)?;
            rest.starts_with("class:").then(|| rest.to_owned())
        }
    };
    warnings.iter().filter_map(own).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::tests::column;

    fn rename(from: &str, to: &str) -> Rename {
        Rename {
            from: from.into(),
            to: to.into(),
        }
    }

    #[test]
    fn renames_wait_for_a_free_name() {
        let chain = vec![rename("a", "b"), rename("b", "c")];
        assert_eq!(
            in_order(chain, &["a", "b"]),
            [rename("b", "c"), rename("a", "b")]
        );
    }

    #[test]
    fn a_swap_goes_through_another_name() {
        let swap = vec![rename("a", "b"), rename("b", "a")];
        assert_eq!(
            in_order(swap, &["a", "b", "a (renaming)"]),
            [
                rename("a", "a (renaming 2)"),
                rename("b", "a"),
                rename("a (renaming 2)", "b"),
            ]
        );
    }

    #[test]
    fn a_rename_made_before_is_not_made_again() {
        let mut status = column("status", "enum");
        let option = |value: &str| EnumOption {
            value: value.into(),
            ..EnumOption::default()
        };
        status.options = vec![option("open"), option("done")];
        let mut draft = Draft::from(&status);
        draft.options[0].value = "started".into();
        assert_eq!(draft.rename_steps(&status), [rename("open", "started")]);
        status.options[0].value = "started".into();
        assert_eq!(draft.rename_steps(&status), []);
    }

    #[test]
    fn problems_of_a_draft() {
        let mut draft = Draft {
            kind: "enum".into(),
            ..Draft::default()
        };
        let problem = |d: &Draft| d.problem(true).unwrap_or_default();
        assert_eq!(problem(&draft), "name must not be empty");
        draft.name = " id ".into();
        assert_eq!(problem(&draft), "\"id\" is reserved for the row ids");
        draft.name = "status".into();
        let line = |value: &str, iri: &str| OptionLine {
            before: None,
            value: value.into(),
            iri: iri.into(),
        };
        draft.options = vec![line("a", ""), line("", ""), line(" a", "")];
        assert_eq!(problem(&draft), "duplicate option \"a\"");
        draft.options = vec![line("", "hw:RTX4090")];
        assert_eq!(problem(&draft), "an option needs a value");
        draft.kind = "ref".into();
        assert_eq!(problem(&draft), "choose the table it points to");
        draft.kind = "string".into();
        assert_eq!(draft.problem(true), None);
    }

    #[test]
    fn only_a_column_with_more_needs_a_second_edit() {
        let mut draft = Draft {
            name: "price".into(),
            kind: "string".into(),
            unit: "EUR".into(),
            ..Draft::default()
        };
        assert!(draft.add("t").1.is_none(), "text has no unit");
        draft.kind = "number".into();
        assert!(draft.add("t").1.is_some());
    }

    #[test]
    fn warnings_of_a_column_and_of_a_class() {
        let all = [
            r#"table "t" column "gpu" property: unknown prefix "zz" in "zz:gpu""#.to_owned(),
            r#"table "t" class: unknown prefix "yy" in "yy:A""#.to_owned(),
        ];
        assert_eq!(
            warnings_for(&all, "t", Some("gpu")),
            [r#"property: unknown prefix "zz" in "zz:gpu""#]
        );
        assert_eq!(
            warnings_for(&all, "t", None),
            [r#"class: unknown prefix "yy" in "yy:A""#]
        );
        assert!(warnings_for(&all, "u", Some("gpu")).is_empty());
    }
}
