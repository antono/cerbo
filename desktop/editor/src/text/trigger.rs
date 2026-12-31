//! Which picker wants to open at the caret: links (`[`, `[[`, `](cerbo://`),
//! emoji (`:smi`) and annotation prefixes (`[Berlin]{sch`). Only the caret's
//! line is read, and for a fenced block the lines above it.

use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `[` or `[[`.
    Link,
    /// `](cerbo://`: only the address is completed.
    Address,
    Emoji,
    Prefix,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    pub kind: Kind,
    /// Where the text begins that the choice replaces, up to the caret.
    pub start: usize,
    pub query: String,
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a constant pattern")
}

static WIKILINK: LazyLock<Regex> = LazyLock::new(|| re(r"\[\[([^\]\[\n]*)$"));
/// A third `/` is not part of the query.
static ADDRESS: LazyLock<Regex> = LazyLock::new(|| re(r"\[[^\]]*\]\((cerbo:///?([^)\s]*))$"));
static SINGLE: LazyLock<Regex> = LazyLock::new(|| re(r"\[([^\[\]]*)$"));
/// After this a `[` begins a task box.
static LIST_MARKER: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(?:>\s*)*(?:[-*+]|\d+[.)])\s+$"));
/// The caret is in the label of a complete link.
static LABEL_OF_LINK: LazyLock<Regex> = LazyLock::new(|| re(r"^[^\[\]\n]*\]\([^)\n]*\)"));
/// Not in `10:30` or `https://`.
static EMOJI: LazyLock<Regex> = LazyLock::new(|| re(r"(?:^|[^\w:])(:([\w+-]{2,}))$"));
static PREFIX: LazyLock<Regex> = LazyLock::new(|| re(r"\[[^\[\]\n]+\]\{([A-Za-z_][\w.-]*)?$"));
static FENCE: LazyLock<Regex> = LazyLock::new(|| re(r"^ {0,3}(`{3,}|~{3,})"));
static CLOSING: LazyLock<Regex> = LazyLock::new(|| re(r"^ {0,3}(`{3,}|~{3,})[ \t]*$"));

/// The picker for a caret at byte `caret` of `text`.
pub fn detect(text: &str, caret: usize) -> Option<Trigger> {
    let line_start = text[..caret].rfind('\n').map_or(0, |n| n + 1);
    let line = &text[line_start..caret];
    let after = text[caret..].split('\n').next().unwrap_or("");
    let (trigger, begins) = on_line(line, after)?;
    let code = in_inline_code(line, begins) || FENCE.is_match(line) || in_fence(&text[..line_start]);
    (!code).then_some(Trigger { start: line_start + trigger.start, ..trigger })
}

/// The trigger, and where the construct begins that must not be in code.
fn on_line(line: &str, after: &str) -> Option<(Trigger, usize)> {
    let found = |kind, start, query: &str| Trigger { kind, start, query: query.into() };
    if let Some(m) = WIKILINK.captures(line) {
        let at = m.get(0)?.start();
        return Some((found(Kind::Link, at, &m[1]), at));
    }
    if let Some(m) = ADDRESS.captures(line) {
        let at = m.get(1)?.start();
        return Some((found(Kind::Address, at, &m[2]), at - 2));
    }
    if let Some(m) = SINGLE.captures(line) {
        let at = m.get(0)?.start();
        let blocked = line[..at].ends_with('!')
            || is_escaped(line, at)
            || m[1].starts_with(char::is_whitespace)
            || LIST_MARKER.is_match(&line[..at])
            || LABEL_OF_LINK.is_match(after);
        return (!blocked).then(|| (found(Kind::Link, at, &m[1]), at));
    }
    if let Some(m) = EMOJI.captures(line) {
        let at = m.get(1)?.start();
        return Some((found(Kind::Emoji, at, &m[2]), at));
    }
    let m = PREFIX.captures(line)?;
    let query = m.get(1).map_or("", |q| q.as_str());
    Some((found(Kind::Prefix, line.len() - query.len(), query), m.get(0)?.start()))
}

/// Whether an odd number of backslashes stands before `at`.
fn is_escaped(line: &str, at: usize) -> bool {
    line[..at].bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 1
}

fn in_inline_code(line: &str, at: usize) -> bool {
    let bytes = &line.as_bytes()[..at];
    let (mut open, mut i) = (0, 0);
    while i < bytes.len() {
        let run = bytes[i..].iter().take_while(|b| **b == b'`').count();
        if run > 0 {
            open = match open {
                0 => run,
                n if n == run => 0,
                n => n,
            };
        }
        i += run.max(1);
    }
    open > 0
}

/// Whether the line after `above` is in a fenced block.
fn in_fence(above: &str) -> bool {
    let mut open: Option<&str> = None;
    for line in above.lines() {
        // The patterns only for lines that can match.
        if !line.trim_start_matches(' ').starts_with(['`', '~']) {
            continue;
        }
        match open {
            None => open = FENCE.captures(line).and_then(|m| m.get(1)).map(|m| m.as_str()),
            Some(fence) => {
                let closes = CLOSING.captures(line).is_some_and(|m| m[1].starts_with(fence));
                if closes {
                    open = None;
                }
            }
        }
    }
    open.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Option<Trigger> {
        detect(text, text.len())
    }

    fn found(kind: Kind, start: usize, query: &str) -> Option<Trigger> {
        Some(Trigger { kind, start, query: query.into() })
    }

    #[test]
    fn a_bracket_in_ordinary_text_opens() {
        assert_eq!(at("See ["), found(Kind::Link, 4, ""));
        assert_eq!(at("See [ber"), found(Kind::Link, 4, "ber"));
        assert_eq!(at("[Berlin Wall"), found(Kind::Link, 0, "Berlin Wall"));
        assert_eq!(at("See [[Ber"), found(Kind::Link, 4, "Ber"));
        assert_eq!(at("- [[Ber"), found(Kind::Link, 2, "Ber"));
        assert_eq!(at("- [ ] buy [mi"), found(Kind::Link, 10, "mi"));
        assert_eq!(at("Größe [ü"), found(Kind::Link, "Größe ".len(), "ü"));
    }

    #[test]
    fn an_address_opens_while_it_is_typed() {
        for text in ["x [Berlin](cerbo://ber", "x [Berlin](cerbo:///ber"] {
            assert_eq!(at(text), found(Kind::Address, 11, "ber"));
        }
        assert_eq!(at("see [x [Berlin](cerbo://ber"), found(Kind::Address, 16, "ber"));
        assert_eq!(at("`x` [a [B](cerbo://b"), found(Kind::Address, 11, "b"));
        assert_eq!(at("`[a](cerbo://b"), None);
        assert_eq!(at("[Berlin](cerbo://ber)"), None);
    }

    #[test]
    fn pictures_escapes_and_task_boxes_do_not_open() {
        for text in ["![", "![alt", "\\[", "a \\\\\\[x", "a [ ", "a [ber]", "intro\n- ["] {
            assert_eq!(at(text), None, "{text}");
        }
        assert_eq!(at("a \\\\[x"), found(Kind::Link, 4, "x"));
        for prefix in ["- ", "* ", "+ ", "1. ", "12) ", "  - ", "> - "] {
            assert_eq!(at(&format!("{prefix}[")), None);
            assert_eq!(at(&format!("{prefix}[x")), None);
        }
        assert!(at("a [New Y").is_some());
    }

    #[test]
    fn the_label_of_a_complete_link_does_not_open() {
        let text = "see [Berlin](cerbo:///u1) now";
        assert_eq!(detect(text, "see [Ber".len()), None);
        assert_eq!(detect(text, "see [".len()), None);
        assert_eq!(detect("see [Ber and more", 8), found(Kind::Link, 4, "Ber"));
        assert_eq!(detect("see [Ber\n](cerbo:///u1)", 8), found(Kind::Link, 4, "Ber"));
    }

    #[test]
    fn code_does_not_open() {
        for text in [
            "`code [",
            "``a ` [",
            "`[[x",
            "```\nconst a = [",
            "~~~ts\nx\na[",
            "```ts[",
            "````\n```\nx[",
            "```\n```ts\nx [",
            "`:smi",
            "```\n:smi",
        ] {
            assert_eq!(at(text), None, "{text}");
        }
        assert_eq!(at("`code` and ["), found(Kind::Link, 11, ""));
        assert_eq!(at("```\ncode\n```\ntext ["), found(Kind::Link, 18, ""));
        assert_eq!(at("```\n```  \nx ["), found(Kind::Link, 12, ""));
    }

    #[test]
    fn only_the_carets_line_counts() {
        assert_eq!(at("[open\nnext line"), None);
        assert_eq!(detect("one [two\nthree [fo", 8), found(Kind::Link, 4, "two"));
    }

    #[test]
    fn emoji_from_two_characters() {
        assert_eq!(at("hi :smi"), found(Kind::Emoji, 3, "smi"));
        assert_eq!(at(":+1"), found(Kind::Emoji, 0, "+1"));
        for text in ["a :s", "at 10:30", "see https://example"] {
            assert_eq!(at(text), None, "{text}");
        }
    }

    #[test]
    fn a_prefix_until_its_colon() {
        assert_eq!(at("[Berlin]{"), found(Kind::Prefix, 9, ""));
        assert_eq!(at("x [Berlin]{sch"), found(Kind::Prefix, 11, "sch"));
        assert_eq!(at("[Berlin]{schema:"), None);
        assert_eq!(at("{sch"), None);
    }
}
