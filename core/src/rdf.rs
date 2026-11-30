//! Cerbo's RDF vocabulary and the only place that talks to a Turtle library.
//!
//! Every `.ttl` file in a vault is built from `oxrdf` triples and serialised by
//! `oxttl`, so escaping, prefix declaration and statement termination are the
//! library's problem rather than ours — no `format!`-built RDF anywhere.
//!
//! Cerbo speaks schema.org wherever schema.org has a term, and keeps its own
//! `cerbo:` namespace (`cerbo://system/ontology/`) only for what schema.org
//! lacks (`slug`, `virtualPath`, `position`, …).
//!
//! IRIs come in two forms (see [`crate::uri`]): vault files name their own
//! objects `cerbo:///<uuid>` ([`object_iri`]); the semantic index and every
//! answer it gives use `cerbo://<vault>/<uuid>` ([`object_iri_in`]).

use crate::uri;
use oxrdf::{Literal, NamedNode, NamedOrBlankNode, Term, Triple};
use oxttl::{TurtleParser, TurtleSerializer};

/// Cerbo's own vocabulary: `:slug`, `:virtualPath`, `:position`, `:similarTo`, …
pub const NS_CERBO: &str = "cerbo://system/ontology/";
/// schema.org: object classes, `schema:name`, `schema:dateCreated`, `schema:url`, …
pub const NS_SCHEMA: &str = "https://schema.org/";
/// The RDF vocabulary itself, for `rdf:type`.
pub const NS_RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
/// XML Schema datatypes, used for `xsd:dateTime` literals.
pub const NS_XSD: &str = "http://www.w3.org/2001/XMLSchema#";

/// A term in Cerbo's own vocabulary.
pub fn cerbo(local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{NS_CERBO}{local}"))
}

/// A schema.org term.
pub fn schema(local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{NS_SCHEMA}{local}"))
}

/// `rdf:type`.
pub fn rdf_type() -> NamedNode {
    oxrdf::vocab::rdf::TYPE.into_owned()
}

/// An XML Schema datatype.
pub fn xsd(local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{NS_XSD}{local}"))
}

/// The IRI a vault file names its own object `uuid` by: `cerbo:///<uuid>`.
pub fn object_iri(uuid: &str) -> NamedNode {
    NamedNode::new_unchecked(uri::local(uuid))
}

/// The absolute IRI of object `uuid` of vault `vault`: `cerbo://<vault>/<uuid>`.
pub fn object_iri_in(vault: &str, uuid: &str) -> NamedNode {
    NamedNode::new_unchecked(uri::absolute(vault, uuid))
}

/// The semantic index's named graph holding object `uuid`: its own IRI.
pub fn graph_iri(vault: &str, uuid: &str) -> NamedNode {
    object_iri_in(vault, uuid)
}

/// `<source> schema:citation <target>`: page `source` links to `target` from
/// its `page.md`. `target` is an absolute object IRI (of this vault or
/// another). Index-only; vault files never contain it.
pub fn citation(vault: &str, source_uuid: &str, target: &str) -> Triple {
    Triple::new(
        object_iri_in(vault, source_uuid),
        schema("citation"),
        Term::from(NamedNode::new_unchecked(target)),
    )
}

/// The semantic index's graph of implicit similarity links between pages
/// (design D7). Index-only; vault files never contain it.
pub fn similarity_graph_iri(vault: &str) -> NamedNode {
    NamedNode::new_unchecked(uri::similarity_graph(vault))
}

/// Page `source` is similar in meaning to page `target`: the plain
/// `cerbo:similarTo` triple, plus a `cerbo:Similarity` node carrying the score
/// as an `xsd:decimal`, so no RDF-star is needed. Index-only.
pub fn similarity(vault: &str, source_uuid: &str, target_uuid: &str, score: f32) -> Vec<Triple> {
    let (source, target) = (object_iri_in(vault, source_uuid), object_iri_in(vault, target_uuid));
    let node = oxrdf::BlankNode::default();
    vec![
        Triple::new(source.clone(), cerbo("similarTo"), Term::from(target.clone())),
        Triple::new(node.clone(), rdf_type(), Term::from(cerbo("Similarity"))),
        Triple::new(node.clone(), cerbo("source"), Term::from(source)),
        Triple::new(node.clone(), cerbo("target"), Term::from(target)),
        Triple::new(node, cerbo("score"), Term::from(Literal::new_typed_literal(format!("{score:.4}"), xsd("decimal")))),
    ]
}

/// An `xsd:dateTime` literal.
pub fn date_time(value: &str) -> Literal {
    Literal::new_typed_literal(value, xsd("dateTime"))
}

/// If `iri` names an object in a vault file's own form (`cerbo:///<uuid>`),
/// return its UUID.
pub fn uuid_from_object_iri(iri: &str) -> Option<String> {
    uri::parse_object(iri).filter(|r| r.vault.is_none() && r.fragment.is_none()).map(|r| r.uuid)
}

/// If `iri` names an object of vault `vault` (either form), return its UUID.
pub fn uuid_in_vault(iri: &str, vault: &str) -> Option<String> {
    uri::object_uuid_in(iri, vault)
}

/// Make every `cerbo:///` IRI of `triple` absolute in `vault`.
pub fn absolutize(triple: Triple, vault: &str) -> Triple {
    map_iris(triple, |iri| uri::absolutize(iri, vault))
}

/// Turn every absolute IRI of `vault` in `triple` into the `cerbo:///` form
/// written into that vault's files.
pub fn relativize(triple: Triple, vault: &str) -> Triple {
    map_iris(triple, |iri| uri::relativize(iri, vault))
}

fn map_iris(triple: Triple, f: impl Fn(&str) -> String) -> Triple {
    let node = |n: NamedNode| {
        let mapped = f(n.as_str());
        if mapped == n.as_str() { n } else { NamedNode::new_unchecked(mapped) }
    };
    let subject = match triple.subject {
        NamedOrBlankNode::NamedNode(n) => NamedOrBlankNode::NamedNode(node(n)),
        other => other,
    };
    let object = match triple.object {
        Term::NamedNode(n) => Term::NamedNode(node(n)),
        other => other,
    };
    Triple::new(subject, node(triple.predicate), object)
}

/// Serialise `triples` into a Turtle document with every prefix declared.
///
/// Output is a pure function of the triples and their order, so rewriting an
/// unchanged object is byte-stable.
pub fn serialize(triples: &[Triple]) -> String {
    let mut serializer = TurtleSerializer::new()
        .with_prefix("rdf", NS_RDF)
        .expect("rdf namespace is a valid IRI")
        .with_prefix("cerbo", NS_CERBO)
        .expect("cerbo namespace is a valid IRI")
        .with_prefix("schema", NS_SCHEMA)
        .expect("schema namespace is a valid IRI")
        .with_prefix("xsd", NS_XSD)
        .expect("xsd namespace is a valid IRI")
        .for_writer(Vec::new());

    for triple in triples {
        serializer
            .serialize_triple(triple.as_ref())
            .expect("writing to a Vec cannot fail");
    }

    let bytes = serializer.finish().expect("writing to a Vec cannot fail");
    String::from_utf8(bytes).expect("oxttl emits UTF-8")
}

/// Parse a Turtle document. `cerbo:` and `schema:` are pre-declared, so a
/// hand-written file may use them without a `@prefix` line.
pub fn parse(content: &str) -> Result<Vec<Triple>, String> {
    let parser = TurtleParser::new()
        .with_prefix("cerbo", NS_CERBO)
        .map_err(|e| e.to_string())?
        .with_prefix("schema", NS_SCHEMA)
        .map_err(|e| e.to_string())?;
    parser.for_slice(content).map(|t| t.map_err(|e| e.to_string())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxrdf::Term;

    #[test]
    fn round_trips_a_nasty_literal() {
        let subject = object_iri("f7e435db-9740-4a2a-8e57-b439c4f8bb18");
        let nasty = "He said \"hi\"\nand C:\\temp — заметки 🎉";
        let doc = serialize(&[Triple::new(
            subject.clone(),
            schema("name"),
            Term::from(Literal::new_simple_literal(nasty)),
        )]);

        let parsed = parse(&doc).unwrap();
        assert_eq!(parsed.len(), 1);
        match &parsed[0].object {
            Term::Literal(l) => assert_eq!(l.value(), nasty),
            other => panic!("expected a literal, got {other:?}"),
        }
    }

    #[test]
    fn serialisation_is_byte_stable() {
        let triples = vec![Triple::new(
            object_iri("137"),
            schema("name"),
            Term::from(Literal::new_simple_literal("Stable")),
        )];
        assert_eq!(serialize(&triples), serialize(&triples));
    }

    #[test]
    fn declares_every_prefix_it_uses() {
        let doc = serialize(&[
            Triple::new(
                object_iri("137"),
                rdf_type(),
                Term::from(schema("NoteDigitalDocument")),
            ),
            Triple::new(
                object_iri("137"),
                schema("dateCreated"),
                Term::from(date_time("2024-01-01T00:00:00Z")),
            ),
            Triple::new(
                object_iri("137"),
                cerbo("slug"),
                Term::from(Literal::new_simple_literal("one-three-seven")),
            ),
        ]);
        for prefix in ["@prefix rdf:", "@prefix cerbo:", "@prefix schema:", "@prefix xsd:"] {
            assert!(doc.contains(prefix), "missing {prefix} in:\n{doc}");
        }
        assert!(parse(&doc).is_ok(), "own output must parse:\n{doc}");
    }

    #[test]
    fn serialised_output_uses_rdf_type_and_schema_org() {
        let triples = vec![
            Triple::new(
                object_iri("137"),
                rdf_type(),
                Term::from(schema("NoteDigitalDocument")),
            ),
            Triple::new(
                object_iri("137"),
                schema("name"),
                Term::from(Literal::new_simple_literal("Index")),
            ),
        ];
        let doc = serialize(&triples);
        assert!(doc.contains("@prefix schema: <https://schema.org/>"), "{doc}");
        assert!(
            doc.contains("@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#>"),
            "{doc}"
        );

        let parsed = parse(&doc).unwrap();
        assert_eq!(parsed, triples, "own output must read back unchanged:\n{doc}");
        assert_eq!(
            parsed[0].predicate.as_str(),
            "http://www.w3.org/1999/02/22-rdf-syntax-ns#type"
        );
        assert_eq!(
            parsed[0].object,
            Term::from(NamedNode::new_unchecked("https://schema.org/NoteDigitalDocument"))
        );
    }

    #[test]
    fn legacy_spellings_are_not_rewritten() {
        let doc = "<cerbo:///00000000-0000-4000-8000-000000000137> <cerbo://ontology/title> \"Index\" .";
        let triples = parse(doc).unwrap();
        assert_eq!(triples[0].predicate.as_str(), "cerbo://ontology/title");
    }

    #[test]
    fn vault_files_use_the_empty_authority_and_the_index_the_vault() {
        const V: &str = "b2c3bff2-312f-4636-b26b-ff2d8352b55c";
        const O: &str = "00000000-0000-4000-8000-000000000137";
        let term = NamedNode::new_unchecked(format!("cerbo:///{O}#Recipe"));
        let file = Triple::new(object_iri(O), rdf_type(), Term::from(term));
        let indexed = absolutize(file.clone(), V);
        assert_eq!(indexed.subject, object_iri_in(V, O).into());
        assert_eq!(indexed.object, Term::from(NamedNode::new_unchecked(format!("cerbo://{V}/{O}#Recipe"))));
        assert_eq!(relativize(indexed, V), file);
        assert_eq!(uuid_in_vault(object_iri_in(V, O).as_str(), V).as_deref(), Some(O));
        assert_eq!(uuid_from_object_iri(object_iri(O).as_str()).as_deref(), Some(O));
        assert_eq!(uuid_from_object_iri(object_iri_in(V, O).as_str()), None);
        assert_eq!(similarity_graph_iri(V).as_str(), format!("cerbo://{V}/graphs/similarity"));
    }

    #[test]
    fn standard_documents_parse_unchanged() {
        let triples = vec![
            Triple::new(object_iri("137"), rdf_type(), Term::from(schema("Recipe"))),
            Triple::new(
                object_iri("137"),
                schema("url"),
                Term::from(NamedNode::new_unchecked("https://example.org/137")),
            ),
        ];
        assert_eq!(parse(&serialize(&triples)).unwrap(), triples);
    }
}
