//! Three-way merge of Turtle files as sets of triples (spec `vault-git`,
//! "Triple-level merge of Turtle files"; design D4).
//!
//! `meta.ttl` and `annotations.ttl` are merged as sets, not as lines:
//!
//! - result = base − (removed on either side) + (added on either side);
//! - a single-valued property ([`SINGLE_VALUED`], and an object's class) that
//!   both sides changed differently is `schema:dateModified`'s later value,
//!   or else a conflict ([`TtlConflict`]; `schema:name` is a title conflict);
//! - the result is written with Cerbo's Turtle writer ([`crate::rdf::serialize`]).
//!
//! A blank node (an annotation's `schema:mentions` node) has no identity of
//! its own: each side labels it by position. So a statement pointing at a
//! blank node is compared together with everything said about that node, and
//! a blank node that nothing points at is compared as a whole. Labels are
//! given anew (`m0`, `m1`, …, as the annotation writer does) on output.
//!
//! The order of the result follows `ours`; a value `theirs` changed takes the
//! place of the value it replaced, and what only `theirs` added comes last.
//! So when only `ours` changed (or neither did), a file Cerbo wrote comes out
//! byte for byte as `ours`.
//!
//! ```text
//!   base:   name "Trip"     modified 10:00
//!   ours:   name "Trip"     modified 11:00   + a schema:Event
//!   theirs: name "Berlin"   modified 12:00
//!   result: name "Berlin"   modified 12:00   + a schema:Event   (no conflict)
//! ```

use super::ConflictKind;
use crate::object::ObjectType;
use crate::rdf;
use oxrdf::{BlankNode, NamedNode, NamedOrBlankNode, Term, Triple};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Predicates that hold one value per subject: a change on both sides to
/// different values cannot be a union. Any other predicate is treated as
/// multi-valued, and the union never drops data. An object's class
/// (`rdf:type` with one of Cerbo's object classes) is single-valued too.
pub const SINGLE_VALUED: &[&str] = &[
    "https://schema.org/name",
    "https://schema.org/dateCreated",
    "https://schema.org/dateModified",
    "https://schema.org/url",
    "https://schema.org/encodingFormat",
    "cerbo://system/ontology/slug",
    "cerbo://system/ontology/virtualPath",
];

const DATE_MODIFIED: &str = "https://schema.org/dateModified";
const NAME: &str = "https://schema.org/name";
/// The slot of an object's class (`rdf:type` with an object class).
const CLASS_SLOT: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

/// A single-valued property both sides changed to different values.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TtlConflict {
    /// The subject's IRI.
    pub subject: String,
    /// The predicate's IRI (`rdf:type` for an object's class).
    pub predicate: String,
    /// [`ConflictKind::Title`] for `schema:name`, else
    /// [`ConflictKind::Property`].
    pub kind: ConflictKind,
    /// The values on each side (a literal's text or an IRI), sorted.
    pub base: Vec<String>,
    pub ours: Vec<String>,
    pub theirs: Vec<String>,
}

/// The result of [`ttl_merge`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TtlMerge {
    /// The merged file. Where there is a conflict it holds `ours` value.
    pub text: String,
    pub conflicts: Vec<TtlConflict>,
}

impl TtlMerge {
    /// Whether the merge needs no decision.
    pub fn is_clean(&self) -> bool {
        self.conflicts.is_empty()
    }
}

/// The object of a statement: a term, or a blank node with what is said
/// about it (in file order).
#[derive(Debug, Clone)]
enum Obj {
    Term(Term),
    Node(Vec<(NamedNode, Obj)>),
}

impl Obj {
    /// A key equal for equal content, whatever the blank-node labels.
    fn key(&self) -> String {
        match self {
            Obj::Term(term) => term.to_string(),
            Obj::Node(edges) => {
                let mut parts: Vec<String> = edges.iter().map(|(p, o)| format!("{p} {}", o.key())).collect();
                parts.sort();
                format!("[{}]", parts.join(" ; "))
            }
        }
    }

    /// The value shown in a conflict.
    fn shown(&self) -> String {
        match self {
            Obj::Term(Term::Literal(l)) => l.value().to_string(),
            Obj::Term(Term::NamedNode(n)) => n.as_str().to_string(),
            other => other.key(),
        }
    }
}

/// One unit of comparison: a triple about a named subject (with the blank
/// node it points at, if any), or a blank node nothing points at
/// (`subject` and `predicate` are `None`).
#[derive(Debug, Clone)]
struct Stmt {
    subject: Option<NamedNode>,
    predicate: Option<NamedNode>,
    object: Obj,
    key: String,
}

impl Stmt {
    fn new(subject: Option<NamedNode>, predicate: Option<NamedNode>, object: Obj) -> Stmt {
        let key = match (&subject, &predicate) {
            (Some(s), Some(p)) => format!("{s} {p} {}", object.key()),
            _ => format!("_ {}", object.key()),
        };
        Stmt { subject, predicate, object, key }
    }

    /// The single-valued slot this statement fills: (subject, predicate).
    fn slot(&self) -> Option<(String, String)> {
        let (Some(subject), Some(predicate)) = (&self.subject, &self.predicate) else { return None };
        if SINGLE_VALUED.contains(&predicate.as_str()) {
            return Some((subject.as_str().to_string(), predicate.as_str().to_string()));
        }
        if *predicate == oxrdf::vocab::rdf::TYPE
            && let Obj::Term(Term::NamedNode(class)) = &self.object
            && ObjectType::from_class_iri(class.as_str()).is_some()
        {
            return Some((subject.as_str().to_string(), CLASS_SLOT.to_string()));
        }
        None
    }
}

/// The statements of a Turtle document, each once, in file order.
fn statements(text: &str, side: &str) -> Result<Vec<Stmt>, String> {
    let triples = rdf::parse(text).map_err(|e| format!("{side} is not valid Turtle: {e}"))?;
    let mut about: HashMap<BlankNode, Vec<(NamedNode, Term)>> = HashMap::new();
    let mut pointed_at: HashSet<BlankNode> = HashSet::new();
    for triple in &triples {
        if let NamedOrBlankNode::BlankNode(b) = &triple.subject {
            about.entry(b.clone()).or_default().push((triple.predicate.clone(), triple.object.clone()));
        }
        if let Term::BlankNode(b) = &triple.object {
            pointed_at.insert(b.clone());
        }
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut roots_done = HashSet::new();
    for triple in &triples {
        let stmt = match &triple.subject {
            NamedOrBlankNode::NamedNode(subject) => Stmt::new(
                Some(subject.clone()),
                Some(triple.predicate.clone()),
                object_of(&triple.object, &about, &mut Vec::new()),
            ),
            NamedOrBlankNode::BlankNode(b) if !pointed_at.contains(b) && roots_done.insert(b.clone()) => {
                Stmt::new(None, None, object_of(&Term::BlankNode(b.clone()), &about, &mut Vec::new()))
            }
            _ => continue,
        };
        if seen.insert(stmt.key.clone()) {
            out.push(stmt);
        }
    }
    Ok(out)
}

fn object_of(term: &Term, about: &HashMap<BlankNode, Vec<(NamedNode, Term)>>, path: &mut Vec<BlankNode>) -> Obj {
    match term {
        // A cycle of blank nodes keeps its label: it cannot be unfolded.
        Term::BlankNode(b) if !path.contains(b) => {
            path.push(b.clone());
            let edges = about
                .get(b)
                .map(|edges| edges.iter().map(|(p, o)| (p.clone(), object_of(o, about, path))).collect())
                .unwrap_or_default();
            path.pop();
            Obj::Node(edges)
        }
        other => Obj::Term(other.clone()),
    }
}

/// The latest of `candidates` as `xsd:dateTime` values (a value that does
/// not parse sorts before every one that does, then by its text).
fn latest<'a>(candidates: impl Iterator<Item = &'a Stmt>) -> Option<&'a Stmt> {
    candidates.max_by(|a, b| {
        let at = |s: &Stmt| match &s.object {
            Obj::Term(Term::Literal(l)) => (chrono::DateTime::parse_from_rfc3339(l.value()).ok(), l.value().to_string()),
            other => (None, other.key()),
        };
        at(a).cmp(&at(b))
    })
}

/// Merge the Turtle documents `ours` and `theirs` against their common
/// ancestor `base` (`None` when the file is new on both sides) as sets of
/// triples. Fails when a document is not valid Turtle; the caller then keeps
/// the text conflict.
pub fn ttl_merge(base: Option<&str>, ours: &str, theirs: &str) -> Result<TtlMerge, String> {
    let base = statements(base.unwrap_or(""), "the common ancestor")?;
    let ours = statements(ours, "the local version")?;
    let theirs = statements(theirs, "the remote version")?;
    let keys = |side: &[Stmt]| side.iter().map(|s| s.key.clone()).collect::<HashSet<String>>();
    let (in_base, in_ours, in_theirs) = (keys(&base), keys(&ours), keys(&theirs));

    let mut kept: HashSet<String> = HashSet::new();
    // Multi-valued: what both kept, plus what either added.
    for stmt in ours.iter().chain(&theirs).filter(|s| s.slot().is_none()) {
        let keep = if in_base.contains(&stmt.key) {
            in_ours.contains(&stmt.key) && in_theirs.contains(&stmt.key)
        } else {
            true
        };
        if keep {
            kept.insert(stmt.key.clone());
        }
    }

    // Single-valued: one side's change wins; both changing it differently is
    // the later dateModified, or a conflict.
    let mut slots: Vec<(String, String)> = Vec::new();
    for slot in ours.iter().chain(&theirs).chain(&base).filter_map(Stmt::slot) {
        if !slots.contains(&slot) {
            slots.push(slot);
        }
    }
    let mut conflicts = Vec::new();
    for slot in slots {
        let filled = |side: &[Stmt]| -> BTreeSet<String> {
            side.iter().filter(|s| s.slot().as_ref() == Some(&slot)).map(|s| s.key.clone()).collect()
        };
        let (b, o, t) = (filled(&base), filled(&ours), filled(&theirs));
        let pick = if o == t || t == b {
            o
        } else if o == b {
            t
        } else if slot.1 == DATE_MODIFIED {
            let both = ours.iter().chain(&theirs).filter(|s| o.contains(&s.key) || t.contains(&s.key));
            latest(both).map(|s| BTreeSet::from([s.key.clone()])).unwrap_or(o)
        } else {
            let shown = |side: &[Stmt], keys: &BTreeSet<String>| -> Vec<String> {
                let mut values: Vec<String> =
                    side.iter().filter(|s| keys.contains(&s.key)).map(|s| s.object.shown()).collect();
                values.sort();
                values
            };
            conflicts.push(TtlConflict {
                subject: slot.0.clone(),
                predicate: slot.1.clone(),
                kind: if slot.1 == NAME { ConflictKind::Title } else { ConflictKind::Property },
                base: shown(&base, &b),
                ours: shown(&ours, &o),
                theirs: shown(&theirs, &t),
            });
            o
        };
        kept.extend(pick);
    }

    // Order: ours, a value theirs changed in the place of the one it
    // replaced, then what only theirs has.
    let mut emitted: HashSet<&str> = HashSet::new();
    let mut order: Vec<&Stmt> = Vec::new();
    for stmt in &ours {
        if kept.contains(&stmt.key) {
            if emitted.insert(&stmt.key) {
                order.push(stmt);
            }
            continue;
        }
        if stmt.subject.is_none() {
            continue;
        }
        for replacement in theirs.iter().filter(|r| r.subject == stmt.subject && r.predicate == stmt.predicate) {
            if kept.contains(&replacement.key) && emitted.insert(&replacement.key) {
                order.push(replacement);
            }
        }
    }
    for stmt in &theirs {
        if kept.contains(&stmt.key) && emitted.insert(&stmt.key) {
            order.push(stmt);
        }
    }

    let mut triples = Vec::new();
    let mut labels = 0usize;
    for stmt in order {
        match (&stmt.subject, &stmt.predicate) {
            (Some(subject), Some(predicate)) => {
                write_object(&stmt.object, &mut labels, &mut triples, |object, out| {
                    out.push(Triple::new(subject.clone(), predicate.clone(), object));
                });
            }
            _ => {
                if let Obj::Node(edges) = &stmt.object {
                    let node = fresh(&mut labels);
                    write_node(&node, edges, &mut labels, &mut triples);
                }
            }
        }
    }
    Ok(TtlMerge { text: rdf::serialize(&triples), conflicts })
}

fn fresh(labels: &mut usize) -> BlankNode {
    let node = BlankNode::new_unchecked(format!("m{labels}"));
    *labels += 1;
    node
}

/// Write the triple `parent` makes for `object`, then, for a blank node,
/// what is said about it.
fn write_object(
    object: &Obj,
    labels: &mut usize,
    out: &mut Vec<Triple>,
    parent: impl FnOnce(Term, &mut Vec<Triple>),
) {
    match object {
        Obj::Term(term) => parent(term.clone(), out),
        Obj::Node(edges) => {
            let node = fresh(labels);
            parent(Term::BlankNode(node.clone()), out);
            write_node(&node, edges, labels, out);
        }
    }
}

fn write_node(node: &BlankNode, edges: &[(NamedNode, Obj)], labels: &mut usize, out: &mut Vec<Triple>) {
    for (predicate, object) in edges {
        write_object(object, labels, out, |term, out| {
            out.push(Triple::new(node.clone(), predicate.clone(), term));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{ObjectMeta, ObjectType};

    const S: &str = "<cerbo:///00000000-0000-4000-8000-000000000137>";

    /// A Turtle document about the page `S` from `lines` (predicate-object
    /// pairs, `;`-free), with `schema:` and `cerbo:` pre-declared.
    fn doc(lines: &[&str]) -> String {
        let mut out = String::from("@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .\n@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n");
        for line in lines {
            if line.starts_with('_') || line.starts_with('<') {
                out.push_str(&format!("{line} .\n"));
            } else {
                out.push_str(&format!("{S} {line} .\n"));
            }
        }
        out
    }

    fn keys(text: &str) -> BTreeSet<String> {
        statements(text, "test").unwrap().into_iter().map(|s| s.key).collect()
    }

    const BASE: &[&str] = &[
        "rdf:type schema:NoteDigitalDocument",
        "schema:name \"Trip\"",
        "schema:dateCreated \"2026-12-01T10:00:00Z\"^^xsd:dateTime",
        "schema:dateModified \"2026-12-01T10:00:00Z\"^^xsd:dateTime",
        "cerbo:slug \"trip\"",
        "schema:keywords \"travel\"",
    ];

    /// `BASE` with `drop` (by predicate prefix of the line) removed and `add`
    /// added.
    fn edit(drop: &[&str], add: &[&str]) -> Vec<&'static str> {
        let mut lines: Vec<&'static str> =
            BASE.iter().copied().filter(|l| !drop.iter().any(|d| l.starts_with(d))).collect();
        for line in add {
            lines.push(Box::leak(line.to_string().into_boxed_str()));
        }
        lines
    }

    struct Case {
        name: &'static str,
        base: Option<Vec<&'static str>>,
        ours: Vec<&'static str>,
        theirs: Vec<&'static str>,
        expect: Vec<&'static str>,
        /// (predicate IRI, kind, ours values, theirs values).
        conflicts: Vec<(&'static str, ConflictKind, Vec<&'static str>, Vec<&'static str>)>,
    }

    fn cases() -> Vec<Case> {
        let later = "schema:dateModified \"2026-12-05T12:00:00Z\"^^xsd:dateTime";
        let earlier = "schema:dateModified \"2026-12-04T09:00:00Z\"^^xsd:dateTime";
        vec![
            Case {
                name: "both sides edited the page: the later dateModified, no conflict",
                base: Some(BASE.to_vec()),
                ours: edit(&["schema:dateModified"], &[earlier]),
                theirs: edit(&["schema:dateModified"], &[later]),
                expect: edit(&["schema:dateModified"], &[later]),
                conflicts: vec![],
            },
            Case {
                name: "dateModified compares instants, not text",
                base: Some(BASE.to_vec()),
                ours: edit(&["schema:dateModified"], &["schema:dateModified \"2026-12-05T10:00:00+02:00\"^^xsd:dateTime"]),
                theirs: edit(&["schema:dateModified"], &["schema:dateModified \"2026-12-05T09:30:00Z\"^^xsd:dateTime"]),
                expect: edit(&["schema:dateModified"], &["schema:dateModified \"2026-12-05T09:30:00Z\"^^xsd:dateTime"]),
                conflicts: vec![],
            },
            Case {
                name: "one side added a type, the other changed the title: both",
                base: Some(BASE.to_vec()),
                ours: edit(&[], &["rdf:type schema:Event"]),
                theirs: edit(&["schema:name"], &["schema:name \"Berlin trip\""]),
                expect: edit(&["schema:name"], &["schema:name \"Berlin trip\"", "rdf:type schema:Event"]),
                conflicts: vec![],
            },
            Case {
                name: "renamed differently on both sides: a title conflict, ours kept meanwhile",
                base: Some(BASE.to_vec()),
                ours: edit(&["schema:name"], &["schema:name \"Berlin\""]),
                theirs: edit(&["schema:name"], &["schema:name \"Paris\""]),
                expect: edit(&["schema:name"], &["schema:name \"Berlin\""]),
                conflicts: vec![("https://schema.org/name", ConflictKind::Title, vec!["Berlin"], vec!["Paris"])],
            },
            Case {
                name: "renamed the same way on both sides: no conflict",
                base: Some(BASE.to_vec()),
                ours: edit(&["schema:name"], &["schema:name \"Berlin\""]),
                theirs: edit(&["schema:name"], &["schema:name \"Berlin\""]),
                expect: edit(&["schema:name"], &["schema:name \"Berlin\""]),
                conflicts: vec![],
            },
            Case {
                name: "another single-valued property changed differently: a property conflict",
                base: Some(BASE.to_vec()),
                ours: edit(&["cerbo:slug"], &["cerbo:slug \"berlin\""]),
                theirs: edit(&["cerbo:slug"], &["cerbo:slug \"paris\""]),
                expect: edit(&["cerbo:slug"], &["cerbo:slug \"berlin\""]),
                conflicts: vec![("cerbo://system/ontology/slug", ConflictKind::Property, vec!["berlin"], vec!["paris"])],
            },
            Case {
                name: "a single-valued property changed on one side, removed on the other: a conflict",
                base: Some(BASE.to_vec()),
                ours: edit(&["cerbo:slug"], &[]),
                theirs: edit(&["cerbo:slug"], &["cerbo:slug \"paris\""]),
                expect: edit(&["cerbo:slug"], &[]),
                conflicts: vec![("cerbo://system/ontology/slug", ConflictKind::Property, vec![], vec!["paris"])],
            },
            Case {
                name: "object class changed on one side only: taken",
                base: Some(BASE.to_vec()),
                ours: BASE.to_vec(),
                theirs: edit(&["rdf:type schema:NoteDigitalDocument"], &["rdf:type schema:ItemList"]),
                expect: edit(&["rdf:type schema:NoteDigitalDocument"], &["rdf:type schema:ItemList"]),
                conflicts: vec![],
            },
            Case {
                name: "object class changed differently: a property conflict on rdf:type",
                base: Some(BASE.to_vec()),
                ours: edit(&["rdf:type schema:NoteDigitalDocument"], &["rdf:type schema:WebPage"]),
                theirs: edit(&["rdf:type schema:NoteDigitalDocument"], &["rdf:type schema:ItemList"]),
                expect: edit(&["rdf:type schema:NoteDigitalDocument"], &["rdf:type schema:WebPage"]),
                conflicts: vec![(
                    "http://www.w3.org/1999/02/22-rdf-syntax-ns#type",
                    ConflictKind::Property,
                    vec!["https://schema.org/WebPage"],
                    vec!["https://schema.org/ItemList"],
                )],
            },
            Case {
                name: "user types are multi-valued: both kept",
                base: Some(BASE.to_vec()),
                ours: edit(&[], &["rdf:type schema:Event"]),
                theirs: edit(&[], &["rdf:type schema:Recipe"]),
                expect: edit(&[], &["rdf:type schema:Event", "rdf:type schema:Recipe"]),
                conflicts: vec![],
            },
            Case {
                name: "a triple removed on one side is removed",
                base: Some(BASE.to_vec()),
                ours: edit(&["schema:keywords"], &[]),
                theirs: edit(&["schema:dateModified"], &[later]),
                expect: edit(&["schema:keywords", "schema:dateModified"], &[later]),
                conflicts: vec![],
            },
            Case {
                name: "unknown predicates are a union, never a conflict",
                base: Some(BASE.to_vec()),
                ours: edit(&["schema:keywords"], &["schema:keywords \"berlin\""]),
                theirs: edit(&[], &["schema:keywords \"germany\""]),
                expect: edit(&["schema:keywords"], &["schema:keywords \"berlin\"", "schema:keywords \"germany\""]),
                conflicts: vec![],
            },
            Case {
                name: "the same triple added on both sides is there once",
                base: Some(BASE.to_vec()),
                ours: edit(&[], &["schema:about <https://example.org/berlin>"]),
                theirs: edit(&[], &["schema:about <https://example.org/berlin>"]),
                expect: edit(&[], &["schema:about <https://example.org/berlin>"]),
                conflicts: vec![],
            },
            Case {
                name: "a file new on both sides: union, single-valued differences conflict",
                base: None,
                ours: vec!["schema:name \"A\"", "schema:keywords \"x\""],
                theirs: vec!["schema:name \"B\"", "schema:keywords \"y\""],
                expect: vec!["schema:name \"A\"", "schema:keywords \"x\"", "schema:keywords \"y\""],
                conflicts: vec![("https://schema.org/name", ConflictKind::Title, vec!["A"], vec!["B"])],
            },
            Case {
                name: "annotations added on both sides: both, compared by content not by label",
                base: Some(vec!["schema:mentions _:m0", "_:m0 schema:name \"Ada\"", "_:m0 cerbo:position \"1:1\""]),
                ours: vec![
                    "schema:mentions _:m0",
                    "_:m0 schema:name \"Ada\"",
                    "_:m0 cerbo:position \"1:1\"",
                    "schema:mentions _:m1",
                    "_:m1 schema:name \"Berlin\"",
                    "_:m1 cerbo:position \"2:1\"",
                ],
                theirs: vec![
                    "schema:mentions _:x",
                    "_:x schema:name \"Paris\"",
                    "_:x cerbo:position \"3:1\"",
                    "schema:mentions _:m0",
                    "_:m0 schema:name \"Ada\"",
                    "_:m0 cerbo:position \"1:1\"",
                ],
                expect: vec![
                    "schema:mentions _:a",
                    "_:a schema:name \"Ada\"",
                    "_:a cerbo:position \"1:1\"",
                    "schema:mentions _:b",
                    "_:b schema:name \"Berlin\"",
                    "_:b cerbo:position \"2:1\"",
                    "schema:mentions _:c",
                    "_:c schema:name \"Paris\"",
                    "_:c cerbo:position \"3:1\"",
                ],
                conflicts: vec![],
            },
            Case {
                name: "an annotation removed on one side is removed, with all said about it",
                base: Some(vec!["schema:mentions _:m0", "_:m0 schema:name \"Ada\"", "schema:mentions _:m1", "_:m1 schema:name \"Bob\""]),
                ours: vec!["schema:mentions _:m0", "_:m0 schema:name \"Ada\""],
                theirs: vec!["schema:mentions _:q", "_:q schema:name \"Bob\"", "schema:mentions _:r", "_:r schema:name \"Ada\""],
                expect: vec!["schema:mentions _:z", "_:z schema:name \"Ada\""],
                conflicts: vec![],
            },
            Case {
                name: "a blank node nothing points at is compared as a whole",
                base: Some(vec!["_:n schema:name \"loose\""]),
                ours: vec!["_:n schema:name \"loose\"", "_:o schema:name \"mine\""],
                theirs: vec![],
                expect: vec!["_:o schema:name \"mine\""],
                conflicts: vec![],
            },
        ]
    }

    #[test]
    fn table() {
        for case in cases() {
            let base = case.base.as_ref().map(|lines| doc(lines));
            let merged = ttl_merge(base.as_deref(), &doc(&case.ours), &doc(&case.theirs))
                .unwrap_or_else(|e| panic!("{}: {e}", case.name));
            assert_eq!(keys(&merged.text), keys(&doc(&case.expect)), "{}:\n{}", case.name, merged.text);
            let got: Vec<(String, ConflictKind, Vec<String>, Vec<String>)> = merged
                .conflicts
                .iter()
                .map(|c| (c.predicate.clone(), c.kind, c.ours.clone(), c.theirs.clone()))
                .collect();
            let want: Vec<(String, ConflictKind, Vec<String>, Vec<String>)> = case
                .conflicts
                .iter()
                .map(|(p, k, o, t)| {
                    (p.to_string(), *k, o.iter().map(|s| s.to_string()).collect(), t.iter().map(|s| s.to_string()).collect())
                })
                .collect();
            assert_eq!(got, want, "{}", case.name);
            assert_eq!(merged.is_clean(), case.conflicts.is_empty(), "{}", case.name);
            for conflict in &merged.conflicts {
                assert_eq!(conflict.subject, "cerbo:///00000000-0000-4000-8000-000000000137", "{}", case.name);
            }
            // The result is Cerbo's own serialisation: it reads back unchanged.
            assert_eq!(merged.text, rdf::serialize(&rdf::parse(&merged.text).unwrap()), "{}", case.name);
        }
    }

    fn meta(title: &str, modified: &str) -> ObjectMeta {
        ObjectMeta {
            object_type: ObjectType::Product,
            title: title.into(),
            created: "2026-12-01T10:00:00Z".into(),
            modified: modified.into(),
            original_url: None,
            mime_type: None,
            slug: Some("trip".into()),
            virtual_path: None,
        }
    }

    const UUID: &str = "00000000-0000-4000-8000-000000000137";

    #[test]
    fn a_change_on_one_side_only_gives_that_side_byte_for_byte() {
        let base = meta("Trip", "2026-12-01T10:00:00Z").to_turtle(UUID);
        let ours = meta("Berlin trip", "2026-12-05T10:00:00Z").to_turtle(UUID);
        assert_eq!(ttl_merge(Some(&base), &ours, &base).unwrap().text, ours);
        assert_eq!(ttl_merge(Some(&base), &base, &ours).unwrap().text, ours);
        assert_eq!(ttl_merge(Some(&base), &ours, &ours).unwrap().text, ours);
    }

    #[test]
    fn a_title_changed_remotely_keeps_its_place_in_the_file() {
        let base = meta("Trip", "2026-12-01T10:00:00Z").to_turtle(UUID);
        let ours = meta("Trip", "2026-12-04T10:00:00Z").to_turtle(UUID);
        let theirs = meta("Berlin trip", "2026-12-05T10:00:00Z").to_turtle(UUID);
        let merged = ttl_merge(Some(&base), &ours, &theirs).unwrap();
        assert!(merged.is_clean(), "{:?}", merged.conflicts);
        // As Cerbo's meta writer would write the merged fields.
        assert_eq!(merged.text, theirs);
    }

    #[test]
    fn annotation_files_merge_into_the_writer_s_labels() {
        let ours = doc(&["schema:mentions _:m0", "_:m0 schema:name \"Ada\"", "_:m0 cerbo:position \"1:1\""]);
        let theirs = doc(&["schema:mentions _:q", "_:q schema:name \"Bob\"", "_:q cerbo:position \"2:1\""]);
        let merged = ttl_merge(None, &ours, &theirs).unwrap();
        assert!(merged.text.contains("_:m0") && merged.text.contains("_:m1"), "{}", merged.text);
        assert!(!merged.text.contains("_:q"), "{}", merged.text);
    }

    #[test]
    fn invalid_turtle_is_an_error_naming_the_side() {
        let err = ttl_merge(None, "this is not turtle", &doc(&[])).unwrap_err();
        assert!(err.contains("local version"), "{err}");
        let err = ttl_merge(Some("<a> <b"), &doc(&[]), &doc(&[])).unwrap_err();
        assert!(err.contains("common ancestor"), "{err}");
    }
}
