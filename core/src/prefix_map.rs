//! The vault's prefix map: the `[prefixes.*]` tables of its `cerbo.toml`.
//!
//! Annotations such as `[Berlin]{schema:Place}` name their type with a prefix.
//! The map turns that prefix into a namespace IRI (and, optionally, the UUID of
//! the ontology object that documents it). Each vault has its own map; nothing
//! here reads the global config directory.
//!
//! ```toml
//! [prefixes.ex]
//! namespace = "https://example.org/vocab#"
//! ontology = "<uuid>"
//! ```

use crate::cerbo_toml::CerboToml;
use crate::VaultContext;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// File name of the file holding the prefix map, at the vault root.
pub const MAP_FILE: &str = crate::layout::CONFIG_FILE;

/// Well-known prefixes that resolve without any map entry. A vault entry for
/// the same prefix takes precedence.
pub const BUILTIN_PREFIXES: &[(&str, &str)] = &[
    ("schema", "https://schema.org/"),
    ("foaf", "http://xmlns.com/foaf/0.1/"),
    ("dcterms", "http://purl.org/dc/terms/"),
    ("skos", "http://www.w3.org/2004/02/skos/core#"),
    ("rdf", "http://www.w3.org/1999/02/22-rdf-syntax-ns#"),
    ("rdfs", "http://www.w3.org/2000/01/rdf-schema#"),
    ("owl", "http://www.w3.org/2002/07/owl#"),
    ("xsd", "http://www.w3.org/2001/XMLSchema#"),
];

/// The namespace of a built-in prefix.
pub fn builtin_namespace(prefix: &str) -> Option<&'static str> {
    BUILTIN_PREFIXES
        .iter()
        .find(|(p, _)| *p == prefix)
        .map(|(_, ns)| *ns)
}

/// One prefix in the map.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrefixEntry {
    /// Namespace IRI the prefix expands to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,
    /// UUID of the ontology object documenting the namespace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ontology: Option<String>,
}

/// A vault's prefix map.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrefixMap {
    #[serde(default)]
    pub prefixes: BTreeMap<String, PrefixEntry>,
}

impl PrefixMap {
    /// Parse a TOML document holding `[prefixes.*]` tables (the shape of
    /// `cerbo.toml`, and of the old `ontology-map.toml`). Other top-level keys
    /// are not part of the map and are ignored.
    pub fn from_toml(content: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Doc {
            #[serde(default)]
            prefixes: BTreeMap<String, PrefixEntry>,
        }
        let doc: Doc = toml::from_str(content).map_err(|e| format!("Failed to parse prefix map: {e}"))?;
        Ok(Self { prefixes: doc.prefixes })
    }

    /// Load the map of the vault at `root` from its `cerbo.toml`. A missing
    /// file is an empty map; a broken one is an error naming the file.
    pub fn load(root: &Path) -> Result<Self, String> {
        match CerboToml::read(root)? {
            Some(file) => Ok(Self { prefixes: file.prefixes()? }),
            None => Ok(Self::default()),
        }
    }

    /// Load the map of this vault.
    pub fn load_vault(vault_ctx: &VaultContext) -> Result<Self, String> {
        Self::load(&vault_ctx.vault_path)
    }

    /// The TOML document for this map alone.
    pub fn to_toml(&self) -> String {
        toml::to_string(self).expect("prefix map serialises")
    }

    /// Write the map into the `cerbo.toml` of the vault at `root`, keeping its
    /// id and every other key. The file must exist: a map is never written
    /// into a folder that is not a vault, which would make it look like one.
    pub fn save(&self, root: &Path) -> Result<(), String> {
        let mut file = CerboToml::read(root)?.ok_or_else(|| {
            format!("Not a Cerbo vault (no {}): {}", crate::layout::CONFIG_FILE, root.display())
        })?;
        file.set_prefixes(&self.prefixes)?;
        file.write()
    }

    /// Namespace IRI of `prefix`: the vault entry if it has one, otherwise the
    /// built-in table.
    pub fn namespace(&self, prefix: &str) -> Option<&str> {
        self.prefixes
            .get(prefix)
            .and_then(|e| e.namespace.as_deref())
            .or_else(|| builtin_namespace(prefix))
    }

    /// Full IRI of `prefix:local`, or `None` when the prefix is unknown.
    pub fn resolve(&self, prefix: &str, local: &str) -> Option<String> {
        if prefix.is_empty() {
            return None;
        }
        self.namespace(prefix).map(|ns| format!("{ns}{local}"))
    }

    /// Register `prefix` with a namespace and, optionally, its ontology object.
    pub fn register(&mut self, prefix: &str, namespace: &str, ontology: Option<&str>) {
        self.prefixes.insert(
            prefix.to_string(),
            PrefixEntry {
                namespace: Some(namespace.to_string()),
                ontology: ontology.map(str::to_string),
            },
        );
    }
}

/// Validate a prefix and namespace before registering them.
pub fn validate_registration(prefix: &str, namespace: &str) -> Result<(), String> {
    let prefix_ok = prefix
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
        && prefix
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.');
    if !prefix_ok || prefix.ends_with('.') {
        return Err(format!("Invalid prefix: {:?}", prefix));
    }
    oxrdf::NamedNode::new(namespace)
        .map_err(|e| format!("Invalid namespace IRI {:?}: {}", namespace, e))?;
    Ok(())
}

/// Add or replace one entry in the map of the vault at `root`, keeping the others.
pub fn register_prefix(
    root: &Path,
    prefix: &str,
    namespace: &str,
    ontology: Option<&str>,
) -> Result<(), String> {
    validate_registration(prefix, namespace)?;
    let mut map = PrefixMap::load(root)?;
    map.register(prefix, namespace, ontology);
    map.save(root)
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const ID: &str = "00000000-0000-4000-8000-000000000137";

    /// A bare folder that is a vault: `cerbo.toml` with only an id.
    fn bare_vault() -> TempDir {
        let tmp = TempDir::new().unwrap();
        std::fs::write(crate::layout::config_file(tmp.path()), format!("id = \"{ID}\"\n")).unwrap();
        tmp
    }

    fn vault_with_map(toml: &str) -> (TempDir, VaultContext) {
        let tmp = TempDir::new().unwrap();
        std::fs::write(crate::layout::config_file(tmp.path()), format!("id = \"{ID}\"\n{toml}")).unwrap();
        let ctx = VaultContext {
            vault_path: tmp.path().to_path_buf(),
            // Points elsewhere on purpose: resolution must never look here.
            global: crate::CerboContext {
                config_dir: tmp.path().join("global-config"),
                cache_dir: tmp.path().join("global-cache"),
            },
        };
        (tmp, ctx)
    }

    #[test]
    fn map_entry_resolves_to_its_namespace() {
        let (_tmp, ctx) = vault_with_map(
            "[prefixes.ex]\nnamespace = \"https://example.org/vocab#\"\nontology = \"aaaaaaaa-0000-0000-0000-000000000137\"\n",
        );
        let map = PrefixMap::load_vault(&ctx).unwrap();
        assert_eq!(map.resolve("ex", "Person").as_deref(), Some("https://example.org/vocab#Person"));
        assert_eq!(
            map.prefixes["ex"].ontology.as_deref(),
            Some("aaaaaaaa-0000-0000-0000-000000000137")
        );
    }

    #[test]
    fn builtin_prefixes_resolve_with_an_empty_map() {
        let (_tmp, ctx) = vault_with_map("");
        let map = PrefixMap::load_vault(&ctx).unwrap();
        assert_eq!(map.resolve("schema", "Place").as_deref(), Some("https://schema.org/Place"));
        assert_eq!(map.resolve("foaf", "Person").as_deref(), Some("http://xmlns.com/foaf/0.1/Person"));
        assert_eq!(map.resolve("skos", "Concept").as_deref(), Some("http://www.w3.org/2004/02/skos/core#Concept"));
        assert_eq!(map.resolve("zz", "Widget"), None);
        assert_eq!(map.resolve("", "Widget"), None);
    }

    #[test]
    fn missing_map_file_is_an_empty_map() {
        let tmp = TempDir::new().unwrap();
        let map = PrefixMap::load(tmp.path()).unwrap();
        assert!(map.prefixes.is_empty());
        assert_eq!(map.resolve("schema", "Place").as_deref(), Some("https://schema.org/Place"));
    }

    #[test]
    fn vault_entry_overrides_a_builtin_prefix() {
        let (_tmp, ctx) = vault_with_map("[prefixes.schema]\nnamespace = \"https://example.org/schema/\"\n");
        let map = PrefixMap::load_vault(&ctx).unwrap();
        assert_eq!(map.resolve("schema", "Place").as_deref(), Some("https://example.org/schema/Place"));
    }

    #[test]
    fn malformed_or_json_map_is_an_error() {
        let (_tmp, ctx) = vault_with_map(r#"{"prefixes":{}}"#);
        assert!(PrefixMap::load_vault(&ctx).unwrap_err().contains("cerbo.toml"));
        let (_tmp, ctx) = vault_with_map("[prefixes.ex]\nnamspace = \"https://example.org/#\"\n");
        let err = PrefixMap::load_vault(&ctx).unwrap_err();
        assert!(err.contains("cerbo.toml"), "unknown keys are typos, not data: {err}");
    }

    #[test]
    fn two_vaults_resolve_ex_with_their_own_maps() {
        let (_a, vault_a) = vault_with_map("[prefixes.ex]\nnamespace = \"https://a.example/#\"\n");
        let (_b, vault_b) = vault_with_map("[prefixes.ex]\nnamespace = \"https://b.example/#\"\n");
        assert_eq!(
            PrefixMap::load_vault(&vault_a).unwrap().resolve("ex", "Thing").as_deref(),
            Some("https://a.example/#Thing")
        );
        assert_eq!(
            PrefixMap::load_vault(&vault_b).unwrap().resolve("ex", "Thing").as_deref(),
            Some("https://b.example/#Thing")
        );
    }

    #[test]
    fn register_keeps_other_entries_and_writes_toml() {
        let (_tmp, ctx) = vault_with_map("[prefixes.foaf]\nontology = \"aaaaaaaa-0000-0000-0000-000000000137\"\n");
        register_prefix(
            &ctx.vault_path,
            "ex",
            "https://example.org/vocab#",
            Some("bbbbbbbb-0000-0000-0000-000000000137"),
        )
        .unwrap();

        let raw = std::fs::read_to_string(crate::layout::config_file(&ctx.vault_path)).unwrap();
        assert_eq!(
            raw,
            format!("id = \"{ID}\"\n\
             \n\
             [prefixes.ex]\n\
             namespace = \"https://example.org/vocab#\"\n\
             ontology = \"bbbbbbbb-0000-0000-0000-000000000137\"\n\
             \n\
             [prefixes.foaf]\n\
             ontology = \"aaaaaaaa-0000-0000-0000-000000000137\"\n")
        );
    }

    #[test]
    fn prefix_with_a_dot_round_trips() {
        let tmp = bare_vault();
        register_prefix(tmp.path(), "my.voc", "https://example.org/#", None).unwrap();
        let map = PrefixMap::load(tmp.path()).unwrap();
        assert_eq!(map.resolve("my.voc", "T").as_deref(), Some("https://example.org/#T"));
    }

    #[test]
    fn register_rejects_bad_prefix_or_namespace() {
        let tmp = bare_vault();
        assert!(register_prefix(tmp.path(), "", "https://example.org/#", None).is_err());
        assert!(register_prefix(tmp.path(), "e x", "https://example.org/#", None).is_err());
        assert!(register_prefix(tmp.path(), "ex", "not an iri", None).is_err());
        assert_eq!(std::fs::read_to_string(tmp.path().join(MAP_FILE)).unwrap(), format!("id = \"{ID}\"\n"));
    }

    #[test]
    fn register_keeps_the_vault_id_and_unknown_keys() {
        let (_tmp, ctx) = vault_with_map("later = \"kept\"\n");
        register_prefix(&ctx.vault_path, "ex", "https://example.org/#", None).unwrap();
        let file = CerboToml::read(&ctx.vault_path).unwrap().unwrap();
        assert_eq!(file.id().unwrap().as_deref(), Some(ID));
        let raw: toml::Table = std::fs::read_to_string(file.path()).unwrap().parse().unwrap();
        assert_eq!(raw["later"].as_str(), Some("kept"));
    }

    #[test]
    fn register_refuses_a_folder_that_is_not_a_vault() {
        let tmp = TempDir::new().unwrap();
        let err = register_prefix(tmp.path(), "ex", "https://example.org/#", None).unwrap_err();
        assert!(err.contains("cerbo.toml"), "{err}");
        assert!(!tmp.path().join(MAP_FILE).exists());
    }
}
