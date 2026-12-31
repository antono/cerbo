//! What cards and edges say, as text.

use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

macro_rules! re {
    ($pattern:literal) => {{
        static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).expect("a valid pattern"));
        &*RE
    }};
}

/// The colour of a card or an edge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Colour {
    /// One of the six colours of JSON Canvas, 1 to 6.
    Preset(u8),
    /// `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`.
    Hex(String),
}

/// The colour stored as `value`; `None` for anything JSON Canvas does not have.
pub fn colour(value: Option<&str>) -> Option<Colour> {
    let value = value?;
    if let [n @ b'1'..=b'6'] = value.as_bytes() {
        return Some(Colour::Preset(n - b'0'));
    }
    re!(r"(?i)^#(?:[0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$")
        .is_match(value)
        .then(|| Colour::Hex(value.into()))
}

/// The object of this vault that a `file` card names.
pub fn file_uuid(file: Option<&str>, vault: &str) -> Option<String> {
    cerbo_core::uri::object_uuid_in(file?, vault)
}

/// The longest start of a note an object card shows, in characters.
pub const EXCERPT: usize = 280;

/// The start of a note as plain text, without a first heading that repeats
/// the title, cut at a word.
pub fn excerpt(markdown: &str, title: &str, max: usize) -> String {
    let mut text = re!(r"^---\n(?s:.*?)\n---\n").replace(markdown, "").into_owned();
    let heading = re!(r"^\s*#[^\S\n]+([^\n]*)\n?");
    if let Some(first) = heading.captures(&text)
        && first[1].trim() == title.trim()
    {
        text = text[first[0].len()..].to_owned();
    }
    let text = re!(r"```(?s:.*?)(?:```|$)").replace_all(&text, " ");
    let text = re!(r"!\[[^\]]*\]\([^)]*\)").replace_all(&text, " ");
    let text = re!(r"\[\[([^\]|]*)(?:\|([^\]]*))?\]\]").replace_all(&text, |c: &regex::Captures| {
        c.get(2).unwrap_or_else(|| c.get(1).expect("the target")).as_str().to_owned()
    });
    let text = re!(r"\[([^\]]*)\]\([^)]*\)").replace_all(&text, "$1");
    let text = re!(r"(?m)^\s{0,3}(?:#{1,6}\s+|>\s?|[-*+]\s+(?:\[[ xX]\]\s+)?|\d+[.)]\s+)").replace_all(&text, "");
    let text = text.replace(['*', '_', '~', '`'], "");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some((end, _)) = text.char_indices().nth(max) else { return text };
    let cut = &text[..end];
    let word = cut.rfind(' ').filter(|at| cut[..*at].chars().count() * 10 > max * 6);
    format!("{}…", word.map_or(cut, |at| &cut[..at]).trim_end())
}

/// The property an edge's label names, by the rule of core's graph: a full
/// `http(s)://` IRI, bare or in `<…>`, or `prefix:local` with a known prefix.
pub fn label_iri(label: &str, prefixes: &BTreeMap<String, String>) -> Option<String> {
    let text = label.trim();
    let bare = text.strip_prefix('<').and_then(|t| t.strip_suffix('>')).unwrap_or(text);
    if bare.starts_with("http://") || bare.starts_with("https://") {
        let bad = |c: char| c.is_whitespace() || "<>\"{}|^`\\".contains(c);
        return (!bare.contains(bad)).then(|| bare.into());
    }
    let (prefix, local) = text.split_once(':')?;
    if prefix.is_empty() || local.is_empty() || local.contains(char::is_whitespace) {
        return None;
    }
    prefixes.get(prefix).map(|namespace| format!("{namespace}{local}"))
}

/// The web address stored for what was typed: `https://` goes before one
/// without a scheme. `None` for nothing, or with a space in it.
pub fn web_address(typed: &str) -> Option<String> {
    let text = typed.trim();
    if text.is_empty() || text.contains(char::is_whitespace) {
        return None;
    }
    Some(if re!(r"(?i)^[a-z][a-z0-9+.-]*:").is_match(text) { text.into() } else { format!("https://{text}") })
}

/// The host of an address, or the address itself.
pub fn host(url: &str) -> String {
    let parsed = gtk::glib::Uri::parse(url, gtk::glib::UriFlags::NONE).ok();
    parsed.and_then(|u| u.host()).filter(|h| !h.is_empty()).map_or_else(|| url.to_owned(), Into::into)
}

/// The height a new text card needs, about one line per 32 characters.
pub fn text_card_height(text: &str) -> f64 {
    let lines: usize = text.split('\n').map(|line| line.chars().count().div_ceil(32).max(1)).sum();
    (24 * lines + 36).clamp(60, 400) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "0137ab00-0000-4000-8000-000000000137";
    const VAULT: &str = "aaaaaaaa-0000-4000-8000-000000000137";

    #[test]
    fn colours_are_presets_or_hex() {
        assert_eq!(colour(Some("1")), Some(Colour::Preset(1)));
        assert_eq!(colour(Some("6")), Some(Colour::Preset(6)));
        for hex in ["#ff0000", "#F00", "#f00a", "#ff000080"] {
            assert_eq!(colour(Some(hex)), Some(Colour::Hex(hex.into())));
        }
        for other in ["7", "0", "", "#ff", "#ggg", "red; background: url(x)"] {
            assert_eq!(colour(Some(other)), None, "{other}");
        }
        assert_eq!(colour(None), None);
    }

    #[test]
    fn a_file_card_names_an_object_of_this_vault() {
        assert_eq!(file_uuid(Some(&format!("cerbo:///{UUID}")), VAULT).as_deref(), Some(UUID));
        assert_eq!(file_uuid(Some(&format!("cerbo://{VAULT}/{UUID}")), VAULT).as_deref(), Some(UUID));
        let foreign = format!("cerbo://bbbbbbbb-0000-4000-8000-000000000137/{UUID}");
        for other in [Some("Notes/Ann.md"), Some(foreign.as_str()), None] {
            assert_eq!(file_uuid(other, VAULT), None);
        }
    }

    #[test]
    fn excerpts_are_plain_text() {
        let page = "# Dashin\n\nMet **Ann** at [the fair](https://example.org).\n\n- [ ] call [[Bob|him]]\n";
        assert_eq!(excerpt(page, "Dashin", EXCERPT), "Met Ann at the fair. call him");
        assert_eq!(excerpt("# Plan\n\nStep one", "Dashin", EXCERPT), "Plan Step one");
        assert_eq!(
            excerpt("---\na: 1\n---\n```\ncode\n```\n![x](y.png) > q\n1. one [[Two]]", "", EXCERPT),
            "q one Two"
        );
        let cut = excerpt(&"word ".repeat(137), "", 40);
        assert!(cut.chars().count() <= 41 && cut.ends_with("word…"), "{cut}");
        assert_eq!(excerpt(&"ё".repeat(137), "", 40), format!("{}…", "ё".repeat(40)));
    }

    #[test]
    fn a_label_is_a_property_exactly_when_the_graph_links_it() {
        let known = BTreeMap::from(
            [("schema", "https://schema.org/"), ("ex", "https://example.org/ex#")].map(|(k, v)| (k.into(), v.into())),
        );
        for (label, iri) in [
            ("schema:author", "https://schema.org/author"),
            ("ex:знает", "https://example.org/ex#знает"),
            ("https://example.org/p", "https://example.org/p"),
            ("<https://schema.org/author>", "https://schema.org/author"),
            (" http://xmlns.com/foaf/0.1/knows ", "http://xmlns.com/foaf/0.1/knows"),
        ] {
            assert_eq!(label_iri(label, &known).as_deref(), Some(iri));
        }
        let plain = [
            "depends on",
            "Note: later",
            "note:see",
            "causes",
            "schema:has part",
            "schema:",
            "",
            "https://example.org/a b",
        ];
        for label in plain {
            assert_eq!(label_iri(label, &known), None, "{label}");
        }
    }

    #[test]
    fn a_typed_address_gets_a_scheme() {
        assert_eq!(web_address(" example.org ").as_deref(), Some("https://example.org"));
        for whole in ["http://example.org/a", "mailto:ann@example.org"] {
            assert_eq!(web_address(whole).as_deref(), Some(whole));
        }
        assert_eq!((web_address(""), web_address("two words")), (None, None));
        assert_eq!(host("https://example.org:137/a?b"), "example.org");
        assert_eq!(host("mailto:ann@example.org"), "mailto:ann@example.org");
    }

    #[test]
    fn text_cards_grow_with_their_lines_within_limits() {
        assert_eq!(text_card_height("Idea"), 60.0);
        assert_eq!(text_card_height("a\nb\nc\nd"), 132.0);
        assert_eq!(text_card_height(&"x\n".repeat(137)), 400.0);
    }
}
