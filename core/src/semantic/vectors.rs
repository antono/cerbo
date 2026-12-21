//! Page vectors and exact nearest-neighbour search (design D4), and the
//! section vectors of change `improve-search` ([`PageVectors`]).
//!
//! The flat store keeps one unit-length `f32` row per page and scans all of
//! them for a query: at 384 dimensions that is fast enough for personal vaults
//! and has no recall trade-off. An approximate index can replace it behind
//! [`VectorIndex`] once a vault outgrows the scan.

use super::embed::normalise;
use super::SemanticError;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::io;
use std::path::Path;

/// Page vectors keyed by object UUID.
pub trait VectorIndex {
    /// Width of every vector.
    fn dim(&self) -> usize;

    /// Number of pages with a vector.
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The stored, unit-length vector of `uuid`.
    fn get(&self, uuid: &str) -> Option<&[f32]>;

    /// Every UUID with a vector, in no particular order.
    fn uuids(&self) -> Vec<String>;

    /// Store `vector` (normalised here) for `uuid`, replacing any previous one.
    fn upsert(&mut self, uuid: &str, vector: &[f32]);

    /// Drop the vector of `uuid`; true if there was one.
    fn remove(&mut self, uuid: &str) -> bool;

    /// The `k` pages most similar to `query` by cosine, best first, ties by
    /// UUID; `exclude` is left out.
    fn top_k(&self, query: &[f32], k: usize, exclude: Option<&str>) -> Vec<(String, f32)>;

    /// Every page scoring at least `min_score` against `query`, best first,
    /// ties by UUID; `exclude` is left out.
    fn above(&self, query: &[f32], min_score: f32, exclude: Option<&str>) -> Vec<(String, f32)>;
}

/// Header of `vectors-<gen>.bin`, with its format version.
const MAGIC: &[u8; 4] = b"CVE1";

/// [`VectorIndex`] as a flat row-major matrix plus a UUID table, saved to
/// `vectors-<gen>.bin`: the header, the UUIDs (length-prefixed), then the rows
/// as little-endian `f32`.
#[derive(Debug, Clone, PartialEq)]
pub struct FlatVectors {
    dim: usize,
    uuids: Vec<String>,
    rows: Vec<f32>,
    positions: HashMap<String, usize>,
}

impl FlatVectors {
    pub fn new(dim: usize) -> Self {
        Self { dim, uuids: Vec::new(), rows: Vec::new(), positions: HashMap::new() }
    }

    fn row(&self, i: usize) -> &[f32] {
        &self.rows[i * self.dim..(i + 1) * self.dim]
    }

    /// Read `path`. A missing file is `None`; a damaged one is an error.
    pub fn load(path: &Path) -> Result<Option<Self>, SemanticError> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(SemanticError::Io(format!("{}: {e}", path.display()))),
        };
        decode(&bytes)
            .map(Some)
            .ok_or_else(|| SemanticError::Io(format!("{}: damaged vector file", path.display())))
    }

    /// Replace `path` with the durable atomic write.
    pub fn save(&self, path: &Path) -> Result<(), SemanticError> {
        crate::fsio::write_atomic(path, &self.encode())
            .map_err(|e| SemanticError::Io(format!("{}: {e}", path.display())))
    }

    fn encode(&self) -> Vec<u8> {
        encode(self.dim, &[self])
    }

    /// Append a row that is already unit length, under a new key.
    fn push_raw(&mut self, key: &str, row: &[f32]) {
        self.positions.insert(key.to_string(), self.uuids.len());
        self.uuids.push(key.to_string());
        self.rows.extend_from_slice(row);
    }
}

/// The file bytes of the rows of every table in `tables`, in order.
fn encode(dim: usize, tables: &[&FlatVectors]) -> Vec<u8> {
    let count: usize = tables.iter().map(|t| t.uuids.len()).sum();
    let mut out = Vec::with_capacity(16 + count * 40 + count * dim * 4);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(dim as u32).to_le_bytes());
    out.extend_from_slice(&(count as u64).to_le_bytes());
    for table in tables {
        for uuid in &table.uuids {
            out.push(uuid.len() as u8);
            out.extend_from_slice(uuid.as_bytes());
        }
    }
    for table in tables {
        for x in &table.rows {
            out.extend_from_slice(&x.to_le_bytes());
        }
    }
    out
}

/// The key of section `n` of page `uuid`: `<uuid>#<n>`.
pub fn section_key(uuid: &str, n: usize) -> String {
    format!("{uuid}#{n}")
}

/// The page and section number of a section key; `None` for a page key.
fn parse_section_key(key: &str) -> Option<(&str, usize)> {
    let (uuid, n) = key.rsplit_once('#')?;
    Some((uuid, n.parse().ok()?))
}

/// The vectors of a vault's pages (change `improve-search`, design D2):
/// every embedded section of a page under `<uuid>#<n>`, and under the bare
/// `<uuid>` the page vector, the normalised mean of its sections. Search ranks
/// sections; `similar` and the similarity links compare page vectors. Both
/// live in one `vectors-<gen>.bin`.
#[derive(Debug, Clone, PartialEq)]
pub struct PageVectors {
    pages: FlatVectors,
    sections: FlatVectors,
}

/// One page ranked by its best section.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionMatch {
    pub uuid: String,
    pub score: f32,
    /// Number of the best section, from 0.
    pub section: usize,
}

impl PageVectors {
    pub fn new(dim: usize) -> Self {
        Self { pages: FlatVectors::new(dim), sections: FlatVectors::new(dim) }
    }

    pub fn dim(&self) -> usize {
        self.pages.dim
    }

    /// The page vectors, one per page.
    pub fn pages(&self) -> &FlatVectors {
        &self.pages
    }

    /// Read `path`. A missing file is `None`; a damaged one is an error.
    pub fn load(path: &Path) -> Result<Option<Self>, SemanticError> {
        let Some(flat) = FlatVectors::load(path)? else {
            return Ok(None);
        };
        let mut vectors = Self::new(flat.dim);
        for (i, key) in flat.uuids.iter().enumerate() {
            let table = if parse_section_key(key).is_some() { &mut vectors.sections } else { &mut vectors.pages };
            table.push_raw(key, flat.row(i));
        }
        Ok(Some(vectors))
    }

    /// Replace `path` with the durable atomic write.
    pub fn save(&self, path: &Path) -> Result<(), SemanticError> {
        crate::fsio::write_atomic(path, &encode(self.dim(), &[&self.pages, &self.sections]))
            .map_err(|e| SemanticError::Io(format!("{}: {e}", path.display())))
    }

    /// True when `uuid` has its page vector and its sections.
    pub fn has_page(&self, uuid: &str) -> bool {
        self.pages.get(uuid).is_some() && self.sections.get(&section_key(uuid, 0)).is_some()
    }

    /// Every page with a page vector or a section, sorted.
    pub fn page_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .pages
            .uuids
            .iter()
            .cloned()
            .chain(self.sections.uuids.iter().filter_map(|k| parse_section_key(k)).map(|(u, _)| u.to_string()))
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// Store `sections` as the vectors of page `uuid`, replacing all it had,
    /// and their normalised mean as its page vector. No sections removes it.
    pub fn set_page(&mut self, uuid: &str, sections: &[Vec<f32>]) {
        if sections.is_empty() {
            self.remove_page(uuid);
            return;
        }
        let mut mean = vec![0.0f32; self.dim()];
        for (n, vector) in sections.iter().enumerate() {
            let key = section_key(uuid, n);
            self.sections.upsert(&key, vector);
            let stored = self.sections.get(&key).expect("just stored");
            mean.iter_mut().zip(stored).for_each(|(m, x)| *m += x);
        }
        self.remove_sections_from(uuid, sections.len());
        self.pages.upsert(uuid, &mean);
    }

    /// Drop the page vector and every section of `uuid`; true if it had any.
    pub fn remove_page(&mut self, uuid: &str) -> bool {
        let page = self.pages.remove(uuid);
        self.remove_sections_from(uuid, 0) || page
    }

    /// Drop sections `from`, `from + 1`, … of `uuid`; true if there were any.
    fn remove_sections_from(&mut self, uuid: &str, from: usize) -> bool {
        let mut n = from;
        while self.sections.remove(&section_key(uuid, n)) {
            n += 1;
        }
        n > from
    }

    /// Every page by its best section against `query`, best first, ties by
    /// UUID (design D2: a page scores as its best section).
    pub fn rank_by_sections(&self, query: &[f32]) -> Vec<SectionMatch> {
        let mut best: HashMap<&str, (f32, usize)> = HashMap::new();
        for (i, key) in self.sections.uuids.iter().enumerate() {
            let Some((uuid, n)) = parse_section_key(key) else {
                continue;
            };
            let score = dot(query, self.sections.row(i));
            best.entry(uuid)
                .and_modify(|b| {
                    if score > b.0 || (score == b.0 && n < b.1) {
                        *b = (score, n)
                    }
                })
                .or_insert((score, n));
        }
        let mut ranked: Vec<SectionMatch> = best
            .into_iter()
            .map(|(uuid, (score, section))| SectionMatch { uuid: uuid.to_string(), score, section })
            .collect();
        ranked.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(Ordering::Equal).then_with(|| a.uuid.cmp(&b.uuid)));
        ranked
    }
}

fn decode(bytes: &[u8]) -> Option<FlatVectors> {
    let rest = bytes.strip_prefix(MAGIC)?;
    let (dim, rest) = rest.split_first_chunk::<4>()?;
    let (count, mut rest) = rest.split_first_chunk::<8>()?;
    let dim = u32::from_le_bytes(*dim) as usize;
    let count = usize::try_from(u64::from_le_bytes(*count)).ok()?;

    let mut vectors = FlatVectors::new(dim);
    for i in 0..count {
        let (&len, tail) = rest.split_first()?;
        let (uuid, tail) = tail.split_at_checked(len as usize)?;
        let uuid = std::str::from_utf8(uuid).ok()?.to_string();
        vectors.positions.insert(uuid.clone(), i);
        vectors.uuids.push(uuid);
        rest = tail;
    }
    if rest.len() != count.checked_mul(dim)?.checked_mul(4)? {
        return None;
    }
    vectors.rows = rest
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect();
    Some(vectors)
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Best score first, then UUID, so equal scores come out in a stable order.
fn by_rank(a: &(String, f32), b: &(String, f32)) -> Ordering {
    b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal).then_with(|| a.0.cmp(&b.0))
}

impl VectorIndex for FlatVectors {
    fn dim(&self) -> usize {
        self.dim
    }

    fn len(&self) -> usize {
        self.uuids.len()
    }

    fn get(&self, uuid: &str) -> Option<&[f32]> {
        self.positions.get(uuid).map(|&i| self.row(i))
    }

    fn uuids(&self) -> Vec<String> {
        self.uuids.clone()
    }

    fn upsert(&mut self, uuid: &str, vector: &[f32]) {
        assert_eq!(vector.len(), self.dim, "vector width");
        let mut vector = vector.to_vec();
        normalise(&mut vector);
        match self.positions.get(uuid) {
            Some(&i) => self.rows[i * self.dim..(i + 1) * self.dim].copy_from_slice(&vector),
            None => {
                self.positions.insert(uuid.to_string(), self.uuids.len());
                self.uuids.push(uuid.to_string());
                self.rows.extend_from_slice(&vector);
            }
        }
    }

    fn remove(&mut self, uuid: &str) -> bool {
        let Some(i) = self.positions.remove(uuid) else {
            return false;
        };
        // Move the last row into the hole.
        let last = self.uuids.len() - 1;
        if i != last {
            let (head, tail) = self.rows.split_at_mut(last * self.dim);
            head[i * self.dim..(i + 1) * self.dim].copy_from_slice(&tail[..self.dim]);
            self.uuids.swap(i, last);
            self.positions.insert(self.uuids[i].clone(), i);
        }
        self.uuids.pop();
        self.rows.truncate(last * self.dim);
        true
    }

    fn top_k(&self, query: &[f32], k: usize, exclude: Option<&str>) -> Vec<(String, f32)> {
        let mut scored: Vec<(String, f32)> = self
            .uuids
            .iter()
            .enumerate()
            .filter(|(_, uuid)| Some(uuid.as_str()) != exclude)
            .map(|(i, uuid)| (uuid.clone(), dot(query, self.row(i))))
            .collect();
        if k < scored.len() {
            scored.select_nth_unstable_by(k, by_rank);
            scored.truncate(k);
        }
        scored.sort_by(by_rank);
        scored
    }

    fn above(&self, query: &[f32], min_score: f32, exclude: Option<&str>) -> Vec<(String, f32)> {
        let mut scored: Vec<(String, f32)> = self
            .uuids
            .iter()
            .enumerate()
            .filter(|(_, uuid)| Some(uuid.as_str()) != exclude)
            .filter_map(|(i, uuid)| {
                let score = dot(query, self.row(i));
                (score >= min_score).then(|| (uuid.clone(), score))
            })
            .collect();
        scored.sort_by(by_rank);
        scored
    }
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    const A: &str = "a0000000-0000-4000-8000-000000000137";
    const B: &str = "b0000000-0000-4000-8000-000000000137";
    const C: &str = "c0000000-0000-4000-8000-000000000137";
    const D: &str = "d0000000-0000-4000-8000-000000000137";

    fn sample() -> FlatVectors {
        let mut v = FlatVectors::new(3);
        v.upsert(A, &[1.0, 0.0, 0.0]);
        v.upsert(B, &[0.6, 0.8, 0.0]);
        v.upsert(C, &[0.0, 1.0, 0.0]);
        // Not unit length: stored normalised, so it ties with A.
        v.upsert(D, &[137.0, 0.0, 0.0]);
        v
    }

    fn ids(hits: &[(String, f32)]) -> Vec<&str> {
        hits.iter().map(|(u, _)| u.as_str()).collect()
    }

    #[test]
    fn top_k_is_exact_and_ordered_by_score_then_uuid() {
        let v = sample();
        let hits = v.top_k(&[1.0, 0.0, 0.0], 10, None);

        assert_eq!(ids(&hits), [A, D, B, C]);
        assert!((hits[0].1 - 1.0).abs() < 1e-6 && (hits[1].1 - 1.0).abs() < 1e-6);
        assert!((hits[2].1 - 0.6).abs() < 1e-6);
        assert!(hits[3].1.abs() < 1e-6);

        assert_eq!(ids(&v.top_k(&[1.0, 0.0, 0.0], 2, None)), [A, D]);
        assert_eq!(ids(&v.top_k(&[0.0, 1.0, 0.0], 2, Some(C))), [B, A]);
        assert!(v.top_k(&[1.0, 0.0, 0.0], 0, None).is_empty());

        assert_eq!(ids(&v.above(&[1.0, 0.0, 0.0], 0.5, Some(D))), [A, B]);
        assert!(v.above(&[0.0, 0.0, 1.0], 0.5, None).is_empty());
    }

    #[test]
    fn delete_removes_only_that_vector() {
        let mut v = sample();
        assert!(v.remove(A));
        assert!(!v.remove(A));

        assert_eq!(v.len(), 3);
        assert_eq!(v.get(A), None);
        assert_eq!(v.get(D), Some(&[1.0f32, 0.0, 0.0][..]), "the moved row must keep its vector");
        assert_eq!(ids(&v.top_k(&[1.0, 0.0, 0.0], 10, None)), [D, B, C]);

        // Removing the last row and replacing a row also keep the table right.
        assert!(v.remove(D));
        v.upsert(B, &[0.0, 0.0, 1.0]);
        assert_eq!(ids(&v.top_k(&[0.0, 0.0, 1.0], 10, None)), [B, C]);
        assert_eq!(v.len(), 2);
    }

    #[test]
    fn reload_gives_the_same_vectors_and_answers() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("vectors-137.bin");
        assert_eq!(FlatVectors::load(&path).unwrap(), None);

        let mut v = sample();
        v.remove(B);
        v.save(&path).unwrap();
        let loaded = FlatVectors::load(&path).unwrap().unwrap();

        assert_eq!(loaded.dim(), 3);
        let mut uuids = loaded.uuids();
        uuids.sort();
        assert_eq!(uuids, [A, C, D]);
        for uuid in [A, C, D] {
            assert_eq!(loaded.get(uuid), v.get(uuid));
        }
        let query = [0.3, 0.7, 0.1];
        assert_eq!(loaded.top_k(&query, 10, None), v.top_k(&query, 10, None));

        std::fs::write(&path, &v.encode()[..20]).unwrap();
        assert!(FlatVectors::load(&path).is_err(), "a truncated file must not load");
    }

    #[test]
    fn a_page_is_its_sections_and_their_mean() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("vectors-137.bin");
        let mut v = PageVectors::new(3);
        v.set_page(A, &[vec![1.0, 0.0, 0.0], vec![0.0, 2.0, 0.0], vec![0.0, 0.0, 1.0]]);
        v.set_page(B, &[vec![0.6, 0.8, 0.0]]);
        assert!(v.has_page(A) && v.has_page(B) && !v.has_page(C));
        assert_eq!(v.page_ids(), [A, B]);
        let third = 1.0 / 3.0f32.sqrt();
        for (x, want) in v.pages().get(A).unwrap().iter().zip([third; 3]) {
            assert!((x - want).abs() < 1e-6, "{:?}", v.pages().get(A));
        }

        // Each page once, as its best section.
        let ranked = v.rank_by_sections(&[0.0, 1.0, 0.0]);
        let got: Vec<(&str, usize)> = ranked.iter().map(|m| (m.uuid.as_str(), m.section)).collect();
        assert_eq!(got, [(A, 1), (B, 0)]);
        assert!((ranked[0].score - 1.0).abs() < 1e-6);

        // Fewer sections drop the old ones.
        v.set_page(A, &[vec![0.0, 0.0, 1.0]]);
        let got: Vec<(String, usize)> =
            v.rank_by_sections(&[0.0, 1.0, 0.0]).into_iter().map(|m| (m.uuid, m.section)).collect();
        assert_eq!(got, [(B.to_string(), 0), (A.to_string(), 0)]);

        v.save(&path).unwrap();
        let loaded = PageVectors::load(&path).unwrap().unwrap();
        assert_eq!(loaded.page_ids(), [A, B]);
        assert_eq!(loaded.rank_by_sections(&[0.3, 0.7, 0.1]), v.rank_by_sections(&[0.3, 0.7, 0.1]));
        assert_eq!(loaded.pages().get(A), v.pages().get(A));

        assert!(v.remove_page(A));
        assert!(!v.remove_page(A));
        assert_eq!(v.page_ids(), [B]);
        assert_eq!(v.rank_by_sections(&[0.0, 0.0, 1.0]).len(), 1);
    }
}
