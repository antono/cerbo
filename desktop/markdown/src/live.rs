//! What the editor shows for a caret: which bytes of the Markdown are styled,
//! which are hidden, and where a widget covers them. The text itself is never
//! changed. Pure; the editor puts the answer into tags and overlays.

use crate::context::{Context, ImageSource, LinkTarget};
use crate::doc::{self, BlockKind, Doc, Task};
use crate::outline::Heading;
use crate::token::{Ev, Token, front_matter, tokens};
use crate::unit::{TableModel, table_model};
use pulldown_cmark::{CodeBlockKind, LinkType, Tag, TagEnd};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

/// How a piece of the text looks. Pieces may lie in each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Look {
    Heading(u8),
    Bold,
    Italic,
    Strike,
    Code,
    Link,
    /// A link to an object that is not there; the editor sets it.
    BrokenLink,
    Mention,
    /// An annotation whose prefix the vault does not know.
    UnknownMention,
    /// Whole lines, with how many quotes are around them.
    Quote(u8),
    /// Whole lines of code.
    CodeBlock,
    /// Whole lines of a fence whose text is hidden: thin.
    Fence,
    /// Whole lines of a table that is shown as text.
    Table,
    /// Marks that stay in sight but step back.
    Dim,
    Hidden,
    /// Takes its room but is not seen: a widget lies over it.
    Covered,
    /// Pixels to keep free below the line, for a picture or a table.
    Room(u32),
    /// `0xRRGGBB` of a piece of code, see [`crate::code_spans`].
    Color(u32),
}

/// A widget in place of some text, or below its line.
#[derive(Debug, Clone, PartialEq)]
pub struct Overlay {
    pub range: Range<usize>,
    /// While the selection touches this, the text shows instead.
    pub reveal: Range<usize>,
    pub what: OverlayKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OverlayKind {
    Task(Task),
    Bullet,
    Image {
        source: ImageSource,
        alt: String,
        /// Alone on its line: the picture stands for the text while the caret
        /// is elsewhere. Otherwise it is always below the line.
        alone: bool,
    },
    /// For [`Live::table`].
    Table(Range<usize>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveLink {
    pub range: Range<usize>,
    pub target: LinkTarget,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveMention {
    pub range: Range<usize>,
    pub tip: String,
}

/// The inside of a code block, for colouring it.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveCode {
    pub body: Range<usize>,
    pub lang: String,
}

#[derive(Debug, Clone, PartialEq)]
struct Mark {
    range: Range<usize>,
    reveal: Range<usize>,
    /// Hidden or thin while nothing touches `reveal`.
    look: Look,
}

/// One piece of one line, in bytes from the start of the line.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Piece {
    pub start: u32,
    pub end: u32,
    pub look: Look,
}

/// The look of every line. Lines with an equal hash look equal, so an editor
/// touches only those whose hash changed; 0 is a line without any.
#[derive(Debug, Default)]
pub struct Looks {
    pub hashes: Vec<u64>,
    pieces: Vec<(u32, Piece)>,
    lines: Vec<Range<usize>>,
}

impl Looks {
    pub fn line(&self, line: usize) -> impl Iterator<Item = &Piece> {
        self.pieces[self.lines[line].clone()].iter().map(|p| &p.1)
    }
}

#[derive(Debug, Default)]
pub struct Live {
    text: String,
    tokens: Vec<Token>,
    /// Where the lines begin, as GtkTextBuffer counts them.
    pub lines: Vec<usize>,
    pub headings: Vec<Heading>,
    pub links: Vec<LiveLink>,
    pub mentions: Vec<LiveMention>,
    pub codes: Vec<LiveCode>,
    pub overlays: Vec<Overlay>,
    styles: Vec<(Range<usize>, Look)>,
    marks: Vec<Mark>,
}

/// GtkTextBuffer ends a line at `\n`, `\r`, `\r\n` and U+2029.
pub fn line_starts(text: &str) -> Vec<usize> {
    let mut lines = vec![0];
    let bytes = text.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        match b {
            b'\n' => lines.push(i + 1),
            b'\r' if bytes.get(i + 1) != Some(&b'\n') => lines.push(i + 1),
            0xE2 if bytes[i..].starts_with("\u{2029}".as_bytes()) => lines.push(i + 3),
            _ => {}
        }
    }
    lines
}

fn touches(selection: &Range<usize>, reveal: &Range<usize>) -> bool {
    selection.start <= reveal.end && selection.end >= reveal.start
}

fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && a.end > b.start
}

/// An inline element that is open while the tokens are read.
struct Open<'t> {
    tag: &'t Tag<'static>,
    outer: Range<usize>,
    inner: Option<Range<usize>>,
}

impl Live {
    /// Read `text`. Do it again when the vault's lists change: links and
    /// pictures are looked up here. A page of 137 KB takes a few milliseconds.
    pub fn new(text: &str, cx: &Context) -> Self {
        let mut live = Live { text: text.into(), lines: line_starts(text), ..Default::default() };
        let tokens = tokens(text, true);
        live.read(&tokens, cx);
        live.headings = doc::build(text, &tokens).headings;
        live.tokens = tokens;
        live
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The line that holds the byte at `at`.
    pub fn line_of(&self, at: usize) -> usize {
        self.lines.partition_point(|l| *l <= at) - 1
    }

    /// A line without what ends it.
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let end = self.lines.get(line + 1).copied().unwrap_or(self.text.len());
        let text = &self.text[self.lines[line]..end];
        self.lines[line]..self.lines[line] + text.trim_end_matches(['\n', '\r', '\u{2029}']).len()
    }

    /// The lines of a block, whole.
    fn whole(&self, range: &Range<usize>) -> Range<usize> {
        let last = self.line_of(range.end.max(range.start + 1) - 1);
        self.lines[self.line_of(range.start)]..self.lines.get(last + 1).copied().unwrap_or(self.text.len())
    }

    fn trimmed(&self, range: &Range<usize>) -> Range<usize> {
        range.start..range.start + self.text[range.clone()].trim_end().len()
    }

    fn style(&mut self, range: Range<usize>, look: Look) {
        if !range.is_empty() {
            self.styles.push((range, look));
        }
    }

    fn hide(&mut self, range: Range<usize>, reveal: &Range<usize>) {
        if !range.is_empty() {
            self.marks.push(Mark { range, reveal: reveal.clone(), look: Look::Hidden });
        }
    }

    fn read(&mut self, tokens: &[Token], cx: &Context) {
        let mut open: Vec<Open> = Vec::new();
        // The quotes around this place, and per outermost quote its lines
        // with the number of marks each may have.
        let mut quotes: Vec<Range<usize>> = Vec::new();
        let mut quoted: Vec<(Range<usize>, Vec<u8>)> = Vec::new();
        let mut table: Option<(Range<usize>, usize)> = None;
        let mut bullets: Vec<bool> = Vec::new();
        for (i, token) in tokens.iter().enumerate() {
            let range = token.range.clone();
            if !matches!(token.ev, Ev::End(_)) {
                for o in &mut open {
                    let (from, to) = o.inner.as_ref().map_or((range.start, 0), |r| (r.start, r.end));
                    o.inner = Some(from..to.max(range.end));
                }
            }
            // A table shows all its marks or none.
            let reveal = table.as_ref().map_or(range.clone(), |t| t.0.clone());
            match &token.ev {
                Ev::Start(tag) => match tag {
                    Tag::Heading { level, .. } => self.heading(&range, *level as u8),
                    Tag::BlockQuote(_) => {
                        quotes.push(range.clone());
                        if quotes.len() == 1 {
                            let n = self.line_of(range.end.max(1) - 1) - self.line_of(range.start) + 1;
                            quoted.push((range.clone(), vec![0; n]));
                        }
                        let (outer, lines) = quoted.last_mut().expect("pushed above");
                        let first = self.lines.partition_point(|l| *l <= outer.start) - 1;
                        let from = self.lines.partition_point(|l| *l <= range.start) - 1 - first;
                        let to = self.lines.partition_point(|l| *l < range.end.max(range.start + 1)) - first;
                        for l in &mut lines[from..to] {
                            *l = quotes.len() as u8;
                        }
                    }
                    Tag::List(start) => bullets.push(start.is_none()),
                    Tag::Item => self.item(&range, tokens.get(i + 1..).unwrap_or(&[]), bullets.last() == Some(&true)),
                    Tag::CodeBlock(kind) => self.code(&range, kind),
                    Tag::Table(_) => {
                        let shown = self.trimmed(&range);
                        self.style(self.whole(&shown), Look::Table);
                        table = Some((shown, i));
                    }
                    Tag::Image { dest_url, .. } => {
                        let alt = alt_of(&tokens[i + 1..]);
                        let link = open.iter().find(|o| matches!(o.tag, Tag::Link { .. })).map(|o| o.outer.clone());
                        let source = cx.image(dest_url, &alt);
                        self.image(&range, link, source, alt, table.is_some());
                        open.push(Open { tag, outer: range, inner: None });
                    }
                    Tag::Link { .. } | Tag::Emphasis | Tag::Strong | Tag::Strikethrough => {
                        open.push(Open { tag, outer: range, inner: None });
                    }
                    _ => {}
                },
                Ev::End(end) => match end {
                    TagEnd::BlockQuote(_) => {
                        quotes.pop();
                    }
                    TagEnd::List(_) => {
                        bullets.pop();
                    }
                    TagEnd::Table => {
                        if let Some((reveal, from)) = table.take() {
                            let what = OverlayKind::Table(from..i + 1);
                            self.overlays.push(Overlay { range: reveal.clone(), reveal, what });
                        }
                    }
                    TagEnd::Link | TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Image => {
                        if let Some(o) = open.pop() {
                            let reveal = table.as_ref().map_or(o.outer.clone(), |t| t.0.clone());
                            self.inline(o, &reveal, cx);
                        }
                    }
                    _ => {}
                },
                Ev::Code(_) => {
                    let ticks = self.text[range.clone()].bytes().take_while(|b| *b == b'`').count();
                    self.hide(range.start..range.start + ticks, &reveal);
                    self.hide(range.end - ticks..range.end, &reveal);
                    self.style(range, Look::Code);
                }
                Ev::Mention { text, prefix, local } => {
                    self.hide(range.start..range.start + 1, &reveal);
                    self.hide(range.start + 1 + text.len()..range.end, &reveal);
                    let known = cx.mention(prefix, local) != crate::MentionType::UnknownPrefix;
                    self.style(range.clone(), if known { Look::Mention } else { Look::UnknownMention });
                    self.mentions.push(LiveMention { range, tip: cx.mention_tip(prefix, local) });
                }
                Ev::Address { url, .. } => self.link(range, cx.link(url)),
                Ev::Rule => self.style(range, Look::Dim),
                _ => {}
            }
        }
        for (range, depths) in quoted {
            self.quote(&range, &depths);
        }
    }

    fn heading(&mut self, range: &Range<usize>, level: u8) {
        let range = self.trimmed(range);
        let text = &self.text[range.clone()];
        let hashes = text.bytes().take_while(|b| *b == b'#').count();
        if hashes == level as usize {
            let rest = &text[hashes..];
            let space = rest.starts_with([' ', '\t']) as usize;
            let closing = rest.trim_end_matches('#');
            let closing = if closing.ends_with([' ', '\t']) { range.start + hashes + closing.len() } else { range.end };
            self.hide(range.start..range.start + hashes + space, &range);
            self.hide(closing..range.end, &range);
        } else if let Some(line) = text.rfind(['\n', '\r']) {
            // The line of `===` below the text.
            self.style(range.start + line + 1..range.end, Look::Dim);
            self.style(self.whole(&(range.start..range.start + line)), Look::Heading(level));
            return;
        }
        self.style(self.whole(&range), Look::Heading(level));
    }

    fn quote(&mut self, range: &Range<usize>, depths: &[u8]) {
        let first = self.line_of(range.start);
        let reveal = self.trimmed(range);
        for (n, depth) in depths.iter().enumerate() {
            let line = self.line_range(first + n);
            if line.start >= reveal.end {
                break;
            }
            self.style(self.whole(&line), Look::Quote(*depth));
            let mut at = line.start.max(range.start);
            for _ in 0..*depth {
                let rest = &self.text[at..line.end];
                let mark = at + rest.len() - rest.trim_start_matches([' ', '\t']).len();
                if !self.text[mark..line.end].starts_with('>') {
                    break;
                }
                let space = self.text[mark + 1..line.end].starts_with(' ') as usize;
                self.hide(mark..mark + 1 + space, &reveal);
                at = mark + 1 + space;
            }
        }
    }

    fn item(&mut self, range: &Range<usize>, inside: &[Token], bullet: bool) {
        let text = &self.text[range.clone()];
        let at = range.start + text.len() - text.trim_start().len();
        let mark = self.text[at..].bytes().take_while(|b| b.is_ascii_digit()).count() + 1;
        let line = self.line_range(self.line_of(at));
        let task = inside.iter().take(2).find_map(|t| match t.ev {
            Ev::Task(done) => Some((t.range.clone(), done)),
            _ => None,
        });
        if let Some((range, done)) = task {
            let open = range.start + self.text[range.clone()].find('[').unwrap_or(0);
            let space = self.text[at + mark..].starts_with(' ') as usize;
            self.hide(at..at + mark + space, &line);
            let what = OverlayKind::Task(Task { at: open + 1, done });
            self.overlays.push(Overlay { range: open..open + 3, reveal: line, what });
        } else if bullet {
            self.overlays.push(Overlay { range: at..at + 1, reveal: line, what: OverlayKind::Bullet });
        }
    }

    fn code(&mut self, range: &Range<usize>, kind: &CodeBlockKind) {
        let reveal = self.trimmed(range);
        let lines = self.line_of(reveal.start)..self.line_of(reveal.end.max(reveal.start + 1) - 1) + 1;
        let all = self.whole(&reveal);
        if matches!(kind, CodeBlockKind::Indented) {
            self.style(all.clone(), Look::CodeBlock);
            self.codes.push(LiveCode { body: all, lang: String::new() });
            return;
        }
        let first = self.line_range(lines.start);
        let last = self.line_range(lines.end - 1);
        let front = range.start == 0 && front_matter(&self.text) == range.end;
        let fence = self.text[reveal.start..].chars().next().unwrap_or('`');
        let closed = lines.len() > 1
            && (front || self.text[last.clone()].trim_matches([' ', '\t', '>']).chars().all(|c| c == fence));
        let end = if closed { last.start } else { all.end };
        let body = self.lines.get(lines.start + 1).copied().unwrap_or(self.text.len()).min(end)..end;
        self.style(all, Look::CodeBlock);
        self.codes.push(LiveCode { body, lang: doc::language(kind) });
        let mut fences: Vec<_> = std::iter::once(reveal.start..first.end).collect();
        if closed {
            // The fence itself; a quote's mark before it is not of the block.
            let text = &self.text[last.clone()];
            fences.push(last.end - text.trim_start_matches([' ', '\t', '>']).len()..last.end);
        }
        for fence in fences {
            if front {
                self.style(fence, Look::Dim);
                continue;
            }
            let line = self.whole(&fence);
            self.marks.push(Mark { range: line, reveal: reveal.clone(), look: Look::Fence });
            self.hide(fence, &reveal);
        }
    }

    fn image(
        &mut self,
        range: &Range<usize>,
        link: Option<Range<usize>>,
        source: ImageSource,
        alt: String,
        cell: bool,
    ) {
        // A table draws its own pictures.
        if cell {
            return;
        }
        let line = self.line_range(self.line_of(range.start));
        let whole = link.unwrap_or(range.clone());
        let alone = self.text[line.clone()].trim() == &self.text[whole];
        self.overlays.push(Overlay {
            range: range.clone(),
            reveal: line,
            what: OverlayKind::Image { source, alt, alone },
        });
    }

    fn link(&mut self, range: Range<usize>, target: LinkTarget) {
        self.style(range.clone(), Look::Link);
        self.links.push(LiveLink { range, target });
    }

    fn inline(&mut self, o: Open, reveal: &Range<usize>, cx: &Context) {
        let look = match o.tag {
            Tag::Emphasis => Look::Italic,
            Tag::Strong => Look::Bold,
            Tag::Strikethrough => Look::Strike,
            Tag::Link { link_type, dest_url, .. } => {
                self.link(o.outer.clone(), cx.link(dest_url));
                // Nothing would be left of `[](url)`, and other kinds have no
                // address to hide.
                if let (LinkType::Inline, Some(inner)) = (link_type, o.inner) {
                    self.hide(o.outer.start..inner.start, reveal);
                    self.hide(inner.end..o.outer.end, reveal);
                }
                return;
            }
            _ => return,
        };
        if let Some(inner) = o.inner {
            self.hide(o.outer.start..inner.start, reveal);
            self.hide(inner.end..o.outer.end, reveal);
        }
        self.style(o.outer, look);
    }

    /// The table of an [`OverlayKind::Table`], for a [`crate::TableGrid`].
    pub fn table(&self, tokens: &Range<usize>, cx: &Context) -> TableModel {
        let doc = self.table_doc(tokens);
        match doc.blocks.first().map(|b| &b.kind) {
            Some(BlockKind::Table(table)) => table_model(table, &doc.links, cx),
            _ => TableModel::default(),
        }
    }

    fn table_doc(&self, tokens: &Range<usize>) -> Doc {
        doc::build(&self.text, &self.tokens[tokens.clone()])
    }

    /// What the text looks like in `within`, for a caret or selection.
    /// `Room` and `Color` are the editor's to add.
    pub fn decorations(&self, selection: &Range<usize>, within: &Range<usize>) -> Vec<(Range<usize>, Look)> {
        let near = |r: &Range<usize>| overlaps(r, within);
        let mut out: Vec<_> = self.styles.iter().filter(|s| near(&s.0)).cloned().collect();
        let hidden = self.marks.iter().filter(|m| near(&m.range) && !touches(selection, &m.reveal));
        out.extend(hidden.map(|m| (m.range.clone(), m.look)));
        out.extend(self.overlays(selection, within).filter_map(|o| match o.what {
            OverlayKind::Image { alone: false, .. } => None,
            OverlayKind::Image { .. } if touches(selection, &o.reveal) => None,
            OverlayKind::Image { .. } => Some((o.reveal.clone(), Look::Hidden)),
            OverlayKind::Table(_) => Some((o.range.clone(), Look::Hidden)),
            _ => Some((o.range.clone(), Look::Covered)),
        }));
        out
    }

    /// The widgets to show in `within`. An image also shows, below its line,
    /// while the caret is on the line, but not under a selection.
    pub fn overlays(&self, selection: &Range<usize>, within: &Range<usize>) -> impl Iterator<Item = &Overlay> {
        self.overlays.iter().filter(move |o| {
            let touched = touches(selection, &o.reveal);
            let shown = match o.what {
                OverlayKind::Image { .. } => !touched || selection.is_empty(),
                _ => !touched,
            };
            shown && (overlaps(&o.range, within) || within.contains(&o.range.start))
        })
    }

    /// `decorations` cut into lines, with one hash for each line.
    pub fn looks(&self, decorations: impl IntoIterator<Item = (Range<usize>, Look)>) -> Looks {
        let mut pieces: Vec<(u32, Piece)> = Vec::new();
        for (range, look) in decorations {
            let (mut at, mut line) = (range.start, self.line_of(range.start));
            while at < range.end {
                let next = self.lines.get(line + 1).copied().unwrap_or(self.text.len());
                let (from, end) = (self.lines[line], range.end.min(next));
                pieces.push((line as u32, Piece { start: (at - from) as u32, end: (end - from) as u32, look }));
                (at, line) = (end, line + 1);
            }
        }
        pieces.sort_by_key(|p| p.0);
        let mut looks = Looks { hashes: vec![0; self.lines.len()], lines: vec![0..0; self.lines.len()], pieces };
        let mut at = 0;
        while at < looks.pieces.len() {
            let line = looks.pieces[at].0;
            let from = at;
            let mut hash = DefaultHasher::new();
            while let Some((_, piece)) = looks.pieces.get(at).filter(|p| p.0 == line) {
                piece.hash(&mut hash);
                at += 1;
            }
            looks.hashes[line as usize] = hash.finish().max(1);
            looks.lines[line as usize] = from..at;
        }
        looks
    }

    /// The link at `at`, its end included.
    pub fn link_at(&self, at: usize) -> Option<&LiveLink> {
        self.links.iter().rfind(|l| l.range.start <= at && at <= l.range.end)
    }

    pub fn mention_at(&self, at: usize) -> Option<&LiveMention> {
        self.mentions.iter().find(|m| m.range.start <= at && at <= m.range.end)
    }
}

fn alt_of(tokens: &[Token]) -> String {
    let mut alt = String::new();
    let mut depth = 0;
    for t in tokens {
        match &t.ev {
            Ev::Start(_) => depth += 1,
            Ev::End(_) if depth == 0 => break,
            Ev::End(_) => depth -= 1,
            Ev::Text(t) | Ev::Code(t) | Ev::Mention { text: t, .. } => alt.push_str(t),
            Ev::Address { text, .. } => alt.push_str(text),
            Ev::Emoji(e) => alt.push_str(e),
            Ev::SoftBreak | Ev::HardBreak => alt.push(' '),
            _ => {}
        }
    }
    alt
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::tests::{MISSING, NOTE, PICTURE, context};

    fn live(text: &str) -> Live {
        Live::new(text, &context())
    }

    /// The hidden or covered pieces of text, in order.
    fn hidden_in(text: &str, selection: Range<usize>) -> Vec<String> {
        let mut found: Vec<_> = live(text)
            .decorations(&selection, &(0..text.len()))
            .into_iter()
            .filter(|d| matches!(d.1, Look::Hidden | Look::Covered))
            .map(|d| d.0)
            .collect();
        found.sort_by_key(|r| r.start);
        found.into_iter().map(|r| text[r].to_string()).collect()
    }

    fn hidden(text: &str, caret: usize) -> Vec<String> {
        hidden_in(text, caret..caret)
    }

    fn looks(text: &str, look: Look) -> Vec<String> {
        let all = live(text).decorations(&(text.len()..text.len()), &(0..text.len()));
        all.into_iter().filter(|d| d.1 == look).map(|d| text[d.0].to_string()).collect()
    }

    const NONE: [&str; 0] = [];

    #[test]
    fn heading_marks_show_with_the_caret_on_the_line() {
        let text = "## Section 137\n\nbody\n";
        assert_eq!(hidden(text, text.len() - 2), ["## "]);
        for caret in [0, 5, "## Section 137".len()] {
            assert_eq!(hidden(text, caret), NONE);
        }
        assert_eq!(hidden("# Closed ##\n\nx", 14), ["# ", "##"]);
        assert_eq!(hidden("# C#\n\nx", 7), ["# "]);
        assert_eq!(looks("Title\n===\n\nx", Look::Heading(1)), ["Title\n"]);
        assert_eq!(looks("Title\n===\n\nx", Look::Dim), ["==="]);
    }

    #[test]
    fn only_the_touched_element_shows_its_marks() {
        let text = "a **bold** and *it* and ~~gone~~ and `code` end";
        assert_eq!(hidden(text, text.len()), ["**", "**", "*", "*", "~~", "~~", "`", "`"]);
        let bold = text.find("**bold").unwrap();
        for caret in [bold, bold + 3, bold + "**bold**".len()] {
            assert_eq!(hidden(text, caret), ["*", "*", "~~", "~~", "`", "`"]);
        }
        assert_eq!(hidden("***x*** end", 11), ["*", "**", "**", "*"]);
    }

    #[test]
    fn links_show_only_their_text() {
        let text = "see [site](https://x.test \"t\") here\n\nnext para\n";
        assert_eq!(hidden(text, text.len()), ["[", "](https://x.test \"t\")"]);
        for selection in [0..text.len(), text.find("ite").unwrap()..text.len(), 6..6] {
            assert_eq!(hidden_in(text, selection), NONE);
        }
        assert_eq!(hidden("see [x] and [y][z] and [](u) here\n", 34), NONE);
        assert_eq!(hidden("see <https://x.test> and https://y.test here", 44), NONE);
        assert_eq!(live("see <https://x.test> and https://y.test here").links.len(), 2);
        assert_eq!(hidden("see [[Title]] here\n", 19), NONE);
    }

    #[test]
    fn links_and_annotations_by_what_the_vault_knows() {
        let text = format!("[a](cerbo:///{NOTE}) [[Berlin]] [B]{{schema:Place}} [T]{{nope:Thing}} end");
        assert_eq!(looks(&text, Look::Link), [format!("[a](cerbo:///{NOTE})")]);
        assert_eq!(looks(&text, Look::Mention), ["[B]{schema:Place}"]);
        assert_eq!(looks(&text, Look::UnknownMention), ["[T]{nope:Thing}"]);
        assert_eq!(hidden(&text, text.len())[2..], ["[", "]{schema:Place}", "[", "]{nope:Thing}"]);
        let live = live(&text);
        assert!(matches!(&live.link_at(1).unwrap().target, LinkTarget::Object { uuid, .. } if uuid == NOTE));
        assert!(live.link_at(text.find("Berlin").unwrap()).is_none());
        assert!(live.mention_at(text.find("[T]").unwrap()).unwrap().tip.contains("Unknown prefix"));
        assert!(live.link_at(text.len()).is_none());
    }

    #[test]
    fn a_quote_shows_all_its_marks_or_none() {
        let text = "> one\n> two\n\nafter\n";
        assert_eq!(hidden(text, text.len()), ["> ", "> "]);
        assert_eq!(hidden(text, 7), NONE);
        assert_eq!(hidden("> a\n> > b\nlazy\n>c\n\nx", 20), ["> ", "> ", "> ", ">"]);
        // Code in a quote may begin with `>` itself.
        assert_eq!(hidden(">     > code\n\nx", 15), ["> "]);
        let nested = "> a\n> > b\n\nx";
        assert_eq!(looks(nested, Look::Quote(1)), ["> a\n"]);
        assert_eq!(looks(nested, Look::Quote(2)), ["> > b\n"]);
    }

    #[test]
    fn bullets_are_covered_and_numbers_stay() {
        let text = "- a\n- b\n\n1. c\n";
        assert_eq!(hidden(text, text.len()), ["-", "-"]);
        assert_eq!(hidden(text, 1), ["-"]);
        assert_eq!(hidden("- a\n  * b\n\nx", 12), ["-", "*"]);
    }

    #[test]
    fn a_code_block_shows_both_fences_or_none() {
        let text = "x\n\n```ts\nconst a = 1;\n```\n\ny\n";
        assert_eq!(hidden(text, 0), ["```ts", "```"]);
        assert_eq!(looks(text, Look::Fence), ["```ts\n", "```\n"]);
        for caret in [text.find("const").unwrap() + 2, text.find("```ts").unwrap()] {
            assert_eq!(hidden(text, caret), NONE);
        }
        let live = live(text);
        assert_eq!((&text[live.codes[0].body.clone()], live.codes[0].lang.as_str()), ("const a = 1;\n", "ts"));
    }

    #[test]
    fn unusual_code_blocks() {
        assert_eq!(hidden("```\nopen", 0), NONE);
        assert_eq!(hidden("x\n\n```\nopen", 0), ["```"]);
        assert_eq!(hidden("x\n\n```\n```\n", 0), ["```", "```"]);
        assert_eq!(hidden("x\n\n    code\n", 0), NONE);
        assert_eq!(hidden("x\n\n> ```\n> a\n> ```\n", 0), ["> ", "```", "> ", "> ", "```"]);
        assert_eq!(hidden("---\na: 1\n---\n\nx", 15), NONE);
        assert_eq!(live("---\na: 1\n---\n\nx").codes[0].lang, "yaml");
    }

    #[test]
    fn a_task_is_a_box_until_the_caret_is_on_its_line() {
        let text = "- [ ] open 137\n- [x] done 137\n\nend\n";
        assert_eq!(hidden(text, text.len()), ["- ", "[ ]", "- ", "[x]"]);
        assert_eq!(hidden(text, 3), ["- ", "[x]"]);
        let live = live(text);
        let OverlayKind::Task(task) = live.overlays[1].what else { panic!("a task") };
        assert_eq!(task.flip(text), Some((task.at..task.at + 1, " ")));
        assert_eq!(doc::toggle_task(text, task).unwrap(), "- [ ] open 137\n- [ ] done 137\n\nend\n");
        assert_eq!(doc::toggle_task("- [X] a", Task { at: 3, done: true }).unwrap(), "- [ ] a");
        assert_eq!(doc::toggle_task(text, Task { at: 1, done: false }), None);
        assert_eq!(doc::toggle_task(text, Task { at: 3, done: true }), None);
    }

    fn overlays(text: &str, selection: Range<usize>) -> Vec<OverlayKind> {
        live(text).overlays(&selection, &(0..text.len())).map(|o| o.what.clone()).collect()
    }

    #[test]
    fn a_picture_alone_on_its_line_stands_for_the_text() {
        let text = format!("x\n\n![dot](cerbo:///{PICTURE})\n\nend");
        let image =
            |alone| OverlayKind::Image { source: ImageSource::File("/v/dot.png".into()), alt: "dot".into(), alone };
        let line = 3..text.len() - 5;
        assert_eq!(hidden(&text, 0), [&text[line.clone()]]);
        assert_eq!(overlays(&text, 0..0), [image(true)]);
        // On the line the text shows with the picture below it.
        assert_eq!(hidden(&text, 4), NONE);
        assert_eq!(overlays(&text, 4..4), [image(true)]);
        assert_eq!(overlays(&text, 4..7), []);
        let text = format!("see ![dot](cerbo:///{PICTURE}) here\n\nend");
        assert_eq!(hidden(&text, text.len()), NONE);
        assert_eq!(overlays(&text, 0..0), [image(false)]);
        let text = format!("![](cerbo:///{MISSING})\n\nend");
        assert!(matches!(
            &overlays(&text, text.len()..text.len())[..],
            [OverlayKind::Image { source: ImageSource::NotDownloaded { .. }, .. }]
        ));
    }

    #[test]
    fn a_table_is_a_grid_until_the_caret_is_in_it() {
        let text = "x\n\n| a | b |\n|---|---|\n| **1** | [z](https://u.test) |\n\nend\n";
        let live = live(text);
        let end = text.len()..text.len();
        let all = 0..text.len();
        let [Overlay { what: OverlayKind::Table(tokens), range, .. }] =
            &live.overlays(&end, &all).collect::<Vec<_>>()[..]
        else {
            panic!("one table")
        };
        assert!(text[range.clone()].starts_with("| a") && text[range.clone()].ends_with(") |"));
        assert_eq!(live.table(tokens, &context()).rows.len(), 1);
        let table = live.table_doc(tokens);
        assert_eq!(table.links[0].url, "https://u.test");
        assert!(matches!(&table.blocks[0].kind, doc::BlockKind::Table(t) if t.rows.len() == 1));
        // In it, every mark shows.
        assert_eq!(hidden(text, 5), NONE);
    }

    #[test]
    fn lines_with_the_same_look_have_the_same_hash() {
        let text = "## A\n\n## B\ntext\n";
        let live = live(text);
        let all = live.looks(live.decorations(&(3..3), &(0..text.len())));
        assert_eq!(all.hashes.len(), 5);
        assert_eq!((all.hashes[1], all.hashes[3]), (0, 0));
        assert_ne!(all.hashes[0], all.hashes[2]);
        let away = live.looks(live.decorations(&(13..13), &(0..text.len())));
        assert_eq!(away.hashes[0], away.hashes[2]);
        assert!(away.line(0).any(|p| *p == Piece { start: 0, end: 3, look: Look::Hidden }));
        assert_eq!(line_starts("a\r\nb\rc\u{2029}d\n"), [0, 3, 5, 9, 11]);
    }

    #[test]
    fn every_offset_of_odd_text_is_safe() {
        for text in [
            "",
            "\n",
            "> \n>\n",
            "-",
            "- ",
            "- [ ]",
            "#",
            "```",
            "> - > x\n> ```\n",
            "|a|\n|-|",
            "*a\r\n> b*\r\n",
            "ü[[ß]]é",
        ] {
            let live = live(text);
            for at in (0..=text.len()).filter(|i| text.is_char_boundary(*i)) {
                for (range, _) in live.decorations(&(at..at), &(0..text.len())) {
                    assert!(text.get(range.clone()).is_some(), "{text:?} {range:?}");
                }
                live.looks(live.decorations(&(at..at), &(0..text.len())));
            }
        }
    }
}
