//! Live preview: what a Markdown text looks like, as byte ranges over the
//! unchanged text (design D2). Nothing here changes or copies the text.

use std::ops::Range;
use std::sync::LazyLock;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};
use regex::Regex;

pub const STRONG: u16 = 1;
pub const EMPHASIS: u16 = 1 << 1;
pub const STRIKE: u16 = 1 << 2;
/// Inline code.
pub const CODE: u16 = 1 << 3;
/// Fixed-width text: code blocks and tables.
pub const MONO: u16 = 1 << 4;
pub const LINK: u16 = 1 << 5;
/// The text of a typed mention, `[Berlin]{schema:Place}`.
pub const MENTION: u16 = 1 << 6;
/// Markdown syntax, for the lines where it is shown.
pub const SYNTAX: u16 = 1 << 7;
const FLAGS: usize = 8;

/// How a range of text looks. `heading` is 0 for body text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub flags: u16,
    pub heading: u8,
}

impl Look {
    pub fn has(self, flag: u16) -> bool {
        self.flags & flag != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    Code,
    Quote,
}

#[derive(Debug)]
struct Syntax {
    range: Range<usize>,
    /// Shown as written while the selection touches this range.
    scope: Range<usize>,
    /// Drawn in its place; empty hides it.
    instead: &'static str,
}

#[derive(Debug, Default)]
pub struct Preview {
    /// Sorted ranges that do not overlap; plain text is left out.
    pub looks: Vec<(Range<usize>, Look)>,
    pub blocks: Vec<(Range<usize>, Block)>,
    syntax: Vec<Syntax>,
}

/// A Markdown element whose end has not been read yet.
struct Open<'a> {
    tag: Tag<'a>,
    range: Range<usize>,
    /// From its first child's start to its last child's end.
    inner: Option<Range<usize>>,
    task: Option<(Range<usize>, bool)>,
}

static MENTIONS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]\n]+)\]\{[^}\n]+\}").expect("a valid pattern"));

impl Preview {
    pub fn parse(text: &str) -> Preview {
        let mut p = Builder {
            text,
            layers: Vec::new(),
            headings: Vec::new(),
            out: Preview::default(),
        };
        let mut open: Vec<Open> = Vec::new();
        let mut raw: Vec<Range<usize>> = Vec::new();
        let mut quotes = 0;
        let options =
            Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
        for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
            if !matches!(event, Event::End(_))
                && let Some(parent) = open.last_mut()
            {
                match &mut parent.inner {
                    Some(inner) => inner.end = inner.end.max(range.end),
                    None => parent.inner = Some(range.clone()),
                }
            }
            match event {
                Event::Start(tag) => {
                    quotes += usize::from(matches!(tag, Tag::BlockQuote(_)));
                    open.push(Open {
                        tag,
                        range,
                        inner: None,
                        task: None,
                    });
                }
                Event::End(_) => {
                    let Some(done) = open.pop() else { continue };
                    match done.tag {
                        Tag::Table(_) => p.layer(&done.range, MONO),
                        Tag::BlockQuote(_) => {
                            quotes -= 1;
                            // The outer quote covers the markers of the inner ones.
                            if quotes == 0 {
                                p.quote(done.range);
                            }
                        }
                        Tag::CodeBlock(kind) => {
                            raw.push(done.range.clone());
                            p.code_block(done.range, matches!(kind, CodeBlockKind::Fenced(_)));
                        }
                        Tag::Heading { level, .. } => {
                            p.heading(done.range, done.inner, level as u8)
                        }
                        Tag::Item => p.item(done.range, done.task),
                        Tag::Strong => p.wrapped(done.range, done.inner, STRONG),
                        Tag::Emphasis => p.wrapped(done.range, done.inner, EMPHASIS),
                        Tag::Strikethrough => p.wrapped(done.range, done.inner, STRIKE),
                        Tag::Link { .. } => p.wrapped(done.range, done.inner, LINK),
                        Tag::Image { .. } => {
                            raw.push(done.range.clone());
                            p.layer(&done.range, SYNTAX);
                        }
                        Tag::HtmlBlock => raw.push(done.range),
                        _ => {}
                    }
                }
                Event::Code(_) => {
                    let ticks = text[range.clone()]
                        .bytes()
                        .take_while(|b| *b == b'`')
                        .count();
                    let inner = range.start + ticks..range.end - ticks;
                    raw.push(range.clone());
                    p.wrapped(range, Some(inner), CODE);
                }
                Event::TaskListMarker(done) => {
                    if let Some(item) = open.iter_mut().rev().find(|o| matches!(o.tag, Tag::Item)) {
                        item.task = Some((range, done));
                    }
                }
                Event::Rule | Event::Html(_) | Event::InlineHtml(_) => p.layer(&range, SYNTAX),
                _ => {}
            }
        }
        raw.sort_by_key(|r| r.start);
        p.mentions(&raw);
        p.finish()
    }

    /// The ranges to hide and those to draw as something else, for a selection
    /// `(start, end)`, or `None` while the text has no focus.
    #[allow(clippy::type_complexity)]
    pub fn hidden(
        &self,
        selection: Option<(usize, usize)>,
    ) -> (Vec<Range<usize>>, Vec<(Range<usize>, &'static str)>) {
        let (mut hidden, mut replaced) = (Vec::new(), Vec::new());
        for s in &self.syntax {
            if selection.is_some_and(|(a, b)| a <= s.scope.end && b >= s.scope.start) {
                continue;
            }
            if s.instead.is_empty() {
                hidden.push(s.range.clone());
            } else {
                replaced.push((s.range.clone(), s.instead));
            }
        }
        (hidden, replaced)
    }
}

struct Builder<'t> {
    text: &'t str,
    layers: Vec<(Range<usize>, u16)>,
    headings: Vec<(Range<usize>, u8)>,
    out: Preview,
}

impl Builder<'_> {
    fn layer(&mut self, range: &Range<usize>, flag: u16) {
        if range.start < range.end {
            self.layers.push((range.clone(), flag));
        }
    }

    /// `range` grown to whole lines, without the last line break.
    fn lines(&self, range: &Range<usize>) -> Range<usize> {
        let start = self.text[..range.start].rfind('\n').map_or(0, |i| i + 1);
        let last = if range.end > range.start && self.text[..range.end].ends_with('\n') {
            range.end - 1
        } else {
            range.end
        };
        let end = self.text[last..]
            .find('\n')
            .map_or(self.text.len(), |i| last + i);
        start..end
    }

    fn syntax(&mut self, range: Range<usize>, instead: &'static str) {
        let scope = self.lines(&range);
        self.syntax_in(range, scope, instead);
    }

    fn syntax_in(&mut self, range: Range<usize>, scope: Range<usize>, instead: &'static str) {
        if range.start < range.end {
            self.layer(&range, SYNTAX);
            self.out.syntax.push(Syntax {
                range,
                scope,
                instead,
            });
        }
    }

    /// An inline element: what surrounds its content is syntax.
    fn wrapped(&mut self, range: Range<usize>, inner: Option<Range<usize>>, flag: u16) {
        let Some(inner) = inner else { return };
        self.layer(&inner, flag);
        self.syntax(range.start..inner.start, "");
        self.syntax(inner.end..range.end, "");
    }

    fn heading(&mut self, range: Range<usize>, inner: Option<Range<usize>>, level: u8) {
        let lines = self.lines(&range);
        // An underlined heading keeps its underline: hiding it would leave an empty line.
        if let Some(inner) = inner
            && self.text[range.clone()].starts_with('#')
        {
            self.syntax(range.start..inner.start, "");
            let tail = inner.end..lines.end;
            if !self.text[tail.clone()].trim().is_empty() {
                self.syntax(tail, "");
            }
        }
        self.headings.push((lines, level));
    }

    fn item(&mut self, range: Range<usize>, task: Option<(Range<usize>, bool)>) {
        if !self.text[range.clone()].starts_with(['-', '*', '+']) {
            return;
        }
        match task {
            Some((mark, done)) => {
                self.syntax(range.start..mark.start, "");
                self.syntax(mark, if done { "☑" } else { "☐" });
            }
            None => self.syntax(range.start..range.start + 1, "•"),
        }
    }

    fn quote(&mut self, range: Range<usize>) {
        let mut at = range.start;
        while at < range.end {
            let line = &self.text[at..range.end];
            let line = &line[..line.find('\n').map_or(line.len(), |i| i + 1)];
            let mark = line.len() - line.trim_start_matches([' ', '>']).len();
            if line[..mark].contains('>') {
                self.syntax(at..at + mark, "");
            }
            at += line.len();
        }
        self.out.blocks.push((self.lines(&range), Block::Quote));
    }

    fn code_block(&mut self, range: Range<usize>, fenced: bool) {
        self.layer(&range, MONO);
        let lines = self.lines(&range);
        if fenced {
            // The whole block shows its fences, so they do not flicker while the caret moves in it.
            let first = self.text[lines.clone()]
                .find('\n')
                .map_or(lines.end, |i| lines.start + i + 1);
            let indent = &self.text[lines.start..range.start];
            let from = if indent.trim().is_empty() {
                lines.start
            } else {
                range.start
            };
            self.syntax_in(from..first, lines.clone(), "");
            if let Some(last) = self.text[lines.clone()]
                .rfind('\n')
                .map(|i| lines.start + i)
                && self.text[last..lines.end]
                    .trim_start_matches(['\n', ' ', '>'])
                    .starts_with(['`', '~'])
            {
                self.syntax_in(last..lines.end, lines.clone(), "");
            }
        }
        self.out.blocks.push((lines, Block::Code));
    }

    /// Typed mentions are Cerbo's own syntax (`cerbo_core::annotations`), found
    /// everywhere but in code. `raw` is sorted.
    fn mentions(&mut self, raw: &[Range<usize>]) {
        let mut next = 0;
        for found in MENTIONS.captures_iter(self.text) {
            let (Some(whole), Some(label)) = (found.get(0), found.get(1)) else {
                continue;
            };
            while raw.get(next).is_some_and(|r| r.end <= whole.start()) {
                next += 1;
            }
            if raw.get(next).is_some_and(|r| r.start < whole.end()) {
                continue;
            }
            self.layer(&label.range(), MENTION);
            self.syntax(whole.start()..label.start(), "");
            self.syntax(label.end()..whole.end(), "");
        }
    }

    /// Cut the overlapping layers into ranges with one look each.
    fn finish(mut self) -> Preview {
        // (position, flag index, +1 or -1); a heading's index is past the flags.
        let mut edges: Vec<(usize, usize, i32)> = Vec::new();
        for (range, flag) in &self.layers {
            let index = flag.trailing_zeros() as usize;
            edges.extend([(range.start, index, 1), (range.end, index, -1)]);
        }
        for (range, level) in &self.headings {
            let index = FLAGS + *level as usize;
            edges.extend([(range.start, index, 1), (range.end, index, -1)]);
        }
        edges.sort_unstable();
        let mut depth = [0i32; FLAGS + 7];
        let mut at = 0;
        for (position, index, change) in edges {
            if position > at {
                let flags = (0..FLAGS)
                    .filter(|i| depth[*i] > 0)
                    .fold(0, |all, i| all | 1 << i);
                let heading = (1..7).find(|l| depth[FLAGS + l] > 0).unwrap_or(0) as u8;
                if flags != 0 || heading != 0 {
                    self.out.looks.push((at..position, Look { flags, heading }));
                }
                at = position;
            }
            depth[index] += change;
        }
        self.out.syntax.sort_by_key(|s| s.range.start);
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text as drawn, with the caret at `caret` (`None`: no focus).
    fn drawn(text: &str, caret: Option<usize>) -> String {
        let (hidden, replaced) = Preview::parse(text).hidden(caret.map(|c| (c, c)));
        let mut out = String::new();
        for (i, c) in text.char_indices() {
            if hidden.iter().any(|r| r.contains(&i)) {
                continue;
            }
            match replaced.iter().find(|(r, _)| r.contains(&i)) {
                Some((r, s)) if r.start == i => out.push_str(s),
                Some(_) => {}
                None => out.push(c),
            }
        }
        out
    }

    fn look(text: &str, part: &str) -> Look {
        let at = text.find(part).expect("part is in the text");
        let preview = Preview::parse(text);
        let found = preview.looks.iter().find(|(r, _)| r.contains(&at));
        found.map_or(
            Look {
                flags: 0,
                heading: 0,
            },
            |(_, look)| *look,
        )
    }

    #[test]
    fn inline_syntax_is_hidden() {
        assert_eq!(drawn("Some **bold** text", None), "Some bold text");
        assert_eq!(drawn("*a* _b_ ~~c~~ `d` ``e`f``", None), "a b c d e`f");
        assert_eq!(drawn("***both***", None), "both");
        assert_eq!(
            drawn("[Berlin](cerbo:///1) and <https://a.b>", None),
            "Berlin and https://a.b"
        );
        assert_eq!(
            drawn("[Berlin]{schema:Place}, [Анна]{foaf:Person}", None),
            "Berlin, Анна"
        );
    }

    #[test]
    fn looks_match_the_syntax() {
        let text = "## A **b** [c](d) [e]{f:G}\n\nplain *i ~~s~~* `m`";
        assert_eq!(
            look(text, "A "),
            Look {
                flags: 0,
                heading: 2
            }
        );
        assert_eq!(
            look(text, "b**"),
            Look {
                flags: STRONG,
                heading: 2
            }
        );
        assert_eq!(
            look(text, "c]"),
            Look {
                flags: LINK,
                heading: 2
            }
        );
        assert_eq!(
            look(text, "e]"),
            Look {
                flags: MENTION,
                heading: 2
            }
        );
        assert_eq!(
            look(text, "plain"),
            Look {
                flags: 0,
                heading: 0
            }
        );
        assert_eq!(
            look(text, "s~~"),
            Look {
                flags: EMPHASIS | STRIKE,
                heading: 0
            }
        );
        assert_eq!(
            look(text, "m`"),
            Look {
                flags: CODE,
                heading: 0
            }
        );
    }

    #[test]
    fn the_caret_line_shows_its_syntax() {
        let text = "one **a**\ntwo **b**\nthree **c**";
        let second = text.find("two").unwrap();
        assert_eq!(drawn(text, Some(second)), "one a\ntwo **b**\nthree c");
        // Both ends of the line belong to it.
        assert_eq!(drawn(text, Some(second - 1)), "one **a**\ntwo b\nthree c");
        assert_eq!(
            drawn(text, Some(second + "two **b**".len())),
            "one a\ntwo **b**\nthree c"
        );
    }

    #[test]
    fn a_selection_shows_every_line_it_touches() {
        let text = "**a**\n**b**\n**c**";
        let (hidden, _) = Preview::parse(text).hidden(Some((2, 8)));
        assert!(hidden.iter().all(|r| r.start >= 12), "{hidden:?}");
    }

    #[test]
    fn blocks() {
        assert_eq!(drawn("# Title\n\ntext", None), "Title\n\ntext");
        assert_eq!(drawn("## Title ##\n", None), "Title\n");
        assert_eq!(
            drawn("- a\n  - b\n* c\n1. d", None),
            "• a\n  • b\n• c\n1. d"
        );
        assert_eq!(drawn("- [ ] a\n- [x] b", None), "☐ a\n☑ b");
        assert_eq!(drawn("> a\n> > b\nlazy", None), "a\nb\nlazy");
        assert_eq!(drawn("Title\n===\n", None), "Title\n===\n");
        assert_eq!(look("Title\n===\n", "Title").heading, 1);
    }

    #[test]
    fn code_blocks_keep_their_text() {
        let text = "a\n\n```rust\n**not bold** [x]{y:Z}\n```\n\nb";
        assert_eq!(drawn(text, None), "a\n\n**not bold** [x]{y:Z}\n\nb");
        assert_eq!(drawn(text, Some(text.find("not").unwrap())), text);
        assert!(look(text, "not").has(MONO) && !look(text, "not").has(STRONG));
        assert_eq!(drawn("`[x]{y:Z}`", None), "[x]{y:Z}");
        // A fence nobody closed yet, and an empty one.
        assert_eq!(drawn("```\ncode", None), "code");
        assert_eq!(drawn("```\n```\nb", None), "\nb");
    }

    #[test]
    fn tables_stay_text() {
        let text = "| a | b |\n|---|---|\n| **c** | [d](e) |";
        assert_eq!(drawn(text, None), "| a | b |\n|---|---|\n| c | d |");
        assert!(look(text, "c**").has(MONO | STRONG));
    }

    #[test]
    fn ranges_are_sorted_disjoint_and_on_characters() {
        for text in [
            "",
            "é**я**",
            "**",
            "[",
            "[]()",
            "> ",
            "- ",
            "#",
            "```",
            "![ü](x) **💡 `a`**\r\n> ы\r\n",
            "- [ ]",
            "*a\nb*",
        ] {
            let preview = Preview::parse(text);
            let mut end = 0;
            for (range, _) in &preview.looks {
                assert!(
                    range.start >= end && range.start < range.end,
                    "{text:?}: {:?}",
                    preview.looks
                );
                end = range.end;
            }
            let (hidden, replaced) = preview.hidden(None);
            let ranges = hidden.iter().chain(replaced.iter().map(|(r, _)| r));
            for range in ranges.chain(preview.looks.iter().map(|(r, _)| r)) {
                assert!(text.get(range.clone()).is_some(), "{text:?}: {range:?}");
            }
        }
    }
}
