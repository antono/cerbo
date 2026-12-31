//! How a tool call reads: its name in words, what it works on, its state.

use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    pub title: String,
    pub kind: String,
    /// As the agent said it; see [`ToolCall::status`].
    pub status: String,
    pub input: Option<String>,
    pub output: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Running,
    Done,
    Failed,
}

fn status_of(status: &str) -> Status {
    match status {
        "completed" | "done" => Status::Done,
        "failed" | "error" | "cancelled" => Status::Failed,
        _ => Status::Running,
    }
}

/// A finished call stays finished: Claude reports "Compact conversation"
/// running again afterwards, which would spin its group forever.
pub fn kept_status<'a>(old: &'a str, new: &'a str) -> &'a str {
    if status_of(old) != Status::Running && status_of(new) == Status::Running { old } else { new }
}

impl ToolCall {
    pub fn status(&self) -> Status {
        status_of(&self.status)
    }

    /// `mcp__cerbo__page_read` reads "Page read"; any other title is the
    /// agent's own.
    pub fn label(&self) -> String {
        let tool = self.title.trim().strip_prefix("mcp__").and_then(|t| t.rsplit_once("__"));
        let words = tool
            .filter(|(server, _)| !server.is_empty())
            .map(|(_, tool)| tool.split(['_', '-', ' ']).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
        match words.as_deref().map(|w| (w, w.chars().next())) {
            Some((words, Some(first))) => first.to_uppercase().chain(words.chars().skip(1)).collect(),
            _ => self.title.clone(),
        }
    }

    /// One line on what the call works on, for people: objects by their
    /// titles, and a bare UUID only when there is nothing else.
    pub fn preview(&self, title_of: impl Fn(&str) -> Option<String>) -> String {
        let Some(input) = self.input.as_deref() else { return String::new() };
        if let Some(Value::Object(fields)) = json(input) {
            let text = |key: &&str| fields.get(*key)?.as_str().map(str::trim).filter(|t| !t.is_empty());
            let titles: Vec<String> = OBJECTS.iter().filter_map(text).filter_map(&title_of).collect();
            if !titles.is_empty() {
                return titles.iter().map(|t| first_line(t)).collect::<Vec<_>>().join(" → ");
            }
            let any = fields.values().filter_map(Value::as_str).map(str::trim).filter(|t| !t.is_empty());
            let all: Vec<&str> = TELLING.iter().filter_map(text).chain(any).collect();
            if let Some(best) = all.iter().find(|t| !is_uuid(t)).or(all.first()) {
                return first_line(best).into();
            }
        }
        let line = first_line(input);
        Some(line).filter(|l| is_uuid(l)).and_then(title_of).unwrap_or_else(|| line.into())
    }
}

/// Input fields that name an object of the vault, as Cerbo's tools do.
const OBJECTS: [&str; 5] = ["page", "view", "object", "from", "to"];
/// Input fields that say best what a call is about.
const TELLING: [&str; 11] =
    ["command", "cmd", "file_path", "path", "filePath", "page", "url", "query", "pattern", "title", "description"];

fn json(text: &str) -> Option<Value> {
    let text = text.trim();
    text.starts_with(['{', '[']).then(|| serde_json::from_str(text).ok())?
}

fn first_line(text: &str) -> &str {
    text.trim().lines().next().unwrap_or("")
}

pub fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// JSON indented, its fields in the order the agent wrote them; other text as
/// it is.
pub fn pretty(text: &str) -> String {
    if json(text).is_none() {
        return text.into();
    }
    let (mut out, mut depth, mut quoted, mut escaped) = (String::with_capacity(text.len() * 2), 0, false, false);
    let line = |out: &mut String, depth: usize| {
        out.push('\n');
        out.push_str(&"  ".repeat(depth));
    };
    let mut chars = text.trim().chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            out.push(c);
            quoted = escaped || c != '"';
            escaped = !escaped && c == '\\';
            continue;
        }
        match c {
            '{' | '[' => {
                out.push(c);
                while chars.next_if(|c| c.is_ascii_whitespace()).is_some() {}
                if let Some(end) = chars.next_if(|c| matches!(c, '}' | ']')) {
                    out.push(end);
                } else {
                    depth += 1;
                    line(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth -= 1;
                line(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(c);
                line(&mut out, depth);
            }
            ':' => out.push_str(": "),
            c if c.is_ascii_whitespace() => {}
            c => {
                quoted = c == '"';
                out.push(c);
            }
        }
    }
    out
}

/// One line of a group: a call, or what the agent thought in between.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Call(ToolCall),
    Thought(String),
}

/// The first line of a thought, without the marks of bold text.
pub fn thought_preview(text: &str) -> String {
    first_line(text).replace("**", "")
}

/// The line of a group of steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub status: Status,
    /// Of its tool calls; its thoughts are not counted.
    pub calls: usize,
    pub text: String,
}

/// "Read page · 3 calls" while one runs, "7 tool calls · 1 failed" after.
/// `thinking`: the newest step is a thought the agent is still in.
pub fn summary(steps: &[Step], thinking: bool) -> Summary {
    let calls: Vec<&ToolCall> = steps
        .iter()
        .filter_map(|s| match s {
            Step::Call(call) => Some(call),
            Step::Thought(_) => None,
        })
        .collect();
    let count = calls.len();
    if let Some(running) = calls.iter().rfind(|c| c.status() == Status::Running) {
        let label = running.label();
        let text = if count == 1 { label } else { format!("{label} · {count} calls") };
        return Summary { status: Status::Running, calls: count, text };
    }
    let busy = if thinking { Status::Running } else { Status::Done };
    match (count, thinking) {
        (0, _) => return Summary { status: busy, calls: 0, text: "Thinking".into() },
        (1, true) => return Summary { status: busy, calls: 1, text: "Thinking · 1 call".into() },
        (_, true) => return Summary { status: busy, calls: count, text: format!("Thinking · {count} calls") },
        _ => {}
    }
    let failed = calls.iter().filter(|c| c.status() == Status::Failed).count();
    let done = if count == 1 { "1 tool call".into() } else { format!("{count} tool calls") };
    match failed {
        0 => Summary { status: Status::Done, calls: count, text: done },
        _ => Summary { status: Status::Failed, calls: count, text: format!("{done} · {failed} failed") },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PAGE: &str = "00000000-0000-4000-8000-000000000137";
    const OTHER: &str = "11111111-1111-4111-8111-111111111137";
    const UNKNOWN: &str = "33333333-3333-4333-8333-333333333137";

    fn title_of(id: &str) -> Option<String> {
        [(PAGE, "Vendor onboarding"), (OTHER, "Pricing")].iter().find(|(u, _)| *u == id).map(|(_, t)| (*t).into())
    }

    fn preview(input: &str) -> String {
        ToolCall { input: Some(input.into()), ..Default::default() }.preview(title_of)
    }

    fn call(title: &str, status: &str) -> ToolCall {
        ToolCall { title: title.into(), status: status.into(), ..Default::default() }
    }

    #[test]
    fn a_row_shows_the_field_that_says_most() {
        assert_eq!(preview(r#"{"description":"x","command":"ls -la\nmore"}"#), "ls -la");
        assert_eq!(preview(r#"{"file_path":"/a/b.md","limit":137}"#), "/a/b.md");
        assert_eq!(preview(r#"{"n":137,"other":"first string"}"#), "first string");
        assert_eq!(preview("plain text\nsecond"), "plain text");
        assert_eq!(ToolCall::default().preview(title_of), "");
    }

    #[test]
    fn objects_show_by_their_titles() {
        assert_eq!(preview(&json!({"page": PAGE, "content": "x"}).to_string()), "Vendor onboarding");
        assert_eq!(preview(&json!({"from": PAGE, "to": OTHER}).to_string()), "Vendor onboarding → Pricing");
        assert_eq!(preview(&json!({"object": PAGE, "limit": 137}).to_string()), "Vendor onboarding");
        assert_eq!(preview(PAGE), "Vendor onboarding");
        assert_eq!(preview(&json!({"view": UNKNOWN, "title": "New name"}).to_string()), "New name");
        assert_eq!(preview(&json!({"page": UNKNOWN}).to_string()), UNKNOWN);
    }

    #[test]
    fn an_mcp_tool_is_named_in_words() {
        let label = |title: &str| call(title, "").label();
        assert_eq!(label("mcp__cerbo__page_read"), "Page read");
        assert_eq!(label("mcp__plugin_hm_hub__cerbo-edit_page"), "Cerbo edit page");
        assert_eq!(label("Look at the page"), "Look at the page");
        assert_eq!(label("read_page"), "read_page");
        assert_eq!(label("mcp__x"), "mcp__x");
    }

    #[test]
    fn json_is_indented_in_its_own_order() {
        assert_eq!(pretty(r#"{"b":137,"a":[]}"#), "{\n  \"b\": 137,\n  \"a\": []\n}");
        let text = r#"{ "t" : "a,\"{b}:\\", "l":[1, {"x":null}] }"#;
        let same: Value = serde_json::from_str(&pretty(text)).unwrap();
        assert_eq!(same, serde_json::from_str::<Value>(text).unwrap());
        assert_eq!(pretty("{not json"), "{not json");
        assert_eq!(pretty("hello"), "hello");
    }

    #[test]
    fn a_group_names_the_running_call_then_counts() {
        let done = || call("mcp__cerbo__read_page", "completed");
        let steps = |calls: &[ToolCall]| calls.iter().cloned().map(Step::Call).collect::<Vec<_>>();
        let text = |calls: &[ToolCall]| summary(&steps(calls), false).text;
        assert_eq!(text(&[done(), done(), call("mcp__cerbo__search_text", "in_progress")]), "Search text · 3 calls");
        assert_eq!(text(&[call("mcp__cerbo__read_page", "pending")]), "Read page");
        assert_eq!(text(&[done()]), "1 tool call");
        let all = summary(&steps(&[done(), done(), call("x", "failed")]), false);
        assert_eq!(all, Summary { status: Status::Failed, calls: 3, text: "3 tool calls · 1 failed".into() });
    }

    #[test]
    fn thoughts_are_told_but_not_counted() {
        let thought = || Step::Thought("Hm".into());
        let done = || Step::Call(call("mcp__cerbo__page_list", "completed"));
        let of = |steps: &[Step], thinking| {
            let s = summary(steps, thinking);
            (s.status, s.calls, s.text)
        };
        assert_eq!(of(&[thought()], true), (Status::Running, 0, "Thinking".into()));
        assert_eq!(of(&[thought()], false), (Status::Done, 0, "Thinking".into()));
        assert_eq!(of(&[thought(), done(), thought()], true), (Status::Running, 1, "Thinking · 1 call".into()));
        assert_eq!(of(&[done(), done(), thought()], true), (Status::Running, 2, "Thinking · 2 calls".into()));
        assert_eq!(of(&[thought(), done(), thought(), done()], false), (Status::Done, 2, "2 tool calls".into()));
        let running = Step::Call(call("mcp__cerbo__page_read", "in_progress"));
        assert_eq!(of(&[thought(), done(), running], false), (Status::Running, 2, "Page read · 2 calls".into()));
        assert_eq!(thought_preview("**First** of all\n\nLook at 137 pages."), "First of all");
    }
}
