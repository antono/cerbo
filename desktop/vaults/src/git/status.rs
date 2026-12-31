//! The words of the git status: the indicator, and the line in Commit & Sync.

use cerbo_services::daemon::GitStatus;
use chrono::{DateTime, Utc};

/// Uncommitted changes, one per changed object or vault file. Other files in
/// the repository do not count.
pub fn change_count(status: &GitStatus) -> usize {
    status.objects.len() + status.files.len()
}

/// "5 min ago"; "never" without a fetch.
pub fn fetched_ago(last_fetch: Option<&str>, now: DateTime<Utc>) -> String {
    let Some(at) = last_fetch.and_then(|t| DateTime::parse_from_rfc3339(t).ok()) else { return "never".into() };
    let seconds = (now - at.with_timezone(&Utc)).num_seconds().max(0);
    match (seconds / 60, seconds / 3600, seconds / 86400) {
        (0, _, _) => "just now".into(),
        (minutes, 0, _) => format!("{minutes} min ago"),
        (_, hours, 0) => format!("{hours} h ago"),
        (_, _, 1) => "1 day ago".into(),
        (_, _, days) => format!("{days} days ago"),
    }
}

/// `n` when there is something to say about it.
fn some(count: Option<usize>) -> Option<usize> {
    count.filter(|n| *n > 0)
}

/// Neither side is known: the branch was never pushed.
fn unpublished(status: &GitStatus) -> bool {
    status.ahead.is_none() && status.behind.is_none()
}

#[derive(Debug, PartialEq, Eq)]
pub struct Indicator {
    pub count: usize,
    pub ahead: Option<String>,
    pub behind: Option<String>,
    /// Something to push or pull.
    pub pending: bool,
    /// Every part in words: the tooltip and the accessible name.
    pub words: String,
}

pub fn indicator(status: &GitStatus, now: DateTime<Utc>) -> Indicator {
    let count = change_count(status);
    let (ahead, behind) = (some(status.ahead), some(status.behind));
    let mut words = vec![match count {
        0 => "Git: no changes to commit".to_owned(),
        1 => "Git: 1 change to commit".into(),
        n => format!("Git: {n} changes to commit"),
    }];
    words.extend(status.branch.as_ref().map(|b| format!("on {b}")));
    if status.has_remote {
        if unpublished(status) {
            words.push("not on the remote yet".into());
        } else if ahead.is_none() && behind.is_none() {
            words.push("up to date with the remote".into());
        }
        words.extend(ahead.map(|n| format!("{n} to push")));
        words.extend(behind.map(|n| format!("{n} to pull")));
        words.push(format!("last fetch {}", fetched_ago(status.last_fetch.as_deref(), now)));
    } else {
        words.push("no remote".into());
    }
    Indicator {
        count,
        ahead: ahead.map(|n| format!("↑{n}")),
        behind: behind.map(|n| format!("↓{n}")),
        pending: status.has_remote && (ahead.is_some() || behind.is_some() || unpublished(status)),
        words: words.join(", "),
    }
}

/// What the Commit & Sync dialog can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    CommitSync,
    Commit,
    Sync,
    Nothing,
}

pub fn mode(has_remote: bool, changes: bool) -> Mode {
    match (changes, has_remote) {
        (true, true) => Mode::CommitSync,
        (true, false) => Mode::Commit,
        (false, true) => Mode::Sync,
        (false, false) => Mode::Nothing,
    }
}

/// "main · ↑2 ↓3 · fetched 5 min ago".
pub fn status_line(status: &GitStatus, now: DateTime<Utc>) -> String {
    let mut parts = vec![status.branch.clone().unwrap_or_else(|| "detached HEAD".into())];
    if status.has_remote {
        let arrows: Vec<_> =
            [some(status.ahead).map(|n| format!("↑{n}")), some(status.behind).map(|n| format!("↓{n}"))]
                .into_iter()
                .flatten()
                .collect();
        parts.push(match arrows.is_empty() {
            true if unpublished(status) => "not on the remote yet".into(),
            true => "up to date".into(),
            false => arrows.join(" "),
        });
        parts.push(format!("fetched {}", fetched_ago(status.last_fetch.as_deref(), now)));
    } else {
        parts.push("no remote".into());
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_services::daemon::{FileChange, ObjectChange};

    fn now() -> DateTime<Utc> {
        "2026-12-06T12:00:00Z".parse().unwrap()
    }

    fn status() -> GitStatus {
        GitStatus {
            branch: Some("main".into()),
            clean: true,
            has_remote: true,
            ahead: Some(0),
            behind: Some(0),
            last_fetch: Some("2026-12-06T11:55:00Z".into()),
            ..Default::default()
        }
    }

    fn changed(objects: usize) -> Vec<ObjectChange> {
        vec![ObjectChange::default(); objects]
    }

    #[test]
    fn objects_and_vault_files_count_and_other_files_do_not() {
        let file = |path: &str| FileChange { path: path.into(), ..Default::default() };
        let s = GitStatus {
            objects: changed(2),
            files: vec![file("cerbo.toml")],
            other_files: vec![file("notes.txt")],
            ..status()
        };
        assert_eq!(change_count(&s), 3);
        assert!(indicator(&s, now()).words.starts_with("Git: 3 changes to commit"));
    }

    #[test]
    fn the_last_fetch_is_told_in_words() {
        let ago = |t: &str| fetched_ago(Some(t), now());
        assert_eq!(fetched_ago(None, now()), "never");
        assert_eq!(ago("not a time"), "never");
        assert_eq!(ago("2026-12-06T11:59:30Z"), "just now");
        assert_eq!(ago("2026-12-06T12:01:00Z"), "just now", "a clock that runs ahead");
        assert_eq!(ago("2026-12-06T11:55:00Z"), "5 min ago");
        assert_eq!(ago("2026-12-06T09:00:00Z"), "3 h ago");
        assert_eq!(ago("2026-12-05T11:00:00Z"), "1 day ago");
        assert_eq!(ago("2026-07-22T12:00:00Z"), "137 days ago");
    }

    #[test]
    fn the_indicator_shows_changes_and_both_directions() {
        let view = indicator(&GitStatus { objects: changed(1), ahead: Some(2), behind: Some(3), ..status() }, now());
        assert_eq!((view.count, view.ahead.as_deref(), view.behind.as_deref()), (1, Some("↑2"), Some("↓3")));
        assert!(view.pending);
        assert_eq!(view.words, "Git: 1 change to commit, on main, 2 to push, 3 to pull, last fetch 5 min ago");
    }

    #[test]
    fn an_offline_vault_keeps_the_time_of_its_last_fetch() {
        let view = indicator(&GitStatus { last_fetch: Some("2026-12-06T09:00:00Z".into()), ..status() }, now());
        assert!(!view.pending);
        assert_eq!(view.words, "Git: no changes to commit, on main, up to date with the remote, last fetch 3 h ago");
    }

    #[test]
    fn without_a_remote_or_before_the_first_push_the_words_say_so() {
        let alone = GitStatus { has_remote: false, ahead: None, behind: None, last_fetch: None, ..status() };
        let view = indicator(&alone, now());
        assert_eq!((view.ahead, view.behind, view.pending), (None, None, false));
        assert_eq!(view.words, "Git: no changes to commit, on main, no remote");
        let new = indicator(&GitStatus { has_remote: true, ..alone }, now());
        assert!(new.pending);
        assert!(new.words.contains("not on the remote yet"));
    }

    #[test]
    fn the_dialog_does_what_there_is_to_do() {
        assert_eq!(mode(true, true), Mode::CommitSync);
        assert_eq!(mode(false, true), Mode::Commit);
        assert_eq!(mode(true, false), Mode::Sync);
        assert_eq!(mode(false, false), Mode::Nothing);
    }

    #[test]
    fn the_status_line_says_where_the_branch_stands() {
        let line = |s| status_line(&s, now());
        assert_eq!(line(GitStatus { ahead: Some(2), behind: Some(3), ..status() }), "main · ↑2 ↓3 · fetched 5 min ago");
        assert_eq!(line(GitStatus { behind: Some(3), ..status() }), "main · ↓3 · fetched 5 min ago");
        assert_eq!(line(status()), "main · up to date · fetched 5 min ago");
        assert_eq!(line(GitStatus { has_remote: false, ..status() }), "main · no remote");
        assert_eq!(line(GitStatus { branch: None, has_remote: false, ..status() }), "detached HEAD · no remote");
        assert_eq!(
            line(GitStatus { ahead: None, behind: None, last_fetch: None, ..status() }),
            "main · not on the remote yet · fetched never"
        );
    }
}
