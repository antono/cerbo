//! What the ontology viewer shows of a vocabulary: the class tree, a card, and
//! the nodes and edges of the schema.

use cerbo_core::ontology::OntologyData;
use cerbo_core::vocabulary::VocabTerm;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The pages annotated with each class, by the class's IRI.
pub type Usage = BTreeMap<String, Vec<String>>;

/// Past this many classes the tree starts closed and the schema shows only
/// what is around one class.
pub const LARGE: usize = 150;

const XSD: &str = "http://www.w3.org/2001/XMLSchema#";
const LITERAL: &str = "http://www.w3.org/2000/01/rdf-schema#Literal";

/// A class in the tree. One with several parents has a node under each.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeNode {
    /// The IRIs from the root down, joined by `>`.
    pub key: String,
    pub iri: String,
    pub name: String,
    pub label: Option<String>,
    /// A parent the vocabulary does not declare: a group, not a class of it.
    pub external: bool,
    pub children: Vec<TreeNode>,
}

fn by_name(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase())
}

struct Hierarchy<'a> {
    children: HashMap<&'a str, Vec<&'a VocabTerm>>,
}

impl Hierarchy<'_> {
    fn node(&self, class: &VocabTerm, above: &str, seen: &mut Vec<String>) -> TreeNode {
        let key = if above.is_empty() { class.iri.clone() } else { format!("{above}>{}", class.iri) };
        seen.push(class.iri.clone());
        // A class that is already above ends the circle.
        let below = self.children.get(class.iri.as_str()).into_iter().flatten().filter(|c| !seen.contains(&c.iri));
        let below: Vec<&VocabTerm> = below.copied().collect();
        let children = below.into_iter().map(|c| self.node(c, &key, seen)).collect();
        seen.pop();
        TreeNode {
            key,
            iri: class.iri.clone(),
            name: class.name.clone(),
            label: class.label.clone(),
            external: false,
            children,
        }
    }
}

/// The declared roots, then a group for each parent that is not declared.
pub fn build_tree(data: &OntologyData) -> Vec<TreeNode> {
    let mut classes: Vec<&VocabTerm> = data.vocabulary.classes.iter().collect();
    classes.sort_by(|a, b| by_name(&a.name, &b.name));
    let declared: HashSet<&str> = classes.iter().map(|c| c.iri.as_str()).collect();
    let mut all = Hierarchy { children: HashMap::new() };
    let (mut roots, mut groups) = (Vec::new(), BTreeMap::<&str, Vec<&VocabTerm>>::new());
    for class in classes {
        let (inside, outside): (Vec<&str>, Vec<&str>) =
            class.parents.iter().map(String::as_str).filter(|p| *p != class.iri).partition(|p| declared.contains(p));
        for parent in &inside {
            all.children.entry(parent).or_default().push(class);
        }
        if inside.is_empty() && outside.is_empty() {
            roots.push(class);
        } else if inside.is_empty() {
            outside.into_iter().for_each(|parent| groups.entry(parent).or_default().push(class));
        }
    }
    let mut tree: Vec<TreeNode> = roots.into_iter().map(|c| all.node(c, "", &mut Vec::new())).collect();
    let named = |iri: &str| data.vocabulary.external.iter().find(|e| e.iri == iri).map_or(iri, |e| &e.name).to_owned();
    let mut outside: Vec<TreeNode> = groups
        .into_iter()
        .map(|(iri, members)| {
            let key = format!("ext:{iri}");
            let children = members.into_iter().map(|c| all.node(c, &key, &mut Vec::new())).collect();
            TreeNode { key, iri: iri.into(), name: named(iri), label: None, external: true, children }
        })
        .collect();
    outside.sort_by(|a, b| by_name(&a.name, &b.name));
    tree.append(&mut outside);
    tree
}

/// Whether the name or the label contains what is searched.
pub fn matches(name: &str, label: Option<&str>, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    name.to_lowercase().contains(&query) || label.is_some_and(|l| l.to_lowercase().contains(&query))
}

/// Only what matches, with everything above it.
pub fn filter_tree(roots: &[TreeNode], query: &str) -> Vec<TreeNode> {
    let keep = |node: &TreeNode| {
        let children = filter_tree(&node.children, query);
        let itself = !node.external && matches(&node.name, node.label.as_deref(), query);
        (itself || !children.is_empty()).then(|| TreeNode { children, ..node.clone() })
    };
    roots.iter().filter_map(keep).collect()
}

fn all_keys(roots: &[TreeNode], into: &mut BTreeSet<String>) {
    for node in roots {
        into.insert(node.key.clone());
        all_keys(&node.children, into);
    }
}

/// What is open at first: all of a small vocabulary, nothing of a large one.
pub fn open_at_first(roots: &[TreeNode], classes: usize) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    if classes <= LARGE {
        all_keys(roots, &mut keys);
    }
    keys
}

/// A row of the tree as it is shown.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeRow {
    pub key: String,
    pub iri: String,
    pub name: String,
    pub label: Option<String>,
    /// The names from the root down.
    pub path: String,
    pub external: bool,
    pub depth: usize,
    pub has_children: bool,
    pub open: bool,
}

/// The rows of the open nodes; of all nodes with `everything`.
pub fn visible_rows(roots: &[TreeNode], expanded: &BTreeSet<String>, everything: bool) -> Vec<TreeRow> {
    fn walk(nodes: &[TreeNode], above: &str, depth: usize, open: &dyn Fn(&str) -> bool, rows: &mut Vec<TreeRow>) {
        for node in nodes {
            let path = if above.is_empty() { node.name.clone() } else { format!("{above}>{}", node.name) };
            let has_children = !node.children.is_empty();
            let is_open = has_children && open(&node.key);
            rows.push(TreeRow {
                key: node.key.clone(),
                iri: node.iri.clone(),
                name: node.name.clone(),
                label: node.label.clone(),
                path: path.clone(),
                external: node.external,
                depth,
                has_children,
                open: is_open,
            });
            if is_open {
                walk(&node.children, &path, depth + 1, open, rows);
            }
        }
    }
    let mut rows = Vec::new();
    walk(roots, "", 0, &|key| everything || expanded.contains(key), &mut rows);
    rows
}

/// What to open so that the first row of a class is shown.
pub fn reveal_keys(roots: &[TreeNode], iri: &str) -> Vec<String> {
    fn find(nodes: &[TreeNode], iri: &str, above: &mut Vec<String>) -> bool {
        nodes.iter().any(|node| {
            if node.iri == iri && !node.external {
                return true;
            }
            above.push(node.key.clone());
            let found = find(&node.children, iri, above);
            if !found {
                above.pop();
            }
            found
        })
    }
    let mut above = Vec::new();
    find(roots, iri, &mut above);
    above
}

// ── The card ───────────────────────────────────────────────────────────────

/// A term as a card names it.
#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    pub iri: String,
    pub name: String,
    /// Not declared in this vocabulary.
    pub external: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Class,
    Property,
    External,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub kind: Kind,
    pub iri: String,
    pub name: String,
    pub label: Option<String>,
    pub comment: Option<String>,
    pub parents: Vec<Term>,
    pub children: Vec<Term>,
    /// The properties of a class, each with its range.
    pub properties: Vec<(Term, Vec<Term>)>,
    pub domain: Vec<Term>,
    pub range: Vec<Term>,
    /// The uuids of the pages annotated with the class.
    pub pages: Vec<String>,
}

/// The names of all terms a vocabulary speaks of.
struct Names<'a>(HashMap<&'a str, (&'a str, bool)>);

impl<'a> Names<'a> {
    fn of(data: &'a OntologyData) -> Self {
        let v = &data.vocabulary;
        let external = v.external.iter().map(|e| (e.iri.as_str(), (e.name.as_str(), true)));
        let own = v.classes.iter().chain(&v.properties).map(|t| (t.iri.as_str(), (t.name.as_str(), false)));
        Self(external.chain(own).collect())
    }

    fn term(&self, iri: &str) -> Term {
        let (name, external) = self.0.get(iri).copied().unwrap_or((iri, true));
        Term { iri: iri.into(), name: name.into(), external }
    }

    fn sorted<'b>(&self, iris: impl IntoIterator<Item = &'b String>) -> Vec<Term> {
        let mut terms: Vec<Term> = iris.into_iter().map(|iri| self.term(iri)).collect();
        terms.sort_by(|a, b| by_name(&a.name, &b.name));
        terms
    }
}

/// `None` for an IRI the vocabulary does not know.
pub fn card_of(data: &OntologyData, iri: &str, usage: &Usage) -> Option<Card> {
    let v = &data.vocabulary;
    let names = Names::of(data);
    let class = v.classes.iter().find(|c| c.iri == iri);
    let property = v.properties.iter().find(|p| p.iri == iri).filter(|_| class.is_none());
    let term = class.or(property);
    let name = match term {
        Some(term) => term.name.clone(),
        None => v.external.iter().find(|e| e.iri == iri)?.name.clone(),
    };
    let kind = match (class, property) {
        (Some(_), _) => Kind::Class,
        (None, Some(_)) => Kind::Property,
        (None, None) => Kind::External,
    };
    let below = if kind == Kind::Property { &v.properties } else { &v.classes };
    let children = names.sorted(below.iter().filter(|t| t.parents.iter().any(|p| p == iri)).map(|t| &t.iri));
    let mut properties: Vec<(Term, Vec<Term>)> = Vec::new();
    if kind != Kind::Property {
        let of_it = v.properties.iter().filter(|p| p.domain.iter().any(|d| d == iri));
        properties.extend(of_it.map(|p| (names.term(&p.iri), names.sorted(&p.range))));
        properties.sort_by(|a, b| by_name(&a.0.name, &b.0.name));
    }
    Some(Card {
        kind,
        iri: iri.into(),
        name,
        label: term.and_then(|t| t.label.clone()),
        comment: term.and_then(|t| t.comment.clone()),
        parents: names.sorted(term.into_iter().flat_map(|t| &t.parents)),
        children,
        properties,
        domain: names.sorted(property.into_iter().flat_map(|p| &p.domain)),
        range: names.sorted(property.into_iter().flat_map(|p| &p.range)),
        pages: usage.get(iri).cloned().unwrap_or_default(),
    })
}

/// A label that says more than the name does.
pub fn other_label<'a>(name: &str, label: Option<&'a str>) -> Option<&'a str> {
    let local = name.rsplit(':').next().unwrap_or(name);
    label.filter(|l| !l.is_empty() && *l != local)
}

/// `my:Recipe` is `Recipe` in the vocabulary with the prefix `my`.
pub fn short_name<'a>(name: &'a str, prefix: Option<&str>) -> &'a str {
    let own = prefix.filter(|p| !p.is_empty()).and_then(|p| name.strip_prefix(p)?.strip_prefix(':'));
    own.unwrap_or(name)
}

// ── The schema ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct SchemaNode {
    pub iri: String,
    /// The name with its prefix.
    pub name: String,
    pub label: String,
    pub external: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SchemaEdge {
    pub from: String,
    pub to: String,
    /// The property's short name; `None` from a class to its parent.
    pub property: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Schema {
    pub nodes: Vec<SchemaNode>,
    pub edges: Vec<SchemaEdge>,
}

fn schema_edges(data: &OntologyData) -> Vec<SchemaEdge> {
    let mut edges: Vec<SchemaEdge> = Vec::new();
    for class in &data.vocabulary.classes {
        let parents = class.parents.iter().filter(|p| **p != class.iri);
        edges.extend(parents.map(|p| SchemaEdge { from: class.iri.clone(), to: p.clone(), property: None }));
    }
    let drawn = |p: &&VocabTerm| !matches!(p.kind.as_deref(), Some("datatype" | "annotation"));
    for property in data.vocabulary.properties.iter().filter(drawn) {
        let name = short_name(&property.name, data.prefix.as_deref());
        for from in &property.domain {
            let to = property.range.iter().filter(|r| !r.starts_with(XSD) && *r != LITERAL);
            edges.extend(to.map(|to| SchemaEdge { from: from.clone(), to: to.clone(), property: Some(name.into()) }));
        }
    }
    edges
}

/// The class with the most edges, the first of several: where the schema of a
/// large vocabulary starts.
pub fn busiest_class(data: &OntologyData) -> Option<String> {
    let mut degree: HashMap<String, usize> = HashMap::new();
    for edge in schema_edges(data) {
        *degree.entry(edge.from).or_default() += 1;
        *degree.entry(edge.to).or_default() += 1;
    }
    let of = |class: &VocabTerm| degree.get(&class.iri).copied().unwrap_or(0);
    let most = data.vocabulary.classes.iter().map(of).max()?;
    data.vocabulary.classes.iter().find(|c| of(c) == most).map(|c| c.iri.clone())
}

/// All of it, or without `all` what is two steps around `focus` in a large one.
pub fn schema_of(data: &OntologyData, focus: Option<&str>, all: bool) -> Schema {
    let v = &data.vocabulary;
    let mut edges = schema_edges(data);
    let near: Option<HashSet<String>> = (!all && v.classes.len() > LARGE).then(|| {
        let known = |iri: &&str| v.classes.iter().any(|c| c.iri == *iri) || v.external.iter().any(|e| e.iri == *iri);
        let start = focus.filter(known).map(str::to_owned).or_else(|| busiest_class(data));
        let mut near: HashSet<String> = start.into_iter().collect();
        for _ in 0..2 {
            let ends = edges.iter().filter(|e| near.contains(&e.from) || near.contains(&e.to));
            let next: Vec<String> = ends.flat_map(|e| [e.from.clone(), e.to.clone()]).collect();
            near.extend(next);
        }
        near
    });
    let shown = |iri: &str| near.as_ref().is_none_or(|near| near.contains(iri));
    edges.retain(|e| shown(&e.from) && shown(&e.to));

    let names = Names::of(data);
    let mut seen = HashSet::new();
    let classes = v.classes.iter().map(|c| c.iri.as_str()).filter(|iri| shown(iri));
    let ends = edges.iter().flat_map(|e| [e.from.as_str(), e.to.as_str()]);
    let nodes = classes.chain(ends).filter(|iri| seen.insert(*iri)).map(|iri| {
        let term = names.term(iri);
        let label = short_name(&term.name, data.prefix.as_deref()).to_owned();
        SchemaNode { iri: term.iri, name: term.name, label, external: term.external }
    });
    let nodes = nodes.collect();
    Schema { nodes, edges }
}

/// What is wrong with the name of a new class. Empty is not wrong yet.
pub fn name_problem(name: &str) -> Option<&'static str> {
    let name = name.trim();
    let valid = name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    (!name.is_empty() && !valid).then_some("Use letters, digits, _ and -, starting with a letter.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::vocabulary::{ExternalTerm, Vocabulary};

    const NS: &str = "cerbo:///00000000-0000-4000-8000-000000000137#";
    const CREATIVE: &str = "https://schema.org/CreativeWork";

    fn my(name: &str) -> String {
        format!("{NS}{name}")
    }

    fn class(name: &str, parents: &[&str], label: Option<&str>) -> VocabTerm {
        let parents = parents.iter().map(|p| if p.contains(':') { (*p).to_owned() } else { my(p) }).collect();
        VocabTerm {
            iri: my(name),
            name: format!("my:{name}"),
            label: label.map(Into::into),
            comment: None,
            parents,
            kind: None,
            domain: Vec::new(),
            range: Vec::new(),
        }
    }

    fn property(name: &str, kind: &str, range: &str) -> VocabTerm {
        VocabTerm {
            kind: Some(kind.into()),
            domain: vec![my("Dish")],
            range: vec![range.into()],
            ..class(name, &[], None)
        }
    }

    fn with(classes: Vec<VocabTerm>, properties: Vec<VocabTerm>, external: &[(&str, &str)]) -> OntologyData {
        let external = external.iter().map(|(iri, name)| ExternalTerm { iri: (*iri).into(), name: (*name).into() });
        OntologyData {
            uuid: "00000000-0000-4000-8000-000000000137".into(),
            title: "Kitchen".into(),
            prefix: Some("my".into()),
            namespace: Some(NS.into()),
            source: None,
            vault_owned: true,
            warning: None,
            vocabulary: Vocabulary { classes, properties, external: external.collect(), ..Vocabulary::default() },
        }
    }

    fn kitchen() -> OntologyData {
        let decimal = format!("{XSD}decimal");
        with(
            vec![
                class("Dish", &[], Some("Dish")),
                class("Soup", &["Dish"], Some("Soup")),
                class("Stew", &["Dish", "Comfort"], None),
                class("Comfort", &[], None),
                class("Idea", &[CREATIVE], None),
                class("Food", &[], None),
            ],
            vec![property("ingredient", "object", &my("Food")), property("weight", "datatype", &decimal)],
            &[(CREATIVE, "schema:CreativeWork"), (decimal.as_str(), "xsd:decimal")],
        )
    }

    /// Each class under the one before.
    fn chain(count: usize) -> OntologyData {
        let above = |i: usize| i.checked_sub(1).map(|i| format!("C{i}"));
        let one = |i| class(&format!("C{i}"), &above(i).iter().map(String::as_str).collect::<Vec<_>>(), None);
        with((0..count).map(one).collect(), Vec::new(), &[])
    }

    fn drawn(roots: &[TreeNode]) -> Vec<String> {
        let rows = visible_rows(roots, &BTreeSet::new(), true);
        rows.iter().map(|r| format!("{}{}", "  ".repeat(r.depth), r.name)).collect()
    }

    fn named(terms: &[Term]) -> Vec<&str> {
        terms.iter().map(|t| t.name.as_str()).collect()
    }

    #[test]
    fn classes_nest_and_undeclared_parents_are_groups_at_the_end() {
        let roots = build_tree(&kitchen());
        let expected = [
            "my:Comfort",
            "  my:Stew",
            "my:Dish",
            "  my:Soup",
            "  my:Stew",
            "my:Food",
            "schema:CreativeWork",
            "  my:Idea",
        ];
        assert_eq!(drawn(&roots), expected);
        assert!(roots.last().unwrap().external);
        let rows = visible_rows(&roots, &BTreeSet::new(), true);
        assert_eq!((rows[1].path.as_str(), rows[4].path.as_str()), ("my:Comfort>my:Stew", "my:Dish>my:Stew"));
    }

    #[test]
    fn a_circle_of_subclasses_ends() {
        let circle = |a, b| with(vec![class("A", a, None), class("B", b, None), class("C", &[], None)], vec![], &[]);
        assert_eq!(drawn(&build_tree(&circle(&["B"], &["A"]))), ["my:C"]);
        assert_eq!(drawn(&build_tree(&circle(&["A"], &["A"]))), ["my:A", "  my:B", "my:C"]);
        let tree = build_tree(&circle(&["B", "C"], &["A"]));
        assert_eq!(drawn(&tree), ["my:C", "  my:A", "    my:B"]);
    }

    #[test]
    fn a_small_vocabulary_starts_open_and_a_large_one_closed() {
        let roots = build_tree(&kitchen());
        assert_eq!(visible_rows(&roots, &open_at_first(&roots, LARGE), false).len(), 8);
        assert_eq!(visible_rows(&roots, &open_at_first(&roots, LARGE + 1), false).len(), 4);
    }

    #[test]
    fn a_search_keeps_what_is_above_a_match() {
        let roots = build_tree(&kitchen());
        assert_eq!(drawn(&filter_tree(&roots, " SOU ")), ["my:Dish", "  my:Soup"]);
        assert!(filter_tree(&roots, "creative").is_empty());
        assert_eq!(filter_tree(&roots, ""), roots);
    }

    #[test]
    fn a_class_is_revealed_by_what_is_above_it() {
        let roots = build_tree(&kitchen());
        assert_eq!(reveal_keys(&roots, &my("Soup")), [my("Dish")]);
        assert_eq!(reveal_keys(&roots, &my("Idea")), [format!("ext:{CREATIVE}")]);
        assert!(reveal_keys(&roots, &my("Dish")).is_empty() && reveal_keys(&roots, "gone:x").is_empty());
    }

    #[test]
    fn a_class_has_a_card() {
        let usage = Usage::from([(my("Dish"), vec!["p1".to_owned()])]);
        let card = card_of(&kitchen(), &my("Dish"), &usage).unwrap();
        assert_eq!((card.kind, card.pages.as_slice()), (Kind::Class, ["p1".to_owned()].as_slice()));
        assert_eq!(named(&card.children), ["my:Soup", "my:Stew"]);
        let of_it: Vec<_> = card.properties.iter().map(|(p, range)| (p.name.as_str(), named(range))).collect();
        assert_eq!(of_it, [("my:ingredient", vec!["my:Food"]), ("my:weight", vec!["xsd:decimal"])]);
    }

    #[test]
    fn a_property_and_an_undeclared_term_have_cards_too() {
        let (data, none) = (kitchen(), Usage::new());
        let card = card_of(&data, &my("ingredient"), &none).unwrap();
        assert_eq!(
            (card.kind, named(&card.domain), named(&card.range)),
            (Kind::Property, vec!["my:Dish"], vec!["my:Food"])
        );
        let idea = card_of(&data, &my("Idea"), &none).unwrap();
        assert_eq!(idea.parents, [Term { iri: CREATIVE.into(), name: "schema:CreativeWork".into(), external: true }]);
        let outside = card_of(&data, CREATIVE, &none).unwrap();
        assert_eq!((outside.kind, named(&outside.children)), (Kind::External, vec!["my:Idea"]));
        assert_eq!(card_of(&data, "https://nowhere.org/X", &none), None);
    }

    #[test]
    fn names_are_short_where_they_can_be() {
        assert_eq!(short_name("my:Soup", Some("my")), "Soup");
        assert_eq!((short_name("mybe:Soup", Some("my")), short_name("my:Soup", None)), ("mybe:Soup", "my:Soup"));
        assert_eq!(other_label("my:Soup", Some("Soup")), None);
        assert_eq!(other_label("my:Soup", Some("Hot soup")), Some("Hot soup"));
    }

    #[test]
    fn the_schema_has_parents_and_properties_but_no_datatypes() {
        let schema = schema_of(&kitchen(), None, false);
        let edge = |from: &str, to: String, property: Option<&str>| {
            let edge = SchemaEdge { from: my(from), to, property: property.map(Into::into) };
            schema.edges.contains(&edge)
        };
        assert!(edge("Soup", my("Dish"), None));
        assert!(edge("Idea", CREATIVE.into(), None));
        assert!(edge("Dish", my("Food"), Some("ingredient")));
        assert!(schema.edges.iter().all(|e| e.property.as_deref() != Some("weight")));
        let of = |iri: &str| schema.nodes.iter().find(|n| n.iri == iri).unwrap();
        assert_eq!((of(CREATIVE).label.as_str(), of(CREATIVE).external), ("schema:CreativeWork", true));
        assert_eq!((of(&my("Soup")).label.as_str(), schema.nodes.len()), ("Soup", 7));
    }

    #[test]
    fn a_large_schema_shows_two_steps_around_a_class() {
        let large = chain(LARGE + 10);
        let shown = |focus: Option<&str>, all| {
            let mut labels: Vec<String> = schema_of(&large, focus, all).nodes.into_iter().map(|n| n.label).collect();
            labels.sort();
            labels
        };
        assert_eq!(shown(Some(&my("C50")), false), ["C48", "C49", "C50", "C51", "C52"]);
        assert_eq!(shown(Some(&my("C50")), true).len(), LARGE + 10);
        // C1 is the first of those with two edges.
        assert_eq!(busiest_class(&large), Some(my("C1")));
        assert_eq!(shown(None, false), ["C0", "C1", "C2", "C3"]);
    }

    #[test]
    fn the_name_of_a_new_class_is_checked() {
        assert!(["", "Stew", " Stew ", "a_b-137"].iter().all(|n| name_problem(n).is_none()));
        assert!(["1a", "_a", "two words", "a:b", "Ragoût"].iter().all(|n| name_problem(n).is_some()));
    }
}
