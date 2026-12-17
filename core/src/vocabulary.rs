//! An Ontology object's vocabulary: the `ontology.ttl` file next to its
//! `meta.ttl` (spec `ontology-management`, "Ontology Object Storage").
//!
//! - [`parse_any`] reads a vocabulary in any RDF format Oxigraph knows, as an
//!   import downloads it (design D2).
//! - [`serialize`] writes it as Turtle in a stable order (design D3).
//! - [`describe`] finds its classes and properties for the viewer and for
//!   `ontology_types` (design D6).

use crate::object::object_path;
use crate::{rdf, CerboContext};
use oxigraph::io::{JsonLdProfileSet, RdfFormat, RdfParser};
use oxrdf::{NamedNode, NamedOrBlankNode, Term, Triple};
use oxttl::TurtleSerializer;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The vocabulary file of an Ontology object.
pub const VOCAB_FILE: &str = "ontology.ttl";

pub const NS_RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
pub const NS_OWL: &str = "http://www.w3.org/2002/07/owl#";
const NS_SKOS: &str = "http://www.w3.org/2004/02/skos/core#";
const NS_DCTERMS: &str = "http://purl.org/dc/terms/";
const NS_DC: &str = "http://purl.org/dc/elements/1.1/";

/// The prefixes every `ontology.ttl` is written with.
const STANDARD_PREFIXES: [(&str, &str); 8] = [
    ("rdf", rdf::NS_RDF),
    ("rdfs", NS_RDFS),
    ("owl", NS_OWL),
    ("xsd", rdf::NS_XSD),
    ("schema", rdf::NS_SCHEMA),
    ("skos", NS_SKOS),
    ("dcterms", NS_DCTERMS),
    ("cerbo", rdf::NS_CERBO),
];

fn iri(ns: &str, local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{ns}{local}"))
}

/// The path of object `uuid`'s vocabulary file.
pub fn path(ctx: &CerboContext, uuid: &str) -> PathBuf {
    object_path(ctx, uuid).join(VOCAB_FILE)
}

/// Read object `uuid`'s `ontology.ttl`; `Ok(None)` when it has none.
pub fn read_file(ctx: &CerboContext, uuid: &str) -> Result<Option<Vec<Triple>>, String> {
    let path = path(ctx, uuid);
    match std::fs::read_to_string(&path) {
        Ok(content) => rdf::parse(&content).map(Some).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Write `triples` as object `uuid`'s `ontology.ttl`, with `own` (the prefix
/// the ontology is registered under) among the prefixes.
pub fn write_file(ctx: &CerboContext, uuid: &str, triples: &[Triple], own: Option<(&str, &str)>) -> Result<(), String> {
    let path = path(ctx, uuid);
    crate::fsio::write_atomic_str(&path, &serialize(triples, own)).map_err(|e| format!("{}: {e}", path.display()))
}

// ── Parsing ───────────────────────────────────────────────────────────────────

fn json_ld() -> RdfFormat {
    RdfFormat::JsonLd { profile: JsonLdProfileSet::empty() }
}

/// The format a file name's extension names, if any.
fn format_of_extension(url: &str) -> Option<RdfFormat> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let name = path.rsplit('/').next().unwrap_or(path);
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ext.as_str() {
        "ttl" | "turtle" => RdfFormat::Turtle,
        "nt" => RdfFormat::NTriples,
        "nq" => RdfFormat::NQuads,
        "trig" => RdfFormat::TriG,
        "rdf" | "owl" | "xml" => RdfFormat::RdfXml,
        "jsonld" | "json" => json_ld(),
        _ => return None,
    })
}

/// The format the content looks like.
fn format_of_content(content: &str) -> RdfFormat {
    match content.trim_start_matches('\u{feff}').trim_start().chars().next() {
        Some('<') if !content.trim_start().starts_with("<http") => RdfFormat::RdfXml,
        Some('{') | Some('[') => json_ld(),
        _ => RdfFormat::Turtle,
    }
}

/// The formats to try, in order, without repeats.
fn candidates(content: &str, url: &str) -> Vec<RdfFormat> {
    let mut out: Vec<RdfFormat> = Vec::new();
    let all = [format_of_extension(url), Some(format_of_content(content)), Some(RdfFormat::Turtle), Some(RdfFormat::RdfXml), Some(json_ld())];
    for format in all.into_iter().flatten() {
        if !out.contains(&format) {
            out.push(format);
        }
    }
    out
}

fn parse_as(format: RdfFormat, content: &str, base: &str) -> Result<Vec<Triple>, String> {
    let mut parser = RdfParser::from_format(format);
    if base.starts_with("http://") || base.starts_with("https://") {
        parser = match RdfParser::from_format(format).with_base_iri(base) {
            Ok(with_base) => with_base,
            Err(_) => parser,
        };
    }
    parser.for_slice(content.as_bytes()).map(|q| q.map(Triple::from).map_err(|e| e.to_string())).collect()
}

/// Parse a downloaded vocabulary, whatever its RDF format: the format named
/// by `url`'s extension, then the one the content looks like, then Turtle,
/// RDF/XML and JSON-LD. The first that parses with at least one triple wins;
/// quads lose their graph. A file that is not RDF, or holds no triples, is an
/// error naming the first format's failure.
pub fn parse_any(content: &str, url: &str) -> Result<Vec<Triple>, String> {
    let mut first_error: Option<String> = None;
    for format in candidates(content, url) {
        match parse_as(format, content, url) {
            Ok(triples) if !triples.is_empty() => return Ok(triples),
            Ok(_) => {
                first_error.get_or_insert_with(|| format!("{} file has no triples", format.name()));
            }
            Err(e) => {
                first_error.get_or_insert_with(|| format!("not valid {}: {e}", format.name()));
            }
        }
    }
    Err(format!("the file could not be read as RDF ({})", first_error.unwrap_or_else(|| "empty file".into())))
}

// ── Writing ───────────────────────────────────────────────────────────────────

/// The sort key of a triple: subject, then `rdf:type` first, then predicate,
/// then object; named nodes sort before blank nodes, as their text does.
fn order_key(t: &Triple) -> (String, bool, String, String) {
    (t.subject.to_string(), t.predicate != rdf::rdf_type(), t.predicate.to_string(), t.object.to_string())
}

/// `triples` as Turtle, sorted, with the standard prefixes and `own`.
pub fn serialize(triples: &[Triple], own: Option<(&str, &str)>) -> String {
    let mut sorted: Vec<&Triple> = triples.iter().collect();
    sorted.sort_by_cached_key(|t| order_key(t));
    sorted.dedup();
    let mut serializer = TurtleSerializer::new();
    let mut used: BTreeSet<&str> = BTreeSet::new();
    for (prefix, ns) in own.into_iter().chain(STANDARD_PREFIXES) {
        if !used.insert(prefix) {
            continue;
        }
        if let Ok(next) = serializer.clone().with_prefix(prefix, ns) {
            serializer = next;
        }
    }
    let mut writer = serializer.for_writer(Vec::new());
    for t in sorted {
        writer.serialize_triple(t).expect("writing to a Vec cannot fail");
    }
    String::from_utf8(writer.finish().expect("writing to a Vec cannot fail")).expect("Turtle is UTF-8")
}

// ── Reading for the viewer ────────────────────────────────────────────────────

/// A class or property of a vocabulary, as the viewer and `ontology_types`
/// show it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabTerm {
    pub iri: String,
    /// Compact name: `schema:Place`, or the local name when no prefix fits.
    pub name: String,
    pub label: Option<String>,
    pub comment: Option<String>,
    /// Named parents (`rdfs:subClassOf` / `rdfs:subPropertyOf`), sorted.
    pub parents: Vec<String>,
    /// For a property: `object`, `datatype`, `annotation` or `property`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// For a property: its domain classes (`rdfs:domain`, `schema:domainIncludes`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub domain: Vec<String>,
    /// For a property: its range (`rdfs:range`, `schema:rangeIncludes`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub range: Vec<String>,
}

/// An IRI the vocabulary refers to (as a parent, domain or range) but does not
/// declare.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalTerm {
    pub iri: String,
    pub name: String,
}

/// What a vocabulary declares.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Vocabulary {
    /// The `owl:Ontology` resource's description, when it has one.
    pub description: Option<String>,
    /// The `owl:Ontology` resource's title or label, when it has one.
    pub label: Option<String>,
    pub classes: Vec<VocabTerm>,
    pub properties: Vec<VocabTerm>,
    pub external: Vec<ExternalTerm>,
}

/// Compact `iri` with the longest matching namespace of `prefixes`, or give
/// its local name after the last `#` or `/`.
pub fn compact(iri: &str, prefixes: &[(String, String)]) -> String {
    let best = prefixes
        .iter()
        .filter(|(_, ns)| !ns.is_empty() && iri.len() > ns.len() && iri.starts_with(ns.as_str()))
        .max_by_key(|(_, ns)| ns.len());
    match best {
        Some((prefix, ns)) => format!("{prefix}:{}", &iri[ns.len()..]),
        None => {
            let trimmed = iri.trim_end_matches(['#', '/']);
            trimmed.rsplit(['#', '/']).next().filter(|s| !s.is_empty()).unwrap_or(iri).to_string()
        }
    }
}

/// The triples about each named subject, by predicate.
type Index<'a> = BTreeMap<&'a str, BTreeMap<&'a str, Vec<&'a Term>>>;

fn index(triples: &[Triple]) -> Index<'_> {
    let mut out: Index<'_> = BTreeMap::new();
    for t in triples {
        if let NamedOrBlankNode::NamedNode(s) = &t.subject {
            out.entry(s.as_str()).or_default().entry(t.predicate.as_str()).or_default().push(&t.object);
        }
    }
    out
}

/// The best literal among `values`: no language, then English, then any.
fn best_literal(values: &[&Term]) -> Option<String> {
    let literals: Vec<_> = values.iter().filter_map(|t| match t {
        Term::Literal(l) => Some(l),
        _ => None,
    }).collect();
    let pick = literals
        .iter()
        .find(|l| l.language().is_none())
        .or_else(|| literals.iter().find(|l| l.language().is_some_and(|lang| lang.eq_ignore_ascii_case("en") || lang.to_ascii_lowercase().starts_with("en-"))))
        .or_else(|| literals.first());
    pick.map(|l| l.value().trim().to_string()).filter(|v| !v.is_empty())
}

fn literal_of(about: Option<&BTreeMap<&str, Vec<&Term>>>, predicates: &[NamedNode]) -> Option<String> {
    let about = about?;
    predicates.iter().find_map(|p| about.get(p.as_str()).and_then(|v| best_literal(v)))
}

fn named_of(about: Option<&BTreeMap<&str, Vec<&Term>>>, predicates: &[NamedNode]) -> Vec<String> {
    let Some(about) = about else { return Vec::new() };
    let mut out: BTreeSet<String> = BTreeSet::new();
    for p in predicates {
        for value in about.get(p.as_str()).into_iter().flatten() {
            if let Term::NamedNode(n) = value {
                out.insert(n.as_str().to_string());
            }
        }
    }
    out.into_iter().collect()
}

/// The classes and properties `triples` declare, with names compacted by
/// `prefixes` (design D6).
pub fn describe(triples: &[Triple], prefixes: &[(String, String)]) -> Vocabulary {
    let rdf_type = rdf::rdf_type();
    let class_types = [iri(NS_RDFS, "Class"), iri(NS_OWL, "Class")];
    let property_types = [
        (iri(NS_OWL, "ObjectProperty"), "object"),
        (iri(NS_OWL, "DatatypeProperty"), "datatype"),
        (iri(NS_OWL, "AnnotationProperty"), "annotation"),
        (iri(rdf::NS_RDF, "Property"), "property"),
    ];
    let ontology_type = iri(NS_OWL, "Ontology");

    let mut classes: BTreeSet<&str> = BTreeSet::new();
    let mut properties: BTreeMap<&str, &str> = BTreeMap::new();
    let mut ontologies: BTreeSet<&str> = BTreeSet::new();
    for t in triples {
        let (NamedOrBlankNode::NamedNode(s), Term::NamedNode(o)) = (&t.subject, &t.object) else { continue };
        if t.predicate != rdf_type {
            continue;
        }
        if class_types.contains(o) {
            classes.insert(s.as_str());
        } else if let Some((_, kind)) = property_types.iter().find(|(ty, _)| ty == o) {
            // The most specific kind wins over plain `rdf:Property`.
            let entry = properties.entry(s.as_str()).or_insert(kind);
            if *entry == "property" {
                *entry = kind;
            }
        } else if *o == ontology_type {
            ontologies.insert(s.as_str());
        }
    }
    // A subject that is both is shown as a class.
    properties.retain(|p, _| !classes.contains(p));

    let about = index(triples);
    let labels = [iri(NS_RDFS, "label"), iri(NS_SKOS, "prefLabel")];
    let comments = [iri(NS_RDFS, "comment"), iri(NS_SKOS, "definition")];
    let term = |s: &str, parent: &NamedNode| VocabTerm {
        iri: s.to_string(),
        name: compact(s, prefixes),
        label: literal_of(about.get(s), &labels),
        comment: literal_of(about.get(s), &comments),
        parents: named_of(about.get(s), std::slice::from_ref(parent)),
        kind: None,
        domain: Vec::new(),
        range: Vec::new(),
    };

    let sub_class = iri(NS_RDFS, "subClassOf");
    let sub_property = iri(NS_RDFS, "subPropertyOf");
    let domains = [iri(NS_RDFS, "domain"), rdf::schema("domainIncludes")];
    let ranges = [iri(NS_RDFS, "range"), rdf::schema("rangeIncludes")];

    let class_list: Vec<VocabTerm> = classes.iter().map(|c| term(c, &sub_class)).collect();
    let property_list: Vec<VocabTerm> = properties
        .iter()
        .map(|(p, kind)| VocabTerm {
            kind: Some((*kind).to_string()),
            domain: named_of(about.get(p), &domains),
            range: named_of(about.get(p), &ranges),
            ..term(p, &sub_property)
        })
        .collect();

    let declared: BTreeSet<&str> = classes.iter().copied().chain(properties.keys().copied()).collect();
    let mut external: BTreeSet<String> = BTreeSet::new();
    for t in class_list.iter().chain(&property_list) {
        for referenced in t.parents.iter().chain(&t.domain).chain(&t.range) {
            if !declared.contains(referenced.as_str()) {
                external.insert(referenced.clone());
            }
        }
    }

    let mut sorted_classes = class_list;
    sorted_classes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.iri.cmp(&b.iri)));
    let mut sorted_properties = property_list;
    sorted_properties.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.iri.cmp(&b.iri)));

    let ontology = ontologies.iter().next().and_then(|o| about.get(o));
    let description_predicates = [iri(NS_DCTERMS, "description"), iri(NS_RDFS, "comment"), iri(NS_DC, "description")];
    let title_predicates = [iri(NS_DCTERMS, "title"), iri(NS_RDFS, "label"), iri(NS_DC, "title")];

    Vocabulary {
        description: literal_of(ontology, &description_predicates),
        label: literal_of(ontology, &title_predicates),
        classes: sorted_classes,
        properties: sorted_properties,
        external: {
            let mut list: Vec<ExternalTerm> = external.into_iter().map(|e| ExternalTerm { name: compact(&e, prefixes), iri: e }).collect();
            list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            list
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prefixes() -> Vec<(String, String)> {
        [("schema", "https://schema.org/"), ("ex", "https://example.org/v#"), ("xsd", rdf::NS_XSD)]
            .iter()
            .map(|(p, n)| (p.to_string(), n.to_string()))
            .collect()
    }

    const TURTLE: &str = r#"
@prefix ex: <https://example.org/v#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix schema: <https://schema.org/> .
<https://example.org/v> a owl:Ontology ; rdfs:comment "A kitchen vocabulary"@en ; rdfs:label "Kitchen" .
ex:Dish a owl:Class ; rdfs:label "Gericht"@de , "Dish"@en .
ex:Soup a rdfs:Class ; rdfs:subClassOf ex:Dish ; rdfs:comment "Hot and wet" .
ex:Idea a rdfs:Class ; rdfs:subClassOf schema:CreativeWork , [ a owl:Restriction ] .
ex:ingredient a owl:ObjectProperty , rdf:Property ; schema:domainIncludes ex:Dish ; rdfs:range ex:Food .
ex:weight a owl:DatatypeProperty ; rdfs:domain ex:Dish ; rdfs:range <http://www.w3.org/2001/XMLSchema#decimal> .
"#;

    #[test]
    fn describes_classes_properties_and_references() {
        let triples = parse_any(TURTLE, "https://example.org/v.ttl").unwrap();
        let v = describe(&triples, &prefixes());
        let names: Vec<_> = v.classes.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["ex:Dish", "ex:Idea", "ex:Soup"]);
        let dish = &v.classes[0];
        assert_eq!(dish.label.as_deref(), Some("Dish"), "English when no plain literal");
        assert_eq!(v.classes[2].parents, ["https://example.org/v#Dish"]);
        assert_eq!(v.classes[1].parents, ["https://schema.org/CreativeWork"], "blank-node parents left out");
        let ingredient = &v.properties[0];
        assert_eq!(ingredient.kind.as_deref(), Some("object"));
        assert_eq!(ingredient.domain, ["https://example.org/v#Dish"]);
        assert_eq!(ingredient.range, ["https://example.org/v#Food"]);
        assert_eq!(v.properties[1].kind.as_deref(), Some("datatype"));
        let external: Vec<_> = v.external.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(external, ["ex:Food", "schema:CreativeWork", "xsd:decimal"]);
        assert_eq!(v.description.as_deref(), Some("A kitchen vocabulary"));
        assert_eq!(v.label.as_deref(), Some("Kitchen"));
    }

    #[test]
    fn reads_rdf_xml_json_ld_and_n_triples() {
        let xml = r#"<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#">
  <rdfs:Class rdf:about="http://xmlns.com/foaf/0.1/Person"><rdfs:label>Person</rdfs:label></rdfs:Class>
</rdf:RDF>"#;
        // FOAF is served as `index.rdf`; the same file under another name is sniffed.
        for url in ["http://xmlns.com/foaf/spec/index.rdf", "http://example.org/foaf"] {
            let v = describe(&parse_any(xml, url).unwrap(), &[]);
            assert_eq!(v.classes[0].name, "Person", "{url}");
        }
        let json = r#"{"@id": "https://example.org/v#Dish", "@type": "http://www.w3.org/2000/01/rdf-schema#Class"}"#;
        assert_eq!(describe(&parse_any(json, "https://example.org/v").unwrap(), &prefixes()).classes[0].name, "ex:Dish");
        let nt = "<https://example.org/v#A> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://www.w3.org/2000/01/rdf-schema#Class> .\n";
        assert_eq!(parse_any(nt, "https://example.org/v.nt").unwrap().len(), 1);
    }

    #[test]
    fn refuses_what_is_not_rdf() {
        for (body, url) in [
            ("<!DOCTYPE html><html><body>Not found</body></html>", "https://example.org/v.ttl"),
            ("", "https://example.org/v.ttl"),
            ("# just a heading\n\nSome text.", "https://example.org/v"),
            ("{\"no\": \"context\"}", "https://example.org/v.json"),
        ] {
            let err = parse_any(body, url).unwrap_err();
            assert!(err.contains("could not be read as RDF"), "{body:?}: {err}");
        }
    }

    #[test]
    fn writes_the_same_bytes_for_the_same_vocabulary() {
        let mut triples = parse_any(TURTLE, "https://example.org/v.ttl").unwrap();
        let a = serialize(&triples, Some(("ex", "https://example.org/v#")));
        triples.reverse();
        let b = serialize(&triples, Some(("ex", "https://example.org/v#")));
        assert_eq!(a, b);
        assert!(a.contains("@prefix ex: <https://example.org/v#>"), "{a}");
        let again = rdf::parse(&a).unwrap();
        assert_eq!(again.len(), triples.len());
    }

    #[test]
    fn compacts_with_the_longest_namespace() {
        let p = vec![("a".to_string(), "https://x.org/".to_string()), ("b".to_string(), "https://x.org/deep/".to_string())];
        assert_eq!(compact("https://x.org/deep/Thing", &p), "b:Thing");
        assert_eq!(compact("https://y.org/v#Thing", &p), "Thing");
        assert_eq!(compact("https://y.org/v/Thing", &p), "Thing");
    }
}
