//! What the pickers offer for a query, and what a choice writes.

use super::trigger::Kind;
use std::collections::BTreeMap;

pub const LINKS: usize = 50;
pub const EMOJI: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub uuid: String,
    pub title: String,
    /// The label of its type: "Note".
    pub kind: String,
    /// The folder; empty at the top.
    pub path: String,
}

struct Entry {
    target: Target,
    title: String,
    /// Title, type and path in lower case. NUL keeps a match in one of them.
    key: String,
}

/// Everything a page can link to, by title. Build it once per change of the
/// lists.
#[derive(Default)]
pub struct LinkIndex(Vec<Entry>);

impl LinkIndex {
    pub fn new(targets: impl IntoIterator<Item = Target>) -> Self {
        let entry = |target: Target| {
            let title = target.title.to_lowercase();
            let key = format!("{title}\0{}\0{}", target.kind.to_lowercase(), target.path.to_lowercase());
            Entry { target, title, key }
        };
        let mut all: Vec<Entry> = targets.into_iter().map(entry).collect();
        all.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.target.title.cmp(&b.target.title)));
        Self(all)
    }

    /// What tells objects with one title apart: the whole path, or the uuid of
    /// one at the top.
    pub fn place(&self, uuid: &str) -> Option<String> {
        let target = &self.0.iter().find(|e| e.target.uuid == uuid)?.target;
        Some(if target.path.is_empty() { target.uuid.clone() } else { format!("{}/{}", target.path, target.title) })
    }

    /// Titles that begin with the query first, then what contains it.
    pub fn search(&self, query: &str) -> Vec<&Target> {
        let query = query.to_lowercase();
        let (mut starts, mut contains) = (Vec::new(), Vec::new());
        for e in &self.0 {
            if e.title.starts_with(&query) {
                starts.push(&e.target);
                if starts.len() == LINKS {
                    break;
                }
            } else if contains.len() < LINKS && e.key.contains(&query) {
                contains.push(&e.target);
            }
        }
        starts.extend(contains);
        starts.truncate(LINKS);
        starts
    }
}

/// Names that begin with the query, then those that contain it.
pub fn emoji(query: &str) -> Vec<(&'static str, &'static str)> {
    let query = query.to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let all = || emojis::iter().flat_map(|e| e.shortcodes().map(|name| (name, e.as_str())));
    let starts = all().filter(|(name, _)| name.starts_with(&query));
    let contains = all().filter(|(name, _)| !name.starts_with(&query) && name.contains(&query));
    starts.chain(contains).take(EMOJI).collect()
}

/// Prefixes with their namespace, in the same order.
pub fn prefixes<'a>(all: &'a BTreeMap<String, String>, query: &str) -> Vec<(&'a str, &'a str)> {
    let query = query.to_lowercase();
    let (starts, rest): (Vec<_>, Vec<_>) = all
        .iter()
        .map(|(prefix, namespace)| (prefix.as_str(), namespace.as_str()))
        .partition(|(prefix, _)| prefix.to_lowercase().starts_with(&query));
    starts.into_iter().chain(rest.into_iter().filter(|(p, _)| p.to_lowercase().contains(&query))).collect()
}

/// The text that replaces the trigger. `id` is a uuid, a shortcode or a prefix.
pub fn insertion(kind: Kind, id: &str, title: &str) -> String {
    match kind {
        Kind::Link => cerbo_ui::markdown_link(title, id, false),
        Kind::Address => format!("{})", cerbo_core::uri::local(id)),
        Kind::Emoji => format!(":{id}:"),
        Kind::Prefix => format!("{id}:"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(uuid: &str, title: &str, kind: &str, path: &str) -> Target {
        Target { uuid: uuid.into(), title: title.into(), kind: kind.into(), path: path.into() }
    }

    fn index() -> LinkIndex {
        LinkIndex::new([
            target("1", "Hamburg", "Note", ""),
            target("2", "Berlin", "Note", ""),
            target("3", "Uber trip", "Event", ""),
            target("4", "photo.png", "Attachment", ""),
            target("5", "Notes", "Note", "cities/hamburg"),
        ])
    }

    fn titles(query: &str) -> Vec<String> {
        index().search(query).into_iter().map(|t| t.title.clone()).collect()
    }

    #[test]
    fn nothing_typed_lists_all_by_title() {
        assert_eq!(titles(""), ["Berlin", "Hamburg", "Notes", "photo.png", "Uber trip"]);
        let index = LinkIndex::new(["beta", "Alpha", "alpha"].map(|t| target(t, t, "Note", "")));
        let order: Vec<_> = index.search("").into_iter().map(|t| t.uuid.as_str()).collect();
        assert_eq!(order, ["Alpha", "alpha", "beta"]);
    }

    #[test]
    fn title_type_and_path_match_and_titles_that_begin_so_come_first() {
        assert_eq!(titles("ber"), ["Berlin", "Uber trip"]);
        assert_eq!(titles("ATTACH"), ["photo.png"]);
        assert_eq!(titles("hamburg"), ["Hamburg", "Notes"]);
        assert!(titles("tripevent").is_empty(), "never across two fields");
    }

    #[test]
    fn a_place_tells_equal_titles_apart() {
        assert_eq!(index().place("5").as_deref(), Some("cities/hamburg/Notes"));
        assert_eq!(index().place("1").as_deref(), Some("1"), "the uuid of one at the top");
        assert_eq!(index().place("137"), None);
    }

    #[test]
    fn at_most_fifty() {
        let index = LinkIndex::new((0..137).map(|n| target(&n.to_string(), &format!("Item {n}"), "Note", "")));
        for query in ["", "item", "note"] {
            assert_eq!(index.search(query).len(), LINKS);
        }
    }

    #[test]
    fn a_choice_writes_markdown() {
        assert_eq!(insertion(Kind::Link, "u-137", "Berlin"), "[Berlin](cerbo:///u-137)");
        assert_eq!(insertion(Kind::Link, "u", "a [b]"), r"[a \[b\]](cerbo:///u)");
        assert_eq!(insertion(Kind::Address, "u-137", "Berlin"), "cerbo:///u-137)");
        assert_eq!(insertion(Kind::Emoji, "smile", ""), ":smile:");
        assert_eq!(insertion(Kind::Prefix, "schema", ""), "schema:");
    }

    #[test]
    fn emoji_names_that_begin_so_come_first() {
        let names: Vec<_> = emoji("smi").into_iter().map(|e| e.0).collect();
        let first_other = names.iter().position(|n| !n.starts_with("smi")).unwrap();
        assert!(names.contains(&"smile") && names.contains(&"sweat_smile"));
        assert!(names[first_other..].iter().all(|n| !n.starts_with("smi")));
        assert!(emoji("a").len() == EMOJI && emoji("").is_empty());
    }

    #[test]
    fn prefixes_by_what_was_typed() {
        let all = [("schema", "https://schema.org/"), ("foaf", "f"), ("dcterms", "x")];
        let all = all.map(|(a, b)| (a.to_string(), b.to_string())).into();
        let names = |q| prefixes(&all, q).into_iter().map(|p| p.0).collect::<Vec<_>>();
        assert_eq!(names(""), ["dcterms", "foaf", "schema"]);
        assert_eq!(names("sch"), ["schema"]);
        assert_eq!(names("a"), ["foaf", "schema"]);
        assert_eq!(prefixes(&all, "sch"), [("schema", "https://schema.org/")]);
    }
}
