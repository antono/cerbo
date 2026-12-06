//! The agent attribution journal (design D9).
//!
//! Every agent write cerboid applies to an object of a git-backed vault adds
//! `(object uuid, agent)` to `<cache>/<vault-id>/git-journal.toml`. A commit
//! reads it to fill in the `by` field of the `Cerbo-Object` trailers and the
//! `Co-authored-by` trailers, then clears it: a Cerbo commit holds every
//! uncommitted change to vault data, so after it no agent has written to any
//! object "since the last commit". It
//! lives in the cache: per machine, never committed, and it survives a
//! restart of cerboid because it is a file.
//!
//! ```toml
//! [objects]
//! "7f3a9c1e-0000-4000-8000-000000000137" = ["claude", "codex"]
//! ```

use super::{AgentJournal, GitError};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The journal's file name inside the vault's cache folder.
pub const JOURNAL_FILE: &str = "git-journal.toml";

/// The journal of the vault `vault_id`: `<cache_dir>/<vault_id>/git-journal.toml`.
pub fn journal_path(cache_dir: &Path, vault_id: &str) -> PathBuf {
    cache_dir.join(vault_id).join(JOURNAL_FILE)
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct JournalFile {
    #[serde(default)]
    objects: BTreeMap<String, Vec<String>>,
}

fn io_err(path: &Path, e: impl std::fmt::Display) -> GitError {
    GitError::Other(format!("agent journal {}: {e}", path.display()))
}

/// The journal at `path`; a missing file is an empty journal.
pub fn read_journal(path: &Path) -> Result<AgentJournal, GitError> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(AgentJournal::new()),
        Err(e) => return Err(io_err(path, e)),
    };
    let file: JournalFile = toml::from_str(&raw).map_err(|e| io_err(path, e))?;
    Ok(file
        .objects
        .into_iter()
        .map(|(uuid, agents)| (uuid, agents.into_iter().filter(|a| !a.trim().is_empty()).collect()))
        .filter(|(_, agents): &(String, std::collections::BTreeSet<String>)| !agents.is_empty())
        .collect())
}

fn write_journal(path: &Path, journal: &AgentJournal) -> Result<(), GitError> {
    if journal.is_empty() {
        return match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io_err(path, e)),
        };
    }
    let file = JournalFile {
        objects: journal.iter().map(|(uuid, agents)| (uuid.clone(), agents.iter().cloned().collect())).collect(),
    };
    let raw = toml::to_string_pretty(&file).map_err(|e| io_err(path, e))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| io_err(path, e))?;
    }
    crate::fsio::write_atomic_str(path, &raw).map_err(|e| io_err(path, e))
}

/// Note that `agent` wrote to the object `uuid` (idempotent).
pub fn record_agent_write(path: &Path, uuid: &str, agent: &str) -> Result<(), GitError> {
    let agent = agent.trim();
    if agent.is_empty() || uuid.trim().is_empty() {
        return Ok(());
    }
    let mut journal = read_journal(path)?;
    if journal.get(uuid).is_some_and(|agents| agents.contains(agent)) {
        return Ok(());
    }
    journal.entry(uuid.to_string()).or_default().insert(agent.to_string());
    write_journal(path, &journal)
}

/// Empty the journal (after a commit that holds every uncommitted change).
pub fn clear(path: &Path) -> Result<(), GitError> {
    write_journal(path, &AgentJournal::new())
}

/// Remove the given objects from the journal; the others stay.
pub fn clear_objects<'a>(path: &Path, uuids: impl IntoIterator<Item = &'a str>) -> Result<(), GitError> {
    let mut journal = read_journal(path)?;
    let before = journal.len();
    for uuid in uuids {
        journal.remove(uuid);
    }
    if journal.len() == before {
        return Ok(());
    }
    write_journal(path, &journal)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "7f3a9c1e-0000-4000-8000-000000000137";
    const B: &str = "7f3a9c1e-0000-4000-8000-000000000138";

    #[test]
    fn records_reads_and_clears_per_object() {
        let tmp = tempfile::tempdir().unwrap();
        let path = journal_path(tmp.path(), "vault-id");
        assert!(read_journal(&path).unwrap().is_empty(), "a missing journal is empty");

        record_agent_write(&path, A, "claude").unwrap();
        record_agent_write(&path, A, "claude").unwrap();
        record_agent_write(&path, A, "codex").unwrap();
        record_agent_write(&path, B, "claude").unwrap();
        record_agent_write(&path, B, " ").unwrap();
        assert!(path.exists());

        let journal = read_journal(&path).unwrap();
        assert_eq!(journal[A].iter().cloned().collect::<Vec<_>>(), ["claude", "codex"]);
        assert_eq!(journal[B].iter().cloned().collect::<Vec<_>>(), ["claude"]);

        clear_objects(&path, [A]).unwrap();
        let journal = read_journal(&path).unwrap();
        assert!(!journal.contains_key(A));
        assert!(journal.contains_key(B));

        clear_objects(&path, [B]).unwrap();
        assert!(!path.exists(), "an empty journal leaves no file");

        record_agent_write(&path, A, "claude").unwrap();
        record_agent_write(&path, B, "codex").unwrap();
        clear(&path).unwrap();
        assert!(!path.exists(), "clear empties the whole journal");
        clear(&path).unwrap();
    }
}
