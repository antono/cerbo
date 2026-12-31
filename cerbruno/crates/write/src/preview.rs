//! Live preview: what a Markdown text looks like, as byte ranges over the
//! unchanged text (design D2). Nothing here changes or copies the text.
//!
//! The text is cut into its top-level blocks. An edit parses only the block it
//! touches and its neighbours, so a key costs the same on a long page as on a
//! short one.

use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};

use pulldown_cmark::{
    Alignment, BrokenLink, CodeBlockKind, CowStr, Event, LinkType, Options, Parser, Tag, TagEnd,
};
use regex::Regex;

pub const STRONG: u16 = 1;
pub const EMPHASIS: u16 = 1 << 1;
pub const STRIKE: u16 = 1 << 2;
/// Inline code.
pub const CODE: u16 = 1 << 3;
/// Fixed-width text: code blocks and tables shown as text.
pub const MONO: u16 = 1 << 4;
/// The text of a link or a typed mention.
pub const LINK: u16 = 1 << 5;
/// Quoted text.
pub const QUOTED: u16 = 1 << 6;
/// Markdown syntax, for the places where it is shown.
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

    pub fn without(self, flag: u16) -> Look {
        Look {
            flags: self.flags & !flag,
            ..self
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    Code,
    Quote,
}

/// Where a link leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aim {
    /// `[Text](href)`
    Href(String),
    /// `[Text]{prefix:Type}`: the prefix.
    Mention(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub range: Range<usize>,
    /// The part that stays visible.
    pub text: Range<usize>,
    pub aim: Aim,
}

/// The box of a task: the three characters `[ ]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub mark: Range<usize>,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    /// Whole lines.
    pub lines: Range<usize>,
    pub aligns: Vec<Alignment>,
    /// The header first; each cell is a range of the text.
    pub rows: Vec<Vec<Range<usize>>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub range: Range<usize>,
    /// The line it is in, without the break.
    pub line: Range<usize>,
    /// Nothing else is on its line.
    pub alone: bool,
    pub alt: String,
    pub title: String,
    pub src: String,
}

/// The inside of a fenced block with a language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    pub range: Range<usize>,
    pub language: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Syntax {
    range: Range<usize>,
    /// Shown as written while the selection touches this range.
    scope: Range<usize>,
    /// Drawn in its place; empty hides it.
    instead: &'static str,
}

/// One top-level block and the empty lines after it. Every range counts from
/// the block's first byte, so an edit elsewhere on the page leaves it alone.
#[derive(Debug, Default)]
pub struct Shown {
    /// Another one for each parse: what is made from a block is kept under it.
    pub id: u64,
    /// Sorted ranges that do not overlap; plain text is left out.
    pub looks: Vec<(Range<usize>, Look)>,
    pub blocks: Vec<(Range<usize>, Block)>,
    pub links: Vec<Link>,
    pub tasks: Vec<Task>,
    pub tables: Vec<Table>,
    pub pictures: Vec<Picture>,
    pub code: Vec<Code>,
    syntax: Vec<Syntax>,
}

impl PartialEq for Shown {
    fn eq(&self, o: &Shown) -> bool {
        self.looks == o.looks
            && self.blocks == o.blocks
            && self.links == o.links
            && self.tasks == o.tasks
            && self.tables == o.tables
            && self.pictures == o.pictures
            && self.code == o.code
            && self.syntax == o.syntax
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    /// Its place in the text.
    pub at: usize,
    /// May hold a definition `[label]: url`, which other blocks depend on. The
    /// parser does not tell of one whose label is taken.
    defines: bool,
    pub shown: Rc<Shown>,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Preview {
    pub pieces: Vec<Piece>,
    /// The labels defined anywhere in the text.
    labels: BTreeSet<String>,
}

/// Whether the selection touches `range`; its two ends belong to it.
pub fn touches((a, b): (usize, usize), range: &Range<usize>) -> bool {
    a <= range.end && b >= range.start
}

/// `range` of a block that starts at `at`, in the text.
pub fn shift(range: &Range<usize>, at: usize) -> Range<usize> {
    range.start + at..range.end + at
}

type Hidden = (Vec<Range<usize>>, Vec<(Range<usize>, &'static str)>);

impl Shown {
    /// The syntax that is hidden where nobody writes.
    pub fn marks(&self) -> impl Iterator<Item = &Range<usize>> {
        self.syntax.iter().map(|s| &s.range)
    }

    /// The ranges to hide and those to draw as something else, for a selection
    /// counted from the block's start.
    pub fn hidden(&self, selection: Option<(usize, usize)>, at: usize, out: &mut Hidden) {
        for s in &self.syntax {
            if selection.is_some_and(|sel| touches(sel, &s.scope)) {
                continue;
            }
            if s.instead.is_empty() {
                out.0.push(shift(&s.range, at));
            } else {
                out.1.push((shift(&s.range, at), s.instead));
            }
        }
    }
}

impl Preview {
    pub fn parse(text: &str) -> Preview {
        let mut labels = BTreeSet::new();
        let pieces = parse(text, 0, &mut labels);
        Preview { pieces, labels }
    }

    /// The preview of `new`, made from this one of `old`, which is the same up
    /// to `head` and in its last `tail` bytes.
    pub fn update(&mut self, old: &str, new: &str, (head, tail): (usize, usize)) {
        let edited = old.len() - tail;
        let moved = |at: usize| at + new.len() - old.len();
        let place = |at: usize| self.pieces.partition_point(|p| p.at <= at);
        // The block before the edit may take in the edited one, and the edit
        // may change what the next one belongs to.
        let first = place(head).saturating_sub(2);
        let mut last = place(edited);
        let Some(from) = self.pieces.get(first).map(|p| p.at) else {
            *self = Preview::parse(new);
            return;
        };
        loop {
            // The parse reaches over one untouched block. If that one still
            // starts where it did, nothing after it can differ.
            let kept = self.pieces.get(last).map(|p| moved(p.at));
            let to = self.pieces.get(last + 1).map_or(new.len(), |p| moved(p.at));
            let mut labels = self.labels.clone();
            let mut fresh = parse(&new[from..to], from, &mut labels);
            // The rest of a definition's paragraph starts where the definition ends.
            let replaced = &self.pieces[first.saturating_sub(1)..self.pieces.len().min(last + 1)];
            if fresh.iter().chain(replaced).any(|p| p.defines) {
                *self = Preview::parse(new);
                return;
            }
            let end = match kept {
                Some(at) => fresh.iter().position(|p| p.at == at),
                None => Some(fresh.len()),
            };
            let Some(end) = end else {
                last = (last + 2 * (last - first)).min(self.pieces.len());
                continue;
            };
            fresh.truncate(end);
            for piece in &mut self.pieces[last..] {
                piece.at = moved(piece.at);
            }
            self.pieces.splice(first..last, fresh);
            return;
        }
    }

    /// The block with `at` and the place of `at` in it.
    pub fn piece(&self, at: usize) -> Option<(&Piece, usize)> {
        let i = self.pieces.partition_point(|p| p.at <= at).checked_sub(1)?;
        Some((&self.pieces[i], at - self.pieces[i].at))
    }

    /// The link whose visible text or marks hold the character at `at`.
    pub fn link(&self, at: usize) -> Option<&Link> {
        let (piece, at) = self.piece(at)?;
        piece.shown.links.iter().find(|l| l.range.contains(&at))
    }

    /// The box of the task that holds the character at `at`, in the text.
    pub fn task(&self, at: usize) -> Option<Range<usize>> {
        let (piece, inside) = self.piece(at)?;
        let found = piece.shown.tasks.iter();
        let task = found.clone().find(|t| t.mark.contains(&inside))?;
        Some(shift(&task.mark, piece.at))
    }

    /// Whether `at` is in a code block or in inline code.
    pub fn in_code(&self, at: usize) -> bool {
        let Some((piece, at)) = self.piece(at) else {
            return false;
        };
        let shown = &piece.shown;
        let code = shown.blocks.iter().filter(|(_, b)| *b == Block::Code);
        let inline = shown.looks.iter().filter(|(_, l)| l.has(CODE));
        code.map(|(r, _)| r).any(|r| r.start <= at && at <= r.end)
            || inline.map(|(r, _)| r).any(|r| r.start <= at && at <= r.end)
    }

    /// The ranges to hide and those to draw as something else, for a selection
    /// `(start, end)`, or `None` while the text has no focus.
    pub fn hidden(&self, selection: Option<(usize, usize)>) -> Hidden {
        let mut out = Hidden::default();
        for (i, piece) in self.pieces.iter().enumerate() {
            let next = self.pieces.get(i + 1).map_or(usize::MAX, |p| p.at);
            let inside = selection
                .filter(|sel| touches(*sel, &(piece.at..next)))
                .map(|(a, b)| (a.saturating_sub(piece.at), b - piece.at));
            piece.shown.hidden(inside, piece.at, &mut out);
        }
        out
    }
}

/// How many bytes two texts share at their start and, after that, at their end.
pub fn unchanged(old: &str, new: &str) -> (usize, usize) {
    let (a, b) = (old.as_bytes(), new.as_bytes());
    let mut head = same(a.iter().zip(b), a.chunks(256).zip(b.chunks(256)));
    while !old.is_char_boundary(head) || !new.is_char_boundary(head) {
        head -= 1;
    }
    let (a, b) = (&a[head..], &b[head..]);
    let mut tail = same(
        a.iter().rev().zip(b.iter().rev()),
        a.rchunks(256).zip(b.rchunks(256)),
    );
    while !old.is_char_boundary(old.len() - tail) || !new.is_char_boundary(new.len() - tail) {
        tail -= 1;
    }
    (head, tail)
}

/// Whole chunks are compared first, which is much faster than bytes.
fn same<'a>(
    bytes: impl Iterator<Item = (&'a u8, &'a u8)>,
    chunks: impl Iterator<Item = (&'a [u8], &'a [u8])>,
) -> usize {
    let whole = 256 * chunks.take_while(|(a, b)| a.len() == 256 && a == b).count();
    whole + bytes.skip(whole).take_while(|(a, b)| a == b).count()
}

const OPTIONS: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_STRIKETHROUGH)
    .union(Options::ENABLE_TASKLISTS);

/// Labels are compared without case and with one space for any white space.
fn label(raw: &str) -> String {
    let words: Vec<String> = raw.split_whitespace().map(str::to_lowercase).collect();
    words.join(" ")
}

/// The blocks of `text`, which stands at `at` in the page. `labels` are those
/// known from elsewhere; the ones defined here are added.
fn parse(text: &str, at: usize, labels: &mut BTreeSet<String>) -> Vec<Piece> {
    let known = labels.clone();
    let mut resolve = |link: BrokenLink<'_>| {
        known
            .contains(&label(&link.reference))
            .then_some((CowStr::Borrowed(""), CowStr::Borrowed("")))
    };
    let parser = Parser::new_with_broken_link_callback(text, OPTIONS, Some(&mut resolve));
    let defined = parser.reference_definitions().iter();
    labels.extend(defined.map(|(name, _)| label(name)));
    let mut pieces: Vec<Piece> = Vec::new();
    let mut add = |range: Range<usize>, events: &mut Vec<(Event, Range<usize>)>| {
        let shown = Builder::new(&text[range.clone()], range.start).build(events.drain(..));
        pieces.push(Piece {
            at: at + range.start,
            defines: text[range].contains("]:"),
            shown: Rc::new(shown),
        });
    };
    let mut events: Vec<(Event, Range<usize>)> = Vec::new();
    let (mut start, mut depth) = (0, 0);
    for (event, range) in parser.into_offset_iter() {
        if depth == 0 && !events.is_empty() {
            let line = text[..range.start].rfind('\n').map_or(0, |i| i + 1);
            if line > start {
                add(start..line, &mut events);
                start = line;
            }
        }
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => {}
        }
        events.push((event, range));
    }
    add(start..text.len(), &mut events);
    pieces
}

static MENTIONS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]\n]+)\]\{([^}\n]+)\}").expect("a valid pattern"));

/// A Markdown element whose end has not been read yet.
struct Open<'a> {
    tag: Tag<'a>,
    range: Range<usize>,
    /// From its first child's start to its last child's end.
    inner: Option<Range<usize>>,
    task: Option<(Range<usize>, bool)>,
}

struct Builder<'t> {
    text: &'t str,
    /// Where the block starts in the text the parser read.
    at: usize,
    layers: Vec<(Range<usize>, u16)>,
    headings: Vec<(Range<usize>, u8)>,
    /// Where nothing of Cerbo's own syntax is looked for.
    raw: Vec<Range<usize>>,
    out: Shown,
}

impl<'t> Builder<'t> {
    fn new(text: &'t str, at: usize) -> Builder<'t> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Builder {
            text,
            at,
            layers: Vec::new(),
            headings: Vec::new(),
            raw: Vec::new(),
            out: Shown {
                id: NEXT.fetch_add(1, Ordering::Relaxed),
                ..Shown::default()
            },
        }
    }

    fn build<'e>(mut self, events: impl Iterator<Item = (Event<'e>, Range<usize>)>) -> Shown {
        let mut open: Vec<Open> = Vec::new();
        let mut quotes = 0;
        for (event, range) in events {
            let range = range.start - self.at..range.end - self.at;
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
                    match &tag {
                        Tag::BlockQuote(_) => quotes += 1,
                        Tag::Table(aligns) => self.out.tables.push(Table {
                            lines: self.lines(&range),
                            aligns: aligns.clone(),
                            rows: Vec::new(),
                        }),
                        Tag::TableHead | Tag::TableRow => {
                            if let Some(table) = self.out.tables.last_mut() {
                                table.rows.push(Vec::new());
                            }
                        }
                        _ => {}
                    }
                    open.push(Open {
                        tag,
                        range,
                        inner: None,
                        task: None,
                    });
                }
                Event::End(end) => {
                    let Some(done) = open.pop() else { continue };
                    if end == TagEnd::TableCell
                        && let Some(table) = self.out.tables.last_mut()
                        && let Some(row) = table.rows.last_mut()
                    {
                        let cell = &self.text[done.range.clone()];
                        let start = done.range.start + cell.len() - cell.trim_start().len();
                        row.push(start..(done.range.start + cell.trim_end().len()).max(start));
                    }
                    if matches!(done.tag, Tag::BlockQuote(_)) {
                        quotes -= 1;
                        // The outer quote covers the markers of the inner ones.
                        if quotes > 0 {
                            continue;
                        }
                    }
                    self.element(done);
                }
                Event::Code(_) => {
                    let ticks = self.text[range.clone()]
                        .bytes()
                        .take_while(|b| *b == b'`')
                        .count();
                    let inner = range.start + ticks..range.end - ticks;
                    self.raw.push(range.clone());
                    self.wrapped(range, Some(inner), CODE);
                }
                Event::TaskListMarker(done) => {
                    if let Some(item) = open.iter_mut().rev().find(|o| matches!(o.tag, Tag::Item)) {
                        item.task = Some((range, done));
                    }
                }
                Event::Rule | Event::Html(_) | Event::InlineHtml(_) => self.layer(&range, SYNTAX),
                _ => {}
            }
        }
        self.own_syntax();
        self.finish()
    }

    /// An element read to its end.
    fn element(&mut self, done: Open) {
        match done.tag {
            Tag::Table(_) => self.layer(&done.range, MONO),
            Tag::BlockQuote(_) => self.quote(done.range),
            Tag::CodeBlock(kind) => {
                self.raw.push(done.range.clone());
                let language = match kind {
                    CodeBlockKind::Fenced(info) => Some(info),
                    CodeBlockKind::Indented => None,
                };
                if let (Some(info), Some(inner)) = (&language, done.inner)
                    && let Some(name) = info.split_whitespace().next()
                {
                    self.out.code.push(Code {
                        range: inner,
                        language: name.to_lowercase(),
                    });
                }
                self.code_block(done.range, language.is_some());
            }
            Tag::Heading { level, .. } => self.heading(done.range, done.inner, level as u8),
            Tag::Item => self.item(done.range, done.task),
            Tag::Strong => self.wrapped(done.range, done.inner, STRONG),
            Tag::Emphasis => self.wrapped(done.range, done.inner, EMPHASIS),
            Tag::Strikethrough => self.wrapped(done.range, done.inner, STRIKE),
            Tag::Link {
                link_type: LinkType::Inline | LinkType::Autolink | LinkType::Email,
                dest_url,
                ..
            } => {
                if let Some(text) = done.inner.clone() {
                    self.out.links.push(Link {
                        range: done.range.clone(),
                        text,
                        aim: Aim::Href(dest_url.into_string()),
                    });
                }
                self.wrapped(done.range, done.inner, LINK);
            }
            Tag::Image {
                link_type: LinkType::Inline,
                dest_url,
                title,
                ..
            } => self.picture(done.range, done.inner, &dest_url, &title),
            Tag::Image { .. } => {
                self.raw.push(done.range.clone());
                self.layer(&done.range, SYNTAX);
            }
            Tag::HtmlBlock => self.raw.push(done.range),
            _ => {}
        }
    }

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

    fn syntax(&mut self, range: Range<usize>, scope: Range<usize>, instead: &'static str) {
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
        self.syntax(range.start..inner.start, range.clone(), "");
        self.syntax(inner.end..range.end, range, "");
    }

    fn heading(&mut self, range: Range<usize>, inner: Option<Range<usize>>, level: u8) {
        let lines = self.lines(&range);
        // An underlined heading keeps its underline: hiding it would leave an empty line.
        if let Some(inner) = inner
            && self.text[range.clone()].starts_with('#')
        {
            self.syntax(range.start..inner.start, lines.clone(), "");
            let tail = inner.end..lines.end;
            if !self.text[tail.clone()].trim().is_empty() {
                self.syntax(tail, lines.clone(), "");
            }
        }
        self.headings.push((lines, level));
    }

    fn item(&mut self, range: Range<usize>, task: Option<(Range<usize>, bool)>) {
        if !self.text[range.clone()].starts_with(['-', '*', '+']) {
            return;
        }
        let bullet = range.start..range.start + 1;
        let line = self.lines(&bullet);
        match task {
            Some((mark, done)) => {
                self.syntax(range.start..mark.start, line.clone(), "");
                self.syntax(mark.clone(), line, if done { "☑" } else { "☐" });
                self.out.tasks.push(Task { mark, done });
            }
            None => self.syntax(bullet, line, "•"),
        }
    }

    fn quote(&mut self, range: Range<usize>) {
        let lines = self.lines(&range);
        let mut at = range.start;
        while at < range.end {
            let line = &self.text[at..range.end];
            let line = &line[..line.find('\n').map_or(line.len(), |i| i + 1)];
            let mark = line.len() - line.trim_start_matches([' ', '>']).len();
            if line[..mark].contains('>') {
                self.syntax(at..at + mark, lines.clone(), "");
            }
            at += line.len();
        }
        self.layer(&range, QUOTED);
        self.out.blocks.push((lines, Block::Quote));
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
            self.syntax(from..first, lines.clone(), "");
            if let Some(last) = self.text[lines.clone()]
                .rfind('\n')
                .map(|i| lines.start + i)
                && self.text[last..lines.end]
                    .trim_start_matches(['\n', ' ', '>'])
                    .starts_with(['`', '~'])
            {
                self.syntax(last..lines.end, lines.clone(), "");
            }
        }
        self.out.blocks.push((lines, Block::Code));
    }

    fn picture(&mut self, range: Range<usize>, alt: Option<Range<usize>>, src: &str, title: &str) {
        self.raw.push(range.clone());
        self.layer(&range, SYNTAX);
        let line = self.lines(&range);
        let alone = self.text[line.start..range.start].trim().is_empty()
            && self.text[range.end..line.end].trim().is_empty();
        self.out.pictures.push(Picture {
            range,
            line,
            alone,
            alt: alt.map(|r| self.text[r].to_owned()).unwrap_or_default(),
            title: title.to_owned(),
            src: src.to_owned(),
        });
    }

    /// Typed mentions (`cerbo_core::annotations`), found everywhere but in
    /// code, pictures and HTML.
    fn own_syntax(&mut self) {
        // Most blocks have none: do not start the pattern for them.
        if !self.text.contains("]{") {
            return;
        }
        for found in MENTIONS.captures_iter(self.text) {
            let part = |i| found.get(i);
            if let (Some(whole), Some(name), Some(kind)) = (part(0), part(1), part(2)) {
                let prefix = kind.as_str().split(':').next().unwrap_or_default();
                let aim = Aim::Mention(prefix.to_owned());
                self.own_link(whole.range(), name.range(), aim);
            }
        }
    }

    fn own_link(&mut self, range: Range<usize>, text: Range<usize>, aim: Aim) {
        let overlaps = |r: &Range<usize>| r.start < range.end && range.start < r.end;
        if self.raw.iter().any(overlaps) || self.out.links.iter().any(|l| overlaps(&l.range)) {
            return;
        }
        self.wrapped(range.clone(), Some(text.clone()), LINK);
        self.out.links.push(Link { range, text, aim });
    }

    /// Cut the overlapping layers into ranges with one look each.
    fn finish(mut self) -> Shown {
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
        self.out.links.sort_by_key(|l| l.range.start);
        self.out
    }
}

#[cfg(test)]
mod tests;
