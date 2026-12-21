//! Which objects were opened from the search box on this device, and how they
//! rank (spec `search-history`, change `page-search-text-mode-and-history`
//! design D4). The file is per vault and per device, in the vault's cache
//! folder, never in the vault or in git:
//!
//! ```toml
//! [objects.<uuid>]
//! visits = [1766300000, 1766213600]   # unix seconds, newest first
//! ```
//!
//! Every function takes `now` (unix seconds), so ranks are deterministic in
//! tests. A missing or unreadable file is an empty history; the next
//! [`record`] replaces it.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The history's file name inside the vault's cache folder.
pub const FILE_NAME: &str = "search-history.toml";
/// At most this many visits are kept per object.
pub const MAX_VISITS: usize = 10;
/// At most this many objects are kept; the lowest ranked go first.
pub const MAX_OBJECTS: usize = 200;

const DAY: i64 = 24 * 60 * 60;

/// The weight of a visit `age` seconds old: 100 within 4 days, 70 within 14,
/// 50 within 31, 30 within 90, 10 older.
pub fn visit_weight(age: i64) -> u32 {
    match age.max(0) / DAY {
        d if d < 4 => 100,
        d if d < 14 => 70,
        d if d < 31 => 50,
        d if d < 90 => 30,
        _ => 10,
    }
}

/// The history of the vault `vault_id`: `<cache_dir>/<vault_id>/search-history.toml`.
pub fn history_path(cache_dir: &Path, vault_id: &str) -> PathBuf {
    cache_dir.join(vault_id).join(FILE_NAME)
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
struct HistoryFile {
    #[serde(default)]
    objects: BTreeMap<String, Entry>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    /// Unix seconds, newest first.
    #[serde(default)]
    visits: Vec<i64>,
}

impl Entry {
    fn rank(&self, now: i64) -> u32 {
        self.visits.iter().take(MAX_VISITS).map(|&t| visit_weight(now - t)).sum()
    }

    fn last(&self) -> i64 {
        self.visits.iter().copied().max().unwrap_or(0)
    }
}

/// One ranked object of the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ranked {
    pub uuid: String,
    /// The frecency rank: higher first.
    pub rank: u32,
    /// The latest visit, unix seconds.
    pub last: i64,
}

fn load(path: &Path) -> HistoryFile {
    let Ok(text) = std::fs::read_to_string(path) else { return HistoryFile::default() };
    match toml::from_str(&text) {
        Ok(file) => file,
        Err(e) => {
            eprintln!("Warning: ignoring unreadable search history {}: {e}", path.display());
            HistoryFile::default()
        }
    }
}

fn ranked_entries(file: &HistoryFile, now: i64) -> Vec<Ranked> {
    let mut list: Vec<Ranked> = file
        .objects
        .iter()
        .filter(|(_, e)| !e.visits.is_empty())
        .map(|(uuid, e)| Ranked { uuid: uuid.clone(), rank: e.rank(now), last: e.last() })
        .collect();
    list.sort_by(|a, b| b.rank.cmp(&a.rank).then(b.last.cmp(&a.last)).then(a.uuid.cmp(&b.uuid)));
    list
}

/// The history at `path`, best first: by rank, then by latest visit.
pub fn ranked(path: &Path, now: i64) -> Vec<Ranked> {
    ranked_entries(&load(path), now)
}

/// Note that `uuid` was opened from search at `now`. Keeps the newest
/// [`MAX_VISITS`] visits of the object and the best [`MAX_OBJECTS`] objects.
pub fn record(path: &Path, uuid: &str, now: i64) -> Result<(), String> {
    let mut file = load(path);
    let entry = file.objects.entry(uuid.to_string()).or_default();
    entry.visits.insert(0, now);
    entry.visits.sort_unstable_by(|a, b| b.cmp(a));
    entry.visits.truncate(MAX_VISITS);
    if file.objects.len() > MAX_OBJECTS {
        let keep: Vec<String> =
            ranked_entries(&file, now).into_iter().take(MAX_OBJECTS).map(|r| r.uuid).collect();
        file.objects.retain(|uuid, _| keep.contains(uuid));
    }
    let text = toml::to_string(&file).map_err(|e| format!("search history: {e}"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("search history: {}: {e}", dir.display()))?;
    }
    crate::fsio::write_atomic_str(path, &text).map_err(|e| format!("search history: {}: {e}", path.display()))
}

/// Forget the history at `path`.
pub fn clear(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("search history: {}: {e}", path.display())),
    }
}

/// Unix seconds now.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_766_300_000;

    fn path() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let path = history_path(tmp.path(), "vault-137");
        (tmp, path)
    }

    fn order(path: &Path, now: i64) -> Vec<String> {
        ranked(path, now).into_iter().map(|r| r.uuid).collect()
    }

    #[test]
    fn weights_by_age() {
        assert_eq!(visit_weight(0), 100);
        assert_eq!(visit_weight(4 * DAY - 1), 100);
        assert_eq!(visit_weight(4 * DAY), 70);
        assert_eq!(visit_weight(14 * DAY), 50);
        assert_eq!(visit_weight(31 * DAY), 30);
        assert_eq!(visit_weight(90 * DAY), 10);
        assert_eq!(visit_weight(-5), 100, "a clock that went back counts as now");
    }

    #[test]
    fn frequent_beats_one_off() {
        let (_tmp, path) = path();
        for day in 0..5 {
            record(&path, "groceries", NOW - day * DAY).unwrap();
        }
        record(&path, "tax", NOW).unwrap();
        assert_eq!(order(&path, NOW), ["groceries", "tax"]);
    }

    #[test]
    fn old_visits_fade() {
        let (_tmp, path) = path();
        for i in 0..10 {
            record(&path, "old-project", NOW - 120 * DAY - i).unwrap();
        }
        record(&path, "groceries", NOW).unwrap();
        record(&path, "groceries", NOW - 60).unwrap();
        assert_eq!(order(&path, NOW), ["groceries", "old-project"]);
    }

    #[test]
    fn equal_rank_newest_first() {
        let (_tmp, path) = path();
        record(&path, "a", NOW - 60).unwrap();
        record(&path, "b", NOW).unwrap();
        let list = ranked(&path, NOW);
        assert_eq!(list[0].uuid, "b");
        assert_eq!(list[0].rank, list[1].rank);
        assert_eq!(list[0].last, NOW);
    }

    #[test]
    fn keeps_ten_visits_per_object() {
        let (_tmp, path) = path();
        for i in 0..15 {
            record(&path, "a", NOW - i).unwrap();
        }
        let file = load(&path);
        assert_eq!(file.objects["a"].visits.len(), MAX_VISITS);
        assert_eq!(file.objects["a"].visits[0], NOW, "newest first");
        assert_eq!(ranked(&path, NOW)[0].rank, 1000);
    }

    #[test]
    fn keeps_the_best_objects() {
        let (_tmp, path) = path();
        record(&path, "favourite", NOW).unwrap();
        record(&path, "favourite", NOW).unwrap();
        for i in 0..MAX_OBJECTS {
            record(&path, &format!("old-{i:03}"), NOW - 200 * DAY).unwrap();
        }
        let list = ranked(&path, NOW);
        assert_eq!(list.len(), MAX_OBJECTS);
        assert_eq!(list[0].uuid, "favourite");
    }

    #[test]
    fn broken_file_is_empty_and_replaced() {
        let (_tmp, path) = path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "this is [not toml").unwrap();
        assert!(ranked(&path, NOW).is_empty());
        record(&path, "a", NOW).unwrap();
        assert_eq!(order(&path, NOW), ["a"]);
        assert!(toml::from_str::<HistoryFile>(&std::fs::read_to_string(&path).unwrap()).is_ok());
    }

    #[test]
    fn missing_file_is_empty() {
        let (_tmp, path) = path();
        assert!(ranked(&path, NOW).is_empty());
    }

    #[test]
    fn clear_forgets() {
        let (_tmp, path) = path();
        record(&path, "a", NOW).unwrap();
        clear(&path).unwrap();
        assert!(ranked(&path, NOW).is_empty());
        clear(&path).unwrap();
    }
}
