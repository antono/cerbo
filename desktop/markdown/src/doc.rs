//! A page as blocks and runs of text, each with its place in the source.

use crate::outline::Heading;
use crate::slug::Slugger;
use crate::token::{Ev, Token, tokens};
use pulldown_cmark::{Alignment, CodeBlockKind, Tag, TagEnd};
use std::ops::Range;

#[derive(Debug, Clone, Default)]
pub struct Doc {
    pub blocks: Vec<Block>,
    /// In the order of the text, those in lists and quotes too.
    pub headings: Vec<Heading>,
    pub links: Vec<Link>,
    /// Inline elements that have marks, outer ones first.
    pub(crate) marked: Vec<Marked>,
}

#[derive(Debug, Clone)]
pub struct Block {
    pub range: Range<usize>,
    pub kind: BlockKind,
}

#[derive(Debug, Clone)]
pub enum BlockKind {
    Paragraph(Vec<Inline>),
    /// `index` into [`Doc::headings`].
    Heading {
        index: usize,
        level: u8,
        text: Vec<Inline>,
    },
    Quote(Vec<Block>),
    List {
        /// The first number; `None` for bullets.
        start: Option<u64>,
        /// Paragraphs in it are set apart.
        loose: bool,
        items: Vec<Item>,
    },
    Code {
        /// The first word after the fence, or empty.
        lang: String,
        text: String,
    },
    Table(Table),
    Rule,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub range: Range<usize>,
    pub task: Option<Task>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Task {
    /// Where the character between the brackets is in the source.
    pub at: usize,
    pub done: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Table {
    pub columns: Vec<Alignment>,
    pub head: Vec<Vec<Inline>>,
    pub rows: Vec<Vec<Vec<Inline>>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Inline {
    pub range: Range<usize>,
    pub style: Style,
    /// Index into [`Doc::links`].
    pub link: Option<usize>,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// A line break in the source is a space here.
    Text(String),
    Code(String),
    Break,
    Image {
        src: String,
        alt: String,
        title: String,
    },
    Mention {
        text: String,
        prefix: String,
        local: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Marked {
    pub outer: Range<usize>,
    pub inner: Range<usize>,
}

/// The text a reader sees; images give their description.
pub fn plain(inlines: &[Inline]) -> String {
    let mut text = String::new();
    for i in inlines {
        match &i.what {
            What::Text(t) | What::Code(t) => text.push_str(t),
            What::Break => text.push(' '),
            What::Mention { text: t, .. } => text.push_str(t),
            What::Image { alt, .. } => text.push_str(alt),
        }
    }
    text
}

/// Parse `text`. Without `cerbo`, annotations stay text.
pub fn parse(text: &str, cerbo: bool) -> Doc {
    build(text, &tokens(text, cerbo))
}

/// `tokens` may be those of a part of `text`; offsets are those of the whole.
pub(crate) fn build(text: &str, tokens: &[Token]) -> Doc {
    let mut b =
        Builder { text, tokens, at: 0, doc: Doc::default(), slugs: Slugger::default(), depth: 0, lines: (0, 0) };
    b.doc.blocks = b.blocks();
    b.doc.marked.sort_by_key(|m| (m.outer.start, std::cmp::Reverse(m.outer.end)));
    b.doc
}

struct Builder<'t> {
    text: &'t str,
    tokens: &'t [Token],
    at: usize,
    doc: Doc,
    slugs: Slugger,
    /// How many lists and quotes are open.
    depth: usize,
    /// An offset and its line, to count lines only once.
    lines: (usize, usize),
}

fn is_block(tag: &Tag) -> bool {
    !matches!(tag, Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. })
}

impl<'t> Builder<'t> {
    fn next(&mut self) -> Option<&'t Token> {
        let token = self.tokens.get(self.at)?;
        self.at += 1;
        Some(token)
    }

    /// Blocks up to the end of what holds them; that end is taken too.
    fn blocks(&mut self) -> Vec<Block> {
        let mut blocks = Vec::new();
        while let Some(token) = self.tokens.get(self.at) {
            match &token.ev {
                Ev::End(_) => {
                    self.at += 1;
                    break;
                }
                Ev::Rule => {
                    self.at += 1;
                    blocks.push(Block { range: token.range.clone(), kind: BlockKind::Rule });
                }
                Ev::Start(tag) if is_block(tag) => {
                    self.at += 1;
                    if let Some(kind) = self.block(tag, &token.range) {
                        blocks.push(Block { range: token.range.clone(), kind });
                    }
                }
                // The text of a tight list item has no paragraph around it.
                _ => {
                    let from = self.at;
                    let text = self.inlines();
                    if self.at == from {
                        self.at += 1;
                        continue;
                    }
                    let range = self.tokens[from].range.start..self.tokens[self.at - 1].range.end;
                    if !text.is_empty() {
                        blocks.push(Block { range, kind: BlockKind::Paragraph(text) });
                    }
                }
            }
        }
        blocks
    }

    fn block(&mut self, tag: &Tag, range: &Range<usize>) -> Option<BlockKind> {
        Some(match tag {
            Tag::Paragraph => {
                let text = self.inlines_to_end();
                // Only raw HTML in it.
                if text.is_empty() {
                    return None;
                }
                BlockKind::Paragraph(text)
            }
            Tag::Heading { level, .. } => {
                let text = self.inlines_to_end();
                let level = *level as u8;
                let shown = plain(&text).trim().to_string();
                let slug = self.slugs.slug(&shown);
                let index = self.doc.headings.len();
                let line = self.line(range.start);
                let nested = self.depth > 0;
                self.doc.headings.push(Heading { level, text: shown, slug, range: range.clone(), line, nested });
                BlockKind::Heading { index, level, text }
            }
            Tag::BlockQuote(_) => {
                self.depth += 1;
                let blocks = self.blocks();
                self.depth -= 1;
                BlockKind::Quote(blocks)
            }
            Tag::List(start) => {
                self.depth += 1;
                let (mut items, mut loose) = (Vec::new(), false);
                while let Some(token) = self.next() {
                    match &token.ev {
                        Ev::Start(Tag::Item) => {
                            loose |= self.is_loose();
                            let task = self.task();
                            items.push(Item { range: token.range.clone(), task, blocks: self.blocks() });
                        }
                        Ev::End(_) => break,
                        _ => {}
                    }
                }
                self.depth -= 1;
                BlockKind::List { start: *start, loose, items }
            }
            Tag::CodeBlock(kind) => {
                let mut text = String::new();
                while let Some(token) = self.next() {
                    match &token.ev {
                        Ev::Text(t) => text.push_str(t),
                        Ev::End(_) => break,
                        _ => {}
                    }
                }
                BlockKind::Code { lang: language(kind), text }
            }
            Tag::Table(columns) => {
                let mut table = Table { columns: columns.clone(), ..Default::default() };
                let mut row = Vec::new();
                while let Some(token) = self.next() {
                    match &token.ev {
                        Ev::Start(Tag::TableCell) => row.push(self.inlines_to_end()),
                        Ev::End(TagEnd::TableHead) => table.head = std::mem::take(&mut row),
                        Ev::End(TagEnd::TableRow) => table.rows.push(std::mem::take(&mut row)),
                        Ev::End(TagEnd::Table) => break,
                        _ => {}
                    }
                }
                BlockKind::Table(table)
            }
            // Only with options that are off.
            _ => {
                self.blocks();
                return None;
            }
        })
    }

    fn line(&mut self, at: usize) -> usize {
        let (from, line) = if self.lines.0 <= at { self.lines } else { (0, 0) };
        let line = line + self.text[from..at].bytes().filter(|b| *b == b'\n').count();
        self.lines = (at, line);
        line
    }

    /// Whether the item that begins here has its text in a paragraph.
    fn is_loose(&self) -> bool {
        let mut next = self.tokens[self.at..].iter().map(|t| &t.ev).filter(|e| !matches!(e, Ev::Task(_)));
        matches!(next.next(), Some(Ev::Start(Tag::Paragraph)))
    }

    /// The mark comes before or just inside the item's first paragraph.
    fn task(&mut self) -> Option<Task> {
        let mut at = self.at;
        if matches!(self.tokens.get(at)?.ev, Ev::Start(Tag::Paragraph)) {
            at += 1;
        }
        let token = self.tokens.get(at)?;
        let Ev::Task(done) = token.ev else { return None };
        let open = self.text[token.range.clone()].find('[')?;
        Some(Task { at: token.range.start + open + 1, done })
    }

    fn inlines_to_end(&mut self) -> Vec<Inline> {
        let text = self.inlines();
        self.at += 1;
        text
    }

    /// Inline content up to a block or to the end of what holds it.
    fn inlines(&mut self) -> Vec<Inline> {
        let mut out: Vec<Inline> = Vec::new();
        let mut open: Vec<Open> = Vec::new();
        let mut link = None;
        while let Some(token) = self.tokens.get(self.at) {
            let range = token.range.clone();
            if !matches!(token.ev, Ev::End(_)) {
                for (_, _, inner) in &mut open {
                    let (from, to) = inner.as_ref().map_or((range.start, 0), |r| (r.start, r.end));
                    *inner = Some(from..to.max(range.end));
                }
            }
            let what = match &token.ev {
                Ev::Start(tag) if is_block(tag) => break,
                Ev::Rule => break,
                Ev::Start(Tag::Image { dest_url, title, .. }) => {
                    self.at += 1;
                    let alt = plain(&self.inlines());
                    What::Image { src: dest_url.to_string(), alt, title: title.to_string() }
                }
                Ev::Start(tag) => {
                    if let Tag::Link { dest_url, title, .. } = tag {
                        link = Some(self.doc.links.len());
                        self.doc.links.push(Link { url: dest_url.to_string(), title: title.to_string() });
                    }
                    open.push((tag, range, None));
                    self.at += 1;
                    continue;
                }
                Ev::End(_) => {
                    let Some((tag, outer, inner)) = open.pop() else { break };
                    if matches!(tag, Tag::Link { .. }) {
                        link = None;
                    }
                    self.doc.marked.extend(inner.map(|inner| Marked { outer, inner }));
                    self.at += 1;
                    continue;
                }
                Ev::Task(_) => {
                    self.at += 1;
                    continue;
                }
                Ev::Text(t) => What::Text(t.clone()),
                Ev::Code(t) => {
                    let ticks = self.text[range.clone()].bytes().take_while(|b| *b == b'`').count();
                    let inner = range.start + ticks..range.end - ticks;
                    self.doc.marked.push(Marked { outer: range.clone(), inner });
                    What::Code(t.clone())
                }
                Ev::SoftBreak => What::Text(" ".into()),
                Ev::HardBreak => What::Break,
                Ev::Emoji(e) => What::Text(e.to_string()),
                Ev::Mention { text, prefix, local } => {
                    What::Mention { text: text.clone(), prefix: prefix.clone(), local: local.clone() }
                }
                Ev::Address { text, url } => {
                    let style = style_of(&open);
                    let index = self.doc.links.len();
                    self.doc.links.push(Link { url: url.clone(), title: String::new() });
                    out.push(Inline { range, style, link: Some(index), what: What::Text(text.clone()) });
                    self.at += 1;
                    continue;
                }
            };
            out.push(Inline { range, style: style_of(&open), link, what });
            self.at += 1;
        }
        // Spaces around dropped HTML or an image's line are no text.
        while matches!(out.last(), Some(Inline { what: What::Text(t), .. }) if t.trim().is_empty()) {
            out.pop();
        }
        out
    }
}

/// A tag that is not closed yet, where it began, and what it holds so far.
type Open<'a> = (&'a Tag<'static>, Range<usize>, Option<Range<usize>>);

fn style_of(open: &[Open]) -> Style {
    let has = |f: fn(&Tag) -> bool| open.iter().any(|(t, ..)| f(t));
    Style {
        bold: has(|t| matches!(t, Tag::Strong)),
        italic: has(|t| matches!(t, Tag::Emphasis)),
        strike: has(|t| matches!(t, Tag::Strikethrough)),
    }
}

pub(crate) fn language(kind: &CodeBlockKind) -> String {
    match kind {
        CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or("").to_string(),
        CodeBlockKind::Indented => String::new(),
    }
}

impl Task {
    /// The edit that flips the mark: one character. `None` when the text at
    /// this place is another one by now.
    pub fn flip(&self, text: &str) -> Option<(Range<usize>, &'static str)> {
        let mark = text.get(self.at.checked_sub(1)?..self.at + 2)?;
        let done = match mark {
            "[ ]" => false,
            "[x]" | "[X]" => true,
            _ => return None,
        };
        (done == self.done).then_some((self.at..self.at + 1, if done { " " } else { "x" }))
    }
}

/// `text` with this task ticked or unticked, or `None` as in [`Task::flip`].
pub fn toggle_task(text: &str, task: Task) -> Option<String> {
    let (range, mark) = task.flip(text)?;
    let mut out = text.to_string();
    out.replace_range(range, mark);
    Some(out)
}
