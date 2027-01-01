//! Commits as the daemon lists them, and what the lists of the History tab and
//! the vault history have in common.

use cerbo_core::rpc::{Call, FileTexts};
use cerbruno_shell::{DiffSource, How, Lane, Shell, Target, icons, selectable};
use rune::{El, Tx, col, icon, row, text};
use rune_kit::Kit;
use serde_json::Value;

use crate::{json, ui, words};

/// The addresses of agents that wrote a commit or a part of it.
const AGENTS: &str = "@agents.cerbo.invalid";

pub struct LogEntry {
    pub commit: String,
    author: String,
    email: String,
    /// Seconds since 1970.
    time: i64,
    date: String,
    pub subject: String,
    pub body: String,
    /// What it did to the object the log was asked for.
    pub changes: Vec<String>,
    objects: Vec<Trailer>,
    co_authors: Vec<String>,
}

/// What the message says about one object.
struct Trailer {
    uuid: String,
    title: String,
    previous_title: Option<String>,
    agents: Vec<String>,
}

impl LogEntry {
    pub fn read(v: &Value) -> LogEntry {
        let trailers = &v["trailers"];
        let objects = json::list(trailers, "objects").map(|o| Trailer {
            uuid: json::text(o, "uuid"),
            title: json::text(o, "title"),
            previous_title: json::maybe(o, "previous_title"),
            agents: json::texts(o, "agents"),
        });
        LogEntry {
            commit: json::text(v, "commit"),
            author: json::text(v, "author"),
            email: json::text(v, "email"),
            time: v["time"].as_i64().unwrap_or(0),
            date: json::text(v, "date"),
            subject: json::text(v, "subject"),
            body: json::text(v, "body"),
            changes: json::texts(v, "changes"),
            objects: objects.collect(),
            co_authors: json::texts(trailers, "co_authors"),
        }
    }

    pub fn read_all(v: &Value) -> Vec<LogEntry> {
        v.as_array()
            .into_iter()
            .flatten()
            .map(LogEntry::read)
            .collect()
    }

    pub fn subject(&self) -> &str {
        if self.subject.is_empty() {
            "(no message)"
        } else {
            &self.subject
        }
    }

    fn trailer(&self, uuid: &str) -> Option<&Trailer> {
        let same = |o: &&Trailer| o.uuid.eq_ignore_ascii_case(uuid);
        self.objects.iter().find(same)
    }

    /// Who made the commit, or changed `uuid` in it: `Anna with agent claude`.
    pub fn who(&self, uuid: Option<&str>) -> String {
        if self.email.ends_with(AGENTS) {
            return format!("agent {}", self.author);
        }
        let own = uuid.and_then(|uuid| self.trailer(uuid)).map(|o| &o.agents);
        let agents: Vec<String> = match own.filter(|agents| !agents.is_empty()) {
            Some(agents) => agents.iter().map(|a| format!("agent {a}")).collect(),
            None => self.co_authors.iter().filter_map(|c| co_agent(c)).collect(),
        };
        if agents.is_empty() {
            self.author.clone()
        } else {
            format!("{} with {}", self.author, agents.join(", "))
        }
    }

    pub fn when(&self, now: i64) -> String {
        words::when(self.time, now)
    }

    /// `Old → New` when the commit renamed the object.
    pub fn rename(&self, uuid: &str) -> Option<String> {
        let own = self.trailer(uuid)?;
        let old = own.previous_title.as_ref().filter(|t| !t.is_empty())?;
        Some(format!("{old} → {}", own.title))
    }

    /// The commit after some words: `Changes in abc1234 · Two pages`
    pub fn named(&self, before: &str) -> String {
        let commit = format!("{before} {}", words::short(&self.commit));
        ui::dots([commit.as_str(), &self.subject])
    }
}

/// `agent claude` from `claude <claude@agents.cerbo.invalid>`
fn co_agent(co_author: &str) -> Option<String> {
    let (before, _) = co_author.split_once(AGENTS)?;
    let name = before.rsplit_once('<').map_or(before, |(_, name)| name);
    Some(format!("agent {name}"))
}

/// Open the comparison of `object` with its state before `commit`, or of what
/// is not committed with the last commit. It stays the object that the tree and
/// the right panel show. `done` hears why it failed.
pub fn show_versions(
    s: &mut Shell,
    object: String,
    commit: Option<String>,
    title: String,
    done: impl FnOnce(&mut Shell, Option<String>) + Send + 'static,
) {
    let of = object.clone();
    s.spawn_vault(
        Lane::Free,
        move |b, vault| {
            let vault = vault.id.clone();
            let call = Call::GitObjectVersions {
                vault,
                object,
                commit,
            };
            let mut versions = b.daemon().call(call).map_err(|e| e.message)?;
            serde_json::from_value(versions["files"].take()).map_err(|e| e.to_string())
        },
        move |s, files: Result<Vec<FileTexts>, String>, tx| match files {
            Ok(files) => {
                let source = DiffSource::Given {
                    title,
                    object: Some(of),
                    files,
                };
                s.open(Target::Diff(source), How::Push, tx);
                done(s, None);
            }
            Err(why) => done(s, Some(why)),
        },
    );
}

/// One commit of a list: its subject, `lines` in quiet, and `inside` when it
/// is open.
pub fn entry_view(
    entry: &LogEntry,
    lines: Vec<String>,
    inside: Option<El>,
    toggle: impl Fn(&mut Shell, &mut Tx) + 'static,
    k: &Kit,
) -> El {
    let (id, short) = (&entry.commit, words::short(&entry.commit));
    let open = inside.is_some();
    let chevron = if open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    let subject = text(entry.subject().to_owned())
        .font(k.ty.ui)
        .color(k.c.text_base)
        .wrap()
        .w_full();
    let quiet = |line: String| {
        text(line)
            .font(k.ty.small)
            .color(k.c.text_muted)
            .wrap()
            .w_full()
    };
    let head = row()
        .key(format!("git-commit-{id}"))
        .role("button")
        .label(entry.subject().to_owned())
        .help(ui::dots([short, &entry.date]))
        .expanded(open)
        .w_full()
        .gap(4.0)
        .padding(6.0)
        .radius(k.radius.md)
        .hover_fill(k.c.hover)
        .press_fill(k.c.pressed)
        .focusable(true)
        .on_press(toggle)
        .child(
            row()
                .h(20.0)
                .center_y()
                .child(icon(chevron, 14.0).color(k.c.icon_muted).a11y_hidden()),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(subject)
                .children(lines.into_iter().filter(|l| !l.is_empty()).map(quiet)),
        );
    let inside = inside.map(|inside| {
        col()
            .w_full()
            .pl(24.0)
            .pr(6.0)
            .pb(8.0)
            .gap(8.0)
            .child(commit_id(id, k).key("id"))
            .children((!entry.body.is_empty()).then(|| {
                selectable(ui::plain(k, entry.body.clone()), k).key(format!("git-body-{id}"))
            }))
            .child(inside.key("inside"))
    });
    col()
        .key(format!("entry-{id}"))
        .role("listitem")
        .w_full()
        .child(head)
        .children(inside)
}

fn commit_id(id: &str, k: &Kit) -> El {
    let short = text(id.get(..10).unwrap_or(id).to_owned())
        .font(k.ty.mono)
        .color(k.c.text_muted);
    row()
        .gap(4.0)
        .center_y()
        .child(
            icon(&icons::GIT_COMMIT_HORIZONTAL, 12.0)
                .color(k.c.icon_muted)
                .a11y_hidden(),
        )
        .child(selectable(short, k))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn entry(more: &Value) -> LogEntry {
        let mut v = json!({"commit": "137abcdef0123456", "author": "Anna",
            "email": "anna@example.com", "subject": "Two pages"});
        for (key, value) in more.as_object().unwrap() {
            v[key] = value.clone();
        }
        LogEntry::read(&v)
    }

    #[test]
    fn a_commit_says_who_made_it() {
        let alone = entry(&json!({}));
        assert_eq!(alone.who(None), "Anna");
        let agent = json!({"author": "claude", "email": "claude@agents.cerbo.invalid"});
        assert_eq!(entry(&agent).who(None), "agent claude");
        let both = entry(&json!({"trailers": {
            "objects": [{"uuid": "A", "agents": ["codex"]}, {"uuid": "b"}],
            "co_authors": ["Claude <claude@agents.cerbo.invalid>", "Bo <bo@example.com>"],
        }}));
        assert_eq!(both.who(Some("a")), "Anna with agent codex");
        assert_eq!(both.who(Some("b")), "Anna with agent claude");
        assert_eq!(both.who(None), "Anna with agent claude");
    }

    #[test]
    fn a_commit_tells_of_a_rename() {
        let renamed = entry(&json!({"trailers": {"objects": [
            {"uuid": "a", "title": "New", "previous_title": "Old"}, {"uuid": "b", "title": "B"},
        ]}}));
        assert_eq!(renamed.rename("a").unwrap(), "Old → New");
        assert_eq!(renamed.rename("b"), None);
        assert_eq!(
            renamed.named("Changes in"),
            "Changes in 137abcd · Two pages"
        );
        let silent = entry(&json!({"subject": ""}));
        assert_eq!(silent.subject(), "(no message)");
        assert_eq!(silent.named("Changes in"), "Changes in 137abcd");
    }
}
