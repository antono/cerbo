//! The word index (change `improve-search`, design D3): a BM25F full-text
//! index over every page's title, its annotation words and type labels
//! ("about") and its visible text, with Russian and English stemming (see
//! [`tokenize`]). It needs no model and exists in every vault.
//!
//! The index lives in `lexical-<generation>.bin` next to the graph and is
//! kept current by the same catch-up that updates the graph, under the same
//! lock. It holds each page's term frequencies and field lengths; the
//! postings are rebuilt from them when the file is read.

pub mod tokenize;
mod words;

pub use words::{search_words, WordHit};

use super::SemanticError;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::path::Path;

/// The fields of a page, in the order of [`FIELD_WEIGHTS`].
pub const FIELDS: usize = 3;
/// BM25F field weights: title, about (annotation words and type labels), text.
pub const FIELD_WEIGHTS: [f32; FIELDS] = [3.0, 2.0, 1.0];
/// BM25 term-frequency saturation.
pub const BM25_K1: f32 = 1.2;
/// BM25 length normalisation.
pub const BM25_B: f32 = 0.75;

/// First bytes of a word index file.
const MAGIC: &[u8; 8] = b"CERBOLEX";
/// Layout of the file. Another version is not read; the index is built again.
/// Bump it also when the tokenizer changes the terms of the same text.
const FILE_VERSION: u32 = 1;

/// The text of one page, field by field, as it is indexed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageFields {
    pub title: String,
    /// Annotation words and the labels of the page's types and annotation
    /// types.
    pub about: String,
    /// The visible text (design D1): link targets and markup left out.
    pub text: String,
}

/// One page in the index.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Doc {
    /// Terms per field.
    lengths: [u32; FIELDS],
    /// Term → its count per field.
    terms: BTreeMap<String, [u32; FIELDS]>,
}

impl Doc {
    fn of(fields: &PageFields) -> Self {
        let mut doc = Doc::default();
        for (f, text) in [&fields.title, &fields.about, &fields.text].into_iter().enumerate() {
            for term in tokenize::terms(text) {
                doc.lengths[f] += 1;
                doc.terms.entry(term).or_default()[f] += 1;
            }
        }
        doc
    }
}

/// A BM25F index of pages by UUID.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LexicalIndex {
    docs: BTreeMap<String, Doc>,
    /// Term → the pages that hold it.
    postings: HashMap<String, BTreeSet<String>>,
    /// Sum of each field's length over all pages.
    totals: [u64; FIELDS],
}

impl LexicalIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Pages in the index.
    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    pub fn contains(&self, uuid: &str) -> bool {
        self.docs.contains_key(uuid)
    }

    /// Every page in the index, sorted.
    pub fn uuids(&self) -> impl Iterator<Item = &String> {
        self.docs.keys()
    }

    /// Index page `uuid` with `fields`, replacing what it had.
    pub fn index(&mut self, uuid: &str, fields: &PageFields) {
        self.remove(uuid);
        let doc = Doc::of(fields);
        for term in doc.terms.keys() {
            self.postings.entry(term.clone()).or_default().insert(uuid.to_string());
        }
        for (total, length) in self.totals.iter_mut().zip(doc.lengths) {
            *total += u64::from(length);
        }
        self.docs.insert(uuid.to_string(), doc);
    }

    /// Drop page `uuid`; nothing happens when it is not indexed.
    pub fn remove(&mut self, uuid: &str) {
        let Some(doc) = self.docs.remove(uuid) else {
            return;
        };
        for term in doc.terms.keys() {
            if let Some(pages) = self.postings.get_mut(term) {
                pages.remove(uuid);
                if pages.is_empty() {
                    self.postings.remove(term);
                }
            }
        }
        for (total, length) in self.totals.iter_mut().zip(doc.lengths) {
            *total -= u64::from(length);
        }
    }

    /// The pages holding any word of `query`, best first, scored by BM25F.
    /// Ties are broken by UUID, so a ranking never depends on the order the
    /// pages were indexed in.
    pub fn search(&self, query: &str) -> Vec<(String, f32)> {
        self.rank(&tokenize::terms(query))
    }

    /// The pages holding any of `terms` (index terms, see
    /// [`tokenize::terms`]), best first, scored by BM25F.
    pub fn rank(&self, terms: &[String]) -> Vec<(String, f32)> {
        let unique: BTreeSet<&String> = terms.iter().collect();
        let n = self.docs.len() as f32;
        let average: Vec<f32> = self.totals.iter().map(|&t| if n > 0.0 { (t as f32 / n).max(1.0) } else { 1.0 }).collect();
        let mut scores: HashMap<&str, f32> = HashMap::new();
        for term in unique {
            let Some(pages) = self.postings.get(term) else {
                continue;
            };
            let df = pages.len() as f32;
            let idf = (1.0 + (n - df + 0.5) / (df + 0.5)).ln();
            for uuid in pages {
                let doc = &self.docs[uuid];
                let counts = doc.terms[term];
                let tf: f32 = (0..FIELDS)
                    .map(|f| {
                        let norm = 1.0 - BM25_B + BM25_B * doc.lengths[f] as f32 / average[f];
                        FIELD_WEIGHTS[f] * counts[f] as f32 / norm
                    })
                    .sum();
                *scores.entry(uuid.as_str()).or_default() += idf * tf / (BM25_K1 + tf);
            }
        }
        let mut ranked: Vec<(String, f32)> = scores.into_iter().map(|(uuid, score)| (uuid.to_string(), score)).collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked
    }

    /// Read a word index file. A missing file is `None`; a damaged one, or
    /// one of another [`FILE_VERSION`], is an error.
    pub fn load(path: &Path) -> Result<Option<Self>, SemanticError> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(SemanticError::Io(format!("{}: {e}", path.display()))),
        };
        decode(&bytes)
            .map(Some)
            .ok_or_else(|| SemanticError::Io(format!("{}: damaged or outdated word index", path.display())))
    }

    /// Replace `path` with the durable atomic write.
    pub fn save(&self, path: &Path) -> Result<(), SemanticError> {
        crate::fsio::write_atomic(path, &self.encode())
            .map_err(|e| SemanticError::Io(format!("{}: {e}", path.display())))
    }

    /// `MAGIC`, the version, the term dictionary, then each page: its UUID,
    /// field lengths and `(term number, counts)` pairs. Little-endian, strings
    /// length-prefixed.
    fn encode(&self) -> Vec<u8> {
        let dictionary: BTreeSet<&String> = self.docs.values().flat_map(|d| d.terms.keys()).collect();
        let numbers: HashMap<&String, u32> = dictionary.iter().enumerate().map(|(i, t)| (*t, i as u32)).collect();
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        put_u32(&mut out, FILE_VERSION);
        put_u32(&mut out, dictionary.len() as u32);
        for term in &dictionary {
            put_str(&mut out, term);
        }
        put_u32(&mut out, self.docs.len() as u32);
        for (uuid, doc) in &self.docs {
            put_str(&mut out, uuid);
            for length in doc.lengths {
                put_u32(&mut out, length);
            }
            put_u32(&mut out, doc.terms.len() as u32);
            for (term, counts) in &doc.terms {
                put_u32(&mut out, numbers[term]);
                for count in counts {
                    put_u32(&mut out, *count);
                }
            }
        }
        out
    }
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_str(out: &mut Vec<u8>, value: &str) {
    put_u32(out, value.len() as u32);
    out.extend_from_slice(value.as_bytes());
}

/// Reads the encoding of [`LexicalIndex::encode`].
struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.bytes.len() < n {
            return None;
        }
        let (head, rest) = self.bytes.split_at(n);
        self.bytes = rest;
        Some(head)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn string(&mut self) -> Option<String> {
        let n = self.u32()? as usize;
        String::from_utf8(self.take(n)?.to_vec()).ok()
    }
}

fn decode(bytes: &[u8]) -> Option<LexicalIndex> {
    let mut reader = Reader { bytes };
    if reader.take(MAGIC.len())? != MAGIC || reader.u32()? != FILE_VERSION {
        return None;
    }
    let terms = reader.u32()? as usize;
    // Every entry takes 4 bytes at least: a count beyond the file is damage.
    if terms > reader.bytes.len() / 4 {
        return None;
    }
    let mut dictionary = Vec::with_capacity(terms);
    for _ in 0..terms {
        dictionary.push(reader.string()?);
    }
    let docs = reader.u32()? as usize;
    let mut index = LexicalIndex::new();
    for _ in 0..docs {
        let uuid = reader.string()?;
        let mut doc = Doc::default();
        for length in doc.lengths.iter_mut() {
            *length = reader.u32()?;
        }
        let count = reader.u32()? as usize;
        for _ in 0..count {
            let term = dictionary.get(reader.u32()? as usize)?.clone();
            let mut counts = [0u32; FIELDS];
            for c in counts.iter_mut() {
                *c = reader.u32()?;
            }
            doc.terms.insert(term, counts);
        }
        for term in doc.terms.keys() {
            index.postings.entry(term.clone()).or_default().insert(uuid.clone());
        }
        for (total, length) in index.totals.iter_mut().zip(doc.lengths) {
            *total += u64::from(length);
        }
        index.docs.insert(uuid, doc);
    }
    reader.bytes.is_empty().then_some(index)
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    fn page(title: &str, about: &str, text: &str) -> PageFields {
        PageFields { title: title.into(), about: about.into(), text: text.into() }
    }

    fn uuids(ranked: &[(String, f32)]) -> Vec<&str> {
        ranked.iter().map(|(u, _)| u.as_str()).collect()
    }

    #[test]
    fn title_beats_text() {
        let mut index = LexicalIndex::new();
        index.index("a", &page("Sourdough", "", "Notes on flour, water and time."));
        index.index("b", &page("Weekend", "", "Baked bread, fed the sourdough, walked the dog."));
        index.index("c", &page("Cats", "", "They purr."));
        assert_eq!(uuids(&index.search("sourdough")), ["a", "b"]);
    }

    #[test]
    fn any_word_matches_and_more_words_rank_higher() {
        let mut index = LexicalIndex::new();
        index.index("both", &page("Bench", "", "An analyzer for logic signals."));
        index.index("one", &page("Shopping", "", "A new logic board."));
        index.index("none", &page("Cats", "", "They purr."));
        let ranked = index.search("logic analyzer");
        assert_eq!(uuids(&ranked), ["both", "one"]);
        assert!(ranked[0].1 > ranked[1].1);
    }

    #[test]
    fn rare_words_weigh_more() {
        let mut index = LexicalIndex::new();
        for i in 0..5 {
            index.index(&format!("common-{i}"), &page("", "", "board"));
        }
        index.index("rare", &page("", "", "oscilloscope"));
        let rare = index.search("oscilloscope")[0].1;
        let common = index.search("board")[0].1;
        assert!(rare > common, "{rare} vs {common}");
    }

    #[test]
    fn word_forms_match_in_russian_and_english() {
        let mut index = LexicalIndex::new();
        index.index("ru", &page("Стол", "", "Купил логического анализатора набор."));
        index.index("en", &page("Bench", "", "Two analyzers on the shelf."));
        assert_eq!(uuids(&index.search("логический анализатор")), ["ru"]);
        assert_eq!(uuids(&index.search("analyzer")), ["en"]);
    }

    #[test]
    fn replacing_and_removing_a_page_keeps_the_index_consistent() {
        let mut index = LexicalIndex::new();
        index.index("a", &page("Berlin", "", "Museums"));
        index.index("b", &page("Paris", "", "Museums"));
        index.index("a", &page("Rome", "", "Fountains"));
        assert!(index.search("berlin").is_empty());
        assert_eq!(uuids(&index.search("museums")), ["b"]);
        index.remove("b");
        index.remove("missing");
        assert!(index.search("museums").is_empty());
        assert_eq!(index.len(), 1);

        // Same pages, indexed fresh: the same index.
        let mut fresh = LexicalIndex::new();
        fresh.index("a", &page("Rome", "", "Fountains"));
        assert_eq!(index, fresh);
    }

    #[test]
    fn file_round_trips_and_damage_is_detected() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("lexical-137.bin");
        assert_eq!(LexicalIndex::load(&path).unwrap(), None);

        let mut index = LexicalIndex::new();
        index.index("a", &page("Логический анализатор", "Product", "ESP32 и анализаторы"));
        index.index("b", &page("Sourdough", "", "Bread"));
        index.save(&path).unwrap();
        let loaded = LexicalIndex::load(&path).unwrap().unwrap();
        assert_eq!(loaded, index);
        assert_eq!(loaded.search("esp32"), index.search("esp32"));

        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() - 3]).unwrap();
        assert!(LexicalIndex::load(&path).is_err());
        let mut other_version = bytes.clone();
        other_version[MAGIC.len()] = 99;
        std::fs::write(&path, other_version).unwrap();
        assert!(LexicalIndex::load(&path).is_err());
    }
}
