//! What Agilo tells the model: its system prompt and the person's message
//! (design D7).

use serde_json::{json, Value};
use std::path::Path;

/// The most of `AGENTS.md` put into the system prompt.
const AGENTS_MD_CHARS: usize = 64 * 1024;

/// Agilo's own soul (change `agilo-identity`): who it is, its values, how it
/// works. A `SOUL.md` at the vault root replaces it.
pub const DEFAULT_SOUL: &str = include_str!("SOUL.md");

/// The most of a vault's `SOUL.md`, and of one MCP server's instructions.
const SOUL_CHARS: usize = 32 * 1024;
const INSTRUCTIONS_CHARS: usize = 32 * 1024;

const SYSTEM: &str = "You are Agilo, the agent built into Cerbo, a knowledge base app. \
You work in one vault: a set of pages and other objects (databases, views, ontologies, memories). \
You reach it only through the tools you are given; the `cerbo__*` tools read, search and change the vault. \
Look things up with the tools instead of guessing, and say which pages you used. \
A change may wait for the person to approve it or be rejected: report what actually happened. \
When the person names or attaches an object, it comes as a cerbo:// link, in the text as [title](cerbo:///<uuid>): read it with the tools. \
Answer in the language of the person's message, briefly and plainly.";

/// What the session adds to the system prompt (change `agilo-identity`).
#[derive(Debug, Clone, Default)]
pub struct Extra<'a> {
    /// Each MCP server's `instructions`, by server name.
    pub instructions: &'a [(String, String)],
    /// The summary of the conversation before the last compaction.
    pub summary: Option<&'a str>,
    /// The session's facts, last in the prompt.
    pub facts: Option<&'a Facts>,
}

/// What Agilo knows about its session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub model: String,
    pub effort: Option<String>,
    /// The API's host (`openrouter.ai`, `127.0.0.1:8080`).
    pub api: String,
    pub window: Option<u64>,
    pub spent: u64,
    /// The machine Agilo works on.
    pub host: String,
    /// `YYYY-MM-DD`.
    pub today: String,
}

impl Facts {
    fn text(&self) -> String {
        let window = self.window.map_or("unknown".to_string(), |w| format!("{w} tokens"));
        format!(
            "## This session\n\n\
             - Model: {} (effort: {}), through the API at {}\n\
             - Context window: {window}; tokens spent in this session so far: {}\n\
             - Host: {}; you run in a sandbox the Cerbo daemon started there\n\
             - Today: {}",
            self.model,
            self.effort.as_deref().unwrap_or("the model's default"),
            self.api,
            self.spent,
            self.host,
            self.today,
        )
    }
}

/// The host of an API base URL: `https://openrouter.ai/api/v1` → `openrouter.ai`.
pub fn api_host(base_url: &str) -> String {
    let rest = base_url.split_once("://").map_or(base_url, |(_, r)| r);
    rest.split('/').next().unwrap_or_default().to_string()
}

/// The machine's name: the daemon's `CERBO_HOST` (the sandbox has a name of
/// its own), else the kernel's.
pub fn host_name() -> String {
    host_name_from(std::env::var("CERBO_HOST").ok(), std::fs::read_to_string("/proc/sys/kernel/hostname").ok())
}

fn host_name_from(env: Option<String>, kernel: Option<String>) -> String {
    [env, kernel].into_iter().flatten().map(|h| h.trim().to_string()).find(|h| !h.is_empty()).unwrap_or_else(|| "unknown".into())
}

/// `path`'s text, cut to `limit` characters, when it has any.
fn read_text(path: &Path, limit: usize) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let text: String = text.chars().take(limit).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The soul: the vault root's `SOUL.md` when it has text, else Agilo's own.
pub fn soul(cwd: &Path) -> String {
    read_text(&cwd.join("SOUL.md"), SOUL_CHARS).unwrap_or_else(|| DEFAULT_SOUL.trim().to_string())
}

/// The system prompt: Agilo's rules, its soul, the vault's `AGENTS.md` from
/// `cwd` when there is one, then what the session adds; the facts come last,
/// as they change every turn.
pub fn system_prompt(cwd: &Path, extra: &Extra) -> String {
    let mut prompt = SYSTEM.to_string();
    prompt.push_str("\n\n");
    prompt.push_str(&soul(cwd));
    if let Some(text) = read_text(&cwd.join("AGENTS.md"), AGENTS_MD_CHARS) {
        prompt.push_str("\n\nThe vault's AGENTS.md, instructions from its owner:\n\n");
        prompt.push_str(&text);
    }
    for (server, text) in extra.instructions {
        let text: String = text.chars().take(INSTRUCTIONS_CHARS).collect();
        if !text.trim().is_empty() {
            prompt.push_str(&format!("\n\nInstructions of the MCP server `{server}`:\n\n{}", text.trim()));
        }
    }
    if let Some(summary) = extra.summary.filter(|s| !s.trim().is_empty()) {
        prompt.push_str("\n\n## Summary of the earlier conversation\n\nYou wrote this when the context window was nearly full; the messages it covers are gone.\n\n");
        prompt.push_str(summary.trim());
    }
    if let Some(facts) = extra.facts {
        prompt.push_str("\n\n");
        prompt.push_str(&facts.text());
    }
    prompt
}

/// The text of an ACP prompt: text blocks as they are, a `resource_link` as
/// `<name>: <uri>`, an embedded `resource` as its URI and text.
pub fn prompt_text(blocks: &[Value]) -> String {
    let str_of = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    blocks
        .iter()
        .filter_map(|b| match b.get("type").and_then(Value::as_str) {
            Some("text") => Some(str_of(b, "text")),
            Some("resource_link") => {
                let (name, uri) = (str_of(b, "name"), str_of(b, "uri"));
                Some(if name.is_empty() || name == uri { uri } else { format!("{name}: {uri}") })
            }
            Some("resource") => {
                let r = b.get("resource").cloned().unwrap_or(Value::Null);
                let (uri, text) = (str_of(&r, "uri"), str_of(&r, "text"));
                Some(if text.is_empty() { uri } else { format!("{uri}\n```\n{text}\n```") })
            }
            _ => None,
        })
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

// ── Pictures (change `agent-attachments`, design D4) ─────────────────────────

/// What a picture counts for in the estimate of a conversation's tokens.
pub const PICTURE_TOKENS: u64 = 1000;

const SEEN: &str = "Attached picture: ";
const UNSEEN: &str = "Attached picture (you cannot see it, only its file): ";

/// A picture of a prompt: an ACP `image` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// The `file://` link of the stored file, or `unnamed` without one.
    pub uri: String,
    pub mime_type: String,
    /// Base64.
    pub data: String,
}

/// The pictures of an ACP prompt, in order.
pub fn pictures(blocks: &[Value]) -> Vec<Picture> {
    let str_of = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    blocks
        .iter()
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("image") && b.get("data").and_then(Value::as_str).is_some_and(|d| !d.is_empty()))
        .map(|b| {
            let uri = str_of(b, "uri");
            Picture { uri: if uri.is_empty() { "unnamed".to_string() } else { uri }, mime_type: str_of(b, "mimeType"), data: str_of(b, "data") }
        })
        .collect()
}

/// The `content` of a user message: the text alone, or, with pictures, the
/// text and each picture as a line that names it followed by the picture
/// itself. A model that does not see pictures gets the lines only.
pub fn user_content(text: &str, pictures: &[Picture], sees: bool) -> Value {
    if pictures.is_empty() {
        return Value::String(text.to_string());
    }
    if !sees {
        let mut lines: Vec<String> = if text.is_empty() { Vec::new() } else { vec![text.to_string()] };
        lines.extend(pictures.iter().map(|p| format!("{UNSEEN}{}", p.uri)));
        return Value::String(lines.join("\n\n"));
    }
    let mut parts = Vec::new();
    if !text.is_empty() {
        parts.push(json!({"type": "text", "text": text}));
    }
    for p in pictures {
        parts.push(json!({"type": "text", "text": format!("{SEEN}{}", p.uri)}));
        parts.push(json!({"type": "image_url", "image_url": {"url": format!("data:{};base64,{}", p.mime_type, p.data)}}));
    }
    Value::Array(parts)
}

fn is_picture(part: &Value) -> bool {
    part.get("type").and_then(Value::as_str) == Some("image_url")
}

/// Whether a conversation holds a picture.
pub fn has_pictures(messages: &[Value]) -> bool {
    messages.iter().any(|m| m.get("content").and_then(Value::as_array).is_some_and(|parts| parts.iter().any(is_picture)))
}

/// Take the pictures out of a conversation: each stays as the line that
/// names its file, and a message of text parts only becomes plain text.
pub fn strip_pictures(messages: &mut [Value]) {
    for m in messages.iter_mut() {
        let Some(parts) = m.get("content").and_then(Value::as_array) else { continue };
        if !parts.iter().any(is_picture) {
            continue;
        }
        let lines: Vec<String> = parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .map(|t| match t.strip_prefix(SEEN) {
                Some(uri) => format!("{UNSEEN}{uri}"),
                None => t.to_string(),
            })
            .collect();
        m["content"] = Value::String(lines.join("\n\n"));
    }
}

/// The text of a message's `content`: the string, or its text parts.
pub fn content_text(message: &Value) -> String {
    match message.get("content") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n\n"),
        _ => String::new(),
    }
}

/// `value` without the bytes of its pictures, and how many it held.
pub fn without_picture_bytes(value: &Value) -> (Value, u64) {
    match value {
        Value::Object(_) if is_picture(value) => (json!({"type": "image_url"}), 1),
        Value::Object(map) => {
            let mut count = 0;
            let out = map
                .iter()
                .map(|(k, v)| {
                    let (v, n) = without_picture_bytes(v);
                    count += n;
                    (k.clone(), v)
                })
                .collect();
            (Value::Object(out), count)
        }
        Value::Array(items) => {
            let mut count = 0;
            let out = items
                .iter()
                .map(|v| {
                    let (v, n) = without_picture_bytes(v);
                    count += n;
                    v
                })
                .collect();
            (Value::Array(out), count)
        }
        other => (other.clone(), 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn blocks_become_one_text() {
        let blocks = [
            json!({"type": "text", "text": "What is in this page?"}),
            json!({"type": "resource_link", "name": "Berlin", "uri": "cerbo://v/137"}),
            json!({"type": "resource", "resource": {"uri": "cerbo://v/1", "text": "a quote"}}),
            json!({"type": "image", "data": "..."}),
        ];
        assert_eq!(prompt_text(&blocks), "What is in this page?\n\nBerlin: cerbo://v/137\n\ncerbo://v/1\n```\na quote\n```");
    }

    #[test]
    fn agents_md_is_added_when_there_is_one() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!system_prompt(dir.path(), &Extra::default()).contains("AGENTS.md"));
        std::fs::write(dir.path().join("AGENTS.md"), "Tech pages go to Hardware.").unwrap();
        let prompt = system_prompt(dir.path(), &Extra::default());
        assert!(prompt.starts_with("You are Agilo"));
        assert!(prompt.ends_with("Tech pages go to Hardware."));
    }

    #[test]
    fn the_soul_is_agilos_own_unless_the_vault_has_one() {
        let dir = tempfile::tempdir().unwrap();
        let prompt = system_prompt(dir.path(), &Extra::default());
        assert!(prompt.contains("Scientific method and humanism"), "the default soul with its values");
        assert!(prompt.contains("cerbo__memory_read"));
        std::fs::write(dir.path().join("SOUL.md"), "  ").unwrap();
        assert!(system_prompt(dir.path(), &Extra::default()).contains("humanism"), "an empty SOUL.md is no soul");
        std::fs::write(dir.path().join("SOUL.md"), "You are terse and dry.").unwrap();
        let own = system_prompt(dir.path(), &Extra::default());
        assert!(own.contains("You are terse and dry."));
        assert!(!own.contains("humanism"));
    }

    #[test]
    fn instructions_summary_and_facts_come_after_the_vault_in_order() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("AGENTS.md"), "Owner rules.").unwrap();
        let instructions = vec![("cerbo".to_string(), "What you remember: Berlin trip (137)".to_string()), ("empty".into(), " ".into())];
        let facts = Facts {
            model: "x/think-137".into(),
            effort: None,
            api: api_host("https://openrouter.ai/api/v1"),
            window: Some(131072),
            spent: 9000,
            host: "beast".into(),
            today: "2026-12-20".into(),
        };
        let prompt = system_prompt(dir.path(), &Extra { instructions: &instructions, summary: Some("We planned a trip."), facts: Some(&facts) });
        let at = |needle: &str| prompt.find(needle).unwrap_or_else(|| panic!("{needle} missing in {prompt}"));
        assert!(at("Owner rules.") < at("MCP server `cerbo`"));
        assert!(at("Berlin trip (137)") < at("We planned a trip."));
        assert!(at("We planned a trip.") < at("## This session"));
        assert!(!prompt.contains("`empty`"));
        for fact in ["x/think-137", "the model's default", "openrouter.ai", "131072 tokens", "so far: 9000", "Host: beast", "2026-12-20"] {
            assert!(prompt[at("## This session")..].contains(fact), "{fact}");
        }
    }

    #[test]
    fn the_host_is_the_daemons_then_the_kernels() {
        assert_eq!(host_name_from(Some("beast".into()), Some("sandbox\n".into())), "beast");
        assert_eq!(host_name_from(Some(" ".into()), Some("sandbox\n".into())), "sandbox");
        assert_eq!(host_name_from(None, None), "unknown");
        assert_eq!(api_host("http://127.0.0.1:8080/v1"), "127.0.0.1:8080");
    }
    #[test]
    fn a_picture_is_parts_for_a_model_that_sees_and_a_line_for_one_that_does_not() {
        let blocks = vec![
            json!({"type": "text", "text": "what is this?"}),
            json!({"type": "image", "data": "iVBORw==", "mimeType": "image/png", "uri": "file:///s/1-shot.png"}),
            json!({"type": "image", "data": ""}),
        ];
        let found = pictures(&blocks);
        assert_eq!(found, vec![Picture { uri: "file:///s/1-shot.png".into(), mime_type: "image/png".into(), data: "iVBORw==".into() }]);
        assert_eq!(prompt_text(&blocks), "what is this?");
        assert_eq!(user_content("hi", &[], true), json!("hi"));
        let seen = user_content("what is this?", &found, true);
        assert_eq!(
            seen,
            json!([
                {"type": "text", "text": "what is this?"},
                {"type": "text", "text": "Attached picture: file:///s/1-shot.png"},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,iVBORw=="}},
            ])
        );
        let unseen = user_content("what is this?", &found, false);
        assert_eq!(unseen, json!("what is this?\n\nAttached picture (you cannot see it, only its file): file:///s/1-shot.png"));

        // Stripping a conversation gives what the blind model would have got.
        let mut messages = vec![json!({"role": "user", "content": seen}), json!({"role": "assistant", "content": "a cat"})];
        assert!(has_pictures(&messages));
        assert_eq!(content_text(&messages[0]), "what is this?\n\nAttached picture: file:///s/1-shot.png");
        let (lean, count) = without_picture_bytes(&Value::Array(messages.clone()));
        assert_eq!(count, 1);
        assert!(!lean.to_string().contains("iVBORw"));
        strip_pictures(&mut messages);
        assert!(!has_pictures(&messages));
        assert_eq!(messages[0]["content"], unseen);
        assert_eq!(messages[1]["content"], json!("a cat"));
    }

}
