//! Times and counts in words.

use chrono::{DateTime, Utc};

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Seconds since 1970.
pub fn now() -> i64 {
    Utc::now().timestamp()
}

/// `1 change`, `137 changes`
pub fn count(n: usize, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

pub fn new_commits(n: usize) -> String {
    count(n, "new commit", "new commits")
}

fn within_a_day(seconds: i64) -> Option<String> {
    match seconds.max(0) {
        s if s < MINUTE => Some("just now".into()),
        s if s < HOUR => Some(format!("{} min ago", s / MINUTE)),
        s if s < DAY => Some(format!("{} h ago", s / HOUR)),
        _ => None,
    }
}

/// When git last looked at the remote; `at` is a time as the daemon writes it.
pub fn fetched(at: Option<&str>, now: i64) -> String {
    let Some(at) = at.and_then(|at| DateTime::parse_from_rfc3339(at).ok()) else {
        return "never".into();
    };
    let seconds = now - at.timestamp();
    within_a_day(seconds).unwrap_or_else(|| match seconds / DAY {
        1 => "1 day ago".into(),
        days => format!("{days} days ago"),
    })
}

/// When a commit was made.
pub fn when(time: i64, now: i64) -> String {
    let seconds = now - time;
    within_a_day(seconds).unwrap_or_else(|| match seconds / DAY {
        1 => "yesterday".into(),
        days if days < 7 => format!("{days} days ago"),
        _ => DateTime::from_timestamp(time, 0)
            .map(|at| at.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
    })
}

/// The first characters of a commit, as git shows it.
pub fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

/// Why a remote did not answer, without the words of HTTP.
pub fn of_server(why: &str) -> &str {
    if why.contains("http status code: 404") {
        "There is no repository at this address, or you may not see it."
    } else {
        why
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_repository_is_said_in_words() {
        let said = of_server("unexpected http status code: 404");
        assert!(said.starts_with("There is no repository"), "{said}");
        assert_eq!(of_server("no route to host"), "no route to host");
    }

    const NOW: i64 = 1_798_600_000;

    #[test]
    fn the_age_of_a_fetch() {
        let ago = |seconds: i64| {
            let at = DateTime::from_timestamp(NOW - seconds, 0).unwrap();
            fetched(Some(&at.to_rfc3339()), NOW)
        };
        assert_eq!(fetched(None, NOW), "never");
        assert_eq!(fetched(Some("137"), NOW), "never");
        assert_eq!(ago(-5), "just now");
        assert_eq!(ago(59), "just now");
        assert_eq!(ago(5 * MINUTE), "5 min ago");
        assert_eq!(ago(3 * HOUR), "3 h ago");
        assert_eq!(ago(DAY), "1 day ago");
        assert_eq!(ago(137 * DAY), "137 days ago");
    }

    #[test]
    fn the_age_of_a_commit() {
        let ago = |seconds: i64| when(NOW - seconds, NOW);
        assert_eq!(ago(0), "just now");
        assert_eq!(ago(2 * MINUTE), "2 min ago");
        assert_eq!(ago(23 * HOUR), "23 h ago");
        assert_eq!(ago(DAY), "yesterday");
        assert_eq!(ago(6 * DAY), "6 days ago");
        assert_eq!(ago(NOW), "1970-01-01");
    }
}
