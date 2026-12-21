//! The text embedded for a page (change `improve-search`, design D1).
//!
//! A page is embedded from its parsed Markdown, not from the raw file: link
//! and image targets, bare URLs and HTML are dropped, and an annotation
//! `[words]{prefix:Type}` keeps only its words, so the model's 512-token
//! window is spent on what a person reads. A header line names the page's
//! type and the types its annotations carry, by their labels:
//!
//! ```text
//! passage: <title>
//! Type: <type labels>. About: <annotation type labels>.
//! <text>
//! ```
//!
//! A page longer than [`SECTION_CHAR_LIMIT`] is embedded in sections (design
//! D2, see [`sections`]), each as `passage: <title> › <heading path>`, then
//! the header line and the section's text.
//!
//! The passage hash covers [`PASSAGE_FORMAT`], the title, the header and the
//! sections, so a type change, a label change or a change to this builder
//! re-embeds exactly the pages it affects.

use super::query::QueryOutput;
use super::session::SemanticIndex;
use super::{GraphIndex, SemanticError};
use crate::rdf::{self, NS_CERBO, NS_RDF, NS_SCHEMA};
use crate::vocabulary::NS_RDFS;
use oxigraph::model::Term;
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

/// Version of the passage builder. Bump it when the embedded text of a page
/// changes for the same page files, so every page is embedded again.
pub const PASSAGE_FORMAT: u32 = 2;

/// Characters of a page's text that are embedded: the text past it (a pasted
/// log, a huge code block) is left out before the page is split, so a page
/// costs at most a few dozen sections, as a page cost one passage of this
/// size before sections. Also the cap of one section's text passed to the
/// tokenizer, should a heading or a title be huge. The word index still
/// holds the whole text.
pub const PASSAGE_CHAR_LIMIT: usize = 32 * 1024;

/// Most characters of text in one section (design D2): about 400 E5 tokens of
/// mixed Russian and English, which leaves room for the title, the heading
/// path and the header line in the model's 512-token window. A page whose
/// text fits is embedded whole, as one section.
pub const SECTION_CHAR_LIMIT: usize = 1600;

/// A section with less text than this is merged into a neighbour when the two
/// fit in [`SECTION_CHAR_LIMIT`], so a page is not cut into scraps.
pub const SECTION_MIN_CHARS: usize = 400;

/// The class of a plain note page. Every page has it, so it says nothing
/// about the page and is left out of the header.
const PLAIN_PAGE_CLASS: &str = "NoteDigitalDocument";

/// An annotation type of a page at its `(line, column)` in the text.
type Mention = ((usize, usize), String);

/// The labels of a page's types and of its annotation types.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageLabels {
    /// The labels of its `rdf:type`s but the plain note class, sorted.
    pub types: Vec<String>,
    /// The labels of its annotation types, in text order, repeats kept.
    pub about: Vec<String>,
}

/// One block of a page's visible text, in document order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// The heading level (1–6) when the block is a heading.
    pub heading: Option<u8>,
    pub text: String,
}

/// One part of a page that is embedded on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// The headings above the section, outermost first; empty for a page
    /// embedded whole.
    pub heading: Vec<String>,
    pub text: String,
    /// The heading paths of the parts whose text the section holds, in page
    /// order, when they differ from `heading`: a short section merged into
    /// this one keeps its own heading here, so a hit names it. Empty when
    /// `heading` alone names the text.
    pub named: Vec<Vec<String>>,
}

impl Section {
    /// A section of one part: `text` under `heading`.
    pub fn new(heading: Vec<String>, text: String) -> Self {
        Self { heading, text, named: Vec::new() }
    }

    /// The heading paths of the parts whose text this section holds, in page
    /// order; a part without text or without a heading names nothing.
    fn parts(&self) -> Vec<Vec<String>> {
        if !self.named.is_empty() {
            return self.named.clone();
        }
        if self.text.is_empty() || self.heading.is_empty() {
            return Vec::new();
        }
        vec![self.heading.clone()]
    }

    /// The `section` of a hit through this section: its heading path joined
    /// with ` › `, or the paths of every part merged into it, joined with
    /// `; ` (`Day 1; Day 2; Day 3`).
    pub fn label(&self) -> String {
        let parts = self.parts();
        if parts.len() <= 1 {
            return parts.first().unwrap_or(&self.heading).join(" › ");
        }
        parts.iter().map(|p| p.join(" › ")).collect::<Vec<_>>().join("; ")
    }
}

/// What is embedded for one page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub title: String,
    /// `Type: …. About: ….`, or empty when the page has neither.
    pub header: String,
    /// Never empty: a page without text still has one (empty) section.
    pub sections: Vec<Section>,
}

impl Passage {
    /// The passage of a page titled `title` with `header` (see [`header`])
    /// and Markdown text `markdown`, split into sections (see [`sections`]).
    pub fn build(title: &str, header: &str, markdown: &str) -> Self {
        Self { title: title.to_string(), header: header.to_string(), sections: sections(&blocks(markdown)) }
    }

    /// The name of every section ([`Section::label`]): its heading path
    /// joined with ` › ` as in [`Passage::texts`], the paths of the sections
    /// merged into it joined with `; `; empty for a section without one.
    pub fn headings(&self) -> Vec<String> {
        self.sections.iter().map(Section::label).collect()
    }

    /// The texts given to the model, one per section, with E5's `passage: `
    /// prefix.
    pub fn texts(&self) -> Vec<String> {
        self.sections
            .iter()
            .map(|section| {
                let mut out = format!("passage: {}", self.title);
                for heading in &section.heading {
                    out.push_str(" › ");
                    out.push_str(heading);
                }
                out.push('\n');
                if !self.header.is_empty() {
                    out.push_str(&self.header);
                    out.push('\n');
                }
                out.extend(section.text.chars().take(PASSAGE_CHAR_LIMIT));
                out
            })
            .collect()
    }

    /// Hash of everything the embedding is computed from, with
    /// [`PASSAGE_FORMAT`]. A page is embedded again only when this changes.
    pub fn hash(&self) -> String {
        let mut hasher = Sha256::new();
        let mut field = |bytes: &[u8]| {
            hasher.update((bytes.len() as u64).to_le_bytes());
            hasher.update(bytes);
        };
        field(&PASSAGE_FORMAT.to_le_bytes());
        field(self.title.as_bytes());
        field(self.header.as_bytes());
        for section in &self.sections {
            field(&(section.heading.len() as u64).to_le_bytes());
            for heading in &section.heading {
                field(heading.as_bytes());
            }
            field(section.text.as_bytes());
            field(section.label().as_bytes());
        }
        hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// The header line: `Type: <types>. About: <about>.`, each part only when it
/// has labels. Repeated labels are kept once, in their first position.
pub fn header(types: &[String], about: &[String]) -> String {
    let unique = |labels: &[String]| {
        let mut seen = BTreeSet::new();
        labels.iter().filter(|l| !l.is_empty() && seen.insert(l.as_str())).cloned().collect::<Vec<_>>().join(", ")
    };
    let mut parts = Vec::new();
    let types = unique(types);
    if !types.is_empty() {
        parts.push(format!("Type: {types}."));
    }
    let about = unique(about);
    if !about.is_empty() {
        parts.push(format!("About: {about}."));
    }
    parts.join(" ")
}

/// A label for a class without `rdfs:label`: its local name (after `#`, `/`
/// or `:`) split at case changes, `KitchenScale` → "Kitchen scale".
/// All-capital words stay as they are (`HTTPServer` → "HTTP server").
pub fn label_from_iri(iri: &str) -> String {
    let local = iri.rsplit(['#', '/', ':']).next().unwrap_or(iri);
    let chars: Vec<char> = local.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' || c == '-' || c.is_whitespace() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            continue;
        }
        if c.is_uppercase() && !word.is_empty() {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            if prev.is_lowercase() || prev.is_numeric() || (prev.is_uppercase() && next_lower) {
                words.push(std::mem::take(&mut word));
            }
        }
        word.push(c);
    }
    if !word.is_empty() {
        words.push(word);
    }
    let acronym = |w: &str| w.chars().filter(|c| c.is_alphabetic()).count() > 1 && !w.chars().any(char::is_lowercase);
    words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            if acronym(w) {
                w.clone()
            } else if i == 0 {
                let mut cs = w.chars();
                cs.next().map(|f| f.to_uppercase().chain(cs.flat_map(char::to_lowercase)).collect()).unwrap_or_default()
            } else {
                w.to_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Split a page's `blocks` into the sections that are embedded (design D2).
///
/// A page whose text fits in [`SECTION_CHAR_LIMIT`] is one section without a
/// heading, its headings kept as lines of the text. A longer page is split at
/// every heading; each section carries the path of headings above it, and the
/// heading itself goes into that path rather than the text. A section still
/// longer than the limit is split again at paragraph ends, and a paragraph
/// longer than the limit at sentence ends (or spaces). Finally a section
/// shorter than [`SECTION_MIN_CHARS`] is merged into its neighbour when both
/// fit in the limit. Only the first [`PASSAGE_CHAR_LIMIT`] characters of
/// the blocks are split; the rest is not embedded.
pub fn sections(blocks: &[Block]) -> Vec<Section> {
    let blocks = &within(blocks, PASSAGE_CHAR_LIMIT);
    let whole = blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>().join("\n");
    if chars(&whole) <= SECTION_CHAR_LIMIT {
        return vec![Section::new(Vec::new(), whole)];
    }

    // Split at headings: the text before the first heading has no path.
    let mut groups: Vec<(Vec<String>, Vec<&str>)> = vec![(Vec::new(), Vec::new())];
    let mut path: Vec<(u8, String)> = Vec::new();
    for block in blocks {
        match block.heading {
            Some(level) => {
                while path.last().is_some_and(|(l, _)| *l >= level) {
                    path.pop();
                }
                path.push((level, block.text.split_whitespace().collect::<Vec<_>>().join(" ")));
                groups.push((path.iter().map(|(_, h)| h.clone()).collect(), Vec::new()));
            }
            None => groups.last_mut().expect("one group at least").1.push(&block.text),
        }
    }

    let mut out: Vec<Section> = Vec::new();
    for (heading, paragraphs) in groups {
        if heading.is_empty() && paragraphs.is_empty() {
            continue;
        }
        let pieces = pack(&paragraphs);
        if pieces.is_empty() {
            // A heading with no text of its own; merged below.
            out.push(Section::new(heading, String::new()));
            continue;
        }
        out.extend(pieces.into_iter().map(|text| Section::new(heading.clone(), text)));
    }
    merge_short(out)
}

/// The first `limit` characters of `blocks`, the last block kept cut short.
fn within(blocks: &[Block], limit: usize) -> Vec<Block> {
    let mut left = limit;
    let mut out = Vec::new();
    for block in blocks {
        if left == 0 {
            break;
        }
        let end = block.text.char_indices().nth(left).map_or(block.text.len(), |(i, _)| i);
        let text = block.text[..end].to_string();
        left = left.saturating_sub(chars(&text));
        out.push(Block { heading: block.heading, text });
    }
    out
}

/// Characters of `text`, the unit of every section limit.
fn chars(text: &str) -> usize {
    text.chars().count()
}

/// Whether `text` has more than `limit` characters, counting no further.
fn longer_than(text: &str, limit: usize) -> bool {
    text.char_indices().nth(limit).is_some()
}

/// `paragraphs` packed into texts of at most [`SECTION_CHAR_LIMIT`]
/// characters, broken only at paragraph ends unless a paragraph alone is too
/// long (see [`split_long`]).
fn pack(paragraphs: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for paragraph in paragraphs {
        for piece in split_long(paragraph, SECTION_CHAR_LIMIT) {
            if !current.is_empty() && chars(&current) + 1 + chars(&piece) > SECTION_CHAR_LIMIT {
                out.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push('\n');
            }
            current.push_str(&piece);
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// `text` cut into pieces of at most `limit` characters: after the last
/// sentence end (`.`, `!`, `?`, `…` or a line end) in the second half of the
/// window, else at its last space, else at the limit itself.
fn split_long(text: &str, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text.trim();
    // Count only up to the limit: a long text is cut in one pass.
    while longer_than(rest, limit) {
        let end = rest.char_indices().nth(limit).map_or(rest.len(), |(i, _)| i);
        let half = rest.char_indices().nth(limit / 2).map_or(0, |(i, _)| i);
        let window = &rest[..end];
        let mut sentence = None;
        let mut space = None;
        let mut previous: Option<char> = None;
        for (i, c) in window.char_indices() {
            if c.is_whitespace() {
                if i > 0 {
                    space = Some(i);
                }
                if i >= half && (c == '\n' || previous.is_some_and(|p| matches!(p, '.' | '!' | '?' | '…'))) {
                    sentence = Some(i);
                }
            }
            previous = Some(c);
        }
        let cut = sentence.or(space).unwrap_or(end);
        out.push(rest[..cut].trim_end().to_string());
        rest = rest[cut..].trim_start();
    }
    if !rest.is_empty() {
        out.push(rest.to_string());
    }
    out
}

/// Merge every section shorter than [`SECTION_MIN_CHARS`] into the previous
/// one, or else into the next one, when the two fit in
/// [`SECTION_CHAR_LIMIT`]. The headings that the merged path loses are kept
/// as lines of the text, and the merged section names the heading paths of
/// both (see [`Section::label`]); a heading without text that the next
/// section's path names is dropped, as that path keeps it.
fn merge_short(mut sections: Vec<Section>) -> Vec<Section> {
    // The heading lines `section` adds when merged into a section with path
    // `into`: every heading of its path below the part it shares with `into`.
    fn line(section: &Section, into: &[String]) -> Option<String> {
        let shared = section.heading.iter().zip(into).take_while(|(a, b)| a == b).count();
        let lost = &section.heading[shared..];
        (!lost.is_empty()).then(|| lost.join("\n"))
    }
    fn joined(parts: &[Option<&str>]) -> String {
        parts.iter().flatten().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join("\n")
    }
    fn size(parts: &[Option<&str>]) -> usize {
        chars(&joined(parts))
    }
    // The heading paths the merge of `first` and `second` (in page order)
    // names.
    fn named(first: &Section, second: &Section) -> Vec<Vec<String>> {
        let mut out = first.parts();
        out.extend(second.parts());
        out
    }

    let mut i = 0;
    while i < sections.len() {
        // A heading without text whose path the next section continues is
        // already named there.
        if sections[i].text.is_empty()
            && sections.get(i + 1).is_some_and(|next| next.heading.starts_with(&sections[i].heading))
        {
            sections.remove(i);
            continue;
        }
        if sections.len() > 1 && chars(&sections[i].text) < SECTION_MIN_CHARS {
            let current = &sections[i];
            if i > 0 {
                let previous = &sections[i - 1];
                let heading = line(current, &previous.heading);
                let parts = [Some(previous.text.as_str()), heading.as_deref(), Some(current.text.as_str())];
                if size(&parts) <= SECTION_CHAR_LIMIT {
                    let text = joined(&parts);
                    let named = named(previous, current);
                    sections[i - 1].text = text;
                    sections[i - 1].named = named;
                    sections.remove(i);
                    continue;
                }
            }
            if let Some(next) = sections.get(i + 1) {
                let heading = line(current, &next.heading);
                let parts = [heading.as_deref(), Some(current.text.as_str()), Some(next.text.as_str())];
                if size(&parts) <= SECTION_CHAR_LIMIT {
                    let text = joined(&parts);
                    let named = named(current, next);
                    sections[i + 1].text = text;
                    sections[i + 1].named = named;
                    sections.remove(i);
                    continue;
                }
            }
        }
        i += 1;
    }
    sections
}

/// `[words]{prefix:Type}`, the annotation syntax of `annotations.rs`.
static ANNOTATION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]+)\]\{([^}]+)\}").unwrap());
/// A bare URL in running text (`https://…`, `cerbo:///…`).
static BARE_URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[A-Za-z][A-Za-z0-9+.\-]*://\S*").unwrap());
/// Runs of spaces and tabs.
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]+").unwrap());

/// The words of every annotation `[words]{prefix:Type}` in `markdown`, in
/// order.
pub fn annotation_words(markdown: &str) -> Vec<String> {
    ANNOTATION.captures_iter(markdown).map(|c| c[1].split_whitespace().collect::<Vec<_>>().join(" ")).collect()
}

/// The visible text of `markdown`, block by block: paragraphs, list items,
/// table rows, headings and code. Link and code text stay; link and image
/// targets, bare URLs, HTML and footnote markers go; an annotation keeps its
/// words. Image alt text is kept, as the words a reader sees instead.
pub fn blocks(markdown: &str) -> Vec<Block> {
    struct Walk {
        blocks: Vec<Block>,
        buffer: String,
        heading: Option<u8>,
        code: bool,
    }
    impl Walk {
        fn flush(&mut self) {
            let raw = std::mem::take(&mut self.buffer);
            let text = if self.code {
                raw.trim_end_matches('\n').to_string()
            } else {
                let text = ANNOTATION.replace_all(&raw, "$1");
                let text = BARE_URL.replace_all(&text, "");
                let text = SPACES.replace_all(&text, " ");
                text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
            };
            if !text.trim().is_empty() {
                self.blocks.push(Block { heading: self.heading, text });
            }
        }
    }

    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS;
    let mut walk = Walk { blocks: Vec::new(), buffer: String::new(), heading: None, code: false };
    // Depth of autolinks being skipped: their text is the target itself.
    let mut skip = 0usize;
    for event in Parser::new_ext(markdown, options) {
        match event {
            Event::Start(Tag::Link { link_type: LinkType::Autolink | LinkType::Email, .. }) => skip += 1,
            Event::End(TagEnd::Link) if skip > 0 => skip -= 1,
            Event::Text(text) | Event::Code(text) if skip == 0 => walk.buffer.push_str(&text),
            Event::SoftBreak => walk.buffer.push(' '),
            Event::HardBreak => walk.buffer.push('\n'),
            Event::Start(Tag::Heading { level, .. }) => {
                walk.flush();
                walk.heading = Some(level as u8);
            }
            Event::End(TagEnd::Heading(_)) => {
                walk.flush();
                walk.heading = None;
            }
            Event::Start(Tag::CodeBlock(_)) => {
                walk.flush();
                walk.code = true;
            }
            Event::End(TagEnd::CodeBlock) => {
                walk.flush();
                walk.code = false;
            }
            Event::End(TagEnd::TableCell) => walk.buffer.push(' '),
            Event::Start(
                Tag::Paragraph | Tag::Item | Tag::List(_) | Tag::BlockQuote(_) | Tag::FootnoteDefinition(_) | Tag::TableRow | Tag::TableHead,
            )
            | Event::End(
                TagEnd::Paragraph
                | TagEnd::Item
                | TagEnd::List(_)
                | TagEnd::BlockQuote(_)
                | TagEnd::FootnoteDefinition
                | TagEnd::TableRow
                | TagEnd::TableHead,
            )
            | Event::Rule => walk.flush(),
            // HTML, footnote markers, task boxes and the targets of links and
            // images (carried in their tags) are not text.
            _ => {}
        }
    }
    walk.flush();
    walk.blocks
}

impl SemanticIndex {
    /// The header line ([`header`]) of every page that has a type other than
    /// a plain note or annotations, by UUID, from the graph the index holds.
    /// A class's label is its `rdfs:label` in a vault ontology (an untagged
    /// one first, then English, then any), or [`label_from_iri`].
    pub(super) fn passage_headers(&self) -> Result<HashMap<String, String>, SemanticError> {
        let mut headers = HashMap::new();
        for (uuid, labels) in self.page_labels(None)? {
            let line = header(&labels.types, &labels.about);
            if !line.is_empty() {
                headers.insert(uuid, line);
            }
        }
        Ok(headers)
    }

    /// The type labels (sorted) and annotation type labels (in text order)
    /// of every page that has either, or only of the pages in `only`, by
    /// UUID; see [`Self::passage_headers`] for how a class is labelled.
    pub(super) fn page_labels(&self, only: Option<&[String]>) -> Result<HashMap<String, PageLabels>, SemanticError> {
        let vault = &self.location.vault_id;
        let values = match only {
            Some([]) => return Ok(HashMap::new()),
            Some(uuids) => format!(
                "VALUES ?page {{ {} }}\n  ",
                uuids.iter().map(|u| format!("<{}>", rdf::object_iri_in(vault, u).as_str())).collect::<Vec<_>>().join(" ")
            ),
            None => String::new(),
        };
        let mut types: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let sparql = format!("SELECT ?page ?class WHERE {{ {values}?page <{NS_RDF}type> ?class }}");
        for row in self.select(&sparql)? {
            let (Some(Term::NamedNode(page)), Some(Term::NamedNode(class))) = (&row[0], &row[1]) else {
                continue;
            };
            let Some(uuid) = rdf::uuid_in_vault(page.as_str(), vault) else {
                continue;
            };
            if class.as_str() != format!("{NS_SCHEMA}{PLAIN_PAGE_CLASS}") {
                types.entry(uuid).or_default().insert(class.as_str().to_string());
            }
        }

        // Annotation types in text order; a type without a known prefix is the
        // `prefix:Type` the person wrote.
        let sparql = format!(
            "SELECT ?page ?class ?position WHERE {{\n  {values}?page <{NS_SCHEMA}mentions> ?m .\n  \
             {{ ?m <{NS_RDF}type> ?class }} UNION {{ ?m <{NS_CERBO}unresolvedType> ?class }}\n  \
             OPTIONAL {{ ?m <{NS_CERBO}position> ?position }}\n}}"
        );
        let mut about: BTreeMap<String, Vec<Mention>> = BTreeMap::new();
        for row in self.select(&sparql)? {
            let Some(Term::NamedNode(page)) = &row[0] else {
                continue;
            };
            let Some(uuid) = rdf::uuid_in_vault(page.as_str(), vault) else {
                continue;
            };
            let class = match &row[1] {
                Some(Term::NamedNode(n)) => n.as_str().to_string(),
                Some(Term::Literal(l)) => l.value().to_string(),
                _ => continue,
            };
            let position = match &row[2] {
                Some(Term::Literal(l)) => l
                    .value()
                    .split_once(':')
                    .and_then(|(line, column)| Some((line.parse().ok()?, column.parse().ok()?)))
                    .unwrap_or((usize::MAX, usize::MAX)),
                _ => (usize::MAX, usize::MAX),
            };
            about.entry(uuid).or_default().push((position, class));
        }

        let classes: BTreeSet<&String> =
            types.values().flatten().chain(about.values().flatten().map(|(_, c)| c)).collect();
        let labels = self.class_labels(classes.into_iter().filter(|c| c.contains("://")))?;
        let label = |class: &String| labels.get(class).cloned().unwrap_or_else(|| label_from_iri(class));

        let mut out = HashMap::new();
        let pages: BTreeSet<&String> = types.keys().chain(about.keys()).collect();
        for uuid in pages {
            let mut page_types: Vec<String> = types.get(uuid).into_iter().flatten().map(label).collect();
            page_types.sort();
            let mut mentions = about.get(uuid).cloned().unwrap_or_default();
            mentions.sort();
            let mentions: Vec<String> = mentions.iter().map(|(_, c)| label(c)).collect();
            out.insert(uuid.clone(), PageLabels { types: page_types, about: mentions });
        }
        Ok(out)
    }

    /// The `rdfs:label` of each of `classes` that has one.
    fn class_labels<'a>(
        &self,
        classes: impl Iterator<Item = &'a String>,
    ) -> Result<HashMap<String, String>, SemanticError> {
        let values: Vec<String> = classes.map(|c| format!("<{c}>")).collect();
        let mut best: HashMap<String, (u8, String)> = HashMap::new();
        for chunk in values.chunks(1000) {
            let sparql = format!(
                "SELECT ?class ?label WHERE {{ VALUES ?class {{ {} }} ?class <{NS_RDFS}label> ?label }}",
                chunk.join(" ")
            );
            for row in self.select(&sparql)? {
                let (Some(Term::NamedNode(class)), Some(Term::Literal(label))) = (&row[0], &row[1]) else {
                    continue;
                };
                let text = label.value().trim();
                if text.is_empty() {
                    continue;
                }
                let rank = match label.language() {
                    None => 0,
                    Some(l) if l.eq_ignore_ascii_case("en") || l.to_ascii_lowercase().starts_with("en-") => 1,
                    Some(_) => 2,
                };
                let candidate = (rank, text.to_string());
                best.entry(class.as_str().to_string())
                    .and_modify(|b| {
                        if candidate < *b {
                            *b = candidate.clone()
                        }
                    })
                    .or_insert(candidate);
            }
        }
        Ok(best.into_iter().map(|(class, (_, label))| (class, label)).collect())
    }

    fn select(&self, sparql: &str) -> Result<Vec<Vec<Option<Term>>>, SemanticError> {
        let QueryOutput::Solutions { rows, .. } = self.live_graph().query(sparql, &[])? else {
            unreachable!("a SELECT always yields solutions");
        };
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(markdown: &str) -> String {
        Passage::build("T", "", markdown).sections[0].text.clone()
    }

    #[test]
    fn links_keep_their_words_and_drop_their_targets() {
        let page = "See [Berlin](cerbo:///5ea7c4e0-0000-4000-8000-000000000137) and [the shop][s].\n\n\
                    [s]: https://shop.example.com/137\n";
        assert_eq!(text(page), "See Berlin and the shop.");
        let autolinks = "Mail <ops@example.com> or open <https://example.com/137> now.";
        assert_eq!(text(autolinks), "Mail or open now.");
    }

    #[test]
    fn bare_urls_and_html_are_dropped() {
        assert_eq!(text("Store: https://shop.example.com/esp32 and cerbo:///5ea7c4e0 too."), "Store: and too.");
        assert_eq!(text("A <b>bold</b> word.\n\n<div>\nblock html\n</div>\n"), "A bold word.");
    }

    #[test]
    fn annotations_keep_their_words() {
        assert_eq!(text("Bought a [Widget 137]{ex:KitchenScale} today."), "Bought a Widget 137 today.");
        assert_eq!(text("In [*old* Berlin]{schema:Place}."), "In old Berlin.");
        assert_eq!(
            text("[[Berlin](cerbo:///5ea7c4e0-0000-4000-8000-000000000137)]{schema:Place} trip"),
            "Berlin trip"
        );
    }

    #[test]
    fn images_keep_alt_text_only() {
        assert_eq!(text("![Pinecil on the bench](attachments/pinecil-137.jpg)"), "Pinecil on the bench");
        assert_eq!(text("![](https://example.com/x.png) caption"), "caption");
    }

    #[test]
    fn code_text_is_kept_as_written() {
        let page = "Run `cerbo search` first.\n\n```sh\ncerbo index --embeddings\n[x]{y:Z}\n```\n";
        let blocks = blocks(page);
        assert_eq!(blocks[0].text, "Run cerbo search first.");
        assert_eq!(blocks[1].text, "cerbo index --embeddings\n[x]{y:Z}");
    }

    #[test]
    fn blocks_follow_the_document_structure() {
        let page = "# Trip\n\nDay one.\nStill day one.\n\n## Food\n\n- bread\n- [ ] cheese\n  - goat\n\n| a | b |\n|---|---|\n| 1 | 37 |\n\n---\n> quoted[^1]\n\n[^1]: note\n";
        let got = blocks(page);
        let got: Vec<(Option<u8>, &str)> = got.iter().map(|b| (b.heading, b.text.as_str())).collect();
        let want: Vec<(Option<u8>, &str)> = vec![
            (Some(1), "Trip"),
            (None, "Day one. Still day one."),
            (Some(2), "Food"),
            (None, "bread"),
            (None, "cheese"),
            (None, "goat"),
            (None, "a b"),
            (None, "1 37"),
            (None, "quoted"),
            (None, "note"),
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn label_fallback_splits_the_local_name() {
        assert_eq!(label_from_iri("https://schema.org/KitchenScale"), "Kitchen scale");
        assert_eq!(label_from_iri("cerbo://vault/5ea7c4e0#HTTPServer"), "HTTP server");
        assert_eq!(label_from_iri("ex:ESP32Board"), "ESP32 board");
        assert_eq!(label_from_iri("https://schema.org/Product"), "Product");
        assert_eq!(label_from_iri("http://example.com/ns/sound_level-meter"), "Sound level meter");
        assert_eq!(label_from_iri("https://schema.org/place"), "Place");
    }

    #[test]
    fn header_lists_types_and_annotation_labels_once() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(header(&s(&["Product"]), &s(&["Place", "Person", "Place"])), "Type: Product. About: Place, Person.");
        assert_eq!(header(&[], &s(&["Kitchen scale"])), "About: Kitchen scale.");
        assert_eq!(header(&s(&["Product"]), &[]), "Type: Product.");
        assert_eq!(header(&[], &[]), "");
    }

    #[test]
    fn texts_carry_title_header_and_prefix() {
        let plain = Passage::build("Trip to Berlin", "", "Museums.");
        assert_eq!(plain.texts(), ["passage: Trip to Berlin\nMuseums."]);
        let typed = Passage::build("Widget 137", "Type: Kitchen scale.", "[Widget 137]{ex:KitchenScale} https://example.com");
        assert_eq!(typed.texts(), ["passage: Widget 137\nType: Kitchen scale.\nWidget 137"]);
        let sectioned = Passage {
            title: "Journal".into(),
            header: "About: Place.".into(),
            sections: vec![Section::new(vec!["2026".into(), "Bread".into()], "Sourdough.".into())],
        };
        assert_eq!(sectioned.texts(), ["passage: Journal › 2026 › Bread\nAbout: Place.\nSourdough."]);
        assert_eq!(sectioned.headings(), ["2026 › Bread"]);
    }

    /// A paragraph of `n` characters about `topic`, in sentences.
    fn paragraph(topic: &str, n: usize) -> String {
        let sentence = format!("Notes about {topic} number 137. ");
        sentence.repeat(n.div_ceil(sentence.chars().count())).chars().take(n).collect::<String>().trim().to_string()
    }

    fn assert_within_limit(passage: &Passage) {
        for section in &passage.sections {
            assert!(chars(&section.text) <= SECTION_CHAR_LIMIT, "{} chars: {:?}", chars(&section.text), section.heading);
        }
    }

    /// Spec `semantic-search`, "Text past the model window is found": a page
    /// of 20 headed sections is embedded as 20 sections, each with its heading.
    #[test]
    fn a_page_of_twenty_sections_is_split_at_its_headings() {
        let mut page = String::from("# Journal\n\n");
        for day in 1..=20 {
            page.push_str(&format!("## Day {day}\n\n{}\n\n", paragraph(&format!("day {day}"), 500)));
        }
        let passage = Passage::build("Journal", "", &page);
        assert_eq!(passage.sections.len(), 20, "{:?}", passage.headings());
        for (i, section) in passage.sections.iter().enumerate() {
            assert_eq!(section.heading, ["Journal".to_string(), format!("Day {}", i + 1)]);
            assert!(section.text.starts_with(&format!("Notes about day {} ", i + 1)), "{}", section.text);
            assert!(!section.text.contains("Day "), "the heading belongs in the path: {}", section.text);
        }
        assert_within_limit(&passage);
        let last = &passage.texts()[19];
        assert!(last.starts_with("passage: Journal › Journal › Day 20\nNotes about day 20 "), "{last}");
    }

    #[test]
    fn one_huge_paragraph_is_split_at_sentence_ends() {
        let huge = paragraph("sourdough", 5000);
        let passage = Passage::build("Bread", "", &huge);
        assert!(passage.sections.len() >= 4, "{}", passage.sections.len());
        assert_within_limit(&passage);
        for section in &passage.sections {
            assert!(section.heading.is_empty());
            assert!(section.text.starts_with("Notes about"), "{}", &section.text[..40]);
        }
        for section in &passage.sections[..passage.sections.len() - 1] {
            assert!(section.text.ends_with("137."), "cut inside a sentence: …{}", &section.text[section.text.len() - 20..]);
        }
        let rejoined: Vec<String> = passage.sections.iter().map(|s| s.text.clone()).collect();
        assert_eq!(rejoined.join(" "), huge, "no text may be lost");

        // Without sentence ends it is cut at spaces, and without spaces at the limit.
        let words = "слово ".repeat(1000);
        let passage = Passage::build("T", "", &words);
        assert_within_limit(&passage);
        assert!(passage.sections.iter().all(|s| s.text.split(' ').all(|w| w == "слово")));
        let solid = "я".repeat(SECTION_CHAR_LIMIT * 2 + 137);
        let passage = Passage::build("T", "", &solid);
        let lengths: Vec<usize> = passage.sections.iter().map(|s| chars(&s.text)).collect();
        assert_eq!(lengths, [SECTION_CHAR_LIMIT, SECTION_CHAR_LIMIT, 137]);
    }

    #[test]
    fn a_page_without_headings_is_split_at_paragraph_ends() {
        let paragraphs: Vec<String> = (0..12).map(|i| paragraph(&format!("topic {i}"), 300)).collect();
        let passage = Passage::build("Notes", "", &paragraphs.join("\n\n"));
        assert!(passage.sections.len() > 1);
        assert_within_limit(&passage);
        let mut seen = Vec::new();
        for section in &passage.sections {
            assert!(section.heading.is_empty());
            seen.extend(section.text.split('\n').map(str::to_string));
        }
        assert_eq!(seen, paragraphs, "every paragraph whole, in order");
    }

    #[test]
    fn a_page_that_fits_is_one_section_with_its_headings_as_text() {
        let passage = Passage::build("Trip", "", "# Berlin\n\nMuseums.\n\n## Food\n\nBread.");
        assert_eq!(passage.sections, [Section::new(Vec::new(), "Berlin\nMuseums.\nFood\nBread.".into())]);
        assert_eq!(passage.headings(), [""]);
    }

    #[test]
    fn short_sections_are_merged_into_a_neighbour() {
        let long = |topic: &str| paragraph(topic, 900);
        let page = format!(
            "Intro line.\n\n## Monday\n\n{}\n\n### Food\n\nBread.\n\n## Tuesday\n\n### Work\n\n{}\n\n## Empty\n",
            long("monday"),
            long("work")
        );
        let passage = Passage::build("Week", "", &page);
        let got: Vec<(String, String)> =
            passage.sections.iter().map(|s| (s.heading.join(" › "), s.text.chars().take(23).collect())).collect();
        // The intro goes forward into Monday; Food back into Monday with its
        // heading as a line; the empty Tuesday is dropped, as Work's path
        // names it; the empty last heading goes back into Work as a line.
        assert_eq!(
            got,
            [
                ("Monday".to_string(), "Intro line.\nNotes about".to_string()),
                ("Tuesday › Work".to_string(), "Notes about work number".to_string()),
            ]
        );
        assert!(passage.sections[0].text.ends_with("\nFood\nBread."), "{}", passage.sections[0].text);
        assert!(passage.sections[1].text.ends_with("\nEmpty"), "{}", passage.sections[1].text);
        assert_within_limit(&passage);
        // Monday's section holds Food's text too and names it; a heading
        // without text names nothing.
        assert_eq!(passage.headings(), ["Monday; Monday › Food", "Tuesday › Work"]);
    }

    /// Spec "Text past the model window is found": short sections merged
    /// together still name the heading of the part that holds the match.
    #[test]
    fn merged_short_sections_name_every_heading_they_hold() {
        let mut page = String::new();
        for day in 1..=20 {
            let text = if day == 3 { "Fed the sourdough starter with rye flour.".to_string() } else { paragraph(&format!("day {day}"), 90) };
            page.push_str(&format!("## Day {day}\n\n{text}\n\n"));
        }
        let passage = Passage::build("Journal", "", &page);
        assert!(passage.sections.len() > 1);
        assert_within_limit(&passage);
        let headings = passage.headings();
        let holding = passage.sections.iter().position(|s| s.text.contains("sourdough")).unwrap();
        let named: Vec<&str> = headings[holding].split("; ").collect();
        assert!(named.contains(&"Day 3"), "{headings:?}");
        // Every day is named exactly once, in page order.
        let all: Vec<String> = headings.iter().flat_map(|h| h.split("; ").map(str::to_string)).collect();
        assert_eq!(all, (1..=20).map(|d| format!("Day {d}")).collect::<Vec<_>>());
    }

    /// A heading dropped for having no text of its own, whose child is then
    /// merged under another heading, stays as a line of the text.
    #[test]
    fn a_dropped_parent_heading_is_kept_as_a_line() {
        let page = format!("# Alpha\n\n{}\n\n# Beta\n\n## Gamma\n\nShort gamma text.\n\n# Delta\n\n{}\n", paragraph("alpha", 1000), paragraph("delta", 1300));
        let passage = Passage::build("Page", "", &page);
        let alpha = passage.sections.iter().find(|s| s.text.contains("Short gamma text.")).unwrap();
        assert_eq!(alpha.heading, ["Alpha"]);
        assert!(alpha.text.contains("\nBeta\nGamma\nShort gamma text."), "{}", alpha.text);
        assert_eq!(alpha.label(), "Alpha; Beta › Gamma");
    }

    /// A huge page is cut at [`PASSAGE_CHAR_LIMIT`] before it is split, so
    /// its sections stay few, and splitting it takes one pass.
    #[test]
    fn a_huge_page_embeds_a_bounded_number_of_sections() {
        let log = "2026-12-21 12:00:00 INFO request served in 137 ms\n".repeat(20_000);
        let page = format!("# Log\n\n```\n{log}```\n\n## After\n\n{}\n", paragraph("after", 900));
        let started = std::time::Instant::now();
        let passage = Passage::build("Server log", "", &page);
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
        let embedded: usize = passage.sections.iter().map(|s| chars(&s.text)).sum();
        assert!(embedded <= PASSAGE_CHAR_LIMIT, "{embedded}");
        assert!(passage.sections.len() <= 2 * PASSAGE_CHAR_LIMIT / SECTION_CHAR_LIMIT + 2, "{}", passage.sections.len());
        assert_within_limit(&passage);

        // One paragraph of a million characters: one pass, not one per piece.
        let solid = "я".repeat(1_000_000);
        let started = std::time::Instant::now();
        let pieces = split_long(&solid, SECTION_CHAR_LIMIT);
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
        assert_eq!(pieces.len(), 1_000_000usize.div_ceil(SECTION_CHAR_LIMIT));
    }

    #[test]
    fn hash_covers_title_header_and_text_but_not_markup() {
        let base = Passage::build("Berlin", "", "museums").hash();
        assert_eq!(base.len(), 64);
        assert_eq!(base, Passage::build("Berlin", "", "museums").hash());
        assert_ne!(base, Passage::build("Berlin!", "", "museums").hash());
        assert_ne!(base, Passage::build("Berlin", "", "museums.").hash());
        assert_ne!(base, Passage::build("Berlin", "Type: Place.", "museums").hash());
        // Only the visible text counts: a changed link target is not a change.
        assert_eq!(
            Passage::build("B", "", "[museums](https://a.example.com)").hash(),
            Passage::build("B", "", "[museums](https://b.example.com)").hash()
        );
    }
}
