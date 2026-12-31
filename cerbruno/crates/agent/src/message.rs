//! What the person writes: pages named with `@`, and what goes along as context.

use std::ops::Range;
use std::sync::LazyLock;

use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::rpc::PageRef;
use cerbruno_shell::{ChatItem, Objects};
use regex::{Captures, Regex};

/// The title of a passage of the chat itself, which has no object.
pub const CHAT: &str = "Agent chat";

/// The most characters a quote keeps.
const QUOTE_LIMIT: usize = 20_000;

/// The most pages the list after `@` shows.
const MENTIONS: usize = 8;

// ── Pages named with @ ───────────────────────────────────────────────────────

/// The `@word` the caret is in: where it stands, with the `@`. It begins the
/// text or follows a space.
pub fn mention_at(text: &str, caret: usize) -> Option<Range<usize>> {
    let before = text.get(..caret)?;
    let at = before.rfind('@')?;
    let free = before[..at].chars().next_back();
    let begins = free.is_none_or(char::is_whitespace);
    (begins && !before[at..].contains('\n')).then_some(at..caret)
}

/// The pages whose title or folder has `query` in it, the titles that begin
/// with it first.
pub fn mentions<'a>(objects: &'a Objects, query: &str) -> Vec<&'a ObjectEntry> {
    let query = query.trim().to_lowercase();
    let pages = objects.iter().filter(|e| e.object_type == ObjectType::Note);
    let mut found: Vec<_> = pages
        .filter_map(|e| Some((rank(e, &query)?, e.title.to_lowercase(), e)))
        .collect();
    found.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    found.truncate(MENTIONS);
    found.into_iter().map(|(.., e)| e).collect()
}

fn rank(entry: &ObjectEntry, query: &str) -> Option<u8> {
    let title = entry.title.to_lowercase();
    let folder = entry.virtual_path.as_deref().unwrap_or_default();
    if title.starts_with(query) {
        Some(0)
    } else if title.contains(query) || folder.to_lowercase().contains(query) {
        Some(1)
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Page { title: String, uuid: String },
}

/// A page as it is written into a message.
pub fn link(title: &str, uuid: &str) -> String {
    let mut link = String::from("[");
    for c in title.chars() {
        if matches!(c, '\\' | '[' | ']') {
            link.push('\\');
        }
        link.push(c);
    }
    link + "](cerbo:///" + uuid + ")"
}

/// The text of a message, cut at the pages it names.
pub fn pieces(text: &str) -> Vec<Piece> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| {
        let uuid = "[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}";
        let link = format!(r"\[((?:\\.|[^\\\]\n])*)\]\(cerbo:///({uuid})\)");
        Regex::new(&link).expect("it is valid")
    });
    let mut pieces = Vec::new();
    let plain = |text: &str, pieces: &mut Vec<Piece>| {
        if !text.is_empty() {
            pieces.push(Piece::Text(text.to_owned()));
        }
    };
    let mut end = 0;
    for found in LINK.captures_iter(text) {
        let whole = found.get(0).expect("the whole match");
        plain(&text[end..whole.start()], &mut pieces);
        pieces.push(Piece::Page {
            title: unescape(&found[1]),
            uuid: found[2].to_lowercase(),
        });
        end = whole.end();
    }
    plain(&text[end..], &mut pieces);
    pieces
}

fn unescape(title: &str) -> String {
    let mut plain = String::with_capacity(title.len());
    let mut chars = title.chars();
    while let Some(c) = chars.next() {
        plain.extend(if c == '\\' { chars.next() } else { Some(c) });
    }
    plain
}

/// The text with the titles of the pages it names.
pub fn plain(text: &str) -> String {
    let words = pieces(text).into_iter().map(|piece| match piece {
        Piece::Text(text) => text,
        Piece::Page { title, .. } => title,
    });
    words.collect()
}

/// The title of a session on one line: its first message, with the text of its
/// links. The daemon may have cut the last one: `[Trip](cerbo:///00…`.
pub fn title(text: &str) -> String {
    static LINK: LazyLock<Regex> = LazyLock::new(|| {
        let link = r"\[((?:\\.|[^\\\]\n])*)\]\([^()\s…]*(\)|…$)";
        Regex::new(link).expect("it is valid")
    });
    let title = LINK.replace_all(text.trim(), |link: &Captures| {
        let cut = if &link[2] == "…" { "…" } else { "" };
        unescape(&link[1]) + cut
    });
    title.into_owned()
}

// ── Context ──────────────────────────────────────────────────────────────────

/// The entry of a message for what the person added; `None` for a blank quote.
pub fn context_of(item: &ChatItem) -> Option<PageRef> {
    let trimmed = |text: &String| {
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    };
    let quote = match &item.quote {
        Some(quote) => Some(cut(&trimmed(quote)?, QUOTE_LIMIT)),
        None => None,
    };
    Some(PageRef {
        path: item.uuid.clone().unwrap_or_default(),
        title: item.title.clone(),
        quote,
        comment: item.comment.as_ref().and_then(trimmed),
    })
}

/// Add `item`, in the place of the same object or the same quote: a comment on
/// a quote that is already there belongs to it.
pub fn add_context(list: &mut Vec<PageRef>, item: PageRef) {
    let same = |r: &&mut PageRef| r.path == item.path && r.quote == item.quote;
    match list.iter_mut().find(same) {
        Some(old) => *old = item,
        None => list.push(item),
    }
}

/// `text` on one line of at most `max` characters.
pub fn preview(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > max {
        cut(&line, max - 1)
    } else {
        line
    }
}

/// `text`, with "…" after the first `max` characters if there are more.
fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "00000000-0000-4000-8000-000000000137";

    fn query(text: &str, caret: usize) -> Option<(usize, &str)> {
        mention_at(text, caret).map(|at| (at.start, &text[at.start + 1..at.end]))
    }

    #[test]
    fn an_at_names_a_page_at_the_start_or_after_a_space() {
        assert_eq!(query("@ven", 4), Some((0, "ven")));
        assert_eq!(query("look at @ven", 12), Some((8, "ven")));
        assert_eq!(query("@", 1), Some((0, "")));
        assert_eq!(query("@vendor rest", 4), Some((0, "ven")));
        assert_eq!(query("@a @b", 5), Some((3, "b")));
        assert_eq!(query("mail me@example", 15), None);
        assert_eq!(query("@ven\nnext", 9), None);
        assert_eq!(query("x", 1), None);
    }

    fn page(title: &str) -> Piece {
        Piece::Page {
            title: title.into(),
            uuid: UUID.into(),
        }
    }

    #[test]
    fn a_page_is_written_as_a_link_and_read_back() {
        let text = format!("compare {} with it", link("Vendor onboarding", UUID));
        let expected = format!("compare [Vendor onboarding](cerbo:///{UUID}) with it");
        assert_eq!(text, expected);
        let expected = [
            Piece::Text("compare ".into()),
            page("Vendor onboarding"),
            Piece::Text(" with it".into()),
        ];
        assert_eq!(pieces(&text), expected);
        assert_eq!(plain(&text), "compare Vendor onboarding with it");
    }

    #[test]
    fn odd_titles_and_other_links_survive() {
        let odd = link(r"a [b] \ c", UUID);
        assert_eq!(odd, format!(r"[a \[b\] \\ c](cerbo:///{UUID})"));
        assert_eq!(pieces(&odd), [page(r"a [b] \ c")]);
        let other = "[x](https://example.com) and [y](cerbo:///not-a-uuid)";
        assert_eq!(pieces(other), [Piece::Text(other.into())]);
        assert!(pieces("").is_empty());
        let two = link("A", UUID) + &link("B", &UUID.to_uppercase());
        assert_eq!(pieces(&two), [page("A"), page("B")]);
    }

    #[test]
    fn a_title_has_the_text_of_its_links() {
        let whole = format!(
            "Plan {} and [this](https://example.com)",
            link("a [b]", UUID)
        );
        assert_eq!(title(&whole), "Plan a [b] and this");
        for cut in ["[Trip](cerbo:///0000…", "[Trip](cer…", "[Trip](…"] {
            assert_eq!(title(cut), "Trip…");
        }
        for plain in ["[[Trip]] in 137 days", "f(x) [1] (y)", "[Trip and…", ""] {
            assert_eq!(title(plain), plain);
        }
    }

    fn quote(text: &str, comment: Option<&str>) -> Option<PageRef> {
        context_of(&ChatItem {
            uuid: Some("a".into()),
            title: "Vendor".into(),
            quote: Some(text.into()),
            comment: comment.map(Into::into),
        })
    }

    #[test]
    fn a_quote_is_trimmed_cut_and_never_blank() {
        let short = quote("  net 137 days \n", Some(" ")).expect("a quote");
        assert_eq!(short.quote.as_deref(), Some("net 137 days"));
        assert_eq!(short.comment, None);
        assert_eq!(quote(" \n ", None), None);
        let long = quote(&"ö".repeat(QUOTE_LIMIT + 137), None).expect("a quote");
        let long = long.quote.expect("its text");
        assert_eq!(long.chars().count(), QUOTE_LIMIT + 1);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn context_is_added_once_and_a_comment_joins_its_quote() {
        let object = PageRef {
            path: "a".into(),
            title: "Vendor".into(),
            ..PageRef::default()
        };
        let plain = quote("net 137 days", None).expect("a quote");
        let commented = quote("net 137 days", Some(" too long ")).expect("a quote");
        let mut list = Vec::new();
        for item in [&plain, &object, &plain, &object, &commented] {
            add_context(&mut list, item.clone());
        }
        assert_eq!(list, [commented, object]);
        assert_eq!(list[0].comment.as_deref(), Some("too long"));
        let chat = PageRef {
            path: String::new(),
            ..plain
        };
        add_context(&mut list, chat);
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn a_preview_is_one_short_line() {
        assert_eq!(preview("net\n 137\tdays", 40), "net 137 days");
        assert_eq!(preview(&"a".repeat(50), 10), "aaaaaaaaa…");
    }
}
