//! The vault's sidebar layout (spec `vault-tree-layout`, design D1-D4 of
//! `add-sidebar-ordering`): the order of each folder's children and the
//! folders that exist without pages.
//!
//! It is stored in the "All notes" default view, a view object like any other
//! (spec `vault-tree-view`, design D1-D4 of `tree-layout-as-view`): its uuid is
//! the UUIDv5 of the vault id under [`DEFAULT_VIEW_NAMESPACE`], so every clone
//! writes the same `vault/<uuid>/`. Its `meta.ttl` is a `schema:ItemList`
//! named "All notes" with `cerbo:defaultView true` and no `schema:hasPart`;
//! its `view.toml` holds `all_pages = true`, `pinned` and `order`.
//!
//! Folders are still derived from page paths; the layout only adds pinned
//! folders and an order on top. Reading never creates the object: a vault
//! without it looks as before. The first layout write creates it.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::CerboContext;
use crate::object::{tree_objects, ObjectEntry, ObjectMeta, ObjectType};

/// The UUIDv5 namespace of default view uuids (design D1). Never change it:
/// every existing vault's default view object is named by it.
pub const DEFAULT_VIEW_NAMESPACE: Uuid = Uuid::from_u128(0xae690d5f_ea3b_42c9_8cbf_3050f86e6fc5);
/// The default view's title.
pub const DEFAULT_VIEW_TITLE: &str = "All notes";
/// The `meta.ttl` predicate (`cerbo:defaultView true`) that marks the default view.
pub const DEFAULT_VIEW_PREDICATE: &str = "defaultView";

const HEADER: &str = "# Sidebar layout of All notes, written by Cerbo. Safe to edit by hand.\n\
# all_pages: this view shows every page, placed by its virtualPath.\n\
# pinned: folders that exist even with no page in them.\n\
# order: per folder (\"\" is the root), its children in display order;\n\
# a page is its UUID, a folder is its name followed by \"/\".\n\n";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TreeLayout {
    pub pinned: Vec<String>,
    pub order: BTreeMap<String, Vec<String>>,
}

/// The default view's `view.toml` (design D2). `node` is read only to refuse
/// it: the default view has no nodes.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct DefaultViewFile {
    all_pages: bool,
    pinned: Vec<String>,
    order: BTreeMap<String, Vec<String>>,
    #[serde(skip_serializing)]
    node: Vec<toml::Value>,
}

/// One node of the ordered tree (D2), as `cerbo folder list --json` prints it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum TreeNode {
    Folder { name: String, path: String, pinned: bool, children: Vec<TreeNode> },
    Page { uuid: String, title: String },
    /// An object without a `page.md` (an attachment, a database): it opens in
    /// its viewer, not the page editor (spec `object-tree`).
    Object {
        uuid: String,
        title: String,
        #[serde(rename = "objectType")]
        object_type: ObjectType,
    },
}

// ── The default view object ─────────────────────────────────────────────────

/// The default view's uuid for the vault with id `vault_id`: UUIDv5 of the
/// hyphenated id under [`DEFAULT_VIEW_NAMESPACE`] (design D1).
pub fn default_view_uuid_for(vault_id: &str) -> String {
    use sha1::{Digest, Sha1};
    let id = Uuid::parse_str(vault_id).map(|u| u.hyphenated().to_string()).unwrap_or_else(|_| vault_id.to_string());
    let mut hasher = Sha1::new();
    hasher.update(DEFAULT_VIEW_NAMESPACE.as_bytes());
    hasher.update(id.as_bytes());
    let digest = hasher.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    uuid::Builder::from_sha1_bytes(bytes).into_uuid().hyphenated().to_string()
}

/// The default view's uuid of the vault at `ctx`, or `None` when its
/// `cerbo.toml` has no id (no default view can exist there). A `cerbo.toml`
/// that does not parse is an error naming it.
pub fn default_view_uuid(ctx: &CerboContext) -> Result<Option<String>, String> {
    let Some(file) = crate::cerbo_toml::CerboToml::read(&ctx.config_dir)? else { return Ok(None) };
    Ok(file.id()?.map(|id| default_view_uuid_for(&id)))
}

/// [`default_view_uuid`] for a write, which needs the id.
fn require_default_view_uuid(ctx: &CerboContext) -> Result<String, String> {
    default_view_uuid(ctx)?.ok_or_else(|| {
        format!(
            "cannot store the sidebar layout: {} has no vault id",
            crate::layout::config_file(&ctx.config_dir).display()
        )
    })
}

/// Whether `uuid` names the default view of the vault at `ctx`.
pub fn is_default_view(ctx: &CerboContext, uuid: &str) -> bool {
    let Ok(id) = Uuid::parse_str(uuid) else { return false };
    matches!(default_view_uuid(ctx), Ok(Some(d)) if d == id.hyphenated().to_string())
}

/// Refuse a change to the default view, failing closed: when `cerbo.toml`
/// cannot be read, an object whose `meta.ttl` carries `cerbo:defaultView true`
/// is still refused (spec "Default view is protected"), with the read error.
pub fn refuse_default_view(ctx: &CerboContext, uuid: &str, refusal: &str) -> Result<(), String> {
    let Ok(id) = Uuid::parse_str(uuid) else { return Ok(()) };
    let id = id.hyphenated().to_string();
    match default_view_uuid(ctx) {
        Ok(Some(d)) if d == id => Err(refusal.to_string()),
        Ok(_) => Ok(()),
        Err(e) => {
            let meta = crate::layout::object_dir(&ctx.config_dir, &id).join("meta.ttl");
            if is_default_view_meta(&meta) { Err(format!("{refusal}: {e}")) } else { Ok(()) }
        }
    }
}

/// Whether the `meta.ttl` at `meta_path` carries `cerbo:defaultView true`
/// (design D2), so a reader can tell a default view apart without the vault id.
pub fn is_default_view_meta(meta_path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(meta_path) else { return false };
    let Ok(triples) = crate::rdf::parse(&text) else { return false };
    let predicate = crate::rdf::cerbo(DEFAULT_VIEW_PREDICATE);
    triples.iter().any(|t| {
        t.predicate == predicate
            && matches!(&t.object, oxrdf::Term::Literal(l) if l.value() == "true")
    })
}

/// `vault/<uuid>/view.toml` of the default view, or `None` when the vault has no id.
pub fn layout_path(ctx: &CerboContext) -> Result<Option<PathBuf>, String> {
    Ok(default_view_uuid(ctx)?.map(|uuid| default_view_file(&ctx.config_dir, &uuid)))
}

fn default_view_file(root: &Path, uuid: &str) -> PathBuf {
    crate::layout::object_dir(root, uuid).join(crate::layout::VIEW_FILE)
}

/// Read the layout. A missing object or `view.toml` is an empty layout, and
/// nothing is written (spec "Written on first layout change"); a file that
/// does not parse, or that has nodes, is an error naming it, and callers then
/// write nothing.
pub fn tree_layout(ctx: &CerboContext) -> Result<TreeLayout, String> {
    let Some(path) = layout_path(ctx)? else { return Ok(TreeLayout::default()) };
    read_layout_file(&path)
}

fn read_layout_file(path: &Path) -> Result<TreeLayout, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let file: DefaultViewFile =
                toml::from_str(&text).map_err(|e| format!("cannot parse {}: {e}", path.display()))?;
            if !file.node.is_empty() {
                return Err(format!(
                    "cannot read {}: the default view (all_pages = true) cannot have nodes",
                    path.display()
                ));
            }
            if !file.all_pages {
                // Spec "Default view object": its view.toml holds all_pages = true.
                return Err(format!(
                    "cannot read {}: the default view must hold all_pages = true",
                    path.display()
                ));
            }
            let mut layout = TreeLayout { pinned: file.pinned, order: file.order };
            // Hand edits may leave paths no folder can have; skip them like stale entries.
            layout.pinned.retain(|p| validate_folder(p).is_ok());
            Ok(layout)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(TreeLayout::default()),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// Write the layout with pinned paths sorted and deduplicated, duplicate
/// entries dropped (first one wins) and empty lists removed. The first write
/// creates the default view object: `meta.ttl` first, then `view.toml`, each
/// atomically (design D3). A layout left empty keeps the object.
fn write_layout(ctx: &CerboContext, layout: &TreeLayout) -> Result<(), String> {
    let clean = cleaned(layout.clone());

    let uuid = require_default_view_uuid(ctx)?;
    if !ctx.config_dir.is_dir() {
        return Err(format!("Vault is gone: {} does not exist", ctx.config_dir.display()));
    }
    write_default_view(&ctx.config_dir, &uuid, &clean)?;
    crate::object::sync_index(ctx, &uuid);
    Ok(())
}

/// Write `layout` as the default view object `uuid` of the vault at `root`:
/// `meta.ttl` first when it is missing, then `view.toml`, each atomically
/// (design D3). Writing the same layout twice gives the same files, so a
/// rerun after a crash finishes the job. The semantic index is not touched.
pub(crate) fn write_default_view(root: &Path, uuid: &str, layout: &TreeLayout) -> Result<(), String> {
    let dir = crate::layout::object_dir(root, uuid);
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let meta_path = dir.join(crate::layout::META_FILE);
    if !meta_path.exists() {
        write_default_view_meta(&meta_path, uuid)?;
    }

    let file = DefaultViewFile {
        all_pages: true,
        pinned: layout.pinned.clone(),
        order: layout.order.clone(),
        node: Vec::new(),
    };
    let body = toml::to_string(&file).map_err(|e| format!("cannot encode tree layout: {e}"))?;
    let path = dir.join(crate::layout::VIEW_FILE);
    crate::fsio::write_atomic_str(&path, &format!("{HEADER}{body}"))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Read a `tree.toml` of earlier builds (`pinned` and `order`, the shape the
/// default view's `view.toml` keeps). Only moving it into the default view
/// reads it (spec "No tree.toml"). A file that does not parse is an error
/// naming it; pinned paths no folder can have are dropped, as on every read.
pub(crate) fn read_old_tree_file(path: &Path) -> Result<TreeLayout, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut layout: TreeLayout =
        toml::from_str(&text).map_err(|e| format!("cannot parse {}: {e}", path.display()))?;
    layout.pinned.retain(|p| validate_folder(p).is_ok());
    Ok(cleaned(layout))
}

/// `layout` with pinned paths sorted and deduplicated, duplicate entries
/// dropped (first one wins) and empty lists removed.
fn cleaned(mut layout: TreeLayout) -> TreeLayout {
    layout.pinned.sort();
    layout.pinned.dedup();
    for list in layout.order.values_mut() {
        let mut seen = BTreeSet::new();
        list.retain(|e| seen.insert(e.clone()));
    }
    layout.order.retain(|_, list| !list.is_empty());
    layout
}

/// The default view's `meta.ttl`: `schema:ItemList`, "All notes",
/// `cerbo:defaultView true`, no `schema:hasPart` (design D2).
fn write_default_view_meta(meta_path: &Path, uuid: &str) -> Result<(), String> {
    let now = chrono::Utc::now().to_rfc3339();
    let meta = ObjectMeta {
        object_type: ObjectType::View,
        title: DEFAULT_VIEW_TITLE.to_string(),
        created: now.clone(),
        modified: now,
        original_url: None,
        mime_type: None,
        slug: None,
        virtual_path: None,
    };
    let marker = oxrdf::Triple::new(
        crate::rdf::object_iri(uuid),
        crate::rdf::cerbo(DEFAULT_VIEW_PREDICATE),
        oxrdf::Term::from(oxrdf::Literal::from(true)),
    );
    crate::fsio::write_atomic_str(meta_path, &meta.to_turtle_with(uuid, &[marker]))
        .map_err(|e| format!("cannot write {}: {e}", meta_path.display()))
}

// ── Paths and entries ───────────────────────────────────────────────────────

fn validate_folder(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("folder path must not be empty".into());
    }
    crate::vault::validate_virtual_path(path).map_err(|e| format!("invalid folder path {path:?}: {e}"))
}

/// The parent folder of `path` (`""` for a top-level folder) and its last segment.
fn split_parent(path: &str) -> (&str, &str) {
    match path.rsplit_once('/') {
        Some((parent, name)) => (parent, name),
        None => ("", path),
    }
}

fn is_at_or_under(path: &str, prefix: &str) -> bool {
    path == prefix || path.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('/'))
}

fn folder_entry(name: &str) -> String {
    format!("{name}/")
}

/// Whether `entry` is a page UUID or a valid folder segment followed by `/`.
fn valid_entry(entry: &str) -> bool {
    match entry.strip_suffix('/') {
        Some(name) => !name.is_empty() && !name.contains('/') && crate::vault::validate_virtual_path(name).is_ok(),
        None => uuid::Uuid::parse_str(entry).is_ok(),
    }
}

/// Turn a user-typed entry into its stored form: a page UUID stays as is, a
/// folder name gets its trailing `/` (`notes` and `notes/` both name a child
/// folder). Used by `cerbo folder order`.
pub fn normalize_entry(entry: &str) -> String {
    if uuid::Uuid::parse_str(entry).is_ok() || entry.ends_with('/') {
        entry.to_string()
    } else {
        format!("{entry}/")
    }
}

/// Every folder in the tree: page paths, pinned paths, and their ancestors.
fn all_folders(pages: &[ObjectEntry], layout: &TreeLayout) -> BTreeSet<String> {
    let mut folders = BTreeSet::new();
    let paths = pages.iter().filter_map(|p| p.virtual_path.as_deref()).chain(layout.pinned.iter().map(String::as_str));
    for path in paths {
        let mut end = 0;
        for segment in path.split('/') {
            end += segment.len();
            folders.insert(path[..end].to_string());
            end += 1;
        }
    }
    folders
}

fn page_folder(page: &ObjectEntry) -> &str {
    page.virtual_path.as_deref().unwrap_or("")
}

/// The entry keys of `parent`'s existing children.
fn child_keys(parent: &str, pages: &[ObjectEntry], folders: &BTreeSet<String>) -> BTreeSet<String> {
    let mut keys: BTreeSet<String> = pages.iter().filter(|p| page_folder(p) == parent).map(|p| p.uuid.clone()).collect();
    for folder in folders {
        let (folder_parent, name) = split_parent(folder);
        if folder_parent == parent {
            keys.insert(folder_entry(name));
        }
    }
    keys
}

// ── Display order (D2) ──────────────────────────────────────────────────────

/// The ordered tree: listed children first in list order, then the rest with
/// folders before pages, each by name or title in `compare_names` order.
pub fn folder_tree(ctx: &CerboContext) -> Result<Vec<TreeNode>, String> {
    let layout = tree_layout(ctx)?;
    let pages = tree_objects(ctx)?;
    Ok(build_tree(&pages, &layout))
}

pub fn build_tree(pages: &[ObjectEntry], layout: &TreeLayout) -> Vec<TreeNode> {
    let folders = all_folders(pages, layout);
    let pinned: BTreeSet<&str> = layout.pinned.iter().map(String::as_str).collect();
    build_level("", pages, layout, &folders, &pinned)
}

fn build_level(
    parent: &str,
    pages: &[ObjectEntry],
    layout: &TreeLayout,
    folders: &BTreeSet<String>,
    pinned: &BTreeSet<&str>,
) -> Vec<TreeNode> {
    let mut children: Vec<(String, TreeNode)> = Vec::new();
    for folder in folders {
        let (folder_parent, name) = split_parent(folder);
        if folder_parent != parent {
            continue;
        }
        let node = TreeNode::Folder {
            name: name.to_string(),
            path: folder.clone(),
            pinned: pinned.contains(folder.as_str()),
            children: build_level(folder, pages, layout, folders, pinned),
        };
        children.push((folder_entry(name), node));
    }
    for page in pages.iter().filter(|p| page_folder(p) == parent) {
        let node = if page.has_page {
            TreeNode::Page { uuid: page.uuid.clone(), title: page.title.clone() }
        } else {
            TreeNode::Object { uuid: page.uuid.clone(), title: page.title.clone(), object_type: page.object_type }
        };
        children.push((page.uuid.clone(), node));
    }
    children.sort_by(|(_, a), (_, b)| default_order(a, b));
    apply_order(children, layout.order.get(parent))
}

fn default_order(a: &TreeNode, b: &TreeNode) -> Ordering {
    let key = |n: &TreeNode| match n {
        TreeNode::Folder { name, .. } => (0, name.clone(), String::new()),
        TreeNode::Page { uuid, title } | TreeNode::Object { uuid, title, .. } => (1, title.clone(), uuid.clone()),
    };
    let (rank_a, name_a, uuid_a) = key(a);
    let (rank_b, name_b, uuid_b) = key(b);
    rank_a.cmp(&rank_b).then_with(|| compare_names(&name_a, &name_b)).then_with(|| uuid_a.cmp(&uuid_b))
}

/// The default order of two names or titles. Letter case is ignored and a run
/// of ASCII digits counts as a number, so "Page 2" comes before "Page 10";
/// everything else goes by Unicode code point. Names equal that way fall back
/// to plain code point order. It depends on no locale, and `compareNames` in
/// `src/lib/page-tree.ts` is the same rule: change both together.
pub fn compare_names(a: &str, b: &str) -> Ordering {
    let (la, lb): (Vec<char>, Vec<char>) = (a.to_lowercase().chars().collect(), b.to_lowercase().chars().collect());
    let digits = |s: &[char], from: usize| s[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let (mut i, mut j) = (0, 0);
    while i < la.len() && j < lb.len() {
        if la[i].is_ascii_digit() && lb[j].is_ascii_digit() {
            let (end_a, end_b) = (i + digits(&la, i), j + digits(&lb, j));
            // Without leading zeros the longer number is the larger one.
            while i < end_a - 1 && la[i] == '0' {
                i += 1;
            }
            while j < end_b - 1 && lb[j] == '0' {
                j += 1;
            }
            let by_value = (end_a - i).cmp(&(end_b - j)).then_with(|| la[i..end_a].cmp(&lb[j..end_b]));
            if by_value != Ordering::Equal {
                return by_value;
            }
            (i, j) = (end_a, end_b);
        } else if la[i] != lb[j] {
            return la[i].cmp(&lb[j]);
        } else {
            i += 1;
            j += 1;
        }
    }
    (la.len() - i).cmp(&(lb.len() - j)).then_with(|| a.cmp(b))
}

fn apply_order(mut children: Vec<(String, TreeNode)>, list: Option<&Vec<String>>) -> Vec<TreeNode> {
    let mut ordered = Vec::with_capacity(children.len());
    for entry in list.into_iter().flatten() {
        if let Some(i) = children.iter().position(|(key, _)| key == entry) {
            ordered.push(children.remove(i).1);
        }
    }
    ordered.extend(children.into_iter().map(|(_, node)| node));
    ordered
}

// ── Mutations ───────────────────────────────────────────────────────────────

/// Pin a new folder (spec "Pinned folders"). Fails when it already exists.
pub fn folder_create(ctx: &CerboContext, path: &str) -> Result<(), String> {
    validate_folder(path)?;
    let mut layout = tree_layout(ctx)?;
    let pages = tree_objects(ctx)?;
    if all_folders(&pages, &layout).contains(path) {
        return Err(format!("folder already exists: {path}"));
    }
    layout.pinned.push(path.to_string());
    write_layout(ctx, &layout)
}

/// Delete an empty folder (spec "Folder delete").
pub fn folder_delete(ctx: &CerboContext, path: &str) -> Result<(), String> {
    validate_folder(path)?;
    let mut layout = tree_layout(ctx)?;
    let pages = tree_objects(ctx)?;
    let inside = pages.iter().filter(|p| is_at_or_under(page_folder(p), path)).count();
    if inside > 0 {
        return Err(format!("folder is not empty: {path} ({inside} objects)"));
    }
    if !all_folders(&pages, &layout).contains(path) {
        return Err(format!("folder not found: {path}"));
    }
    layout.pinned.retain(|p| !is_at_or_under(p, path));
    layout.order.retain(|key, _| !is_at_or_under(key, path));
    let (parent, name) = split_parent(path);
    if let Some(list) = layout.order.get_mut(parent) {
        list.retain(|e| *e != folder_entry(name));
    }
    write_layout(ctx, &layout)
}

/// Replace the order of `parent`'s children (`""` is the root). Entries that
/// name no existing child, and duplicates, are dropped; a malformed entry
/// fails before anything is written. Returns the stored list.
pub fn folder_set_order(ctx: &CerboContext, parent: &str, entries: Vec<String>) -> Result<Vec<String>, String> {
    if !parent.is_empty() {
        validate_folder(parent)?;
    }
    if let Some(bad) = entries.iter().find(|e| !valid_entry(e)) {
        return Err(format!("invalid order entry {bad:?}: expected a page UUID or a folder name followed by \"/\""));
    }
    let mut layout = tree_layout(ctx)?;
    let pages = tree_objects(ctx)?;
    let folders = all_folders(&pages, &layout);
    if !parent.is_empty() && !folders.contains(parent) {
        return Err(format!("folder not found: {parent}"));
    }
    let existing = child_keys(parent, &pages, &folders);
    let mut seen = BTreeSet::new();
    let list: Vec<String> = entries.into_iter().filter(|e| existing.contains(e) && seen.insert(e.clone())).collect();
    layout.order.insert(parent.to_string(), list.clone());
    write_layout(ctx, &layout)?;
    Ok(list)
}

/// Check that the layout can be read before a folder rename writes pages, so
/// a broken file fails the rename up front instead of halfway.
pub(crate) fn check_readable(ctx: &CerboContext) -> Result<(), String> {
    tree_layout(ctx).map(|_| ())
}

/// After a folder rename: carry pins and order lists to the new prefix and
/// fix the folder's entry in its parent's list (spec "Folder rename keeps the
/// layout"). Writes only when something changed.
pub(crate) fn rename_layout_prefix(ctx: &CerboContext, old: &str, new: &str) -> Result<(), String> {
    let mut layout = tree_layout(ctx)?;
    if rename_prefix(&mut layout, old, new) {
        write_layout(ctx, &layout)?;
    }
    Ok(())
}

fn rename_prefix(layout: &mut TreeLayout, old: &str, new: &str) -> bool {
    let before = layout.clone();
    let map = |p: &str| -> Option<String> {
        if p == old {
            Some(new.to_string())
        } else {
            p.strip_prefix(old).and_then(|rest| rest.strip_prefix('/')).map(|rest| format!("{new}/{rest}"))
        }
    };

    for p in layout.pinned.iter_mut() {
        if let Some(moved) = map(p) {
            *p = moved;
        }
    }

    // Renaming onto an existing folder merges: its own list keeps its place,
    // so unmoved keys go in first and the moved lists extend them.
    let order = std::mem::take(&mut layout.order);
    let (moved, kept): (Vec<_>, Vec<_>) = order.into_iter().partition(|(key, _)| map(key).is_some());
    layout.order.extend(kept);
    for (key, list) in moved {
        let key = map(&key).unwrap_or(key);
        layout.order.entry(key).or_default().extend(list);
    }

    let (old_parent, old_name) = split_parent(old);
    let (new_parent, new_name) = split_parent(new);
    if let Some(list) = layout.order.get_mut(old_parent) {
        let old_entry = folder_entry(old_name);
        if old_parent == new_parent {
            let new_entry = folder_entry(new_name);
            let already = list.contains(&new_entry);
            if let Some(i) = list.iter().position(|e| *e == old_entry) {
                if already {
                    list.remove(i);
                } else {
                    list[i] = new_entry;
                }
            }
        } else {
            list.retain(|e| *e != old_entry);
        }
    }
    *layout != before
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use crate::page::{page_create, page_update_virtual_path};

    fn ctx() -> (tempfile::TempDir, CerboContext) {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().to_path_buf();
        crate::layout::make_test_vault(&dir);
        (tmp, CerboContext { config_dir: dir.clone(), cache_dir: dir.join("cache") })
    }

    /// `vault/<uuid>/view.toml` of the default view.
    fn layout_file(ctx: &CerboContext) -> PathBuf {
        layout_path(ctx).unwrap().unwrap()
    }

    /// Write the default view's `view.toml` by hand, as a user would.
    fn write_layout_file(ctx: &CerboContext, text: &str) {
        let path = layout_file(ctx);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn page(ctx: &CerboContext, title: &str, path: Option<&str>) -> String {
        let uuid = page_create(ctx, title.to_string()).unwrap();
        if let Some(p) = path {
            page_update_virtual_path(ctx, uuid.clone(), Some(p.to_string())).unwrap();
        }
        uuid
    }

    fn meta(uuid: &str, title: &str, path: Option<&str>) -> ObjectEntry {
        ObjectEntry {
            uuid: uuid.into(),
            title: title.into(),
            object_type: ObjectType::Product,
            virtual_path: path.map(str::to_string),
            has_page: true,
            file: None,
        }
    }

    /// Row labels of the tree, depth-first: folders as `name/`, pages by title,
    /// other objects by title and `[type]`.
    fn labels(nodes: &[TreeNode]) -> Vec<String> {
        let mut out = Vec::new();
        for n in nodes {
            match n {
                TreeNode::Folder { name, children, .. } => {
                    out.push(format!("{name}/"));
                    out.extend(labels(children).into_iter().map(|l| format!("  {l}")));
                }
                TreeNode::Page { title, .. } => out.push(title.clone()),
                TreeNode::Object { title, object_type, .. } => out.push(format!("{title} [{}]", object_type.as_str())),
            }
        }
        out
    }

    const A: &str = "00000000-0000-4000-8000-00000000000a";
    const B: &str = "00000000-0000-4000-8000-00000000000b";
    const Z: &str = "00000000-0000-4000-8000-00000000000f";
    const GONE: &str = "00000000-0000-4000-8000-000000000137";

    // ── Default view object ──

    const VAULT_ID: &str = "00000000-0000-4000-8000-000000000137";

    #[test]
    fn the_uuid_is_uuid_v5_of_the_vault_id() {
        // The same SHA-1 construction as RFC 9562's v5 (checked on the DNS
        // namespace vector), so another implementation can compute it.
        let dns = Uuid::parse_str("6ba7b810-9dad-11d1-80b4-00c04fd430c8").unwrap();
        use sha1::{Digest, Sha1};
        let mut h = Sha1::new();
        h.update(dns.as_bytes());
        h.update(b"www.example.com");
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&h.finalize()[..16]);
        assert_eq!(uuid::Builder::from_sha1_bytes(bytes).into_uuid().to_string(), "2ed6657d-e927-568b-95e1-2665a8aea6a2");

        let uuid = default_view_uuid_for(VAULT_ID);
        assert_eq!(Uuid::parse_str(&uuid).unwrap().get_version_num(), 5);
        assert_eq!(uuid, default_view_uuid_for(VAULT_ID), "same vault id, same uuid");
        assert_eq!(uuid, default_view_uuid_for(&VAULT_ID.to_uppercase()), "the id is normalised");
        assert_ne!(uuid, default_view_uuid_for("00000000-0000-4000-8000-000000000138"));
    }

    #[test]
    fn two_clones_write_the_same_object() {
        // Spec "Same uuid on every clone".
        let (_a, one) = ctx();
        let (_b, two) = ctx();
        folder_create(&one, "inbox").unwrap();
        folder_create(&two, "projects").unwrap();
        let rel = |c: &CerboContext| layout_file(c).strip_prefix(&c.config_dir).unwrap().to_path_buf();
        assert_eq!(rel(&one), rel(&two));
        assert!(layout_file(&one).is_file() && layout_file(&two).is_file());
        assert_eq!(default_view_uuid(&one).unwrap().unwrap(), default_view_uuid_for(VAULT_ID));
    }

    #[test]
    fn first_folder_writes_the_object_files() {
        // Spec "File content".
        let (_tmp, ctx) = ctx();
        folder_create(&ctx, "projects/2026").unwrap();
        let uuid = default_view_uuid(&ctx).unwrap().unwrap();
        let dir = crate::layout::object_dir(&ctx.config_dir, &uuid);
        let view = std::fs::read_to_string(dir.join("view.toml")).unwrap();
        assert!(view.contains("all_pages = true"), "{view}");
        assert!(view.contains("pinned = [\"projects/2026\"]"), "{view}");

        let meta_path = dir.join("meta.ttl");
        let meta = ObjectMeta::read_from_file(&meta_path).unwrap();
        assert_eq!((meta.object_type, meta.title.as_str()), (ObjectType::View, "All notes"));
        assert!(is_default_view_meta(&meta_path));
        let ttl = std::fs::read_to_string(&meta_path).unwrap();
        assert!(!ttl.contains("hasPart"), "{ttl}");
        assert!(!dir.join("page.md").exists());
        // Not a page, and no tree.toml anywhere.
        assert!(tree_objects(&ctx).unwrap().is_empty());
        assert!(!ctx.config_dir.join("tree.toml").exists());
    }

    #[test]
    fn reading_writes_nothing() {
        // Spec "Read-only vault stays unchanged".
        let (_tmp, ctx) = ctx();
        page(&ctx, "Own", Some("notes"));
        let before: Vec<_> = walkdir::WalkDir::new(crate::layout::objects_dir(&ctx.config_dir))
            .into_iter()
            .map(|e| e.unwrap().path().to_path_buf())
            .collect();
        assert_eq!(tree_layout(&ctx).unwrap(), TreeLayout::default());
        assert_eq!(labels(&folder_tree(&ctx).unwrap()), vec!["notes/", "  Own"]);
        let after: Vec<_> = walkdir::WalkDir::new(crate::layout::objects_dir(&ctx.config_dir))
            .into_iter()
            .map(|e| e.unwrap().path().to_path_buf())
            .collect();
        assert_eq!(before, after);
        assert!(!layout_file(&ctx).parent().unwrap().exists());
    }

    #[test]
    fn an_empty_layout_keeps_the_object() {
        let (_tmp, ctx) = ctx();
        folder_create(&ctx, "inbox").unwrap();
        folder_delete(&ctx, "inbox").unwrap();
        assert!(layout_file(&ctx).is_file());
        assert_eq!(tree_layout(&ctx).unwrap(), TreeLayout::default());
    }

    #[test]
    fn a_later_write_keeps_meta_ttl() {
        let (_tmp, ctx) = ctx();
        folder_create(&ctx, "inbox").unwrap();
        let meta_path = layout_file(&ctx).with_file_name("meta.ttl");
        let before = std::fs::read_to_string(&meta_path).unwrap();
        folder_create(&ctx, "later").unwrap();
        assert_eq!(std::fs::read_to_string(&meta_path).unwrap(), before);
    }

    #[test]
    fn nodes_in_the_default_view_are_an_error_naming_the_file() {
        let (_tmp, ctx) = ctx();
        write_layout_file(&ctx, "all_pages = true\n\n[[node]]\nkind = \"page\"\nuuid = \"x\"\n");
        let err = tree_layout(&ctx).unwrap_err();
        assert!(err.contains(&layout_file(&ctx).display().to_string()) && err.contains("nodes"), "{err}");
        assert!(folder_create(&ctx, "inbox").is_err());
    }

    #[test]
    fn a_default_view_without_all_pages_is_an_error_naming_the_file() {
        for text in ["pinned = [\"inbox\"]\n", "all_pages = false\npinned = [\"inbox\"]\n"] {
            let (_tmp, ctx) = ctx();
            write_layout_file(&ctx, text);
            let err = tree_layout(&ctx).unwrap_err();
            assert!(err.contains(&layout_file(&ctx).display().to_string()) && err.contains("all_pages"), "{err}");
            assert!(folder_create(&ctx, "other").is_err());
            assert_eq!(std::fs::read_to_string(layout_file(&ctx)).unwrap(), text, "file unchanged");
        }
    }

    #[test]
    fn a_vault_without_an_id_reads_empty_and_refuses_writes() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(crate::layout::objects_dir(&dir)).unwrap();
        let ctx = CerboContext { config_dir: dir.clone(), cache_dir: dir.join("cache") };
        assert_eq!(tree_layout(&ctx).unwrap(), TreeLayout::default());
        assert!(folder_create(&ctx, "inbox").unwrap_err().contains("cerbo.toml"));
        assert_eq!(std::fs::read_dir(crate::layout::objects_dir(&dir)).unwrap().count(), 0);
    }

    #[test]
    fn every_page_shows_whatever_the_order_lists_name() {
        // Spec "Page not named in any order list".
        let pages: Vec<ObjectEntry> = (0..137)
            .map(|i| meta(&format!("00000000-0000-4000-8000-{i:012}"), &format!("Page {i}"), None))
            .collect();
        let layout = TreeLayout {
            order: BTreeMap::from([(String::new(), vec![pages[5].uuid.clone(), pages[7].uuid.clone()])]),
            ..Default::default()
        };
        let tree = build_tree(&pages, &layout);
        assert_eq!(tree.len(), 137);
        assert_eq!(labels(&tree)[..2], ["Page 5", "Page 7"]);
    }

    // ── File ──

    #[test]
    fn missing_file_is_an_empty_layout() {
        let (_tmp, ctx) = ctx();
        assert_eq!(tree_layout(&ctx).unwrap(), TreeLayout::default());
    }

    #[test]
    fn layout_round_trips_sorted_and_deduplicated() {
        let (_tmp, ctx) = ctx();
        let layout = TreeLayout {
            pinned: vec!["zeta".into(), "alpha".into(), "zeta".into()],
            order: BTreeMap::from([
                ("notes".into(), vec![A.into(), B.into(), A.into()]),
                ("empty".into(), vec![]),
                (String::new(), vec!["notes/".into()]),
            ]),
        };
        write_layout(&ctx, &layout).unwrap();
        let read = tree_layout(&ctx).unwrap();
        assert_eq!(read.pinned, vec!["alpha", "zeta"]);
        assert_eq!(read.order.get("notes").unwrap(), &vec![A.to_string(), B.to_string()]);
        assert!(!read.order.contains_key("empty"));
        assert_eq!(read.order.get("").unwrap(), &vec!["notes/".to_string()]);
        let text = std::fs::read_to_string(layout_file(&ctx)).unwrap();
        assert!(text.starts_with("# Sidebar layout of All notes"), "{text}");
        assert!(text.contains("all_pages = true"), "{text}");
    }

    #[test]
    fn broken_file_fails_and_is_left_unchanged() {
        let (_tmp, ctx) = ctx();
        let path = layout_file(&ctx);
        write_layout_file(&ctx, "order = [");
        let err = folder_create(&ctx, "inbox").unwrap_err();
        assert!(err.contains(&path.display().to_string()), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "order = [");
    }

    #[test]
    fn invalid_pinned_paths_are_skipped_on_read() {
        let (_tmp, ctx) = ctx();
        write_layout_file(&ctx, "all_pages = true\npinned = [\"\", \"/x\", \"a//b\", \"a/\", \"ok\"]\n");
        assert_eq!(tree_layout(&ctx).unwrap().pinned, vec!["ok"]);
        assert_eq!(labels(&folder_tree(&ctx).unwrap()), vec!["ok/"]);
    }

    // ── Display order ──

    #[test]
    fn without_a_layout_folders_come_first_then_titles_case_insensitively() {
        let pages = [meta(B, "beta", None), meta(A, "Alpha", None), meta(Z, "Own", Some("notes/rust"))];
        let tree = build_tree(&pages, &TreeLayout::default());
        assert_eq!(labels(&tree), vec!["notes/", "  rust/", "    Own", "Alpha", "beta"]);
    }

    /// The same table as in `src/lib/page-tree.test.ts`: each row is already in order.
    #[test]
    fn names_compare_without_case_and_with_numbers_by_value() {
        let rows: [&[&str]; 8] = [
            &["Alpha", "beta", "Gamma"],
            &["Page 2", "Page 10", "Page 137"],
            &["v002", "v02", "v2", "v3"],
            &["a", "a1", "a1b", "a2", "ab"],
            &["1", "9", "10", "a"],
            &["99999999999999999999998", "99999999999999999999999"],
            &["Page", "page", "Page 1"],
            &["z", "é", "я", "ё", "\u{e000}", "😀"],
        ];
        for row in rows {
            for (i, a) in row.iter().enumerate() {
                for (j, b) in row.iter().enumerate() {
                    assert_eq!(compare_names(a, b), i.cmp(&j), "{a:?} vs {b:?}");
                }
            }
        }
    }

    #[test]
    fn default_order_puts_numbered_titles_by_value() {
        let pages = [meta(B, "Page 10", None), meta(A, "page 2", None), meta(Z, "Page 1", None)];
        let tree = build_tree(&pages, &TreeLayout::default());
        assert_eq!(labels(&tree), vec!["Page 1", "page 2", "Page 10"]);
    }

    #[test]
    fn listed_children_come_first_then_the_rest_in_default_order() {
        // Spec "Listed children first": notes has rust/, Alpha, Beta; list = [Beta].
        let pages = [meta(A, "Alpha", Some("notes")), meta(B, "Beta", Some("notes")), meta(Z, "Own", Some("notes/rust"))];
        let layout = TreeLayout { order: BTreeMap::from([("notes".into(), vec![B.into()])]), ..Default::default() };
        let tree = build_tree(&pages, &layout);
        assert_eq!(labels(&tree), vec!["notes/", "  Beta", "  rust/", "    Own", "  Alpha"]);
    }

    #[test]
    fn stale_and_duplicate_entries_are_skipped() {
        let pages = [meta(A, "Home", None), meta(B, "Other", None)];
        let layout = TreeLayout {
            order: BTreeMap::from([(String::new(), vec![GONE.into(), B.into(), "gone/".into(), B.into(), A.into()])]),
            ..Default::default()
        };
        assert_eq!(labels(&build_tree(&pages, &layout)), vec!["Other", "Home"]);
    }

    #[test]
    fn pinned_folders_render_with_their_ancestors_even_when_empty() {
        let pages = [meta(A, "Home", None)];
        let layout = TreeLayout { pinned: vec!["projects/2026".into()], ..Default::default() };
        let tree = build_tree(&pages, &layout);
        assert_eq!(labels(&tree), vec!["projects/", "  2026/", "Home"]);
        let TreeNode::Folder { pinned, children, .. } = &tree[0] else { panic!() };
        assert!(!pinned, "the ancestor is derived, not pinned");
        assert!(matches!(&children[0], TreeNode::Folder { pinned: true, .. }));
    }

    #[test]
    fn a_folder_can_be_listed_before_a_page() {
        let pages = [meta(A, "Home", None), meta(B, "Own", Some("notes"))];
        let layout = TreeLayout { order: BTreeMap::from([(String::new(), vec![A.into(), "notes/".into()])]), ..Default::default() };
        assert_eq!(labels(&build_tree(&pages, &layout)), vec!["Home", "notes/", "  Own"]);
    }

    // ── Create / delete ──

    #[test]
    fn create_pins_an_empty_folder() {
        let (_tmp, ctx) = ctx();
        folder_create(&ctx, "projects/2026").unwrap();
        assert_eq!(tree_layout(&ctx).unwrap().pinned, vec!["projects/2026"]);
        assert_eq!(labels(&folder_tree(&ctx).unwrap()), vec!["projects/", "  2026/"]);
    }

    #[test]
    fn create_refuses_an_existing_folder() {
        let (_tmp, ctx) = ctx();
        page(&ctx, "Own", Some("notes/rust"));
        assert_eq!(folder_create(&ctx, "notes").unwrap_err(), "folder already exists: notes");
        folder_create(&ctx, "inbox").unwrap();
        assert_eq!(folder_create(&ctx, "inbox").unwrap_err(), "folder already exists: inbox");
    }

    #[test]
    fn create_refuses_an_invalid_path_without_writing() {
        let (_tmp, ctx) = ctx();
        for bad in ["a//b", "/a", "a/", "", "a/./b"] {
            assert!(folder_create(&ctx, bad).is_err(), "{bad:?}");
        }
        assert!(!layout_file(&ctx).exists());
    }

    #[test]
    fn delete_removes_pins_order_and_the_parent_entry() {
        let (_tmp, ctx) = ctx();
        let home = page(&ctx, "Home", None);
        folder_create(&ctx, "inbox").unwrap();
        folder_create(&ctx, "inbox/later").unwrap();
        folder_set_order(&ctx, "", vec!["inbox/".into(), home.clone()]).unwrap();
        folder_set_order(&ctx, "inbox", vec!["later/".into()]).unwrap();

        folder_delete(&ctx, "inbox").unwrap();
        let layout = tree_layout(&ctx).unwrap();
        assert!(layout.pinned.is_empty());
        assert_eq!(layout.order.get("").unwrap(), &vec![home]);
        assert!(!layout.order.contains_key("inbox"));
        assert_eq!(labels(&folder_tree(&ctx).unwrap()), vec!["Home"]);
    }

    #[test]
    fn delete_refuses_a_folder_with_pages() {
        let (_tmp, ctx) = ctx();
        for t in ["One", "Two", "Three"] {
            page(&ctx, t, Some("notes/deep"));
        }
        folder_create(&ctx, "inbox").unwrap();
        let before = std::fs::read_to_string(layout_file(&ctx)).unwrap();
        assert_eq!(folder_delete(&ctx, "notes").unwrap_err(), "folder is not empty: notes (3 objects)");
        assert_eq!(std::fs::read_to_string(layout_file(&ctx)).unwrap(), before);
    }

    #[test]
    fn delete_refuses_a_folder_holding_only_an_attachment() {
        let (_tmp, ctx) = ctx();
        let file = crate::object::attachment_add_bytes(&ctx, "map.png", b"png").unwrap();
        crate::object::object_move(&ctx, &file, Some("img".into())).unwrap();
        assert_eq!(folder_delete(&ctx, "img").unwrap_err(), "folder is not empty: img (1 objects)");
    }

    #[test]
    fn the_tree_lists_every_object_but_views() {
        let (_tmp, ctx) = ctx();
        page(&ctx, "Home", None);
        let onto = crate::object::object_create(&ctx, None, ObjectType::Ontology, "Vocab".into()).unwrap();
        crate::object::object_move(&ctx, &onto, Some("meta".into())).unwrap();
        crate::object::object_create(&ctx, None, ObjectType::Database, "Library".into()).unwrap();
        crate::object::attachment_add_bytes(&ctx, "map.png", b"png").unwrap();
        crate::view::view_create(&ctx, "Reading", &[], &|_| Ok(Vec::new())).unwrap();

        assert_eq!(
            labels(&folder_tree(&ctx).unwrap()),
            vec!["meta/", "  Vocab", "Home", "Library [Database]", "map.png [Attachment]"]
        );
        // The default view's nodes are the same tree.
        let default = crate::view::view_list(&ctx).unwrap().remove(0).uuid;
        let tree = crate::view::view_get(&ctx, &default, &|_| Ok(Vec::new())).unwrap();
        let json = serde_json::to_string(&tree.nodes).unwrap();
        assert!(json.contains(r#""kind":"object","uuid""#) && json.contains(r#""objectType":"Database""#), "{json}");
        assert!(!json.contains("Reading"), "{json}");
    }

    #[test]
    fn a_pinned_folder_order_keeps_objects() {
        let (_tmp, ctx) = ctx();
        let db = crate::object::object_create(&ctx, None, ObjectType::Database, "Library".into()).unwrap();
        let home = page(&ctx, "Home", None);
        assert_eq!(folder_set_order(&ctx, "", vec![db.clone(), home.clone()]).unwrap(), vec![db, home]);
        assert_eq!(labels(&folder_tree(&ctx).unwrap()), vec!["Library [Database]", "Home"]);
    }

    #[test]
    fn delete_of_an_unknown_folder_fails() {
        let (_tmp, ctx) = ctx();
        assert_eq!(folder_delete(&ctx, "nothing").unwrap_err(), "folder not found: nothing");
    }

    // ── Order ──

    #[test]
    fn set_order_reorders_and_prunes() {
        let (_tmp, ctx) = ctx();
        let home = page(&ctx, "Home", None);
        page(&ctx, "Own", Some("notes"));
        let stored = folder_set_order(&ctx, "", vec!["gone/".into(), home.clone(), GONE.into(), home.clone(), "notes/".into()]).unwrap();
        assert_eq!(stored, vec![home.clone(), "notes/".to_string()]);
        assert_eq!(labels(&folder_tree(&ctx).unwrap()), vec!["Home", "notes/", "  Own"]);
    }

    #[test]
    fn set_order_rejects_a_malformed_entry_without_writing() {
        let (_tmp, ctx) = ctx();
        page(&ctx, "Own", Some("notes"));
        for bad in ["notes", "a/b/", "/", "not-a-uuid"] {
            let err = folder_set_order(&ctx, "", vec![bad.into()]).unwrap_err();
            assert!(err.starts_with("invalid order entry"), "{bad}: {err}");
        }
        assert!(!layout_file(&ctx).exists());
    }

    #[test]
    fn set_order_of_an_unknown_folder_fails() {
        let (_tmp, ctx) = ctx();
        assert_eq!(folder_set_order(&ctx, "nowhere", vec![]).unwrap_err(), "folder not found: nowhere");
    }

    #[test]
    fn normalize_entry_adds_the_folder_slash() {
        assert_eq!(normalize_entry("notes"), "notes/");
        assert_eq!(normalize_entry("notes/"), "notes/");
        assert_eq!(normalize_entry(A), A);
    }

    // ── Rename ──

    fn layout_with(order: &[(&str, &[&str])], pinned: &[&str]) -> TreeLayout {
        TreeLayout {
            pinned: pinned.iter().map(|s| s.to_string()).collect(),
            order: order.iter().map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect())).collect(),
        }
    }

    #[test]
    fn rename_keeps_the_position_in_the_parent() {
        let mut l = layout_with(&[("", &["inbox/", "notes/"])], &[]);
        assert!(rename_prefix(&mut l, "notes", "journal"));
        assert_eq!(l.order[""], vec!["inbox/", "journal/"]);
    }

    #[test]
    fn rename_carries_nested_order_and_pins() {
        let mut l = layout_with(&[("notes/rust", &[A]), ("notes", &["rust/"]), ("", &["notes/"])], &["notes/empty", "notebook"]);
        rename_prefix(&mut l, "notes", "archive/notes");
        assert_eq!(l.order["archive/notes/rust"], vec![A]);
        assert_eq!(l.order["archive/notes"], vec!["rust/"]);
        assert!(!l.order.contains_key("notes/rust"));
        assert_eq!(l.pinned, vec!["archive/notes/empty", "notebook"], "notebook is not under notes");
        // Moved to another parent: the old entry leaves the root list.
        assert!(l.order[""].is_empty());
    }

    #[test]
    fn rename_onto_an_existing_folder_merges_lists() {
        let mut l = layout_with(&[("a", &[A]), ("b", &[B, A]), ("", &["a/", "b/"])], &[]);
        rename_prefix(&mut l, "a", "b");
        assert_eq!(l.order["b"], vec![B, A, A], "duplicates are dropped on write");
        assert_eq!(l.order[""], vec!["b/"]);
    }

    #[test]
    fn folder_rename_updates_the_layout_and_renames_a_pinned_empty_folder() {
        let (_tmp, ctx) = ctx();
        let own = page(&ctx, "Own", Some("notes"));
        folder_create(&ctx, "inbox").unwrap();
        folder_set_order(&ctx, "", vec!["notes/".into(), "inbox/".into()]).unwrap();
        folder_set_order(&ctx, "notes", vec![own.clone()]).unwrap();

        let report = crate::page::folder_rename(&ctx, "notes", "journal").unwrap();
        assert_eq!(report.changed, vec![own.clone()]);
        let l = tree_layout(&ctx).unwrap();
        assert_eq!(l.order[""], vec!["journal/", "inbox/"]);
        assert_eq!(l.order["journal"], vec![own]);

        let report = crate::page::folder_rename(&ctx, "inbox", "todo").unwrap();
        assert!(report.changed.is_empty());
        let l = tree_layout(&ctx).unwrap();
        assert_eq!(l.pinned, vec!["todo"]);
        assert_eq!(labels(&folder_tree(&ctx).unwrap()), vec!["journal/", "  Own", "todo/"]);
    }

    #[test]
    fn folder_rename_with_a_broken_layout_writes_no_page() {
        let (_tmp, ctx) = ctx();
        let own = page(&ctx, "Own", Some("notes"));
        write_layout_file(&ctx, "pinned = 7");
        let err = crate::page::folder_rename(&ctx, "notes", "journal").unwrap_err();
        assert!(err.contains(&layout_file(&ctx).display().to_string()), "{err}");
        let pages = tree_objects(&ctx).unwrap();
        assert_eq!(pages.iter().find(|p| p.uuid == own).unwrap().virtual_path.as_deref(), Some("notes"));
    }
}
