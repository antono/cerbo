//! What is written in the composer: pages named in the text, and the objects
//! and quotes that go with it.

use cerbo_core::object::ObjectEntry;
use cerbo_core::rpc::PageRef;
use cerbo_ui::markdown_link;

/// An `@` with what is typed after it, both as characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    /// Where the `@` is.
    pub start: usize,
    pub query: String,
}

/// The `@` the caret is in: at the start or after white space, with no line
/// break and no second `@` before the caret.
pub fn trigger(before_caret: &str) -> Option<Trigger> {
    let (before, query) = before_caret.rsplit_once('@')?;
    if before.ends_with(|c: char| !c.is_whitespace()) || query.contains(['\n', PILL]) {
        return None;
    }
    Some(Trigger { start: before.chars().count(), query: query.into() })
}

/// What a text buffer holds in the place of a widget.
pub const PILL: char = '\u{fffc}';

/// A page named in a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mention {
    pub title: String,
    pub uuid: String,
}

impl Mention {
    pub fn link(&self) -> String {
        markdown_link(&self.title, &self.uuid, false)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    Text(String),
    Mention(Mention),
}

/// A message as text and the pages it names (`[Title](cerbo:///<uuid>)`).
pub fn segments(text: &str) -> Vec<Segment> {
    let mut out = Vec::new();
    let (mut plain, mut at) = (0, 0);
    while let Some(open) = text[at..].find('[').map(|i| at + i) {
        match mention_at(&text[open..]) {
            Some((mention, length)) => {
                if open > plain {
                    out.push(Segment::Text(text[plain..open].into()));
                }
                out.push(Segment::Mention(mention));
                at = open + length;
                plain = at;
            }
            None => at = open + 1,
        }
    }
    if plain < text.len() {
        out.push(Segment::Text(text[plain..].into()));
    }
    out
}

/// The link at the start of `text`, and how long it is.
fn mention_at(text: &str) -> Option<(Mention, usize)> {
    let mut title = String::new();
    let mut chars = text.char_indices().skip(1);
    let end = loop {
        match chars.next()? {
            (_, '\\') => title.push(chars.next()?.1),
            (at, ']') => break at + 1,
            (_, '\n') => return None,
            (_, c) => title.push(c),
        }
    };
    const SCHEME: &str = "(cerbo:///";
    let uuid = text[end..].strip_prefix(SCHEME)?.get(..36)?;
    let length = end + SCHEME.len() + 36;
    let whole = text[length..].starts_with(')') && super::tools::is_uuid(uuid);
    whole.then(|| (Mention { title, uuid: uuid.to_lowercase() }, length + 1))
}

/// A message with each page as its title, for labels.
pub fn plain(text: &str) -> String {
    segments(text)
        .into_iter()
        .map(|s| match s {
            Segment::Text(text) => text,
            Segment::Mention(m) => m.title,
        })
        .collect()
}

const MENTIONS: usize = 8;

/// Pages for the list under an `@`: those whose title starts with `query`,
/// then those that have it in their title or folder.
pub fn mentions<'a>(objects: &'a [ObjectEntry], query: &str) -> Vec<&'a ObjectEntry> {
    let query = query.to_lowercase();
    let mut found: Vec<(bool, String, &ObjectEntry)> = objects
        .iter()
        .filter(|o| o.has_page)
        .filter_map(|o| {
            let title = o.title.to_lowercase();
            let first = title.starts_with(&query);
            let folder = o.virtual_path.as_deref().unwrap_or("").to_lowercase();
            (first || title.contains(&query) || folder.contains(&query)).then_some((!first, title, o))
        })
        .collect();
    found.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    found.into_iter().take(MENTIONS).map(|(.., o)| o).collect()
}

// ── Context ────────────────────────────────────────────────────────────────

const QUOTE_LIMIT: usize = 20_000;

/// Whether both name the same object, or the same passage of one source.
pub fn same(a: &PageRef, b: &PageRef) -> bool {
    a.path == b.path && a.quote == b.quote
}

/// Add `new` at the end, or in the place of the same one: a comment on a quote
/// that is there already changes it.
pub fn add(list: &mut Vec<PageRef>, new: PageRef) {
    match list.iter_mut().find(|r| same(r, &new)) {
        Some(old) => *old = new,
        None => list.push(new),
    }
}

/// A selected passage: trimmed, cut when very long, `None` when blank.
pub fn quote(text: &str, path: &str, title: &str) -> Option<PageRef> {
    let text = text.trim();
    let cut = text.char_indices().nth(QUOTE_LIMIT).map(|(at, _)| format!("{}…", &text[..at]));
    let quote = Some(cut.unwrap_or_else(|| text.into()));
    (!text.is_empty()).then(|| PageRef { path: path.into(), title: title.into(), quote, comment: None })
}

/// What a quote of the chat is from.
pub const CHAT: &str = "Agent chat";

/// Where a quote is from.
pub fn source(r: &PageRef) -> &str {
    if r.path.is_empty() { CHAT } else { &r.title }
}

/// The start of a text on one line.
pub fn short(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max {
        return line;
    }
    line.chars().take(max - 1).chain(['…']).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::object::ObjectType;

    const UUID: &str = "00000000-0000-4000-8000-000000000137";

    fn at(start: usize, query: &str) -> Option<Trigger> {
        Some(Trigger { start, query: query.into() })
    }

    #[test]
    fn an_at_sign_starts_a_mention_at_the_start_of_a_word() {
        assert_eq!(trigger("@ven"), at(0, "ven"));
        assert_eq!(trigger("schön @ven"), at(6, "ven"));
        assert_eq!(trigger("@"), at(0, ""));
        assert_eq!(trigger("mail me@example"), None);
        assert_eq!(trigger("@ven\nnext"), None);
        assert_eq!(trigger("@a @b"), at(3, "b"));
        assert_eq!(trigger("x"), None);
        assert_eq!(trigger("@a \u{fffc} b"), None, "not over a page that is there");
    }

    fn mention(title: &str) -> Mention {
        Mention { title: title.into(), uuid: UUID.into() }
    }

    #[test]
    fn a_mention_travels_as_a_link() {
        let text = format!("compare {} with last year", mention("Vendor onboarding").link());
        assert_eq!(text, format!("compare [Vendor onboarding](cerbo:///{UUID}) with last year"));
        assert_eq!(
            segments(&text),
            [
                Segment::Text("compare ".into()),
                Segment::Mention(mention("Vendor onboarding")),
                Segment::Text(" with last year".into())
            ]
        );
        assert_eq!(plain(&text), "compare Vendor onboarding with last year");
    }

    #[test]
    fn brackets_in_a_title_survive() {
        let link = mention(r"a [b] \ c").link();
        assert_eq!(link, format!(r"[a \[b\] \\ c](cerbo:///{UUID})"));
        assert_eq!(segments(&link), [Segment::Mention(mention(r"a [b] \ c"))]);
    }

    #[test]
    fn other_links_stay_text() {
        for text in ["[x](https://example.com) and [y](cerbo:///not-a-uuid)", "[", "[a\\", "[ä](cerbo:///ä"] {
            assert_eq!(segments(text), [Segment::Text(text.into())]);
        }
        assert!(segments("").is_empty());
        let two = mention("A").link() + &mention("B").link().to_uppercase().replace("CERBO", "cerbo");
        assert_eq!(segments(&two), [Segment::Mention(mention("A")), Segment::Mention(mention("B"))]);
    }

    #[test]
    fn pages_that_start_with_the_text_come_first() {
        let page = |title: &str, folder: Option<&str>| ObjectEntry {
            uuid: title.into(),
            title: title.into(),
            object_type: ObjectType::Note,
            virtual_path: folder.map(Into::into),
            has_page: true,
            file: None,
        };
        let mut pages = vec![
            page("Vendor onboarding", Some("work")),
            page("Seven wonders", None),
            page("Venn diagrams", Some("math")),
            page("Meeting notes", None),
        ];
        let titles = |query: &str| mentions(&pages, query).iter().map(|o| o.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles("VEN"), ["Vendor onboarding", "Venn diagrams", "Seven wonders"]);
        assert_eq!(titles("math"), ["Venn diagrams"]);
        assert_eq!(titles("").len(), 4);
        assert!(titles("zzz").is_empty());
        pages = (0..137).map(|i| page(&format!("P{i}"), None)).collect();
        assert_eq!(mentions(&pages, "p").len(), MENTIONS);
    }

    fn page() -> PageRef {
        PageRef { path: "a".into(), title: "Vendor onboarding".into(), ..Default::default() }
    }

    #[test]
    fn an_object_and_a_passage_are_added_once() {
        let quoted = quote("  net 137 days \n", "a", "Vendor onboarding").unwrap();
        assert_eq!(quoted.quote.as_deref(), Some("net 137 days"));
        let mut list = Vec::new();
        for r in [page(), quoted.clone(), page(), quoted.clone()] {
            add(&mut list, r);
        }
        assert_eq!(list, [page(), quoted.clone()]);
        assert!(!same(&quoted, &quote("net 137 days", "", CHAT).unwrap()), "the same words elsewhere");
        let commented = PageRef { comment: Some("too long".into()), ..quoted };
        add(&mut list, commented.clone());
        assert_eq!(list, [page(), commented]);
    }

    #[test]
    fn a_quote_is_cut_when_long_and_none_when_blank() {
        assert_eq!(quote(" \n ", "a", "A"), None);
        let long = quote(&"ä".repeat(QUOTE_LIMIT + 137), "a", "A").and_then(|r| r.quote).unwrap();
        assert_eq!(long.chars().count(), QUOTE_LIMIT + 1);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn a_chip_shows_the_start_on_one_line() {
        assert_eq!(short("net\n 137\tdays", 40), "net 137 days");
        assert_eq!(short(&"a".repeat(50), 10), format!("{}…", "a".repeat(9)));
    }
}
