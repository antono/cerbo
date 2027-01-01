//! The feed of a session as a pure function of its events: replaying the
//! stored ones gives what the live tab showed.

use cerbo_core::rpc::{
    AgentChoice, ApprovalInfo, ApprovalOutcome, AttachmentInfo, FileTexts, PageRef, ResumeHow,
    SessionEvent, SessionEventBody, SessionState, UsageReport,
};
use serde_json::Value;

/// How many entries are drawn at first; older ones are behind "Show earlier".
pub const WINDOW: usize = 150;
/// The longest text of a message before "Show more".
pub const TEXT_LIMIT: usize = 4000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The number of the event that began it.
    pub key: u64,
    pub body: ItemBody,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemBody {
    User {
        text: String,
        context: Vec<PageRef>,
        attachments: Vec<AttachmentInfo>,
    },
    Agent(String),
    Thought(String),
    Tool(ToolCall),
    Approval {
        approval: Box<ApprovalInfo>,
        outcome: Option<ApprovalOutcome>,
    },
    /// An object the agent changed in a turn, with its texts from before the
    /// first write to after the last one if every write told them.
    Changed {
        uuid: String,
        files: Option<Vec<FileTexts>>,
    },
    Notice {
        error: bool,
        text: String,
        /// The end of what the agent wrote to stderr.
        output: Option<String>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub status: ToolStatus,
    pub input: Option<String>,
    pub output: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToolStatus {
    #[default]
    Running,
    Done,
    Failed,
}

impl ToolStatus {
    pub fn of(word: &str) -> ToolStatus {
        match word {
            "completed" | "done" => ToolStatus::Done,
            "failed" | "error" | "cancelled" => ToolStatus::Failed,
            _ => ToolStatus::Running,
        }
    }

    /// The status after an update. A finished call stays finished: an agent may
    /// report it running again, and its line would then turn forever.
    fn then(self, next: ToolStatus) -> ToolStatus {
        if next == ToolStatus::Running {
            self
        } else {
            next
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Feed {
    pub items: Vec<Item>,
    /// The last announced state.
    pub state: Option<SessionState>,
    /// `None` until the agent told its choices.
    pub choices: Option<Vec<AgentChoice>>,
    pub usage: Option<UsageReport>,
    /// The next piece of the same kind of text belongs to the last item.
    open_text: bool,
}

impl Feed {
    /// `events` are in the order of their numbers.
    pub fn of(events: &[SessionEvent]) -> Feed {
        let mut feed = Feed::default();
        for event in events {
            feed.add(event);
        }
        feed.open_text = false;
        feed
    }

    fn add(&mut self, event: &SessionEvent) {
        use SessionEventBody as Body;
        let key = event.seq;
        match &event.body {
            Body::UserMessage {
                text,
                context,
                attachments,
            } => self.push(
                key,
                ItemBody::User {
                    text: text.clone(),
                    context: context.clone(),
                    attachments: attachments.clone(),
                },
            ),
            Body::AgentText { text } => match self.items.last_mut().map(|i| &mut i.body) {
                Some(ItemBody::Agent(so_far)) if self.open_text => so_far.push_str(text),
                _ => self.begin_text(key, ItemBody::Agent(text.clone())),
            },
            Body::AgentThought { text } => match self.items.last_mut().map(|i| &mut i.body) {
                Some(ItemBody::Thought(so_far)) if self.open_text => so_far.push_str(text),
                _ => self.begin_text(key, ItemBody::Thought(text.clone())),
            },
            Body::ToolCall {
                id,
                title,
                kind,
                status,
                input_summary,
            } => {
                let next = ToolStatus::of(status);
                if let Some(tool) = self.tool(id) {
                    tool.title.clone_from(title);
                    tool.kind.clone_from(kind);
                    tool.input.clone_from(input_summary);
                    tool.status = tool.status.then(next);
                } else {
                    let tool = ToolCall {
                        id: id.clone(),
                        title: title.clone(),
                        kind: kind.clone(),
                        status: next,
                        input: input_summary.clone(),
                        output: None,
                    };
                    self.push(key, ItemBody::Tool(tool));
                }
            }
            Body::ToolUpdate {
                id,
                status,
                output_summary,
                title,
                input_summary,
            } => {
                if let Some(tool) = self.tool(id) {
                    tool.status = tool.status.then(ToolStatus::of(status));
                    if let Some(title) = title {
                        tool.title.clone_from(title);
                    }
                    if input_summary.is_some() {
                        tool.input.clone_from(input_summary);
                    }
                    if output_summary.is_some() {
                        tool.output.clone_from(output_summary);
                    }
                }
            }
            Body::ApprovalRequested { approval } => self.push(
                key,
                ItemBody::Approval {
                    approval: approval.clone(),
                    outcome: None,
                },
            ),
            Body::ApprovalResolved {
                approval_id,
                outcome,
            } => {
                for item in &mut self.items {
                    if let ItemBody::Approval {
                        approval,
                        outcome: ended,
                    } = &mut item.body
                        && approval.id == *approval_id
                    {
                        *ended = Some(*outcome);
                    }
                }
            }
            Body::PageChanged {
                path,
                files,
                before,
                after,
            } => self.changed(key, path, changed_files(files, before, after)),
            Body::TurnEnded { stop_reason } => {
                self.open_text = false;
                if let Some(text) = stop_notice(stop_reason) {
                    self.notice(key, false, text.to_owned(), None);
                }
            }
            Body::State {
                state,
                reason,
                stderr_tail,
            } => {
                self.state = Some(*state);
                self.open_text = false;
                match state {
                    SessionState::Failed => {
                        self.cancel_approvals();
                        let text = match reason {
                            Some(reason) => format!("The agent stopped: {reason}"),
                            None => "The agent stopped unexpectedly".to_owned(),
                        };
                        self.notice(key, true, text, stderr_tail.clone());
                    }
                    SessionState::Ended => {
                        self.cancel_approvals();
                        let text = match reason {
                            Some(reason) => format!("Session ended: {reason}"),
                            None => "Session ended".to_owned(),
                        };
                        self.notice(key, false, text, None);
                    }
                    SessionState::Starting | SessionState::Idle | SessionState::Working => {}
                }
            }
            Body::Resumed { how } => {
                // What the old process asked for is gone with it.
                self.cancel_approvals();
                let text = match how {
                    ResumeHow::Load => "Session resumed",
                    ResumeHow::Transcript => "Session resumed from its transcript",
                };
                self.notice(key, false, text.to_owned(), None);
            }
            Body::Error { message } => self.notice(key, true, message.clone(), None),
            Body::Options { choices } => self.choices = Some(choices.clone()),
            Body::Usage(report) => self.usage = Some(report.clone()),
        }
    }

    fn push(&mut self, key: u64, body: ItemBody) {
        self.items.push(Item { key, body });
        self.open_text = false;
    }

    fn begin_text(&mut self, key: u64, body: ItemBody) {
        self.push(key, body);
        self.open_text = true;
    }

    fn notice(&mut self, key: u64, error: bool, text: String, output: Option<String>) {
        self.push(
            key,
            ItemBody::Notice {
                error,
                text,
                output,
            },
        );
    }

    fn tool(&mut self, id: &str) -> Option<&mut ToolCall> {
        self.items.iter_mut().find_map(|i| match &mut i.body {
            ItemBody::Tool(tool) if tool.id == id => Some(tool),
            _ => None,
        })
    }

    fn cancel_approvals(&mut self) {
        for item in &mut self.items {
            if let ItemBody::Approval { outcome, .. } = &mut item.body {
                outcome.get_or_insert(ApprovalOutcome::Cancelled);
            }
        }
    }

    /// One line per object and turn.
    fn changed(&mut self, key: u64, uuid: &str, files: Option<Vec<FileTexts>>) {
        let turn = self
            .items
            .iter()
            .rposition(|i| matches!(i.body, ItemBody::User { .. }))
            .unwrap_or(0);
        let known = self.items[turn..]
            .iter_mut()
            .find_map(|i| match &mut i.body {
                ItemBody::Changed { uuid: of, files } if of == uuid => Some(files),
                _ => None,
            });
        match known {
            // A write that told no texts leaves a difference nobody can show.
            Some(so_far) => {
                *so_far = so_far
                    .take()
                    .zip(files)
                    .map(|(earlier, later)| merge_files(earlier, later));
            }
            None => self.push(
                key,
                ItemBody::Changed {
                    uuid: uuid.to_owned(),
                    files,
                },
            ),
        }
    }
}

fn stop_notice(reason: &str) -> Option<&'static str> {
    Some(match reason {
        "cancelled" => "Stopped",
        "max_tokens" => "The agent stopped: it reached its length limit",
        "max_turn_requests" => "The agent stopped: it reached its request limit",
        "refusal" => "The agent declined to continue",
        _ => return None,
    })
}

/// The texts of a write. Old feeds told only those of `page.md`.
fn changed_files(
    files: &[FileTexts],
    before: &Option<String>,
    after: &Option<String>,
) -> Option<Vec<FileTexts>> {
    if !files.is_empty() {
        return Some(files.to_vec());
    }
    let (before, after) = before.clone().zip(after.clone())?;
    Some(vec![FileTexts {
        path: "page.md".to_owned(),
        before,
        after,
    }])
}

/// Two writes as one: each file from its first text to its last. A file that
/// is as it was drops out.
fn merge_files(mut earlier: Vec<FileTexts>, later: Vec<FileTexts>) -> Vec<FileTexts> {
    for file in later {
        match earlier.iter_mut().find(|f| f.path == file.path) {
            Some(known) => known.after = file.after,
            None => earlier.push(file),
        }
    }
    earlier.retain(|f| f.before != f.after);
    earlier
}

/// Add `incoming` to `held`, which stays in order and without doubles. True
/// when an event is missing in between.
pub fn merge_events(held: &mut Vec<SessionEvent>, incoming: Vec<SessionEvent>) -> bool {
    for event in incoming {
        if let Err(at) = held.binary_search_by_key(&event.seq, |e| e.seq) {
            held.insert(at, event);
        }
    }
    held.windows(2).any(|pair| pair[1].seq != pair[0].seq + 1)
}

/// The number up to which no event is missing; 0 when there are none.
pub fn last_contiguous(events: &[SessionEvent]) -> u64 {
    let mut last = events.first().map_or(0, |e| e.seq);
    for event in events {
        if event.seq > last + 1 {
            break;
        }
        last = event.seq;
    }
    last
}

/// `text` cut to `limit` characters, or `None` when it is not longer.
pub fn clip(text: &str, limit: usize) -> Option<&str> {
    text.char_indices().nth(limit).map(|(at, _)| &text[..at])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLine {
    Added,
    Removed,
    Hunk,
    Same,
}

/// The lines of a unified diff.
pub fn diff_lines(diff: &str) -> impl Iterator<Item = (DiffLine, &str)> {
    diff.lines().map(|line| {
        let kind = if line.starts_with("@@") {
            DiffLine::Hunk
        } else if line.starts_with('+') && !line.starts_with("+++") {
            DiffLine::Added
        } else if line.starts_with('-') && !line.starts_with("---") {
            DiffLine::Removed
        } else {
            DiffLine::Same
        };
        (kind, line)
    })
}

// ── Tool calls ───────────────────────────────────────────────────────────────

/// Fields of a tool's input that name an object of the vault.
const ID_KEYS: [&str; 5] = ["page", "view", "object", "from", "to"];
/// Fields that say best what a call is about, in this order.
const PREVIEW_KEYS: [&str; 11] = [
    "command",
    "cmd",
    "file_path",
    "path",
    "filePath",
    "page",
    "url",
    "query",
    "pattern",
    "title",
    "description",
];

/// A text that looks like JSON and is.
fn parse_json(text: &str) -> Option<Value> {
    let text = text.trim();
    let looks = text.starts_with('{') || text.starts_with('[');
    looks.then(|| serde_json::from_str(text).ok()).flatten()
}

fn first_line(text: &str) -> &str {
    text.trim().lines().next().unwrap_or_default()
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36 && uuid::Uuid::try_parse(text).is_ok()
}

/// One line that says what a call works on, for people: objects by their
/// titles, a bare uuid only when there is nothing else.
pub fn tool_preview<'a>(input: &str, title_of: impl Fn(&str) -> Option<&'a str>) -> String {
    if let Some(Value::Object(fields)) = parse_json(input) {
        let texts = |keys: &[&str]| -> Vec<String> {
            let texts = keys.iter().filter_map(|key| fields.get(*key)?.as_str());
            let texts = texts.filter(|text| !text.trim().is_empty());
            texts.map(str::to_owned).collect()
        };
        let named = texts(&ID_KEYS);
        let titles: Vec<_> = named
            .iter()
            .filter_map(|uuid| title_of(uuid.trim()))
            .map(first_line)
            .collect();
        if !titles.is_empty() {
            return titles.join(" → ");
        }
        let mut all = texts(&PREVIEW_KEYS);
        all.extend(texts(
            &fields.keys().map(String::as_str).collect::<Vec<_>>(),
        ));
        let words = all.iter().find(|text| !is_uuid(text.trim()));
        if let Some(text) = words.or(all.first()) {
            return first_line(text).to_owned();
        }
    }
    let line = first_line(input);
    title_of(line).unwrap_or(line).to_owned()
}

/// The name of a call: `mcp__cerbo__page_read` is "Page read", any other title
/// is the agent's own.
pub fn tool_label(title: &str) -> String {
    let tool = title.trim().strip_prefix("mcp__").and_then(|rest| {
        let (server, tool) = rest.rsplit_once("__")?;
        (!server.is_empty()).then_some(tool)
    });
    let words = tool.map(|tool| {
        tool.split(['_', '-'])
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    });
    let mut letters = words.as_deref().unwrap_or_default().chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => title.to_owned(),
    }
}

/// The input or output of an open call: JSON with indents, text as it is.
pub fn pretty(text: &str) -> String {
    parse_json(text)
        .and_then(|value| serde_json::to_string_pretty(&value).ok())
        .unwrap_or_else(|| text.to_owned())
}

/// What is drawn: an item, or tool calls that follow each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry<'a> {
    Item(&'a Item),
    /// The key is that of the first call, so it stays as calls are added.
    Tools(u64, Vec<&'a ToolCall>),
}

pub fn grouped(items: &[Item]) -> Vec<Entry<'_>> {
    let mut entries = Vec::new();
    for item in items {
        match (&item.body, entries.last_mut()) {
            (ItemBody::Tool(tool), Some(Entry::Tools(_, group))) => group.push(tool),
            (ItemBody::Tool(tool), _) => entries.push(Entry::Tools(item.key, vec![tool])),
            _ => entries.push(Entry::Item(item)),
        }
    }
    entries
}

/// The line of a group: "Page read · 3 calls" while one runs, "7 tool calls ·
/// 1 failed" after.
pub fn group_summary(tools: &[&ToolCall]) -> (ToolStatus, String) {
    let running = tools
        .iter()
        .rfind(|tool| tool.status == ToolStatus::Running);
    if let Some(tool) = running {
        let label = tool_label(&tool.title);
        let text = match tools.len() {
            1 => label,
            calls => format!("{label} · {calls} calls"),
        };
        return (ToolStatus::Running, text);
    }
    let calls = match tools.len() {
        1 => "1 tool call".to_owned(),
        calls => format!("{calls} tool calls"),
    };
    let failed = tools
        .iter()
        .filter(|tool| tool.status == ToolStatus::Failed)
        .count();
    match failed {
        0 => (ToolStatus::Done, calls),
        failed => (ToolStatus::Failed, format!("{calls} · {failed} failed")),
    }
}

#[cfg(test)]
mod tests;
