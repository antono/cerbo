//! A query's answer as the console shows it.

use cerbo_core::uri::object_uuid_in;
use cerbo_services::IndexError;
use cerbo_services::local::SparqlResult;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

/// Shown until a query was run.
pub const EXAMPLE: &str = "SELECT ?page ?title\nWHERE { ?page schema:name ?title }\nORDER BY ?title";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    /// A page of this vault.
    Page {
        uuid: String,
        title: String,
        iri: String,
    },
    Iri {
        text: String,
        iri: String,
    },
    /// `hint` is the language or type: `@en`, `^^xsd:integer`.
    Literal {
        text: String,
        hint: String,
    },
    Blank(String),
    Unbound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Table { columns: Vec<String>, rows: Vec<Vec<Cell>>, truncated: Option<usize> },
    Boolean(bool),
    Turtle { text: String, truncated: Option<usize> },
}

/// What terms are read with.
pub struct Names<'a> {
    pub vault: &'a str,
    pub prefixes: &'a BTreeMap<String, String>,
    /// Titles of the vault's notes by uuid in lower case.
    pub notes: HashMap<String, &'a str>,
}

impl Names<'_> {
    /// `prefix:local` by the longest namespace that fits, or the IRI itself
    /// when what is left is no plain name.
    fn short(&self, iri: &str) -> String {
        let best = self
            .prefixes
            .iter()
            .filter(|(_, space)| !space.is_empty() && iri.starts_with(space.as_str()))
            .max_by_key(|(_, space)| space.len());
        match best {
            Some((prefix, space)) if is_local_name(&iri[space.len()..]) => format!("{prefix}:{}", &iri[space.len()..]),
            _ => iri.into(),
        }
    }

    /// A term of the SPARQL 1.1 JSON results format.
    fn cell(&self, term: Option<&Value>) -> Cell {
        let Some(term) = term else { return Cell::Unbound };
        let text = |key: &str| term[key].as_str().unwrap_or_default().to_owned();
        match term["type"].as_str() {
            Some("uri") => {
                let iri = text("value");
                let page = object_uuid_in(&iri, self.vault)
                    .and_then(|uuid| Some((self.notes.get(&uuid.to_lowercase())?.to_string(), uuid)));
                match page {
                    Some((title, uuid)) => Cell::Page { uuid, title, iri },
                    None => Cell::Iri { text: self.short(&iri), iri },
                }
            }
            Some("literal" | "typed-literal") => {
                let hint = match (term["xml:lang"].as_str(), term["datatype"].as_str()) {
                    (Some(language), _) => format!("@{language}"),
                    (None, Some(datatype)) => format!("^^{}", self.short(datatype)),
                    (None, None) => String::new(),
                };
                Cell::Literal { text: text("value"), hint }
            }
            Some("bnode") => Cell::Blank(format!("_:{}", text("value"))),
            // A triple as a term.
            _ => Cell::Literal { text: term["value"].to_string(), hint: String::new() },
        }
    }

    pub fn outcome(&self, result: SparqlResult) -> Outcome {
        let cut = |truncated: bool, limit: usize| truncated.then_some(limit);
        let (json, truncated) = match result {
            SparqlResult::Graph { turtle, truncated, limit } => {
                return Outcome::Turtle { text: turtle, truncated: cut(truncated, limit) };
            }
            SparqlResult::Results { json, truncated, limit } => (json, cut(truncated, limit)),
        };
        if let Some(answer) = json["boolean"].as_bool() {
            return Outcome::Boolean(answer);
        }
        let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
        let columns: Vec<String> =
            list(&json["head"]["vars"]).iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
        let rows = list(&json["results"]["bindings"])
            .iter()
            .map(|row| columns.iter().map(|c| self.cell(row.get(c))).collect())
            .collect();
        Outcome::Table { columns, rows, truncated }
    }
}

fn is_local_name(text: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.is_empty() || text.starts_with(plain) && text.chars().all(|c| plain(c) || c == '.' || c == '-')
}

pub fn error_text(error: &IndexError) -> String {
    match error {
        IndexError::Busy => crate::search::BUSY.into(),
        IndexError::ReadOnlyQuery { .. } => {
            "Only read-only queries are allowed (SELECT, ASK, CONSTRUCT, DESCRIBE).".into()
        }
        // The message of a syntax error has the line and column.
        other => other.to_string(),
    }
}

/// `137 rows`, `1 row`.
pub fn row_count(count: usize) -> String {
    format!("{count} {}", if count == 1 { "row" } else { "rows" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PAGE: &str = "10270714-7005-4627-8b5e-ac75a30c1990";
    const GHOST: &str = "f7e435db-9740-4a2a-8e57-b439c4f8bb18";
    const VAULT: &str = "b2c3d4e5-0137-4a2a-8e57-b439c4f8c4f8";
    const OTHER: &str = "5a1c0e3f-0137-4627-8b5e-ac75a30c1990";

    fn prefixes() -> BTreeMap<String, String> {
        [
            ("cerbo", "cerbo://system/ontology/"),
            ("schema", "https://schema.org/"),
            ("xsd", "http://www.w3.org/2001/XMLSchema#"),
            ("ex", "https://example.org/"),
            ("exdeep", "https://example.org/deep/"),
        ]
        .map(|(p, n)| (p.into(), n.into()))
        .into()
    }

    fn with_names<T>(f: impl FnOnce(&Names) -> T) -> T {
        let prefixes = prefixes();
        f(&Names { vault: VAULT, prefixes: &prefixes, notes: [(PAGE.to_owned(), "Berlin")].into() })
    }

    fn results(json: Value) -> SparqlResult {
        SparqlResult::Results { json, truncated: false, limit: 1000 }
    }

    #[test]
    fn iris_are_shortened_by_the_longest_namespace() {
        with_names(|n| {
            for (iri, short) in [
                ("https://schema.org/Place", "schema:Place"),
                ("http://www.w3.org/2001/XMLSchema#integer", "xsd:integer"),
                ("https://example.org/deep/Thing", "exdeep:Thing"),
                ("https://example.org/", "ex:"),
                ("https://other.org/x", "https://other.org/x"),
                ("https://example.org/a/b", "https://example.org/a/b"),
            ] {
                assert_eq!(n.short(iri), short);
            }
        });
    }

    #[test]
    fn a_select_becomes_a_table() {
        let iri = |vault: &str, uuid: &str| format!("cerbo://{vault}/{uuid}");
        let answer = results(json!({
            "head": { "vars": ["p", "t", "type"] },
            "results": { "bindings": [
                {
                    "p": { "type": "uri", "value": iri(VAULT, PAGE) },
                    "t": { "type": "literal", "value": "Berlin", "xml:lang": "en" },
                    "type": { "type": "uri", "value": "https://schema.org/Place" },
                },
                {
                    "p": { "type": "uri", "value": iri(VAULT, GHOST) },
                    "t": { "type": "literal", "value": "137", "datatype": "http://www.w3.org/2001/XMLSchema#integer" },
                },
                { "p": { "type": "uri", "value": iri(OTHER, PAGE) } },
                { "p": { "type": "bnode", "value": "b137" } },
            ] },
        }));
        let Outcome::Table { columns, rows, truncated } = with_names(|n| n.outcome(answer)) else { panic!("a table") };
        assert_eq!((columns, truncated), (vec!["p".into(), "t".into(), "type".into()], None));
        let raw = |iri: String| Cell::Iri { text: iri.clone(), iri };
        let literal = |text: &str, hint: &str| Cell::Literal { text: text.into(), hint: hint.into() };
        assert_eq!(
            rows[0],
            [
                Cell::Page { uuid: PAGE.into(), title: "Berlin".into(), iri: iri(VAULT, PAGE) },
                literal("Berlin", "@en"),
                Cell::Iri { text: "schema:Place".into(), iri: "https://schema.org/Place".into() },
            ]
        );
        assert_eq!(rows[1], [raw(iri(VAULT, GHOST)), literal("137", "^^xsd:integer"), Cell::Unbound]);
        assert_eq!(rows[2], [raw(iri(OTHER, PAGE)), Cell::Unbound, Cell::Unbound], "another vault's page");
        assert_eq!(rows[3][0], Cell::Blank("_:b137".into()));
    }

    #[test]
    fn a_page_is_known_in_any_case_and_a_term_of_it_is_no_page() {
        with_names(|n| {
            let is_page = |iri: String| {
                matches!(n.cell(Some(&json!({ "type": "uri", "value": iri }))), Cell::Page { uuid, .. } if uuid == PAGE)
            };
            assert!(is_page(format!("cerbo://{VAULT}/{}", PAGE.to_uppercase())));
            assert!(is_page(format!("cerbo:///{PAGE}")));
            assert!(!is_page(format!("cerbo://{VAULT}/{PAGE}#Term")));
            assert!(!is_page(format!("cerbo://{PAGE}")));
        });
    }

    #[test]
    fn the_other_forms_pass_through() {
        with_names(|n| {
            let empty = json!({ "head": { "vars": ["s"] }, "results": { "bindings": [] } });
            assert_eq!(
                n.outcome(SparqlResult::Results { json: empty, truncated: true, limit: 137 }),
                Outcome::Table { columns: vec!["s".into()], rows: vec![], truncated: Some(137) }
            );
            assert_eq!(n.outcome(results(json!({ "head": {}, "boolean": false }))), Outcome::Boolean(false));
            assert_eq!(
                n.outcome(SparqlResult::Graph { turtle: "<x> a <y> .\n".into(), truncated: false, limit: 137 }),
                Outcome::Turtle { text: "<x> a <y> .\n".into(), truncated: None }
            );
        });
    }

    #[test]
    fn errors_say_what_to_do() {
        let message = "SPARQL syntax error: line 1 column 137".to_owned();
        assert_eq!(error_text(&IndexError::QuerySyntax { message: message.clone() }), message);
        assert!(error_text(&IndexError::ReadOnlyQuery { message: "x".into() }).contains("read-only"));
        assert!(error_text(&IndexError::Busy).contains("busy"));
    }

    #[test]
    fn rows_are_counted() {
        assert_eq!([0, 1, 137].map(row_count), ["0 rows", "1 row", "137 rows"]);
    }
}
