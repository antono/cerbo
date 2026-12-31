//! The words of the vault history and the History tab, and which buttons a
//! changed object gets.

use cerbo_core::object::ObjectType;
use cerbo_services::daemon::{LogEntry, ObjectChange};
use chrono::{DateTime, Utc};

/// How many commits the vault history asks for at once, and at most.
pub const PAGE: usize = 50;
pub const MOST: usize = 1000;
/// How many commits the History tab shows.
pub const OF_OBJECT: usize = 200;

/// The type behind the kind the daemon's git calls name; `page` is a note.
pub fn kind_type(kind: &str) -> Option<ObjectType> {
    Some(match kind {
        "" | "page" => ObjectType::Note,
        "attachment" => ObjectType::Attachment,
        "view" => ObjectType::View,
        "ontology" => ObjectType::Ontology,
        "database" => ObjectType::Database,
        "memory" => ObjectType::Memory,
        "canvas" => ObjectType::Canvas,
        _ => return None,
    })
}

/// "Note", "Database"; a kind this version does not know as it is.
pub fn kind_label(kind: &str) -> String {
    kind_type(kind).map_or_else(|| kind.to_owned(), |t| t.label().to_owned())
}

/// "edited, renamed".
pub fn changes(object: &ObjectChange) -> String {
    if object.changes.is_empty() { "changed".into() } else { object.changes.join(", ") }
}

fn has(object: &ObjectChange, change: &str) -> bool {
    object.changes.iter().any(|c| c == change)
}

/// Whether a commit changed a text of the object that a diff can show.
pub fn can_preview(object: &ObjectChange) -> bool {
    kind_type(&object.kind).is_some_and(|t| t.diffable()) && (has(object, "created") || has(object, "edited"))
}

/// Whether the object's uncommitted change can be shown as a diff.
pub fn can_diff(object: &ObjectChange) -> bool {
    can_preview(object) && !has(object, "deleted")
}

/// A new object that is in the trash already has nothing to go back to.
pub fn can_discard(object: &ObjectChange) -> bool {
    !(has(object, "created") && has(object, "trashed"))
}

/// What discarding does, and the name of the button that does it.
pub fn discard_plan(object: &ObjectChange) -> (String, &'static str) {
    let what = kind_label(&object.kind).to_lowercase();
    if has(object, "created") {
        let text = format!(
            "This {what} was created after the last commit. It will be moved to the trash, where it can be restored."
        );
        (text, "Move to Trash")
    } else if has(object, "trashed") || has(object, "deleted") {
        let text = format!(
            "This {what} will come back as the last commit has it. Changes made to it since then will be lost. This \
             cannot be undone."
        );
        (text, "Bring Back")
    } else if has(object, "restored") {
        let text = format!(
            "The last commit has this {what} in the trash. It will be moved back there, and changes made to it since \
             then will be lost. This cannot be undone."
        );
        (text, "Discard Changes")
    } else {
        let text = format!(
            "The {what} will go back to the last commit. Its uncommitted changes will be lost. This cannot be undone."
        );
        (text, "Discard Changes")
    }
}

/// The limit after "Show More".
pub fn next_limit(limit: usize) -> usize {
    (limit + PAGE).min(MOST)
}

pub fn may_have_more(shown: usize, limit: usize) -> bool {
    shown >= limit && limit < MOST
}

/// How a commit is named in a sentence.
pub fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

const AGENTS: &str = "@agents.cerbo.invalid";

/// What this commit says about one object.
fn trailer<'a>(entry: &'a LogEntry, uuid: &str) -> Option<&'a ObjectChange> {
    entry.trailers.objects.iter().find(|o| o.uuid.eq_ignore_ascii_case(uuid))
}

/// The agents that changed the object, else those that share the commit.
fn agents(entry: &LogEntry, uuid: &str) -> Vec<String> {
    if let Some(own) = trailer(entry, uuid).filter(|o| !o.agents.is_empty()) {
        return own.agents.clone();
    }
    let name = |author: &String| {
        let mail = author.split_once('<').map_or(author.as_str(), |(_, m)| m);
        mail.split('@').next().filter(|n| !n.is_empty()).unwrap_or(author).to_owned()
    };
    entry.trailers.co_authors.iter().filter(|c| c.contains(AGENTS)).map(name).collect()
}

/// "Anna with agent claude". `uuid` is empty for a commit as a whole.
pub fn who(entry: &LogEntry, uuid: &str) -> String {
    if entry.email.ends_with(AGENTS) {
        return format!("agent {}", entry.author);
    }
    let agents: Vec<String> = agents(entry, uuid).into_iter().map(|a| format!("agent {a}")).collect();
    if agents.is_empty() { entry.author.clone() } else { format!("{} with {}", entry.author, agents.join(", ")) }
}

/// "Old → New" when the commit renamed the object.
pub fn rename(entry: &LogEntry, uuid: &str) -> Option<String> {
    let own = trailer(entry, uuid)?;
    own.previous_title.as_ref().map(|old| format!("{old} → {}", own.title))
}

/// When a commit was made: "3 h ago", "yesterday", a date after a week.
pub fn when(time: i64, now: DateTime<Utc>) -> String {
    let seconds = (now.timestamp() - time).max(0);
    match (seconds / 60, seconds / 3600, seconds / 86400) {
        (0, _, _) => "just now".into(),
        (minutes, 0, _) => format!("{minutes} min ago"),
        (_, hours, 0) => format!("{hours} h ago"),
        (_, _, 1) => "yesterday".into(),
        (_, _, days @ 2..=6) => format!("{days} days ago"),
        _ => DateTime::from_timestamp(time, 0).map(|t| t.format("%Y-%m-%d").to_string()).unwrap_or_default(),
    }
}

/// The heading of one file of a diff: the table's name, or the path.
pub fn file_heading(path: &str) -> &str {
    path.strip_prefix("tables/").and_then(|p| p.strip_suffix(".csv")).unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_services::daemon::Trailers;

    fn object(kind: &str, changes: &[&str]) -> ObjectChange {
        ObjectChange {
            uuid: "U".into(),
            kind: kind.into(),
            title: "T".into(),
            changes: changes.iter().map(|c| (*c).to_owned()).collect(),
            ..Default::default()
        }
    }

    fn entry() -> LogEntry {
        LogEntry {
            commit: "abc1234def".into(),
            author: "Anna".into(),
            email: "anna@example.com".into(),
            time: 0,
            date: String::new(),
            subject: "Edit T".into(),
            body: None,
            trailers: Trailers::default(),
            changes: vec![],
        }
    }

    #[test]
    fn kinds_and_changes_are_named() {
        assert_eq!(kind_label("page"), "Note");
        assert_eq!(kind_label("attachment"), "Attachment");
        assert_eq!(kind_label("sketch"), "sketch");
        assert_eq!(changes(&object("page", &["edited", "renamed"])), "edited, renamed");
        assert_eq!(changes(&object("page", &[])), "changed");
    }

    #[test]
    fn a_diff_is_offered_for_a_changed_text() {
        assert!(can_diff(&object("page", &["edited"])));
        assert!(can_diff(&object("database", &["created"])));
        assert!(!can_diff(&object("page", &["renamed"])));
        assert!(!can_diff(&object("page", &["edited", "deleted"])));
        assert!(!can_diff(&object("attachment", &["created"])));
        assert!(can_preview(&object("page", &["edited", "deleted"])), "a commit still has the text");
        assert!(!can_preview(&object("page", &["trashed"])));
    }

    #[test]
    fn discarding_is_offered_and_explained() {
        for changes in [&["edited"][..], &["created"], &["trashed"]] {
            assert!(can_discard(&object("page", changes)));
        }
        assert!(!can_discard(&object("page", &["created", "trashed"])));
        let plan = |kind, changes| discard_plan(&object(kind, changes));
        assert!(plan("page", &["edited"]).0.contains("uncommitted changes will be lost"));
        assert_eq!(plan("page", &["edited"]).1, "Discard Changes");
        assert!(plan("database", &["created"]).0.starts_with("This database was created after the last commit"));
        assert_eq!(plan("page", &["created"]).1, "Move to Trash");
        assert_eq!(plan("page", &["trashed"]).1, "Bring Back");
        assert!(plan("page", &["deleted"]).0.contains("come back"));
        assert!(plan("page", &["restored"]).0.contains("moved back there"));
    }

    #[test]
    fn more_commits_come_in_steps_up_to_a_limit() {
        assert_eq!((next_limit(50), next_limit(990)), (100, 1000));
        assert!(may_have_more(50, 50));
        assert!(!may_have_more(37, 50));
        assert!(!may_have_more(1000, 1000));
    }

    #[test]
    fn agents_are_named_beside_the_author() {
        assert_eq!(who(&entry(), "u"), "Anna");
        let mut e = entry();
        e.trailers.co_authors = vec!["Claude <claude@agents.cerbo.invalid>".into(), "Bo <bo@example.com>".into()];
        assert_eq!(who(&e, "u"), "Anna with agent claude");
        e.trailers.objects = vec![ObjectChange { agents: vec!["codex".into()], ..object("page", &["edited"]) }];
        assert_eq!(who(&e, "u"), "Anna with agent codex", "the object's own agents, whatever the case of its id");
        assert_eq!(who(&e, ""), "Anna with agent claude");
        e.email = "claude@agents.cerbo.invalid".into();
        e.author = "claude".into();
        assert_eq!(who(&e, "u"), "agent claude");
    }

    #[test]
    fn a_rename_shows_both_titles() {
        let mut e = entry();
        assert_eq!(rename(&e, "u"), None);
        e.trailers.objects = vec![ObjectChange { previous_title: Some("Old".into()), ..object("page", &["renamed"]) }];
        assert_eq!(rename(&e, "u").as_deref(), Some("Old → T"));
        assert_eq!(rename(&e, "other"), None);
    }

    #[test]
    fn the_time_of_a_commit_is_told_in_words() {
        let now: DateTime<Utc> = "2026-12-06T12:00:00Z".parse().unwrap();
        let ago = |seconds: i64| when(now.timestamp() - seconds, now);
        assert_eq!(ago(30), "just now");
        assert_eq!(ago(300), "5 min ago");
        assert_eq!(ago(3 * 3600), "3 h ago");
        assert_eq!(ago(30 * 3600), "yesterday");
        assert_eq!(ago(4 * 86400), "4 days ago");
        assert_eq!(ago(7 * 86400), "2026-11-29");
    }

    #[test]
    fn a_table_is_headed_by_its_name() {
        assert_eq!(file_heading("tables/Tasks.csv"), "Tasks");
        assert_eq!(file_heading("schema.toml"), "schema.toml");
        assert_eq!(short("abc1234def"), "abc1234");
        assert_eq!(short("abc"), "abc");
    }
}
