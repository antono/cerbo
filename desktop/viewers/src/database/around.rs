//! What a database's cells need of the vault around it: pages, attachments,
//! which pages are of a class, and the vocabulary of its ontologies.

use super::values::ref_options;
use cerbo_core::database::{Column, Database};
use cerbo_core::ontology::OntologyData;
use cerbo_core::vocabulary::VocabTerm;
use cerbo_ui::widgets::Choice;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// The types whose value is chosen from a list.
pub const PICKER_TYPES: [&str; 4] = ["ref", "page", "enum", "file"];

/// The pages of one class.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClassPages {
    pub uuids: Vec<String>,
    /// `false`: nobody could say, so every page is offered.
    pub filtered: bool,
    /// Why every page is offered.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Around {
    /// Uuid and title.
    pub pages: Vec<(String, String)>,
    pub files: Vec<(String, String)>,
    /// By class name, as far as they were asked for.
    pub classes: BTreeMap<String, ClassPages>,
}

impl Around {
    /// `None`: not known.
    pub fn in_class(&self, class: &str, uuid: &str) -> Option<bool> {
        let known = self.classes.get(class).filter(|c| c.filtered)?;
        Some(known.uuids.iter().any(|u| u == uuid))
    }

    /// The class's own list, which may be all pages.
    pub fn class_of(&self, column: &Column) -> Option<&ClassPages> {
        column.class.as_ref().filter(|_| column.column_type == "page").and_then(|class| self.classes.get(class))
    }

    /// What can be chosen for a cell: the stored value and what it is called.
    pub fn options(&self, column: &Column, data: &Database) -> Vec<(String, String)> {
        let links = |all: &[(String, String)]| all.iter().map(|(u, t)| (format!("cerbo:///{u}"), t.clone())).collect();
        match column.column_type.as_str() {
            "ref" => ref_options(data, column.references.as_deref()),
            "enum" => column.options.iter().map(|o| (o.value.clone(), o.value.clone())).collect(),
            "file" => links(&self.files),
            "page" => match self.class_of(column).filter(|c| c.filtered) {
                Some(class) => {
                    let of_class: Vec<_> =
                        self.pages.iter().filter(|p| class.uuids.contains(&p.0)).cloned().collect();
                    links(&of_class)
                }
                None => links(&self.pages),
            },
            _ => Vec::new(),
        }
    }
}

/// The classes that page columns are narrowed to.
pub fn classes_of(data: &Database) -> BTreeSet<String> {
    let columns = data.tables.iter().flat_map(|t| &t.columns);
    columns.filter(|c| c.column_type == "page").filter_map(|c| c.class.clone()).filter(|c| !c.is_empty()).collect()
}

/// The values with one of them moved a place forward or back.
pub fn moved(values: &[String], index: usize, by: isize) -> Vec<String> {
    let mut out = values.to_vec();
    if let Some(to) = index.checked_add_signed(by).filter(|to| *to < out.len() && index < out.len()) {
        out.swap(index, to);
    }
    out
}

/// The classes and the properties to choose from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Vocabulary {
    pub classes: Vec<Choice>,
    pub properties: Vec<Choice>,
}

static PREFIXED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z_][\w.-]*:[^/]").expect("a pattern"));

/// What a term is stored as: `schema:Place`, or `<IRI>` without a prefix.
pub fn term_name(iri: &str, name: &str) -> String {
    if PREFIXED.is_match(name) { name.into() } else { format!("<{iri}>") }
}

fn terms<'a>(terms: impl Iterator<Item = &'a VocabTerm>) -> Vec<Choice> {
    let mut all: BTreeMap<String, Option<String>> = BTreeMap::new();
    for term in terms {
        let label = term.label.clone().filter(|l| !l.is_empty() && *l != term.name);
        all.entry(term_name(&term.iri, &term.name)).or_insert(label);
    }
    let choice = |(name, label): (String, Option<String>)| Choice { detail: label, ..Choice::new(name.clone(), name) };
    all.into_iter().map(choice).collect()
}

pub fn vocabulary_of(ontologies: &[OntologyData]) -> Vocabulary {
    Vocabulary {
        classes: terms(ontologies.iter().flat_map(|o| &o.vocabulary.classes)),
        properties: terms(ontologies.iter().flat_map(|o| &o.vocabulary.properties)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_moves_one_place_and_stays_inside() {
        let abc = ["a", "b", "c"].map(String::from);
        assert_eq!(moved(&abc, 0, 1), ["b", "a", "c"]);
        assert_eq!(moved(&abc, 2, -1), ["a", "c", "b"]);
        assert_eq!(moved(&abc, 0, -1), abc);
        assert_eq!(moved(&abc, 2, 1), abc);
    }

    #[test]
    fn a_term_has_its_prefixed_name_or_its_iri() {
        assert_eq!(term_name("https://schema.org/Place", "schema:Place"), "schema:Place");
        assert_eq!(term_name("https://example.org/v#Thing", "Thing"), "<https://example.org/v#Thing>");
        let iri = "https://example.org/v#Thing";
        assert_eq!(term_name(iri, iri), format!("<{iri}>"));
    }
}
