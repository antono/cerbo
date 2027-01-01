//! What cards show, and what a new one is like.

use std::sync::LazyLock;

use cerbo_core::canvas::{Node, NodeType};
use regex::Regex;
use rune::Color;
use serde_json::json;

/// The six preset colours of JSON Canvas, for the light and the dark theme:
/// red, orange, yellow, green, cyan, purple.
const LIGHT: [u32; 6] = [0xef4444, 0xf97316, 0xeab308, 0x22c55e, 0x06b6d4, 0xa855f7];
const DARK: [u32; 6] = [0xf87171, 0xfb923c, 0xfacc15, 0x4ade80, 0x22d3ee, 0xc084fc];

/// A stored colour: `"1"` to `"6"`, or a hex colour. Anything else is none.
pub fn colour(stored: Option<&str>, dark: bool) -> Option<Color> {
    let stored = stored?;
    if let Some(digits) = stored.strip_prefix('#') {
        return hex(digits);
    }
    let at = stored.parse::<usize>().ok()?.checked_sub(1)?;
    let presets = if dark { DARK } else { LIGHT };
    presets.get(at).map(|rgb| Color::srgb(*rgb))
}

/// `rgb`, `rgba`, `rrggbb` or `rrggbbaa`.
fn hex(digits: &str) -> Option<Color> {
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let long: String = match digits.len() {
        3 | 4 => digits.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => digits.to_owned(),
        _ => return None,
    };
    let part = |at: usize| u8::from_str_radix(long.get(at..at + 2).unwrap_or("ff"), 16);
    let rgb = u32::from_str_radix(&long[..6], 16).ok()?;
    let alpha = f32::from(part(6).ok()?) / 255.0;
    Some(Color::srgb(rgb).alpha(alpha))
}

/// The longest start of a note that its card shows.
const EXCERPT: usize = 280;

/// The start of a note as plain text, without its first heading when that only
/// repeats the title.
pub fn excerpt(markdown: &str, title: &str) -> String {
    shortened(&plain(markdown, title), EXCERPT)
}

fn plain(markdown: &str, title: &str) -> String {
    static HEADING: LazyLock<Regex> = LazyLock::new(|| regex(r"^\s*#\s+(.*)\n?"));
    static CODE: LazyLock<Regex> = LazyLock::new(|| regex(r"(?s)```.*?(?:```|$)"));
    static PICTURE: LazyLock<Regex> = LazyLock::new(|| regex(r"!\[[^\]]*\]\([^)]*\)"));
    static LINK: LazyLock<Regex> = LazyLock::new(|| regex(r"\[([^\]]*)\]\([^)]*\)"));
    static MARK: LazyLock<Regex> = LazyLock::new(|| {
        regex(r"(?m)^[ \t]{0,3}(?:#{1,6}\s+|>\s?|[-*+]\s+(?:\[[ xX]\]\s+)?|\d+[.)]\s+)")
    });
    let mut text = without_frontmatter(markdown);
    if let Some(first) = HEADING.captures(text)
        && first[1].trim() == title.trim()
    {
        text = &text[first[0].len()..];
    }
    let text = CODE.replace_all(text, " ");
    let text = PICTURE.replace_all(&text, " ");
    let text = LINK.replace_all(&text, "$1");
    let text = MARK.replace_all(&text, "");
    let text = text.replace(['*', '_', '~', '`'], "");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a valid pattern")
}

fn without_frontmatter(markdown: &str) -> &str {
    let rest = markdown.strip_prefix("---\n");
    let rest = rest.and_then(|rest| rest.split_once("\n---\n"));
    rest.map_or(markdown, |(_, rest)| rest)
}

/// At most `max` characters, cut at a word if one ends near the end.
fn shortened(text: &str, max: usize) -> String {
    let Some((end, _)) = text.char_indices().nth(max) else {
        return text.to_owned();
    };
    let cut = &text[..end];
    let at_word = cut.rsplit_once(' ').map(|(start, _)| start);
    let near = |start: &&str| start.chars().count() * 10 > max * 6;
    let cut = at_word.filter(near).unwrap_or(cut);
    format!("{}…", cut.trim_end())
}

/// The host of an address, the way a link card names it.
pub fn host(url: &str) -> &str {
    let after = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = after.split(['/', '?', '#']).next().unwrap_or(after);
    host.rsplit_once('@').map_or(host, |(_, host)| host)
}

/// The address to store for what was typed: `https://` goes before one without
/// a scheme. None for nothing, or for words.
pub fn address(typed: &str) -> Option<String> {
    let typed = typed.trim();
    if typed.is_empty() || typed.contains(char::is_whitespace) {
        return None;
    }
    let scheme = typed.split_once(':').map(|(scheme, _)| scheme);
    let is_scheme = scheme.is_some_and(|s| {
        s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    });
    Some(if is_scheme {
        typed.to_owned()
    } else {
        format!("https://{typed}")
    })
}

/// What a new card holds.
pub enum New {
    Text(String),
    Object(String),
    Link(String),
}

/// A new card with its middle at `middle`.
pub fn new_card(new: New, middle: [f64; 2], id: String) -> Node {
    let (kind, field, value, [width, height]) = match new {
        New::Text(text) => {
            let height = text_height(&text);
            (NodeType::Text, "text", text, [250.0, height])
        }
        New::Object(uuid) => {
            let file = format!("cerbo:///{uuid}");
            (NodeType::File, "file", file, [320.0, 200.0])
        }
        New::Link(url) => (NodeType::Link, "url", url, [320.0, 100.0]),
    };
    let node = json!({
        "id": id,
        "type": kind,
        "x": (middle[0] - width / 2.0).round(),
        "y": (middle[1] - height / 2.0).round(),
        "width": width,
        "height": height,
        field: value,
    });
    serde_json::from_value(node).expect("a card")
}

/// A line of the card for each line of the text, within bounds.
fn text_height(text: &str) -> f64 {
    let lines = text
        .split('\n')
        .map(|l| l.chars().count().div_ceil(32).max(1));
    let lines: usize = lines.sum();
    (24.0 * lines as f64 + 36.0).clamp(60.0, 400.0)
}

/// 16 hex digits, like those core makes.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..16].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_colours() {
        assert_eq!(colour(Some("1"), false), Some(Color::srgb(0xef4444)));
        assert_eq!(colour(Some("6"), true), Some(Color::srgb(0xc084fc)));
        assert_eq!(colour(Some("#F00"), false), Some(Color::srgb(0xff0000)));
        assert_eq!(colour(Some("#00ff00"), true), Some(Color::srgb(0x00ff00)));
        let half = colour(Some("#00ff0080"), true).unwrap();
        assert!((half.a - 0.5).abs() < 0.01);
        for other in [
            None,
            Some("7"),
            Some("0"),
            Some("red"),
            Some("#12345"),
            Some("#é12"),
        ] {
            assert_eq!(colour(other, false), None, "{other:?}");
        }
    }

    #[test]
    fn the_start_of_a_note() {
        let note = "---\na: b\n---\n# Dashin\n\nMet **Ann** at [the fair](https://example.org).\n\n\
                    ```\ncode\n```\n![x](y.png)\n- [ ] call [[Bob|him]]\n";
        assert_eq!(
            excerpt(note, "Dashin"),
            "Met Ann at the fair. call [[Bob|him]]"
        );
        assert_eq!(excerpt("# Plan\n\nStep one", "Dashin"), "Plan Step one");
        let long = shortened(&"word ".repeat(137), 40);
        assert!(long.ends_with("word…") && long.chars().count() <= 41);
    }

    #[test]
    fn typed_addresses() {
        assert_eq!(
            address(" example.org ").as_deref(),
            Some("https://example.org")
        );
        for whole in ["http://example.org/a", "mailto:ann@example.org"] {
            assert_eq!(address(whole).as_deref(), Some(whole));
        }
        assert_eq!((address(" "), address("two words")), (None, None));
        assert_eq!(host("https://ann@example.org:137/a?b"), "example.org:137");
    }

    #[test]
    fn new_cards() {
        let card = new_card(New::Text("Idea".into()), [137.4, 0.0], new_id());
        assert_eq!(
            [card.x, card.y, card.width, card.height],
            [12.0, -30.0, 250.0, 60.0]
        );
        assert_eq!((card.text.as_deref(), card.id.len()), (Some("Idea"), 16));
        assert_eq!(text_height("a\nb\nc\nd"), 132.0);
        assert_eq!(text_height(&"x\n".repeat(137)), 400.0);
    }
}
