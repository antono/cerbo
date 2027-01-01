//! What the text before the caret asks for: a link, an emoji or a type.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `[`: a whole link takes the place of it.
    Link,
    /// `](cerbo://`: only the address is written.
    Address,
    /// `:smi`
    Emoji,
    /// `[Berlin]{sch`
    Mention,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    pub kind: Kind,
    /// What a choice replaces.
    pub range: Range<usize>,
    /// What was typed to look for.
    pub query: String,
}

/// Patterns that match at the end of the text before the caret.
struct Patterns {
    address: Regex,
    single: Regex,
    emoji: Regex,
    mention: Regex,
    /// After it, `[` begins a task box.
    list_marker: Regex,
    fence: Regex,
    /// After the caret: the rest of a link whose text the caret is in.
    rest_of_link: Regex,
}

static PATTERNS: LazyLock<Patterns> = LazyLock::new(|| {
    let regex = |pattern| Regex::new(pattern).expect("a valid pattern");
    Patterns {
        address: regex(r"\[[^\]]*\]\((cerbo:///?([^)\s]*))$"),
        single: regex(r"\[([^\[\]]*)$"),
        // `10:30` and `https:` do not count.
        emoji: regex(r"(?:^|[^\w:])(:([\w+-]{2,}))$"),
        mention: regex(r"\[[^\[\]]+\]\{([A-Za-z_][\w.-]*)?$"),
        list_marker: regex(r"^\s*(?:>\s*)*(?:[-*+]|\d+[.)])\s+$"),
        fence: regex(r"^ {0,3}(?:`{3,}|~{3,})"),
        rest_of_link: regex(r"^[^\[\]]*\]\([^)]*\)"),
    }
});

/// What is asked for at `caret`. Only its line is read; whether that is code
/// is for the caller to know.
pub fn at(text: &str, caret: usize) -> Option<Trigger> {
    let start = text[..caret].rfind('\n').map_or(0, |i| i + 1);
    let end = text[caret..].find('\n').map_or(text.len(), |i| caret + i);
    let (before, after) = (&text[start..caret], &text[caret..end]);
    let (kind, from, until, query, sign) = in_line(before, after)?;
    if in_inline_code(&before[..sign]) || PATTERNS.fence.is_match(before) {
        return None;
    }
    Some(Trigger {
        kind,
        range: start + from..start + until,
        query: query.to_owned(),
    })
}

/// The kind, what it replaces in the line, the query, and where the sign for
/// it stands.
fn in_line<'a>(before: &'a str, after: &str) -> Option<(Kind, usize, usize, &'a str, usize)> {
    let p = &*PATTERNS;
    let caret = before.len();
    if let Some(found) = p.address.captures(before) {
        let from = found.get(1)?.start();
        let until = if after.starts_with(')') {
            caret + 1
        } else {
            caret
        };
        let query = found.get(2)?.as_str();
        return Some((Kind::Address, from, until, query, from));
    }
    if let Some(found) = p.single.captures(before) {
        let from = found.get(0)?.start();
        let query = found.get(1)?.as_str();
        // `![` begins a picture; `\[` and `[[` are only brackets.
        let slashes = before[..from].bytes().rev().take_while(|b| *b == b'\\');
        let other = before[..from].ends_with(['!', '[']) || slashes.count() % 2 == 1;
        let in_text = query.starts_with(char::is_whitespace)
            || p.list_marker.is_match(&before[..from])
            || p.rest_of_link.is_match(after);
        if !other && !in_text {
            return Some((Kind::Link, from, caret, query, from));
        }
    }
    if let Some(found) = p.emoji.captures(before) {
        let from = found.get(1)?.start();
        return Some((Kind::Emoji, from, caret, found.get(2)?.as_str(), from));
    }
    let found = p.mention.captures(before)?;
    let query = found.get(1).map_or("", |m| m.as_str());
    let sign = found.get(0)?.start();
    Some((Kind::Mention, caret - query.len(), caret, query, sign))
}

/// Whether the line goes on inside of backticks.
fn in_inline_code(line: &str) -> bool {
    let mut open = 0;
    let mut rest = line;
    while let Some(at) = rest.find('`') {
        let run = rest[at..].bytes().take_while(|b| *b == b'`').count();
        open = match open {
            0 => run,
            _ if open == run => 0,
            _ => open,
        };
        rest = &rest[at + run..];
    }
    open > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kind, what is replaced and the query for the caret at `|`.
    fn found(text: &str) -> Option<(Kind, String, String)> {
        let caret = text.find('|').expect("a caret");
        let text = text.replace('|', "");
        let trigger = at(&text, caret)?;
        Some((trigger.kind, text[trigger.range].to_owned(), trigger.query))
    }

    fn some(kind: Kind, replaced: &str, query: &str) -> Option<(Kind, String, String)> {
        Some((kind, replaced.to_owned(), query.to_owned()))
    }

    #[test]
    fn links() {
        use Kind::{Address, Link};
        assert_eq!(found("see [|"), some(Link, "[", ""));
        assert_eq!(found("a\nsee [Ber l|"), some(Link, "[Ber l", "Ber l"));
        assert_eq!(found(r"a \\[b|"), some(Link, "[b", "b"));
        assert_eq!(found("- a [b|"), some(Link, "[b", "b"));
        assert_eq!(found("[x](cerbo://|"), some(Address, "cerbo://", ""));
        assert_eq!(
            found("[x](cerbo:///No|"),
            some(Address, "cerbo:///No", "No")
        );
        assert_eq!(found("[x](cerbo://|) y"), some(Address, "cerbo://)", ""));
        for not in [
            "![|",
            r"\[|",
            "[ |",
            "- [|",
            "> 1. [|",
            "[b]|",
            "`[|",
            "``a`[|",
            "~~~[|",
            "[Ber|lin](u)",
            "[[|",
            "see [[ber|",
            "[[ber|]] x",
            "![[ber|",
            "[[a]|",
            "[\n|",
            "see |[",
        ] {
            assert_eq!(found(not), None, "{not}");
        }
        assert!(found("`a` [|").is_some());
    }

    #[test]
    fn emoji_and_mentions() {
        use Kind::{Emoji, Mention};
        assert_eq!(found(":sm|"), some(Emoji, ":sm", "sm"));
        assert_eq!(found("(:+1|"), some(Emoji, ":+1", "+1"));
        assert_eq!(found("[Berlin]{|"), some(Mention, "", ""));
        assert_eq!(found("[Berlin]{sch|"), some(Mention, "sch", "sch"));
        for not in [
            ":s|",
            "10:30|",
            "https:ab|",
            "a::ab|",
            "`:sm|",
            "[Berlin]{schema:|",
        ] {
            assert_eq!(found(not), None, "{not}");
        }
    }
}
