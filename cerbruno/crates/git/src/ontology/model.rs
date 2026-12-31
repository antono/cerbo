//! What the ontology viewer shows, made from what the vocabulary declares:
//! the tree of classes, the search in it, and the card of a term.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

use cerbo_core::ontology::OntologyData;
use cerbo_core::vocabulary::VocabTerm;

/// A vocabulary with more classes starts with a closed tree.
const LARGE: usize = 150;

/// The pages annotated with each class.
pub type Usage = BTreeMap<String, Vec<String>>;

/// A place in the tree. A class with several parents has one under each.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// The IRIs from the root down, joined by `>`.
    pub key: String,
    pub iri: String,
    pub name: String,
    pub label: Option<String>,
    /// A parent the vocabulary does not declare. It holds its classes together
    /// and is none itself.
    pub external: bool,
    pub children: Vec<Node>,
}

fn by_name(a: &str, b: &str) -> Ordering {
    let folded = a.to_lowercase().cmp(&b.to_lowercase());
    folded.then_with(|| a.cmp(b))
}

/// The classes without a parent, then one group for each outside parent.
pub fn tree(data: &OntologyData) -> Vec<Node> {
    let vocabulary = &data.vocabulary;
    let declared: HashSet<&str> = vocabulary.classes.iter().map(|c| c.iri.as_str()).collect();
    let mut under = Under::new();
    let mut groups = Under::new();
    let mut roots = Vec::new();
    for class in &vocabulary.classes {
        let others = class.parents.iter().filter(|p| **p != class.iri);
        let (inside, outside): (Vec<_>, Vec<_>) =
            others.partition(|p| declared.contains(p.as_str()));
        for parent in &inside {
            under.entry(parent).or_default().push(class);
        }
        if !inside.is_empty() {
            continue;
        }
        if outside.is_empty() {
            roots.push(class);
        }
        for parent in outside {
            groups.entry(parent).or_default().push(class);
        }
    }
    let names = Names::new(data);
    let mut outside: Vec<Node> = groups
        .into_iter()
        .map(|(iri, classes)| {
            let key = format!("ext:{iri}");
            Node {
                children: nodes(classes, &key, &under, &[]),
                key,
                iri: iri.to_owned(),
                name: names.term(iri).name,
                label: None,
                external: true,
            }
        })
        .collect();
    outside.sort_by(|a, b| by_name(&a.name, &b.name));
    let mut tree = nodes(roots, "", &under, &[]);
    tree.extend(outside);
    tree
}

type Under<'a> = HashMap<&'a str, Vec<&'a VocabTerm>>;

/// `above` has the classes on the way here: a class is never below itself.
fn nodes(mut classes: Vec<&VocabTerm>, path: &str, under: &Under, above: &[&str]) -> Vec<Node> {
    classes.retain(|c| !above.contains(&c.iri.as_str()));
    classes.sort_by(|a, b| by_name(&a.name, &b.name));
    let node = |class: &VocabTerm| {
        let key = if path.is_empty() {
            class.iri.clone()
        } else {
            format!("{path}>{}", class.iri)
        };
        let mut above = above.to_vec();
        above.push(&class.iri);
        let below = under.get(class.iri.as_str()).cloned().unwrap_or_default();
        Node {
            children: nodes(below, &key, under, &above),
            key,
            iri: class.iri.clone(),
            name: class.name.clone(),
            label: class.label.clone(),
            external: false,
        }
    };
    classes.into_iter().map(node).collect()
}

pub fn matches(name: &str, label: Option<&str>, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    let has = |text: &str| text.to_lowercase().contains(&query);
    has(name) || label.is_some_and(has)
}

/// The classes that match, with what is above them.
pub fn found(tree: &[Node], query: &str) -> Vec<Node> {
    let keep = |node: &Node| {
        let children = found(&node.children, query);
        let itself = !node.external && matches(&node.name, node.label.as_deref(), query);
        (itself || !children.is_empty()).then(|| Node {
            children,
            ..node.clone()
        })
    };
    tree.iter().filter_map(keep).collect()
}

/// What is open at first: all of a small vocabulary.
pub fn first_open(tree: &[Node], classes: usize) -> HashSet<String> {
    fn add(nodes: &[Node], keys: &mut HashSet<String>) {
        for node in nodes {
            keys.insert(node.key.clone());
            add(&node.children, keys);
        }
    }
    let mut keys = HashSet::new();
    if classes <= LARGE {
        add(tree, &mut keys);
    }
    keys
}

/// The keys that must be open to see the first place of the class.
pub fn above(tree: &[Node], iri: &str) -> Option<Vec<String>> {
    tree.iter().find_map(|node| {
        if node.iri == iri && !node.external {
            return Some(Vec::new());
        }
        let mut keys = above(&node.children, iri)?;
        keys.push(node.key.clone());
        Some(keys)
    })
}

/// A line of the list below the search.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Classes,
    /// Says why there are none.
    NoClass(&'static str),
    Class(ClassLine),
    Properties(usize),
    Property {
        iri: String,
        name: String,
        label: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClassLine {
    pub key: String,
    pub iri: String,
    pub name: String,
    pub label: Option<String>,
    pub external: bool,
    pub depth: usize,
    /// `None` when nothing is below it.
    pub open: Option<bool>,
}

impl Line {
    pub fn key(&self) -> String {
        match self {
            Line::Classes => "classes".into(),
            Line::NoClass(_) => "no-class".into(),
            Line::Class(class) => format!("class-{}", class.key),
            Line::Properties(_) => "properties".into(),
            Line::Property { iri, .. } => format!("property-{iri}"),
        }
    }
}

/// Every line, with the tree open where `open` says, or all of it in a search.
pub fn lines(
    data: &OntologyData,
    tree: &[Node],
    query: &str,
    open: &HashSet<String>,
    with_properties: bool,
) -> Vec<Line> {
    let searching = !query.trim().is_empty();
    let mut lines = vec![Line::Classes];
    if searching {
        add_lines(&found(tree, query), 0, &|_| true, &mut lines);
    } else {
        add_lines(tree, 0, &|key| open.contains(key), &mut lines);
    }
    if lines.len() == 1 {
        lines.push(Line::NoClass(if searching {
            "No class matches."
        } else {
            "No classes."
        }));
    }
    let all = &data.vocabulary.properties;
    if all.is_empty() {
        return lines;
    }
    let shown = all
        .iter()
        .filter(|p| matches(&p.name, p.label.as_deref(), query));
    let shown: Vec<Line> = shown
        .map(|p| Line::Property {
            iri: p.iri.clone(),
            name: p.name.clone(),
            label: p.label.clone(),
        })
        .collect();
    lines.push(Line::Properties(shown.len()));
    if with_properties {
        lines.extend(shown);
    }
    lines
}

fn add_lines(nodes: &[Node], depth: usize, is_open: &dyn Fn(&str) -> bool, lines: &mut Vec<Line>) {
    for node in nodes {
        let open = (!node.children.is_empty()).then(|| is_open(&node.key));
        lines.push(Line::Class(ClassLine {
            key: node.key.clone(),
            iri: node.iri.clone(),
            name: node.name.clone(),
            label: node.label.clone(),
            external: node.external,
            depth,
            open,
        }));
        if open == Some(true) {
            add_lines(&node.children, depth + 1, is_open, lines);
        }
    }
}

/// The label of a term, unless it says no more than its name.
pub fn own_label<'a>(name: &str, label: Option<&'a str>) -> Option<&'a str> {
    label.filter(|l| Some(*l) != name.rsplit(':').next())
}

/// A term a card leads to.
#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    pub iri: String,
    pub name: String,
    pub external: bool,
}

struct Names<'a>(HashMap<&'a str, (&'a str, bool)>);

impl Names<'_> {
    fn new(data: &OntologyData) -> Names<'_> {
        let v = &data.vocabulary;
        let outside = v.external.iter();
        let outside = outside.map(|e| (e.iri.as_str(), (e.name.as_str(), true)));
        let own = v.classes.iter().chain(&v.properties);
        let own = own.map(|t| (t.iri.as_str(), (t.name.as_str(), false)));
        Names(outside.chain(own).collect())
    }

    fn term(&self, iri: &str) -> Term {
        let (name, external) = self.0.get(iri).copied().unwrap_or((iri, true));
        Term {
            iri: iri.to_owned(),
            name: name.to_owned(),
            external,
        }
    }

    fn sorted<'i>(&self, iris: impl IntoIterator<Item = &'i String>) -> Vec<Term> {
        let mut terms: Vec<Term> = iris.into_iter().map(|iri| self.term(iri)).collect();
        terms.sort_by(|a, b| by_name(&a.name, &b.name));
        terms
    }
}

/// The classes a new one can be below.
pub fn classes(data: &OntologyData) -> Vec<Term> {
    let names = Names::new(data);
    let classes = data.vocabulary.classes.iter();
    classes.map(|c| names.term(&c.iri)).collect()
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
    /// The properties of a class, with what they lead to.
    pub properties: Vec<(Term, Vec<Term>)>,
    /// Of a property.
    pub domain: Vec<Term>,
    pub range: Vec<Term>,
    pub pages: Vec<String>,
}

/// `None` when the vocabulary does not know the term.
pub fn card(data: &OntologyData, iri: &str, usage: &Usage) -> Option<Card> {
    let vocabulary = &data.vocabulary;
    let of = |terms: &'_ [VocabTerm]| terms.iter().position(|t| t.iri == iri);
    let class = of(&vocabulary.classes).map(|i| &vocabulary.classes[i]);
    let property = of(&vocabulary.properties).map(|i| &vocabulary.properties[i]);
    let names = Names::new(data);
    let (kind, term) = match (class, property) {
        (Some(class), _) => (Kind::Class, Some(class)),
        (None, Some(property)) => (Kind::Property, Some(property)),
        (None, None) if vocabulary.external.iter().any(|e| e.iri == iri) => (Kind::External, None),
        (None, None) => return None,
    };
    let is_property = kind == Kind::Property;
    let siblings = if is_property {
        &vocabulary.properties
    } else {
        &vocabulary.classes
    };
    let children = siblings
        .iter()
        .filter(|t| t.parents.iter().any(|p| p == iri));
    let mut properties = Vec::new();
    if !is_property {
        let own = vocabulary.properties.iter();
        let own = own.filter(|p| p.domain.iter().any(|d| d == iri));
        properties.extend(own.map(|p| {
            let range = p.range.iter().map(|r| names.term(r)).collect();
            (names.term(&p.iri), range)
        }));
        properties.sort_by(|a: &(Term, Vec<Term>), b| by_name(&a.0.name, &b.0.name));
    }
    let of_property = |iris: fn(&VocabTerm) -> &Vec<String>| {
        let property = term.filter(|_| is_property);
        property.map_or_else(Vec::new, |p| names.sorted(iris(p)))
    };
    Some(Card {
        kind,
        iri: iri.to_owned(),
        name: names.term(iri).name,
        label: term.and_then(|t| t.label.clone()),
        comment: term.and_then(|t| t.comment.clone()),
        parents: term.map_or_else(Vec::new, |t| names.sorted(&t.parents)),
        children: names.sorted(children.map(|c| &c.iri)),
        properties,
        domain: of_property(|p| &p.domain),
        range: of_property(|p| &p.range),
        pages: usage.get(iri).cloned().unwrap_or_default(),
    })
}

/// Why this cannot be the name of a type.
pub fn wrong_name(name: &str) -> Option<&'static str> {
    let name = name.trim();
    let fits = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if name.is_empty() {
        Some("name must not be empty")
    } else if !name.starts_with(|c: char| c.is_ascii_alphabetic()) || !name.chars().all(fits) {
        Some("use letters, digits, _ and -, starting with a letter")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use cerbo_core::vocabulary::{ExternalTerm, Vocabulary};

    use super::*;

    fn term(name: &str, parents: &[&str]) -> VocabTerm {
        VocabTerm {
            iri: name.to_owned(),
            name: name.to_owned(),
            label: None,
            comment: None,
            parents: parents.iter().map(|p| (*p).to_owned()).collect(),
            kind: None,
            domain: Vec::new(),
            range: Vec::new(),
        }
    }

    fn kitchen(classes: Vec<VocabTerm>) -> OntologyData {
        let mut ingredient = term("ingredient", &[]);
        ingredient.domain = vec!["Dish".into()];
        ingredient.range = vec!["Food".into()];
        OntologyData {
            uuid: "137".into(),
            title: "Kitchen".into(),
            prefix: None,
            namespace: None,
            source: None,
            vault_owned: true,
            warning: None,
            vocabulary: Vocabulary {
                classes,
                properties: vec![ingredient],
                external: vec![ExternalTerm {
                    iri: "https://schema.org/CreativeWork".into(),
                    name: "schema:CreativeWork".into(),
                }],
                ..Vocabulary::default()
            },
        }
    }

    fn dishes() -> OntologyData {
        kitchen(vec![
            term("Idea", &["https://schema.org/CreativeWork"]),
            term("Stew", &["Dish", "Comfort"]),
            term("Soup", &["Dish"]),
            term("Dish", &[]),
            term("Comfort", &[]),
            term("Food", &[]),
        ])
    }

    /// The names of the classes on screen, a dot for each level.
    fn shown(data: &OntologyData, query: &str, open: &HashSet<String>) -> Vec<String> {
        let lines = lines(data, &tree(data), query, open, true).into_iter();
        let class = |line| match line {
            Line::Class(c) => Some(format!("{}{}", ".".repeat(c.depth), c.name)),
            _ => None,
        };
        lines.filter_map(class).collect()
    }

    #[test]
    fn a_class_is_below_each_parent_and_outside_parents_come_last() {
        let data = dishes();
        let open = first_open(&tree(&data), 6);
        let all = [
            "Comfort",
            ".Stew",
            "Dish",
            ".Soup",
            ".Stew",
            "Food",
            "schema:CreativeWork",
            ".Idea",
        ];
        assert_eq!(shown(&data, "", &open), all);
        let closed = ["Comfort", "Dish", "Food", "schema:CreativeWork"];
        assert_eq!(shown(&data, "", &first_open(&tree(&data), 151)), closed);
    }

    #[test]
    fn a_circle_of_classes_ends() {
        let circle = kitchen(vec![
            term("A", &["B", "C"]),
            term("B", &["A"]),
            term("C", &[]),
        ]);
        let open = first_open(&tree(&circle), 3);
        assert_eq!(shown(&circle, "", &open), ["C", ".A", "..B"]);
        let own = kitchen(vec![term("A", &["A"])]);
        assert_eq!(shown(&own, "", &HashSet::new()), ["A"]);
    }

    #[test]
    fn a_search_keeps_what_is_above() {
        let data = dishes();
        let closed = HashSet::new();
        assert_eq!(
            shown(&data, " STEW ", &closed),
            ["Comfort", ".Stew", "Dish", ".Stew"]
        );
        // The outside parent is not searched for.
        assert_eq!(shown(&data, "schema", &closed), Vec::<String>::new());
        assert_eq!(
            shown(&data, "idea", &closed),
            ["schema:CreativeWork", ".Idea"]
        );
    }

    #[test]
    fn the_way_to_a_class_is_the_first_one() {
        let tree = tree(&dishes());
        assert_eq!(above(&tree, "Stew").unwrap(), ["Comfort"]);
        assert_eq!(above(&tree, "Dish").unwrap(), Vec::<String>::new());
        assert_eq!(above(&tree, "ingredient"), None);
    }

    #[test]
    fn a_card_has_what_is_around_a_term() {
        let data = dishes();
        let usage = Usage::from([("Dish".to_owned(), vec!["page".to_owned()])]);
        let names =
            |terms: &[Term]| -> Vec<String> { terms.iter().map(|t| t.name.clone()).collect() };
        let dish = card(&data, "Dish", &usage).unwrap();
        assert_eq!((dish.kind, dish.pages.len()), (Kind::Class, 1));
        assert_eq!(names(&dish.children), ["Soup", "Stew"]);
        assert_eq!(dish.properties[0].0.name, "ingredient");
        assert_eq!(names(&dish.properties[0].1), ["Food"]);
        let ingredient = card(&data, "ingredient", &usage).unwrap();
        assert_eq!(ingredient.kind, Kind::Property);
        assert_eq!(names(&ingredient.domain), ["Dish"]);
        let work = card(&data, "https://schema.org/CreativeWork", &usage).unwrap();
        assert_eq!(
            (work.kind, names(&work.children)),
            (Kind::External, vec!["Idea".to_owned()])
        );
        assert_eq!(card(&data, "Nothing", &usage), None);
    }

    #[test]
    fn a_name_starts_with_a_letter() {
        for good in ["Recipe", " a-b_1 "] {
            assert_eq!(wrong_name(good), None);
        }
        assert_eq!(wrong_name(" "), Some("name must not be empty"));
        for bad in ["1a", "a b", "é", "-a"] {
            assert!(wrong_name(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn a_label_like_the_name_is_not_repeated() {
        assert_eq!(own_label("my:Soup", Some("Soup")), None);
        assert_eq!(own_label("my:Soup", Some("A soup")), Some("A soup"));
    }
}
