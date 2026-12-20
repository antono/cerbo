//! What Agilo tells the model: its system prompt and the person's message
//! (design D7).

use serde_json::Value;
use std::path::Path;

/// The most of `AGENTS.md` put into the system prompt.
const AGENTS_MD_CHARS: usize = 64 * 1024;

const SYSTEM: &str = "You are Agilo, the agent built into Cerbo, a knowledge base app. \
You work in one vault: a set of pages and other objects (databases, views, ontologies, memories). \
You reach it only through the tools you are given; the `cerbo__*` tools read, search and change the vault. \
Look things up with the tools instead of guessing, and say which pages you used. \
A change may wait for the person to approve it or be rejected: report what actually happened. \
When the person names or attaches an object, it comes as a cerbo:// link, in the text as [title](cerbo:///<uuid>): read it with the tools. \
Answer in the language of the person's message, briefly and plainly.";

/// The system prompt, with the vault's `AGENTS.md` from `cwd` when there is one.
pub fn system_prompt(cwd: &Path) -> String {
    let mut prompt = SYSTEM.to_string();
    if let Ok(text) = std::fs::read_to_string(cwd.join("AGENTS.md")) {
        let text: String = text.chars().take(AGENTS_MD_CHARS).collect();
        if !text.trim().is_empty() {
            prompt.push_str("\n\nThe vault's AGENTS.md, instructions from its owner:\n\n");
            prompt.push_str(text.trim());
        }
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
        assert!(!system_prompt(dir.path()).contains("AGENTS.md"));
        std::fs::write(dir.path().join("AGENTS.md"), "Tech pages go to Hardware.").unwrap();
        let prompt = system_prompt(dir.path());
        assert!(prompt.starts_with("You are Agilo"));
        assert!(prompt.ends_with("Tech pages go to Hardware."));
    }
}
