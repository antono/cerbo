//! What cerbruno has to know of a Markdown text before the kit draws it: the
//! edits that keep mentions, emoji and pictures in a line, the headings and the
//! tables. The text of the page itself is never changed.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::LazyLock;

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use regex::Regex;

use crate::emoji;

/// Stands before a mention in the text the kit gets, so that an escaped
/// `\[Berlin]{schema:Place}` is not taken for one. It draws nothing.
pub const MENTION_MARK: char = '\u{2063}';

/// Around the number of a picture that stands in a line of text, where the kit
/// would show only its words. It draws nothing.
pub const PICTURE_MARK: char = '\u{2064}';

/// `[text]{prefix:Type}`
static MENTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\[[^\[\]\n]+\]\{[A-Za-z_][\w.-]*:[^\s{}\[\]]+\}").expect("a valid pattern")
});
static EMOJI: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r":([a-z0-9_+-]+):").expect("a valid pattern"));

/// Replaces a part of the text.
pub type Edit = (Range<usize>, String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    /// As written, without the `#` marks.
    pub text: String,
    pub offset: usize,
    /// What `#section-137` names it by.
    pub anchor: String,
    /// The top-level block it is.
    pub block: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// The top-level block it is in, and which table of that block it is.
    pub block: usize,
    pub nth: usize,
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub range: Range<usize>,
    pub cells: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub text: String,
    /// In the order of the text, without overlaps.
    pub edits: Vec<Edit>,
    pub blocks: Vec<Block>,
    pub headings: Vec<Heading>,
    pub tables: Vec<Table>,
    /// The addresses of the pictures.
    pub pictures: Vec<String>,
    /// Those of them that a line has instead of a block of their own.
    pub in_line: Vec<InLine>,
}

/// A picture in a table, a heading or bold text, or one that is a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InLine {
    pub address: String,
    pub words: String,
    /// Where the link leads that is only this picture.
    pub link: Option<String>,
}

/// A block at the top level of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Where its line starts.
    pub at: usize,
    /// Stays the same while the text around the block changes, so the view can
    /// stay at it.
    id: usize,
}

impl Block {
    /// The key of its element among those of the text.
    pub fn key(&self) -> String {
        format!("block-{}", self.id)
    }
}

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH
}

impl Parsed {
    pub fn new(text: &str) -> Parsed {
        let mut reader = Reader {
            parsed: Parsed {
                text: text.to_owned(),
                ..Parsed::default()
            },
            ..Reader::default()
        };
        for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
            reader.read(event, range);
        }
        reader.finish()
    }

    /// `range` of the text with the edits in it.
    pub fn edited(&self, range: Range<usize>) -> String {
        let mut out = String::with_capacity(range.len());
        let mut at = range.start;
        for (edit, with) in &self.edits {
            if edit.start >= at && edit.end <= range.end {
                out.push_str(&self.text[at..edit.start]);
                out.push_str(with);
                at = edit.end;
            }
        }
        out.push_str(&self.text[at..range.end]);
        out
    }

    /// The source of each block.
    fn sources(&self) -> Vec<&str> {
        let ends = self.blocks.iter().skip(1).map(|b| b.at);
        let ends = ends.chain([self.text.len()]);
        let ranges = self.blocks.iter().zip(ends);
        ranges
            .map(|(b, end)| self.text[b.at..end].trim_end())
            .collect()
    }

    /// Give the blocks that were in `before` the ids they had there.
    fn follow(&mut self, before: &Parsed) {
        let (old, new) = (before.sources(), self.sources());
        let same = |(a, b): &(&&str, &&str)| a == b;
        let head = old.iter().zip(&new).take_while(same).count();
        let tail = old[head..].iter().rev().zip(new[head..].iter().rev());
        let tail = tail.take_while(same).count();
        let changed = |all: usize| all - head - tail;
        // As many as before: they were edited, not replaced.
        let edited = changed(old.len()) == changed(new.len());
        let mut free = before
            .blocks
            .iter()
            .map(|b| b.id)
            .max()
            .map_or(0, |id| id + 1);
        let all = new.len();
        for (i, block) in self.blocks.iter_mut().enumerate() {
            block.id = if i < head || edited {
                before.blocks[i].id
            } else if i >= all - tail {
                before.blocks[old.len() - (all - i)].id
            } else {
                free += 1;
                free - 1
            };
        }
    }

    pub fn block_of(&self, key: &str) -> Option<usize> {
        self.blocks.iter().position(|b| b.key() == key)
    }

    /// The heading that `#anchor` leads to.
    pub fn heading_at(&self, anchor: &str) -> Option<usize> {
        let anchor = anchor.to_lowercase();
        self.headings.iter().position(|h| h.anchor == anchor)
    }
}

/// Collects a [`Parsed`] from the events of the parser.
#[derive(Default)]
struct Reader {
    parsed: Parsed,
    depth: usize,
    /// Code and links, where nothing is a mention.
    literal: Vec<Range<usize>>,
    in_code: bool,
    /// Text that is shown, joined where it touches.
    prose: Vec<Range<usize>>,
    tables: Vec<Range<usize>>,
    /// Tables, headings and bold text, which keep their pictures in the line.
    lines: Vec<Range<usize>>,
    /// The link being read, and the picture that will stand in a line.
    link: Option<(Range<usize>, String)>,
    picture: Option<(Range<usize>, InLine)>,
    /// The heading being read: its level, where it starts and its content.
    heading: Option<(u8, usize, Option<Range<usize>>)>,
    heading_text: String,
    in_cell: bool,
}

impl Reader {
    fn read(&mut self, event: Event, range: Range<usize>) {
        if let Some((_, _, content)) = &mut self.heading
            && !matches!(event, Event::End(TagEnd::Heading(_)))
        {
            let from = content.as_ref().map_or(range.start, |c| c.start);
            *content = Some(from..range.end);
        }
        match event {
            Event::Start(tag) => {
                if self.depth == 0 {
                    self.block(range.start);
                }
                self.depth += 1;
                self.start(tag, range);
            }
            Event::End(tag) => {
                self.depth -= 1;
                self.end(tag);
            }
            Event::Text(text) => {
                self.words(&text);
                let escaped = range.start.wrapping_sub(1);
                if text.starts_with(['(', '[']) && is_escaped(&self.parsed.text, range.start) {
                    // `\[a\]` is a formula for the kit, and brackets here.
                    let bracket = escape(&text[..1]);
                    self.parsed.edits.push((escaped..range.start + 1, bracket));
                }
                match self.prose.last_mut() {
                    _ if self.in_code => {}
                    Some(last) if last.end == range.start => last.end = range.end,
                    _ => self.prose.push(range),
                }
            }
            Event::Code(text) => {
                self.words(&text);
                add(&mut self.literal, range);
            }
            Event::SoftBreak | Event::HardBreak => self.words(" "),
            Event::Rule if self.depth == 0 => self.block(range.start),
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag, range: Range<usize>) {
        if matches!(
            tag,
            Tag::Heading { .. } | Tag::Table(_) | Tag::Emphasis | Tag::Strong | Tag::Strikethrough
        ) {
            add(&mut self.lines, range.clone());
        }
        if let Tag::Link { dest_url, .. } = &tag {
            self.link = Some((range.clone(), dest_url.to_string()));
        }
        match tag {
            Tag::Heading { level, .. } if self.depth == 1 => {
                self.heading = Some((level as u8, range.start, None));
                self.heading_text.clear();
            }
            Tag::CodeBlock(_) => {
                self.in_code = true;
                add(&mut self.literal, range);
            }
            Tag::Strikethrough if !self.parsed.text[range.clone()].starts_with("~~") => {
                // The kit knows only the double form.
                for at in [range.start, range.end] {
                    self.parsed.edits.push((at..at, "~".into()));
                }
            }
            // `[Berlin]{schema:Place}` where `[Berlin]` is also a reference.
            Tag::Link {
                link_type: LinkType::Shortcut,
                ..
            } => {}
            Tag::Link { .. } => add(&mut self.literal, range),
            Tag::Image { dest_url, .. } => {
                add(&mut self.literal, range.clone());
                let address = dest_url.into_string();
                self.parsed.pictures.push(address.clone());
                self.picture = self.place_in_line(range).map(|(range, link)| {
                    let words = String::new();
                    (
                        range,
                        InLine {
                            address,
                            words,
                            link,
                        },
                    )
                });
            }
            Tag::Table(_) => {
                let block = self.parsed.blocks.len() - 1;
                let same = |t: &&Table| t.block == block;
                let nth = self.parsed.tables.iter().filter(same).count();
                add(&mut self.tables, range);
                self.parsed.tables.push(Table {
                    block,
                    nth,
                    rows: Vec::new(),
                });
            }
            Tag::TableRow => {
                if let Some(table) = self.parsed.tables.last_mut() {
                    // The parser counts the line's end to the row.
                    let line = self.parsed.text[range.clone()].trim_end().len();
                    table.rows.push(Row {
                        range: range.start..range.start + line,
                        cells: Vec::new(),
                    });
                }
            }
            Tag::TableCell => {
                self.in_cell = true;
                if let Some(row) = self.row() {
                    row.cells.push(String::new());
                }
            }
            _ => {}
        }
    }

    /// What a picture in a line stands for: itself, or the link that is only
    /// this picture. `None` for one with a block of its own.
    fn place_in_line(&self, range: Range<usize>) -> Option<(Range<usize>, Option<String>)> {
        let Some((link, address)) = &self.link else {
            return holds(&self.lines, range.start).then_some((range, None));
        };
        let alone = range.start == link.start + 1 && self.parsed.text[range.end..].starts_with(']');
        alone.then(|| (link.clone(), Some(address.clone())))
    }

    fn put_in_line(&mut self, range: Range<usize>, picture: InLine) {
        let number = self.parsed.in_line.len();
        let text = format!("{PICTURE_MARK}{number}{PICTURE_MARK}");
        self.parsed.edits.push((range, text));
        self.parsed.in_line.push(picture);
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Link => self.link = None,
            TagEnd::Image => {
                if let Some((range, picture)) = self.picture.take() {
                    self.put_in_line(range, picture);
                }
            }
            TagEnd::Heading(_) => {
                let Some((level, offset, Some(content))) = self.heading.take() else {
                    return;
                };
                let lines = self.parsed.text[content].lines().map(str::trim);
                let text = lines.collect::<Vec<_>>().join(" ");
                if !text.is_empty() {
                    self.parsed.headings.push(Heading {
                        level,
                        text,
                        offset,
                        anchor: anchor(&self.heading_text),
                        block: self.parsed.blocks.len() - 1,
                    });
                }
            }
            TagEnd::TableCell => self.in_cell = false,
            TagEnd::CodeBlock => self.in_code = false,
            _ => {}
        }
    }

    /// The last body row of the last table. Cells of the header come before any.
    fn row(&mut self) -> Option<&mut Row> {
        self.parsed.tables.last_mut()?.rows.last_mut()
    }

    fn words(&mut self, text: &str) {
        if let Some((_, picture)) = &mut self.picture {
            picture.words.push_str(text);
        }
        if self.heading.is_some() {
            self.heading_text.push_str(text);
        }
        if self.in_cell
            && let Some(cell) = self.row().and_then(|r| r.cells.last_mut())
        {
            cell.push_str(text);
        }
    }

    fn block(&mut self, at: usize) {
        let line = self.parsed.text[..at].rfind('\n').map_or(0, |i| i + 1);
        let id = self.parsed.blocks.len();
        self.parsed.blocks.push(Block { at: line, id });
    }

    fn finish(mut self) -> Parsed {
        let front = front_matter(&self.parsed.text);
        self.parsed.headings.retain(|h| h.offset >= front);
        self.mentions();
        self.emoji();
        self.parsed.edits.sort_by_key(|(range, _)| range.start);
        number_anchors(&mut self.parsed.headings);
        self.parsed
    }

    fn mentions(&mut self) {
        let text = &self.parsed.text;
        for found in MENTION.find_iter(text) {
            let range = found.range();
            // What follows an escaped bracket was read already.
            if is_escaped(text, range.start)
                || holds(&self.literal, range.start)
                || (found.as_str().contains('|') && holds(&self.tables, range.start))
            {
                continue;
            }
            let with = format!("{MENTION_MARK}{}", escape(found.as_str()));
            self.parsed.edits.push((range, with));
        }
    }

    fn emoji(&mut self) {
        let text = &self.parsed.text;
        let mut taken: Vec<_> = self.parsed.edits.iter().map(|(r, _)| r.clone()).collect();
        taken.sort_by_key(|r| r.start);
        let mut edits = Vec::new();
        for prose in &self.prose {
            let mut at = prose.start;
            // The closing colon of one name may open the next.
            while let Some(found) = EMOJI.captures(&text[at..prose.end]) {
                let whole = found.get(0).expect("the whole match").range();
                let range = at + whole.start..at + whole.end;
                let free = !holds(&taken, range.start);
                match emoji::named(&found[1]) {
                    Some(emoji) if free && !in_address(text, range.start) => {
                        at = range.end;
                        edits.push((range, emoji.to_owned()));
                    }
                    _ => at = range.end - 1,
                }
            }
        }
        self.parsed.edits.extend(edits);
    }
}

/// Add the next range of the text; one inside the last changes nothing.
fn add(ranges: &mut Vec<Range<usize>>, range: Range<usize>) {
    if ranges.last().is_none_or(|last| last.end <= range.start) {
        ranges.push(range);
    }
}

/// Whether one of the `ranges`, which are in order, has the place `at`.
fn holds(ranges: &[Range<usize>], at: usize) -> bool {
    let next = ranges.partition_point(|r| r.start <= at);
    next > 0 && ranges[next - 1].contains(&at)
}

/// Where the YAML before the text ends; 0 without any.
fn front_matter(text: &str) -> usize {
    let mut at = 0;
    for (i, line) in text.split_inclusive('\n').enumerate() {
        at += line.len();
        match (i, line.trim_end()) {
            (0, "---") => {}
            (0, _) => return 0,
            (_, "---" | "...") => return at,
            _ => {}
        }
    }
    0
}

/// Whether the word at `at` is an address written without link syntax.
fn in_address(text: &str, at: usize) -> bool {
    let word = text[..at].rsplit(char::is_whitespace).next();
    word.is_some_and(|w| w.contains("://") || w.contains("www."))
}

fn is_escaped(text: &str, at: usize) -> bool {
    let slashes = text[..at].bytes().rev().take_while(|b| *b == b'\\');
    slashes.count() % 2 == 1
}

/// `text` so that Markdown shows exactly these letters. Not with backslashes:
/// the kit takes `\[x\]` for a formula.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '.' | ',' | ' ' => out.push(c),
            c if c.is_ascii_punctuation() => out.push_str(&format!("&#{};", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn extension(name: &str) -> Option<String> {
    let (stem, extension) = name.rsplit_once('.')?;
    (!stem.is_empty()).then(|| extension.to_lowercase())
}

/// As GitHub makes it: lower case, no punctuation, a hyphen for each space.
fn anchor(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// The second "Notes" of a page is `notes-1`.
fn number_anchors(headings: &mut [Heading]) {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for heading in headings {
        let count = seen.entry(heading.anchor.clone()).or_default();
        if *count > 0 {
            heading.anchor = format!("{}-{count}", heading.anchor);
        }
        *count += 1;
    }
}

/// How deep each heading sits in the tree. A page that starts at `##` still
/// starts at depth 0.
pub fn depths(levels: impl IntoIterator<Item = u8>) -> Vec<usize> {
    let mut above: Vec<u8> = Vec::new();
    let depth = |level: u8| {
        while above.last().is_some_and(|l| *l >= level) {
            above.pop();
        }
        above.push(level);
        above.len() - 1
    };
    levels.into_iter().map(depth).collect()
}

/// The texts read last, by the key they are drawn under.
#[derive(Default)]
pub struct Texts {
    read: HashMap<String, Rc<Parsed>>,
    /// How often one was parsed, for the tests of the speed.
    pub parses: u64,
}

/// More texts than one window shows at a time, so a long chat is not read
/// again at each frame.
const TEXTS: usize = 1000;

impl Texts {
    pub fn read(&mut self, key: &str, text: &str) -> Rc<Parsed> {
        if let Some(parsed) = self.read.get(key).filter(|p| p.text == text) {
            return parsed.clone();
        }
        if self.read.len() >= TEXTS {
            self.read.clear();
        }
        self.parses += 1;
        let mut parsed = Parsed::new(text);
        if let Some(before) = self.read.get(key) {
            parsed.follow(before);
        }
        let parsed = Rc::new(parsed);
        self.read.insert(key.to_owned(), parsed.clone());
        parsed
    }

    pub fn get(&self, key: &str) -> Option<&Rc<Parsed>> {
        self.read.get(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(text: &str) -> String {
        Parsed::new(text).edited(0..text.len())
    }

    fn headings(text: &str) -> Vec<(u8, String, usize)> {
        let headings = Parsed::new(text).headings;
        headings
            .into_iter()
            .map(|h| (h.level, h.text, h.offset))
            .collect()
    }

    fn titles(text: &str) -> Vec<String> {
        headings(text)
            .into_iter()
            .map(|(_, text, _)| text)
            .collect()
    }

    #[test]
    fn double_brackets_are_plain_text() {
        for text in ["See [[My page]].", "![[a_b.png]]", "**![[a.txt]]**"] {
            let parsed = Parsed::new(text);
            assert!(parsed.edits.is_empty(), "{text}: {:?}", parsed.edits);
            assert!(parsed.pictures.is_empty() && parsed.in_line.is_empty());
        }
    }

    #[test]
    fn a_picture_in_a_line_is_marked() {
        let parsed = Parsed::new(
            "![a](x.png) [![b *c*](y.png)](https://example.org) **![z](assets/z.png)** [w ![d](v.png)](#w)",
        );
        let m = PICTURE_MARK;
        assert_eq!(
            parsed.edited(0..parsed.text.len()),
            format!("![a](x.png) {m}0{m} **{m}1{m}** [w ![d](v.png)](#w)")
        );
        let link = Some("https://example.org".to_owned());
        assert_eq!(
            (parsed.in_line[0].words.as_str(), &parsed.in_line[0].link),
            ("b c", &link)
        );
        assert_eq!(parsed.in_line[1].address, "assets/z.png");
        assert_eq!(parsed.pictures.len(), 4);
        let table = Parsed::new("| a |\n|---|\n| ![d](v.png) |\n");
        assert_eq!(table.in_line.len(), 1);
    }

    #[test]
    fn code_and_escaped_brackets_stay() {
        for text in [
            "`[[Page]]`",
            "```\n[[Page]] :rocket: ~a~\n```",
            "    [[Page]]",
            "`:rocket:`",
            "https://x.test/:rocket:/137",
            "[a](http://x.test/[[Page]])",
        ] {
            assert_eq!(whole(text), text, "{text}");
        }
    }

    #[test]
    fn escaped_brackets_are_no_syntax_and_no_formula() {
        assert_eq!(whole("\\[[Page]]"), "&#91;[Page]]");
        assert_eq!(
            whole("\\[Berlin]{schema:Place}"),
            "&#91;Berlin]{schema:Place}"
        );
        assert_eq!(whole("\\[137\\] `\\[137\\]`"), "&#91;137\\] `\\[137\\]`");
    }

    #[test]
    fn a_mention_is_marked_and_kept() {
        assert_eq!(
            whole("[Berlin]{schema:Place}"),
            "\u{2063}&#91;Berlin&#93;&#123;schema&#58;Place&#125;"
        );
        assert_eq!(whole("[Berlin]{no type}"), "[Berlin]{no type}");
    }

    #[test]
    fn emoji_and_single_tildes() {
        assert_eq!(
            whole(":rocket: at 10:30:45 :nothing:"),
            "🚀 at 10:30:45 :nothing:"
        );
        assert_eq!(whole("a:smile::rocket:"), "a😄🚀");
        assert_eq!(whole("~one~ ~~two~~"), "~~one~~ ~~two~~");
    }

    #[test]
    fn tables_with_their_rows() {
        let text = "x\n\n| a | b |\n|---|---|\n| 1 | [[P]] |\n| 2 | `c` |\n";
        let table = Parsed::new(text).tables.remove(0);
        assert_eq!((table.block, table.nth), (1, 0));
        let rows: Vec<_> = table.rows.iter().map(|r| &text[r.range.clone()]).collect();
        assert_eq!(rows, ["| 1 | [[P]] |", "| 2 | `c` |"]);
        assert_eq!(table.rows[1].cells, ["2", "c"]);
    }

    #[test]
    fn blocks_keep_their_keys_when_others_come() {
        let ids = |texts: &[&str]| {
            let mut all = Texts::default();
            let reads = texts.iter().map(|text| all.read("page", text));
            let last = reads.last().expect("a text");
            last.blocks.iter().map(|b| b.id).collect::<Vec<_>>()
        };
        assert_eq!(ids(&["a\n\nb\n\nc", "new\n\na\n\nb\n\nc"]), [3, 0, 1, 2]);
        assert_eq!(ids(&["a\n\nb\n\nc", "a\n\nB\n\nc"]), [0, 1, 2]);
        assert_eq!(ids(&["a\n\nb\n\nc", "a\n\nc"]), [0, 2]);
        assert_eq!(ids(&["a\n\nb", "a\n\nx\n\ny\n\nb", "b"]), [1]);
    }

    #[test]
    fn anchors_are_those_of_github() {
        let text = "# Section 137\n## What's *new*?\n## Section 137\n";
        let parsed = Parsed::new(text);
        let anchors: Vec<_> = parsed.headings.iter().map(|h| h.anchor.as_str()).collect();
        assert_eq!(anchors, ["section-137", "whats-new", "section-137-1"]);
        assert_eq!(parsed.heading_at("Section-137"), Some(0));
    }

    // The cases of `src/lib/outline.test.ts`.

    #[test]
    fn headings_in_order() {
        let text = "# Plan\n\ntext\n\n## Budget\n## Risks\n";
        assert_eq!(
            headings(text),
            [
                (1, "Plan".into(), 0),
                (2, "Budget".into(), 14),
                (2, "Risks".into(), 24)
            ]
        );
    }

    #[test]
    fn underlined_headings() {
        let text = "Title\n=====\n\ntext\n\nSection\n-------\nmore\n";
        assert_eq!(
            headings(text),
            [(1, "Title".into(), 0), (2, "Section".into(), 19)]
        );
        let mixed = "# One\nTwo\n---\n### Three\nFour\n=\n";
        assert_eq!(titles(mixed), ["One", "Two", "Three", "Four"]);
        assert_eq!(
            titles("First line\nsecond line\n===\n"),
            ["First line second line"]
        );
    }

    #[test]
    fn rules_items_and_quotes_are_no_headings() {
        for text in [
            "text\n\n---\n\n===\n",
            "- item\n---\n> quote\n---\n",
            "- item\n  continued\n---\n",
            "- item\ncontinued lazily\n---\n",
            "1. item\n   more\n===\n",
            "- item\n\n  second paragraph\n---\n",
            "> quote\nlazy line\n---\n",
            "<div>\ntext\n---\n",
            "<br>\n---\n",
            "```\nNot a title\n=====\n```\n",
            "",
            "just text\n#not-a-heading\n",
        ] {
            assert_eq!(titles(text), Vec::<String>::new(), "{text}");
        }
    }

    #[test]
    fn headings_after_other_blocks() {
        for (text, title) in [
            ("<!-- note\nmore\n-->\ntext after\n---\n", "text after"),
            ("<b>Bold</b> title\n---\n", "<b>Bold</b> title"),
            ("- item\n\nTitle\n---\n", "Title"),
            ("> quote\n\nTitle\n===\n", "Title"),
            ("<div>x</div>\n\nTitle\n---\n", "Title"),
            ("- item\n---\nTitle\n---\n", "Title"),
            ("## Title ##  \n#\n### \n", "Title"),
            ("# C#\n", "C#"),
            ("````\n```\n# inside\n````\n# out", "out"),
        ] {
            assert_eq!(titles(text), [title], "{text}");
        }
    }

    #[test]
    fn yaml_before_the_text_has_no_headings() {
        let text = "---\ntitle: Plan\n# a yaml comment\n---\n# Real\nBody\n---\n";
        assert_eq!(titles(text), ["Real", "Body"]);
        assert_eq!(titles("---\n# Real\n"), ["Real"]);
    }

    #[test]
    fn windows_line_ends_and_seven_hashes() {
        let text = "# One\r\n####### seven\r\n## Two\r\n";
        assert_eq!(titles(text), ["One", "Two"]);
        assert_eq!(headings(text)[1].2, text.find("## Two").unwrap());
    }

    #[test]
    fn depths_nest_by_level() {
        assert_eq!(depths([2, 3, 3, 2, 1]), [0, 1, 1, 0, 0]);
        assert_eq!(depths([1, 4, 2]), [0, 1, 1]);
    }
}
