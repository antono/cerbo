//! Views: alternative sidebar trees over the vault's objects (spec
//! `vault-views`, design D1-D6). A view is an object of type `View`
//! (`schema:ItemList`) in `vault/<uuid>/`: `meta.ttl` holds its title and one
//! `schema:hasPart` per object it references, `view.toml` holds the tree. A
//! view never moves or copies an object, and it has no `page.md`, so it is
//! never listed as a page.
//!
//! The "All notes" default view is a view object too (spec `vault-tree-view`),
//! but it has no nodes: it shows every page, and its `view.toml` holds the
//! folder layout of [`crate::tree`]. The list returns it first, whether or not
//! its object was written yet; it cannot be deleted, and its nodes cannot be
//! edited here.

use std::collections::BTreeSet;
use std::path::PathBuf;

use oxrdf::{Term, Triple};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::CerboContext;
use crate::object::{self, ObjectMeta, ObjectType};

/// File name of the tree inside a view's object directory.
pub const VIEW_FILE: &str = "view.toml";
/// Rows one query node shows (design D5); the total is still reported.
pub const QUERY_ROW_CAP: usize = 137;

const HEADER: &str = "# Sidebar view, written by Cerbo. Safe to edit by hand.\n\
# kind = \"folder\" (name, children), \"object\" (any object's uuid; the older\n\
# \"page\" still reads) or \"query\" (name, sparql selecting ?page).\n\n";

/// One node of a view's tree, in the JSON shape agents send and in `view.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum ViewNode {
    Folder {
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<ViewNode>,
    },
    /// Any vault object (a note, canvas, attachment, …). `page` is the older
    /// name of this node and still reads.
    #[serde(rename = "object", alias = "page")]
    Object {
        uuid: String,
    },
    Query {
        name: String,
        sparql: String,
    },
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ViewFile {
    /// Only the default view's file has it; read here to refuse it.
    #[serde(skip_serializing)]
    all_pages: bool,
    node: Vec<ViewNode>,
}

/// Why the default view's uuid cannot be deleted or trashed.
pub const DEFAULT_VIEW_DELETE_ERROR: &str = "the default view cannot be deleted";
/// Why the default view's nodes cannot be read or replaced.
pub const DEFAULT_VIEW_NODES_ERROR: &str = "the default view has no nodes";

/// A view in the list. `default` is set on the "All notes" default view only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ViewMeta {
    pub uuid: String,
    pub title: String,
    pub default: bool,
}

impl ViewMeta {
    fn other(uuid: String, title: String) -> Self {
        Self { uuid, title, default: false }
    }
}

/// A node with its objects looked up, as `view_get` returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ResolvedNode {
    Folder { name: String, children: Vec<ResolvedNode> },
    /// `missing` is set when no page has this UUID any more (design D4).
    Page { uuid: String, title: String, missing: bool },
    /// An object without a `page.md` (spec `object-tree`).
    Object {
        uuid: String,
        title: String,
        #[serde(rename = "objectType")]
        object_type: crate::object::ObjectType,
    },
    /// `children` are at most [`QUERY_ROW_CAP`] pages; `total` counts them all.
    /// A failed query has an `error` and no children.
    Query { name: String, children: Vec<ResolvedNode>, total: usize, error: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ViewTree {
    pub uuid: String,
    pub title: String,
    pub nodes: Vec<ResolvedNode>,
}

/// Runs a SPARQL SELECT binding `?page` and returns the page UUIDs, in result
/// order. The caller supplies it (it needs the semantic index, which a
/// vault-scoped `CerboContext` cannot open); see [`pages_from_output`].
pub type QueryRunner<'a> = &'a dyn Fn(&str) -> Result<Vec<String>, String>;

/// The page UUIDs a SELECT output binds to `?page`, in row order. Other
/// variables are ignored; a row without a page IRI is skipped.
pub fn pages_from_output(output: &crate::semantic::QueryOutput) -> Result<Vec<String>, String> {
    let crate::semantic::QueryOutput::Solutions { variables, rows } = output else {
        return Err("a view query must be a SELECT".into());
    };
    let column = variables
        .iter()
        .position(|v| v == "page")
        .ok_or("a view query must select ?page")?;
    Ok(rows
        .iter()
        .filter_map(|row| match row.get(column) {
            Some(Some(Term::NamedNode(iri))) => crate::rdf::uuid_from_object_iri(iri.as_str()),
            _ => None,
        })
        .collect())
}

fn view_file_path(ctx: &CerboContext, uuid: &str) -> PathBuf {
    object::object_path(ctx, uuid).join(VIEW_FILE)
}

fn parse_uuid(uuid: &str) -> Result<String, String> {
    Uuid::parse_str(uuid)
        .map(|u| u.hyphenated().to_string())
        .map_err(|_| format!("not a view id: {uuid}"))
}

/// A live object is a directory with `meta.ttl` or `page.md`; a view never has
/// `page.md`, so it cannot be mistaken for a note.
fn object_exists(ctx: &CerboContext, uuid: &str) -> bool {
    let dir = object::object_path(ctx, uuid);
    dir.join("meta.ttl").is_file() || dir.join("page.md").is_file()
}

fn read_tree(ctx: &CerboContext, uuid: &str) -> Result<Vec<ViewNode>, String> {
    let path = view_file_path(ctx, uuid);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let file: ViewFile = toml::from_str(&text).map_err(|e| format!("cannot parse {}: {e}", path.display()))?;
    if file.all_pages {
        return Err(if file.node.is_empty() {
            format!("cannot read {}: all_pages = true is only for the default view", path.display())
        } else {
            format!("cannot read {}: a view with all_pages = true cannot have nodes", path.display())
        });
    }
    Ok(file.node)
}

/// The view's metadata, or an error when `uuid` is not a view.
fn read_view_meta(ctx: &CerboContext, uuid: &str) -> Result<ObjectMeta, String> {
    let meta_path = object::object_path(ctx, uuid).join("meta.ttl");
    let meta = ObjectMeta::read_from_file(&meta_path).map_err(|e| format!("view not found: {uuid} ({e})"))?;
    if meta.object_type != ObjectType::View {
        return Err(format!("not a view: {uuid}"));
    }
    Ok(meta)
}

// ── Validation ───────────────────────────────────────────────────────────────

fn check_name(name: &str, what: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err(format!("a {what} name must not be empty"));
    }
    if name.contains('/') {
        return Err(format!("a {what} name must not contain '/': {name}"));
    }
    Ok(())
}

/// Check every node before anything is written (spec "Validation on write").
fn validate(ctx: &CerboContext, nodes: &[ViewNode], run: QueryRunner<'_>) -> Result<(), String> {
    for node in nodes {
        match node {
            ViewNode::Folder { name, children } => {
                check_name(name, "folder")?;
                validate(ctx, children, run)?;
            }
            ViewNode::Object { uuid } => {
                let id = Uuid::parse_str(uuid).map_err(|_| format!("not an object id: {uuid}"))?;
                if !object_exists(ctx, &id.hyphenated().to_string()) {
                    return Err(format!("no object has the id {uuid}"));
                }
            }
            ViewNode::Query { name, sparql } => {
                check_name(name, "query")?;
                run(sparql).map_err(|e| format!("query \"{name}\": {e}"))?;
            }
        }
    }
    Ok(())
}

/// Every object a tree references directly, once each, in first-seen order.
fn referenced_objects(nodes: &[ViewNode], out: &mut Vec<String>) {
    for node in nodes {
        match node {
            ViewNode::Folder { children, .. } => referenced_objects(children, out),
            ViewNode::Object { uuid } => {
                if let Ok(id) = Uuid::parse_str(uuid) {
                    let id = id.hyphenated().to_string();
                    if !out.contains(&id) {
                        out.push(id);
                    }
                }
            }
            ViewNode::Query { .. } => {}
        }
    }
}

// ── Writing ──────────────────────────────────────────────────────────────────

/// Write `view.toml` and `meta.ttl` (title plus one `schema:hasPart` per
/// referenced object) and refresh the index. `view.toml` goes first: a crash in
/// between leaves a stale membership list, never a tree without its view.
fn write_view(ctx: &CerboContext, uuid: &str, meta: &ObjectMeta, nodes: &[ViewNode]) -> Result<(), String> {
    let dir = object::object_path(ctx, uuid);
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;

    let body = toml::to_string(&ViewFile { all_pages: false, node: nodes.to_vec() }).map_err(|e| format!("cannot encode view: {e}"))?;
    crate::fsio::write_atomic_str(&view_file_path(ctx, uuid), &format!("{HEADER}{body}"))
        .map_err(|e| format!("cannot write {VIEW_FILE}: {e}"))?;

    let mut objects = Vec::new();
    referenced_objects(nodes, &mut objects);
    let subject = crate::rdf::object_iri(uuid);
    let parts: Vec<Triple> = objects
        .iter()
        .map(|object| Triple::new(subject.clone(), crate::rdf::schema("hasPart"), Term::from(crate::rdf::object_iri(object))))
        .collect();
    crate::fsio::write_atomic_str(&dir.join("meta.ttl"), &meta.to_turtle_with(uuid, &parts))
        .map_err(|e| format!("cannot write meta.ttl: {e}"))?;

    object::sync_index(ctx, uuid);
    Ok(())
}

/// Create a view and return its UUID.
pub fn view_create(ctx: &CerboContext, title: &str, nodes: &[ViewNode], run: QueryRunner<'_>) -> Result<String, String> {
    if title.trim().is_empty() {
        return Err("a view title must not be empty".into());
    }
    validate(ctx, nodes, run)?;
    let uuid = Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let meta = ObjectMeta {
        object_type: ObjectType::View,
        title: title.trim().to_string(),
        created: now.clone(),
        modified: now,
        original_url: None,
        mime_type: None,
        slug: None,
        virtual_path: None,
    };
    write_view(ctx, &uuid, &meta, nodes)?;
    Ok(uuid)
}

/// Replace a view's whole tree, and its title when `title` is given. A
/// `view.toml` that does not parse is reported and left as it is.
pub fn view_update(
    ctx: &CerboContext,
    uuid: &str,
    title: Option<&str>,
    nodes: &[ViewNode],
    run: QueryRunner<'_>,
) -> Result<(), String> {
    let uuid = parse_uuid(uuid)?;
    crate::tree::refuse_default_view(ctx, &uuid, DEFAULT_VIEW_NODES_ERROR)?;
    let mut meta = read_view_meta(ctx, &uuid)?;
    // Refuse before writing when the stored file is broken (spec "Broken file
    // is not overwritten").
    if view_file_path(ctx, &uuid).exists() {
        read_tree(ctx, &uuid)?;
    }
    if let Some(title) = title {
        if title.trim().is_empty() {
            return Err("a view title must not be empty".into());
        }
        meta.title = title.trim().to_string();
    }
    validate(ctx, nodes, run)?;
    meta.modified = chrono::Utc::now().to_rfc3339();
    write_view(ctx, &uuid, &meta, nodes)
}

/// Move a view to the trash. Pages are not touched.
pub fn view_delete(ctx: &CerboContext, uuid: &str) -> Result<(), String> {
    let uuid = parse_uuid(uuid)?;
    crate::tree::refuse_default_view(ctx, &uuid, DEFAULT_VIEW_DELETE_ERROR)?;
    read_view_meta(ctx, &uuid)?;
    object::object_delete(ctx, &uuid)
}

// ── Reading ──────────────────────────────────────────────────────────────────

/// Every view: the default view first, with its uuid whether or not its
/// object exists (design D4), then the others by title. A vault without an
/// id has no default view.
pub fn view_list(ctx: &CerboContext) -> Result<Vec<ViewMeta>, String> {
    let default = crate::tree::default_view_uuid(ctx)?;
    let mut views = Vec::new();
    let Ok(entries) = std::fs::read_dir(object::objects_dir(ctx)) else {
        return Ok(default.into_iter().map(default_meta).collect());
    };
    for entry in entries.flatten() {
        let uuid = entry.file_name().to_string_lossy().to_string();
        if crate::fsio::is_temp_name(&uuid) || !entry.path().is_dir() {
            continue;
        }
        if default.as_deref() == Some(uuid.as_str()) {
            continue;
        }
        let meta_path = entry.path().join("meta.ttl");
        if let Ok(meta) = ObjectMeta::read_from_file(&meta_path)
            && meta.object_type == ObjectType::View
            // A default view of another vault id (a copy) is not a view of this one.
            && !crate::tree::is_default_view_meta(&meta_path)
        {
            views.push(ViewMeta::other(uuid, meta.title));
        }
    }
    views.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()).then(a.uuid.cmp(&b.uuid)));
    Ok(default.into_iter().map(default_meta).chain(views).collect())
}

fn default_meta(uuid: String) -> ViewMeta {
    ViewMeta { uuid, title: crate::tree::DEFAULT_VIEW_TITLE.to_string(), default: true }
}

/// The default view's tree as view nodes: every object but views, by folder,
/// in the layout's order.
fn default_view_nodes(ctx: &CerboContext) -> Result<Vec<ResolvedNode>, String> {
    fn convert(nodes: Vec<crate::tree::TreeNode>) -> Vec<ResolvedNode> {
        nodes
            .into_iter()
            .map(|n| match n {
                crate::tree::TreeNode::Folder { name, children, .. } => {
                    ResolvedNode::Folder { name, children: convert(children) }
                }
                crate::tree::TreeNode::Page { uuid, title } => ResolvedNode::Page { uuid, title, missing: false },
                crate::tree::TreeNode::Object { uuid, title, object_type } => {
                    ResolvedNode::Object { uuid, title, object_type }
                }
            })
            .collect()
    }
    Ok(convert(crate::tree::folder_tree(ctx)?))
}

fn object_node(ctx: &CerboContext, uuid: &str) -> ResolvedNode {
    let dir = object::object_path(ctx, uuid);
    let meta = ObjectMeta::read_from_file(&dir.join("meta.ttl")).ok();
    let title = meta.as_ref().map(|m| m.title.clone()).unwrap_or_default();
    if dir.join("page.md").is_file() {
        return ResolvedNode::Page { uuid: uuid.to_string(), title, missing: false };
    }
    match meta {
        Some(meta) => ResolvedNode::Object { uuid: uuid.to_string(), title: meta.title, object_type: meta.object_type },
        None => ResolvedNode::Page { uuid: uuid.to_string(), title: String::new(), missing: true },
    }
}

fn resolve(ctx: &CerboContext, nodes: &[ViewNode], run: QueryRunner<'_>) -> Vec<ResolvedNode> {
    nodes
        .iter()
        .map(|node| match node {
            ViewNode::Folder { name, children } => {
                ResolvedNode::Folder { name: name.clone(), children: resolve(ctx, children, run) }
            }
            ViewNode::Object { uuid } => {
                let id = Uuid::parse_str(uuid).map(|u| u.hyphenated().to_string()).unwrap_or_else(|_| uuid.clone());
                object_node(ctx, &id)
            }
            ViewNode::Query { name, sparql } => match run(sparql) {
                Ok(found) => {
                    // A page listed twice by the query shows once.
                    let mut seen = BTreeSet::new();
                    let unique: Vec<String> = found.into_iter().filter(|u| seen.insert(u.clone())).collect();
                    let children = unique.iter().take(QUERY_ROW_CAP).map(|u| object_node(ctx, u)).collect();
                    ResolvedNode::Query { name: name.clone(), children, total: unique.len(), error: None }
                }
                Err(e) => ResolvedNode::Query { name: name.clone(), children: Vec::new(), total: 0, error: Some(e) },
            },
        })
        .collect()
}

/// A view's stored nodes, as `view.toml` holds them (for a change that keeps them).
pub fn view_nodes(ctx: &CerboContext, uuid: &str) -> Result<Vec<ViewNode>, String> {
    let uuid = parse_uuid(uuid)?;
    if crate::tree::is_default_view(ctx, &uuid) {
        return Err(DEFAULT_VIEW_NODES_ERROR.into());
    }
    read_view_meta(ctx, &uuid)?;
    read_tree(ctx, &uuid)
}

/// A view's tree with every page looked up and every query node evaluated. A
/// query that fails fails only its node (spec "Query error is local"). The
/// default view reads as every page by folder, as the sidebar shows it.
pub fn view_get(ctx: &CerboContext, uuid: &str, run: QueryRunner<'_>) -> Result<ViewTree, String> {
    let uuid = parse_uuid(uuid)?;
    if crate::tree::is_default_view(ctx, &uuid) {
        let title = crate::tree::DEFAULT_VIEW_TITLE.to_string();
        return Ok(ViewTree { uuid, title, nodes: default_view_nodes(ctx)? });
    }
    let meta = read_view_meta(ctx, &uuid)?;
    let nodes = read_tree(ctx, &uuid)?;
    Ok(ViewTree { uuid, title: meta.title, nodes: resolve(ctx, &nodes, run) })
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    fn test_context() -> (tempfile::TempDir, CerboContext) {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(crate::layout::objects_dir(&dir)).unwrap();
        let ctx = CerboContext { config_dir: dir.clone(), cache_dir: dir.join("cache") };
        (tmp, ctx)
    }

    fn page(ctx: &CerboContext, title: &str) -> String {
        object::object_create(ctx, None, ObjectType::Note, title.into()).unwrap()
    }

    fn no_query(_: &str) -> Result<Vec<String>, String> {
        Err("no queries in this test".into())
    }

    fn object_node_of(uuid: &str) -> ViewNode {
        ViewNode::Object { uuid: uuid.into() }
    }

    #[test]
    fn a_view_is_not_a_page_and_lists_by_title() {
        let (_tmp, ctx) = test_context();
        let p = page(&ctx, "Home");
        let v = view_create(&ctx, "Trip", &[object_node_of(&p)], &no_query).unwrap();
        assert_eq!(crate::page::page_list(&ctx).unwrap().len(), 1);
        assert_eq!(view_list(&ctx).unwrap(), vec![ViewMeta::other(v, "Trip".into())]);
    }

    #[test]
    fn the_same_page_may_stand_in_two_folders() {
        let (_tmp, ctx) = test_context();
        let p = page(&ctx, "Home");
        let nodes = vec![
            ViewNode::Folder { name: "Start".into(), children: vec![object_node_of(&p)] },
            ViewNode::Folder { name: "Today".into(), children: vec![object_node_of(&p)] },
        ];
        let v = view_create(&ctx, "Two", &nodes, &no_query).unwrap();
        let tree = view_get(&ctx, &v, &no_query).unwrap();
        let titles: Vec<String> = tree
            .nodes
            .iter()
            .flat_map(|n| match n {
                ResolvedNode::Folder { children, .. } => children.clone(),
                _ => vec![],
            })
            .map(|n| match n {
                ResolvedNode::Page { title, .. } => title,
                _ => String::new(),
            })
            .collect();
        assert_eq!(titles, ["Home", "Home"]);
    }

    #[test]
    fn creation_refuses_an_unknown_object_and_writes_nothing() {
        let (_tmp, ctx) = test_context();
        let ghost = Uuid::new_v4().to_string();
        let err = view_create(&ctx, "Bad", &[object_node_of(&ghost)], &no_query).unwrap_err();
        assert!(err.contains(&ghost), "{err}");
        assert!(view_list(&ctx).unwrap().is_empty());
        assert_eq!(std::fs::read_dir(object::objects_dir(&ctx)).unwrap().count(), 0);
    }

    #[test]
    fn names_and_titles_are_validated() {
        let (_tmp, ctx) = test_context();
        assert!(view_create(&ctx, " ", &[], &no_query).is_err());
        let bad = ViewNode::Folder { name: "a/b".into(), children: vec![] };
        assert!(view_create(&ctx, "T", &[bad], &no_query).unwrap_err().contains("'/'"));
        let empty = ViewNode::Folder { name: "".into(), children: vec![] };
        assert!(view_create(&ctx, "T", &[empty], &no_query).is_err());
    }

    #[test]
    fn a_view_holds_any_object_and_reads_legacy_page_nodes() {
        let (_tmp, ctx) = test_context();
        let board = crate::canvas::canvas_create(&ctx, "Board", None).unwrap();
        let image = object::attachment_add_bytes(&ctx, "map.png", b"png").unwrap();
        let nodes = vec![object_node_of(&board), object_node_of(&image)];
        let v = view_create(&ctx, "Mixed", &nodes, &no_query).unwrap();

        let tree = view_get(&ctx, &v, &no_query).unwrap();
        assert_eq!(
            tree.nodes,
            vec![
                ResolvedNode::Object { uuid: board.clone(), title: "Board".into(), object_type: ObjectType::Canvas },
                ResolvedNode::Object { uuid: image.clone(), title: "map.png".into(), object_type: ObjectType::Attachment },
            ]
        );
        // The file writes the canonical object kind; an older page kind still reads.
        let file = std::fs::read_to_string(view_file_path(&ctx, &v)).unwrap();
        assert!(file.contains("kind = \"object\""), "{file}");
        let legacy = view_file_path(&ctx, &v).with_file_name("legacy.toml");
        std::fs::write(&legacy, format!("[[node]]\nkind = \"page\"\nuuid = \"{board}\"\n")).unwrap();
        let parsed: ViewFile = toml::from_str(&std::fs::read_to_string(&legacy).unwrap()).unwrap();
        assert_eq!(parsed.node, vec![object_node_of(&board)]);
        let ttl = std::fs::read_to_string(object::object_path(&ctx, &v).join("meta.ttl")).unwrap();
        assert!(ttl.contains(&board) && ttl.contains(&image), "{ttl}");
    }

    #[test]
    fn a_deleted_object_reads_as_missing_and_the_file_is_unchanged() {
        let (_tmp, ctx) = test_context();
        let board = crate::canvas::canvas_create(&ctx, "Board", None).unwrap();
        let v = view_create(&ctx, "V", &[object_node_of(&board)], &no_query).unwrap();
        let before = std::fs::read_to_string(view_file_path(&ctx, &v)).unwrap();
        crate::page::page_delete(&ctx, board.clone()).unwrap();
        let tree = view_get(&ctx, &v, &no_query).unwrap();
        assert_eq!(tree.nodes, vec![ResolvedNode::Page { uuid: board, title: String::new(), missing: true }]);
        assert_eq!(std::fs::read_to_string(view_file_path(&ctx, &v)).unwrap(), before);
    }

    #[test]
    fn a_deleted_page_reads_as_missing_and_the_file_is_unchanged() {
        let (_tmp, ctx) = test_context();
        let p = page(&ctx, "Gone");
        let v = view_create(&ctx, "V", &[object_node_of(&p)], &no_query).unwrap();
        let before = std::fs::read_to_string(view_file_path(&ctx, &v)).unwrap();
        crate::page::page_delete(&ctx, p.clone()).unwrap();
        let tree = view_get(&ctx, &v, &no_query).unwrap();
        assert_eq!(tree.nodes, vec![ResolvedNode::Page { uuid: p, title: String::new(), missing: true }]);
        assert_eq!(std::fs::read_to_string(view_file_path(&ctx, &v)).unwrap(), before);
    }

    #[test]
    fn meta_records_has_part_for_direct_objects_only() {
        let (_tmp, ctx) = test_context();
        let a = page(&ctx, "A");
        let b = page(&ctx, "B");
        let nodes = vec![
            object_node_of(&a),
            ViewNode::Folder { name: "F".into(), children: vec![object_node_of(&a), object_node_of(&b)] },
        ];
        let v = view_create(&ctx, "V", &nodes, &no_query).unwrap();
        let ttl = std::fs::read_to_string(object::object_path(&ctx, &v).join("meta.ttl")).unwrap();
        assert_eq!(ttl.matches(&format!("cerbo:///{a}")).count(), 1, "{ttl}");
        assert_eq!(ttl.matches(&format!("cerbo:///{b}")).count(), 1, "{ttl}");
        assert!(ttl.contains("hasPart"), "{ttl}");
        // An update drops a page that left the view.
        view_update(&ctx, &v, None, &[object_node_of(&a)], &no_query).unwrap();
        let ttl = std::fs::read_to_string(object::object_path(&ctx, &v).join("meta.ttl")).unwrap();
        assert!(!ttl.contains(&b), "{ttl}");
        assert_eq!(ObjectMeta::read_from_file(&object::object_path(&ctx, &v).join("meta.ttl")).unwrap().title, "V");
    }

    #[test]
    fn a_broken_view_file_is_reported_and_not_overwritten() {
        let (_tmp, ctx) = test_context();
        let v = view_create(&ctx, "V", &[], &no_query).unwrap();
        let path = view_file_path(&ctx, &v);
        std::fs::write(&path, "node = [").unwrap();
        let err = view_update(&ctx, &v, None, &[], &no_query).unwrap_err();
        assert!(err.contains(VIEW_FILE), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "node = [");
    }

    #[test]
    fn query_nodes_run_cap_and_fail_locally() {
        let (_tmp, ctx) = test_context();
        let p = page(&ctx, "Found");
        let many: Vec<String> = std::iter::repeat_n(p.clone(), 1).chain((0..200).map(|_| Uuid::new_v4().to_string())).collect();
        let run = |q: &str| match q {
            "good" => Ok(many.clone()),
            _ => Err("boom".to_string()),
        };
        let nodes = vec![
            ViewNode::Query { name: "ok".into(), sparql: "good".into() },
            ViewNode::Query { name: "bad".into(), sparql: "bad".into() },
        ];
        // Validation runs every query: a failing one refuses the write.
        assert!(view_create(&ctx, "V", &nodes, &run).unwrap_err().contains("bad"));
        let v = view_create(&ctx, "V", &nodes[..1], &run).unwrap();
        // The file may later hold a query that fails; only its node fails.
        let mut file = std::fs::read_to_string(view_file_path(&ctx, &v)).unwrap();
        file.push_str("\n[[node]]\nkind = \"query\"\nname = \"bad\"\nsparql = \"bad\"\n");
        std::fs::write(view_file_path(&ctx, &v), file).unwrap();
        let tree = view_get(&ctx, &v, &run).unwrap();
        match &tree.nodes[0] {
            ResolvedNode::Query { children, total, error, .. } => {
                assert_eq!((children.len(), *total, error.is_none()), (QUERY_ROW_CAP, 201, true));
            }
            other => panic!("{other:?}"),
        }
        match &tree.nodes[1] {
            ResolvedNode::Query { error, children, .. } => assert!(error.is_some() && children.is_empty()),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn deleting_a_view_moves_it_to_the_trash_and_spares_pages() {
        let (_tmp, ctx) = test_context();
        let p = page(&ctx, "Keep");
        let v = view_create(&ctx, "V", &[object_node_of(&p)], &no_query).unwrap();
        view_delete(&ctx, &v).unwrap();
        assert!(view_list(&ctx).unwrap().is_empty());
        assert_eq!(crate::page::page_list(&ctx).unwrap().len(), 1);
        // A page is not a view.
        assert!(view_delete(&ctx, &p).unwrap_err().contains("not a view"));
    }

    #[test]
    fn pages_from_output_needs_a_page_column() {
        use crate::semantic::QueryOutput;
        let iri = crate::rdf::object_iri("00000000-0000-4000-8000-000000000137");
        let ok = QueryOutput::Solutions {
            variables: vec!["x".into(), "page".into()],
            rows: vec![vec![None, Some(Term::from(iri))], vec![None, None]],
        };
        assert_eq!(pages_from_output(&ok).unwrap(), ["00000000-0000-4000-8000-000000000137"]);
        let none = QueryOutput::Solutions { variables: vec!["x".into()], rows: vec![] };
        assert!(pages_from_output(&none).unwrap_err().contains("?page"));
        assert!(pages_from_output(&QueryOutput::Boolean(true)).unwrap_err().contains("SELECT"));
    }

    // ── Default view (spec `vault-tree-view`) ──

    fn vault_context() -> (tempfile::TempDir, CerboContext) {
        let (tmp, ctx) = test_context();
        crate::layout::make_test_vault(&ctx.config_dir);
        (tmp, ctx)
    }

    fn default_uuid(ctx: &CerboContext) -> String {
        crate::tree::default_view_uuid(ctx).unwrap().unwrap()
    }

    #[test]
    fn the_default_view_is_listed_first_before_its_object_exists() {
        let (_tmp, ctx) = vault_context();
        let d = default_uuid(&ctx);
        let v = view_create(&ctx, "Aardvark", &[], &no_query).unwrap();
        let expected = vec![
            ViewMeta { uuid: d.clone(), title: "All notes".into(), default: true },
            ViewMeta::other(v.clone(), "Aardvark".into()),
        ];
        assert_eq!(view_list(&ctx).unwrap(), expected);
        assert!(!object::object_path(&ctx, &d).exists(), "listing writes nothing");
        // Once written, it is still listed once, first.
        crate::tree::folder_create(&ctx, "inbox").unwrap();
        assert_eq!(view_list(&ctx).unwrap(), expected);
    }

    #[test]
    fn the_default_view_cannot_be_deleted_or_trashed() {
        // Spec "Delete refused".
        let (_tmp, ctx) = vault_context();
        let d = default_uuid(&ctx);
        assert_eq!(view_delete(&ctx, &d).unwrap_err(), DEFAULT_VIEW_DELETE_ERROR);
        crate::tree::folder_create(&ctx, "inbox").unwrap();
        assert_eq!(view_delete(&ctx, &d.to_uppercase()).unwrap_err(), DEFAULT_VIEW_DELETE_ERROR);
        assert_eq!(object::object_delete(&ctx, &d).unwrap_err(), DEFAULT_VIEW_DELETE_ERROR);
        assert!(crate::page::page_delete(&ctx, d.clone()).is_err());
        let trash = object::trash_dir(&ctx);
        assert!(!trash.exists() || std::fs::read_dir(&trash).unwrap().count() == 0);
        assert!(object::object_path(&ctx, &d).join(VIEW_FILE).is_file());
        assert!(view_list(&ctx).unwrap()[0].default);
    }

    #[test]
    fn the_default_view_stays_protected_when_cerbo_toml_is_broken() {
        // A sync can leave conflict markers in the committed cerbo.toml; the
        // guard must fail closed rather than trash the sidebar layout.
        let (_tmp, ctx) = vault_context();
        let d = default_uuid(&ctx);
        crate::tree::folder_create(&ctx, "inbox").unwrap();
        let file = object::object_path(&ctx, &d).join(VIEW_FILE);
        let before = std::fs::read_to_string(&file).unwrap();
        std::fs::write(crate::layout::config_file(&ctx.config_dir), "<<<<<<< HEAD\nid = [\n").unwrap();
        let err = object::object_delete(&ctx, &d).unwrap_err();
        assert!(err.starts_with(DEFAULT_VIEW_DELETE_ERROR), "{err}");
        assert!(view_delete(&ctx, &d).unwrap_err().starts_with(DEFAULT_VIEW_DELETE_ERROR));
        assert!(crate::page::page_delete(&ctx, d.clone()).is_err());
        let err = view_update(&ctx, &d, Some("Mine"), &[], &no_query).unwrap_err();
        assert!(err.starts_with(DEFAULT_VIEW_NODES_ERROR), "{err}");
        let trash = object::trash_dir(&ctx);
        assert!(!trash.exists() || std::fs::read_dir(&trash).unwrap().count() == 0);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    }

    #[test]
    fn the_default_view_nodes_cannot_be_edited() {
        let (_tmp, ctx) = vault_context();
        let d = default_uuid(&ctx);
        let p = page(&ctx, "Home");
        crate::tree::folder_create(&ctx, "inbox").unwrap();
        let file = object::object_path(&ctx, &d).join(VIEW_FILE);
        let before = std::fs::read_to_string(&file).unwrap();
        let err = view_update(&ctx, &d, Some("Mine"), &[object_node_of(&p)], &no_query).unwrap_err();
        assert_eq!(err, DEFAULT_VIEW_NODES_ERROR);
        assert_eq!(view_nodes(&ctx, &d).unwrap_err(), DEFAULT_VIEW_NODES_ERROR);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    }

    #[test]
    fn reading_the_default_view_shows_every_page_by_folder() {
        let (_tmp, ctx) = vault_context();
        let d = default_uuid(&ctx);
        let p = page(&ctx, "Home");
        crate::page::page_update_virtual_path(&ctx, p.clone(), Some("notes".into())).unwrap();
        crate::tree::folder_create(&ctx, "inbox").unwrap();
        let tree = view_get(&ctx, &d, &no_query).unwrap();
        assert_eq!(tree.title, "All notes");
        assert_eq!(
            tree.nodes,
            vec![
                ResolvedNode::Folder { name: "inbox".into(), children: vec![] },
                ResolvedNode::Folder {
                    name: "notes".into(),
                    children: vec![ResolvedNode::Page { uuid: p, title: "Home".into(), missing: false }],
                },
            ]
        );
    }

    #[test]
    fn a_view_file_with_all_pages_is_an_error_naming_it() {
        let (_tmp, ctx) = vault_context();
        let v = view_create(&ctx, "V", &[], &no_query).unwrap();
        let path = view_file_path(&ctx, &v);
        std::fs::write(&path, "all_pages = true\n\n[[node]]\nkind = \"folder\"\nname = \"x\"\n").unwrap();
        let err = view_get(&ctx, &v, &no_query).unwrap_err();
        assert!(err.contains(&path.display().to_string()) && err.contains("nodes"), "{err}");
        std::fs::write(&path, "all_pages = true\n").unwrap();
        assert!(view_nodes(&ctx, &v).unwrap_err().contains(&path.display().to_string()));
    }
}
