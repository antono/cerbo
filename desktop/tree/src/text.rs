//! What the sidebar and the trash say, apart from the widgets.

use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_services::local::TrashEntry;
use cerbo_ui::Viewer;
use std::collections::HashSet;

/// The type of an object for the person: an attachment is named by what shows it.
pub fn type_label(object_type: ObjectType, file: Option<&str>) -> &'static str {
    match (object_type, file.and_then(Viewer::of_file)) {
        (ObjectType::Attachment, Some(Viewer::Image)) => "Image",
        (ObjectType::Attachment, Some(Viewer::Pdf)) => "PDF",
        _ => object_type.info().label,
    }
}

/// [`type_label`] in Header Capitalization, for the title of a dialog.
pub fn type_heading(object: &ObjectEntry) -> String {
    let label = type_label(object.object_type, Some(object.file.as_deref().unwrap_or(&object.title)));
    label.split(' ').map(capitalized).collect::<Vec<_>>().join(" ")
}

fn capitalized(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |c| c.to_uppercase().chain(letters).collect())
}

/// What a screen reader says for a row: the type only when it is not a note.
pub fn spoken(title: &str, object_type: ObjectType) -> String {
    match object_type {
        ObjectType::Note => title.to_owned(),
        _ => format!("{title}, {}", type_label(object_type, Some(title))),
    }
}

/// A title inside a sentence.
pub fn quoted(title: &str) -> String {
    format!("“{title}”")
}

// ── Trash ───────────────────────────────────────────────────────────────────

pub fn trash_count(count: usize) -> String {
    match count {
        0 => "Trash is empty".into(),
        1 => "Trash: 1 object".into(),
        n => format!("Trash: {n} objects"),
    }
}

pub fn empty_trash(count: usize, git_backed: bool) -> String {
    let objects = if count == 1 { "1 object".into() } else { format!("{count} objects") };
    let history = if git_backed { " Versions already committed stay in the vault’s history." } else { "" };
    format!("{objects} will be removed from the trash for good. This cannot be undone from Cerbo.{history}")
}

/// Why something was not restored, with the object's title in place of its uuid.
pub fn not_restored(reason: &str, uuid: &str, title: &str) -> String {
    let title = if title.trim().is_empty() { "The object".into() } else { quoted(title) };
    let named = if uuid.is_empty() { reason.to_owned() } else { reason.replace(uuid, &title) };
    capitalized(&named)
}

/// The type an entry of the trash had, from the name the trash gives it.
pub fn trashed_type(kind: &str) -> Option<ObjectType> {
    Some(match kind {
        "page" => ObjectType::Note,
        "attachment" => ObjectType::Attachment,
        "view" => ObjectType::View,
        "ontology" => ObjectType::Ontology,
        "database" => ObjectType::Database,
        "memory" => ObjectType::Memory,
        "canvas" => ObjectType::Canvas,
        _ => return None,
    })
}

/// The entries that offer Restore: the newest of each object, as restoring
/// brings that one back. The list is newest first.
pub fn restorable(entries: &[TrashEntry]) -> HashSet<&str> {
    let mut seen = HashSet::new();
    entries.iter().filter(|e| seen.insert(e.uuid.as_str())).map(|e| e.entry.as_str()).collect()
}

/// When an entry was deleted, in Unix seconds; `None` when the stamp
/// (`20261223T101500.123456Z`) does not read.
pub fn deleted_at(stamp: &str) -> Option<i64> {
    let digits = |from: usize, to: usize| stamp.get(from..to)?.parse::<i32>().ok();
    if stamp.get(8..9) != Some("T") || !stamp.ends_with('Z') {
        return None;
    }
    let (year, month, day) = (digits(0, 4)?, digits(4, 6)?, digits(6, 8)?);
    let (hour, minute, second) = (digits(9, 11)?, digits(11, 13)?, digits(13, 15)?);
    let time = gtk::glib::DateTime::from_utc(year, month, day, hour, minute, second.into()).ok()?;
    Some(time.to_unix())
}

/// How long ago, in words; a date after a week.
pub fn when(then: i64, now: i64) -> String {
    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    match (now - then).max(0) {
        s if s < MINUTE => "just now".into(),
        s if s < HOUR => format!("{} min ago", s / MINUTE),
        s if s < DAY => format!("{} h ago", s / HOUR),
        s if s < 2 * DAY => "yesterday".into(),
        s if s < 7 * DAY => format!("{} days ago", s / DAY),
        _ => gtk::glib::DateTime::from_unix_utc(then)
            .and_then(|t| t.format("%Y-%m-%d"))
            .map_or_else(|_| "long ago".into(), String::from),
    }
}

// ── Views ───────────────────────────────────────────────────────────────────

/// What is wrong with a view that cannot be read, in words for the person; the
/// reason itself is in the details.
pub fn view_problem(reason: &str) -> &'static str {
    if reason.starts_with("cannot parse") {
        "Its file has a mistake. Correct it in a text editor."
    } else {
        "Its file could not be read."
    }
}

/// The reason a query of a view failed, from the note of its row.
pub fn query_problem(note: &str) -> Option<String> {
    note.strip_prefix("error:").map(|reason| capitalized(reason.trim_start()))
}

// ── Temporary objects ───────────────────────────────────────────────────────

/// "Temporary note", "Temporary database", "Temporary canvas".
pub fn temporary_heading(object_type: ObjectType) -> String {
    format!("Temporary {}", type_label(object_type, None).to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(uuid: &str, stamp: &str) -> TrashEntry {
        TrashEntry {
            uuid: uuid.into(),
            kind: "page".into(),
            title: "T".into(),
            deleted: stamp.into(),
            entry: format!("{stamp}-{uuid}"),
        }
    }

    #[test]
    fn a_row_says_its_type_unless_it_is_a_note() {
        assert_eq!(spoken("Trip", ObjectType::Note), "Trip");
        assert_eq!(spoken("Trip rule", ObjectType::Memory), "Trip rule, Agent memory");
        assert_eq!(spoken("map.png", ObjectType::Attachment), "map.png, Image");
        assert_eq!(spoken("paper.PDF", ObjectType::Attachment), "paper.PDF, PDF");
        assert_eq!(spoken("data.zip", ObjectType::Attachment), "data.zip, Attachment");
    }

    #[test]
    fn counts_the_trash_in_words() {
        assert_eq!(trash_count(0), "Trash is empty");
        assert_eq!(trash_count(1), "Trash: 1 object");
        assert_eq!(trash_count(137), "Trash: 137 objects");
    }

    #[test]
    fn says_what_emptying_does() {
        assert_eq!(
            empty_trash(1, false),
            "1 object will be removed from the trash for good. This cannot be undone from Cerbo."
        );
        assert!(empty_trash(137, true).starts_with("137 objects"));
        assert!(empty_trash(137, true).ends_with("stay in the vault’s history."));
    }

    #[test]
    fn an_object_that_does_not_come_back_is_named_by_its_title() {
        let reason = "137-a already exists in the vault; nothing was restored";
        assert_eq!(not_restored(reason, "137-a", "Trip"), "“Trip” already exists in the vault; nothing was restored");
        assert!(not_restored(reason, "137-a", " ").starts_with("The object already exists"));
        assert_eq!(not_restored("no space left", "", ""), "No space left");
    }

    #[test]
    fn a_broken_view_or_query_is_told_in_words() {
        assert!(view_problem("cannot parse /x/view.toml: TOML parse error").contains("mistake"));
        assert_eq!(view_problem("cannot read /x/view.toml: gone"), "Its file could not be read.");
        assert_eq!(query_problem("error: unknown word").as_deref(), Some("Unknown word"));
        assert_eq!(query_problem("137 of 140"), None);
    }

    #[test]
    fn reads_the_time_of_a_deletion() {
        assert_eq!(deleted_at("20261223T101500.123456Z"), Some(1_798_020_900));
        assert_eq!(deleted_at("20261223T101500Z"), Some(1_798_020_900));
        for bad in ["nonsense", "", "20261223T101500", "20261323T101500Z", "2026é223T101500Z"] {
            assert_eq!(deleted_at(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_the_newest_copy_of_an_object_is_restorable() {
        let entries = [
            entry("a", "20261223T100000.000000Z"),
            entry("b", "20261222T100000.000000Z"),
            entry("a", "20261221T100000.000000Z"),
        ];
        let expected: HashSet<&str> = ["20261223T100000.000000Z-a", "20261222T100000.000000Z-b"].into();
        assert_eq!(restorable(&entries), expected);
    }

    #[test]
    fn tells_how_long_ago() {
        let now = 1_798_020_900;
        for (ago, text) in [
            (-5, "just now"),
            (59, "just now"),
            (60, "1 min ago"),
            (137 * 60, "2 h ago"),
            (25 * 3600, "yesterday"),
            (3 * 86_400, "3 days ago"),
        ] {
            assert_eq!(when(now - ago, now), text);
        }
        assert_eq!(when(137 * 86_400, (137 + 30) * 86_400), "1970-05-18");
    }

    #[test]
    fn every_kind_in_the_trash_has_a_type() {
        assert_eq!(trashed_type("page"), Some(ObjectType::Note));
        assert_eq!(trashed_type("canvas"), Some(ObjectType::Canvas));
        assert_eq!(trashed_type("view"), Some(ObjectType::View));
        assert_eq!(trashed_type("unknown"), None);
    }

    #[test]
    fn names_a_temporary_object() {
        assert_eq!(temporary_heading(ObjectType::Note), "Temporary note");
        assert_eq!(temporary_heading(ObjectType::Canvas), "Temporary canvas");
    }
}
