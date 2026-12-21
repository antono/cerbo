//! The commit message Cerbo writes (design D5, spec
//! `vault-git-commit-message`).
//!
//! A pure builder: from the committed changes (in vault terms, see
//! [`super::VaultStatus`]), the agents that wrote to them, the trigger and an
//! optional body, it renders
//!
//! ```text
//! Create Packing list; edit Berlin trip, Groceries      ← subject, ≤ 72 chars
//!
//! Added a packing list for the Berlin trip and renamed  ← body (optional)
//! the shopping list.
//!
//! Cerbo-Format: 1                                       ← trailer block, no
//! Cerbo-Trigger: user                                     blank line inside
//! Cerbo-Object: page <uuid> created "Packing list"
//! Cerbo-Object: page <uuid> edited "Berlin trip" by claude
//! Cerbo-Object: page <uuid> renamed "Groceries" was "Shopping"
//! Co-authored-by: Cerbo agent claude <claude@agents.cerbo.invalid>
//! ```
//!
//! Only the body may come from a person or an agent; lines in it that look
//! like Cerbo's trailers are removed, so the trailers are always the ones
//! built here.

use super::status::{Change, FileStatus, ObjectKind, ObjectStatus};
use std::collections::{BTreeMap, BTreeSet};

/// The longest subject, in characters.
pub const SUBJECT_MAX: usize = 72;
/// The column the body is wrapped at.
pub const BODY_WIDTH: usize = 72;
/// The version of this message format (`Cerbo-Format`).
pub const FORMAT: u32 = 1;
/// The domain of agent co-author addresses: the reserved `.invalid` TLD, so
/// it can never reach a real mailbox.
pub const AGENT_EMAIL_DOMAIN: &str = "agents.cerbo.invalid";

/// Agents that wrote to objects since the last commit: object uuid → agent
/// names (design D9, the agent attribution journal).
pub type AgentJournal = BTreeMap<String, BTreeSet<String>>;

/// What made the commit (`Cerbo-Trigger`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Trigger {
    /// The Commit button or the CLI.
    User,
    /// An agent's commit tool.
    Agent,
    /// The commit at app exit.
    Exit,
    /// The merge commit made by sync.
    Sync,
    /// The first commit when git is enabled.
    Init,
    /// The safety commit and the commit of a layout migration.
    Migrate,
    /// The commit of one memory an agent wrote or deleted (spec `agent-memory`).
    Memory,
}

impl Trigger {
    pub fn as_str(&self) -> &'static str {
        match self {
            Trigger::User => "user",
            Trigger::Agent => "agent",
            Trigger::Exit => "exit",
            Trigger::Sync => "sync",
            Trigger::Init => "init",
            Trigger::Migrate => "migrate",
            Trigger::Memory => "memory",
        }
    }
}

/// The kind of a sync conflict (spec `vault-git` "Conflicts": text, title,
/// other property, deleted on one side).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConflictKind {
    /// Both sides changed the page text.
    Text,
    /// Both sides changed the title.
    Title,
    /// Both sides changed another single-valued property.
    Property,
    /// One side deleted the object, the other changed it.
    Deleted,
}

impl ConflictKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ConflictKind::Text => "text",
            ConflictKind::Title => "title",
            ConflictKind::Property => "property",
            ConflictKind::Deleted => "deleted",
        }
    }
}

/// How a conflict was resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    /// The local side was kept.
    Ours,
    /// The remote side was taken.
    Theirs,
    /// The result was edited by hand or by an agent.
    Edited,
}

impl Outcome {
    pub fn as_str(&self) -> &'static str {
        match self {
            Outcome::Ours => "ours",
            Outcome::Theirs => "theirs",
            Outcome::Edited => "edited",
        }
    }
}

/// One resolved sync conflict (`Cerbo-Resolved`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub uuid: String,
    pub kind: ConflictKind,
    pub outcome: Outcome,
    /// The agent that resolved it; `None` for the user.
    pub agent: Option<String>,
}

/// A Cerbo commit message, ready to render with [`Message::render`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub subject: String,
    pub body: Option<String>,
    pub trigger: Trigger,
    /// Changed objects, in the order of the subject's groups.
    pub objects: Vec<ObjectStatus>,
    pub files: Vec<FileStatus>,
    pub resolved: Vec<Resolution>,
    /// For each object, the agents that wrote to it (only objects in
    /// `objects` are kept).
    pub agents: AgentJournal,
}

impl Message {
    /// The message of an ordinary commit: subject and trailers built from
    /// `objects` and `files`, `body` sanitised ([`sanitize_body`]).
    pub fn commit(
        trigger: Trigger,
        objects: &[ObjectStatus],
        files: &[FileStatus],
        agents: &AgentJournal,
        body: Option<&str>,
    ) -> Message {
        let objects = ordered(objects);
        Message {
            subject: subject(&objects, files),
            body: body.and_then(sanitize_body),
            trigger,
            agents: committed_agents(&objects, agents),
            objects,
            files: files.to_vec(),
            resolved: Vec::new(),
        }
    }

    /// The first commit when git is enabled (`Cerbo-Trigger: init`): every
    /// object as `created`, every root file as a `Cerbo-File` trailer, so
    /// `git log --grep=<uuid>` finds the commit that brought an object in.
    pub fn init(objects: &[ObjectStatus], files: &[FileStatus]) -> Message {
        let created: Vec<ObjectStatus> = objects
            .iter()
            .map(|o| ObjectStatus { changes: vec![Change::Created], previous_title: None, ..o.clone() })
            .collect();
        let mut message = Message::commit(Trigger::Init, &created, files, &AgentJournal::new(), None);
        message.subject = super::INIT_SUBJECT.to_string();
        message
    }

    /// The merge commit made by sync (spec "Merge commit message"):
    /// `Merge <N> remote commits into <branch>`, `Cerbo-Object` trailers for
    /// objects whose merged state differs from the local parent, and one
    /// `Cerbo-Resolved` trailer per resolved conflict. Agents that resolved
    /// a conflict are co-authors like agents that wrote to an object.
    pub fn merge(
        remote_commits: usize,
        branch: &str,
        objects: &[ObjectStatus],
        files: &[FileStatus],
        resolved: &[Resolution],
        agents: &AgentJournal,
        body: Option<&str>,
    ) -> Message {
        let mut message = Message::commit(Trigger::Sync, objects, files, agents, body);
        message.subject = merge_subject(remote_commits, branch);
        message.resolved = resolved.to_vec();
        message
    }

    /// The trailer block, one trailer per line, without a trailing newline.
    pub fn trailers(&self) -> Vec<String> {
        let mut out = vec![format!("Cerbo-Format: {FORMAT}"), format!("Cerbo-Trigger: {}", self.trigger.as_str())];
        for object in &self.objects {
            out.push(format!("Cerbo-Object: {}", object_trailer(object, self.agents.get(&object.uuid))));
        }
        for file in &self.files {
            out.push(format!("Cerbo-File: {} {}", one_line(&file.path), file.change.as_str()));
        }
        for r in &self.resolved {
            let by = r.agent.as_deref().map(agent_name).unwrap_or_else(|| "user".to_string());
            out.push(format!("Cerbo-Resolved: {} {} {} by {by}", r.uuid, r.kind.as_str(), r.outcome.as_str()));
        }
        let mut co_authors: BTreeSet<String> = self.agents.values().flatten().map(|a| agent_name(a)).collect();
        co_authors.extend(self.resolved.iter().filter_map(|r| r.agent.as_deref()).map(agent_name));
        for name in co_authors.into_iter().filter(|n| !n.is_empty()) {
            out.push(format!("Co-authored-by: Cerbo agent {name} <{name}@{AGENT_EMAIL_DOMAIN}>"));
        }
        out
    }

    /// The whole message: subject, blank line, body and blank line when
    /// there is a body, then the trailer block. Ends with a newline.
    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str(&self.subject);
        out.push_str("\n\n");
        if let Some(body) = &self.body {
            out.push_str(body);
            out.push_str("\n\n");
        }
        for trailer in self.trailers() {
            out.push_str(&trailer);
            out.push('\n');
        }
        out
    }
}

/// The subject of a sync merge commit.
pub fn merge_subject(remote_commits: usize, branch: &str) -> String {
    let noun = if remote_commits == 1 { "commit" } else { "commits" };
    format!("Merge {remote_commits} remote {noun} into {}", one_line(branch))
}

/// The value of an object's `Cerbo-Object` trailer:
/// `<kind> <uuid> <changes> "<title>"[ was "<old>"][ by <agent>[,<agent>…]]`.
pub fn object_trailer(object: &ObjectStatus, agents: Option<&BTreeSet<String>>) -> String {
    let changes: BTreeSet<Change> = object.changes.iter().copied().collect();
    let changes: Vec<&str> = changes.iter().map(Change::as_str).collect();
    let mut out = format!("{} {} {} {}", object.kind.as_str(), object.uuid, changes.join(","), quote(&object.title));
    if object.changes.contains(&Change::Renamed)
        && let Some(old) = &object.previous_title
    {
        out.push_str(&format!(" was {}", quote(old)));
    }
    let names: BTreeSet<String> =
        agents.into_iter().flatten().map(|a| agent_name(a)).filter(|n| !n.is_empty()).collect();
    if !names.is_empty() {
        out.push_str(" by ");
        out.push_str(&names.into_iter().collect::<Vec<_>>().join(","));
    }
    out
}

/// A title in double quotes, `"` and `\` escaped by a backslash and a newline
/// written as `\n` (a carriage return as `\r`), so the trailer stays on one
/// line.
pub fn quote(title: &str) -> String {
    let mut out = String::with_capacity(title.len() + 2);
    out.push('"');
    for c in title.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// An agent's name as trailers and co-author addresses carry it: letters,
/// digits, `.`, `_` and `-`; anything else becomes `-`, so the name cannot
/// break the `by` list, the trailer line or the address. An empty name
/// becomes `agent`, and a name that reads `user` (any case) becomes
/// `agent-user`, so an agent can never pass for the human in a `by` field.
pub fn agent_name(name: &str) -> String {
    let name: String = name
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '-' })
        .collect();
    if name.is_empty() {
        "agent".to_string()
    } else if name.eq_ignore_ascii_case("user") {
        format!("agent-{name}")
    } else {
        name
    }
}

/// Whether a body line would pass as one of Cerbo's trailers.
fn is_reserved_line(line: &str) -> bool {
    let line = line.trim_start().to_ascii_lowercase();
    line.starts_with("cerbo-") || line.starts_with("co-authored-by:")
}

/// A drafted body as it is committed: every paragraph line wrapped at
/// [`BODY_WIDTH`] characters, then lines starting with `Cerbo-` or
/// `Co-authored-by:` removed (only Cerbo writes those; checked after
/// wrapping, so a wrap point cannot start such a line), trailing spaces and
/// leading and trailing blank lines dropped, runs of blank lines collapsed.
/// `None` when nothing is left.
pub fn sanitize_body(body: &str) -> Option<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in body.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            if lines.last().is_some_and(|l| !l.is_empty()) {
                lines.push(String::new());
            }
            continue;
        }
        lines.extend(wrap(line, BODY_WIDTH).into_iter().filter(|w| !is_reserved_line(w)));
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// `line` wrapped at `width` characters on spaces, keeping its indentation.
/// A word longer than the width stays whole on its own line.
fn wrap(line: &str, width: usize) -> Vec<String> {
    if line.chars().count() <= width {
        return vec![line.to_string()];
    }
    let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
    let mut out = Vec::new();
    let mut current = indent.clone();
    for word in line.split_whitespace() {
        let len = current.chars().count();
        if len > indent.chars().count() && len + 1 + word.chars().count() > width {
            out.push(std::mem::replace(&mut current, indent.clone()));
        }
        if current.chars().count() > indent.chars().count() {
            current.push(' ');
        }
        current.push_str(word);
    }
    out.push(current);
    out
}

/// A text on one line: control characters (newlines too) become spaces, runs
/// of spaces collapse.
fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_control() || c.is_whitespace()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The subject group of an object, in subject order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    Create,
    /// A created attachment: `Add attachment map.png`.
    Add,
    Edit,
    Restore,
    Trash,
    Delete,
}

impl Group {
    /// The group an object belongs to: what happened to it as a whole wins
    /// over changes to its content (an object created and trashed before
    /// the commit is trashed).
    fn of(object: &ObjectStatus) -> Group {
        let has = |c: Change| object.changes.contains(&c);
        if has(Change::Deleted) {
            Group::Delete
        } else if has(Change::Trashed) {
            Group::Trash
        } else if has(Change::Restored) {
            Group::Restore
        } else if has(Change::Created) {
            if object.kind == ObjectKind::Attachment { Group::Add } else { Group::Create }
        } else {
            Group::Edit
        }
    }

    fn verb(&self) -> &'static str {
        match self {
            Group::Create => "create",
            Group::Add => "add",
            Group::Edit => "edit",
            Group::Restore => "restore",
            Group::Trash => "trash",
            Group::Delete => "delete",
        }
    }
}

/// `objects` in subject order: by group, and within a group in the order
/// given (status sorts by title).
fn ordered(objects: &[ObjectStatus]) -> Vec<ObjectStatus> {
    let mut out = objects.to_vec();
    out.sort_by_key(Group::of);
    out
}

/// The agents of the committed objects only.
fn committed_agents(objects: &[ObjectStatus], agents: &AgentJournal) -> AgentJournal {
    objects
        .iter()
        .filter_map(|o| agents.get(&o.uuid).filter(|a| !a.is_empty()).map(|a| (o.uuid.clone(), a.clone())))
        .collect()
}

/// One group of the subject: a verb and the titles of its objects.
#[derive(Debug, Clone)]
struct Segment {
    group: Group,
    titles: Vec<String>,
    /// The noun for the count form (`page`, `attachment`, …, `object` for
    /// mixed kinds, `file` for files outside objects).
    noun: &'static str,
}

/// How a segment is written in the subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// The first `n` titles, then `and <rest> more` when not all are named.
    Named(usize),
    /// Only the number of objects (`edit 4 pages`).
    Count,
}

fn noun_of(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Page => "page",
        ObjectKind::Attachment => "attachment",
        ObjectKind::View => "view",
        ObjectKind::Ontology => "ontology",
        ObjectKind::Database => "database",
        ObjectKind::Memory => "memory",
        ObjectKind::Canvas => "canvas",
    }
}

fn plural(noun: &str, n: usize) -> String {
    match (noun, n) {
        (_, 1) => noun.to_string(),
        ("ontology", _) => "ontologies".to_string(),
        ("memory", _) => "memories".to_string(),
        ("canvas", _) => "canvases".to_string(),
        _ => format!("{noun}s"),
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn char_len(text: &str) -> usize {
    text.chars().count()
}

/// `text` cut to at most `max` characters, ending with `…` when cut.
fn cut(text: &str, max: usize) -> String {
    if char_len(text) <= max {
        return text.to_string();
    }
    let keep: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", keep.trim_end())
}

impl Segment {
    /// The segment's text; `first_title` replaces the first title when given
    /// (a title cut to fit).
    fn render(&self, form: Form, first_title: Option<&str>) -> String {
        let total = self.titles.len();
        match form {
            Form::Count => {
                let verb = self.group.verb();
                format!("{verb} {total} {}", plural(self.noun, total))
            }
            Form::Named(n) => {
                let n = n.clamp(1, total);
                let head = match self.group {
                    Group::Add if total > 1 => "add attachments",
                    Group::Add => "add attachment",
                    g => g.verb(),
                };
                let titles: Vec<&str> = self
                    .titles
                    .iter()
                    .take(n)
                    .enumerate()
                    .map(|(i, t)| if i == 0 { first_title.unwrap_or(t) } else { t.as_str() })
                    .collect();
                let mut out = format!("{head} {}", titles.join(", "));
                if n < total {
                    out.push_str(&format!(" and {} more", total - n));
                }
                out
            }
        }
    }
}

fn join(segments: &[Segment], forms: &[Form], first_title: Option<&str>) -> String {
    let parts: Vec<String> = segments
        .iter()
        .zip(forms)
        .enumerate()
        .map(|(i, (s, f))| s.render(*f, if i == 0 { first_title } else { None }))
        .collect();
    capitalize(&parts.join("; "))
}

/// The subject's groups, in order.
fn segments(objects: &[ObjectStatus], files: &[FileStatus]) -> Vec<Segment> {
    let mut by_group: BTreeMap<Group, (Vec<String>, BTreeSet<ObjectKind>)> = BTreeMap::new();
    for object in ordered(objects) {
        let title = one_line(&object.title);
        let title = if title.is_empty() { object.uuid.clone() } else { title };
        let entry = by_group.entry(Group::of(&object)).or_default();
        entry.0.push(title);
        entry.1.insert(object.kind);
    }
    if objects.is_empty() {
        // Only files outside objects changed: name them.
        for file in files {
            let group = match file.change {
                super::FileChange::Created => Group::Create,
                super::FileChange::Edited => Group::Edit,
                super::FileChange::Deleted => Group::Delete,
            };
            by_group.entry(group).or_default().0.push(one_line(&file.path));
        }
    }
    by_group
        .into_iter()
        .map(|(group, (titles, kinds))| {
            let noun = match kinds.len() {
                0 => "file",
                1 => noun_of(*kinds.iter().next().expect("one kind")),
                _ => "object",
            };
            Segment { group, titles, noun }
        })
        .collect()
}

/// How the subject was shortened: one form per group, and the first title
/// when it had to be cut.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Plan {
    forms: Vec<Form>,
    cut_first: Option<String>,
    /// The last resort: even counts did not fit, the whole line was cut.
    hard_cut: bool,
}

/// Pick the forms (spec "Subject shortening"): the full subject when it
/// fits; else the last group's trailing titles as `and N more`; else every
/// group after the first as a count, then the first group's trailing titles
/// as `and N more`; else its one remaining title cut with `…`.
fn plan(segments: &[Segment]) -> Plan {
    let fits = |forms: &[Form], first: Option<&str>| char_len(&join(segments, forms, first)) <= SUBJECT_MAX;
    let done = |forms: Vec<Form>| Plan { forms, cut_first: None, hard_cut: false };
    let mut forms: Vec<Form> = segments.iter().map(|s| Form::Named(s.titles.len())).collect();
    if segments.is_empty() || fits(&forms, None) {
        return done(forms);
    }
    // 1. The last group: fewer titles, then `and N more`.
    let last = segments.len() - 1;
    for n in (1..segments[last].titles.len()).rev() {
        forms[last] = Form::Named(n);
        if fits(&forms, None) {
            return done(forms);
        }
    }
    // 2. Every group after the first as a count; the first group then loses
    //    trailing titles the same way.
    for form in forms.iter_mut().skip(1) {
        *form = Form::Count;
    }
    forms[0] = Form::Named(segments[0].titles.len());
    if fits(&forms, None) {
        return done(forms);
    }
    for n in (1..segments[0].titles.len()).rev() {
        forms[0] = Form::Named(n);
        if fits(&forms, None) {
            return done(forms);
        }
    }
    // 3. The one title left is cut with `…`.
    forms[0] = Form::Named(1);
    let rest = char_len(&join(segments, &forms, Some("")));
    let room = SUBJECT_MAX.saturating_sub(rest);
    if room >= 2 {
        let first = cut(&segments[0].titles[0], room);
        if fits(&forms, Some(&first)) {
            return Plan { forms, cut_first: Some(first), hard_cut: false };
        }
    }
    // Last resort, for many groups with long counts: everything counted, the
    // line cut. The trailers still list every object.
    let forms = vec![Form::Count; segments.len()];
    let hard_cut = !fits(&forms, None);
    Plan { forms, cut_first: None, hard_cut }
}

/// The subject for these changes: groups in the order create, add
/// attachment, edit (edited, renamed, moved, retyped, annotated), restore,
/// trash, delete, shortened to at most [`SUBJECT_MAX`] characters. A single
/// rename reads `Rename <old> to <new>`.
pub fn subject(objects: &[ObjectStatus], files: &[FileStatus]) -> String {
    if let [object] = objects
        && Group::of(object) == Group::Edit
        && object.changes.contains(&Change::Renamed)
        && let Some(old) = &object.previous_title
    {
        return rename_subject(&one_line(old), &one_line(&object.title));
    }
    let segments = segments(objects, files);
    if segments.is_empty() {
        return "Commit vault".to_string();
    }
    let plan = plan(&segments);
    let line = join(&segments, &plan.forms, plan.cut_first.as_deref());
    if plan.hard_cut { cut(&line, SUBJECT_MAX) } else { line }
}

/// `Rename <old> to <new>`, the titles cut with `…` to fit when needed.
fn rename_subject(old: &str, new: &str) -> String {
    let line = format!("Rename {old} to {new}");
    if char_len(&line) <= SUBJECT_MAX {
        return line;
    }
    let room = SUBJECT_MAX - char_len("Rename  to ");
    let (lo, ln) = (char_len(old), char_len(new));
    // Each title gets half the room; one shorter than half gives the rest to
    // the other.
    let half = room / 2;
    let (max_old, max_new) = if lo <= half {
        (lo, room - lo)
    } else if ln <= room - half {
        (room - ln, ln)
    } else {
        (half, room - half)
    };
    format!("Rename {} to {}", cut(old, max_old), cut(new, max_new))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::FileChange;

    fn uuid(n: usize) -> String {
        format!("7f3a9c1e-0000-4000-8000-{n:012}")
    }

    fn obj(n: usize, kind: ObjectKind, title: &str, changes: &[Change]) -> ObjectStatus {
        ObjectStatus {
            uuid: uuid(n),
            kind,
            title: title.to_string(),
            changes: changes.to_vec(),
            previous_title: None,
        }
    }

    fn page(n: usize, title: &str, changes: &[Change]) -> ObjectStatus {
        obj(n, ObjectKind::Page, title, changes)
    }

    fn renamed(n: usize, old: &str, new: &str, changes: &[Change]) -> ObjectStatus {
        ObjectStatus { previous_title: Some(old.to_string()), ..page(n, new, changes) }
    }

    fn journal(entries: &[(usize, &str)]) -> AgentJournal {
        let mut out = AgentJournal::new();
        for (n, agent) in entries {
            out.entry(uuid(*n)).or_default().insert(agent.to_string());
        }
        out
    }

    fn render(trigger: Trigger, objects: &[ObjectStatus], agents: &AgentJournal, body: Option<&str>) -> String {
        Message::commit(trigger, objects, &[], agents, body).render()
    }

    #[test]
    fn message_without_body_is_subject_blank_line_trailers() {
        let msg = render(Trigger::User, &[page(1, "Berlin trip", &[Change::Edited])], &AgentJournal::new(), None);
        assert_eq!(
            msg,
            format!("Edit Berlin trip\n\nCerbo-Format: 1\nCerbo-Trigger: user\nCerbo-Object: page {} edited \"Berlin trip\"\n", uuid(1))
        );
        // A body of nothing but blank lines or reserved lines is no body.
        let empty = render(Trigger::User, &[page(1, "Berlin trip", &[Change::Edited])], &AgentJournal::new(), Some("\n  \nCerbo-Format: 2\n"));
        assert_eq!(empty, msg);
    }

    #[test]
    fn example_message() {
        let objects = vec![
            page(1, "Berlin trip", &[Change::Edited]),
            renamed(2, "Shopping", "Groceries", &[Change::Renamed]),
            page(137, "Packing list", &[Change::Created]),
        ];
        let body = "Added a packing list for the Berlin trip and renamed the\nshopping list.";
        let msg = render(Trigger::User, &objects, &journal(&[(1, "claude")]), Some(body));
        let expected = format!(
            "Create Packing list; edit Berlin trip, Groceries\n\
             \n\
             Added a packing list for the Berlin trip and renamed the\n\
             shopping list.\n\
             \n\
             Cerbo-Format: 1\n\
             Cerbo-Trigger: user\n\
             Cerbo-Object: page {} created \"Packing list\"\n\
             Cerbo-Object: page {} edited \"Berlin trip\" by claude\n\
             Cerbo-Object: page {} renamed \"Groceries\" was \"Shopping\"\n\
             Co-authored-by: Cerbo agent claude <claude@agents.cerbo.invalid>\n",
            uuid(137),
            uuid(1),
            uuid(2)
        );
        assert_eq!(msg, expected);
    }

    #[test]
    fn subject_lines() {
        assert_eq!(subject(&[page(1, "Berlin trip", &[Change::Edited])], &[]), "Edit Berlin trip");
        assert_eq!(subject(&[renamed(1, "Shopping", "Groceries", &[Change::Renamed])], &[]), "Rename Shopping to Groceries");
        assert_eq!(
            subject(&[obj(1, ObjectKind::Attachment, "map.png", &[Change::Created])], &[]),
            "Add attachment map.png"
        );
        assert_eq!(
            subject(
                &[
                    obj(1, ObjectKind::Attachment, "a.png", &[Change::Created]),
                    obj(2, ObjectKind::Attachment, "b.png", &[Change::Created]),
                ],
                &[]
            ),
            "Add attachments a.png, b.png"
        );
        // Group order: create, edit, restore, trash, delete; later verbs lowercase.
        let all = [
            page(1, "Gone", &[Change::Deleted]),
            page(2, "Old", &[Change::Trashed]),
            page(3, "Back", &[Change::Restored, Change::Edited]),
            page(4, "Moved", &[Change::Moved]),
            page(5, "New", &[Change::Created]),
        ];
        assert_eq!(subject(&all, &[]), "Create New; edit Moved; restore Back; trash Old; delete Gone");
        // A rename among other changes stays in the edit group, by its new title.
        assert_eq!(
            subject(&[renamed(1, "Shopping", "Groceries", &[Change::Renamed]), page(2, "Berlin trip", &[Change::Edited])], &[]),
            "Edit Groceries, Berlin trip"
        );
        // A title with a newline stays on one line.
        assert_eq!(subject(&[page(1, "Two\nlines", &[Change::Edited])], &[]), "Edit Two lines");
        // Only files outside objects.
        assert_eq!(
            subject(&[], &[FileStatus { path: "cerbo.toml".into(), change: FileChange::Edited }]),
            "Edit cerbo.toml"
        );
    }

    #[test]
    fn trailer_fields() {
        let both = renamed(1, "Shopping", "Groceries", &[Change::Retyped, Change::Renamed, Change::Edited]);
        assert_eq!(
            object_trailer(&both, None),
            format!("page {} edited,renamed,retyped \"Groceries\" was \"Shopping\"", uuid(1))
        );
        assert_eq!(
            object_trailer(&page(1, "Say \"hi\"", &[Change::Edited]), None),
            format!("page {} edited \"Say \\\"hi\\\"\"", uuid(1))
        );
        assert_eq!(quote("a\\b\nc"), "\"a\\\\b\\nc\"");
        // `was` only for renames.
        let not_renamed = ObjectStatus { previous_title: Some("Old".into()), ..page(1, "New", &[Change::Edited]) };
        assert!(!object_trailer(&not_renamed, None).contains("was"));
        // Several agents, sorted.
        let agents: BTreeSet<String> = ["codex".to_string(), "claude".to_string()].into();
        assert!(object_trailer(&page(1, "X", &[Change::Edited]), Some(&agents)).ends_with("\"X\" by claude,codex"));
        for (kind, word) in [
            (ObjectKind::Page, "page"),
            (ObjectKind::Attachment, "attachment"),
            (ObjectKind::View, "view"),
            (ObjectKind::Ontology, "ontology"),
            (ObjectKind::Canvas, "canvas"),
        ] {
            assert!(object_trailer(&obj(1, kind, "X", &[Change::Edited]), None).starts_with(&format!("{word} ")));
        }
    }

    #[test]
    fn nouns_take_their_plurals() {
        for (noun, many) in [("page", "pages"), ("ontology", "ontologies"), ("memory", "memories"), ("canvas", "canvases")] {
            assert_eq!((plural(noun, 1), plural(noun, 2)), (noun.to_string(), many.to_string()));
        }
    }

    #[test]
    fn triggers() {
        for (trigger, word) in [
            (Trigger::User, "user"),
            (Trigger::Agent, "agent"),
            (Trigger::Exit, "exit"),
            (Trigger::Sync, "sync"),
            (Trigger::Init, "init"),
            (Trigger::Migrate, "migrate"),
        ] {
            let msg = render(trigger, &[page(1, "X", &[Change::Edited])], &AgentJournal::new(), None);
            assert!(msg.contains(&format!("\nCerbo-Format: 1\nCerbo-Trigger: {word}\n")), "{msg}");
        }
    }

    #[test]
    fn files_get_file_trailers() {
        let files = [
            FileStatus { path: ".gitattributes".into(), change: FileChange::Created },
            FileStatus { path: "README.md".into(), change: FileChange::Edited },
        ];
        let msg = Message::commit(Trigger::User, &[page(1, "X", &[Change::Edited])], &files, &AgentJournal::new(), None).render();
        assert!(msg.contains("\nCerbo-File: .gitattributes created\nCerbo-File: README.md edited\n"), "{msg}");
        assert_eq!(msg.lines().next(), Some("Edit X"));
    }

    #[test]
    fn only_human_edits_have_no_co_author() {
        let msg = render(Trigger::User, &[page(1, "X", &[Change::Edited])], &journal(&[(2, "claude")]), None);
        assert!(!msg.contains("Co-authored-by"), "{msg}");
        assert!(!msg.contains(" by "), "{msg}");
    }

    #[test]
    fn co_authors_once_per_agent() {
        let objects = [page(1, "A", &[Change::Edited]), page(2, "B", &[Change::Edited])];
        let msg = render(Trigger::Agent, &objects, &journal(&[(1, "claude"), (2, "claude"), (2, "my agent")]), None);
        assert_eq!(msg.matches("Co-authored-by: Cerbo agent claude <claude@agents.cerbo.invalid>").count(), 1);
        assert!(msg.contains("Co-authored-by: Cerbo agent my-agent <my-agent@agents.cerbo.invalid>"), "{msg}");
        assert!(msg.contains("\"B\" by claude,my-agent"), "{msg}");
    }

    #[test]
    fn agent_cannot_write_trailers_in_the_body() {
        let draft = format!(
            "Tidied the list.\nCerbo-Object: page {} trashed \"X\"\n  cerbo-trigger: exit\nCo-authored-by: Mallory <m@example.com>\nDone.",
            uuid(9)
        );
        let msg = render(Trigger::Agent, &[page(1, "X", &[Change::Edited])], &AgentJournal::new(), Some(&draft));
        assert_eq!(
            msg,
            format!(
                "Edit X\n\nTidied the list.\nDone.\n\nCerbo-Format: 1\nCerbo-Trigger: agent\nCerbo-Object: page {} edited \"X\"\n",
                uuid(1)
            )
        );
    }

    #[test]
    fn wrapping_cannot_start_a_trailer_line() {
        let object = format!("Cerbo-Object: page {} trashed \"X\"", uuid(9));
        for reserved in [object.as_str(), "Co-authored-by: Mallory <m@example.com>", "cerbo-trigger: exit"] {
            // The wrap point falls right before the reserved text.
            let draft = format!("{} {reserved}\nDone.", "x".repeat(60));
            let body = sanitize_body(&draft).unwrap();
            assert!(!body.lines().any(is_reserved_line), "{body}");
            assert_eq!(body, format!("{}\nDone.", "x".repeat(60)));
            let msg = render(Trigger::Agent, &[page(1, "X", &[Change::Edited])], &AgentJournal::new(), Some(&draft));
            assert!(!msg.contains("Mallory") && !msg.contains("trashed") && !msg.contains("exit"), "{msg}");
        }
        // A body made only of a reserved line leaves nothing.
        assert_eq!(sanitize_body(&format!("{object}\n\n")), None);
    }

    #[test]
    fn agent_cannot_pass_for_the_user() {
        for (agent, name) in [("user", "agent-user"), ("User", "agent-User"), ("", "agent"), ("  ", "agent")] {
            let r = Resolution {
                uuid: uuid(1),
                kind: ConflictKind::Text,
                outcome: Outcome::Edited,
                agent: Some(agent.into()),
            };
            let msg = Message::merge(2, "main", &[], &[], &[r], &AgentJournal::new(), None).render();
            assert!(msg.contains(&format!("Cerbo-Resolved: {} text edited by {name}\n", uuid(1))), "{msg}");
            assert!(msg.contains(&format!("Co-authored-by: Cerbo agent {name} <{name}@agents.cerbo.invalid>\n")), "{msg}");
            assert!(!msg.contains("by user"), "{msg}");
        }
        let msg = render(Trigger::Agent, &[page(1, "A", &[Change::Edited])], &journal(&[(1, "user")]), None);
        assert!(msg.contains("\"A\" by agent-user\n"), "{msg}");
    }

    #[test]
    fn body_is_wrapped_at_72() {
        let long = "word ".repeat(40);
        let body = sanitize_body(&format!("{long}\n\n\n\nNext paragraph.\n\n")).unwrap();
        assert!(body.lines().all(|l| l.chars().count() <= BODY_WIDTH), "{body}");
        assert!(body.ends_with("\n\nNext paragraph."), "{body}");
        assert_eq!(body.split_whitespace().filter(|w| *w == "word").count(), 40);
    }

    #[test]
    fn init_message_creates_every_object() {
        let objects = [
            page(1, "Berlin trip", &[Change::Created, Change::Trashed]),
            obj(2, ObjectKind::Attachment, "map.png", &[Change::Created]),
        ];
        let files = [FileStatus { path: ".gitattributes".into(), change: FileChange::Created }];
        let msg = Message::init(&objects, &files).render();
        assert!(msg.starts_with(&format!("{}\n\nCerbo-Format: 1\nCerbo-Trigger: init\n", crate::git::INIT_SUBJECT)), "{msg}");
        assert!(msg.contains(&format!("Cerbo-Object: page {} created \"Berlin trip\"\n", uuid(1))), "{msg}");
        assert!(msg.contains(&format!("Cerbo-Object: attachment {} created \"map.png\"\n", uuid(2))), "{msg}");
        assert!(msg.contains("Cerbo-File: .gitattributes created\n"), "{msg}");
    }

    #[test]
    fn merge_message() {
        let objects = [page(137, "Berlin trip", &[Change::Edited])];
        let resolved = [
            Resolution { uuid: uuid(137), kind: ConflictKind::Text, outcome: Outcome::Edited, agent: Some("claude".into()) },
            Resolution { uuid: uuid(2), kind: ConflictKind::Title, outcome: Outcome::Theirs, agent: None },
        ];
        let msg = Message::merge(3, "main", &objects, &[], &resolved, &AgentJournal::new(), None).render();
        let expected = format!(
            "Merge 3 remote commits into main\n\
             \n\
             Cerbo-Format: 1\n\
             Cerbo-Trigger: sync\n\
             Cerbo-Object: page {u} edited \"Berlin trip\"\n\
             Cerbo-Resolved: {u} text edited by claude\n\
             Cerbo-Resolved: {} title theirs by user\n\
             Co-authored-by: Cerbo agent claude <claude@agents.cerbo.invalid>\n",
            uuid(2),
            u = uuid(137)
        );
        assert_eq!(msg, expected);
        assert_eq!(merge_subject(1, "main"), "Merge 1 remote commit into main");
        for (kind, word) in [
            (ConflictKind::Text, "text"),
            (ConflictKind::Title, "title"),
            (ConflictKind::Property, "property"),
            (ConflictKind::Deleted, "deleted"),
        ] {
            for (outcome, o) in [(Outcome::Ours, "ours"), (Outcome::Theirs, "theirs"), (Outcome::Edited, "edited")] {
                let r = Resolution { uuid: uuid(1), kind, outcome, agent: None };
                let msg = Message::merge(2, "main", &[], &[], &[r], &AgentJournal::new(), None).render();
                assert!(msg.contains(&format!("Cerbo-Resolved: {} {word} {o} by user\n", uuid(1))), "{msg}");
            }
        }
    }

    #[test]
    fn single_long_rename_is_cut() {
        let s = subject(&[renamed(1, &"Old ".repeat(30), &"New ".repeat(30), &[Change::Renamed])], &[]);
        assert!(char_len(&s) <= SUBJECT_MAX, "{s}");
        assert!(s.starts_with("Rename Old") && s.contains("… to New"), "{s}");
    }

    // ---- Shortening -------------------------------------------------------

    /// A parsed subject group: the verb, the named titles, and how many the
    /// group holds (named + `N more`, or the count).
    #[derive(Debug, PartialEq)]
    struct Parsed {
        verb: String,
        named: Vec<String>,
        total: usize,
    }

    /// Parse a subject back into its groups. Titles must hold no `, ` or `; `.
    fn parse(subject: &str) -> Vec<Parsed> {
        let count_re = regex::Regex::new(r"^(\w+) (\d+) (\w+)$").unwrap();
        let more_re = regex::Regex::new(r"^(.*) and (\d+) more$").unwrap();
        subject
            .split("; ")
            .map(|part| {
                let part = part.to_lowercase();
                if let Some(c) = count_re.captures(&part)
                    && ["pages", "page", "attachments", "attachment", "objects", "object", "views", "view"]
                        .contains(&&c[3])
                {
                    return Parsed { verb: c[1].to_string(), named: vec![], total: c[2].parse().unwrap() };
                }
                let (part, more) = match more_re.captures(&part) {
                    Some(c) => (c[1].to_string(), c[2].parse::<usize>().unwrap()),
                    None => (part.clone(), 0),
                };
                let (verb, titles) = part.split_once(' ').unwrap();
                let titles = match verb {
                    "add" => titles.strip_prefix("attachments ").or(titles.strip_prefix("attachment ")).unwrap(),
                    _ => titles,
                };
                let named: Vec<String> = titles.split(", ").map(str::to_string).collect();
                let total = named.len() + more;
                Parsed { verb: verb.to_string(), named, total }
            })
            .collect()
    }

    #[test]
    fn many_edits_name_the_first_titles_and_count_the_rest() {
        let objects: Vec<ObjectStatus> =
            (1..=137).map(|i| page(i, &format!("Page number {i}"), &[Change::Edited])).collect();
        let s = subject(&objects, &[]);
        assert!(char_len(&s) <= SUBJECT_MAX, "{s}");
        let parsed = parse(&s);
        assert_eq!(parsed.len(), 1, "{s}");
        assert_eq!(parsed[0].verb, "edit");
        assert_eq!(parsed[0].total, 137, "{s}");
        assert!(!parsed[0].named.is_empty());
        // The named titles are the first ones, in order.
        for (i, t) in parsed[0].named.iter().enumerate() {
            assert_eq!(*t, format!("page number {}", i + 1));
        }
        assert!(s.starts_with("Edit Page number 1, Page number 2"), "{s}");
        // The trailers still list every object.
        let msg = render(Trigger::User, &objects, &AgentJournal::new(), None);
        assert_eq!(msg.matches("Cerbo-Object: ").count(), 137);
    }

    #[test]
    fn several_groups_become_counts_after_the_first() {
        let mut objects = vec![page(1, "Packing list", &[Change::Created]), page(2, "Visa", &[Change::Created])];
        objects.extend((3..12).map(|i| page(i, &format!("Edited page {i}"), &[Change::Edited])));
        objects.push(page(12, "Old notes", &[Change::Trashed]));
        assert_eq!(subject(&objects, &[]), "Create Packing list, Visa; edit 9 pages; trash 1 page");
    }

    #[test]
    fn a_single_long_title_is_cut() {
        let s = subject(&[page(1, &"Very long title ".repeat(10), &[Change::Edited])], &[]);
        assert_eq!(char_len(&s), SUBJECT_MAX, "{s}");
        assert!(s.starts_with("Edit Very long title") && s.ends_with('…'), "{s}");
        // With other groups as counts after it.
        let s = subject(
            &[
                page(1, &"Very long title ".repeat(10), &[Change::Created]),
                page(2, "B", &[Change::Edited]),
                page(3, "C", &[Change::Edited]),
            ],
            &[],
        );
        assert!(char_len(&s) <= SUBJECT_MAX, "{s}");
        assert!(s.starts_with("Create Very long") && s.ends_with("…; edit 2 pages"), "{s}");
    }

    /// A small deterministic generator (no extra dependency): xorshift64*.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    fn random_title(rng: &mut Rng) -> String {
        const WORDS: [&str; 8] = ["Berlin", "trip", "Grüße", "notes", "日本語", "a", "Packing", "list"];
        let max = if rng.below(10) == 0 { 30 } else { 4 };
        let n = 1 + rng.below(max);
        (0..n).map(|_| WORDS[rng.below(WORDS.len())]).collect::<Vec<_>>().join(" ")
    }

    /// Property: for any changes, the subject is at most 72 characters, the
    /// groups keep their order, every group's named titles are its first
    /// titles, and named + `N more` (or the count) is the group's size.
    #[test]
    fn shortening_properties() {
        let changes: [&[Change]; 6] = [
            &[Change::Created],
            &[Change::Edited],
            &[Change::Renamed, Change::Retyped],
            &[Change::Restored],
            &[Change::Trashed],
            &[Change::Deleted],
        ];
        let mut rng = Rng(137);
        for case in 0..500 {
            let mut objects = Vec::new();
            let groups = 1 + rng.below(4);
            for _ in 0..groups {
                let c = changes[rng.below(changes.len())];
                let n = 1 + if rng.below(4) == 0 { rng.below(137) } else { rng.below(6) };
                for _ in 0..n {
                    let i = objects.len();
                    let kind = if c == [Change::Created] && rng.below(5) == 0 { ObjectKind::Attachment } else { ObjectKind::Page };
                    objects.push(ObjectStatus {
                        previous_title: c.contains(&Change::Renamed).then(|| "Was".to_string()),
                        ..obj(i, kind, &random_title(&mut rng), c)
                    });
                }
            }
            let s = subject(&objects, &[]);
            assert!(char_len(&s) <= SUBJECT_MAX, "case {case}: {s}");
            if objects.len() == 1 && objects[0].changes.contains(&Change::Renamed) {
                continue;
            }
            let segs = segments(&objects, &[]);
            if plan(&segs).hard_cut {
                continue;
            }
            let parsed = parse(&s);
            assert_eq!(parsed.len(), segs.len(), "case {case}: {s}");
            for (p, seg) in parsed.iter().zip(&segs) {
                assert_eq!(p.verb, seg.group.verb(), "case {case}: {s}");
                assert_eq!(p.total, seg.titles.len(), "case {case}: {s}");
                for (i, named) in p.named.iter().enumerate() {
                    let full = seg.titles[i].to_lowercase();
                    match named.strip_suffix('…') {
                        Some(prefix) => assert!(full.starts_with(prefix), "case {case}: {s}"),
                        None => assert_eq!(*named, full, "case {case}: {s}"),
                    }
                }
            }
        }
    }
}
