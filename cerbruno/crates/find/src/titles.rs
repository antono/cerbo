//! Finding objects by their titles.

use std::cmp::Reverse;
use std::collections::HashMap;

use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::search_history::Ranked;

/// How many hits are listed.
pub const LIMIT: usize = 15;

/// Letter case and the dots of ё do not matter.
pub fn fold(text: &str) -> String {
    text.to_lowercase().replace('ё', "е")
}

/// Whether a word ends here: anything that is neither letter nor digit.
pub fn breaks(c: char) -> bool {
    !c.is_alphanumeric()
}

/// How well a title matches; lower is better. Both texts are folded.
fn tier(title: &str, query: &str) -> Option<u8> {
    if title == query {
        return Some(0);
    }
    if title.starts_with(query) {
        return Some(1);
    }
    let mut found = None;
    for (at, _) in title.match_indices(query) {
        if title[..at].ends_with(breaks) {
            return Some(2);
        }
        found = Some(3);
    }
    found
}

/// Whether the object is a page of its own. A memory has a text as well, but
/// comes with the other objects.
pub fn is_page(entry: &ObjectEntry) -> bool {
    entry.has_page && entry.object_type != ObjectType::Memory
}

/// What a hit that is not a note is, as people call it.
pub fn kind(entry: &ObjectEntry) -> &'static str {
    match entry.object_type {
        ObjectType::Note => "",
        ObjectType::Attachment => {
            let file = entry.file.as_deref().unwrap_or(&entry.title);
            let end = file.rsplit_once('.').map(|(_, end)| end.to_lowercase());
            match end.as_deref() {
                Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "svg" | "bmp" | "ico") => {
                    "Image"
                }
                Some("pdf") => "PDF",
                _ => "File",
            }
        }
        other => other.label(),
    }
}

/// The best objects for `query`. Without one, those of the history come first,
/// in its order, then pages, both in the order of `objects`.
pub fn find<'a>(
    query: &str,
    objects: impl Iterator<Item = &'a ObjectEntry>,
    history: &[Ranked],
) -> Vec<&'a ObjectEntry> {
    let query = fold(query.trim());
    let mut hits: Vec<_> = objects.collect();
    if query.is_empty() {
        let places: HashMap<_, _> = history.iter().zip(0..).map(|(r, i)| (&r.uuid, i)).collect();
        hits.sort_by_key(|e| {
            let place = places.get(&e.uuid).copied().unwrap_or(usize::MAX);
            (place, Reverse(is_page(e)))
        });
    } else {
        let ranks: HashMap<_, _> = history.iter().map(|r| (&r.uuid, r.rank)).collect();
        let fits = |e: &'a ObjectEntry| {
            let title = fold(&e.title);
            let tier = tier(&title, &query)?;
            let rank = ranks.get(&e.uuid).copied().unwrap_or(0);
            Some(((tier, Reverse(rank), Reverse(is_page(e)), title), e))
        };
        let mut fitting: Vec<_> = hits.into_iter().filter_map(fits).collect();
        fitting.sort_by(|(a, _), (b, _)| a.cmp(b));
        hits = fitting.into_iter().map(|(_, e)| e).collect();
    }
    hits.truncate(LIMIT);
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str, object_type: ObjectType) -> ObjectEntry {
        ObjectEntry {
            uuid: title.to_owned(),
            title: title.to_owned(),
            object_type,
            virtual_path: None,
            has_page: matches!(object_type, ObjectType::Note | ObjectType::Memory),
            file: None,
        }
    }

    fn titles(query: &str, all: &[ObjectEntry], opened: &[&str]) -> Vec<String> {
        let ranked = |(uuid, times): (&&str, u32)| Ranked {
            uuid: (*uuid).to_owned(),
            rank: 100 / times,
            last: 137,
        };
        let history: Vec<_> = opened.iter().zip(1..).map(ranked).collect();
        let hits = find(query, all.iter(), &history);
        hits.into_iter().map(|e| e.title.clone()).collect()
    }

    #[test]
    fn a_match_at_a_better_place_comes_first() {
        let all = ["unplanned", "A plan", "Plan B", "plan", "Trip-plan"];
        let all = all.map(|t| entry(t, ObjectType::Note));
        let found = titles("Plan", &all, &[]);
        assert_eq!(
            found,
            ["plan", "Plan B", "A plan", "Trip-plan", "unplanned"]
        );
        assert_eq!(tier("implant plan", "plan"), Some(2), "not only the first");
        assert_eq!(tier("planet", "moon"), None);
    }

    #[test]
    fn the_history_and_then_pages_break_a_tie() {
        let all = [
            entry("Plan a", ObjectType::Database),
            entry("Plan b", ObjectType::Note),
            entry("Plan c", ObjectType::Note),
            entry("Plan d", ObjectType::Canvas),
        ];
        let found = titles("plan", &all, &["Plan d", "Plan c"]);
        assert_eq!(found, ["Plan d", "Plan c", "Plan b", "Plan a"]);
        let found = titles("", &all, &["Plan d"]);
        assert_eq!(found, ["Plan d", "Plan b", "Plan c", "Plan a"]);
    }

    #[test]
    fn a_file_is_named_by_its_ending() {
        let file = |name: &str| ObjectEntry {
            file: Some(name.to_owned()),
            ..entry("Scan", ObjectType::Attachment)
        };
        assert_eq!(kind(&file("scan.PNG")), "Image");
        assert_eq!(kind(&file("scan.pdf")), "PDF");
        assert_eq!(kind(&file("scan")), "File");
        assert_eq!(kind(&entry("Rule", ObjectType::Memory)), "Agent memory");
        assert_eq!(kind(&entry("Page", ObjectType::Note)), "");
    }
}
