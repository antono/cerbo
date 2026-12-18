//! What a database adds to its object graph: its rows, their values and the
//! SHACL shapes of its tables (spec `database-semantics`, design D6).
//!
//! Every IRI is a fragment of the database's own IRI, so all of it lives in
//! the database's named graph and is replaced with the rest of it on reindex.

use crate::database::{Column, Database, Table, page_link_uuid};
use crate::prefix_map::PrefixMap;
use crate::rdf::{self, xsd};
use oxrdf::{BlankNode, Literal, NamedNode, NamedOrBlankNode, Term, Triple};

/// The RDF Schema vocabulary: `rdfs:label`.
const NS_RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
/// SHACL: node and property shapes.
const NS_SH: &str = "http://www.w3.org/ns/shacl#";
/// QUDT: `qudt:hasUnit`.
const NS_QUDT: &str = "http://qudt.org/schema/qudt/";

fn node(ns: &str, local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{ns}{local}"))
}

fn sh(local: &str) -> NamedNode {
    node(NS_SH, local)
}

/// A name inside an IRI: everything but unreserved characters percent-encoded.
fn encode(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// What the triples of one database are built from.
struct Builder<'a> {
    /// `cerbo://<vault>/<database>`, the stem of every IRI.
    base: String,
    vault: &'a str,
    prefixes: &'a PrefixMap,
    triples: Vec<Triple>,
}

/// The triples of database `db` in vault `vault`: rows, values, option
/// classes and table shapes. Semantic names that do not resolve fall back to
/// the defaults, and cells that do not fit their column are left out.
pub fn database_triples(db: &Database, vault: &str, prefixes: &PrefixMap) -> Vec<Triple> {
    let mut b = Builder {
        base: rdf::object_iri_in(vault, &db.uuid).into_string(),
        vault,
        prefixes,
        triples: Vec::new(),
    };
    for table in &db.tables {
        b.table(table);
    }
    b.triples
}

impl Builder<'_> {
    fn add(&mut self, subject: impl Into<NamedOrBlankNode>, predicate: NamedNode, object: impl Into<Term>) {
        self.triples.push(Triple::new(subject, predicate, object));
    }

    fn resolve(&self, name: &Option<String>) -> Option<NamedNode> {
        let iri = crate::database::resolve_semantic_name(self.prefixes, name.as_deref()?).ok()?;
        NamedNode::new(crate::uri::absolutize(&iri, self.vault)).ok()
    }

    fn table_iri(&self, table: &str) -> NamedNode {
        NamedNode::new_unchecked(format!("{}#table/{}", self.base, encode(table)))
    }

    fn row_iri(&self, table: &str, id: &str) -> NamedNode {
        NamedNode::new_unchecked(format!("{}#row/{}/{}", self.base, encode(table), encode(id)))
    }

    /// The column's `property`, or its default IRI.
    fn property(&self, table: &Table, column: &Column) -> NamedNode {
        self.resolve(&column.property).unwrap_or_else(|| {
            NamedNode::new_unchecked(format!("{}#column/{}/{}", self.base, encode(&table.name), encode(&column.name)))
        })
    }

    fn table(&mut self, table: &Table) {
        let class = self.table_iri(&table.name);
        let table_class = self.resolve(&table.class);
        for column in &table.columns {
            self.option_classes(column);
        }
        for (position, (id, cells)) in table.ids.iter().zip(&table.rows).enumerate() {
            // A row without an id (a CSV that had no `assignIds` yet) is named by
            // its position: `~<n>` changes when rows move, so it is unstable.
            let id = if id.is_empty() { format!("~{}", position + 1) } else { id.clone() };
            self.row(table, &class, table_class.as_ref(), &id, cells);
        }
        self.shape(table, &class);
    }

    /// `option rdf:type <column class>` for each option with an `iri`.
    fn option_classes(&mut self, column: &Column) {
        if column.column_type != "enum" {
            return;
        }
        let Some(class) = self.resolve(&column.class) else { return };
        for option in &column.options {
            if let Some(iri) = self.resolve(&option.iri) {
                self.add(iri, rdf::rdf_type(), class.clone());
            }
        }
    }

    fn row(&mut self, table: &Table, class: &NamedNode, table_class: Option<&NamedNode>, id: &str, cells: &[String]) {
        let row = self.row_iri(&table.name, id);
        self.add(row.clone(), rdf::rdf_type(), class.clone());
        if let Some(c) = table_class {
            self.add(row.clone(), rdf::rdf_type(), c.clone());
        }
        if let Some(first) = cells.first().filter(|c| !c.is_empty()) {
            let label = first.replace('\n', ", ");
            self.add(row.clone(), node(NS_RDFS, "label"), Literal::new_simple_literal(label));
        }
        for (column, cell) in table.columns.iter().zip(cells) {
            if !column.fits(cell) {
                continue;
            }
            let property = self.property(table, column);
            for value in column.values(cell) {
                if let Some(object) = self.value(column, value) {
                    self.add(row.clone(), property.clone(), object);
                }
            }
        }
    }

    /// One value as an RDF term, by the column's type; `None` when it cannot
    /// be written (a `ref` column without a target, an unusable IRI).
    fn value(&self, column: &Column, value: &str) -> Option<Term> {
        let typed = |lexical: String, datatype: &str| Term::from(Literal::new_typed_literal(lexical, xsd(datatype)));
        Some(match column.column_type.as_str() {
            "number" => {
                let exponent = value.contains(['e', 'E']);
                typed(value.to_string(), if exponent { "double" } else { "decimal" })
            }
            "bool" => typed(value.to_string(), "boolean"),
            "date" => typed(value.to_string(), "date"),
            "datetime" => typed(xsd_date_time(value), "dateTime"),
            "duration" => typed(xsd_duration(value), "duration"),
            "url" => Term::from(NamedNode::new(value).ok()?),
            "email" => Term::from(NamedNode::new(format!("mailto:{value}")).ok()?),
            "ref" => {
                let target = column.references.as_deref()?;
                Term::from(self.row_iri(target, value))
            }
            "page" | "file" => Term::from(rdf::object_iri_in(self.vault, &page_link_uuid(value)?)),
            "enum" => {
                let option = column.options.iter().find(|o| o.value == value)?;
                match self.resolve(&option.iri) {
                    Some(iri) => Term::from(iri),
                    None => Term::from(Literal::new_simple_literal(value)),
                }
            }
            _ => Term::from(Literal::new_simple_literal(value)),
        })
    }

    /// The SHACL node shape of `table` with one property shape per column.
    fn shape(&mut self, table: &Table, class: &NamedNode) {
        let shape = NamedNode::new_unchecked(format!("{}#shape/{}", self.base, encode(&table.name)));
        self.add(shape.clone(), rdf::rdf_type(), sh("NodeShape"));
        self.add(shape.clone(), sh("targetClass"), class.clone());
        for (order, column) in table.columns.iter().enumerate() {
            let property = BlankNode::default();
            self.add(shape.clone(), sh("property"), property.clone());
            self.property_shape(table, column, order, property);
        }
    }

    fn property_shape(&mut self, table: &Table, column: &Column, order: usize, shape: BlankNode) {
        let path = self.property(table, column);
        self.add(shape.clone(), sh("path"), path);
        self.add(shape.clone(), sh("name"), Literal::new_simple_literal(column.name.clone()));
        self.add(shape.clone(), sh("order"), Literal::new_typed_literal(order.to_string(), xsd("integer")));
        match column.column_type.as_str() {
            // A number is a decimal, or a double when it has an exponent.
            "number" => {
                let alternatives: Vec<Term> = ["decimal", "double"]
                    .into_iter()
                    .map(|datatype| {
                        let alternative = BlankNode::default();
                        self.add(alternative.clone(), sh("datatype"), xsd(datatype));
                        Term::from(alternative)
                    })
                    .collect();
                let list = self.list(alternatives);
                self.add(shape.clone(), sh("or"), list);
            }
            "string" | "bool" | "date" | "datetime" | "duration" => {
                let datatype = match column.column_type.as_str() {
                    "bool" => "boolean",
                    "datetime" => "dateTime",
                    other => other,
                };
                self.add(shape.clone(), sh("datatype"), xsd(datatype));
            }
            // An option without an `iri` is a plain literal.
            "enum" if column.options.iter().any(|o| self.resolve(&o.iri).is_none()) => {
                self.add(shape.clone(), sh("nodeKind"), sh("IRIOrLiteral"))
            }
            _ => self.add(shape.clone(), sh("nodeKind"), sh("IRI")),
        }
        if let Some(class) = self.resolve(&column.class) {
            self.add(shape.clone(), sh("class"), class);
        }
        if column.column_type == "enum" && !column.options.is_empty() {
            let members: Vec<Term> = column
                .options
                .iter()
                .map(|o| match self.resolve(&o.iri) {
                    Some(iri) => Term::from(iri),
                    None => Term::from(Literal::new_simple_literal(o.value.clone())),
                })
                .collect();
            let list = self.list(members);
            self.add(shape.clone(), sh("in"), list);
        }
        if !column.multiple {
            self.add(shape.clone(), sh("maxCount"), Literal::new_typed_literal("1", xsd("integer")));
        }
        if let Some(unit) = self.resolve(&column.unit_iri) {
            self.add(shape, node(NS_QUDT, "hasUnit"), unit);
        }
    }

    /// An RDF list of `members`; returns its head.
    fn list(&mut self, members: Vec<Term>) -> Term {
        let nil = Term::from(node(rdf::NS_RDF, "nil"));
        let (first, rest) = (node(rdf::NS_RDF, "first"), node(rdf::NS_RDF, "rest"));
        let cells: Vec<BlankNode> = members.iter().map(|_| BlankNode::default()).collect();
        for (i, member) in members.into_iter().enumerate() {
            self.add(cells[i].clone(), first.clone(), member);
            let next = cells.get(i + 1).map_or_else(|| nil.clone(), |c| Term::from(c.clone()));
            self.add(cells[i].clone(), rest.clone(), next);
        }
        cells.first().map_or(nil, |c| Term::from(c.clone()))
    }
}

/// `xsd:dateTime` needs seconds; the stored form may leave them out.
fn xsd_date_time(value: &str) -> String {
    match value.as_bytes().get(16) {
        Some(b':') => value.to_string(),
        _ => format!("{}:00{}", &value[..16.min(value.len())], value.get(16..).unwrap_or("")),
    }
}

/// `xsd:duration` has no weeks: `P2W` is `P14D`.
fn xsd_duration(value: &str) -> String {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"^P(?:([0-9]+)Y)?(?:([0-9]+)M)?(?:([0-9]+)W)?(?:([0-9]+)D)?(T.*)?$").unwrap()
    });
    let Some(m) = re.captures(value) else { return value.to_string() };
    let Some(weeks) = m.get(3).and_then(|w| w.as_str().parse::<u64>().ok()) else { return value.to_string() };
    let days = weeks * 7 + m.get(4).and_then(|d| d.as_str().parse::<u64>().ok()).unwrap_or(0);
    let mut out = String::from("P");
    for (i, unit) in [(1, 'Y'), (2, 'M')] {
        if let Some(n) = m.get(i) {
            out.push_str(&format!("{}{unit}", n.as_str()));
        }
    }
    out.push_str(&format!("{days}D"));
    out.push_str(m.get(5).map_or("", |t| t.as_str()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_percent_encoded() {
        assert_eq!(encode("read on"), "read%20on");
        assert_eq!(encode("Hardware"), "Hardware");
    }

    #[test]
    fn date_times_get_seconds_and_durations_lose_weeks() {
        assert_eq!(xsd_date_time("2026-12-18T09:30"), "2026-12-18T09:30:00");
        assert_eq!(xsd_date_time("2026-12-18T09:30Z"), "2026-12-18T09:30:00Z");
        assert_eq!(xsd_date_time("2026-12-18T09:30:15+01:00"), "2026-12-18T09:30:15+01:00");
        assert_eq!(xsd_duration("P2W"), "P14D");
        assert_eq!(xsd_duration("P1Y1W2DT3H"), "P1Y9DT3H");
        assert_eq!(xsd_duration("PT2H30M"), "PT2H30M");
    }
}
