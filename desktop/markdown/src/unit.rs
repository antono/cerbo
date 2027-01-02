//! The page as text for a text buffer: one [`Unit`] for each block that can
//! change alone. Pure, and comparable: a unit that is equal to the one shown
//! is left alone.

use crate::context::{Context, ImageSource, LinkTarget, MentionType, NOT_DOWNLOADED};
use crate::doc::*;
use std::ops::Range;

/// Where a widget sits in the text.
pub(crate) const SLOT: char = '\u{FFFC}';

/// Lengths are in pixels at the platform's normal text size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Look {
    /// Of whole paragraphs. `hang` is the room of a list mark, where the tab
    /// after it ends.
    Layout {
        left: u16,
        hang: u16,
        above: u16,
        tall: bool,
    },
    Heading(u8),
    Bold,
    Italic,
    Strike,
    Code,
    Link,
    /// A link that opens nothing, or not yet.
    DeadLink,
    Mention,
    UnknownMention,
    Quiet,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Slot {
    Task {
        /// From the start of the unit in the source.
        at: usize,
        done: bool,
        label: String,
    },
    Code {
        lang: String,
        text: String,
    },
    Diagram(String),
    Table(TableModel),
    Image {
        source: ImageSource,
        alt: String,
        title: String,
        link: Option<LinkTarget>,
    },
    Rule,
}

impl Slot {
    /// A guess of its height, for the scrollbar until it is shown.
    pub fn height(&self) -> i32 {
        match self {
            Slot::Task { .. } => 0,
            Slot::Code { text, .. } => 48 + 20 * text.lines().count().max(1) as i32,
            Slot::Diagram(_) => 200,
            Slot::Table(t) => 40 + 37 * t.rows.len() as i32,
            Slot::Image { .. } => 160,
            Slot::Rule => 1,
        }
    }

    /// What it adds to copied text.
    pub fn plain(&self) -> String {
        match self {
            Slot::Task { done, .. } => if *done { "[x]" } else { "[ ]" }.into(),
            Slot::Code { text, .. } | Slot::Diagram(text) => text.trim_end_matches('\n').into(),
            Slot::Table(t) => {
                let row = |cells: &Vec<Cell>| cells.iter().map(|c| c.plain.as_str()).collect::<Vec<_>>().join("\t");
                std::iter::once(&t.head).chain(&t.rows).map(row).collect::<Vec<_>>().join("\n")
            }
            Slot::Image { alt, .. } => alt.clone(),
            Slot::Rule => String::new(),
        }
    }
}

/// A table with its links looked up, ready to be shown.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableModel {
    pub(crate) columns: Vec<pulldown_cmark::Alignment>,
    pub(crate) head: Vec<Cell>,
    pub(crate) rows: Vec<Vec<Cell>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Cell {
    pub plain: String,
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Part {
    pub style: Style,
    pub link: Option<UnitLink>,
    pub what: PartKind,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PartKind {
    Text(String),
    Code(String),
    Mention { text: String, tip: String, known: bool },
    Image { source: ImageSource, alt: String },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UnitLink {
    pub target: LinkTarget,
    /// As it was written, for the address under the pointer.
    pub url: String,
    pub title: String,
}

impl UnitLink {
    fn new(link: &Link, cx: &Context) -> Self {
        Self { target: cx.link(&link.url), url: link.url.clone(), title: link.title.clone() }
    }

    fn look(&self) -> Look {
        match &self.target {
            LinkTarget::Object { not_downloaded: true, .. } | LinkTarget::Dead(_) => Look::DeadLink,
            _ => Look::Link,
        }
    }

    /// What to say besides the address.
    pub fn tip(&self) -> Option<&str> {
        match &self.target {
            LinkTarget::Object { not_downloaded: true, .. } => Some(NOT_DOWNLOADED),
            _ => Some(self.title.as_str()).filter(|t| !t.is_empty()),
        }
    }

    /// What the popover below the link says: nothing for one without a target.
    pub fn address(&self) -> Option<String> {
        let lines = [self.url.as_str(), self.tip().unwrap_or("")];
        let text = lines.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
        Some(text).filter(|t| !t.is_empty() && t != "#")
    }
}

/// Offsets are characters from the start of the unit.
#[derive(Debug, Clone, Default)]
pub(crate) struct Unit {
    pub text: String,
    pub chars: usize,
    pub looks: Vec<(Range<usize>, Look)>,
    pub links: Vec<(Range<usize>, UnitLink)>,
    pub tips: Vec<(Range<usize>, String)>,
    pub slots: Vec<(usize, Slot)>,
    /// Lines beside a quote's bar, and where the bar is.
    pub bars: Vec<(Range<usize>, u16)>,
    /// Where headings begin, by index in the page's list.
    pub headings: Vec<(usize, usize)>,
    /// Pieces of text and their bytes from the start of `source`. A piece as
    /// long in the source as here was written as it shows.
    pub map: Vec<(Range<usize>, Range<usize>)>,
    pub source: Range<usize>,
}

/// Where in the source it is and which heading it holds does not change what
/// it looks like.
impl PartialEq for Unit {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
            && self.looks == other.looks
            && self.links == other.links
            && self.tips == other.tips
            && self.slots == other.slots
            && self.bars == other.bars
    }
}

impl Unit {
    /// The byte in the page's source for a character here. Where the source
    /// has other text than shows, it is near and may be inside a letter.
    pub fn source_of(&self, at: usize) -> usize {
        let i = self.map.partition_point(|m| m.0.start <= at);
        let Some((here, there)) = i.checked_sub(1).map(|i| &self.map[i]) else { return self.source.start };
        let within = at - here.start;
        let offset = if at >= here.end {
            there.end
        } else {
            let mut piece = self.text.chars().skip(here.start).take(here.len()).map(char::len_utf8);
            let before: usize = piece.by_ref().take(within).sum();
            if before + piece.sum::<usize>() == there.len() {
                there.start + before
            } else {
                // Something was not written as it shows, an entity: find the
                // byte by counting in proportion. It may be inside a letter.
                there.start + within * there.len() / here.len().max(1)
            }
        };
        self.source.start + offset
    }

    /// The first character that shows the byte at `at` of the page's source.
    pub fn char_of(&self, at: usize) -> usize {
        let at = at.saturating_sub(self.source.start);
        let i = self.map.partition_point(|m| m.1.end <= at);
        let Some((here, there)) = self.map.get(i) else { return self.chars };
        let within = at.saturating_sub(there.start);
        here.start + if here.len() == there.len() { within } else { within * here.len() / there.len().max(1) }
    }

    /// The text of a part of it, with what the widgets show.
    pub fn plain(&self, range: Range<usize>) -> String {
        let mut out = String::new();
        let mut slots = self.slots.iter().skip_while(|s| s.0 < range.start);
        for c in self.text.chars().skip(range.start).take(range.len()) {
            match c {
                SLOT => out.extend(slots.next().map(|s| s.1.plain())),
                '\t' => out.push(' '),
                c => out.push(c),
            }
        }
        out
    }

    /// Whether only the insides of widgets differ, so that they can stay.
    pub fn same_shape(&self, other: &Self) -> bool {
        self.text == other.text
            && self.looks == other.looks
            && self.links == other.links
            && self.tips == other.tips
            && self.bars == other.bars
            && self.slots.iter().zip(&other.slots).all(|(a, b)| {
                a == b
                    || matches!(
                        (&a.1, &b.1),
                        (Slot::Task { .. }, Slot::Task { .. }) | (Slot::Code { .. }, Slot::Code { .. })
                    )
            })
    }
}

/// Room above blocks.
const GAP: u16 = 12;
const QUOTE: u16 = 18;
const BULLET: u16 = 24;

#[derive(Clone, Copy)]
struct Place {
    left: u16,
    /// Room above the next block; `None` for the usual.
    above: Option<u16>,
}

struct Builder<'d> {
    doc: &'d Doc,
    source: &'d str,
    cx: &'d Context,
    unit: Unit,
}

pub(crate) fn units(doc: &Doc, source: &str, cx: &Context) -> Vec<Unit> {
    let mut units = Vec::new();
    let mut one = |range: &Range<usize>, build: &mut dyn FnMut(&mut Builder)| {
        let unit = Unit { source: range.clone(), ..Default::default() };
        let mut b = Builder { doc, source, cx, unit };
        build(&mut b);
        if !b.unit.text.is_empty() {
            units.push(b.unit);
        }
    };
    let first = |n: usize| Place { left: 0, above: (n == 0).then_some(0) };
    for (n, block) in doc.blocks.iter().enumerate() {
        match &block.kind {
            // A long list changes one item at a time.
            BlockKind::List { start, loose, items } => {
                for (i, item) in items.iter().enumerate() {
                    let place = Place { above: if i > 0 { None } else { first(n).above }, ..first(n) };
                    one(&item.range, &mut |b| b.item(items, *start, *loose, i, place));
                }
            }
            _ => one(&block.range, &mut |b| b.block(block, first(n))),
        }
    }
    units
}

impl Builder<'_> {
    fn newline(&mut self) {
        if !self.unit.text.is_empty() {
            self.unit.text.push('\n');
            self.unit.chars += 1;
        }
    }

    fn look(&mut self, from: usize, look: Look) {
        if self.unit.chars > from {
            self.unit.looks.push((from..self.unit.chars, look));
        }
    }

    fn push(&mut self, text: &str, source: Option<&Range<usize>>) -> Range<usize> {
        let from = self.unit.chars;
        self.unit.text.push_str(text);
        self.unit.chars += text.chars().count();
        let here = from..self.unit.chars;
        if let Some(source) = source {
            let start = self.unit.source.start;
            self.unit.map.push((here.clone(), source.start - start..source.end - start));
        }
        here
    }

    fn slot(&mut self, slot: Slot, source: Option<&Range<usize>>) {
        self.unit.slots.push((self.unit.chars, slot));
        self.push(SLOT.encode_utf8(&mut [0; 4]), source);
    }

    /// A block that is a widget, on a line of its own.
    fn wide(&mut self, slot: Slot, range: &Range<usize>, place: Place) {
        self.newline();
        let from = self.unit.chars;
        self.slot(slot, Some(range));
        self.look(from, Look::Layout { left: place.left, hang: 0, above: place.above.unwrap_or(GAP), tall: false });
    }

    fn blocks(&mut self, blocks: &[Block], mut place: Place) {
        for block in blocks {
            self.block(block, place);
            place.above = None;
        }
    }

    fn block(&mut self, block: &Block, place: Place) {
        let range = &block.range;
        match &block.kind {
            BlockKind::Paragraph(text) => {
                self.newline();
                self.paragraph(text, self.unit.chars, place, 0);
            }
            BlockKind::Heading { index, level, text } => {
                self.newline();
                let from = self.unit.chars;
                self.unit.headings.push((from, *index));
                let above = place.above.unwrap_or(match level {
                    1 | 2 => 30,
                    3 => 24,
                    _ => 18,
                });
                self.inlines(text);
                if self.unit.chars == from {
                    // Keep the line of `#` without a text.
                    self.push("\u{200B}", None);
                }
                self.look(from, Look::Layout { left: place.left, hang: 0, above, tall: false });
                self.look(from, Look::Heading(*level));
            }
            BlockKind::Quote(blocks) => {
                let from = self.unit.chars + !self.unit.text.is_empty() as usize;
                self.blocks(blocks, Place { left: place.left + QUOTE, ..place });
                if self.unit.chars > from {
                    self.unit.bars.push((from..self.unit.chars, place.left));
                    self.look(from, Look::Quiet);
                }
            }
            BlockKind::List { start, loose, items } => {
                for i in 0..items.len() {
                    // The first item of a list in an item stays close to it.
                    let above = if i == 0 { place.above.or((place.left > 0 && !loose).then_some(0)) } else { None };
                    self.newline();
                    self.item(items, *start, *loose, i, Place { above, ..place });
                }
            }
            // An empty one has nothing to draw and nothing wrong with it.
            BlockKind::Code { lang, text } if lang.eq_ignore_ascii_case("mermaid") && !text.trim().is_empty() => {
                self.wide(Slot::Diagram(text.clone()), range, place);
            }
            BlockKind::Code { lang, text } => {
                self.wide(Slot::Code { lang: lang.clone(), text: text.clone() }, range, place);
            }
            BlockKind::Table(table) => {
                let table = table_model(table, &self.doc.links, self.cx);
                self.wide(Slot::Table(table), range, place);
            }
            BlockKind::Rule => {
                self.wide(Slot::Rule, range, Place { above: place.above.or(Some(18)), ..place });
            }
        }
    }

    /// The caller has begun its line.
    fn item(&mut self, items: &[Item], start: Option<u64>, loose: bool, i: usize, place: Place) {
        let item = &items[i];
        let from = self.unit.chars;
        let hang = match (item.task, start) {
            (Some(_), _) => 26,
            (None, None) => BULLET,
            (None, Some(n)) => 15 + 9 * (n + items.len() as u64 - 1).to_string().len() as u16,
        };
        let above = place.above.unwrap_or(if loose || i == 0 { GAP } else { 3 });
        match item.task {
            Some(task) => {
                let label = item.blocks.first().map_or(String::new(), |b| match &b.kind {
                    BlockKind::Paragraph(text) => plain(text),
                    _ => String::new(),
                });
                let at = task.at - self.unit.source.start;
                self.slot(Slot::Task { at, done: task.done, label }, Some(&(task.at - 1..task.at + 2)));
            }
            None => {
                let mark = start.map_or("\u{2022}".into(), |n| format!("{}.", n + i as u64));
                self.push(&mark, None);
            }
        }
        self.push("\t", None);
        let inner = Place { left: place.left + hang, above: if loose { None } else { Some(3) } };
        match item.blocks.split_first() {
            Some((Block { kind: BlockKind::Paragraph(text), .. }, rest)) => {
                self.paragraph(text, from, Place { left: place.left, above: Some(above) }, hang);
                self.blocks(rest, inner);
            }
            rest => {
                self.look(from, Look::Layout { left: place.left, hang, above, tall: true });
                if rest.is_some() {
                    self.blocks(&item.blocks, inner);
                }
            }
        }
    }

    /// `from` is where its line began, before a list mark.
    fn paragraph(&mut self, text: &[Inline], from: usize, place: Place, hang: u16) {
        self.inlines(text);
        // Taller lines would also add room around a picture.
        let tall = !self.unit.slots.iter().any(|(at, s)| *at >= from && matches!(s, Slot::Image { .. }));
        self.look(from, Look::Layout { left: place.left, hang, above: place.above.unwrap_or(GAP), tall });
    }

    fn inlines(&mut self, text: &[Inline]) {
        for i in text {
            let from = self.unit.chars;
            let mut link = i.link.map(|l| UnitLink::new(&self.doc.links[l], self.cx));
            match &i.what {
                What::Text(t) => {
                    // A soft break may be `\r\n` in the source; its space maps
                    // to the whole of it.
                    self.push(t, Some(&i.range));
                }
                What::Code(t) => {
                    let ticks = self.source[i.range.clone()].bytes().take_while(|b| *b == b'`').count();
                    self.push(t, Some(&(i.range.start + ticks..i.range.end - ticks)));
                    self.look(from, Look::Code);
                }
                What::Break => {
                    // A new line of the same paragraph.
                    self.push("\u{2028}", Some(&i.range));
                }
                What::Mention { text, prefix, local } => {
                    let at = i.range.start + 1;
                    let here = self.push(text, Some(&(at..at + text.len())));
                    let known = self.cx.mention(prefix, local) != MentionType::UnknownPrefix;
                    self.look(from, if known { Look::Mention } else { Look::UnknownMention });
                    self.unit.tips.push((here, self.cx.mention_tip(prefix, local)));
                }
                What::Image { src, alt, title } => {
                    let source = self.cx.image(src, alt);
                    self.image(source, alt, title, link.take(), &i.range);
                }
            }
            for (on, look) in
                [(i.style.bold, Look::Bold), (i.style.italic, Look::Italic), (i.style.strike, Look::Strike)]
            {
                if on {
                    self.look(from, look);
                }
            }
            if let Some(link) = link {
                self.look(from, link.look());
                match self.unit.links.last_mut() {
                    Some(last) if i.link.is_some() && last.0.end == from && last.1 == link => {
                        last.0.end = self.unit.chars;
                    }
                    _ => self.unit.links.push((from..self.unit.chars, link)),
                }
            }
        }
    }

    fn image(&mut self, source: ImageSource, alt: &str, title: &str, link: Option<UnitLink>, range: &Range<usize>) {
        let link = link.map(|l| l.target);
        self.slot(Slot::Image { source, alt: alt.into(), title: title.into(), link }, Some(range));
    }
}

/// `links` are those of the document the table is from.
pub(crate) fn table_model(table: &Table, links: &[Link], cx: &Context) -> TableModel {
    let cell = |inlines: &Vec<Inline>| {
        let part = |i: &Inline| {
            let link = i.link.map(|l| UnitLink::new(&links[l], cx));
            let what = match &i.what {
                What::Text(t) => PartKind::Text(t.clone()),
                What::Code(t) => PartKind::Code(t.clone()),
                What::Break => PartKind::Text("\n".into()),
                What::Mention { text, prefix, local } => PartKind::Mention {
                    text: text.clone(),
                    tip: cx.mention_tip(prefix, local),
                    known: cx.mention(prefix, local) != MentionType::UnknownPrefix,
                },
                What::Image { src, alt, .. } => PartKind::Image { source: cx.image(src, alt), alt: alt.clone() },
            };
            Part { style: i.style, link, what }
        };
        Cell { plain: plain(inlines), parts: inlines.iter().map(part).collect() }
    };
    let row = |cells: &Vec<Vec<Inline>>| cells.iter().map(cell).collect::<Vec<_>>();
    TableModel { columns: table.columns.clone(), head: row(&table.head), rows: table.rows.iter().map(row).collect() }
}

/// The source of `range`, made whole: an element that is cut gets the marks
/// it lost, so that half of a bold text is still bold.
pub(crate) fn markdown_slice(source: &str, doc: &Doc, range: Range<usize>) -> String {
    let mut before = String::new();
    let mut after: Vec<&str> = Vec::new();
    for m in &doc.marked {
        if m.outer.end <= range.start || m.outer.start >= range.end {
            continue;
        }
        if range.start > m.outer.start && range.start < m.inner.end {
            before.push_str(&source[m.outer.start..m.inner.start]);
        }
        if range.end < m.outer.end && range.end > m.inner.start {
            after.push(&source[m.inner.end..m.outer.end]);
        }
    }
    // In its marks there is nothing to keep of them.
    let mut range = range;
    for m in &doc.marked {
        if range.start > m.outer.start && range.start < m.inner.start {
            range.start = m.inner.start;
        }
        if range.end > m.inner.end && range.end < m.outer.end {
            range.end = m.inner.end;
        }
    }
    let middle = source.get(range.start..range.end.max(range.start)).unwrap_or("");
    before + middle + &after.into_iter().rev().collect::<String>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::tests::{MISSING, NOTE, context};

    fn page(text: &str) -> Vec<Unit> {
        units(&parse(text, true), text, &context())
    }

    fn texts(text: &str) -> Vec<String> {
        page(text).into_iter().map(|u| u.text.replace(SLOT, "@")).collect()
    }

    #[test]
    fn blocks_and_list_items_are_units() {
        assert_eq!(
            texts("# T\n\none\ntwo  \nthree\n\n- a\n- b\n  - c\n\n7. x\n8. y\n\n---\n\n```ts\nx\n```\n- [ ] do\n"),
            [
                "T",
                "one two\u{2028}three",
                "\u{2022}\ta",
                "\u{2022}\tb\n\u{2022}\tc",
                "7.\tx",
                "8.\ty",
                "@",
                "@",
                "@\tdo"
            ]
        );
    }

    #[test]
    fn an_empty_diagram_is_an_empty_block_of_code() {
        let slots = |text: &str| page(text).into_iter().flat_map(|u| u.slots).map(|s| s.1).collect::<Vec<_>>();
        assert!(matches!(&slots("```mermaid\ngraph TD\n```\n")[..], [Slot::Diagram(_)]));
        for empty in ["```mermaid\n```\n", "```mermaid\n\n  \n```\n"] {
            assert!(matches!(&slots(empty)[..], [Slot::Code { lang, .. }] if lang == "mermaid"), "{empty:?}");
        }
    }

    #[test]
    fn characters_and_bytes_find_each_other() {
        let text = "Ünter **böld** &amp; `cöde` [Berlin]{schema:Place} :tada: end\n\nnext *one*";
        let page = page(text);
        for (word, unit) in [("böld", 0), ("cöde", 0), ("Berlin", 0), (" end", 0), ("next", 1), ("one", 1)] {
            let byte = text.find(word).unwrap();
            let unit = &page[unit];
            let at = unit.text[..unit.text.find(word).unwrap()].chars().count();
            assert_eq!((unit.source_of(at), unit.char_of(byte)), (byte, at), "{word}");
        }
    }

    #[test]
    fn every_character_of_other_letters_has_its_byte() {
        let text = "Слово и ещё одно, end";
        let unit = &page(text)[0];
        for (at, (byte, _)) in text.char_indices().enumerate() {
            assert_eq!(unit.source_of(at), byte, "{at}");
        }
    }

    #[test]
    fn a_moved_block_is_the_same_unit() {
        let text = "para with [l](https://x.test)\n\n- [ ] a\n- [x] b\n";
        let (a, b) = (page(&format!("x\n\n{text}")), page(&format!("x\n\nmore\n\n{text}")));
        assert_eq!(a[1..], b[2..]);
        assert_ne!(a[2].source, b[3].source);
        assert_ne!(page("- [ ] a"), page("- [x] a"));
        assert!(page("- [ ] a")[0].same_shape(&page("- [x] a")[0]));
        assert!(page("```\na\n```")[0].same_shape(&page("```\nab\n```")[0]));
        assert!(!page("a")[0].same_shape(&page("b")[0]));
    }

    #[test]
    fn links_say_what_they_open() {
        let text = format!("[**a** b](cerbo:///{NOTE} \"t\") [f](cerbo:///{MISSING}) [x](x.md)");
        let unit = &page(&text)[0];
        assert_eq!(unit.links.len(), 3);
        assert_eq!((unit.links[0].0.clone(), unit.links[0].1.tip()), (0..3, Some("t")));
        assert_eq!(unit.links[1].1.tip(), Some(NOT_DOWNLOADED));
        let looks: Vec<_> = unit.looks.iter().map(|l| l.1).filter(|l| !matches!(l, Look::Layout { .. })).collect();
        assert_eq!(looks, [Look::Bold, Look::Link, Look::Link, Look::DeadLink, Look::DeadLink]);
    }

    #[test]
    fn copied_text_has_what_the_widgets_show() {
        let all = |text: &str| page(text).iter().map(|u| u.plain(0..u.chars)).collect::<Vec<_>>().join("\n");
        assert_eq!(all("- [x] a\n- b"), "[x] a\n\u{2022} b");
        assert_eq!(all("```ts\nlet a;\n```"), "let a;");
        assert_eq!(all("| a | b |\n|---|---|\n| **1** | 2 |"), "a\tb\n1\t2");
        assert_eq!(all("see ![alt](x.png) end"), "see alt end");
    }

    #[test]
    fn a_cut_piece_of_markdown_gets_its_marks_back() {
        let text = "a **bold *and* more** [link](https://x.test) `code` end";
        let doc = parse(text, true);
        let slice = |from: &str, to: &str| {
            let start = text.find(from).unwrap();
            markdown_slice(text, &doc, start..text.find(to).unwrap() + to.len())
        };
        assert_eq!(slice("old", "an"), "**old *an***");
        assert_eq!(slice("bold", "more"), "**bold *and* more**");
        assert_eq!(slice("ink", "co"), "[ink](https://x.test) `co`");
        assert_eq!(slice("**bold", "end"), &text[2..]);
        assert_eq!(slice("a ", "bo"), "a **bo**");
    }
}
