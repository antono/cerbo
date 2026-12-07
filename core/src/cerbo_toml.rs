//! `cerbo.toml`, the vault's own file at its root (design D2 of
//! `flatten-vault-layout`). It merges what `.cerbo/vault.toml` (the id) and
//! `.cerbo/ontology-map.toml` (the prefixes) held:
//!
//! ```toml
//! id = "3f1c…"
//!
//! [prefixes.schema]
//! namespace = "https://schema.org/"
//! ontology = "<uuid>"
//! ```
//!
//! The file is read whole and written back whole, atomically. Keys Cerbo does
//! not know are kept, so later settings can be added without a migration.
//! Every error names the file.

use crate::prefix_map::PrefixEntry;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const ID_KEY: &str = "id";
const PREFIXES_KEY: &str = "prefixes";

/// The parsed `cerbo.toml` of one vault.
#[derive(Debug, Clone, PartialEq)]
pub struct CerboToml {
    path: PathBuf,
    doc: toml::Table,
}

impl CerboToml {
    /// An empty file for the vault at `root`; nothing is written until [`write`](Self::write).
    pub fn new(root: &Path) -> Self {
        Self { path: crate::layout::config_file(root), doc: toml::Table::new() }
    }

    /// Read the vault's `cerbo.toml`, or `None` when there is none. A file that
    /// cannot be read or is not valid TOML is an error naming it.
    pub fn read(root: &Path) -> Result<Option<Self>, String> {
        let path = crate::layout::config_file(root);
        let raw = match std::fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
        };
        let doc = raw
            .parse::<toml::Table>()
            .map_err(|e| format!("cannot parse {}: {e}", path.display()))?;
        Ok(Some(Self { path, doc }))
    }

    /// [`read`](Self::read), with a missing file read as an empty one.
    pub fn read_or_new(root: &Path) -> Result<Self, String> {
        Ok(Self::read(root)?.unwrap_or_else(|| Self::new(root)))
    }

    /// Where this file lives.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The vault id, normalised to the hyphenated form, or `None` when the
    /// file has no `id`. An id that is not a string UUID is an error: guessing
    /// a new one would silently split the vault's identity.
    pub fn id(&self) -> Result<Option<String>, String> {
        let Some(value) = self.doc.get(ID_KEY) else { return Ok(None) };
        let raw = value
            .as_str()
            .ok_or_else(|| format!("{}: id must be a string, found {}", self.path.display(), value.type_str()))?;
        let id = Uuid::parse_str(raw.trim())
            .map_err(|e| format!("{}: id {raw:?} is not a UUID: {e}", self.path.display()))?;
        Ok(Some(id.hyphenated().to_string()))
    }

    /// The vault id; a file without one is an error naming it.
    pub fn require_id(&self) -> Result<String, String> {
        self.id()?.ok_or_else(|| format!("{}: no id", self.path.display()))
    }

    /// Set the vault id. It must be a UUID.
    pub fn set_id(&mut self, id: &str) -> Result<(), String> {
        let id = Uuid::parse_str(id).map_err(|e| format!("vault id {id:?} is not a UUID: {e}"))?;
        self.doc.insert(ID_KEY.into(), toml::Value::String(id.hyphenated().to_string()));
        Ok(())
    }

    /// The `[prefixes.*]` tables. A missing `prefixes` key is an empty map. A
    /// prefix table with a key other than `namespace` and `ontology` is an
    /// error naming the file: such keys are typos, not data.
    pub fn prefixes(&self) -> Result<BTreeMap<String, PrefixEntry>, String> {
        let Some(value) = self.doc.get(PREFIXES_KEY) else { return Ok(BTreeMap::new()) };
        let table = value.as_table().ok_or_else(|| {
            format!("{}: prefixes must be a table, found {}", self.path.display(), value.type_str())
        })?;
        table
            .iter()
            .map(|(prefix, entry)| {
                let entry: PrefixEntry = entry
                    .clone()
                    .try_into()
                    .map_err(|e| format!("{}: [prefixes.{prefix}]: {e}", self.path.display()))?;
                Ok((prefix.clone(), entry))
            })
            .collect()
    }

    /// Replace the `[prefixes.*]` tables, keeping every other key.
    pub fn set_prefixes(&mut self, prefixes: &BTreeMap<String, PrefixEntry>) -> Result<(), String> {
        let value = toml::Value::try_from(prefixes)
            .map_err(|e| format!("{}: cannot serialise prefixes: {e}", self.path.display()))?;
        self.doc.insert(PREFIXES_KEY.into(), value);
        Ok(())
    }

    /// `fetch_interval_minutes` under `[git]`: how often cerboid fetches the
    /// vault's remote in the background (0: never). `None` when it is not set
    /// or is not a non-negative integer.
    pub fn git_fetch_interval_minutes(&self) -> Option<u64> {
        let minutes = self.doc.get("git")?.as_table()?.get("fetch_interval_minutes")?.as_integer()?;
        u64::try_from(minutes).ok()
    }

    /// The TOML text of this file.
    pub fn to_toml_string(&self) -> Result<String, String> {
        toml::to_string(&self.doc).map_err(|e| format!("{}: cannot serialise: {e}", self.path.display()))
    }

    /// Write the file with the atomic replacement protocol.
    pub fn write(&self) -> Result<(), String> {
        let text = self.to_toml_string()?;
        crate::fsio::write_atomic_str(&self.path, &text)
            .map_err(|e| format!("cannot write {}: {e}", self.path.display()))
    }
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const ID: &str = "00000000-0000-4000-8000-000000000137";

    fn with_file(text: &str) -> TempDir {
        let tmp = TempDir::new().unwrap();
        std::fs::write(crate::layout::config_file(tmp.path()), text).unwrap();
        tmp
    }

    fn entry(namespace: &str, ontology: Option<&str>) -> PrefixEntry {
        PrefixEntry { namespace: Some(namespace.into()), ontology: ontology.map(Into::into) }
    }

    #[test]
    fn missing_file_reads_as_none() {
        let tmp = TempDir::new().unwrap();
        assert!(CerboToml::read(tmp.path()).unwrap().is_none());
        let empty = CerboToml::read_or_new(tmp.path()).unwrap();
        assert_eq!(empty.id().unwrap(), None);
        assert!(empty.prefixes().unwrap().is_empty());
    }

    #[test]
    fn reads_id_and_prefixes() {
        let tmp = with_file(&format!(
            "id = \"{ID}\"\n\n[prefixes.ex]\nnamespace = \"https://example.org/vocab#\"\nontology = \"aaaaaaaa-0000-0000-0000-000000000137\"\n"
        ));
        let file = CerboToml::read(tmp.path()).unwrap().unwrap();
        assert_eq!(file.id().unwrap().as_deref(), Some(ID));
        assert_eq!(
            file.prefixes().unwrap()["ex"],
            entry("https://example.org/vocab#", Some("aaaaaaaa-0000-0000-0000-000000000137"))
        );
    }

    #[test]
    fn writes_id_then_prefixes() {
        let tmp = TempDir::new().unwrap();
        let mut file = CerboToml::new(tmp.path());
        file.set_id(ID).unwrap();
        let mut prefixes = BTreeMap::new();
        prefixes.insert("ex".to_string(), entry("https://example.org/vocab#", Some("bbbbbbbb-0000-0000-0000-000000000137")));
        prefixes.insert("foaf".to_string(), PrefixEntry { namespace: None, ontology: Some("aaaaaaaa-0000-0000-0000-000000000137".into()) });
        file.set_prefixes(&prefixes).unwrap();
        file.write().unwrap();

        let raw = std::fs::read_to_string(tmp.path().join("cerbo.toml")).unwrap();
        assert_eq!(
            raw,
            format!(
                "id = \"{ID}\"\n\
                 \n\
                 [prefixes.ex]\n\
                 namespace = \"https://example.org/vocab#\"\n\
                 ontology = \"bbbbbbbb-0000-0000-0000-000000000137\"\n\
                 \n\
                 [prefixes.foaf]\n\
                 ontology = \"aaaaaaaa-0000-0000-0000-000000000137\"\n"
            )
        );
        let back = CerboToml::read(tmp.path()).unwrap().unwrap();
        assert_eq!(back.prefixes().unwrap(), prefixes);
        assert_eq!(back.id().unwrap().as_deref(), Some(ID));
    }

    #[test]
    fn keeps_unknown_keys_on_rewrite() {
        let tmp = with_file(&format!(
            "id = \"{ID}\"\nfuture = 137\n\n[later]\nsetting = \"kept\"\n\n[prefixes.ex]\nnamespace = \"https://a.example/#\"\n"
        ));
        let mut file = CerboToml::read(tmp.path()).unwrap().unwrap();
        let mut prefixes = file.prefixes().unwrap();
        prefixes.insert("zz".into(), entry("https://zz.example/#", None));
        file.set_prefixes(&prefixes).unwrap();
        file.write().unwrap();

        let back: toml::Table = std::fs::read_to_string(tmp.path().join("cerbo.toml")).unwrap().parse().unwrap();
        assert_eq!(back["future"].as_integer(), Some(137));
        assert_eq!(back["later"]["setting"].as_str(), Some("kept"));
        assert_eq!(back["id"].as_str(), Some(ID));
        assert_eq!(back["prefixes"]["ex"]["namespace"].as_str(), Some("https://a.example/#"));
        assert_eq!(back["prefixes"]["zz"]["namespace"].as_str(), Some("https://zz.example/#"));
    }

    #[test]
    fn write_is_atomic_and_leaves_no_temp_file() {
        let tmp = with_file(&format!("id = \"{ID}\"\n"));
        let file = CerboToml::read(tmp.path()).unwrap().unwrap();
        file.write().unwrap();
        let names: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["cerbo.toml".to_string()]);
    }

    #[test]
    fn invalid_toml_is_an_error_naming_the_file() {
        let tmp = with_file("id = [\n");
        let err = CerboToml::read(tmp.path()).unwrap_err();
        assert!(err.contains("cerbo.toml"), "{err}");
    }

    #[test]
    fn bad_id_is_an_error_naming_the_file() {
        let tmp = with_file("id = \"not-a-uuid\"\n");
        let err = CerboToml::read(tmp.path()).unwrap().unwrap().id().unwrap_err();
        assert!(err.contains("cerbo.toml") && err.contains("not a UUID"), "{err}");

        let tmp = with_file("id = 137\n");
        let err = CerboToml::read(tmp.path()).unwrap().unwrap().id().unwrap_err();
        assert!(err.contains("cerbo.toml"), "{err}");
    }

    #[test]
    fn missing_id_is_none_and_require_id_names_the_file() {
        let tmp = with_file("[prefixes]\n");
        let file = CerboToml::read(tmp.path()).unwrap().unwrap();
        assert_eq!(file.id().unwrap(), None);
        assert!(file.require_id().unwrap_err().contains("cerbo.toml"));
    }

    #[test]
    fn unknown_key_in_a_prefix_table_is_an_error_naming_the_file() {
        let tmp = with_file("[prefixes.ex]\nnamspace = \"https://example.org/#\"\n");
        let err = CerboToml::read(tmp.path()).unwrap().unwrap().prefixes().unwrap_err();
        assert!(err.contains("cerbo.toml") && err.contains("prefixes.ex"), "{err}");

        let tmp = with_file("prefixes = 137\n");
        let err = CerboToml::read(tmp.path()).unwrap().unwrap().prefixes().unwrap_err();
        assert!(err.contains("cerbo.toml"), "{err}");
    }
}
