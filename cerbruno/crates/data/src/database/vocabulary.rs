//! The classes and properties of the vault's ontologies. A name is stored as
//! its prefixed name, or as `<IRI>` where the vault has no prefix for it.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use cerbo_core::vocabulary::{self, VocabTerm};
use regex::Regex;

static PREFIXED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z_][\w.-]*:[^/]").expect("a valid pattern"));

/// Whether `text` is a whole name: a prefixed one or `<IRI>`.
pub fn is_name(text: &str) -> bool {
    PREFIXED.is_match(text) || (text.starts_with('<') && text.ends_with('>'))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    /// What is stored.
    pub name: String,
    pub label: Option<String>,
}

#[derive(Debug, Default)]
pub struct Vocabulary {
    pub classes: Vec<Term>,
    pub properties: Vec<Term>,
}

impl Vocabulary {
    pub fn of(all: impl Iterator<Item = vocabulary::Vocabulary>) -> Vocabulary {
        let (mut classes, mut properties) = (Vec::new(), Vec::new());
        for one in all {
            classes.extend(one.classes);
            properties.extend(one.properties);
        }
        Vocabulary {
            classes: terms(classes),
            properties: terms(properties),
        }
    }
}

/// Each name once, sorted.
fn terms(all: Vec<VocabTerm>) -> Vec<Term> {
    let mut found = BTreeMap::new();
    for term in all {
        let label = term.label.filter(|label| *label != term.name);
        let name = if PREFIXED.is_match(&term.name) {
            term.name
        } else {
            format!("<{}>", term.iri)
        };
        found.entry(name).or_insert(label);
    }
    let found = found.into_iter();
    found.map(|(name, label)| Term { name, label }).collect()
}
