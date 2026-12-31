//! What a query answered, ready to be shown.

use std::collections::BTreeMap;

use cerbo_core::semantic::QueryOutput;
use cerbo_core::uri;
use cerbruno_backend::index;
use serde_json::Value;

/// How many rows or triples are shown.
pub const LIMIT: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Table {
        names: Vec<String>,
        rows: Vec<Vec<Cell>>,
        cut: bool,
    },
    Boolean(bool),
    Turtle {
        text: String,
        cut: bool,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Cell {
    #[default]
    Empty,
    Iri {
        /// Short where a prefix is known.
        text: String,
        iri: String,
        /// The object of this vault it names.
        uuid: Option<String>,
    },
    Literal {
        text: String,
        /// Its language or type.
        hint: String,
    },
    Blank(String),
}

impl Answer {
    pub fn new(
        mut output: QueryOutput,
        prefixes: &BTreeMap<String, String>,
        vault: &str,
    ) -> Answer {
        let cut = index::cut(&mut output, LIMIT);
        match &output {
            QueryOutput::Boolean(yes) => Answer::Boolean(*yes),
            QueryOutput::Graph(_) => Answer::Turtle {
                text: output.to_text(),
                cut,
            },
            QueryOutput::Solutions { variables, .. } => {
                // The terms have no type outside core, so read their JSON.
                let json: Value = serde_json::from_str(&output.to_json()).unwrap_or_default();
                let rows = json["results"]["bindings"].as_array();
                let cell = |row: &Value, name: &String| Cell::new(&row[name], prefixes, vault);
                Answer::Table {
                    rows: rows
                        .into_iter()
                        .flatten()
                        .map(|row| variables.iter().map(|name| cell(row, name)).collect())
                        .collect(),
                    names: variables.clone(),
                    cut,
                }
            }
        }
    }

    /// Why not everything is shown.
    pub fn notice(&self) -> Option<String> {
        let what = match self {
            Answer::Table { cut: true, .. } => "rows",
            Answer::Turtle { cut: true, .. } => "triples",
            _ => return None,
        };
        Some(format!(
            "The result was truncated: only the first {LIMIT} {what} are shown."
        ))
    }
}

impl Cell {
    fn new(term: &Value, prefixes: &BTreeMap<String, String>, vault: &str) -> Cell {
        let part = |name: &str| term[name].as_str().unwrap_or_default();
        let value = part("value");
        match part("type") {
            "uri" => Cell::Iri {
                text: short(value, prefixes),
                iri: value.to_owned(),
                uuid: uri::object_uuid_in(value, vault),
            },
            "bnode" => Cell::Blank(format!("_:{value}")),
            "" => Cell::Empty,
            "literal" => Cell::Literal {
                text: value.to_owned(),
                hint: match (part("xml:lang"), part("datatype")) {
                    ("", "") => String::new(),
                    ("", datatype) => format!("^^{}", short(datatype, prefixes)),
                    (language, _) => format!("@{language}"),
                },
            },
            // A quoted triple, which is rare enough to show as it comes.
            _ => Cell::Literal {
                text: term["value"].to_string(),
                hint: String::new(),
            },
        }
    }
}

/// `prefix:name` where the rest after the longest known namespace is a plain
/// name, else the whole IRI.
fn short(iri: &str, prefixes: &BTreeMap<String, String>) -> String {
    let known = prefixes
        .iter()
        .filter(|(_, namespace)| !namespace.is_empty() && iri.starts_with(namespace.as_str()))
        .max_by_key(|(_, namespace)| namespace.len());
    let Some((prefix, namespace)) = known else {
        return iri.to_owned();
    };
    let name = &iri[namespace.len()..];
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if name.starts_with(['.', '-']) || !name.chars().all(|c| word(c) || c == '.' || c == '-') {
        return iri.to_owned();
    }
    format!("{prefix}:{name}")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const VAULT: &str = "11111111-1111-4111-8111-111111111137";
    const PAGE: &str = "22222222-2222-4222-8222-222222222137";

    fn prefixes() -> BTreeMap<String, String> {
        [
            ("ex", "https://example.org/"),
            ("deep", "https://example.org/deep/"),
        ]
        .map(|(p, n)| (p.to_owned(), n.to_owned()))
        .into()
    }

    #[test]
    fn an_iri_is_short_where_nothing_is_lost() {
        let short = |iri| short(iri, &prefixes());
        assert_eq!(short("https://example.org/name"), "ex:name");
        assert_eq!(short("https://example.org/deep/a.b-1"), "deep:a.b-1");
        assert_eq!(short("https://example.org/"), "ex:");
        for whole in [
            "https://example.org/a/b",
            "https://example.org/-a",
            "https://other.example/a",
        ] {
            assert_eq!(short(whole), whole);
        }
    }

    #[test]
    fn a_term_becomes_what_the_table_shows() {
        let cell = |term: Value| Cell::new(&term, &prefixes(), VAULT);
        let object =
            |vault: &str| cell(json!({"type": "uri", "value": uri::absolute(vault, PAGE)}));
        assert!(matches!(object(VAULT), Cell::Iri { uuid: Some(uuid), .. } if uuid == PAGE));
        assert!(matches!(object(PAGE), Cell::Iri { uuid: None, .. }));
        let literal = |text: &str, hint: &str| Cell::Literal {
            text: text.to_owned(),
            hint: hint.to_owned(),
        };
        let plain = json!({"type": "literal", "value": "137"});
        assert_eq!(cell(plain), literal("137", ""));
        let german = json!({"type": "literal", "value": "Haus", "xml:lang": "de"});
        assert_eq!(cell(german), literal("Haus", "@de"));
        let typed =
            json!({"type": "literal", "value": "137", "datatype": "https://example.org/int"});
        assert_eq!(cell(typed), literal("137", "^^ex:int"));
        assert_eq!(
            cell(json!({"type": "bnode", "value": "b1"})),
            Cell::Blank("_:b1".into())
        );
        assert_eq!(cell(Value::Null), Cell::Empty);
    }
}
