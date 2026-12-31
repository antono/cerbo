//! The lowest layer: pulldown-cmark's events with byte ranges, plus the syntax
//! Cerbo adds. [`crate::doc`] builds the page from them and [`crate::live`]
//! the editor's styling, so both read a text the same way.

use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd};
use regex::Regex;
use std::borrow::Cow;
use std::ops::Range;
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Token {
    pub range: Range<usize>,
    pub ev: Ev,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ev {
    Start(Tag<'static>),
    End(TagEnd),
    Text(String),
    Code(String),
    SoftBreak,
    HardBreak,
    Rule,
    Task(bool),
    /// `[text]{prefix:Type}`
    Mention {
        text: String,
        prefix: String,
        local: String,
    },
    /// An address written without markup; `url` is what it opens.
    Address {
        text: String,
        url: String,
    },
    /// `:rocket:`
    Emoji(&'static str),
}

/// The bytes that YAML front matter takes at the start, its closing line
/// included; 0 without any.
pub(crate) fn front_matter(text: &str) -> usize {
    let mut at = 0;
    for (n, line) in text.split_inclusive('\n').enumerate() {
        let shown = line.trim_end();
        at += line.len();
        match n {
            0 if shown != "---" => return 0,
            0 => {}
            _ if shown == "---" || shown == "..." => return at,
            _ => {}
        }
    }
    0
}

/// `[text]{prefix:local}` as it stands in the source.
struct Candidate {
    range: Range<usize>,
    text: Range<usize>,
    prefix: Range<usize>,
    local: Range<usize>,
}

fn escaped(bytes: &[u8], at: usize) -> bool {
    bytes[..at].iter().rev().take_while(|b| **b == b'\\').count() % 2 == 1
}

/// Only an identifier-shaped prefix counts, so task marks, links and other
/// brackets stay what they are.
fn mention(text: &str, at: usize) -> Option<Candidate> {
    let close = at + 1 + text[at + 1..].find(['[', ']', '\n'])?;
    if close == at + 1 || !text[close..].starts_with("]{") {
        return None;
    }
    let prefix = close + 2;
    let colon = prefix + text[prefix..].find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')))?;
    let first = text.as_bytes()[prefix];
    if !text[colon..].starts_with(':') || !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    let local = colon + 1;
    let end = local + text[local..].find(|c: char| c.is_whitespace() || matches!(c, '{' | '}' | '[' | ']'))?;
    if end == local || !text[end..].starts_with('}') {
        return None;
    }
    Some(Candidate { range: at..end + 1, text: at + 1..close, prefix: prefix..colon, local: local..end })
}

fn candidates(text: &str) -> Vec<Candidate> {
    let (mut found, mut at) = (Vec::new(), 0);
    while let Some(n) = text[at..].find('[') {
        let open = at + n;
        at = open + 1;
        if escaped(text.as_bytes(), open) {
            continue;
        }
        if let Some(c) = mention(text, open) {
            at = c.range.end;
            found.push(c);
        }
    }
    found
}

/// The candidates' bytes replaced by a word in dots, so that the parser takes
/// each for plain text next to punctuation. Lengths stay the same. A `|` stays
/// too: it splits table cells before anything inside them counts.
fn mask<'t>(text: &'t str, found: &[Candidate]) -> Cow<'t, str> {
    if found.is_empty() {
        return text.into();
    }
    let mut bytes = text.as_bytes().to_vec();
    for c in found {
        for b in &mut bytes[c.range.clone()] {
            if *b != b'|' {
                *b = b'x';
            }
        }
        bytes[c.range.start] = b'.';
        bytes[c.range.end - 1] = b'.';
    }
    String::from_utf8(bytes).expect("whole characters became ASCII").into()
}

/// The tokens of `text`. Without `cerbo`, annotations stay text (the agent's
/// messages have no page to resolve them against).
pub(crate) fn tokens(text: &str, cerbo: bool) -> Vec<Token> {
    let mut found = if cerbo { candidates(text) } else { Vec::new() };
    loop {
        let (tokens, real) = pass(text, &mask(text, &found), &found);
        if real.iter().all(|r| *r) {
            return tokens;
        }
        // Some were in code, in an address or cut by a table cell: those are
        // ordinary Markdown after all. Most pages need no second pass.
        let mut real = real.into_iter();
        found.retain(|_| real.next() == Some(true));
    }
}

/// Neighbouring text events as one text, and where its pieces come from.
#[derive(Default)]
struct Run {
    text: String,
    /// Start in `text`, and the source. Of equal length when nothing was
    /// escaped or an entity.
    pieces: Vec<(usize, Range<usize>)>,
}

impl Run {
    fn push(&mut self, text: &str, source: Range<usize>) {
        let start = self.text.len();
        self.text.push_str(text);
        if let Some((at, last)) = self.pieces.last_mut()
            && last.end == source.start
            && last.len() == start - *at
            && source.len() == text.len()
        {
            last.end = source.end;
            return;
        }
        self.pieces.push((start, source));
    }

    /// The piece that holds `at`, with the end of its text.
    fn piece(&self, at: usize) -> (usize, usize, &Range<usize>) {
        let i = self.pieces.partition_point(|p| p.0 <= at).max(1) - 1;
        let end = self.pieces.get(i + 1).map_or(self.text.len(), |p| p.0);
        (self.pieces[i].0, end, &self.pieces[i].1)
    }

    fn source(&self, range: &Range<usize>) -> Range<usize> {
        let (start, end, source) = self.piece(range.start);
        let from = if end - start == source.len() { source.start + range.start - start } else { source.start };
        let (start, end, source) = self.piece(range.end.max(range.start + 1) - 1);
        let to = if end - start == source.len() { source.start + range.end - start } else { source.end };
        from..to
    }

    /// Where the source range is in the text, if it is there as it was written.
    fn find(&self, wanted: &Range<usize>) -> Option<Range<usize>> {
        let i = self.pieces.partition_point(|p| p.1.start <= wanted.start).checked_sub(1)?;
        let (start, source) = &self.pieces[i];
        let end = self.pieces.get(i + 1).map_or(self.text.len(), |p| p.0);
        let at = start + wanted.start - source.start;
        (source.end >= wanted.end && end - start == source.len()).then(|| at..at + wanted.len())
    }
}

static EMOJI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r":([A-Za-z0-9_+\-]+):").unwrap());
static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(?:https?://|mailto:|www\.)[^\s<>"]+|[a-z0-9._%+\-]+@[a-z0-9](?:[a-z0-9\-]*[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9\-]*[a-z0-9])?)+"#,
    )
    .unwrap()
});

/// An address in running text ends before the punctuation of the sentence.
fn trim_address(text: &str) -> &str {
    let mut text = text;
    loop {
        let Some(last) = text.chars().last() else { return text };
        let cut = match last {
            '.' | ',' | ':' | ';' | '!' | '?' | '\'' | '*' | '_' | '~' => true,
            ')' => text.matches(')').count() > text.matches('(').count(),
            ']' => text.matches(']').count() > text.matches('[').count(),
            _ => false,
        };
        if !cut {
            return text;
        }
        text = &text[..text.len() - last.len_utf8()];
    }
}

/// What a bare address opens; `None` when it is none. `README.md` and
/// `example.com` are no addresses: only `www.` stands for a scheme.
fn address(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("https://").or(lower.strip_prefix("http://")) {
        return rest.starts_with(|c: char| c.is_alphanumeric() || c == '[').then(|| text.to_string());
    }
    if let Some(rest) = lower.strip_prefix("www.") {
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        let named = host.starts_with(|c: char| c.is_alphanumeric()) && host.contains('.');
        return named.then(|| format!("http://www.{}", &text[4..]));
    }
    if let Some(rest) = lower.strip_prefix("mailto:") {
        return rest.contains('@').then(|| text.to_string());
    }
    Some(format!("mailto:{text}"))
}

fn flush(text: &str, run: Run, found: &[Candidate], real: &mut [bool], in_link: bool, out: &mut Vec<Token>) {
    let Some((_, first)) = run.pieces.first() else { return };
    let last = run.pieces.last().map_or(first.end, |p| p.1.end);
    let mut special: Vec<(Range<usize>, Token)> = Vec::new();
    let from = found.partition_point(|c| c.range.start < first.start);
    for (i, c) in found.iter().enumerate().skip(from).take_while(|(_, c)| c.range.start < last) {
        let Some(at) = run.find(&c.range) else { continue };
        real[i] = true;
        let of = |r: &Range<usize>| text[r.clone()].to_string();
        let ev = Ev::Mention { text: of(&c.text), prefix: of(&c.prefix), local: of(&c.local) };
        special.push((at, Token { range: c.range.clone(), ev }));
    }
    let cerbo = special.len();
    let free = |special: &[(Range<usize>, Token)], r: &Range<usize>| {
        special.iter().all(|(s, _)| s.end <= r.start || s.start >= r.end)
    };
    if !in_link
        && (run.text.contains("://") || run.text.contains('@') || run.text.to_ascii_lowercase().contains("www."))
    {
        for m in ADDRESS.find_iter(&run.text) {
            let shown = trim_address(m.as_str());
            let at = m.start()..m.start() + shown.len();
            let before = run.text[..at.start].chars().last();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '/') || !free(&special[..cerbo], &at) {
                continue;
            }
            if let Some(url) = address(shown) {
                let ev = Ev::Address { text: shown.to_string(), url };
                special.push((at.clone(), Token { range: run.source(&at), ev }));
            }
        }
    }
    if run.text.contains(':') {
        let mut at = 0;
        while let Some(m) = EMOJI.find_at(&run.text, at) {
            let range = m.range();
            let emoji = emojis::get_by_shortcode(&run.text[range.start + 1..range.end - 1]);
            let source = run.source(&range);
            let written = source.len() == range.len() && !escaped(text.as_bytes(), source.start);
            match emoji {
                Some(emoji) if written && free(&special, &range) => {
                    at = range.end;
                    special.push((range, Token { range: source, ev: Ev::Emoji(emoji.as_str()) }));
                }
                // The second colon may begin the next name.
                _ => at = range.end - 1,
            }
        }
    }
    special.sort_by_key(|s| s.0.start);
    let mut at = 0;
    let plain = |r: Range<usize>, out: &mut Vec<Token>| {
        if !r.is_empty() {
            out.push(Token { range: run.source(&r), ev: Ev::Text(run.text[r].to_string()) });
        }
    };
    for (range, token) in special {
        plain(at..range.start, out);
        at = range.end;
        out.push(token);
    }
    plain(at..run.text.len(), out);
}

/// One parse. The second answer says which candidates were found as such.
fn pass(text: &str, masked: &str, found: &[Candidate]) -> (Vec<Token>, Vec<bool>) {
    let mut real = vec![false; found.len()];
    let mut out = Vec::new();
    let body = front_matter(text);
    if body > 0 {
        // Shown as what it is. As Markdown it would be a rule and a heading.
        let first = text.find('\n').map_or(body, |n| n + 1);
        let last = text[..body].trim_end().rfind('\n').map_or(first, |n| n + 1);
        let tag = Tag::CodeBlock(CodeBlockKind::Fenced("yaml".into()));
        out.push(Token { range: 0..body, ev: Ev::Start(tag) });
        out.push(Token { range: first..last, ev: Ev::Text(text[first..last].into()) });
        out.push(Token { range: 0..body, ev: Ev::End(TagEnd::CodeBlock) });
        // What looks like Cerbo syntax in there is none.
    }
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let (mut run, mut in_code, mut links) = (Run::default(), false, 0);
    for (event, range) in Parser::new_ext(&masked[body..], options).into_offset_iter() {
        let range = range.start + body..range.end + body;
        if let Event::Text(t) = &event
            && !in_code
        {
            run.push(t, range);
            continue;
        }
        flush(text, std::mem::take(&mut run), found, &mut real, links > 0, &mut out);
        let ev = match event {
            Event::Start(tag) => {
                match tag {
                    Tag::CodeBlock(_) => in_code = true,
                    Tag::Link { .. } | Tag::Image { .. } => links += 1,
                    Tag::HtmlBlock => continue,
                    _ => {}
                }
                Ev::Start(tag.into_static())
            }
            Event::End(tag) => {
                match tag {
                    TagEnd::CodeBlock => in_code = false,
                    TagEnd::Link | TagEnd::Image => links -= 1,
                    TagEnd::HtmlBlock => continue,
                    _ => {}
                }
                Ev::End(tag)
            }
            Event::Text(t) => Ev::Text(t.into_string()),
            Event::Code(t) => Ev::Code(CowStr::into_string(t)),
            Event::SoftBreak => Ev::SoftBreak,
            Event::HardBreak => Ev::HardBreak,
            Event::Rule => Ev::Rule,
            Event::TaskListMarker(done) => Ev::Task(done),
            // Raw HTML shows nothing; the text between inline tags stays.
            _ => continue,
        };
        out.push(Token { range, ev });
    }
    flush(text, run, found, &mut real, false, &mut out);
    (out, real)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn special(text: &str) -> Vec<(String, String)> {
        let name = |ev: &Ev| match ev {
            Ev::Mention { text, prefix, local } => Some(format!("mention {text} {prefix} {local}")),
            Ev::Address { url, .. } => Some(url.clone()),
            Ev::Emoji(e) => Some(e.to_string()),
            _ => None,
        };
        tokens(text, true).iter().filter_map(|t| name(&t.ev).map(|n| (n, text[t.range.clone()].to_string()))).collect()
    }

    fn names(text: &str) -> Vec<String> {
        special(text).into_iter().map(|s| s.0).collect()
    }

    fn plain(text: &str) -> String {
        tokens(text, true)
            .into_iter()
            .filter_map(|t| match t.ev {
                Ev::Text(t) => Some(t),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn cerbo_syntax_is_found_with_its_source() {
        let text = "**Zürich** and **[Berlin]{schema:Place}**";
        assert_eq!(special(text), [("mention Berlin schema Place".into(), "[Berlin]{schema:Place}".into())]);
    }

    #[test]
    fn double_brackets_are_text() {
        for text in ["See [[Berlin]] now", "![[a b.png]]", "[[x|y]]", "[[Berlin#Mitte]]"] {
            assert_eq!(names(text), [""; 0], "{text}");
            assert_eq!(plain(text), text);
        }
    }

    #[test]
    fn cerbo_syntax_in_code_or_escaped_is_text() {
        assert_eq!(names("`[x]{a:b}` [y]{a:b}\n\n```sh\n[z]{a:b}\n```\n"), ["mention y a b"]);
        assert_eq!(names(r"\[Not]{schema:Place}"), [""; 0]);
        assert_eq!(plain(r"\[Not]{schema:Place}"), "[Not]{schema:Place}");
        let code = tokens("`[x]{a:b}`", true);
        assert!(code.iter().any(|t| t.ev == Ev::Code("[x]{a:b}".into())), "{code:?}");
        assert_eq!(names("---\ntext: \"[x]{a:b}\"\n---\n[y]{a:b}\n"), ["mention y a b"]);
    }

    #[test]
    fn an_address_keeps_brackets_it_was_written_with() {
        let text = "[a](https://x.test/[[b]])";
        let link = tokens(text, true).into_iter().find_map(|t| match t.ev {
            Ev::Start(Tag::Link { dest_url, .. }) => Some(dest_url.to_string()),
            _ => None,
        });
        assert_eq!(link.as_deref(), Some("https://x.test/[[b]]"));
    }

    #[test]
    fn a_pipe_splits_a_table_cell_first() {
        assert_eq!(names("| a | b |\n|---|---|\n| [x|y]{a:b} |\n"), [""; 0]);
        assert_eq!(names("[x|y]{a:b}"), ["mention x|y a b"]);
    }

    #[test]
    fn what_is_no_cerbo_syntax() {
        for text in ["[ ]{x}", "[x]{1a:b}", "[x]{a:b c}", "[x]{a:}"] {
            assert_eq!(names(text), [""; 0], "{text}");
        }
        assert!(tokens("[b]{c:d}", false).iter().all(|t| !matches!(t.ev, Ev::Mention { .. })));
    }

    #[test]
    fn bare_addresses() {
        assert_eq!(
            special("See https://x.test/a_b(c), or www.example.com/a_b. Mail me@x.test!"),
            [
                ("https://x.test/a_b(c)".into(), "https://x.test/a_b(c)".into()),
                ("http://www.example.com/a_b".into(), "www.example.com/a_b".into()),
                ("mailto:me@x.test".into(), "me@x.test".into()),
            ]
        );
        for text in
            ["README.md main.rs example.com", "www. www.x", "https://", "[https://x.test](u)", "`https://x.test`"]
        {
            assert_eq!(names(text), [""; 0], "{text}");
        }
        assert_eq!(names("https://x.test/?a=1&b=2"), ["https://x.test/?a=1&b=2"]);
    }

    #[test]
    fn emoji_names_but_no_emoticons() {
        assert_eq!(
            special("Ü :rocket: :) :nope:tada:"),
            [("🚀".into(), ":rocket:".into()), ("🎉".into(), ":tada:".into())]
        );
        assert_eq!(names(r"\:tada: `:tada:` 10:30:20"), [""; 0]);
    }

    #[test]
    fn ranges_survive_escapes_and_entities() {
        let text = r"a \* b &amp; c [T]{a:b} d";
        assert_eq!(special(text), [("mention T a b".into(), "[T]{a:b}".into())]);
        assert_eq!(plain(text), "a * b & c  d");
        let last = tokens(text, true).into_iter().rev().find(|t| matches!(t.ev, Ev::Text(_))).unwrap();
        assert_eq!(&text[last.range], " d");
    }

    #[test]
    fn front_matter_ends_with_a_line_of_its_own() {
        assert_eq!(front_matter("---\na: 1\n---\nx"), 13);
        assert_eq!(front_matter("---\r\na: 1\r\n...\r\nx"), 16);
        assert_eq!(front_matter("---\n# Real\n"), 0);
        assert_eq!(front_matter("text\n---\n"), 0);
    }
}
