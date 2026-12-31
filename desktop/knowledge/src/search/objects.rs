//! Finding objects by title. With text typed: how well the title matches, then
//! the history, then notes before other objects, then the title. With nothing
//! typed: the history, then the notes, then the rest.

use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::search_history::Ranked;
use cerbo_core::view::ViewMeta;
use cerbo_ui::{Viewer, icons};
use gtk::glib;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

pub const LIMIT: usize = 15;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub uuid: String,
    pub title: String,
    pub object_type: ObjectType,
    /// An attachment's file name.
    pub file: Option<String>,
}

impl Hit {
    fn is_note(&self) -> bool {
        self.object_type == ObjectType::Note
    }

    pub fn icon(&self) -> &'static str {
        icons::of_object(self.object_type, Some(self.file.as_deref().unwrap_or(&self.title)))
    }

    /// What it is, for anything but a note. An attachment is named by what
    /// shows it.
    pub fn type_name(&self) -> Option<&'static str> {
        match self.object_type {
            ObjectType::Note => None,
            ObjectType::Attachment => Some(match Viewer::of_file(self.file.as_deref().unwrap_or(&self.title)) {
                Some(Viewer::Image) => "Image",
                Some(Viewer::Pdf) => "PDF",
                _ => "File",
            }),
            other => Some(other.label()),
        }
    }
}

/// What is searched.
#[derive(Clone, Copy)]
pub struct Sources<'a> {
    pub objects: &'a [ObjectEntry],
    pub views: &'a [ViewMeta],
    /// Best first.
    pub history: &'a [Ranked],
}

/// How titles and queries are compared: lower case, `ё` read as `е`.
pub fn fold(text: &str) -> String {
    text.chars().flat_map(fold_char).collect()
}

pub fn fold_char(c: char) -> impl Iterator<Item = char> {
    c.to_lowercase().map(|c| if c == 'ё' { 'е' } else { c })
}

/// A space, punctuation or a symbol: a word starts after it. An accent of its
/// own (U+0300 and on) belongs to the letter before.
pub fn breaks_word(c: char) -> bool {
    !c.is_alphanumeric() && !('\u{300}'..='\u{36f}').contains(&c)
}

/// 0 the whole title, 1 its start, 2 the start of a word, 3 anywhere. Both
/// texts are folded.
fn tier(title: &str, query: &str) -> Option<u8> {
    if title == query {
        return Some(0);
    }
    if title.starts_with(query) {
        return Some(1);
    }
    let mut found = None;
    let mut from = 0;
    while let Some(at) = title[from..].find(query).map(|i| from + i) {
        if title[..at].chars().next_back().is_some_and(breaks_word) {
            return Some(2);
        }
        found = Some(3);
        from = at + title[at..].chars().next().map_or(1, char::len_utf8);
    }
    found
}

/// Every object once, notes as the vault lists them.
fn candidates(sources: Sources) -> Vec<Hit> {
    let mut seen = HashSet::new();
    let objects = sources.objects.iter().map(|o| Hit {
        uuid: o.uuid.clone(),
        title: o.title.clone(),
        object_type: o.object_type,
        file: o.file.clone(),
    });
    // "All notes" is no object of the vault.
    let views = sources.views.iter().filter(|v| !v.default).map(|v| Hit {
        uuid: v.uuid.clone(),
        title: v.title.clone(),
        object_type: ObjectType::View,
        file: None,
    });
    objects.chain(views).filter(|h| seen.insert(h.uuid.clone())).collect()
}

/// The order of the person's language, also where that sorts capitals first.
fn by_title(hit: &Hit) -> (glib::CollationKey, glib::CollationKey) {
    let key = |text: &str| glib::CollationKey::from(text);
    (key(&hit.title.to_lowercase()), key(&hit.title))
}

pub fn search(query: &str, sources: Sources, limit: usize) -> Vec<Hit> {
    let query = fold(query.trim());
    let all = candidates(sources);
    let mut found = if query.is_empty() {
        let (first, rest) = split_history(all, sources.history);
        let (notes, mut others): (Vec<_>, Vec<_>) = rest.into_iter().partition(Hit::is_note);
        others.sort_by_cached_key(by_title);
        first.into_iter().chain(notes).chain(others).collect()
    } else {
        let ranks: HashMap<&str, u32> = sources.history.iter().map(|r| (r.uuid.as_str(), r.rank)).collect();
        let mut found: Vec<(u8, Hit)> =
            all.into_iter().filter_map(|h| Some((tier(&fold(&h.title), &query)?, h))).collect();
        found.sort_by_cached_key(|(tier, h)| {
            (*tier, Reverse(ranks.get(h.uuid.as_str()).copied().unwrap_or(0)), !h.is_note(), by_title(h))
        });
        found.into_iter().map(|(_, h)| h).collect::<Vec<_>>()
    };
    found.truncate(limit);
    found
}

/// The notes of the history, for text search before anything is typed.
pub fn visited_notes(sources: Sources, limit: usize) -> Vec<Hit> {
    let notes = candidates(sources).into_iter().filter(Hit::is_note).collect();
    let mut first = split_history(notes, sources.history).0;
    first.truncate(limit);
    first
}

/// Those of the history, in its order, and the others.
fn split_history(all: Vec<Hit>, history: &[Ranked]) -> (Vec<Hit>, Vec<Hit>) {
    let place: HashMap<&str, usize> = history.iter().enumerate().map(|(i, r)| (r.uuid.as_str(), i)).collect();
    let (mut first, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|h| place.contains_key(h.uuid.as_str()));
    first.sort_by_key(|h| place[h.uuid.as_str()]);
    (first, rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(uuid: &str, title: &str, object_type: ObjectType) -> ObjectEntry {
        ObjectEntry {
            uuid: uuid.into(),
            title: title.into(),
            object_type,
            virtual_path: None,
            has_page: object_type == ObjectType::Note,
            file: None,
        }
    }

    fn view(uuid: &str, title: &str, default: bool) -> ViewMeta {
        ViewMeta { uuid: uuid.into(), title: title.into(), default }
    }

    fn history(entries: &[(&str, u32)]) -> Vec<Ranked> {
        entries.iter().map(|(uuid, rank)| Ranked { uuid: (*uuid).into(), rank: *rank, last: 137 }).collect()
    }

    fn vault() -> (Vec<ObjectEntry>, Vec<ViewMeta>) {
        let objects = vec![
            object("p2", "Reading list", ObjectType::Note),
            object("p1", "Index", ObjectType::Note),
            object("db", "Library", ObjectType::Database),
            object("img", "cover.png", ObjectType::Attachment),
            object("v1", "Reading view", ObjectType::View),
            object("mem", "Reading habits", ObjectType::Memory),
        ];
        (
            objects,
            vec![view("all", "All notes", true), view("v1", "Reading view", false), view("v2", "Projects", false)],
        )
    }

    fn uuids(query: &str, history: &[Ranked], limit: usize) -> Vec<String> {
        let (objects, views) = vault();
        search(query, Sources { objects: &objects, views: &views, history }, limit)
            .into_iter()
            .map(|h| h.uuid)
            .collect()
    }

    fn titles(query: &str, titles: &[&str], history: &[Ranked]) -> Vec<String> {
        let objects: Vec<_> =
            titles.iter().enumerate().map(|(i, t)| object(&format!("p{i}"), t, ObjectType::Note)).collect();
        let sources = Sources { objects: &objects, views: &[], history };
        search(query, sources, LIMIT).into_iter().map(|h| h.title).collect()
    }

    #[test]
    fn every_type_is_found_notes_first_the_rest_by_title() {
        assert_eq!(uuids("", &[], LIMIT), ["p2", "p1", "img", "db", "v2", "mem", "v1"]);
        assert_eq!(uuids("LIBR", &[], LIMIT), ["db"]);
        assert_eq!(uuids("cover", &[], LIMIT), ["img"]);
        assert_eq!(uuids(" projects ", &[], LIMIT), ["v2"]);
        assert_eq!(uuids("reading", &[], LIMIT), ["p2", "mem", "v1"]);
    }

    #[test]
    fn an_object_is_listed_once_and_the_default_view_never() {
        let all = uuids("", &[], LIMIT);
        assert_eq!(all.iter().filter(|u| *u == "v1").count(), 1);
        assert!(!all.contains(&"all".to_owned()));
    }

    #[test]
    fn the_limit_holds() {
        assert_eq!(uuids("", &[], 3).len(), 3);
        assert_eq!(uuids("i", &[], 2).len(), 2);
    }

    #[test]
    fn a_better_match_comes_first() {
        let all = ["My notes", "Denoted", "Notebook", "Note"];
        assert_eq!(titles("note", &all, &[]), ["Note", "Notebook", "My notes", "Denoted"]);
        assert_eq!(titles("trip", &["Atrip", "Berlin-trip"], &[]), ["Berlin-trip", "Atrip"]);
    }

    #[test]
    fn case_and_yo_do_not_matter() {
        assert_eq!(titles("елк", &["Ёлка", "Сосна"], &[]), ["Ёлка"]);
        assert_eq!(titles("ЁЛК", &["елка"], &[]), ["елка"]);
    }

    #[test]
    fn the_history_breaks_ties_but_never_beats_a_better_match() {
        assert_eq!(titles("berl", &["Berlin flat", "Berlin trip"], &history(&[("p1", 100)]))[0], "Berlin trip");
        assert_eq!(titles("berlin", &["Old berlin", "Berlin"], &history(&[("p0", 1000)])), ["Berlin", "Old berlin"]);
    }

    #[test]
    fn nothing_typed_lists_the_history_first_without_what_is_gone() {
        assert_eq!(
            uuids("", &history(&[("gone", 500), ("db", 300), ("p1", 100)]), LIMIT),
            ["db", "p1", "p2", "img", "v2", "mem", "v1"]
        );
    }

    #[test]
    fn text_search_starts_with_the_visited_notes_only() {
        let (objects, views) = vault();
        let history = history(&[("db", 300), ("p1", 100), ("mem", 50), ("p2", 10)]);
        let found = visited_notes(Sources { objects: &objects, views: &views, history: &history }, 137);
        assert_eq!(found.iter().map(|h| h.uuid.as_str()).collect::<Vec<_>>(), ["p1", "p2"]);
    }

    #[test]
    fn attachments_are_named_by_what_shows_them() {
        let of = |title: &str, file: Option<&str>| {
            let mut o = object("a", title, ObjectType::Attachment);
            o.file = file.map(Into::into);
            let hits = search("", Sources { objects: &[o], views: &[], history: &[] }, 1);
            (hits[0].type_name(), hits[0].icon())
        };
        assert_eq!(of("cover.JPG", None), (Some("Image"), icons::PICTURE));
        assert_eq!(of("Scan", Some("scan-137.pdf")), (Some("PDF"), icons::PDF));
        assert_eq!(of("notes.docx", None), (Some("File"), icons::ATTACHMENT));
    }
}
