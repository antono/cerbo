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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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
    /// Absolute path of the stored file of an Attachment object, so the
    /// desktop never builds vault paths itself; `None` for other objects.
    /// `None` too for an attachment that is [not
    /// downloaded](Self::not_downloaded): its file holds only the LFS pointer.
    #[serde(default)]
    pub file: Option<String>,
    /// An Attachment of a git-backed vault whose bytes were never downloaded
    /// from the LFS server (spec `vault-git-lfs` "Missing attachment
    /// content"): the page shows it as not downloaded, never the pointer.
    #[serde(default)]
    pub not_downloaded: bool,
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

/// List all page UUIDs in a vault (scans vault_path/vault/)
pub fn list_pages_in_vault(_ctx: &CerboContext, vault_path: &Path) -> Result<Vec<String>, String> {
    let objects_dir = crate::layout::objects_dir(vault_path);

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

    let objects_dir = crate::layout::objects_dir(vault_path);

    if !objects_dir.exists() {
        return Ok(Vec::new());
    }

    let mut objects = Vec::new();
    // Asked once, at the first attachment: only a git-backed vault has
    // attachments that hold an LFS pointer instead of their bytes.
    let mut git_backed: Option<bool> = None;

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
            Ok(meta) => {
                // A renamed attachment keeps its file, so the file is looked up, not named after the title.
                let mut file = (meta.object_type == crate::object::ObjectType::Attachment).then(|| {
                    crate::object::attachment_file_in(&path, &meta.title)
                        .unwrap_or_else(|| path.join(crate::object::attachment_file_name(&meta.title)))
                });
                let not_downloaded = match &file {
                    Some(f) => {
                        *git_backed.get_or_insert_with(|| crate::git::is_git_backed(vault_path))
                            && crate::git::lfs::is_not_downloaded(f)
                    }
                    None => false,
                };
                if not_downloaded {
                    file = None;
                }
                objects.push(VaultObject {
                    uuid,
                    title: meta.title,
                    object_type: meta.object_type.as_str().to_string(),
                    file: file.map(|f| f.to_string_lossy().into_owned()),
                    not_downloaded,
                })
            }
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
/// `cerbo.toml`, written first when missing. A folder already in a
/// registry keeps its registry id (and so its cache and UI state); anything
/// else gets a fresh one. A folder that is not a vault yet (no `vault/`) gets
/// a fresh registry id and is left untouched.
///
/// Fails when the folder is already registered, or when its id is already
/// registered for another folder (a copy of that vault).
fn registration_id(ctx: &CerboContext, path: &Path) -> Result<String, String> {
    // An old-layout vault is never registered: only `cerbo migrate` touches it.
    if crate::layout::detect(path) == crate::layout::Layout::Old {
        return Err(crate::layout::needs_migration_message(path));
    }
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
             To register it as a separate vault, give it a new id first: replace `id` in its {} with a fresh UUID (for example from `uuidgen`).",
            path.display(),
            v.path.display(),
            v.name,
            crate::vault_identity::FILE_NAME,
        ));
    }
    Ok(id)
}

/// Bring `cerbo.toml` and the registry entry in line: a vault without the file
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
    crate::vault_folder::require(&path_buf, Some(&name))?;
    let id = registration_id(ctx, &path_buf)?;
    let vault = register_with_id(ctx, name, path_buf, id)?;
    // A vault whose README block is not written yet gets it now, headed by
    // its registry name (design D3), not by its folder name later. A clone
    // ([`register_with_id`] alone) is left as checked out.
    crate::guide::name_new_readme(&vault.path, &vault.name);
    Ok(vault)
}

/// The registered vault (manual or auto) with id `id`, if any.
pub fn registered_with_id(ctx: &CerboContext, id: &str) -> Result<Option<Vault>, String> {
    let manual = load_vaults(ctx)?.vaults;
    let auto = load_auto_vaults(ctx)?.vaults;
    Ok(manual.into_iter().chain(auto).find(|v| v.id == id))
}

/// Register the folder `path` under `id` as it is, with no check of its
/// layout: for a vault just cloned (spec `vault-git`, "Add a vault by
/// cloning"), whose id was read from its own files and checked against the
/// registry by the caller. An old-layout clone is registered this way too, so
/// the desktop app can offer its migration. Becomes the active vault when
/// there is none.
pub(crate) fn register_with_id(ctx: &CerboContext, name: String, path: PathBuf, id: String) -> Result<Vault, String> {
    let before = load_vaults(ctx)?;
    let mut reg = before.clone();
    let vault = Vault { id, name, path, is_auto: false };
    reg.vaults.push(vault.clone());
    save_vaults(ctx, &reg)?;
    // Make the vault the active one when none is; when that fails, take the
    // entry out again, so an error leaves the registry as it was.
    let activate = || -> Result<(), String> {
        state::update(ctx, |st| {
            let activate = st.active_vault_id.is_none();
            if activate {
                st.active_vault_id = Some(vault.id.clone());
            }
            Ok(((), activate))
        })
    };
    if let Err(e) = activate() {
        return Err(match save_vaults(ctx, &before) {
            Ok(()) => e,
            Err(undo) => format!("{e}; the vault list could not be restored either: {undo}"),
        });
    }
    Ok(vault)
}

/// The registry name of the vault at `root`: the entry with the id in its
/// `cerbo.toml`, else the entry for its folder. `None` when it is not
/// registered (the README heading then falls back to the folder name).
pub fn registered_name(ctx: &CerboContext, root: &Path) -> Option<String> {
    let by_id = crate::vault_identity::read(root)
        .ok()
        .flatten()
        .and_then(|id| registered_with_id(ctx, &id).ok().flatten());
    let by_folder = || {
        let canon = std::fs::canonicalize(root).ok()?;
        vault_list(ctx).ok()?.vaults.into_iter().find(|v| std::fs::canonicalize(&v.path).ok().as_ref() == Some(&canon))
    };
    by_id.or_else(by_folder).map(|v| v.name)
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

    state::update(ctx, |st| {
        let was_active = st.active_vault_id.as_deref() == Some(&id);
        if was_active {
            st.active_vault_id = vault_list(ctx)
                .ok()
                .and_then(|f| f.vaults.into_iter().next())
                .map(|v| v.id);
        }
        Ok(((), was_active))
    })?;
    if let Ok(cache) = paths::cache_dir(ctx.cache_dir.clone(), &id) {
        let _ = std::fs::remove_dir_all(cache);
    }
    Ok(())
}

/// Whether the folder of a registered vault is gone (deleted, or a
/// scratch folder cleaned up). Such an entry can only be removed.
pub fn is_missing(vault: &Vault) -> bool {
    !vault.path.is_dir()
}

/// The registered vaults (manual and auto) whose folder is gone.
pub fn missing_vaults(ctx: &CerboContext) -> Result<Vec<Vault>, String> {
    Ok(vault_list(ctx)?.vaults.into_iter().filter(is_missing).collect())
}

/// Remove every registered vault whose folder is gone, as [`vault_remove`]
/// does for one, and return them. No file is touched: there is none.
pub fn vault_remove_missing(ctx: &CerboContext) -> Result<Vec<Vault>, String> {
    let missing = missing_vaults(ctx)?;
    for v in &missing {
        vault_remove(ctx, v.id.clone())?;
    }
    Ok(missing)
}

pub fn vault_list(ctx: &CerboContext) -> Result<VaultsFile, String> {
    let mut manual = load_vaults(ctx)?;
    for v in &mut manual.vaults {
        v.is_auto = false;
    }
    let mut auto_file = load_auto_vaults(ctx)?;

    // Each vault's own `cerbo.toml` is the source of its id.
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
    state::update(ctx, |st| {
        st.active_vault_id = Some(id);
        Ok(((), true))
    })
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
    state::update(ctx, |st| {
        st.vault_states.entry(vault.id.clone()).or_default().last_open_page = uuid;
        Ok(((), true))
    })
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

/// Set the registry name of the vault `id` (manual or auto entry).
pub fn set_vault_name(ctx: &CerboContext, id: &str, name: &str) -> Result<(), String> {
    let mut manual = load_vaults(ctx)?;
    if let Some(v) = manual.vaults.iter_mut().find(|v| v.id == id) {
        v.name = name.to_string();
        return save_vaults(ctx, &manual);
    }
    let mut auto = load_auto_vaults(ctx)?;
    if let Some(v) = auto.vaults.iter_mut().find(|v| v.id == id) {
        v.name = name.to_string();
        return save_auto_vaults(ctx, &auto);
    }
    Err(format!("no registered vault has the id {id}"))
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

/// How many pages the registered vault `vault_id` holds (registered by hand
/// or automatically): the objects under `vault/` that have a `page.md`,
/// without the agent's memories, which are not pages.
pub fn vault_page_count(ctx: &CerboContext, vault_id: &str) -> Result<usize, String> {
    let root = get_vault_path(ctx, vault_id).ok_or_else(|| format!("vault not found: {vault_id}"))?;
    let count = WalkDir::new(crate::layout::objects_dir(&root))
        .min_depth(1)
        .max_depth(1)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_dir())
        .filter(|e| e.path().join(crate::layout::PAGE_FILE).exists())
        .filter(|e| {
            crate::object::ObjectMeta::read_from_file(&e.path().join("meta.ttl"))
                .map(|m| m.object_type != crate::object::ObjectType::Memory)
                .unwrap_or(true)
        })
        .count();
    Ok(count)
}

// ── Creating a vault ──────────────────────────────────────────────────────────

/// What [`vault_init`] did.
#[derive(Debug, Default)]
pub struct VaultInit {
    /// `true` only when the folder had neither `cerbo.toml` nor `vault/`, so
    /// a new vault was made (and the bundled ontologies were imported).
    pub created: bool,
    /// Each bundled ontology by name: its object UUID, or why it failed.
    pub bundled: Vec<(String, Result<String, String>)>,
    /// One message per guide file (`README.md`, `AGENTS.md`) whose Cerbo
    /// block could not be written, say because its markers are broken.
    pub guide_warnings: Vec<String>,
}

/// The ontologies `cerbo init` bundles: (name, prefix, URL). Both prefixes are
/// built in, so the map entry only records which object documents them.
pub const BUNDLED_ONTOLOGIES: &[(&str, &str, &str)] = &[
    ("Schema.org", "schema", "https://schema.org/version/latest/schemaorg-current-https.ttl"),
    ("FOAF", "foaf", "http://xmlns.com/foaf/spec/index.rdf"),
];

/// Initialise a vault in `root` as `cerbo init` does: `cerbo.toml` with a
/// fresh id and an empty prefix map, `vault/` and `trash/`, the bundled
/// ontologies (fetched over the network, so optional; a failure is recorded,
/// never fatal), the vault's `.gitignore` rule, and the Cerbo blocks of
/// `README.md` and `AGENTS.md` (a file with broken markers is left alone and
/// reported in [`VaultInit::guide_warnings`]). An existing vault is left
/// as it is; a folder with the old `.cerbo/` layout is refused untouched.
///
/// `cache_dir` is the global cache; the semantic index never lives in a vault.
pub fn vault_init(cache_dir: &Path, root: &Path, bundle_ontologies: bool) -> Result<VaultInit, String> {
    vault_init_with(cache_dir, root, bundle_ontologies, None, None)
}

/// [`vault_init`] for a vault Cerbo names and places itself: `name` (its
/// registry name) heads the README block when first written, instead of the
/// folder name (design D3), and `id` is the id a new `cerbo.toml` gets
/// instead of a fresh one (the folder in storage is already named by it).
pub(crate) fn vault_init_with(
    cache_dir: &Path,
    root: &Path,
    bundle_ontologies: bool,
    name: Option<&str>,
    id: Option<&str>,
) -> Result<VaultInit, String> {
    use crate::layout;
    if layout::detect(root) == layout::Layout::Old {
        return Err(layout::needs_migration_message(root));
    }
    let mut init = VaultInit::default();
    // An existing `cerbo.toml` is checked before anything is written, so a
    // broken one fails with the folder unchanged; a good one is never touched.
    let had_config = layout::config_file(root).exists();
    if had_config {
        crate::vault_identity::read(root)?;
    } else if let Some(not_fetched) = layout::not_fetched_message(root) {
        // An unfetched submodule's folder is the outer project's working
        // tree: a new vault there would mix its data into that project.
        return Err(not_fetched);
    }
    let had_objects = layout::objects_dir(root).exists();
    if !had_config {
        std::fs::create_dir_all(root).map_err(|e| format!("Failed to create {}: {e}", root.display()))?;
        let mut file = crate::cerbo_toml::CerboToml::new(root);
        file.set_id(&id.map_or_else(crate::vault_identity::new_id, str::to_string))?;
        file.set_prefixes(&Default::default())?;
        file.write()?;
    }
    if !had_objects {
        // Git does not keep an empty folder, so a cloned vault can arrive
        // without `vault/`: recreate it, but bundle nothing into a vault
        // that already has its `cerbo.toml` (that would rewrite its prefixes).
        std::fs::create_dir_all(layout::objects_dir(root))
            .map_err(|e| format!("Failed to create objects dir: {}", e))?;
    }
    if !had_config && !had_objects {
        init.created = true;

        if bundle_ontologies {
            // Each bundled page refreshes the README: its block must be
            // headed by the registry name from the first write on (design
            // D3), not by the folder name, which in storage is the id.
            if let Some(name) = name {
                crate::guide::name_new_readme(root, name);
            }
            let local_ctx = CerboContext { config_dir: root.to_path_buf(), cache_dir: cache_dir.to_path_buf() };
            for (name, prefix, url) in BUNDLED_ONTOLOGIES {
                let namespace = crate::prefix_map::builtin_namespace(prefix).expect("bundled prefixes are built in");
                let result = crate::object::object_import_ontology(&local_ctx, url, Some((prefix, namespace)), Some(name));
                init.bundled.push((name.to_string(), result));
            }
        }
    }
    std::fs::create_dir_all(layout::trash_dir(root)).map_err(|e| format!("Failed to create trash dir: {}", e))?;
    crate::vault_identity::ensure(root, crate::vault_identity::new_id)?;
    ensure_gitignore(root)?;
    init.guide_warnings = crate::guide::refresh_named(root, name);
    Ok(init)
}

/// Add the vault's ignore rules to `root/.gitignore`. Idempotent.
pub fn ensure_gitignore(root: &Path) -> Result<(), String> {
    let gitignore_path = crate::layout::gitignore_file(root);
    // Only a missing file counts as empty: an unreadable one is an error, never
    // replaced and so lost. The file is handled as bytes, since git does not
    // require UTF-8 and the user's lines are kept exactly as they are.
    let existing = match std::fs::read(&gitignore_path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("Failed to read {}: {e}", gitignore_path.display())),
    };

    // Only the local symlink tree; `trash/` is vault data and is committed.
    let wanted: [(&str, &[&str], &str); 1] =
        [("/cerbo/", &["/cerbo/", "cerbo/"], "# Cerbo symlink tree (regenerate with: cerbo symlink)")];

    let mut content = existing.clone();
    for (entry, aliases, comment) in wanted {
        if content.split(|b| *b == b'\n').any(|l| aliases.iter().any(|a| l.trim_ascii() == a.as_bytes())) {
            continue;
        }
        if !content.is_empty() {
            // Appending to the user's own file: a section of its own, with a
            // comment saying what it is. Nothing before it is touched.
            if !content.ends_with(b"\n") {
                content.push(b'\n');
            }
            content.push(b'\n');
            content.extend_from_slice(comment.as_bytes());
            content.push(b'\n');
        }
        content.extend_from_slice(entry.as_bytes());
        content.push(b'\n');
    }

    if content == existing {
        return Ok(());
    }
    crate::fsio::write_atomic(&gitignore_path, &content).map_err(|e| format!("Failed to write .gitignore: {}", e))
}

/// `cerbo init NAME` (spec `vault-init`, "Init Command"): a new vault in
/// `<dir>/<slug>.cerbo/`, initialised as [`vault_init`] does, with `name` as
/// its README heading. It is not registered here: the first command run in
/// it auto-registers it. A folder that exists and holds anything but `.git`
/// is refused, writing nothing; a failure removes the folder it made.
pub fn vault_init_named(
    cache_dir: &Path,
    dir: &Path,
    name: &str,
    bundle_ontologies: bool,
) -> Result<(PathBuf, VaultInit), String> {
    let root = dir.join(crate::vault_folder::folder_name(name)?);
    check_new_vault_dir(&root)?;
    let made = !root.exists();
    std::fs::create_dir_all(&root).map_err(|e| format!("Failed to create {}: {e}", root.display()))?;
    match vault_init_with(cache_dir, &root, bundle_ontologies, Some(name), None) {
        Ok(init) => Ok((root, init)),
        Err(e) => {
            if made {
                let _ = std::fs::remove_dir_all(&root);
            }
            Err(e)
        }
    }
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
/// [`vault_init`] and register it as `name`, which also heads its README.
pub fn vault_create(
    ctx: &CerboContext,
    path: &Path,
    name: String,
    bundle_ontologies: bool,
) -> Result<(Vault, VaultInit), String> {
    check_new_vault_dir(path)?;
    if !crate::vault_folder::has_suffix(path) {
        return Err(format!(
            "the vault folder {} must end in {}, for example {}",
            path.display(),
            crate::vault_folder::SUFFIX,
            crate::vault_folder::suggested_path(path, Some(&name))?.display()
        ));
    }
    std::fs::create_dir_all(path).map_err(|e| format!("Failed to create {}: {e}", path.display()))?;
    let root = path.canonicalize().map_err(|e| format!("Cannot resolve {}: {e}", path.display()))?;
    let init = vault_init_with(&ctx.cache_dir, &root, bundle_ontologies, Some(&name), None)?;
    let vault = vault_add(ctx, name, root.to_string_lossy().into_owned())?;
    Ok((vault, init))
}

/// `cerbo vault create NAME [--path PATH]` (spec `vault-storage`, "Create a
/// vault in storage"): a flat-layout vault with a new id, in `PATH` when given
/// (missing or empty, ending in `.cerbo`; see [`vault_create`]), else in
/// `<storage>/<slug>.cerbo/` (the first free one),
/// registered as `name`. A failure in storage removes the new folder again.
pub fn vault_create_named(
    ctx: &CerboContext,
    name: String,
    path: Option<&Path>,
    bundle_ontologies: bool,
) -> Result<(Vault, VaultInit), String> {
    if let Some(path) = path {
        return vault_create(ctx, path, name, bundle_ontologies);
    }
    let storage = crate::storage::storage_dir(ctx)?;
    let id = crate::vault_identity::new_id();
    let root = crate::storage::vault_dir(&storage, &name)?;
    // `create_dir`, not `create_dir_all`: a folder that appeared meanwhile
    // would be someone's data.
    std::fs::create_dir(&root).map_err(|e| format!("Failed to create {}: {e}", root.display()))?;
    let made = (|| {
        let root = root.canonicalize().map_err(|e| format!("Cannot resolve {}: {e}", root.display()))?;
        let init = vault_init_with(&ctx.cache_dir, &root, bundle_ontologies, Some(&name), Some(&id))?;
        // Registration rolls itself back on failure, so removing the folder
        // below never leaves a registry entry pointing at nothing.
        let vault = register_with_id(ctx, name, root, id.clone())?;
        Ok((vault, init))
    })();
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&root);
    }
    made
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

    /// `cerbo info` counts the pages under `vault/`, not folders at the root.
    #[test]
    fn page_count_counts_pages_under_vault_dir() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v.cerbo");
        crate::layout::make_test_vault(&root);
        let vault_ctx = CerboContext { config_dir: root.clone(), cache_dir: tmp.path().join("cache") };
        crate::page::page_create(&vault_ctx, "One".to_string()).unwrap();
        crate::page::page_create(&vault_ctx, "Two".to_string()).unwrap();
        // An object without a `page.md` (a database, an attachment) is no page.
        fs::create_dir_all(crate::layout::objects_dir(&root).join("not-a-page")).unwrap();

        let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
        let vault = vault_add(&ctx, "V".into(), root.to_string_lossy().to_string()).unwrap();
        assert_eq!(vault_page_count(&ctx, &vault.id).unwrap(), 2);
    }

    /// The object list carries each attachment's file path from `vault/`, so
    /// the desktop never builds it.
    #[test]
    fn list_vault_objects_gives_attachment_files_under_vault_dir() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v.cerbo");
        crate::layout::make_test_vault(&root);
        let ctx = CerboContext { config_dir: root.clone(), cache_dir: tmp.path().join("cache") };
        let page = crate::page::page_create(&ctx, "Notes".to_string()).unwrap();
        let photo = crate::object::attachment_add_bytes(&ctx, "photo.png", b"137").unwrap();
        let odd = crate::object::attachment_add_bytes(&ctx, "meta.ttl", b"137").unwrap();

        let objects = list_vault_objects(&ctx, &root).unwrap();
        let file_of = |uuid: &str| objects.iter().find(|o| o.uuid == uuid).unwrap().file.clone();
        let expect = |uuid: &str, name: &str| Some(root.join("vault").join(uuid).join(name).to_string_lossy().into_owned());
        assert_eq!(file_of(&photo), expect(&photo, "photo.png"));
        assert_eq!(file_of(&odd), expect(&odd, "attachment-meta.ttl"));
        assert_eq!(file_of(&page), None);
        assert_eq!(fs::read(file_of(&photo).unwrap()).unwrap(), b"137");

        // A renamed attachment still lists the file it was stored under.
        crate::object::object_rename(&ctx, &photo, "Berlin map").unwrap();
        let renamed = list_vault_objects(&ctx, &root).unwrap();
        let renamed_file = renamed.iter().find(|o| o.uuid == photo).unwrap().file.clone();
        assert_eq!(renamed_file, expect(&photo, "photo.png"));

        let json = serde_json::to_value(&objects[0]).unwrap();
        assert!(json.get("file").is_some(), "{json}");
    }

    /// A folder inside a temp root counts as temporary, also through a
    /// symlinked root; a folder beside it does not.
    #[cfg(unix)]
    #[test]
    fn a_folder_in_a_temp_root_is_temporary() {
        let tmp = TempDir::new().unwrap();
        let temp = tmp.path().join("temp");
        let vault = temp.join("agent-session").join("v");
        let home = tmp.path().join("home").join("v");
        fs::create_dir_all(&vault).unwrap();
        fs::create_dir_all(&home).unwrap();
        std::os::unix::fs::symlink(&temp, tmp.path().join("temp-link")).unwrap();

        assert!(is_in_temp(&vault, &[temp.clone()]));
        assert!(is_in_temp(&vault, &[tmp.path().join("temp-link")]));
        assert!(!is_in_temp(&home, &[temp]));
        assert!(temp_roots().contains(&PathBuf::from("/tmp")));
    }

    /// A vault whose folder is gone is listed as missing and removed with the
    /// others like it; one whose folder is there stays.
    #[test]
    fn remove_missing_drops_only_vaults_without_a_folder() {
        let tmp = TempDir::new().unwrap();
        let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
        let here = tmp.path().join("here.cerbo");
        crate::layout::make_test_vault(&here);
        let id_here = crate::vault_identity::read(&here).unwrap().unwrap();
        let gone = |id: &str, name: &str| Vault {
            id: id.into(),
            name: name.into(),
            path: tmp.path().join(name),
            is_auto: false,
        };
        let mut kept = gone(&id_here, "here");
        kept.path = here.clone();
        save_vaults(&ctx, &VaultsFile { vaults: vec![kept, gone("00000000-0000-4000-8000-000000000237", "deleted")] })
            .unwrap();
        save_auto_vaults(&ctx, &VaultsFile { vaults: vec![gone("00000000-0000-4000-8000-000000000238", "scratch")] })
            .unwrap();
        state::update(&ctx, |st| {
            st.active_vault_id = Some("00000000-0000-4000-8000-000000000237".into());
            Ok(((), true))
        })
        .unwrap();

        let names = |v: Vec<Vault>| v.into_iter().map(|v| v.name).collect::<Vec<_>>();
        assert_eq!(names(missing_vaults(&ctx).unwrap()), ["deleted", "scratch"]);
        assert_eq!(names(vault_remove_missing(&ctx).unwrap()), ["deleted", "scratch"]);
        assert_eq!(names(vault_list(&ctx).unwrap().vaults), ["here"]);
        assert!(here.join("cerbo.toml").is_file(), "files are left alone");
        // The removed active vault hands over to the one left.
        assert_eq!(state::load_state(&ctx).unwrap().active_vault_id, Some(id_here));
        assert!(vault_remove_missing(&ctx).unwrap().is_empty());
    }

    #[test]
    fn vault_set_active_persists_to_state() {
        let tmp = TempDir::new().unwrap();
        let vault_dir = tmp.path().join("vault.cerbo");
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
        let vault_dir = tmp.path().join("vault.cerbo");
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
        let vault_dir = tmp.path().join("vault.cerbo");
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
        let manual_dir = tmp.path().join("manual.cerbo");
        let auto_dir = tmp.path().join("auto.cerbo");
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
        let shared_dir = tmp.path().join("shared.cerbo");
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
        let vault_dir = tmp.path().join("v.cerbo");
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
        let vault_dir = tmp.path().join("v.cerbo");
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
        let vault_dir = tmp.path().join("v.cerbo");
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
        let vault_dir = tmp.path().join("v.cerbo");
        fs::create_dir_all(&vault_dir).unwrap();

        vault_add(&ctx, "Manual".into(), vault_dir.to_string_lossy().to_string()).unwrap();
        auto_vault_register(&ctx, &vault_dir).unwrap();

        let auto_reg = load_auto_vaults(&ctx).unwrap();
        assert_eq!(auto_reg.vaults.len(), 0, "should not auto-register an already manually registered path");
    }

    // ── Vault identity (`cerbo.toml`) ─────────────────────────────────────────

    use crate::vault_identity;

    const ID: &str = "00000000-0000-4000-8000-000000000137";

    /// A folder with `vault/` and, when given, a `cerbo.toml` id.
    fn vault_folder(tmp: &TempDir, name: &str, id: Option<&str>) -> PathBuf {
        let dir = tmp.path().join(format!("{name}.cerbo"));
        fs::create_dir_all(crate::layout::objects_dir(&dir)).unwrap();
        if let Some(id) = id {
            vault_identity::write(&dir, id).unwrap();
        }
        dir
    }

    #[test]
    fn init_writes_the_flat_layout() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v.cerbo");
        vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        assert!(crate::layout::config_file(&root).is_file());
        assert!(crate::layout::objects_dir(&root).is_dir());
        assert!(crate::layout::trash_dir(&root).is_dir());
        assert!(!root.join(".cerbo").exists());
        let file = crate::cerbo_toml::CerboToml::read(&root).unwrap().unwrap();
        assert!(file.id().unwrap().is_some());
        assert!(file.prefixes().unwrap().is_empty());
        let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
        assert_eq!(gitignore, "/cerbo/\n");
    }

    #[test]
    fn init_keeps_existing_prefixes() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v.cerbo");
        vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        crate::prefix_map::register_prefix(&root, "ex", "https://example.org/#", None).unwrap();
        vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        let map = crate::prefix_map::PrefixMap::load(&root).unwrap();
        assert_eq!(map.resolve("ex", "T").as_deref(), Some("https://example.org/#T"));
    }

    #[test]
    fn init_refuses_the_old_layout_and_changes_nothing() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v.cerbo");
        fs::create_dir_all(crate::layout::old::objects_dir(&root)).unwrap();
        fs::write(crate::layout::old::vault_file(&root), format!("id = \"{ID}\"\n")).unwrap();
        let err = vault_init(&tmp.path().join("cache"), &root, false).unwrap_err();
        assert!(err.contains("cerbo migrate"), "{err}");
        let mut entries: Vec<_> = fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name()).collect();
        entries.sort();
        assert_eq!(entries, [std::ffi::OsString::from(".cerbo")]);
    }

    #[test]
    fn init_writes_a_vault_id_and_keeps_it() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v.cerbo");
        fs::create_dir_all(&root).unwrap();
        vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        let id = vault_identity::read(&root).unwrap().expect("init writes cerbo.toml");
        vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        assert_eq!(vault_identity::read(&root).unwrap(), Some(id));
    }

    #[test]
    fn init_leaves_an_existing_cerbo_toml_byte_for_byte() {
        let tmp = TempDir::new().unwrap();
        let root = vault_folder(&tmp, "v", None);
        let text = format!("id = \"{ID}\"\nfuture = 137\n\n[prefixes.ex]\nnamespace = \"https://example.org/#\"\n");
        fs::write(crate::layout::config_file(&root), &text).unwrap();
        vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        assert_eq!(fs::read_to_string(crate::layout::config_file(&root)).unwrap(), text);
    }

    #[test]
    fn init_on_a_broken_cerbo_toml_is_an_error_naming_it() {
        let tmp = TempDir::new().unwrap();
        let root = vault_folder(&tmp, "v", None);
        fs::write(crate::layout::config_file(&root), "id = [\n").unwrap();
        let err = vault_init(&tmp.path().join("cache"), &root, false).unwrap_err();
        assert!(err.contains("cerbo.toml"), "{err}");
        fs::write(crate::layout::config_file(&root), "[prefixes]\n").unwrap();
        let err = vault_init(&tmp.path().join("cache"), &root, false).unwrap_err();
        assert!(err.contains("cerbo.toml") && err.contains("no id"), "{err}");
    }

    #[test]
    fn init_without_vault_dir_leaves_an_existing_cerbo_toml_byte_for_byte() {
        // A cloned vault: git keeps no empty `vault/`, and the file has its own
        // `[prefixes.schema]` that bundling would overwrite.
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v.cerbo");
        fs::create_dir_all(&root).unwrap();
        let text = format!("id = \"{ID}\"\n\n[prefixes.schema]\nnamespace = \"https://example.org/schema#\"\n");
        fs::write(crate::layout::config_file(&root), &text).unwrap();
        let init = vault_init(&tmp.path().join("cache"), &root, true).unwrap();
        assert!(!init.created);
        assert!(init.bundled.is_empty(), "nothing bundled into an existing vault");
        assert!(crate::layout::objects_dir(&root).is_dir());
        assert_eq!(fs::read_to_string(crate::layout::config_file(&root)).unwrap(), text);
    }

    #[test]
    fn init_on_a_broken_cerbo_toml_without_vault_dir_creates_nothing() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v.cerbo");
        fs::create_dir_all(&root).unwrap();
        fs::write(crate::layout::config_file(&root), "id = [\n").unwrap();
        let err = vault_init(&tmp.path().join("cache"), &root, true).unwrap_err();
        assert!(err.contains("cerbo.toml"), "{err}");
        let entries: Vec<_> = fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(entries, [std::ffi::OsString::from("cerbo.toml")]);
    }

    #[test]
    fn init_keeps_a_non_utf8_gitignore_and_appends_to_it() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v.cerbo");
        fs::create_dir_all(&root).unwrap();
        let bytes: &[u8] = b"target/\n\xff\xfe-latin1\n";
        fs::write(root.join(".gitignore"), bytes).unwrap();
        vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        let mut want = bytes.to_vec();
        want.extend_from_slice(b"\n# Cerbo symlink tree (regenerate with: cerbo symlink)\n/cerbo/\n");
        assert_eq!(fs::read(root.join(".gitignore")).unwrap(), want);
    }

    #[cfg(unix)]
    #[test]
    fn init_refuses_an_unreadable_gitignore_and_keeps_it() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v.cerbo");
        fs::create_dir_all(&root).unwrap();
        let path = root.join(".gitignore");
        fs::write(&path, "target/\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&path).is_ok() {
            return; // running as root: nothing is unreadable
        }
        let err = vault_init(&tmp.path().join("cache"), &root, false).unwrap_err();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(err.contains(".gitignore"), "{err}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "target/\n");
    }

    #[test]
    fn init_appends_a_commented_section_to_an_existing_gitignore() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v.cerbo");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(".gitignore"), "target/\n*.log").unwrap();
        vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
        assert_eq!(gitignore, "target/\n*.log\n\n# Cerbo symlink tree (regenerate with: cerbo symlink)\n/cerbo/\n");
        assert!(!gitignore.contains("trash"), "trash/ is vault data: {gitignore}");
        // A second run finds the entry and leaves the file alone.
        vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        assert_eq!(fs::read_to_string(root.join(".gitignore")).unwrap(), gitignore);
    }

    #[test]
    fn init_leaves_a_gitignore_with_the_entry_alone() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v.cerbo");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(".gitignore"), "/cerbo/\nnode_modules/\n").unwrap();
        vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        assert_eq!(fs::read_to_string(root.join(".gitignore")).unwrap(), "/cerbo/\nnode_modules/\n");
    }

    #[test]
    fn init_leaves_a_legacy_index_json_untouched() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v.cerbo");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("index.json"), "{\"legacy\": 137}").unwrap();
        vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        assert_eq!(fs::read_to_string(root.join("index.json")).unwrap(), "{\"legacy\": 137}");
    }

    /// A folder with the old `.cerbo/` layout and no `cerbo.toml`.
    fn old_vault_folder(tmp: &TempDir, name: &str) -> PathBuf {
        let dir = tmp.path().join(format!("{name}.cerbo"));
        fs::create_dir_all(crate::layout::old::objects_dir(&dir)).unwrap();
        fs::write(crate::layout::old::vault_file(&dir), format!("id = \"{ID}\"\n")).unwrap();
        dir
    }

    #[test]
    fn vault_add_refuses_the_old_layout_and_changes_nothing() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let dir = old_vault_folder(&tmp, "old");
        let err = vault_add(&ctx, "Old".into(), dir.to_string_lossy().into()).unwrap_err();
        assert!(err.contains("cerbo migrate"), "{err}");
        assert!(load_vaults(&ctx).unwrap().vaults.is_empty());
        assert!(!crate::layout::config_file(&dir).exists(), "the old vault must not get a cerbo.toml");
    }

    #[test]
    fn auto_registration_refuses_the_old_layout() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let dir = old_vault_folder(&tmp, "old");
        let err = auto_vault_register(&ctx, &dir).unwrap_err();
        assert!(err.contains("cerbo migrate"), "{err}");
        assert!(load_auto_vaults(&ctx).unwrap().vaults.is_empty());
        assert!(!crate::layout::config_file(&dir).exists());
    }

    #[test]
    fn listing_leaves_a_registered_old_layout_vault_alone() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let dir = old_vault_folder(&tmp, "old");
        let registry = VaultsFile { vaults: vec![Vault { id: ID.into(), name: "Old".into(), path: dir.clone(), is_auto: false }] };
        save_vaults(&ctx, &registry).unwrap();
        assert_eq!(vault_list(&ctx).unwrap().vaults[0].id, ID);
        assert!(!crate::layout::config_file(&dir).exists(), "only `cerbo migrate` writes cerbo.toml here");
    }

    #[test]
    fn a_copy_is_refused_naming_both_folders_and_leaves_both_alone() {
        let tmp = TempDir::new().unwrap();
        let ctx = make_ctx(&tmp);
        let original = vault_folder(&tmp, "original", Some(ID));
        let copy = vault_folder(&tmp, "copy", Some(ID));
        vault_add(&ctx, "Original".into(), original.to_string_lossy().into()).unwrap();
        let before = fs::read_to_string(crate::paths::config_dir(ctx.config_dir.clone()).unwrap().join("vaults.toml")).unwrap();

        let err = auto_vault_register(&ctx, &copy).unwrap_err();
        assert!(err.contains(&*copy.to_string_lossy()) && err.contains(&*original.to_string_lossy()), "{err}");
        let err = vault_add(&ctx, "Copy".into(), copy.to_string_lossy().into()).unwrap_err();
        assert!(err.contains(&*copy.to_string_lossy()) && err.contains(&*original.to_string_lossy()), "{err}");

        assert_eq!(fs::read_to_string(crate::paths::config_dir(ctx.config_dir.clone()).unwrap().join("vaults.toml")).unwrap(), before);
        assert!(!crate::config::auto_config_path(&ctx).unwrap().exists());
        assert_eq!(vault_identity::read(&copy).unwrap().as_deref(), Some(ID));

        // Following the advice in the error: a fresh id makes it a vault of its own.
        vault_identity::write(&copy, &vault_identity::new_id()).unwrap();
        assert_ne!(vault_add(&ctx, "Copy".into(), copy.to_string_lossy().into()).unwrap().id, ID);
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

/// Walk upward from `start` to the first folder that is a vault or has the old
/// `.cerbo/` layout, with which of the two it is. An old-layout folder stops the
/// walk (design D3) so the caller can point to `cerbo migrate` instead of
/// falling through to some other vault.
/// Stops at filesystem mount-point boundaries (Unix: different `st_dev`).
pub fn find_vault_root(start: &Path) -> Option<(PathBuf, crate::layout::Layout)> {
    let mut current = start.to_path_buf();

    loop {
        match crate::layout::detect(&current) {
            crate::layout::Layout::None => {}
            found => return Some((current, found)),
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

/// The system's temporary folders: `/tmp`, `/var/tmp` and `$TMPDIR`.
pub fn temp_roots() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from("/tmp"), PathBuf::from("/var/tmp"), std::env::temp_dir()];
    roots.dedup();
    roots
}

/// Whether `path` lies inside one of `roots` (both compared canonically,
/// so `/tmp` behind a symlink still counts). A vault there is a scratch
/// folder (a test, an agent session) that is soon gone: commands run in it
/// use it, but it is never auto-registered.
pub fn is_in_temp(path: &Path, roots: &[PathBuf]) -> bool {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    roots.iter().any(|root| {
        let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.clone());
        path.starts_with(&root)
    })
}

/// Silently record a CWD-discovered vault in `vaults.auto.toml`.
/// Idempotent: no write if path already appears in either registry.
/// A folder with the old `.cerbo/` layout is refused with a pointer to
/// `cerbo migrate`, and a copy of a registered vault (same id) is refused
/// naming both folders; neither changes a registry.
pub fn auto_vault_register(ctx: &CerboContext, root: &Path) -> Result<(), String> {
    if crate::layout::detect(root) == crate::layout::Layout::Old {
        return Err(crate::layout::needs_migration_message(root));
    }
    crate::vault_folder::require(root, None)?;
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

    // The folder name without `.cerbo` (a submodule's folder as it is).
    let name = crate::vault_folder::stem(root)
        .map(str::to_string)
        .or_else(|| root.file_name().map(|n| n.to_string_lossy().into_owned()))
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
        crate::layout::make_test_vault(temp.path());
        assert_eq!(find_vault_root(temp.path()), Some((temp.path().to_path_buf(), crate::layout::Layout::Flat)));
    }

    #[test]
    fn test_find_vault_root_in_ancestor() {
        let temp = TempDir::new().unwrap();
        crate::layout::make_test_vault(temp.path());
        let child = temp.path().join("a").join("b");
        std::fs::create_dir_all(&child).unwrap();
        assert_eq!(find_vault_root(&child), Some((temp.path().to_path_buf(), crate::layout::Layout::Flat)));
    }

    #[test]
    fn test_find_vault_root_stops_at_an_old_layout() {
        let temp = TempDir::new().unwrap();
        // A flat vault outside must not be found past an old one inside.
        crate::layout::make_test_vault(temp.path());
        let old = temp.path().join("old");
        std::fs::create_dir_all(crate::layout::old::objects_dir(&old)).unwrap();
        let child = old.join("a");
        std::fs::create_dir_all(&child).unwrap();
        assert_eq!(find_vault_root(&child), Some((old, crate::layout::Layout::Old)));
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
        let vault_dir = tmp.path().join("vault.cerbo");
        std::fs::create_dir_all(&vault_dir).unwrap();
        let ctx = make_ctx_with_vault(&tmp.path().join("cfg"), &vault_dir);
        assert_eq!(vault_id_from_path(&ctx, &vault_dir), Some("test-id".into()));
    }

    #[test]
    fn vault_id_from_path_no_match() {
        let tmp = TempDir::new().unwrap();
        let vault_dir = tmp.path().join("vault.cerbo");
        std::fs::create_dir_all(&vault_dir).unwrap();
        let ctx = make_ctx_with_vault(&tmp.path().join("cfg"), &vault_dir);
        let other = tmp.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        assert_eq!(vault_id_from_path(&ctx, &other), None);
    }

    #[test]
    fn vault_id_from_path_via_symlink() {
        let tmp = TempDir::new().unwrap();
        let vault_dir = tmp.path().join("real_vault.cerbo");
        std::fs::create_dir_all(&vault_dir).unwrap();
        let link = tmp.path().join("link_vault");
        std::os::unix::fs::symlink(&vault_dir, &link).unwrap();
        let ctx = make_ctx_with_vault(&tmp.path().join("cfg"), &vault_dir);
        // accessing through symlink should still resolve to the same vault
        assert_eq!(vault_id_from_path(&ctx, &link), Some("test-id".into()));
    }
}

/// `vault create` in the vault storage (spec `vault-storage`).
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod storage_tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    /// A config folder whose `storage.toml` points at a temp storage, so no
    /// test touches the real data folder.
    fn env() -> (TempDir, CerboContext, PathBuf) {
        let tmp = TempDir::new().unwrap();
        let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
        let storage = tmp.path().join("storage");
        fs::create_dir_all(&ctx.config_dir).unwrap();
        fs::write(
            crate::storage::settings_path(&ctx.config_dir),
            format!("vaults_dir = {:?}\n", storage.display().to_string()),
        )
        .unwrap();
        (tmp, ctx, storage)
    }

    fn readme(root: &Path) -> String {
        fs::read_to_string(root.join(crate::layout::README_FILE)).unwrap()
    }

    /// Scenarios "Initialize new vault" and "Folder exists" (spec `vault-init`).
    #[test]
    fn init_named_creates_a_slug_folder_and_refuses_a_full_one() {
        let tmp = TempDir::new().unwrap();
        let (root, init) = vault_init_named(&tmp.path().join("cache"), tmp.path(), "My Notes", false).unwrap();
        assert!(init.created);
        assert_eq!(root, tmp.path().join("my-notes.cerbo"));
        assert!(crate::vault_identity::read(&root).unwrap().is_some());
        assert!(readme(&root).contains("\n# My Notes\n"));
        let err = vault_init_named(&tmp.path().join("cache"), tmp.path(), "My Notes", false).unwrap_err();
        assert!(err.contains("not empty") && err.contains("my-notes.cerbo"), "{err}");
        assert!(vault_init_named(&tmp.path().join("cache"), tmp.path(), "???", false).is_err());
        assert!(!tmp.path().join(".cerbo").exists());
    }

    #[test]
    fn create_puts_a_flat_vault_in_storage_named_by_its_slug() {
        // Scenario "Create": `cerbo vault create Braindump`.
        let (_tmp, ctx, storage) = env();
        let (vault, init) = vault_create_named(&ctx, "Braindump".into(), None, false).unwrap();
        assert!(init.created);
        let root = storage.canonicalize().unwrap().join("braindump.cerbo");
        assert_eq!(vault.path, root);
        assert_eq!(crate::vault_identity::read(&root).unwrap().as_deref(), Some(vault.id.as_str()));
        assert!(crate::layout::is_vault(&root));
        assert!(crate::layout::trash_dir(&root).is_dir());
        let listed = vault_list(&ctx).unwrap().vaults;
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].id.as_str(), listed[0].name.as_str()), (vault.id.as_str(), "Braindump"));
        let readme = readme(&root);
        assert!(readme.contains("\n# Braindump\n"), "{readme}");
        assert!(!readme.contains(&vault.id), "{readme}");
        // The first vault becomes the active one.
        assert_eq!(crate::state::load_state(&ctx).unwrap().active_vault_id.as_deref(), Some(vault.id.as_str()));
    }

    #[test]
    fn two_vaults_with_one_name_get_two_folders() {
        // Scenario "Two vaults with one name".
        let (_tmp, ctx, storage) = env();
        let (a, _) = vault_create_named(&ctx, "Notes".into(), None, false).unwrap();
        let (b, _) = vault_create_named(&ctx, "Notes".into(), None, false).unwrap();
        assert_ne!(a.id, b.id);
        let storage = storage.canonicalize().unwrap();
        assert_eq!(a.path, storage.join("notes.cerbo"));
        assert_eq!(b.path, storage.join("notes-2.cerbo"));
        let names: Vec<_> = vault_list(&ctx).unwrap().vaults.into_iter().map(|v| v.name).collect();
        assert_eq!(names, ["Notes", "Notes"]);
    }

    #[test]
    fn create_with_a_path_uses_it_and_the_name_heads_the_readme() {
        let (tmp, ctx, storage) = env();
        let path = tmp.path().join("elsewhere").join("my-folder.cerbo");
        let (vault, _) = vault_create_named(&ctx, "Braindump".into(), Some(&path), false).unwrap();
        assert_eq!(vault.path, path.canonicalize().unwrap());
        assert!(readme(&path).contains("\n# Braindump\n"));
        assert!(!storage.exists(), "the storage is not touched");
        // A folder that is not empty is refused.
        let full = tmp.path().join("full");
        fs::create_dir_all(&full).unwrap();
        fs::write(full.join("x"), "137").unwrap();
        assert!(vault_create_named(&ctx, "X".into(), Some(&full), false).is_err());
    }

    #[test]
    fn a_failed_create_leaves_no_folder_in_storage() {
        let (_tmp, ctx, storage) = env();
        // A registry that does not parse makes registration fail.
        fs::write(ctx.config_dir.join("vaults.toml"), "vaults = [broken").unwrap();
        assert!(vault_create_named(&ctx, "Broken".into(), None, false).is_err());
        assert_eq!(fs::read_dir(&storage).unwrap().count(), 0);
    }

    #[test]
    fn a_failed_activation_leaves_storage_and_registry_unchanged() {
        let (_tmp, ctx, storage) = env();
        // The registry is written, then the active vault cannot be set.
        fs::create_dir_all(&ctx.cache_dir).unwrap();
        fs::write(ctx.cache_dir.join("state.toml"), "active_vault_id = [").unwrap();
        assert!(vault_create_named(&ctx, "X".into(), None, false).is_err());
        assert_eq!(fs::read_dir(&storage).unwrap().count(), 0);
        assert!(vault_list(&ctx).unwrap().vaults.is_empty());
    }

    #[test]
    fn a_registered_vault_without_a_readme_block_is_headed_by_its_registry_name() {
        // `cerbo vault add Braindump folder` on a flat vault with no README
        // block, then a page: the heading is the registry name (design D3).
        let (tmp, ctx, _storage) = env();
        let root = tmp.path().join("folder.cerbo");
        crate::layout::make_test_vault(&root);
        let _ = fs::remove_file(root.join(crate::layout::README_FILE));
        vault_add(&ctx, "Braindump".into(), root.to_string_lossy().into_owned()).unwrap();
        let page_ctx = CerboContext { config_dir: root.clone(), cache_dir: ctx.cache_dir.clone() };
        crate::page::page_create(&page_ctx, "Idea".to_string()).unwrap();
        let text = readme(&root);
        assert!(text.contains("\n# Braindump\n"), "{text}");
        assert!(text.contains("Idea"), "{text}");
        assert_eq!(registered_name(&ctx, &root).as_deref(), Some("Braindump"));
    }

    #[test]
    fn registering_keeps_an_existing_readme_heading() {
        let (tmp, ctx, _storage) = env();
        let root = tmp.path().join("folder.cerbo");
        vault_init(&ctx.cache_dir, &root, false).unwrap();
        vault_add(&ctx, "Braindump".into(), root.to_string_lossy().into_owned()).unwrap();
        assert!(readme(&root).contains("\n# folder\n"));
    }

    #[test]
    fn a_broken_storage_toml_fails_create_naming_it() {
        let (_tmp, ctx, _storage) = env();
        fs::write(crate::storage::settings_path(&ctx.config_dir), "vaults_dir = [").unwrap();
        let err = vault_create_named(&ctx, "X".into(), None, false).unwrap_err();
        assert!(err.contains("storage.toml"), "{err}");
        assert!(vault_list(&ctx).unwrap().vaults.is_empty());
    }

    #[test]
    fn init_in_a_user_folder_keeps_the_folder_name() {
        // `cerbo init` in a folder of the user's choice (design D3).
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("Garden");
        vault_init(&tmp.path().join("cache"), &root, false).unwrap();
        assert!(readme(&root).contains("\n# Garden\n"));
    }
}
