//! History in vault terms (`cerbo git log`, the agent tool `git_log`): each
//! commit with its subject, body and parsed `Cerbo-*` trailers, optionally
//! only the commits that changed one object.

use super::{GitError, VaultRepo};
use git2::Sort;

/// A parsed `Cerbo-Object` trailer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ObjectTrailer {
    pub kind: String,
    pub uuid: String,
    pub changes: Vec<String>,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_title: Option<String>,
    /// The agents in the `by` field.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<String>,
}

/// A parsed `Cerbo-File` trailer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FileTrailer {
    pub path: String,
    pub change: String,
}

/// A parsed `Cerbo-Resolved` trailer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ResolvedTrailer {
    pub uuid: String,
    pub kind: String,
    pub outcome: String,
    /// `user` or the agent's name.
    pub by: String,
}

/// The Cerbo trailers of a commit; all empty for a commit Cerbo did not make.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Trailers {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trigger: Option<String>,
    pub objects: Vec<ObjectTrailer>,
    pub files: Vec<FileTrailer>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub resolved: Vec<ResolvedTrailer>,
    /// `Co-authored-by` values, as written.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub co_authors: Vec<String>,
}

/// One commit of the vault's history.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LogEntry {
    pub commit: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    /// Author time, seconds since the Unix epoch.
    pub time: i64,
    /// Author time in UTC, RFC 3339 (`2026-12-05T10:00:00+00:00`).
    pub date: String,
    pub subject: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    pub trailers: Trailers,
}

/// Whether `line` reads as a git trailer (`Key: value`).
fn is_trailer_line(line: &str) -> bool {
    line.split_once(": ").is_some_and(|(key, _)| {
        !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    })
}

/// A commit message split into subject, body and trailer lines. The trailer
/// block is the last paragraph when every line of it is a trailer.
pub fn split_message(message: &str) -> (String, Option<String>, Vec<String>) {
    let mut lines = message.lines();
    let subject = lines.next().unwrap_or_default().trim_end().to_string();
    let rest: Vec<&str> = lines.collect();
    let mut paragraphs: Vec<Vec<&str>> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in rest {
        if line.trim().is_empty() {
            if !current.is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
        } else {
            current.push(line.trim_end());
        }
    }
    if !current.is_empty() {
        paragraphs.push(current);
    }
    let trailers = match paragraphs.last() {
        Some(last) if last.iter().all(|l| is_trailer_line(l)) => {
            paragraphs.pop().unwrap_or_default().into_iter().map(str::to_string).collect()
        }
        _ => Vec::new(),
    };
    let body = paragraphs.iter().map(|p| p.join("\n")).collect::<Vec<_>>().join("\n\n");
    (subject, (!body.is_empty()).then_some(body), trailers)
}

/// Read a double-quoted, backslash-escaped title from the start of `text`;
/// gives the title and the rest after the closing quote.
fn unquote(text: &str) -> Option<(String, &str)> {
    let mut chars = text.strip_prefix('"')?.char_indices();
    let mut out = String::new();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &text[i + 2..])),
            '\\' => match chars.next()?.1 {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// Parse a `Cerbo-Object` value:
/// `<kind> <uuid> <changes> "<title>"[ was "<old>"][ by <agent>[,<agent>…]]`.
pub fn parse_object_trailer(value: &str) -> Option<ObjectTrailer> {
    let mut parts = value.splitn(4, ' ');
    let kind = parts.next()?.to_string();
    let uuid = parts.next()?.to_string();
    let changes: Vec<String> = parts.next()?.split(',').filter(|c| !c.is_empty()).map(str::to_string).collect();
    let (title, mut rest) = unquote(parts.next()?)?;
    let mut previous_title = None;
    if let Some(after) = rest.strip_prefix(" was ") {
        let (old, after) = unquote(after)?;
        previous_title = Some(old);
        rest = after;
    }
    let agents = match rest.strip_prefix(" by ") {
        Some(list) => list.split(',').filter(|a| !a.is_empty()).map(str::to_string).collect(),
        None if rest.is_empty() => Vec::new(),
        None => return None,
    };
    Some(ObjectTrailer { kind, uuid, changes, title, previous_title, agents })
}

/// The Cerbo trailers among `lines`.
pub fn parse_trailers(lines: &[String]) -> Trailers {
    let mut out = Trailers::default();
    for line in lines {
        let Some((key, value)) = line.split_once(": ") else { continue };
        let value = value.trim();
        match key {
            "Cerbo-Format" => out.format = value.parse().ok(),
            "Cerbo-Trigger" => out.trigger = Some(value.to_string()),
            "Cerbo-Object" => out.objects.extend(parse_object_trailer(value)),
            "Cerbo-File" => {
                if let Some((path, change)) = value.rsplit_once(' ') {
                    out.files.push(FileTrailer { path: path.to_string(), change: change.to_string() });
                }
            }
            "Cerbo-Resolved" => {
                let parts: Vec<&str> = value.split(' ').collect();
                if let [uuid, kind, outcome, "by", by] = parts.as_slice() {
                    out.resolved.push(ResolvedTrailer {
                        uuid: uuid.to_string(),
                        kind: kind.to_string(),
                        outcome: outcome.to_string(),
                        by: by.to_string(),
                    });
                }
            }
            "Co-authored-by" => out.co_authors.push(value.to_string()),
            _ => {}
        }
    }
    out
}

/// `text` as a canonical object uuid (lowercase, hyphenated); `None` when it
/// is not a uuid.
pub fn canonical_uuid(text: &str) -> Option<String> {
    uuid::Uuid::parse_str(text.trim()).ok().map(|u| u.hyphenated().to_string())
}

impl VaultRepo {
    /// Up to `limit` commits reachable from HEAD, newest first. With
    /// `object`, only commits that changed that object: those whose
    /// `Cerbo-Object` or `Cerbo-Resolved` trailers name it and, for commits
    /// made outside Cerbo (no `Cerbo-Format` trailer), those whose diff
    /// against the first parent touches its folder. An empty history (no
    /// commit yet) is an empty list.
    pub fn log(&self, object: Option<&str>, limit: usize) -> Result<Vec<LogEntry>, GitError> {
        let repo = self.repository();
        let object = object.map(|o| o.trim().to_ascii_lowercase());
        let mut walk = repo.revwalk()?;
        walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)?;
        match repo.head() {
            Ok(_) => {}
            Err(e) if matches!(e.code(), git2::ErrorCode::UnbornBranch | git2::ErrorCode::NotFound) => {
                return Ok(Vec::new());
            }
            Err(e) => return Err(e.into()),
        }
        walk.push_head()?;
        let mut out = Vec::new();
        for oid in walk {
            if out.len() >= limit {
                break;
            }
            let commit = repo.find_commit(oid?)?;
            let message = String::from_utf8_lossy(commit.message_bytes()).into_owned();
            let (subject, body, trailer_lines) = split_message(&message);
            let trailers = parse_trailers(&trailer_lines);
            if let Some(uuid) = &object {
                let named = trailers.objects.iter().any(|o| o.uuid.eq_ignore_ascii_case(uuid))
                    || trailers.resolved.iter().any(|r| r.uuid.eq_ignore_ascii_case(uuid));
                if !named && (trailers.format.is_some() || !touches_object(repo, &commit, uuid)?) {
                    continue;
                }
            }
            let author = commit.author();
            out.push(LogEntry {
                commit: commit.id().to_string(),
                parents: commit.parent_ids().map(|p| p.to_string()).collect(),
                author: String::from_utf8_lossy(author.name_bytes()).into_owned(),
                email: String::from_utf8_lossy(author.email_bytes()).into_owned(),
                time: author.when().seconds(),
                date: chrono::DateTime::from_timestamp(author.when().seconds(), 0)
                    .map(|d| d.to_rfc3339())
                    .unwrap_or_default(),
                subject,
                body,
                trailers,
            });
        }
        Ok(out)
    }
}

/// Whether `commit` changed a file in the folder of object `uuid`, compared
/// with its first parent (or the empty tree for a root commit).
fn touches_object(repo: &git2::Repository, commit: &git2::Commit<'_>, uuid: &str) -> Result<bool, GitError> {
    let tree = commit.tree()?;
    let parent_tree = match commit.parent(0) {
        Ok(parent) => Some(parent.tree()?),
        Err(_) => None,
    };
    let diff = repo.diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), None)?;
    Ok(diff.deltas().any(|delta| {
        [delta.old_file().path(), delta.new_file().path()].into_iter().flatten().any(|path| {
            super::status::object_uuid_of(&path.to_string_lossy().replace('\\', "/")).is_some_and(|u| u == uuid)
        })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_subject_body_and_trailers() {
        let message = "Edit Berlin trip\n\nAdded a line.\n\nAnd another.\n\nCerbo-Format: 1\nCerbo-Trigger: user\nCerbo-Object: page 7f3a page,x edited \"B\"\n";
        let (subject, body, trailers) = split_message(message);
        assert_eq!(subject, "Edit Berlin trip");
        assert_eq!(body.as_deref(), Some("Added a line.\n\nAnd another."));
        assert_eq!(trailers.len(), 3);

        let (subject, body, trailers) = split_message("Plain commit\n\nJust words: here and there.\n");
        assert_eq!(subject, "Plain commit");
        assert_eq!(body.as_deref(), Some("Just words: here and there."));
        assert!(trailers.is_empty());
    }

    #[test]
    fn parses_object_trailers_with_escapes_renames_and_agents() {
        let t = parse_object_trailer(r#"page 2b1d edited,renamed,retyped "Say \"hi\" \\ there" was "Shopping" by claude,codex"#)
            .unwrap();
        assert_eq!(t.kind, "page");
        assert_eq!(t.uuid, "2b1d");
        assert_eq!(t.changes, ["edited", "renamed", "retyped"]);
        assert_eq!(t.title, r#"Say "hi" \ there"#);
        assert_eq!(t.previous_title.as_deref(), Some("Shopping"));
        assert_eq!(t.agents, ["claude", "codex"]);

        let t = parse_object_trailer(r#"attachment 0c4e created "map.png""#).unwrap();
        assert_eq!(t.title, "map.png");
        assert!(t.previous_title.is_none() && t.agents.is_empty());

        // The builder's output parses back to the same fields.
        let built = crate::git::quote("line\nbreak \"q\"");
        let t = parse_object_trailer(&format!("page u edited {built}")).unwrap();
        assert_eq!(t.title, "line\nbreak \"q\"");
    }

    #[test]
    fn parses_file_resolved_and_co_author_trailers() {
        let lines: Vec<String> = [
            "Cerbo-Format: 1",
            "Cerbo-Trigger: sync",
            "Cerbo-File: .gitattributes created",
            "Cerbo-Resolved: 7f3a text edited by claude",
            "Co-authored-by: Cerbo agent claude <claude@agents.cerbo.invalid>",
        ]
        .map(String::from)
        .to_vec();
        let t = parse_trailers(&lines);
        assert_eq!(t.format, Some(1));
        assert_eq!(t.trigger.as_deref(), Some("sync"));
        assert_eq!(t.files, [FileTrailer { path: ".gitattributes".into(), change: "created".into() }]);
        assert_eq!(t.resolved[0].by, "claude");
        assert_eq!(t.co_authors.len(), 1);
    }
}
