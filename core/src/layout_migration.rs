//! `cerbo migrate`: move a vault from the old layout (everything under
//! `.cerbo/`) to the flat layout of [`crate::layout`] (design D5 of
//! `flatten-vault-layout`, spec `vault-layout-migration`).
//!
//! ```text
//! .cerbo/vault.toml + ontology-map.toml  ──►  cerbo.toml (id + [prefixes.*])
//! .cerbo/objects/<uuid>/                 ──►  vault/<uuid>/
//! .cerbo/trash/<entry>/                  ──►  trash/<entry>/
//! .cerbo/tree.toml                       ──►  vault/<default view uuid>/
//! .cerbo/import-staging/                 ──►  .cerbo-import-staging/
//! ```
//!
//! The migration is resumable. Before anything moves, the target paths are
//! checked and `.cerbo/migrate.toml` records the state (`started`,
//! `objects-moved`, `done`) and the vault id. Each object moves with one
//! `rename(2)`; on a rerun an object already in `vault/` and gone from
//! `.cerbo/objects/` counts as moved, and one in both places is an error,
//! never a merge. `cerbo.toml` is written last but one, atomically, and the
//! last step removes `.cerbo/`. While `.cerbo/migrate.toml` exists the folder
//! is detected as old ([`crate::layout::detect`]), so nothing opens a half
//! migrated vault. Object files are never rewritten: ids and bytes are kept.
//!
//! The sidebar layout becomes the "All notes" default view object (design D5
//! of `tree-layout-as-view`): its uuid comes from the vault id, so it is
//! written straight into `vault/`, and `.cerbo/tree.toml` is removed once
//! the object is there. A rerun writes the same object again.
//!
//! [`move_flat_tree_file`] does the same, on open, for a `<root>/tree.toml`
//! left by builds between `flatten-vault-layout` and `tree-layout-as-view`.

use crate::layout::{self, old};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The `.cerbo/` entries the migration knows. Anything else stops it before
/// it moves a thing, so no user file is lost with the removal of `.cerbo/`.
const KNOWN_OLD_ENTRIES: &[&str] =
    &["vault.toml", "ontology-map.toml", "objects", "trash", "tree.toml", "import-staging", "migrate.toml"];

/// The title-to-UUID lookup of older builds. Nothing reads it any more
/// (titles come from `meta.ttl`), so the migration removes it with the other
/// old files instead of refusing the vault. Known only as a plain file: a
/// folder of that name is not ours and stops the migration.
const LEGACY_INDEX_FILE: &str = "index.json";

/// The JSON prefix map of builds before `unify-cerbo-uris` (2026-11-30).
/// Its vault's pages name themselves `cerbo://objects/<uuid>`, which no
/// reader understands any more, so the migration refuses such a vault.
const PRE_URI_MAP_FILE: &str = "ontology-map.json";

/// Root entries an old-layout vault may hold besides its data and still count
/// as a folder of its own (spec: "holds only vault files").
const OLD_VAULT_FILES: &[&str] = &[".cerbo", layout::SYMLINK_DIR, ".gitignore", ".gitattributes", ".git"];

/// What the flat layout puts at the vault root, for the desktop dialog.
pub const FLAT_ROOT_FILES: &[&str] = &[
    layout::CONFIG_FILE,
    layout::OBJECTS_DIR,
    layout::TRASH_DIR,
    layout::README_FILE,
    layout::AGENTS_FILE,
    ".gitignore",
];

/// The `.gitignore` lines of the old layout that leave the file: the trash is
/// committed now.
const OLD_TRASH_IGNORES: &[&str] = &["/.cerbo/trash/", ".cerbo/trash/", "/.cerbo/trash", ".cerbo/trash"];

/// How far a migration got, in `.cerbo/migrate.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum State {
    /// Targets checked; objects may be partly moved.
    Started,
    /// Every object, trash entry and the sidebar layout are in their new place.
    ObjectsMoved,
    /// `cerbo.toml`, `.gitignore` and the guide files are written; only the
    /// removal of `.cerbo/` is left.
    Done,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Progress {
    state: State,
    /// The vault id going into `cerbo.toml`, fixed at the start so a rerun
    /// writes the same one.
    id: String,
}

/// What `cerbo migrate` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The folder already has the flat layout; nothing changed.
    NothingToMigrate,
    Migrated(Report),
}

/// A finished migration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    /// The vault id now in `cerbo.toml`.
    pub id: String,
    /// Object folders in `vault/`.
    pub objects: usize,
    /// Entries in `trash/`.
    pub trash: usize,
    /// Whether this run finished an interrupted migration.
    pub resumed: bool,
    /// One message per guide file whose Cerbo block could not be written.
    pub guide_warnings: Vec<String>,
}

/// The points between steps, where a test stops the migration as a crash
/// would. Production code passes a hook that never stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    ProgressWritten,
    /// One more object or trash entry was renamed.
    EntryMoved,
    /// The default view object is written; `.cerbo/tree.toml` is still there.
    TreeLayoutWritten,
    ObjectsMoved,
    GitignoreFixed,
    GuidesWritten,
    ConfigWritten,
    OldFilesRemoved,
    ProgressRemoved,
}

/// Migrate the vault at `root` to the flat layout. The id comes from
/// `.cerbo/vault.toml`; a vault from before vault ids has none and gets
/// `fallback_id()` (the caller passes the registry's id for the folder, so a
/// registered vault keeps its id). `cache_dir` is the global cache: the
/// vault's semantic index there is marked stale, so the next query rebuilds it.
pub fn migrate(cache_dir: &Path, root: &Path, fallback_id: impl FnOnce() -> String) -> Result<Outcome, String> {
    migrate_named(cache_dir, root, None, fallback_id)
}

/// [`migrate`], with `name` (the vault's registry name, for a registered
/// vault) as the README heading when its block is first written (design D3).
pub fn migrate_named(
    cache_dir: &Path,
    root: &Path,
    name: Option<&str>,
    fallback_id: impl FnOnce() -> String,
) -> Result<Outcome, String> {
    run(cache_dir, root, name, fallback_id, &mut |_| Ok(()))
}

fn run(
    cache_dir: &Path,
    root: &Path,
    name: Option<&str>,
    fallback_id: impl FnOnce() -> String,
    hook: &mut dyn FnMut(Step) -> Result<(), String>,
) -> Result<Outcome, String> {
    match layout::detect(root) {
        layout::Layout::Flat => {
            // A run killed between the removal of `migrate.toml` and of the
            // folder leaves an empty `.cerbo/`; that is all there is to finish.
            let _ = std::fs::remove_dir(old::cerbo_dir(root));
            return Ok(Outcome::NothingToMigrate);
        }
        layout::Layout::None => {
            return Err(format!(
                "Not a Cerbo vault (no {} and no .cerbo/): {}",
                layout::CONFIG_FILE,
                root.display()
            ))
        }
        layout::Layout::Old => {}
    }

    let progress_path = old::migrate_file(root);
    let (mut progress, resumed) = match read_progress(&progress_path)? {
        Some(progress) => (progress, true),
        None => {
            if let Some(reason) = too_old(root) {
                return Err(format!("cannot migrate {}: {reason}; nothing was moved", root.display()));
            }
            check_old_entries(root)?;
            check_targets(root)?;
            // Both old files are read now, so a broken one stops the
            // migration before anything moves.
            old_prefixes(root)?;
            let old_tree = old::tree_file(root);
            if old_tree.symlink_metadata().is_ok() {
                crate::tree::read_old_tree_file(&old_tree)?;
            }
            let id = match old_id(root)? {
                Some(id) => id,
                None => normalise_id(&fallback_id())?,
            };
            let progress = Progress { state: State::Started, id };
            write_progress(&progress_path, &progress)?;
            hook(Step::ProgressWritten)?;
            (progress, false)
        }
    };

    if progress.state == State::Started {
        move_entries(&old::objects_dir(root), &layout::objects_dir(root), hook)?;
        move_entries(&old::trash_dir(root), &layout::trash_dir(root), hook)?;
        move_tree_layout(root, &progress.id, hook)?;
        move_staging(root)?;
        progress.state = State::ObjectsMoved;
        write_progress(&progress_path, &progress)?;
        hook(Step::ObjectsMoved)?;
    }

    let mut guide_warnings = Vec::new();
    if progress.state == State::ObjectsMoved {
        for dir in [layout::objects_dir(root), layout::trash_dir(root)] {
            std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        }
        fix_gitignore(root)?;
        hook(Step::GitignoreFixed)?;
        guide_warnings = crate::guide::refresh_named(root, name);
        hook(Step::GuidesWritten)?;
        let mut file = crate::cerbo_toml::CerboToml::read_or_new(root)?;
        file.set_id(&progress.id)?;
        file.set_prefixes(&old_prefixes(root)?)?;
        file.write()?;
        progress.state = State::Done;
        write_progress(&progress_path, &progress)?;
        hook(Step::ConfigWritten)?;
    }

    remove_old_files(root)?;
    hook(Step::OldFilesRemoved)?;
    remove_file(&progress_path)?;
    hook(Step::ProgressRemoved)?;
    let cerbo_dir = old::cerbo_dir(root);
    std::fs::remove_dir(&cerbo_dir).map_err(|e| format!("cannot remove {}: {e}", cerbo_dir.display()))?;

    // The objects moved, so the index is rebuilt before the next query.
    let vault_ctx = crate::VaultContext {
        vault_path: root.to_path_buf(),
        global: crate::CerboContext { config_dir: root.to_path_buf(), cache_dir: cache_dir.to_path_buf() },
    };
    crate::semantic::mark_stale(&vault_ctx);

    Ok(Outcome::Migrated(Report {
        id: progress.id,
        objects: count_entries(&layout::objects_dir(root)),
        trash: count_entries(&layout::trash_dir(root)),
        resumed,
        guide_warnings,
    }))
}

// ── Checks before anything moves ──────────────────────────────────────────────

/// Why the vault at `root` is too old to migrate, or `None`. A vault made
/// before `unify-cerbo-uris` (2026-11-30) keeps its prefix map in
/// `.cerbo/ontology-map.json` and names its pages `cerbo://objects/<uuid>`
/// with `cerbo://ontology/` terms. Nothing reads those forms now (the design
/// of that change chose re-import over a converter), so a migrated copy would
/// open with every page unreadable.
pub fn too_old(root: &Path) -> Option<String> {
    let mut found = Vec::new();
    if is_plain_file(&old::cerbo_dir(root).join(PRE_URI_MAP_FILE)) {
        found.push(format!(".cerbo/{PRE_URI_MAP_FILE}"));
    }
    let old_pages = read_names(&old::objects_dir(root))
        .unwrap_or_default()
        .into_iter()
        .filter(|uuid| {
            std::fs::read_to_string(old::objects_dir(root).join(uuid).join("meta.ttl"))
                .is_ok_and(|meta| meta.contains("<cerbo://objects/") || meta.contains("<cerbo://ontology/>"))
        })
        .count();
    if old_pages > 0 {
        found.push(format!(
            "{old_pages} page{} with cerbo://objects/ addresses",
            if old_pages == 1 { "" } else { "s" }
        ));
    }
    if found.is_empty() {
        return None;
    }
    Some(format!(
        "it was made by a Cerbo from before 30 November 2026 ({}). This version no longer reads that page format, so the migrated vault would open with its pages unreadable. Import its notes again with 'cerbo import-vault' into a new vault",
        found.join(", ")
    ))
}

/// Refuse a `.cerbo/` holding something the migration does not know: removing
/// the folder at the end would lose it.
fn check_old_entries(root: &Path) -> Result<(), String> {
    let dir = old::cerbo_dir(root);
    let mut unknown: Vec<String> = read_names(&dir)?
        .into_iter()
        .filter(|name| !KNOWN_OLD_ENTRIES.contains(&name.as_str()) && !crate::fsio::is_temp_name(name))
        .filter(|name| !(name == LEGACY_INDEX_FILE && is_plain_file(&dir.join(name))))
        .map(|name| format!(".cerbo/{name}"))
        .collect();
    if unknown.is_empty() {
        return Ok(());
    }
    unknown.sort();
    Err(format!(
        "cannot migrate {}: .cerbo/ holds files Cerbo does not know: {}. Move them out of .cerbo/ and run 'cerbo migrate' again; nothing was moved",
        root.display(),
        unknown.join(", ")
    ))
}

/// Refuse when a target path holds content that did not come from this
/// migration. Only called before `migrate.toml` exists, so anything there now
/// is the user's.
fn check_targets(root: &Path) -> Result<(), String> {
    let mut in_the_way = Vec::new();
    if layout::config_file(root).symlink_metadata().is_ok() {
        in_the_way.push(layout::CONFIG_FILE.to_string());
    }
    for (dir, name) in [(layout::objects_dir(root), layout::OBJECTS_DIR), (layout::trash_dir(root), layout::TRASH_DIR)] {
        if dir.symlink_metadata().is_ok() && !is_empty_dir(&dir) {
            in_the_way.push(format!("{name}/"));
        }
    }
    if old::import_staging_dir(root).exists() && layout::import_staging_dir(root).symlink_metadata().is_ok() {
        in_the_way.push(format!("{}/", layout::IMPORT_STAGING_DIR));
    }
    // The old layout kept the sidebar layout only in `.cerbo/tree.toml`, so a
    // `<root>/tree.toml` here is the user's. Left in place, the first open of
    // the flat vault would take it for a Cerbo leftover and move it into the
    // committed default view (`move_flat_tree_file`).
    let flat_tree = old::flat_tree_file(root);
    if flat_tree.symlink_metadata().is_ok() {
        in_the_way.push(flat_tree.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    }
    if in_the_way.is_empty() {
        return Ok(());
    }
    Err(format!(
        "cannot migrate {}: {} already exist{} at the vault root. Rename or move {} and run 'cerbo migrate' again; nothing was moved",
        root.display(),
        in_the_way.join(", "),
        if in_the_way.len() == 1 { "s" } else { "" },
        if in_the_way.len() == 1 { "it" } else { "them" },
    ))
}

/// The id in `.cerbo/vault.toml`, or `None` when there is no such file.
pub(crate) fn old_id(root: &Path) -> Result<Option<String>, String> {
    let path = old::vault_file(root);
    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let doc: toml::Table = raw.parse().map_err(|e| format!("cannot parse {}: {e}", path.display()))?;
    let id = doc
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("{}: no id", path.display()))?;
    normalise_id(id).map(Some).map_err(|e| format!("{}: {e}", path.display()))
}

fn normalise_id(id: &str) -> Result<String, String> {
    uuid::Uuid::parse_str(id.trim())
        .map(|u| u.hyphenated().to_string())
        .map_err(|e| format!("vault id {id:?} is not a UUID: {e}"))
}

/// The prefixes of `.cerbo/ontology-map.toml`; none when there is no such file.
fn old_prefixes(root: &Path) -> Result<std::collections::BTreeMap<String, crate::prefix_map::PrefixEntry>, String> {
    let path = old::ontology_map_file(root);
    match std::fs::read_to_string(&path) {
        Ok(raw) => crate::prefix_map::PrefixMap::from_toml(&raw)
            .map(|map| map.prefixes)
            .map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

// ── Moving ────────────────────────────────────────────────────────────────────

/// Rename every entry of `from` into `to`, one `rename(2)` each. An entry in
/// both places is an error naming both: two objects are never merged.
fn move_entries(from: &Path, to: &Path, hook: &mut dyn FnMut(Step) -> Result<(), String>) -> Result<(), String> {
    if !from.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(to).map_err(|e| format!("cannot create {}: {e}", to.display()))?;
    let mut names = read_names(from)?;
    names.retain(|name| !crate::fsio::is_temp_name(name));
    names.sort();
    for name in names {
        let source = from.join(&name);
        let target = to.join(&name);
        if target.symlink_metadata().is_ok() {
            return Err(format!(
                "{} and {} both exist; move one of them away and run 'cerbo migrate' again",
                source.display(),
                target.display()
            ));
        }
        std::fs::rename(&source, &target)
            .map_err(|e| format!("cannot move {} to {}: {e}", source.display(), target.display()))?;
        hook(Step::EntryMoved)?;
    }
    Ok(())
}

/// Rename the file or folder `from` to `to` when `from` is still there.
fn move_one(from: &Path, to: &Path) -> Result<(), String> {
    if from.symlink_metadata().is_err() {
        return Ok(());
    }
    if to.symlink_metadata().is_ok() {
        return Err(format!(
            "{} and {} both exist; move one of them away and run 'cerbo migrate' again",
            from.display(),
            to.display()
        ));
    }
    std::fs::rename(from, to).map_err(|e| format!("cannot move {} to {}: {e}", from.display(), to.display()))
}

/// Write `.cerbo/tree.toml` as the default view object of the vault with id
/// `id`, then remove the file. The object's uuid is derived from the id and
/// `vault/` held nothing before the migration, so an object already there
/// came from an interrupted run of this step and is written again.
fn move_tree_layout(root: &Path, id: &str, hook: &mut dyn FnMut(Step) -> Result<(), String>) -> Result<(), String> {
    let file = old::tree_file(root);
    if file.symlink_metadata().is_err() {
        return Ok(());
    }
    let layout = crate::tree::read_old_tree_file(&file)?;
    crate::tree::write_default_view(root, &crate::tree::default_view_uuid_for(id), &layout)?;
    hook(Step::TreeLayoutWritten)?;
    remove_file(&file)
}

/// An old import's staging folder: gone when empty, otherwise moved where
/// the import recovery looks for it, so the next open takes the interrupted
/// import back as it always did.
fn move_staging(root: &Path) -> Result<(), String> {
    let from = old::import_staging_dir(root);
    if from.is_dir() && is_empty_dir(&from) {
        return std::fs::remove_dir(&from).map_err(|e| format!("cannot remove {}: {e}", from.display()));
    }
    move_one(&from, &layout::import_staging_dir(root))
}

/// Drop the old trash rule from `.gitignore` (the trash is committed now) and
/// make sure the symlink tree stays ignored. Every other line is kept byte for
/// byte; a missing file gets only the symlink rule.
fn fix_gitignore(root: &Path) -> Result<(), String> {
    let path = root.join(".gitignore");
    match std::fs::read(&path) {
        Ok(bytes) => {
            let mut kept: Vec<&[u8]> = Vec::new();
            for line in bytes.split_inclusive(|b| *b == b'\n') {
                let trimmed = line.trim_ascii();
                if !OLD_TRASH_IGNORES.iter().any(|old| trimmed == old.as_bytes()) {
                    kept.push(line);
                }
            }
            let content = kept.concat();
            if content != bytes {
                crate::fsio::write_atomic(&path, &content)
                    .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    }
    crate::vault::ensure_gitignore(root)
}

/// Remove what is left of the old layout under `.cerbo/`, except the
/// progress file: the old id and prefix files (now in `cerbo.toml`), the
/// emptied folders and leftovers of interrupted atomic writes. A folder that
/// is not empty is an error, so no object is ever deleted here.
fn remove_old_files(root: &Path) -> Result<(), String> {
    remove_file(&old::vault_file(root))?;
    remove_file(&old::ontology_map_file(root))?;
    let legacy_index = old::cerbo_dir(root).join(LEGACY_INDEX_FILE);
    if is_plain_file(&legacy_index) {
        remove_file(&legacy_index)?;
    }
    for dir in [old::objects_dir(root), old::trash_dir(root), old::cerbo_dir(root)] {
        for name in read_names(&dir)?.into_iter().filter(|n| crate::fsio::is_temp_name(n)) {
            remove_file(&dir.join(name))?;
        }
    }
    for dir in [old::objects_dir(root), old::trash_dir(root), old::import_staging_dir(root)] {
        match std::fs::remove_dir(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("cannot remove {}: {e}", dir.display())),
        }
    }
    Ok(())
}

// ── Progress file and helpers ─────────────────────────────────────────────────

fn read_progress(path: &Path) -> Result<Option<Progress>, String> {
    match std::fs::read_to_string(path) {
        Ok(raw) => toml::from_str(&raw).map(Some).map_err(|e| format!("cannot parse {}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

fn write_progress(path: &Path, progress: &Progress) -> Result<(), String> {
    let text = toml::to_string(progress).map_err(|e| format!("cannot serialise {}: {e}", path.display()))?;
    crate::fsio::write_atomic_str(path, &text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn remove_file(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("cannot remove {}: {e}", path.display())),
    }
}

/// The names in `dir`; none when it does not exist.
fn read_names(dir: &Path) -> Result<Vec<String>, String> {
    match std::fs::read_dir(dir) {
        Ok(entries) => Ok(entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound || e.kind() == std::io::ErrorKind::NotADirectory => {
            Ok(Vec::new())
        }
        Err(e) => Err(format!("cannot read {}: {e}", dir.display())),
    }
}

fn is_plain_file(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.file_type().is_file())
}

fn is_empty_dir(dir: &Path) -> bool {
    std::fs::read_dir(dir).map(|mut entries| entries.next().is_none()).unwrap_or(false)
}

fn count_entries(dir: &Path) -> usize {
    read_names(dir).map(|names| names.iter().filter(|n| !crate::fsio::is_temp_name(n)).count()).unwrap_or(0)
}

// ── A leftover tree.toml on open ──────────────────────────────────────────────

/// When a flat vault is opened (desktop, daemon, CLI vault resolution): move a
/// `<root>/tree.toml` left by builds between `flatten-vault-layout` and
/// `tree-layout-as-view` into the default view object, then remove the file
/// (design D5, spec "No tree.toml"). `ctx` is the vault's page context
/// (`config_dir` is the vault root).
///
/// - No such file, or not a flat vault: nothing happens, `Ok(None)`.
/// - The default view object exists already: it wins, the file is left
///   unchanged, and the warning naming it is returned as `Ok(Some(_))`.
/// - The file does not parse: it is not moved, and the error names it.
pub fn move_flat_tree_file(ctx: &crate::CerboContext) -> Result<Option<String>, String> {
    let root = &ctx.config_dir;
    if !layout::is_vault(root) {
        return Ok(None);
    }
    let file = old::flat_tree_file(root);
    let Ok(meta) = file.symlink_metadata() else {
        return Ok(None);
    };
    if !meta.file_type().is_file() {
        // Cerbo only ever wrote a regular file here; never read a symlink (it
        // may point outside the vault) into the committed view.
        return Err(format!("{} is not a regular file; it was not moved", file.display()));
    }
    let Some(uuid) = crate::tree::default_view_uuid(ctx)? else {
        return Err(format!(
            "{} was not moved into the default view: {} has no vault id",
            file.display(),
            layout::config_file(root).display()
        ));
    };
    let view = layout::object_dir(root, &uuid).join(layout::VIEW_FILE);
    if view.symlink_metadata().is_ok() {
        return Ok(Some(format!(
            "{} is no longer read: the sidebar layout is in {}. The file was left unchanged; remove it when you no longer need it",
            file.display(),
            view.display()
        )));
    }
    let layout = crate::tree::read_old_tree_file(&file).map_err(|e| format!("{e}; the file was not moved"))?;
    crate::tree::write_default_view(root, &uuid, &layout)?;
    crate::object::sync_index(ctx, &uuid);
    remove_file(&file)?;
    Ok(None)
}

// ── What the desktop dialog shows ─────────────────────────────────────────────

/// An old-layout vault as the migration dialog sees it (design D6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationCheck {
    /// The vault root.
    pub path: PathBuf,
    /// The root of a git repository the vault root sits inside, below its top:
    /// a repository Cerbo does not own (say a code project).
    pub foreign_repo: Option<PathBuf>,
    /// Whether the vault root is itself the top of a git repository.
    pub own_repo: bool,
    /// Root entries that are not vault files, sorted.
    pub extra_files: Vec<String>,
    /// What the flat layout puts at the vault root.
    pub root_files: Vec<String>,
    /// Whether an interrupted migration is waiting to be finished.
    pub resuming: bool,
    /// Why the vault cannot be migrated at all ([`too_old`]); the dialog then
    /// offers Cancel only.
    pub too_old: Option<String>,
}

impl MigrationCheck {
    /// The vault shares its folder or repository with other things: no
    /// repository is created or committed to, and the user is advised to
    /// commit first and to move the vault into its own folder.
    pub fn shared(&self) -> bool {
        self.foreign_repo.is_some() || !self.extra_files.is_empty()
    }
}

/// What the migration dialog needs to know about `root`, or `None` when it
/// does not have the old layout.
pub fn check(root: &Path) -> Option<MigrationCheck> {
    if layout::detect(root) != layout::Layout::Old {
        return None;
    }
    let resuming = old::migrate_file(root).is_file();
    let mut extra_files: Vec<String> = read_names(root)
        .unwrap_or_default()
        .into_iter()
        .filter(|name| {
            // A resumed migration has already put the flat files in place.
            !OLD_VAULT_FILES.contains(&name.as_str())
                && !(resuming
                    && (FLAT_ROOT_FILES.contains(&name.as_str()) || name == layout::IMPORT_STAGING_DIR))
        })
        .collect();
    extra_files.sort();
    let own_repo = root.join(".git").symlink_metadata().is_ok();
    let foreign_repo = if own_repo { None } else { enclosing_repo(root) };
    Some(MigrationCheck {
        path: root.to_path_buf(),
        foreign_repo,
        own_repo,
        extra_files,
        root_files: root_files(root),
        resuming,
        too_old: if resuming { None } else { too_old(root) },
    })
}

/// What the migration puts at the root of this vault: the flat layout's
/// files, plus an interrupted import's staging folder when the vault has one
/// (or, resuming, already moved it). The sidebar layout goes into `vault/`.
/// Folders end in `/`, as the dialog shows them.
fn root_files(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = FLAT_ROOT_FILES
        .iter()
        .map(|name| match *name {
            layout::OBJECTS_DIR | layout::TRASH_DIR => format!("{name}/"),
            _ => name.to_string(),
        })
        .collect();
    let staging = old::import_staging_dir(root);
    if (staging.is_dir() && !is_empty_dir(&staging)) || layout::import_staging_dir(root).is_dir() {
        names.push(format!("{}/", layout::IMPORT_STAGING_DIR));
    }
    names
}

/// The nearest folder above `root` with a `.git` (a folder, or a file as in a
/// worktree), the way git finds the repository of a working directory.
fn enclosing_repo(root: &Path) -> Option<PathBuf> {
    let start = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    start.ancestors().skip(1).find(|dir| dir.join(".git").symlink_metadata().is_ok()).map(Path::to_path_buf)
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::fs;
    use tempfile::TempDir;

    const ID: &str = "00000000-0000-4000-8000-000000000137";

    fn uuid(n: usize) -> String {
        format!("00000000-0000-4000-8000-{n:012}")
    }

    /// An old-layout vault under `<tmp>/v` with `objects` page objects, one
    /// attachment, a trash entry, a prefix map, a sidebar layout and a
    /// `.gitignore` written by the old `cerbo init`.
    struct OldVault {
        tmp: TempDir,
        root: PathBuf,
    }

    impl OldVault {
        fn new(objects: usize) -> Self {
            let tmp = TempDir::new().unwrap();
            let root = tmp.path().join("v");
            let objects_dir = old::objects_dir(&root);
            fs::create_dir_all(&objects_dir).unwrap();
            fs::write(old::vault_file(&root), format!("id = \"{ID}\"\n")).unwrap();
            fs::write(
                old::ontology_map_file(&root),
                "[prefixes.ex]\nnamespace = \"https://example.org/vocab#\"\nontology = \"00000000-0000-4000-8000-000000000999\"\n",
            )
            .unwrap();
            for n in 0..objects {
                let dir = objects_dir.join(uuid(n));
                fs::create_dir_all(&dir).unwrap();
                fs::write(dir.join("page.md"), format!("# Page {n}\n\nbody {n}\r\n")).unwrap();
                fs::write(
                    dir.join("meta.ttl"),
                    format!(
                        "@prefix schema: <https://schema.org/> .\n<cerbo:///{}> a schema:CreativeWork ;\n    schema:name \"Page {n}\" .\n",
                        uuid(n)
                    ),
                )
                .unwrap();
            }
            if objects > 0 {
                fs::write(objects_dir.join(uuid(0)).join("photo.bin"), [0u8, 159, 146, 150, 255]).unwrap();
            }
            let trashed = old::trash_dir(&root).join(format!("20261205T120000Z-{}", uuid(9000)));
            fs::create_dir_all(&trashed).unwrap();
            fs::write(trashed.join("page.md"), "# Gone\n").unwrap();
            fs::write(old::tree_file(&root), "pinned = [\"empty\"]\n").unwrap();
            fs::write(root.join(".gitignore"), "target/\n/cerbo/\n/.cerbo/trash/\n").unwrap();
            Self { tmp, root }
        }

        fn cache(&self) -> PathBuf {
            self.tmp.path().join("cache")
        }

        fn migrate(&self) -> Result<Outcome, String> {
            migrate(&self.cache(), &self.root, || panic!("the old vault has an id"))
        }

        /// Run until `stop` has happened `nth` times (1-based), then fail as
        /// a killed process would.
        fn crash_at(&self, stop: Step, nth: usize) {
            let mut seen = 0;
            let result = run(&self.cache(), &self.root, None, || panic!("has an id"), &mut |step| {
                if step == stop {
                    seen += 1;
                    if seen == nth {
                        return Err("killed".into());
                    }
                }
                Ok(())
            });
            assert_eq!(result.unwrap_err(), "killed", "the migration should stop at {stop:?}");
        }
    }

    /// Every file under `dir`, relative, with its bytes.
    fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut out = BTreeMap::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for entry in fs::read_dir(&d).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    out.insert(path.strip_prefix(dir).unwrap().to_path_buf(), fs::read(&path).unwrap());
                }
            }
        }
        out
    }

    fn default_view_dir(root: &Path) -> PathBuf {
        layout::object_dir(root, &crate::tree::default_view_uuid_for(ID))
    }

    /// `snapshot` without the default view object, which the migration
    /// writes from `.cerbo/tree.toml`.
    fn objects_snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let view = default_view_dir(root);
        let rel = view.strip_prefix(layout::objects_dir(root)).unwrap().to_path_buf();
        snapshot(&layout::objects_dir(root)).into_iter().filter(|(p, _)| !p.starts_with(&rel)).collect()
    }

    /// `snapshot` of the vault with the default view's `meta.ttl` replaced by
    /// a marker: its `created` time is the time of the run.
    fn snapshot_without_times(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let meta = default_view_dir(root).join(layout::META_FILE);
        let rel = meta.strip_prefix(root).unwrap().to_path_buf();
        let mut out = snapshot(root);
        if let Some(bytes) = out.get_mut(&rel) {
            assert!(crate::tree::is_default_view_meta(&meta));
            *bytes = b"default view meta.ttl".to_vec();
        }
        out
    }

    /// The vault's sidebar layout, read the way the sidebar reads it.
    fn layout_of(root: &Path) -> crate::tree::TreeLayout {
        let ctx = crate::CerboContext { config_dir: root.to_path_buf(), cache_dir: root.join("cache") };
        crate::tree::tree_layout(&ctx).unwrap()
    }

    fn assert_migrated(vault: &OldVault, objects_before: &BTreeMap<PathBuf, Vec<u8>>, objects: usize) {
        let root = &vault.root;
        assert!(!old::cerbo_dir(root).exists(), ".cerbo/ is removed");
        assert_eq!(layout::detect(root), layout::Layout::Flat);
        assert_eq!(crate::vault_identity::read(root).unwrap().as_deref(), Some(ID));
        let prefixes = crate::prefix_map::PrefixMap::load(root).unwrap();
        assert_eq!(prefixes.namespace("ex"), Some("https://example.org/vocab#"));
        assert_eq!(
            prefixes.prefixes["ex"].ontology.as_deref(),
            Some("00000000-0000-4000-8000-000000000999")
        );
        assert_eq!(&objects_snapshot(root), objects_before, "object files are kept byte for byte");
        // The objects, plus the default view written from `.cerbo/tree.toml`.
        assert_eq!(count_entries(&layout::objects_dir(root)), objects + 1);
        assert!(layout::trash_dir(root).join(format!("20261205T120000Z-{}", uuid(9000))).join("page.md").is_file());
        assert_eq!(layout_of(root).pinned, vec!["empty".to_string()]);
        assert!(crate::tree::is_default_view_meta(&default_view_dir(root).join(layout::META_FILE)));
        assert!(!old::flat_tree_file(root).exists(), "no tree.toml at the root");
        let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
        assert_eq!(gitignore, "target/\n/cerbo/\n", "only the trash rule left");
        let readme = fs::read_to_string(root.join(layout::README_FILE)).unwrap();
        assert!(readme.contains("<!-- cerbo:begin -->") && readme.contains("Page 1"), "{readme}");
        assert!(fs::read_to_string(root.join(layout::AGENTS_FILE)).unwrap().contains("<!-- cerbo:begin -->"));
    }

    #[test]
    fn migrates_137_objects_byte_for_byte() {
        let vault = OldVault::new(137);
        let before = snapshot(&old::objects_dir(&vault.root));
        let Outcome::Migrated(report) = vault.migrate().unwrap() else { panic!("expected a migration") };
        assert_eq!(report.id, ID);
        assert_eq!(report.objects, 138, "137 pages and the default view");
        assert_eq!(report.trash, 1);
        assert!(!report.resumed);
        assert!(report.guide_warnings.is_empty(), "{:?}", report.guide_warnings);
        assert_migrated(&vault, &before, 137);
    }

    #[test]
    fn already_flat_reports_nothing_and_changes_nothing() {
        let tmp = TempDir::new().unwrap();
        layout::make_test_vault(tmp.path());
        let before = snapshot(tmp.path());
        assert_eq!(migrate(&tmp.path().join("cache"), tmp.path(), crate::vault_identity::new_id).unwrap(), Outcome::NothingToMigrate);
        assert_eq!(snapshot(tmp.path()), before);
        assert!(!old::cerbo_dir(tmp.path()).exists());
    }

    #[test]
    fn plain_folder_is_not_a_vault() {
        let tmp = TempDir::new().unwrap();
        let err = migrate(&tmp.path().join("cache"), tmp.path(), crate::vault_identity::new_id).unwrap_err();
        assert!(err.contains("Not a Cerbo vault"), "{err}");
    }

    #[test]
    fn existing_vault_folder_blocks_and_nothing_moves() {
        let vault = OldVault::new(3);
        fs::create_dir_all(layout::objects_dir(&vault.root).join("mine")).unwrap();
        fs::write(layout::trash_dir(&vault.root), "a file named trash").unwrap();
        let before = snapshot(&vault.root);
        let err = vault.migrate().unwrap_err();
        assert!(err.contains("vault/") && err.contains("trash/"), "{err}");
        assert!(err.contains("nothing was moved"), "{err}");
        assert_eq!(snapshot(&vault.root), before);
        assert!(!old::migrate_file(&vault.root).exists());
    }

    #[test]
    fn empty_vault_and_trash_folders_are_not_in_the_way() {
        let vault = OldVault::new(2);
        fs::create_dir_all(layout::objects_dir(&vault.root)).unwrap();
        fs::create_dir_all(layout::trash_dir(&vault.root)).unwrap();
        let before = snapshot(&old::objects_dir(&vault.root));
        vault.migrate().unwrap();
        assert_migrated(&vault, &before, 2);
    }

    #[test]
    fn unknown_file_in_cerbo_dir_blocks_and_nothing_moves() {
        let vault = OldVault::new(2);
        fs::write(old::cerbo_dir(&vault.root).join("notes.txt"), "mine").unwrap();
        let before = snapshot(&vault.root);
        let err = vault.migrate().unwrap_err();
        assert!(err.contains(".cerbo/notes.txt"), "{err}");
        assert_eq!(snapshot(&vault.root), before);
    }

    /// Older builds left a title lookup in `.cerbo/index.json`; nothing reads
    /// it, so it goes with `.cerbo/` instead of stopping the migration.
    #[test]
    fn legacy_index_json_is_removed_not_refused() {
        let vault = OldVault::new(2);
        fs::write(old::cerbo_dir(&vault.root).join("index.json"), "{\"Page 0\": \"x\"}").unwrap();
        let before = snapshot(&old::objects_dir(&vault.root));
        let Outcome::Migrated(_) = vault.migrate().unwrap() else { panic!("expected a migration") };
        assert_migrated(&vault, &before, 2);
        assert!(!old::cerbo_dir(&vault.root).exists());
    }

    /// Only the old file is known: a folder named `index.json` is not ours.
    #[test]
    fn index_json_folder_blocks_and_nothing_moves() {
        let vault = OldVault::new(2);
        fs::create_dir_all(old::cerbo_dir(&vault.root).join("index.json")).unwrap();
        let before = snapshot(&vault.root);
        let err = vault.migrate().unwrap_err();
        assert!(err.contains(".cerbo/index.json"), "{err}");
        assert_eq!(snapshot(&vault.root), before);
    }

    /// A vault from before `unify-cerbo-uris` keeps its prefix map in
    /// `.cerbo/ontology-map.json`: refused with the re-import advice, and
    /// nothing moves (the file used to be reported as unknown, with advice
    /// that left a migrated vault unreadable).
    #[test]
    fn pre_uri_prefix_map_refuses_with_reimport_advice() {
        let vault = OldVault::new(2);
        fs::write(old::cerbo_dir(&vault.root).join("ontology-map.json"), "{\"version\": 2, \"prefixes\": {}}").unwrap();
        let before = snapshot(&vault.root);
        let err = vault.migrate().unwrap_err();
        assert!(err.contains(".cerbo/ontology-map.json"), "{err}");
        assert!(err.contains("before 30 November 2026"), "{err}");
        assert!(err.contains("cerbo import-vault"), "{err}");
        assert!(!err.contains("Move them out"), "{err}");
        assert_eq!(snapshot(&vault.root), before);
        assert!(check(&vault.root).unwrap().too_old.is_some());
    }

    /// Pages named `cerbo://objects/<uuid>` are as old, even without the JSON map.
    #[test]
    fn pre_uri_pages_refuse_and_are_counted() {
        let vault = OldVault::new(3);
        for n in 0..2 {
            fs::write(
                old::objects_dir(&vault.root).join(uuid(n)).join("meta.ttl"),
                format!("@prefix cerbo: <cerbo://ontology/> .\n<cerbo://objects/{}> cerbo:slug \"p\" .\n", uuid(n)),
            )
            .unwrap();
        }
        let before = snapshot(&vault.root);
        let err = vault.migrate().unwrap_err();
        assert!(err.contains("2 pages with cerbo://objects/ addresses"), "{err}");
        assert_eq!(snapshot(&vault.root), before);
    }

    #[test]
    fn current_old_layout_is_not_too_old() {
        let vault = OldVault::new(2);
        assert_eq!(too_old(&vault.root), None);
        assert_eq!(check(&vault.root).unwrap().too_old, None);
    }

    #[test]
    fn broken_prefix_map_blocks_before_anything_moves() {
        let vault = OldVault::new(2);
        fs::write(old::ontology_map_file(&vault.root), "[prefixes.ex]\nnamespace = 137\n").unwrap();
        let before = snapshot(&vault.root);
        let err = vault.migrate().unwrap_err();
        assert!(err.contains("ontology-map.toml"), "{err}");
        assert_eq!(snapshot(&vault.root), before);
    }

    #[test]
    fn vault_without_id_gets_the_fallback_id() {
        let vault = OldVault::new(1);
        fs::remove_file(old::vault_file(&vault.root)).unwrap();
        fs::remove_file(old::ontology_map_file(&vault.root)).unwrap();
        let registry_id = "00000000-0000-4000-8000-000000000138".to_string();
        let Outcome::Migrated(report) = migrate(&vault.cache(), &vault.root, || registry_id.clone()).unwrap() else {
            panic!()
        };
        assert_eq!(report.id, registry_id);
        assert_eq!(crate::vault_identity::read(&vault.root).unwrap(), Some(registry_id));
        assert!(crate::prefix_map::PrefixMap::load(&vault.root).unwrap().prefixes.is_empty());
    }

    #[test]
    fn a_registered_vault_is_headed_by_its_registry_name() {
        let vault = OldVault::new(1);
        let _ = fs::remove_file(vault.root.join(layout::README_FILE));
        migrate_named(&vault.cache(), &vault.root, Some("Braindump"), || panic!("has an id")).unwrap();
        let text = fs::read_to_string(vault.root.join(layout::README_FILE)).unwrap();
        assert!(text.contains("\n# Braindump\n"), "{text}");
    }

    #[test]
    fn gitignore_keeps_user_lines_byte_for_byte() {
        let vault = OldVault::new(1);
        fs::write(vault.root.join(".gitignore"), b"# mine\r\n.cerbo/trash/\r\n*.log\n\xff\n").unwrap();
        vault.migrate().unwrap();
        let bytes = fs::read(vault.root.join(".gitignore")).unwrap();
        assert!(bytes.starts_with(b"# mine\r\n*.log\n\xff\n"), "{:?}", String::from_utf8_lossy(&bytes));
        assert!(String::from_utf8_lossy(&bytes).contains("/cerbo/\n"));
    }

    #[test]
    fn missing_gitignore_gets_the_symlink_rule() {
        let vault = OldVault::new(1);
        fs::remove_file(vault.root.join(".gitignore")).unwrap();
        vault.migrate().unwrap();
        assert_eq!(fs::read_to_string(vault.root.join(".gitignore")).unwrap(), "/cerbo/\n");
    }

    #[test]
    fn interrupted_import_staging_moves_where_recovery_looks() {
        let vault = OldVault::new(1);
        let staged = old::import_staging_dir(&vault.root).join("137");
        fs::create_dir_all(&staged).unwrap();
        fs::write(staged.join("manifest.json"), "{}").unwrap();
        let check = check(&vault.root).unwrap();
        assert!(check.root_files.contains(&".cerbo-import-staging/".to_string()), "{:?}", check.root_files);
        vault.migrate().unwrap();
        assert!(layout::import_staging_dir(&vault.root).join("137/manifest.json").is_file());
    }

    #[test]
    fn index_is_marked_stale() {
        let vault = OldVault::new(1);
        // An index built before the migration (its `state.json` is there).
        let key = crate::semantic::vault_key(&vault.root.canonicalize().unwrap());
        let index_dir = vault.cache().join("index").join(key);
        fs::create_dir_all(&index_dir).unwrap();
        fs::write(index_dir.join("state.json"), "{}").unwrap();
        vault.migrate().unwrap();
        assert!(index_dir.join("STALE").exists());
    }

    /// Every point a migration can be killed at: the rerun finishes the job
    /// and the vault ends up exactly as after one uninterrupted run.
    #[test]
    fn resumes_after_a_crash_at_every_step() {
        let reference = OldVault::new(5);
        reference.migrate().unwrap();
        let expected = snapshot_without_times(&reference.root);

        let crashes = [
            (Step::ProgressWritten, 1),
            (Step::EntryMoved, 1),
            (Step::EntryMoved, 3),
            (Step::EntryMoved, 5),
            (Step::EntryMoved, 6),
            (Step::TreeLayoutWritten, 1),
            (Step::ObjectsMoved, 1),
            (Step::GitignoreFixed, 1),
            (Step::GuidesWritten, 1),
            (Step::ConfigWritten, 1),
            (Step::OldFilesRemoved, 1),
            (Step::ProgressRemoved, 1),
        ];
        for (step, nth) in crashes {
            let vault = OldVault::new(5);
            let before = snapshot(&old::objects_dir(&vault.root));
            vault.crash_at(step, nth);
            if step != Step::ProgressRemoved {
                assert_eq!(layout::detect(&vault.root), layout::Layout::Old, "half migrated is not opened ({step:?})");
                assert!(layout::require_vault(&vault.root).unwrap_err().contains("cerbo migrate"));
            }
            let outcome = vault.migrate().unwrap();
            if step == Step::ProgressRemoved {
                assert_eq!(outcome, Outcome::NothingToMigrate);
            } else {
                let Outcome::Migrated(report) = outcome else { panic!() };
                assert!(report.resumed, "{step:?}");
            }
            assert_migrated(&vault, &before, 5);
            assert_eq!(snapshot_without_times(&vault.root), expected, "same end state after a crash at {step:?} #{nth}");
        }
    }

    #[test]
    fn crash_midway_with_half_the_objects_moved() {
        let vault = OldVault::new(137);
        let before = snapshot(&old::objects_dir(&vault.root));
        vault.crash_at(Step::EntryMoved, 68);
        assert_eq!(count_entries(&layout::objects_dir(&vault.root)), 68);
        assert_eq!(count_entries(&old::objects_dir(&vault.root)), 69);
        vault.migrate().unwrap();
        assert_migrated(&vault, &before, 137);
    }

    #[test]
    fn object_in_both_places_after_a_crash_is_an_error() {
        let vault = OldVault::new(3);
        vault.crash_at(Step::EntryMoved, 1);
        // Someone put a copy back.
        let moved = layout::objects_dir(&vault.root).join(uuid(0));
        let copy = old::objects_dir(&vault.root).join(uuid(0));
        fs::create_dir_all(&copy).unwrap();
        fs::write(copy.join("page.md"), "# copy\n").unwrap();
        let err = vault.migrate().unwrap_err();
        assert!(err.contains("both exist"), "{err}");
        assert!(moved.join("page.md").is_file() && copy.join("page.md").is_file(), "nothing merged or lost");
    }

    #[test]
    fn check_reports_a_vault_of_its_own() {
        let vault = OldVault::new(1);
        let check = check(&vault.root).unwrap();
        assert!(check.extra_files.is_empty(), "{:?}", check.extra_files);
        assert!(!check.own_repo);
        assert!(!check.resuming);
        // The fixture's sidebar layout goes into `vault/`, not to the root.
        assert_eq!(check.root_files, ["cerbo.toml", "vault/", "trash/", "README.md", "AGENTS.md", ".gitignore"]);
        // Only a temp dir above it, which is in no repository.
        if check.foreign_repo.is_none() {
            assert!(!check.shared());
        }
    }

    #[test]
    fn check_reports_extra_files_and_own_repo() {
        let vault = OldVault::new(1);
        fs::write(vault.root.join("notes.txt"), "mine").unwrap();
        fs::create_dir_all(vault.root.join(".git")).unwrap();
        let check = check(&vault.root).unwrap();
        assert_eq!(check.extra_files, vec!["notes.txt".to_string()]);
        assert!(check.own_repo);
        assert_eq!(check.foreign_repo, None);
        assert!(check.shared());
    }

    #[test]
    fn check_reports_a_foreign_repository() {
        let vault = OldVault::new(1);
        // The vault sits in a subfolder of a code project.
        fs::create_dir_all(vault.tmp.path().join(".git")).unwrap();
        let check = check(&vault.root).unwrap();
        assert_eq!(check.foreign_repo, Some(vault.tmp.path().canonicalize().unwrap()));
        assert!(!check.own_repo);
        assert!(check.shared());
    }

    // ── The sidebar layout (spec `vault-tree-view`, "No tree.toml") ──

    /// Spec scenario "Migrate an old vault with a layout".
    #[test]
    fn layout_moves_into_the_default_view_object() {
        let vault = OldVault::new(2);
        let order = format!("pinned = [\"inbox\"]\n\n[order]\n\"\" = [\"{}\", \"inbox/\"]\n", uuid(1));
        fs::write(old::tree_file(&vault.root), &order).unwrap();
        vault.migrate().unwrap();
        let layout = layout_of(&vault.root);
        assert_eq!(layout.pinned, vec!["inbox".to_string()]);
        assert_eq!(layout.order[""], vec![uuid(1), "inbox/".to_string()]);
        let view = fs::read_to_string(default_view_dir(&vault.root).join(layout::VIEW_FILE)).unwrap();
        assert!(view.contains("all_pages = true"), "{view}");
        assert!(!old::tree_file(&vault.root).exists() && !old::flat_tree_file(&vault.root).exists());
    }

    #[test]
    fn no_layout_writes_no_default_view() {
        let vault = OldVault::new(2);
        fs::remove_file(old::tree_file(&vault.root)).unwrap();
        vault.migrate().unwrap();
        assert!(!default_view_dir(&vault.root).exists());
        assert_eq!(count_entries(&layout::objects_dir(&vault.root)), 2);
    }

    #[test]
    fn broken_layout_blocks_before_anything_moves() {
        let vault = OldVault::new(2);
        fs::write(old::tree_file(&vault.root), "pinned = 137\n").unwrap();
        let before = snapshot(&vault.root);
        let err = vault.migrate().unwrap_err();
        assert!(err.contains(&old::tree_file(&vault.root).display().to_string()), "{err}");
        assert_eq!(snapshot(&vault.root), before);
        assert!(!old::migrate_file(&vault.root).exists());
    }

    /// The file is gone only once the object is written: a crash in between
    /// leaves both, and the rerun writes the object again and removes the file.
    #[test]
    fn crash_after_the_layout_is_written_keeps_the_file_until_the_rerun() {
        let vault = OldVault::new(2);
        vault.crash_at(Step::TreeLayoutWritten, 1);
        assert!(old::tree_file(&vault.root).is_file());
        assert!(default_view_dir(&vault.root).join(layout::VIEW_FILE).is_file());
        let Outcome::Migrated(report) = vault.migrate().unwrap() else { panic!() };
        assert!(report.resumed);
        assert_eq!(layout_of(&vault.root).pinned, vec!["empty".to_string()]);
        assert!(!old::tree_file(&vault.root).exists());
    }

    /// A user's own `tree.toml` at the root of an old vault is in the way:
    /// after migrating, the first open would move it into the committed
    /// default view. The migration refuses and moves nothing.
    #[test]
    fn root_tree_toml_is_in_the_way() {
        let vault = OldVault::new(1);
        fs::write(old::flat_tree_file(&vault.root), "mine").unwrap();
        let err = vault.migrate().unwrap_err();
        assert!(err.contains("tree.toml") && err.contains("nothing was moved"), "{err}");
        assert_eq!(fs::read_to_string(old::flat_tree_file(&vault.root)).unwrap(), "mine");
        assert!(old::tree_file(&vault.root).is_file(), ".cerbo/tree.toml stays");
        assert!(!layout::config_file(&vault.root).exists(), "no cerbo.toml written");
        assert!(!layout::objects_dir(&vault.root).exists() || is_empty_dir(&layout::objects_dir(&vault.root)));
    }

    // ── A leftover `<root>/tree.toml` on open ──

    fn flat_vault() -> (TempDir, crate::CerboContext) {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v");
        layout::make_test_vault(&root);
        let ctx = crate::CerboContext { config_dir: root, cache_dir: tmp.path().join("cache") };
        (tmp, ctx)
    }

    fn view_file(ctx: &crate::CerboContext) -> PathBuf {
        crate::tree::layout_path(ctx).unwrap().expect("the test vault has an id")
    }

    /// Spec scenario "Flat vault from an earlier build".
    #[test]
    fn open_moves_a_leftover_tree_toml() {
        let (_tmp, ctx) = flat_vault();
        let file = old::flat_tree_file(&ctx.config_dir);
        fs::write(&file, "pinned = [\"projects/2026\"]\n\n[order]\n\"\" = [\"projects/\"]\n").unwrap();
        assert_eq!(move_flat_tree_file(&ctx).unwrap(), None);
        assert!(!file.exists(), "the file is gone");
        let layout = crate::tree::tree_layout(&ctx).unwrap();
        assert_eq!(layout.pinned, vec!["projects/2026".to_string()]);
        assert_eq!(layout.order[""], vec!["projects/".to_string()]);
        assert!(crate::tree::is_default_view_meta(&view_file(&ctx).with_file_name(layout::META_FILE)));
        // A second open has nothing to do.
        assert_eq!(move_flat_tree_file(&ctx).unwrap(), None);
    }

    #[test]
    fn open_leaves_the_file_when_the_object_exists() {
        let (_tmp, ctx) = flat_vault();
        crate::tree::folder_create(&ctx, "inbox").unwrap();
        let view_before = fs::read(view_file(&ctx)).unwrap();
        let file = old::flat_tree_file(&ctx.config_dir);
        fs::write(&file, "pinned = [\"old\"]\n").unwrap();
        let warning = move_flat_tree_file(&ctx).unwrap().expect("a warning");
        assert!(warning.contains(&file.display().to_string()), "{warning}");
        assert_eq!(fs::read_to_string(&file).unwrap(), "pinned = [\"old\"]\n", "file unchanged");
        assert_eq!(fs::read(view_file(&ctx)).unwrap(), view_before, "the object wins");
        assert_eq!(crate::tree::tree_layout(&ctx).unwrap().pinned, vec!["inbox".to_string()]);
    }

    #[test]
    fn open_does_not_move_a_broken_file() {
        let (_tmp, ctx) = flat_vault();
        let file = old::flat_tree_file(&ctx.config_dir);
        fs::write(&file, "pinned = 137\n").unwrap();
        let err = move_flat_tree_file(&ctx).unwrap_err();
        assert!(err.contains(&file.display().to_string()) && err.contains("not moved"), "{err}");
        assert_eq!(fs::read_to_string(&file).unwrap(), "pinned = 137\n");
        assert!(!view_file(&ctx).parent().unwrap().exists(), "no object written");
    }

    #[cfg(unix)]
    #[test]
    fn open_does_not_read_a_symlinked_tree_toml() {
        let (tmp, ctx) = flat_vault();
        let outside = tmp.path().join("outside.toml");
        fs::write(&outside, "pinned = [\"secret\"]\n").unwrap();
        let file = old::flat_tree_file(&ctx.config_dir);
        std::os::unix::fs::symlink(&outside, &file).unwrap();
        let err = move_flat_tree_file(&ctx).unwrap_err();
        assert!(err.contains(&file.display().to_string()) && err.contains("not moved"), "{err}");
        assert!(file.symlink_metadata().unwrap().file_type().is_symlink());
        assert!(!view_file(&ctx).parent().unwrap().exists(), "no object written");
    }

    #[test]
    fn open_without_a_leftover_writes_nothing() {
        let (_tmp, ctx) = flat_vault();
        let before = snapshot(&ctx.config_dir);
        assert_eq!(move_flat_tree_file(&ctx).unwrap(), None);
        assert_eq!(snapshot(&ctx.config_dir), before);
    }

    #[test]
    fn open_ignores_an_old_layout_vault() {
        let vault = OldVault::new(1);
        fs::write(old::flat_tree_file(&vault.root), "pinned = [\"x\"]\n").unwrap();
        let before = snapshot(&vault.root);
        let ctx = crate::CerboContext { config_dir: vault.root.clone(), cache_dir: vault.cache() };
        assert_eq!(move_flat_tree_file(&ctx).unwrap(), None);
        assert_eq!(snapshot(&vault.root), before);
    }

    #[test]
    fn check_is_none_for_a_flat_vault() {
        let tmp = TempDir::new().unwrap();
        layout::make_test_vault(tmp.path());
        assert_eq!(check(tmp.path()), None);
    }
}
