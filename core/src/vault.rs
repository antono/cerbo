use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use crate::config;
use crate::paths;
use crate::state;
use crate::CerboContext;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vault {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    #[serde(default)]
    pub is_auto: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultsFile {
    pub vaults: Vec<Vault>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultObject {
    pub uuid: String,
    pub title: String,
    pub object_type: String,
}

pub fn load_vaults(ctx: &CerboContext) -> Result<VaultsFile, String> {
    Ok(VaultsFile {
        vaults: config::load_config(ctx)?.vaults,
    })
}

pub fn save_vaults(ctx: &CerboContext, registry: &VaultsFile) -> Result<(), String> {
    let config = config::Config {
        vaults: registry.vaults.clone(),
    };
    config::save_config(ctx, &config)?;
    Ok(())
}

pub fn load_auto_vaults(ctx: &CerboContext) -> Result<VaultsFile, String> {
    let p = config::auto_config_path(ctx)?;
    if !p.exists() {
        return Ok(VaultsFile::default());
    }
    let raw = std::fs::read_to_string(&p).map_err(|e| format!("load_auto_vaults read: {e}"))?;
    toml::from_str(&raw).map_err(|e| format!("load_auto_vaults parse: {e}"))
}

pub fn save_auto_vaults(ctx: &CerboContext, registry: &VaultsFile) -> Result<(), String> {
    let p = config::auto_config_path(ctx)?;
    let raw = toml::to_string_pretty(registry).map_err(|e| format!("save_auto_vaults serialize: {e}"))?;
    crate::fsio::write_atomic_str(&p, &raw).map_err(|e| format!("save_auto_vaults write: {e}"))?;
    Ok(())
}

/// List all vaults (convenience wrapper around load_vaults)
pub fn list_all_vaults(ctx: &CerboContext) -> Result<Vec<Vault>, String> {
    Ok(load_vaults(ctx)?.vaults)
}

/// List all page UUIDs in a vault (scans vault_path/.cerbo/objects/)
pub fn list_pages_in_vault(_ctx: &CerboContext, vault_path: &Path) -> Result<Vec<String>, String> {
    let objects_dir = vault_path.join(".cerbo").join("objects");

    if !objects_dir.exists() {
        return Ok(Vec::new());
    }

    let mut page_uuids = Vec::new();

    let entries = std::fs::read_dir(&objects_dir)
        .map_err(|e| format!("list_pages_in_vault read_dir: {}", e))?;

    for entry in entries {
        let entry = entry.map_err(|e| format!("list_pages_in_vault entry: {}", e))?;
        let path = entry.path();

        if !path.is_dir() || crate::fsio::is_temp_name(&entry.file_name().to_string_lossy()) {
            continue;
        }

        // Check if it's a page object (has page.md)
        if path.join("page.md").exists() {
            page_uuids.push(entry.file_name().to_string_lossy().to_string());
        }
    }

    Ok(page_uuids)
}

/// List all objects in a vault with their UUID, title, and type
pub fn list_vault_objects(_ctx: &CerboContext, vault_path: &Path) -> Result<Vec<VaultObject>, String> {
    use crate::object::ObjectMeta;

    let objects_dir = vault_path.join(".cerbo").join("objects");

    if !objects_dir.exists() {
        return Ok(Vec::new());
    }

    let mut objects = Vec::new();

    let entries = std::fs::read_dir(&objects_dir)
        .map_err(|e| format!("list_vault_objects read_dir: {}", e))?;

    for entry in entries {
        let entry = entry.map_err(|e| format!("list_vault_objects entry: {}", e))?;
        let path = entry.path();
        let uuid = entry.file_name().to_string_lossy().to_string();

        if !path.is_dir() || crate::fsio::is_temp_name(&uuid) {
            continue;
        }
        let meta_path = path.join("meta.ttl");

        match ObjectMeta::read_from_file(&meta_path) {
            Ok(meta) => objects.push(VaultObject {
                uuid,
                title: meta.title,
                object_type: meta.object_type.as_str().to_string(),
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // An object with two object classes is neither; it is left out, but
            // never silently.
            Err(e) => eprintln!("Warning: skipping object {uuid}: {e}"),
        }
    }

    Ok(objects)
}

// ── Business Logic ────────────────────────────────────────────────────────────

/// The id a vault at `path` is registered under: the id stored in its
/// `.cerbo/vault.toml`, written first when missing. A folder already in a
/// registry keeps its registry id (and so its cache and UI state); anything
/// else gets a fresh one. A folder that is not a vault yet (no `.cerbo/`) gets
/// a fresh registry id and is left untouched.
///
/// Fails when the folder is already registered, or when its id is already
/// registered for another folder (a copy of that vault).
fn registration_id(ctx: &CerboContext, path: &Path) -> Result<String, String> {
    let manual = load_vaults(ctx)?.vaults;
    let auto = load_auto_vaults(ctx)?.vaults;
    let canon = std::fs::canonicalize(path).ok();
    let same_folder = |v: &Vault| canon.is_some() && std::fs::canonicalize(&v.path).ok() == canon;

    if let Some(v) = manual.iter().find(|v| same_folder(v)) {
        return Err(format!("{} is already registered as {:?} ({})", path.display(), v.name, v.id));
    }
    let known_id = auto.iter().find(|v| same_folder(v)).map(|v| v.id.clone());
    let fallback = || known_id.clone().unwrap_or_else(crate::vault_identity::new_id);
    let id = crate::vault_identity::ensure(path, fallback)?.unwrap_or_else(fallback);
    if let Some(v) = manual.iter().chain(&auto).find(|v| v.id == id && !same_folder(v)) {
        return Err(format!(
            "{} has the vault id {id} of {} ({:?}); it looks like a copy of that vault. \
             To register it as a separate vault, delete its .cerbo/{} first.",
            path.display(),
            v.path.display(),
            v.name,
            crate::vault_identity::FILE_NAME,
        ));
    }
    Ok(id)
}

/// Bring `vault.toml` and the registry entry in line: a vault without the file
/// gets its registry id written. When the file carries a different id that no
/// other entry uses, the registry follows the file. Returns whether `vault`
/// changed. Errors are reported, never fatal: listing must keep working.
fn reconcile_identity(vault: &mut Vault, taken: &std::collections::HashSet<String>) -> bool {
    let registry_id = vault.id.clone();
    match crate::vault_identity::ensure(&vault.path, || registry_id.clone()) {
        Ok(Some(id)) if id != vault.id => {
            if taken.contains(&id) {
                eprintln!(
                    "Warning: vault {} has id {id}, which another registered vault uses; keeping registry id {}",
                    vault.path.display(),
                    vault.id
                );
                false
            } else {
                vault.id = id;
                true
            }
        }
        Ok(_) => false,
        Err(e) => {
            eprintln!("Warning: vault {}: {e}", vault.path.display());
            false
        }
    }
}

pub fn vault_add(ctx: &CerboContext, name: String, path: String) -> Result<Vault, String> {
    let path_buf = PathBuf::from(&path);
    if !path_buf.exists() {
        return Err(format!("vault_add: path does not exist: {path}"));
    }
    let mut reg = load_vaults(ctx)?;
    let id = registration_id(ctx, &path_buf)?;
    let vault = Vault {
        id,
        name,
        path: path_buf,
        is_auto: false,
    };
    reg.vaults.push(vault.clone());
    save_vaults(ctx, &reg)?;
    let mut st = state::load_state(ctx)?;
    if st.active_vault_id.is_none() {
        st.active_vault_id = Some(vault.id.clone());
        state::save_state(ctx, &st)?;
    }
    Ok(vault)
}

pub fn vault_remove(ctx: &CerboContext, id: String) -> Result<(), String> {
    let mut manual = load_vaults(ctx)?;
    let before_manual = manual.vaults.len();
    manual.vaults.retain(|v| v.id != id);

    let mut auto_reg = load_auto_vaults(ctx)?;
    let before_auto = auto_reg.vaults.len();
    auto_reg.vaults.retain(|v| v.id != id);

    if manual.vaults.len() == before_manual && auto_reg.vaults.len() == before_auto {
        return Err(format!("vault_remove: vault not found: {id}"));
    }

    if manual.vaults.len() < before_manual {
        save_vaults(ctx, &manual)?;
    }
    if auto_reg.vaults.len() < before_auto {
        save_auto_vaults(ctx, &auto_reg)?;
    }

    let mut st = state::load_state(ctx)?;
    if st.active_vault_id.as_deref() == Some(&id) {
        st.active_vault_id = vault_list(ctx)
            .ok()
            .and_then(|f| f.vaults.into_iter().next())
            .map(|v| v.id);
        state::save_state(ctx, &st)?;
    }
    if let Ok(cache) = paths::cache_dir(ctx.cache_dir.clone(), &id) {
        let _ = std::fs::remove_dir_all(cache);
    }
    Ok(())
}

pub fn vault_list(ctx: &CerboContext) -> Result<VaultsFile, String> {
    let mut manual = load_vaults(ctx)?;
    for v in &mut manual.vaults {
        v.is_auto = false;
    }
    let mut auto_file = load_auto_vaults(ctx)?;

    // Each vault's own `.cerbo/vault.toml` is the source of its id.
    let mut taken: std::collections::HashSet<String> =
        manual.vaults.iter().chain(&auto_file.vaults).map(|v| v.id.clone()).collect();
    let mut reconcile = |vaults: &mut Vec<Vault>| {
        let mut changed = false;
        for v in vaults.iter_mut() {
            let old = v.id.clone();
            taken.remove(&old);
            changed |= reconcile_identity(v, &taken);
            taken.insert(v.id.clone());
        }
        changed
    };
    if reconcile(&mut manual.vaults) {
        save_vaults(ctx, &manual)?;
    }
    if reconcile(&mut auto_file.vaults) {
        save_auto_vaults(ctx, &auto_file)?;
    }

    let manual_paths: std::collections::HashSet<std::path::PathBuf> = manual
        .vaults
        .iter()
        .filter_map(|v| std::fs::canonicalize(&v.path).ok())
        .collect();

    for mut v in auto_file.vaults {
        v.is_auto = true;
        let canon = std::fs::canonicalize(&v.path).ok();
        if canon.is_none_or(|c| !manual_paths.contains(&c)) {
            manual.vaults.push(v);
        }
    }

    Ok(manual)
}

pub fn vault_set_active(ctx: &CerboContext, id: String) -> Result<(), String> {
    let reg = load_vaults(ctx)?;
    if !reg.vaults.iter().any(|v| v.id == id) {
        return Err(format!("vault_set_active: vault not found: {id}"));
    }
    save_vaults(ctx, &reg)?;
    let mut st = state::load_state(ctx)?;
    st.active_vault_id = Some(id);
    state::save_state(ctx, &st)
}

pub fn vault_update_last_page(
    ctx: &CerboContext,
    vault_id: String,
    uuid: Option<String>,
) -> Result<(), String> {
    let reg = load_vaults(ctx)?;
    let vault = reg
        .vaults
        .iter()
        .find(|v| v.id == vault_id)
        .ok_or_else(|| format!("vault_update_last_page: vault not found: {vault_id}"))?;
    let mut st = state::load_state(ctx)?;
    st.vault_states
        .entry(vault.id.clone())
        .or_default()
        .last_open_page = uuid;
    state::save_state(ctx, &st)
}

pub fn vault_relocate(ctx: &CerboContext, id: String, new_path: String) -> Result<(), String> {
    let path_buf = PathBuf::from(&new_path);
    if !path_buf.exists() {
        return Err(format!("vault_relocate: path does not exist: {new_path}"));
    }
    let mut reg = load_vaults(ctx)?;
    let vault = reg
        .vaults
        .iter_mut()
        .find(|v| v.id == id)
        .ok_or_else(|| format!("vault_relocate: vault not found: {id}"))?;
    vault.path = path_buf;
    save_vaults(ctx, &reg)
}

/// Helper used by the watcher and rename cascade: look up the filesystem path
/// for a vault by its ID.
pub fn get_vault_path(ctx: &CerboContext, vault_id: &str) -> Option<PathBuf> {
    vault_list(ctx)
        .ok()?
        .vaults
        .into_iter()
        .find(|v| v.id == vault_id)
        .map(|v| v.path)
}

pub fn vault_page_count(ctx: &CerboContext, vault_id: &str) -> Result<usize, String> {
    let root = vault_root(ctx, vault_id)?;
    let count = WalkDir::new(&root)
        .max_depth(1)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_dir())
        .filter(|e| e.path().join("page.md").exists())
        .count();
    Ok(count)
}

fn vault_root(ctx: &CerboContext, vault_id: &str) -> Result<PathBuf, String> {
    let reg = load_vaults(ctx)?;
    let vault = reg
        .vaults
        .iter()
        .find(|v| v.id == vault_id)
        .ok_or_else(|| format!("vault not found: {vault_id}"))?;
    Ok(vault.path.clone())
}

// ── Creating a vault ──────────────────────────────────────────────────────────

/// What [`vault_init`] did.
#[derive(Debug, Default)]
pub struct VaultInit {
    /// `false` when `.cerbo/` was already there and was left alone.
    pub created: bool,
    /// Each bundled ontology by name: its object UUID, or why it failed.
    pub bundled: Vec<(String, Result<String, String>)>,
}

/// The ontologies `cerbo init` bundles: (name, prefix, URL). Both prefixes are
/// built in, so the map entry only records which object documents them.
pub const BUNDLED_ONTOLOGIES: &[(&str, &str, &str)] = &[
    ("Schema.org", "schema", "https://schema.org/version/latest/schema.ttl"),
    ("FOAF", "foaf", "http://xmlns.com/foaf/spec/index.rdf"),
];

/// Initialise a vault in `root` as `cerbo init` does: `.cerbo/objects/`, an
/// empty v2 prefix map, the bundled ontologies (fetched over the network, so
/// optional; a failure is recorded, never fatal), and the vault's
/// `.gitignore` rules. An existing `.cerbo/` is left as it is.
///
/// `cache_dir` is the global cache; the semantic index never lives in a vault.
pub fn vault_init(cache_dir: &Path, root: &Path, bundle_ontologies: bool) -> Result<VaultInit, String> {
    let cerbo_dir = root.join(".cerbo");
    let mut init = VaultInit::default();
    if !cerbo_dir.exists() {
        std::fs::create_dir_all(cerbo_dir.join("objects"))
            .map_err(|e| format!("Failed to create objects dir: {}", e))?;
        crate::prefix_map::PrefixMap::default().save(&cerbo_dir)?;
        init.created = true;

        if bundle_ontologies {
            let local_ctx = CerboContext { config_dir: cerbo_dir.clone(), cache_dir: cache_dir.to_path_buf() };
            for (name, prefix, url) in BUNDLED_ONTOLOGIES {
                let namespace = crate::prefix_map::builtin_namespace(prefix).expect("bundled prefixes are built in");
                let result = crate::object::object_import_ontology(&local_ctx, url, Some((prefix, namespace)));
                init.bundled.push((name.to_string(), result));
            }
        }
    }
    crate::vault_identity::ensure(root, crate::vault_identity::new_id)?;
    ensure_gitignore(root)?;
    Ok(init)
}

/// Add the vault's ignore rules to `root/.gitignore`. Idempotent.
pub fn ensure_gitignore(root: &Path) -> Result<(), String> {
    let gitignore_path = root.join(".gitignore");
    let existing = std::fs::read_to_string(&gitignore_path).unwrap_or_default();

    let wanted: [(&str, &[&str]); 2] = [
        ("/cerbo/", &["/cerbo/", "cerbo/"]),
        ("/.cerbo/trash/", &["/.cerbo/trash/", ".cerbo/trash/", "/.cerbo/", ".cerbo/"]),
    ];

    let mut content = existing.clone();
    for (entry, aliases) in wanted {
        if content.lines().any(|l| aliases.contains(&l.trim())) {
            continue;
        }
        if !content.is_empty() && !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(entry);
        content.push('\n');
    }

    if content == existing {
        return Ok(());
    }
    crate::fsio::write_atomic_str(&gitignore_path, &content).map_err(|e| format!("Failed to write .gitignore: {}", e))
}

/// Refuse `path` as the home of a new vault when it holds anything but `.git`.
/// A missing folder is fine; it is created.
pub fn check_new_vault_dir(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    if !path.is_dir() {
        return Err(format!("Not a folder: {}", path.display()));
    }
    let entries = std::fs::read_dir(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    for entry in entries.flatten() {
        if entry.file_name() != ".git" {
            return Err(format!("Folder is not empty: {}", path.display()));
        }
    }
    Ok(())
}

/// Create a vault at `path` (empty or missing), initialise it with
/// [`vault_init`] and register it as `name`.
pub fn vault_create(
    ctx: &CerboContext,
    path: &Path,
    name: String,
    bundle_ontologies: bool,
) -> Result<(Vault, VaultInit), String> {
    check_new_vault_dir(path)?;
    std::fs::create_dir_all(path).map_err(|e| format!("Failed to create {}: {e}", path.display()))?;
    let root = path.canonicalize().map_err(|e| format!("Cannot resolve {}: {e}", path.display()))?;
    let init = vault_init(&ctx.cache_dir, &root, bundle_ontologies)?;
    let vault = vault_add(ctx, name, root.to_string_lossy().into_owned())?;
    Ok((vault, init))
}

// ── Unit tests ────────────────────────────────────────────────────────────────
#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use crate::state;
    use std::fs;
    use tempfile::TempDir;

    fn make_vaults_file(dir: &TempDir) -> VaultsFile {
        VaultsFile {
            vaults: vec![Vault {
                id: "a".into(),
                name: "Test".into(),
                path: dir.path().to_path_buf(),
                is_auto: false,
            }],
        }
    }

    #[test]
    fn round_trip_vaults_file() {
        let tmp = TempDir::new().unwrap();
        let p = tmp.path().join("vaults.toml");
        let reg = make_vaults_file(&tmp);
        let toml = toml::to_string_pretty(&config::Config { vaults: reg.vaults }).unwrap();
        fs::write(&p, &toml).unwrap();
        let loaded = load_vaults(&CerboContext {
            config_dir: tmp.path().to_path_buf(),
            cache_dir: tmp.path().to_path_buf(),
        })
        .unwrap();
        assert_eq!(loaded.vaults.len(), 1);
        assert_eq!(loaded.vaults[0].id, "a");
    }

    #[test]
    fn vault_set_active_persists_to_state() {
        let tmp = TempDir::new().unwrap();
        let vault_dir = tmp.path().join("vault");
        fs::create_dir_all(&vault_dir).unwrap();
        let ctx = CerboContext {
            config_dir: tmp.path().join("config"),
            cache_dir: tmp.path().join("cache"),
        };
        let vault =
            vault_add(&ctx, "Test".into(), vault_dir.to_string_lossy().to_string()).unwrap();

        vault_set_active(&ctx, vault.id.clone()).unwrap();

        let loaded = state::load_state(&ctx).unwrap();
        assert_eq!(loaded.active_vault_id.as_deref(), Some(vault.id.as_str()));
    }

    #[test]
    fn vault_update_last_page_persists_to_state() {
        let tmp = TempDir::new().unwrap();
        let vault_dir = tmp.path().join("vault");
        fs::create_dir_all(&vault_dir).unwrap();
        let ctx = CerboContext {
            config_dir: tmp.path().join("config"),
            cache_dir: tmp.path().join("cache"),
        };
        let vault =
            vault_add(&ctx, "Test".into(), vault_dir.to_string_lossy().to_string()).unwrap();

        vault_update_last_page(&ctx, vault.id.clone(), Some("page-slug".into())).unwrap();

        let loaded = state::load_state(&ctx).unwrap();
        assert_eq!(
            loaded
                .vault_states
                .get(&vault.id)
                .and_then(|s| s.last_open_page.as_deref()),
            Some("page-slug")
        );
    }

    #[test]
    fn vault_add_persists_active_vault_to_state() {
        let tmp = TempDir::new().unwrap();
        let vault_dir = tmp.path().join("vault");
        fs::create_dir_all(&vault_dir).unwrap();
        let ctx = CerboContext {
            config_dir: tmp.path().join("config"),
            cache_dir: tmp.path().join("cache"),
        };

        let vault =
            vault_add(&ctx, "Test".into(), vault_dir.to_string_lossy().to_string()).unwrap();

        let loaded = state::load_state(&ctx).unwrap();
        assert_eq!(loaded.active_vault_id.as_deref(), Some(vault.id.as_str()));
    }

    // ── vault_list / auto-registry tests ─────────────────────────────────────

    fn make_ctx(tmp: &TempDir) -> CerboContext {
        CerboContext {
            config_dir: tmp.path().join("config"),
            cache_dir: tmp.path().join("cache"),
        }
    }

    #[test]
    fn vault_list_merges_manual_and_auto() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let manual_dir = tmp.path().join("manual");
        let auto_dir = tmp.path().join("auto");
        fs::create_dir_all(&manual_dir).unwrap();
        fs::create_dir_all(&auto_dir).unwrap();

        vault_add(&ctx, "Manual".into(), manual_dir.to_string_lossy().to_string()).unwrap();

        let auto_file = VaultsFile {
            vaults: vec![Vault {
                id: "auto-id".into(),
                name: "Auto".into(),
                path: auto_dir.clone(),
                is_auto: false,
            }],
        };
        save_auto_vaults(&ctx, &auto_file).unwrap();

        let list = vault_list(&ctx).unwrap();
        assert_eq!(list.vaults.len(), 2);
        let manual_entry = list.vaults.iter().find(|v| v.name == "Manual").unwrap();
        let auto_entry = list.vaults.iter().find(|v| v.name == "Auto").unwrap();
        assert!(!manual_entry.is_auto);
        assert!(auto_entry.is_auto);
    }

    #[test]
    fn vault_list_deduplicates_same_path() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let shared_dir = tmp.path().join("shared");
        fs::create_dir_all(&shared_dir).unwrap();

        vault_add(&ctx, "Manual".into(), shared_dir.to_string_lossy().to_string()).unwrap();

        let auto_file = VaultsFile {
            vaults: vec![Vault {
                id: "auto-id".into(),
                name: "Auto".into(),
                path: shared_dir.clone(),
                is_auto: false,
            }],
        };
        save_auto_vaults(&ctx, &auto_file).unwrap();

        let list = vault_list(&ctx).unwrap();
        assert_eq!(list.vaults.len(), 1, "auto entry with duplicate path should be suppressed");
        assert!(!list.vaults[0].is_auto);
    }

    #[test]
    fn vault_list_no_auto_file_returns_only_manual() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let vault_dir = tmp.path().join("v");
        fs::create_dir_all(&vault_dir).unwrap();

        vault_add(&ctx, "Manual".into(), vault_dir.to_string_lossy().to_string()).unwrap();

        let list = vault_list(&ctx).unwrap();
        assert_eq!(list.vaults.len(), 1);
        assert!(!list.vaults[0].is_auto);
    }

    #[test]
    fn auto_vault_register_adds_entry() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let vault_dir = tmp.path().join("v");
        fs::create_dir_all(&vault_dir).unwrap();

        auto_vault_register(&ctx, &vault_dir).unwrap();

        let auto_reg = load_auto_vaults(&ctx).unwrap();
        assert_eq!(auto_reg.vaults.len(), 1);
        assert_eq!(auto_reg.vaults[0].name, "v");
    }

    #[test]
    fn auto_vault_register_is_idempotent() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let vault_dir = tmp.path().join("v");
        fs::create_dir_all(&vault_dir).unwrap();

        auto_vault_register(&ctx, &vault_dir).unwrap();
        auto_vault_register(&ctx, &vault_dir).unwrap();

        let auto_reg = load_auto_vaults(&ctx).unwrap();
        assert_eq!(auto_reg.vaults.len(), 1, "second call must not add duplicate");
    }

    #[test]
    fn auto_vault_register_skips_when_manually_registered() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let vault_dir = tmp.path().join("v");
        fs::create_dir_all(&vault_dir).unwrap();

        vault_add(&ctx, "Manual".into(), vault_dir.to_string_lossy().to_string()).unwrap();
        auto_vault_register(&ctx, &vault_dir).unwrap();

        let auto_reg = load_auto_vaults(&ctx).unwrap();
        assert_eq!(auto_reg.vaults.len(), 0, "should not auto-register an already manually registered path");
    }

    // ── Vault identity (`.cerbo/vault.toml`) ──────────────────────────────────

    use crate::vault_identity;

    const ID: &str = "00000000-0000-4000-8000-000000000137";

    /// A folder with `.cerbo/` and, when given, a `vault.toml` id.
    fn vault_folder(tmp: &TempDir, name: &str, id: Option<&str>) -> PathBuf {
        let dir = tmp.path().join(name);
        fs::create_dir_all(dir.join(".cerbo")).unwrap();
        if let Some(id) = id {
            vault_identity::write(&dir, id).unwrap();
        }
        dir
    }

    #[test]
    fn init_writes_a_vault_id_and_keeps_it() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v");
        fs::create_dir_all(&root).unwrap();
        vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        let id = vault_identity::read(&root).unwrap().expect("init writes vault.toml");
        vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        assert_eq!(vault_identity::read(&root).unwrap(), Some(id));
    }

    #[test]
    fn vault_add_uses_the_id_stored_in_the_vault() {
        let tmp = TempDir::new().unwrap();
        let dir = vault_folder(&tmp, "v", Some(ID));
        let vault = vault_add(&make_ctx(&tmp), "V".into(), dir.to_string_lossy().into()).unwrap();
        assert_eq!(vault.id, ID);
    }

    #[test]
    fn same_vault_gets_the_same_id_on_two_machines() {
        let tmp = TempDir::new().unwrap();
        let dir = vault_folder(&tmp, "v", Some(ID));
        let laptop = CerboContext { config_dir: tmp.path().join("laptop"), cache_dir: tmp.path().join("c1") };
        let phone = CerboContext { config_dir: tmp.path().join("phone"), cache_dir: tmp.path().join("c2") };
        assert_eq!(vault_add(&laptop, "V".into(), dir.to_string_lossy().into()).unwrap().id, ID);
        auto_vault_register(&phone, &dir).unwrap();
        assert_eq!(load_auto_vaults(&phone).unwrap().vaults[0].id, ID);
    }

    #[test]
    fn vault_add_writes_a_missing_vault_toml() {
        let tmp = TempDir::new().unwrap();
        let dir = vault_folder(&tmp, "v", None);
        let vault = vault_add(&make_ctx(&tmp), "V".into(), dir.to_string_lossy().into()).unwrap();
        assert_eq!(vault_identity::read(&dir).unwrap(), Some(vault.id));
    }

    #[test]
    fn listing_backfills_vault_toml_with_the_registry_id() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let dir = vault_folder(&tmp, "v", None);
        let registry = VaultsFile { vaults: vec![Vault { id: ID.into(), name: "V".into(), path: dir.clone(), is_auto: false }] };
        save_vaults(&ctx, &registry).unwrap();

        assert_eq!(vault_list(&ctx).unwrap().vaults[0].id, ID);
        assert_eq!(vault_identity::read(&dir).unwrap().as_deref(), Some(ID));
    }

    #[test]
    fn listing_makes_the_registry_follow_the_vault_file() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let dir = vault_folder(&tmp, "v", Some(ID));
        let stale = "00000000-0000-4000-8000-000000000001";
        let registry = VaultsFile { vaults: vec![Vault { id: stale.into(), name: "V".into(), path: dir, is_auto: false }] };
        save_vaults(&ctx, &registry).unwrap();

        assert_eq!(vault_list(&ctx).unwrap().vaults[0].id, ID);
        assert_eq!(load_vaults(&ctx).unwrap().vaults[0].id, ID, "the registry is saved");
    }

    #[test]
    fn a_copy_cannot_be_registered_next_to_its_original() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let original = vault_folder(&tmp, "original", Some(ID));
        let copy = vault_folder(&tmp, "copy", Some(ID));
        vault_add(&ctx, "Original".into(), original.to_string_lossy().into()).unwrap();

        let err = vault_add(&ctx, "Copy".into(), copy.to_string_lossy().into()).unwrap_err();
        assert!(err.contains("copy") && err.contains("original"), "{err}");
        assert!(auto_vault_register(&ctx, &copy).is_err());
        assert_eq!(load_vaults(&ctx).unwrap().vaults.len(), 1);
        assert!(load_auto_vaults(&ctx).unwrap().vaults.is_empty());
    }

    #[test]
    fn vault_add_refuses_a_folder_registered_by_hand_twice() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let dir = vault_folder(&tmp, "v", None);
        vault_add(&ctx, "V".into(), dir.to_string_lossy().into()).unwrap();
        assert!(vault_add(&ctx, "V again".into(), dir.to_string_lossy().into()).unwrap_err().contains("already registered"));
    }

    #[test]
    fn vault_add_of_an_auto_registered_folder_keeps_its_id() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let dir = vault_folder(&tmp, "v", None);
        auto_vault_register(&ctx, &dir).unwrap();
        let auto_id = load_auto_vaults(&ctx).unwrap().vaults[0].id.clone();
        assert_eq!(vault_add(&ctx, "V".into(), dir.to_string_lossy().into()).unwrap().id, auto_id);
    }
}

// ── Repository discovery ──────────────────────────────────────────────────────

/// Walk upward from `start` looking for a directory containing `.cerbo/`.
/// Stops at filesystem mount-point boundaries (Unix: different `st_dev`).
pub fn find_vault_root(start: &Path) -> Option<PathBuf> {
    let mut current = start.to_path_buf();

    loop {
        if current.join(".cerbo").is_dir() {
            return Some(current);
        }

        let parent = match current.parent() {
            Some(p) if p != current => p.to_path_buf(),
            _ => return None,
        };

        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let cur_dev = current.metadata().ok()?.dev();
            let par_dev = parent.metadata().ok()?.dev();
            if cur_dev != par_dev {
                return None;
            }
        }

        current = parent;
    }
}

// ── Auto-registration ─────────────────────────────────────────────────────────

/// Silently record a CWD-discovered vault in `vaults.auto.toml`.
/// Idempotent: no write if path already appears in either registry.
pub fn auto_vault_register(ctx: &CerboContext, root: &Path) -> Result<(), String> {
    let canon = std::fs::canonicalize(root)
        .map_err(|e| format!("auto_vault_register canonicalize: {e}"))?;

    let manual = load_vaults(ctx)?;
    if manual.vaults.iter().any(|v| std::fs::canonicalize(&v.path).ok().as_ref() == Some(&canon)) {
        return Ok(());
    }

    let mut auto_reg = load_auto_vaults(ctx)?;
    if auto_reg.vaults.iter().any(|v| std::fs::canonicalize(&v.path).ok().as_ref() == Some(&canon)) {
        return Ok(());
    }

    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "vault".to_string());

    let id = crate::vault_identity::ensure(root, crate::vault_identity::new_id)?
        .unwrap_or_else(crate::vault_identity::new_id);
    if let Some(v) = manual.vaults.iter().chain(&auto_reg.vaults).find(|v| v.id == id) {
        return Err(format!(
            "auto_vault_register: {} has the vault id {id} of {}; it looks like a copy of that vault",
            root.display(),
            v.path.display()
        ));
    }

    auto_reg.vaults.push(Vault {
        id,
        name,
        path: root.to_path_buf(),
        is_auto: false,
    });
    save_auto_vaults(ctx, &auto_reg)
}

/// Promote an auto-registered vault to the manual registry.
/// Moves the entry from `vaults.auto.toml` to `vaults.toml`.
pub fn auto_vault_approve(ctx: &CerboContext, id: &str) -> Result<Vault, String> {
    let mut auto_reg = load_auto_vaults(ctx)?;
    let pos = auto_reg
        .vaults
        .iter()
        .position(|v| v.id == id)
        .ok_or_else(|| format!("vault approve: not found in auto registry: {id}"))?;

    let vault = auto_reg.vaults[pos].clone();

    let mut manual = load_vaults(ctx)?;
    let canon = std::fs::canonicalize(&vault.path).ok();
    if manual
        .vaults
        .iter()
        .any(|v| std::fs::canonicalize(&v.path).ok() == canon)
    {
        return Err(format!(
            "vault approve: path already manually registered: {}",
            vault.path.display()
        ));
    }

    let mut approved = vault;
    approved.is_auto = false;
    manual.vaults.push(approved.clone());
    save_vaults(ctx, &manual)?;

    auto_reg.vaults.remove(pos);
    save_auto_vaults(ctx, &auto_reg)?;

    Ok(approved)
}

// ── CWD vault resolution ──────────────────────────────────────────────────────

/// Return the vault ID whose registered path canonicalizes to the same real
/// path as `root`.  Returns `None` when no registered vault matches.
pub fn vault_id_from_path(ctx: &CerboContext, root: &Path) -> Option<String> {
    let canon_root = std::fs::canonicalize(root).ok()?;
    let reg = vault_list(ctx).ok()?;
    reg.vaults.into_iter().find_map(|v| {
        let canon_v = std::fs::canonicalize(&v.path).ok()?;
        if canon_v == canon_root { Some(v.id) } else { None }
    })
}

// ── Virtual path validation ───────────────────────────────────────────────────

/// Error returned when a cerbo:virtualPath value is malformed.
#[derive(Debug, PartialEq)]
pub enum VirtualPathError {
    LeadingOrTrailingSlash,
    DotSegment,
    EmptySegment,
    NulByte,
}

impl std::fmt::Display for VirtualPathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LeadingOrTrailingSlash => write!(f, "leading or trailing slash"),
            Self::DotSegment => write!(f, "dot or dotdot segment"),
            Self::EmptySegment => write!(f, "empty segment (double slash)"),
            Self::NulByte => write!(f, "NUL byte"),
        }
    }
}

/// Validate a cerbo:virtualPath string.
/// Empty string (root) is valid. Otherwise: no leading/trailing '/', no '.' or
/// '..' segments, no empty segments, no NUL bytes.
pub fn validate_virtual_path(s: &str) -> Result<(), VirtualPathError> {
    if s.is_empty() {
        return Ok(());
    }
    if s.contains('\0') {
        return Err(VirtualPathError::NulByte);
    }
    if s.starts_with('/') || s.ends_with('/') {
        return Err(VirtualPathError::LeadingOrTrailingSlash);
    }
    for segment in s.split('/') {
        if segment.is_empty() {
            return Err(VirtualPathError::EmptySegment);
        }
        if segment == "." || segment == ".." {
            return Err(VirtualPathError::DotSegment);
        }
    }
    Ok(())
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod path_tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_validate_empty_is_valid() {
        assert!(validate_virtual_path("").is_ok());
    }

    #[test]
    fn test_validate_simple_paths() {
        assert!(validate_virtual_path("notes").is_ok());
        assert!(validate_virtual_path("notes/rust").is_ok());
    }

    #[test]
    fn test_validate_leading_slash() {
        assert_eq!(validate_virtual_path("/notes"), Err(VirtualPathError::LeadingOrTrailingSlash));
    }

    #[test]
    fn test_validate_trailing_slash() {
        assert_eq!(validate_virtual_path("notes/"), Err(VirtualPathError::LeadingOrTrailingSlash));
    }

    #[test]
    fn test_validate_dot_segment() {
        assert_eq!(validate_virtual_path("notes/./rust"), Err(VirtualPathError::DotSegment));
        assert_eq!(validate_virtual_path("notes/../rust"), Err(VirtualPathError::DotSegment));
    }

    #[test]
    fn test_validate_double_slash() {
        assert_eq!(validate_virtual_path("notes//rust"), Err(VirtualPathError::EmptySegment));
    }

    #[test]
    fn test_validate_nul_byte() {
        assert_eq!(validate_virtual_path("notes/\0rust"), Err(VirtualPathError::NulByte));
    }

    #[test]
    fn test_find_vault_root_at_start() {
        let temp = TempDir::new().unwrap();
        std::fs::create_dir_all(temp.path().join(".cerbo")).unwrap();
        assert_eq!(find_vault_root(temp.path()), Some(temp.path().to_path_buf()));
    }

    #[test]
    fn test_find_vault_root_in_ancestor() {
        let temp = TempDir::new().unwrap();
        std::fs::create_dir_all(temp.path().join(".cerbo")).unwrap();
        let child = temp.path().join("a").join("b");
        std::fs::create_dir_all(&child).unwrap();
        assert_eq!(find_vault_root(&child), Some(temp.path().to_path_buf()));
    }

    #[test]
    fn test_find_vault_root_not_found() {
        let temp = TempDir::new().unwrap();
        assert!(find_vault_root(temp.path()).is_none());
    }

    fn make_ctx_with_vault(config_dir: &std::path::Path, vault_path: &std::path::Path) -> CerboContext {
        use crate::config::Config;
        let ctx = CerboContext {
            config_dir: config_dir.to_path_buf(),
            cache_dir: config_dir.to_path_buf(),
        };
        let cfg = Config {
            vaults: vec![crate::vault::Vault {
                id: "test-id".into(),
                name: "Test".into(),
                path: vault_path.to_path_buf(),
                is_auto: false,
            }],
        };
        let toml = toml::to_string_pretty(&cfg).unwrap();
        std::fs::create_dir_all(config_dir).unwrap();
        std::fs::write(config_dir.join("vaults.toml"), toml).unwrap();
        ctx
    }

    #[test]
    fn vault_id_from_path_match() {
        let tmp = TempDir::new().unwrap();
        let vault_dir = tmp.path().join("vault");
        std::fs::create_dir_all(&vault_dir).unwrap();
        let ctx = make_ctx_with_vault(&tmp.path().join("cfg"), &vault_dir);
        assert_eq!(vault_id_from_path(&ctx, &vault_dir), Some("test-id".into()));
    }

    #[test]
    fn vault_id_from_path_no_match() {
        let tmp = TempDir::new().unwrap();
        let vault_dir = tmp.path().join("vault");
        std::fs::create_dir_all(&vault_dir).unwrap();
        let ctx = make_ctx_with_vault(&tmp.path().join("cfg"), &vault_dir);
        let other = tmp.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        assert_eq!(vault_id_from_path(&ctx, &other), None);
    }

    #[test]
    fn vault_id_from_path_via_symlink() {
        let tmp = TempDir::new().unwrap();
        let vault_dir = tmp.path().join("real_vault");
        std::fs::create_dir_all(&vault_dir).unwrap();
        let link = tmp.path().join("link_vault");
        std::os::unix::fs::symlink(&vault_dir, &link).unwrap();
        let ctx = make_ctx_with_vault(&tmp.path().join("cfg"), &vault_dir);
        // accessing through symlink should still resolve to the same vault
        assert_eq!(vault_id_from_path(&ctx, &link), Some("test-id".into()));
    }
}
