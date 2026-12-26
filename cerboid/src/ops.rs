//! The vault operations behind the RPC calls. Every function here blocks and
//! is meant for a blocking thread: reads straight from `spawn_blocking`,
//! writes from the vault's write queue.

use crate::embed::EmbedWorker;
use crate::registry::VaultHandle;
use cerbo_core::object::{self, ObjectMeta, ObjectType};
use cerbo_core::rpc::RpcError;
use cerbo_core::semantic::{self, IndexOptions, SearchOptions, SemanticError};
use serde_json::{json, Value};

pub type OpResult = Result<Value, RpcError>;

fn failed(e: impl std::fmt::Display) -> RpcError {
    RpcError::failed(e.to_string())
}

fn sem_err(e: SemanticError) -> RpcError {
    RpcError::failed(e.to_string())
}

/// A page id from a client, in its one canonical spelling. Parsing it as a
/// UUID before it is used as a path segment keeps a hostile id away from the
/// filesystem.
pub fn page_id(id: &str) -> Result<String, RpcError> {
    uuid::Uuid::parse_str(id)
        .map(|u| u.hyphenated().to_string())
        .map_err(|_| RpcError::failed(format!("not a page id: {id:?}")))
}

fn existing(vault: &VaultHandle, id: &str) -> Result<String, RpcError> {
    let id = page_id(id)?;
    if !object::object_path(&vault.page_ctx, &id).is_dir() {
        return Err(RpcError::failed(format!("Object not found: {id}")));
    }
    Ok(id)
}

fn meta_of(vault: &VaultHandle, id: &str) -> Result<ObjectMeta, RpcError> {
    let path = object::object_path(&vault.page_ctx, id).join("meta.ttl");
    ObjectMeta::read_from_file(&path).map_err(|e| failed(format!("cannot read the metadata of {id}: {e}")))
}

/// The largest `page.md` a feed carries around an agent write (change
/// `agent-change-diff`, design D3).
pub const DIFF_TEXT_MAX: u64 = 256 * 1024;

/// The text files of object `id` (spec `object-types`), for the feed's diff of
/// an agent write: none for an object that is not diffable, a missing (or
/// trashed) one, or texts over [`DIFF_TEXT_MAX`] together.
pub fn diff_texts(vault: &VaultHandle, id: &str) -> Option<std::collections::BTreeMap<String, String>> {
    let id = page_id(id).ok()?;
    let meta = meta_of(vault, &id).ok()?;
    if !meta.object_type.diffable() {
        return None;
    }
    let dir = object::object_path(&vault.page_ctx, &id);
    let mut present = Vec::new();
    let mut stack = vec![dir.clone()];
    while let Some(folder) = stack.pop() {
        for entry in std::fs::read_dir(&folder).ok()?.flatten() {
            let path = entry.path();
            if entry.file_type().ok()?.is_dir() {
                stack.push(path);
            } else if let Ok(rel) = path.strip_prefix(&dir) {
                present.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut texts = std::collections::BTreeMap::new();
    let mut total = 0u64;
    for path in meta.object_type.text_files(present.iter().map(String::as_str)) {
        let text = std::fs::read_to_string(dir.join(&path)).ok()?;
        total += text.len() as u64;
        if total > DIFF_TEXT_MAX {
            return None;
        }
        texts.insert(path, text);
    }
    Some(texts)
}

/// The files whose text differs between two [`diff_texts`], in the type's
/// order (a file missing on one side is `""` there).
pub fn changed_files(
    vault: &VaultHandle,
    id: &str,
    before: &std::collections::BTreeMap<String, String>,
    after: &std::collections::BTreeMap<String, String>,
) -> Vec<cerbo_core::rpc::FileTexts> {
    let kind = page_id(id).ok().and_then(|id| meta_of(vault, &id).ok()).map(|m| m.object_type);
    let Some(kind) = kind else { return Vec::new() };
    let mut paths = kind.text_files(before.keys().chain(after.keys()).map(String::as_str));
    paths.dedup();
    paths
        .into_iter()
        .filter_map(|path| {
            let old = before.get(&path).cloned().unwrap_or_default();
            let new = after.get(&path).cloned().unwrap_or_default();
            (old != new).then_some(cerbo_core::rpc::FileTexts { path, before: old, after: new })
        })
        .collect()
}

// ── Reads ────────────────────────────────────────────────────────────────────

pub fn page_list(vault: &VaultHandle) -> OpResult {
    let pages = cerbo_core::page::page_list(&vault.page_ctx).map_err(failed)?;
    serde_json::to_value(pages).map_err(failed)
}

pub fn page_read(vault: &VaultHandle, id: &str) -> OpResult {
    let id = existing(vault, id)?;
    let content = object::object_read(&vault.page_ctx, &id).map_err(failed)?;
    let meta = meta_of(vault, &id)?;
    // The memories saved about this page come with it (spec
    // `agent-memory-recall`), read from the files so a memory written a
    // moment ago is there.
    let memories = cerbo_core::memory::memories_linking_to(&vault.page_ctx, &id).map_err(failed)?;
    Ok(json!({
        "uuid": id,
        "title": meta.title,
        "version": version_text(fingerprint(&content)),
        "content": content,
        "type": meta.object_type.as_str(),
        "virtualPath": meta.virtual_path,
        "modified": meta.modified,
        "memories": memories,
    }))
}

/// The memories whose body links to object `id`, for the answer of a read
/// (spec `agent-memory-recall`), read from the files so a memory written a
/// moment ago is there.
fn linked_memories(vault: &VaultHandle, id: &str) -> OpResult {
    let memories = cerbo_core::memory::memories_linking_to(&vault.page_ctx, id).map_err(failed)?;
    serde_json::to_value(memories).map_err(failed)
}

/// `answer` with `memories` added to it.
fn with_memories(mut answer: Value, memories: Value) -> OpResult {
    match answer.as_object_mut() {
        Some(fields) => {
            fields.insert("memories".into(), memories);
            Ok(answer)
        }
        None => Err(failed("a read answer is not an object")),
    }
}

pub fn attachment_list(vault: &VaultHandle, page: Option<&str>) -> OpResult {
    let git = cerbo_core::git::is_git_backed(&vault.root);
    if let Some(page) = page {
        let id = existing(vault, page)?;
        let infos = object::attachment_infos(&vault.page_ctx, &id).map_err(failed)?;
        let mut value = serde_json::to_value(infos).map_err(failed)?;
        if let Some(items) = value.as_array_mut() {
            for item in items {
                let uuid = item["uuid"].as_str().unwrap_or_default().to_string();
                mark_not_downloaded(vault, git, &uuid, item);
            }
        }
        return Ok(value);
    }
    let objects = cerbo_core::vault::list_vault_objects(&vault.page_ctx, &vault.root).map_err(failed)?;
    let mut attachments: Vec<Value> = Vec::new();
    for o in objects.into_iter().filter(|o| o.object_type == ObjectType::Attachment.as_str()) {
        let mime = meta_of(vault, &o.uuid).ok().and_then(|m| m.mime_type);
        let mut item = json!({ "uuid": o.uuid, "title": o.title, "mime_type": mime });
        mark_not_downloaded(vault, git, &o.uuid, &mut item);
        attachments.push(item);
    }
    attachments.sort_by(|a, b| a["title"].as_str().cmp(&b["title"].as_str()));
    Ok(Value::Array(attachments))
}

/// In a git-backed vault, mark an attachment whose bytes were never
/// downloaded (its file still holds the LFS pointer) as `"state": "not
/// downloaded"` (spec `vault-git-lfs` "Missing attachment content"), so an
/// agent never takes the pointer for its content.
fn mark_not_downloaded(vault: &VaultHandle, git: bool, uuid: &str, item: &mut Value) -> bool {
    if !git {
        return false;
    }
    let Ok(path) = object::attachment_file_path(&vault.page_ctx, uuid) else { return false };
    if !cerbo_core::git::lfs::is_not_downloaded(&path) {
        return false;
    }
    item["state"] = json!("not downloaded");
    item["not_downloaded"] = Value::Bool(true);
    item["note"] = json!(
        "The attachment's bytes were not downloaded from the LFS server yet; the file holds only a pointer, not its \
         content. A later sync downloads it."
    );
    true
}

pub fn attachment_info(vault: &VaultHandle, id: &str) -> OpResult {
    let id = page_id(id)?;
    let path = object::attachment_file_path(&vault.page_ctx, &id).map_err(failed)?;
    let meta = meta_of(vault, &id)?;
    let mut value = json!({
        "uuid": id,
        "title": meta.title,
        "mime_type": meta.mime_type,
        "virtualPath": meta.virtual_path.unwrap_or_default(),
        "size": std::fs::metadata(&path).ok().map(|m| m.len()),
    });
    // The path of a file that holds only a pointer is not given: reading it
    // would give the pointer as if it were the attachment.
    if !mark_not_downloaded(vault, cerbo_core::git::is_git_backed(&vault.root), &id, &mut value) {
        value["path"] = json!(path.to_string_lossy());
    }
    Ok(value)
}

/// The live `cerbo://` targets of `content`, each once, in order.
fn live_links(vault: &VaultHandle, content: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for target in cerbo_core::links::extract_cerbo_links(content) {
        if let Ok(id) = page_id(&target)
            && cerbo_core::links::is_live_target(&vault.page_ctx, &id)
            && !seen.contains(&id)
        {
            seen.push(id);
        }
    }
    seen
}

pub fn links(vault: &VaultHandle) -> OpResult {
    let mut pairs = Vec::new();
    for page in cerbo_core::page::page_list(&vault.page_ctx).map_err(failed)? {
        let Ok(content) = object::object_read(&vault.page_ctx, &page.uuid) else { continue };
        for to in live_links(vault, &content) {
            pairs.push(json!({ "from": page.uuid, "to": to }));
        }
    }
    Ok(Value::Array(pairs))
}

pub fn outgoing_links(vault: &VaultHandle, id: &str) -> OpResult {
    let id = existing(vault, id)?;
    let content = object::object_read(&vault.page_ctx, &id).map_err(failed)?;
    let targets: Vec<Value> = live_links(vault, &content)
        .into_iter()
        .map(|to| {
            let title = meta_of(vault, &to).map(|m| m.title).unwrap_or_default();
            json!({ "uuid": to, "title": title })
        })
        .collect();
    Ok(Value::Array(targets))
}

pub fn backlinks(vault: &VaultHandle, id: &str) -> OpResult {
    let id = page_id(id)?;
    let _gate = vault.index_guard();
    let entries = semantic::backlinks(&vault.vault_ctx, &id, IndexOptions::default()).map_err(sem_err)?;
    serde_json::to_value(entries).map_err(failed)
}

/// Word search (spec `full-text-search`): pages ranked by the word index,
/// each with `score` and `snippet`; a query in double quotes matches only the
/// pages holding that exact text. Needs no model, so it runs here and not on
/// the embed worker.
pub fn search_text(
    vault: &VaultHandle,
    query: &str,
    limit: usize,
    types: Vec<String>,
    annotated: Vec<String>,
) -> OpResult {
    non_empty_query(query)?;
    let _gate = vault.index_guard();
    // Memories and the filters are applied in core, before the limit (spec
    // `agent-memory`, "Page tools skip memories"; change `improve-search`,
    // design D5).
    let options = SearchOptions { limit, types, annotated, exclude_memories: true };
    let hits = semantic::search_words(&vault.vault_ctx, query, &options, IndexOptions::default()).map_err(sem_err)?;
    serde_json::to_value(hits).map_err(failed)
}

/// An error for a query that is empty, or empty between its double quotes.
fn non_empty_query(query: &str) -> Result<(), RpcError> {
    let literal = query.trim().strip_prefix('"').and_then(|q| q.strip_suffix('"'));
    if query.trim().is_empty() || literal.is_some_and(|l| l.trim().is_empty()) {
        return Err(RpcError::failed("the search text is empty"));
    }
    Ok(())
}

/// Hybrid search (spec `hybrid-search`): `{hits, note?}`, the word and
/// meaning rankings fused. It runs on the embed worker, which embeds the
/// query; a vault without embeddings, or a model that does not load, gets
/// word hits and a `note`, never an error.
pub fn search_hybrid(
    vault: &VaultHandle,
    embed: &EmbedWorker,
    query: String,
    limit: usize,
    types: Vec<String>,
    annotated: Vec<String>,
) -> OpResult {
    non_empty_query(&query)?;
    let _gate = vault.index_guard();
    let options = SearchOptions { limit, types, annotated, exclude_memories: true };
    let ctx = vault.vault_ctx.clone();
    let results = embed
        .run(move |embedder| semantic::hybrid::search(&ctx, &query, &options, embedder, IndexOptions::default()))
        .map_err(failed)?
        .map_err(sem_err)?;
    serde_json::to_value(results).map_err(failed)
}

pub fn search_semantic(
    vault: &VaultHandle,
    embed: &EmbedWorker,
    query: String,
    limit: usize,
    types: Vec<String>,
    annotated: Vec<String>,
) -> OpResult {
    let _gate = vault.index_guard();
    // Memories are left out in core, before the limit (spec `agent-memory`,
    // "Page tools skip memories"; change `improve-search`, design D5).
    let options = SearchOptions { limit, types, annotated, exclude_memories: true };
    let ctx = vault.vault_ctx.clone();
    let hits = embed
        .run(move |embedder| semantic::search(&ctx, &query, &options, embedder, IndexOptions::default()))
        .map_err(failed)?
        .map_err(sem_err)?;
    serde_json::to_value(hits).map_err(failed)
}

pub fn similar(
    vault: &VaultHandle,
    embed: &EmbedWorker,
    page: &str,
    limit: usize,
    types: Vec<String>,
    annotated: Vec<String>,
) -> OpResult {
    let id = page_id(page)?;
    let _gate = vault.index_guard();
    // Memories are left out in core, before the limit (spec `agent-memory`,
    // "Page tools skip memories"; change `improve-search`, design D5).
    let options = SearchOptions { limit, types, annotated, exclude_memories: true };
    let ctx = vault.vault_ctx.clone();
    let hits = embed
        .run(move |embedder| semantic::similar(&ctx, &id, &options, embedder, IndexOptions::default()))
        .map_err(failed)?
        .map_err(sem_err)?;
    serde_json::to_value(hits).map_err(failed)
}

pub fn sparql(vault: &VaultHandle, query: &str) -> OpResult {
    let _gate = vault.index_guard();
    let output = semantic::query(&vault.vault_ctx, query, IndexOptions::default()).map_err(sem_err)?;
    serde_json::from_str(&output.to_json()).map_err(failed)
}

/// Runs a view's SPARQL query for `cerbo_core::view`. The caller holds the
/// index guard (it is not re-entrant), so this goes straight to the index.
fn view_queries(vault: &VaultHandle) -> impl Fn(&str) -> Result<Vec<String>, String> + '_ {
    move |query| {
        let output = semantic::query(&vault.vault_ctx, query, IndexOptions::default()).map_err(|e| e.to_string())?;
        cerbo_core::view::pages_from_output(&output)
    }
}

pub fn view_list(vault: &VaultHandle) -> OpResult {
    let views = cerbo_core::view::view_list(&vault.page_ctx).map_err(failed)?;
    serde_json::to_value(views).map_err(failed)
}

pub fn view_get(vault: &VaultHandle, id: &str) -> OpResult {
    let _gate = vault.index_guard();
    let run = view_queries(vault);
    let tree = cerbo_core::view::view_get(&vault.page_ctx, id, &run).map_err(failed)?;
    let memories = linked_memories(vault, &tree.uuid)?;
    with_memories(serde_json::to_value(tree).map_err(failed)?, memories)
}

// ── Databases (spec `agent-database-tools`) ─────────────────────────────────

pub fn database_list(vault: &VaultHandle) -> OpResult {
    let objects = object::object_list(&vault.page_ctx).map_err(failed)?;
    let mut list = Vec::new();
    for entry in objects.into_iter().filter(|o| o.object_type == ObjectType::Database) {
        let tables: Vec<String> = cerbo_core::database::database_read(&vault.page_ctx, &entry.uuid)
            .map(|db| db.tables.into_iter().map(|t| t.name).collect())
            .unwrap_or_default();
        list.push(json!({
            "uuid": entry.uuid,
            "title": entry.title,
            "virtualPath": entry.virtual_path,
            "tables": tables,
        }));
    }
    Ok(Value::Array(list))
}

pub fn database_read(vault: &VaultHandle, id: &str) -> OpResult {
    let id = page_id(id)?;
    let db = cerbo_core::database::database_read(&vault.page_ctx, &id).map_err(failed)?;
    let memories = linked_memories(vault, &db.uuid)?;
    with_memories(serde_json::to_value(db).map_err(failed)?, memories)
}

/// The pages of a class for a page picker; all pages with a note when the
/// index cannot answer or is busy: the picker never waits for it (spec
/// `database-editing`, design D2).
pub fn pages_of_class(vault: &VaultHandle, class: &str) -> OpResult {
    let Some(_gate) = vault.try_index_guard() else {
        let all = cerbo_core::class_pages::all_pages(&vault.page_ctx, "the index is busy, so all pages are listed").map_err(failed)?;
        return serde_json::to_value(all).map_err(failed);
    };
    let found = cerbo_core::class_pages::pages_of_class(&vault.vault_ctx, &vault.page_ctx, class).map_err(failed)?;
    serde_json::to_value(found).map_err(failed)
}

pub fn database_create(vault: &VaultHandle, title: &str, path: Option<String>) -> Written {
    let _gate = vault.index_guard();
    match cerbo_core::database_edit::database_create(&vault.page_ctx, title, path) {
        Ok(id) => written(&id, json!({ "uuid": id })),
        Err(e) => refused(failed(e)),
    }
}

pub fn database_edit(vault: &VaultHandle, id: &str, edit: cerbo_core::database_edit::DatabaseEdit) -> Written {
    let _gate = vault.index_guard();
    let id = match page_id(id) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    match cerbo_core::database_edit::database_edit(&vault.page_ctx, &id, edit) {
        Ok(result) => match serde_json::to_value(result) {
            Ok(value) => written(&id, value),
            Err(e) => Written { page: Some(id), result: Err(failed(e)) },
        },
        Err(e) => refused(failed(e)),
    }
}

// ── Canvases (spec `agent-canvas-tools`) ──────────────────────────────────────

pub fn canvas_list(vault: &VaultHandle) -> OpResult {
    let objects = object::object_list(&vault.page_ctx).map_err(failed)?;
    let mut list = Vec::new();
    for entry in objects.into_iter().filter(|o| o.object_type == ObjectType::Canvas) {
        // A canvas whose file does not read is still listed, with no counts.
        let counts = cerbo_core::canvas::canvas_read(&vault.page_ctx, &entry.uuid)
            .map(|c| (json!(c.canvas.nodes.len()), json!(c.canvas.edges.len())))
            .unwrap_or((Value::Null, Value::Null));
        list.push(json!({
            "uuid": entry.uuid,
            "title": entry.title,
            "virtualPath": entry.virtual_path,
            "nodes": counts.0,
            "edges": counts.1,
        }));
    }
    Ok(Value::Array(list))
}

/// A canvas with `objectTitle` on each `file` card whose object exists: the
/// title is looked up for the reader and is not part of the file.
pub fn canvas_read(vault: &VaultHandle, id: &str) -> OpResult {
    let id = page_id(id)?;
    let canvas = cerbo_core::canvas::canvas_read(&vault.page_ctx, &id).map_err(failed)?;
    let titles: Vec<Option<String>> = canvas
        .canvas
        .nodes
        .iter()
        .map(|node| node.object_uuid().and_then(|uuid| meta_of(vault, &uuid).ok()).map(|m| m.title))
        .collect();
    let mut value = serde_json::to_value(&canvas).map_err(failed)?;
    if let Some(nodes) = value.get_mut("nodes").and_then(Value::as_array_mut) {
        for (node, title) in nodes.iter_mut().zip(titles) {
            if let (Some(fields), Some(title)) = (node.as_object_mut(), title) {
                fields.insert("objectTitle".into(), Value::String(title));
            }
        }
    }
    let memories = linked_memories(vault, &canvas.uuid)?;
    with_memories(value, memories)
}

pub fn canvas_create(vault: &VaultHandle, title: &str, path: Option<String>) -> Written {
    let _gate = vault.index_guard();
    match cerbo_core::canvas::canvas_create(&vault.page_ctx, title, path) {
        Ok(id) => written(&id, json!({ "uuid": id })),
        Err(e) => refused(failed(e)),
    }
}

/// Apply operations to a canvas, all or none. A canvas changed since
/// `base_version` is a conflict, as a stale page edit is.
pub fn canvas_edit(
    vault: &VaultHandle,
    id: &str,
    operations: Vec<cerbo_core::canvas_edit::CanvasOp>,
    base_version: Option<&str>,
) -> Written {
    let _gate = vault.index_guard();
    let id = match page_id(id) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    match cerbo_core::canvas_edit::canvas_edit(&vault.page_ctx, &id, operations, base_version) {
        Ok(result) => {
            let (nodes, edges) = (result.canvas.canvas.nodes.len(), result.canvas.canvas.edges.len());
            match serde_json::to_value(&result) {
                Ok(mut value) => {
                    if let Some(fields) = value.as_object_mut() {
                        fields.insert("nodes".into(), json!(nodes));
                        fields.insert("edges".into(), json!(edges));
                    }
                    written(&id, value)
                }
                Err(e) => Written { page: Some(id), result: Err(failed(e)) },
            }
        }
        Err(e) if e.starts_with(cerbo_core::canvas::STALE_VERSION) => {
            refused(RpcError::new(cerbo_core::rpc::CODE_CONFLICT, e))
        }
        Err(e) => refused(failed(e)),
    }
}

// ── Writes ───────────────────────────────────────────────────────────────────
//
// Each returns the page it wrote, so the caller can attribute the file events.

/// A write's result and the page it touched.
pub struct Written {
    pub page: Option<String>,
    pub result: OpResult,
}

fn written(page: &str, result: Value) -> Written {
    Written { page: Some(page.to_string()), result: Ok(result) }
}

fn refused(error: RpcError) -> Written {
    Written { page: None, result: Err(error) }
}

pub fn page_create(vault: &VaultHandle, title: String, content: Option<String>, path: Option<String>) -> Written {
    let _gate = vault.index_guard();
    if title.trim().is_empty() {
        return refused(RpcError::failed("a page needs a title"));
    }
    let id = match cerbo_core::page::page_create(&vault.page_ctx, title) {
        Ok(id) => id,
        Err(e) => return refused(failed(e)),
    };
    let follow_up = (|| {
        if let Some(path) = path.filter(|p| !p.is_empty()) {
            cerbo_core::page::page_update_virtual_path(&vault.page_ctx, id.clone(), Some(path))?;
        }
        if let Some(content) = content {
            cerbo_core::page::page_write(&vault.page_ctx, id.clone(), content)?;
        }
        Ok::<(), String>(())
    })();
    match follow_up {
        Ok(()) => written(&id, json!({ "uuid": id })),
        // The page exists, empty or at the root; say what did not apply.
        Err(e) => Written { page: Some(id.clone()), result: Err(failed(format!("page {id} was created, but: {e}"))) },
    }
}

/// A fingerprint of a page's text, to notice that it changed.
fn fingerprint(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::hash::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// A fingerprint as the `version` an agent reads and sends back.
fn version_text(fingerprint: u64) -> String {
    format!("{fingerprint:016x}")
}

/// The fingerprint a `version` stands for; `None` when it is not one.
pub fn parse_version(version: &str) -> Option<u64> {
    u64::from_str_radix(version, 16).ok().filter(|_| version.len() == 16)
}

/// The fingerprint of page `id` as it is now; none when it cannot be read.
pub fn page_fingerprint(vault: &VaultHandle, id: &str) -> Option<u64> {
    let id = page_id(id).ok()?;
    object::object_read(&vault.page_ctx, &id).ok().map(|text| fingerprint(&text))
}

pub fn page_edit(vault: &VaultHandle, id: &str, content: String) -> Written {
    page_edit_if(vault, id, content, None)
}

/// Replace a page's text. With `base`, the fingerprint of the text the new
/// text was written against, the edit is refused with a conflict when the page
/// is not that text any more: a person's edit is never silently overwritten.
pub fn page_edit_if(vault: &VaultHandle, id: &str, content: String, base: Option<u64>) -> Written {
    let _gate = vault.index_guard();
    let id = match existing(vault, id) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    if let Some(base) = base {
        let now = object::object_read(&vault.page_ctx, &id).ok().map(|text| fingerprint(&text));
        if now != Some(base) {
            return refused(RpcError::new(
                cerbo_core::rpc::CODE_CONFLICT,
                format!(
                    "the page {id} changed after this edit was requested, so it was not applied and the page is \
                     unchanged; read the page again and make the edit again"
                ),
            ));
        }
    }
    match cerbo_core::page::page_write(&vault.page_ctx, id.clone(), content) {
        Ok(_) => written(&id, json!({ "uuid": id })),
        Err(e) => refused(failed(e)),
    }
}

pub fn page_rename(vault: &VaultHandle, id: &str, title: String) -> Written {
    let _gate = vault.index_guard();
    let id = match existing(vault, id) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    if title.trim().is_empty() {
        return refused(RpcError::failed("a page needs a title"));
    }
    match cerbo_core::page::page_update_title(&vault.page_ctx, id.clone(), title) {
        Ok(()) => {
            semantic::sync_objects(&vault.vault_ctx, std::slice::from_ref(&id));
            written(&id, json!({ "uuid": id }))
        }
        Err(e) => refused(failed(e)),
    }
}

pub fn page_move(vault: &VaultHandle, id: &str, path: Option<String>) -> Written {
    let _gate = vault.index_guard();
    let id = match existing(vault, id) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    match cerbo_core::page::page_update_virtual_path(&vault.page_ctx, id.clone(), path) {
        Ok(()) => written(&id, json!({ "uuid": id })),
        Err(e) => refused(failed(e)),
    }
}

pub fn page_trash(vault: &VaultHandle, id: &str) -> Written {
    let _gate = vault.index_guard();
    let id = match existing(vault, id) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    match cerbo_core::page::page_delete(&vault.page_ctx, id.clone()) {
        Ok(()) => written(&id, json!({ "uuid": id, "trashed": true })),
        Err(e) => refused(failed(e)),
    }
}

// ── Attachment writes (change `agent-attachment-tools`) ──────────────────────

/// The most bytes `attachment_create` stores from a file or an address.
pub const ATTACHMENT_SOURCE_LIMIT: u64 = 256 * 1024 * 1024;

/// What `attachment_create` asks for, checked before a person is asked about
/// it: exactly one source, and a `file` that exists within the size limit.
pub fn check_attachment_create(file: Option<&str>, url: Option<&str>) -> Result<(), RpcError> {
    let file = file.filter(|f| !f.trim().is_empty());
    let url = url.filter(|u| !u.trim().is_empty());
    match (file, url) {
        (Some(_), Some(_)) | (None, None) => Err(RpcError::new(
            cerbo_core::rpc::CODE_BAD_REQUEST,
            "attachment_create takes exactly one source: `file` (a path) or `url` (an http or https address); \
             nothing was added",
        )),
        (None, Some(url)) => {
            let url = url.trim();
            if url.starts_with("https://") || url.starts_with("http://") {
                Ok(())
            } else {
                Err(RpcError::new(
                    cerbo_core::rpc::CODE_BAD_REQUEST,
                    format!("only http and https addresses can be fetched, not {url:?}; nothing was added"),
                ))
            }
        }
        (Some(file), None) => {
            let meta = std::fs::metadata(file)
                .map_err(|e| RpcError::failed(format!("cannot read the file {file}: {e}; nothing was added")))?;
            if !meta.is_file() {
                return Err(RpcError::failed(format!("{file} is not a file; nothing was added")));
            }
            if meta.len() > ATTACHMENT_SOURCE_LIMIT {
                return Err(RpcError::failed(format!(
                    "{file} is over {} MiB, the most an attachment may be; nothing was added",
                    ATTACHMENT_SOURCE_LIMIT / (1024 * 1024)
                )));
            }
            Ok(())
        }
    }
}

/// The path a `file://` address names; `None` for anything else.
pub fn file_uri_path(given: &str) -> Option<String> {
    let rest = given.trim().strip_prefix("file://")?;
    // `file:///path` and `file://localhost/path`.
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    path.starts_with('/').then(|| cerbo_core::http::percent_decode(path).unwrap_or_else(|_| path.to_string()))
}

/// The markdown that references an attachment: an embed for a picture.
fn attachment_reference(title: &str, uuid: &str, mime: Option<&str>) -> String {
    let embed = if mime.is_some_and(|m| m.starts_with("image/")) { "!" } else { "" };
    format!("{embed}[{title}](cerbo:///{uuid})")
}

pub fn attachment_create(
    vault: &VaultHandle,
    file: Option<String>,
    url: Option<String>,
    title: Option<String>,
    path: Option<String>,
) -> Written {
    if let Err(e) = check_attachment_create(file.as_deref(), url.as_deref()) {
        return refused(e);
    }
    let title = title.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    let _gate = vault.index_guard();
    let added = match (file, url) {
        (Some(file), _) => {
            let source = std::path::Path::new(&file);
            let name = title.or_else(|| source.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
            object::attachment_add_file_in(&vault.page_ctx, source, &name, path)
        }
        (None, Some(url)) => {
            let url = url.trim();
            cerbo_core::http::fetch_bytes(url, ATTACHMENT_SOURCE_LIMIT).and_then(|(bytes, content_type)| {
                let name = title
                    .unwrap_or_else(|| cerbo_core::http::fetched_file_name(url, content_type.as_deref(), "download"));
                object::attachment_add_bytes_in(&vault.page_ctx, &name, path, &bytes)
            })
        }
        (None, None) => unreachable!("checked above"),
    };
    let id = match added {
        Ok(id) => id,
        Err(e) => return refused(failed(format!("{e}; nothing was added"))),
    };
    match meta_of(vault, &id) {
        Ok(meta) => {
            let reference = attachment_reference(&meta.title, &id, meta.mime_type.as_deref());
            written(
                &id,
                json!({
                    "uuid": id,
                    "title": meta.title,
                    "mime_type": meta.mime_type,
                    "virtualPath": meta.virtual_path.unwrap_or_default(),
                    "reference": reference,
                }),
            )
        }
        Err(_) => written(&id, json!({ "uuid": id })),
    }
}

/// The id of `attachment` when it is an Attachment object.
fn existing_attachment(vault: &VaultHandle, attachment: &str) -> Result<String, RpcError> {
    let id = existing(vault, attachment)?;
    object::require_attachment(&vault.page_ctx, &id).map_err(failed)?;
    Ok(id)
}

pub fn attachment_rename(vault: &VaultHandle, attachment: &str, title: String) -> Written {
    let _gate = vault.index_guard();
    let id = match existing_attachment(vault, attachment) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    if title.trim().is_empty() {
        return refused(RpcError::failed("an attachment needs a title"));
    }
    match object::object_rename(&vault.page_ctx, &id, &title) {
        Ok(()) => written(&id, json!({ "uuid": id, "title": title.trim() })),
        Err(e) => refused(failed(e)),
    }
}

pub fn attachment_move(vault: &VaultHandle, attachment: &str, path: Option<String>) -> Written {
    let _gate = vault.index_guard();
    let id = match existing_attachment(vault, attachment) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    let path = path.map(|p| p.trim().trim_matches('/').to_string()).filter(|p| !p.is_empty());
    if let Some(p) = &path
        && let Err(e) = cerbo_core::vault::validate_virtual_path(p)
    {
        return refused(failed(format!("invalid path {p:?}: {e}")));
    }
    match object::object_move(&vault.page_ctx, &id, path.clone()) {
        Ok(()) => written(&id, json!({ "uuid": id, "virtualPath": path.unwrap_or_default() })),
        Err(e) => refused(failed(e)),
    }
}

pub fn attachment_trash(vault: &VaultHandle, attachment: &str) -> Written {
    let _gate = vault.index_guard();
    let id = match existing_attachment(vault, attachment) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    match object::attachment_delete(&vault.page_ctx, &id) {
        Ok(()) => written(&id, json!({ "uuid": id, "trashed": true })),
        Err(e) => refused(failed(e)),
    }
}

pub fn view_create(vault: &VaultHandle, title: &str, nodes: &[cerbo_core::view::ViewNode]) -> Written {
    let _gate = vault.index_guard();
    let run = view_queries(vault);
    match cerbo_core::view::view_create(&vault.page_ctx, title, nodes, &run) {
        Ok(id) => written(&id, json!({ "uuid": id })),
        Err(e) => refused(failed(e)),
    }
}

pub fn view_update(
    vault: &VaultHandle,
    id: &str,
    title: Option<&str>,
    nodes: &[cerbo_core::view::ViewNode],
) -> Written {
    let _gate = vault.index_guard();
    let run = view_queries(vault);
    match cerbo_core::view::view_update(&vault.page_ctx, id, title, nodes, &run) {
        Ok(()) => written(id, json!({ "uuid": id })),
        Err(e) => refused(failed(e)),
    }
}

pub fn view_delete(vault: &VaultHandle, id: &str) -> Written {
    let _gate = vault.index_guard();
    match cerbo_core::view::view_delete(&vault.page_ctx, id) {
        Ok(()) => written(id, json!({ "uuid": id, "trashed": true })),
        Err(e) => refused(failed(e)),
    }
}

pub fn link_add(vault: &VaultHandle, from: &str, to: &str) -> Written {
    let _gate = vault.index_guard();
    let from = match existing(vault, from) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    let to = match existing(vault, to) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    let content = match object::object_read(&vault.page_ctx, &from) {
        Ok(c) => c,
        Err(e) => return refused(failed(e)),
    };
    if live_links(vault, &content).contains(&to) {
        return written(&from, json!({ "uuid": from, "added": false }));
    }
    let title = meta_of(vault, &to).map(|m| m.title).unwrap_or_else(|_| to.clone());
    let separator = if content.is_empty() || content.ends_with('\n') { "" } else { "\n" };
    let updated = format!("{content}{separator}\n[{title}](cerbo:///{to})\n");
    match cerbo_core::page::page_write(&vault.page_ctx, from.clone(), updated) {
        Ok(_) => written(&from, json!({ "uuid": from, "added": true })),
        Err(e) => refused(failed(e)),
    }
}

// ── Index and trash ──────────────────────────────────────────────────────────

/// The state of the vault's index: the graph, the embeddings counted over
/// pages and memories apart, and the word index (change `improve-search`,
/// task 4.2). Catches the graph up with the files unless it is stale, so the
/// counts cover pages saved a moment ago; it never embeds or rebuilds.
pub fn index_status(vault: &VaultHandle) -> OpResult {
    use cerbo_core::semantic::{EmbeddingStatus, IndexLocation, IndexState, SemanticIndex};
    let _gate = vault.index_guard();
    let location = IndexLocation::for_vault(&vault.vault_ctx.global.cache_dir, &vault.root).map_err(failed)?;
    let Some(state) = IndexState::load(&location.state_path()).map_err(failed)? else {
        let pages = page_list(vault)?.as_array().map_or(0, Vec::len);
        return Ok(json!({
            "built": false,
            "usable": false,
            "stale": false,
            "graphStale": false,
            "pages": pages,
            "embeddedPages": 0,
            "embeddedMemories": 0,
            "stalePages": 0,
            "wordIndex": "missing",
        }));
    };
    let usable = state.matches(&location);
    let graph_stale = state.stale || location.stale_path().exists();
    let mut index = if usable {
        SemanticIndex::open_existing(&vault.vault_ctx, IndexOptions::default()).map_err(sem_err)?
    } else {
        None
    };
    let counts = match index.as_mut() {
        Some(index) => {
            if !graph_stale {
                index.catch_up(None).map_err(sem_err)?;
            }
            index.embedding_status().map_err(sem_err)?
        }
        None => EmbeddingStatus { pages: page_list(vault)?.as_array().map_or(0, Vec::len), ..Default::default() },
    };
    let generation = index.as_ref().map_or(state.generation, |i| i.state().generation);
    let word_index = if !location.lexical_path(generation).exists() {
        "missing"
    } else if graph_stale {
        "stale"
    } else {
        "current"
    };
    Ok(json!({
        "built": true,
        "usable": usable,
        "stale": graph_stale || counts.stale_pages > 0,
        "graphStale": graph_stale,
        "generation": generation,
        "pages": counts.pages,
        "embeddedPages": counts.embedded_pages,
        "embeddedMemories": counts.embedded_memories,
        "stalePages": counts.stale_pages,
        "wordIndex": word_index,
    }))
}

pub fn index_rebuild(vault: &VaultHandle) -> Written {
    let _gate = vault.index_guard();
    match cerbo_core::metadata_index::index_vault(&vault.vault_ctx, IndexOptions::default()) {
        Ok(stats) => written(
            "index",
            json!({
                "pagesProcessed": stats.pages_processed,
                "linksFound": stats.links_found,
                "annotationsFound": stats.annotations_found,
                "triples": stats.triples,
                "errors": stats.errors.len(),
                "indexErrors": stats.index_errors,
            }),
        ),
        Err(e) => refused(failed(e)),
    }
}

pub fn trash_list(vault: &VaultHandle) -> OpResult {
    cerbo_core::trash::list(&vault.page_ctx).map_err(failed)
}

pub fn page_restore(vault: &VaultHandle, page: &str) -> Written {
    let _gate = vault.index_guard();
    let id = match page_id(page) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    match cerbo_core::trash::restore(&vault.page_ctx, &id) {
        Ok(done) => written(&id, done),
        Err(e) => refused(failed(e)),
    }
}

/// The prefix and namespace of an import: both or neither.
fn import_registration<'a>(
    prefix: Option<&'a str>,
    namespace: Option<&'a str>,
) -> Result<Option<(&'a str, &'a str)>, RpcError> {
    match (prefix, namespace) {
        (Some(p), Some(n)) => Ok(Some((p, n))),
        (None, None) => Ok(None),
        _ => Err(RpcError::failed("give the prefix and the namespace together, or neither")),
    }
}

/// Refuse a bad import before anyone is asked about it.
pub fn check_ontology_import(
    vault: &VaultHandle,
    url: &str,
    prefix: Option<&str>,
    namespace: Option<&str>,
) -> Result<(), RpcError> {
    let registration = import_registration(prefix, namespace)?;
    cerbo_core::ontology::check_import(&vault.page_ctx, url, registration).map_err(failed)
}

pub fn ontology_import(vault: &VaultHandle, url: &str, prefix: Option<&str>, namespace: Option<&str>) -> Written {
    let registration = match import_registration(prefix, namespace) {
        Ok(r) => r,
        Err(e) => return refused(e),
    };
    let _gate = vault.index_guard();
    match cerbo_core::ontology::import(&vault.page_ctx, url, registration) {
        Ok(done) => {
            let uuid = done["uuid"].as_str().unwrap_or_default().to_string();
            written(&uuid, done)
        }
        Err(e) => refused(failed(e)),
    }
}

// ── Ontology ─────────────────────────────────────────────────────────────────

pub fn ontology_list(vault: &VaultHandle) -> OpResult {
    cerbo_core::ontology::list(&vault.page_ctx).map_err(failed)
}

pub fn ontology_types(vault: &VaultHandle, prefix: &str) -> OpResult {
    let types = cerbo_core::ontology::types(&vault.page_ctx, prefix).map_err(failed)?;
    // A built-in vocabulary has no ontology object, so no memory can link to it.
    let memories = match types["ontology"].as_str() {
        Some(uuid) => linked_memories(vault, uuid)?,
        None => Value::Array(Vec::new()),
    };
    with_memories(types, memories)
}

pub fn ontology_create(vault: &VaultHandle, prefix: &str, title: Option<&str>) -> Written {
    let _gate = vault.index_guard();
    match cerbo_core::ontology::create(&vault.page_ctx, prefix, title) {
        Ok(made) => {
            let uuid = made["uuid"].as_str().unwrap_or_default().to_string();
            written(&uuid, made)
        }
        Err(e) => refused(failed(e)),
    }
}

pub fn ontology_add_type(
    vault: &VaultHandle,
    prefix: &str,
    name: &str,
    label: Option<&str>,
    comment: Option<&str>,
    parent: Option<&str>,
) -> Written {
    let _gate = vault.index_guard();
    // The ontology object the type lands in, to attribute the file events.
    let ontology = cerbo_core::prefix_map::PrefixMap::load(&vault.page_ctx.config_dir)
        .ok()
        .and_then(|m| m.prefixes.get(prefix).and_then(|e| e.ontology.clone()));
    match cerbo_core::ontology::add_type(&vault.page_ctx, prefix, name, label, comment, parent) {
        Ok(done) => match ontology {
            Some(uuid) => written(&uuid, done),
            None => Written { page: None, result: Ok(done) },
        },
        Err(e) => refused(failed(e)),
    }
}

// ── Git ──────────────────────────────────────────────────────────────────────

/// The vault's agent attribution journal (design D9), in the cache.
pub fn git_journal_path(vault: &VaultHandle) -> std::path::PathBuf {
    cerbo_core::git::journal::journal_path(&vault.vault_ctx.global.cache_dir, &vault.info.id)
}

/// Note in the agent journal that `agent` wrote to the object `object`
/// (design D9), so the next commit names it. Only for git-backed vaults and
/// object ids; a failure is logged, never fails the write that was made.
pub fn record_agent_write(vault: &VaultHandle, object: &str, agent: &str) {
    let Ok(uuid) = page_id(object) else { return };
    if !cerbo_core::git::is_git_backed(&vault.root) {
        return;
    }
    if let Err(e) = cerbo_core::git::journal::record_agent_write(&git_journal_path(vault), &uuid, agent) {
        eprintln!("cerboid: cannot record an agent write for git: {e}");
    }
}

/// Commit every uncommitted change of the vault (spec `vault-git` "Commit on
/// request"), run from the vault's write queue so no page write lands in the
/// middle of it.
///
/// With `expected`, the [`git_commit_draft_fingerprint`] of the changes a
/// person saw (an agent's commit they approved, or the Commit dialog's draft
/// request), the commit is refused with a conflict when the changes are not
/// those any more: such a commit never holds changes the person did not see.
///
/// With `deadline`, a commit that has not begun writing by then is refused
/// with [`cerbo_core::rpc::CODE_TIMED_OUT`] and commits nothing (the commit
/// at exit, design D10: its caller stops waiting at that time).
pub fn git_commit(
    vault: &VaultHandle,
    body: Option<&str>,
    trigger: cerbo_core::git::Trigger,
    expected: Option<u64>,
    deadline: Option<std::time::SystemTime>,
) -> Written {
    use cerbo_core::git::{self, CommitOutcome, CommitRequest};
    let _gate = vault.index_guard();
    let missed = || {
        refused(RpcError::new(
            cerbo_core::rpc::CODE_TIMED_OUT,
            "the commit did not start before its deadline, so nothing was committed",
        ))
    };
    if deadline.is_some_and(|d| std::time::SystemTime::now() >= d) {
        return missed();
    }
    if let Some(expected) = expected
        && git_commit_draft_fingerprint(vault, trigger) != expected
    {
        let message = match trigger {
            git::Trigger::Agent => {
                "the vault changed after this commit was approved, so nothing was committed; ask for the commit again"
            }
            _ => "the vault changed after these changes were shown, so nothing was committed; look at them again and commit",
        };
        return refused(RpcError::new(cerbo_core::rpc::CODE_CONFLICT, message));
    }
    let journal = git_journal_path(vault);
    let fallback = git::cerbo_identity(&vault.vault_ctx.global.config_dir);
    let request = CommitRequest {
        trigger,
        body,
        journal: Some(&journal),
        fallback_identity: fallback.as_ref().map(|(n, e)| (n.as_str(), e.as_str())),
        deadline,
    };
    match git::commit(&vault.root, &request) {
        Ok(CommitOutcome::NothingToCommit { other_files }) => Written {
            page: None,
            result: Ok(json!({ "committed": false, "other_files": other_files })),
        },
        Ok(CommitOutcome::Committed(report)) => {
            let mut value = serde_json::to_value(&report).unwrap_or_default();
            value["committed"] = Value::Bool(true);
            Written { page: None, result: Ok(value) }
        }
        Err(git::GitError::DeadlinePassed) => missed(),
        Err(e) => refused(failed(e)),
    }
}

/// A git failure as an error for a client or an agent; its text never holds
/// a credential.
fn git_failed(e: impl std::fmt::Display) -> RpcError {
    RpcError::failed(cerbo_core::git::redact_credentials(&e.to_string()))
}

/// The vault's repository for a read tool, or the error to give.
fn git_repo(vault: &VaultHandle) -> Result<cerbo_core::git::VaultRepo, RpcError> {
    if !cerbo_core::git::is_git_backed(&vault.root) {
        return Err(RpcError::failed(format!("the vault \"{}\" is not git-backed", vault.info.name)));
    }
    cerbo_core::git::open(&vault.root).map_err(git_failed)
}

/// Uncommitted changes in vault terms, how the branch stands against
/// `origin`, and when the vault was last fetched (spec `agent-vault-git`
/// "Read tools"). Never the remote URL.
pub fn git_status(vault: &VaultHandle) -> OpResult {
    let repo = git_repo(vault)?;
    let status = repo.status().map_err(git_failed)?;
    let counts = repo.remote_counts().map_err(git_failed)?;
    let mut value = serde_json::to_value(&status).map_err(failed)?;
    value["clean"] = Value::Bool(status.is_clean());
    value["branch"] = json!(counts.branch);
    value["has_remote"] = Value::Bool(counts.has_remote);
    value["ahead"] = json!(counts.ahead);
    value["behind"] = json!(counts.behind);
    value["last_fetch"] = json!(cerbo_core::git::fetch::last_fetched(&vault.vault_ctx.global, &vault.info.id));
    // The commit HEAD is at (null before the first): a client sees a new
    // commit even when the change counts read the same before and after it
    // (change `history-preview-restore`).
    let head = repo.repository().head().ok().and_then(|h| h.target()).map(|oid| oid.to_string());
    value["head"] = json!(head);
    Ok(value)
}

/// The most commits one `git_log` call lists.
const GIT_LOG_MAX: usize = 1000;

/// History newest first; with `object`, only the commits that changed it,
/// each with that object's `changes` (spec `agent-vault-git` "History of a
/// page").
pub fn git_log(vault: &VaultHandle, object: Option<&str>, limit: Option<usize>) -> OpResult {
    let object = match object.map(str::trim).filter(|o| !o.is_empty()) {
        Some(given) => Some(
            cerbo_core::git::canonical_uuid(given)
                .ok_or_else(|| RpcError::failed(format!("not an object uuid: {given:?}")))?,
        ),
        None => None,
    };
    let limit = limit.unwrap_or(50).clamp(1, GIT_LOG_MAX);
    let entries = git_repo(vault)?.log(object.as_deref(), limit).map_err(git_failed)?;
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let changes = object.as_ref().map(|uuid| {
            let mut changes: Vec<String> = entry
                .trailers
                .objects
                .iter()
                .filter(|o| o.uuid.eq_ignore_ascii_case(uuid))
                .flat_map(|o| o.changes.iter().cloned())
                .collect();
            for r in entry.trailers.resolved.iter().filter(|r| r.uuid.eq_ignore_ascii_case(uuid)) {
                changes.push(format!("resolved {} {}", r.kind, r.outcome));
            }
            changes
        });
        let mut value = serde_json::to_value(&entry).map_err(failed)?;
        if let Some(changes) = changes {
            value["changes"] = json!(changes);
        }
        out.push(value);
    }
    Ok(Value::Array(out))
}

/// One commit with its objects and the text diff of each changed page.
pub fn git_show(vault: &VaultHandle, commit: Option<&str>) -> OpResult {
    let show = git_repo(vault)?.show(commit).map_err(git_failed)?;
    serde_json::to_value(&show).map_err(failed)
}

/// What commit `commit` changed in object `object`'s text files (the History
/// tab's Preview, spec `vault-git`).
pub fn git_object_versions(vault: &VaultHandle, object: &str, commit: Option<&str>) -> OpResult {
    let id = page_id(object)?;
    let repo = git_repo(vault)?;
    // Without a commit: how the object now differs from HEAD (the vault
    // history's View diff).
    let versions = match commit {
        Some(commit) => repo.object_versions(commit, &id),
        None => repo.object_changes(&id),
    }
    .map_err(git_failed)?;
    serde_json::to_value(&versions).map_err(failed)
}

/// Bring object `object` back as commit `commit` left it — its title and
/// folder through a person's rename and move, its `page.md` through the page
/// write, every other file as stored ([`restore_files`]) — and commit that
/// object alone as a new commit on top, whose body names the restored commit
/// (the History tab's Restore, spec `vault-git`). Older commits stay.
pub fn git_restore(vault: &VaultHandle, object: &str, commit: &str) -> Written {
    use cerbo_core::git::{self, AgentJournal, CommitOutcome, Trigger};
    let id = match existing(vault, object) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    let repo = match git_repo(vault) {
        Ok(repo) => repo,
        Err(e) => return refused(e),
    };
    let at = match repo.object_at(commit, &id) {
        Ok(Some(at)) => at,
        Ok(None) => return refused(RpcError::failed(format!("the commit {commit} holds no object {id}; nothing was restored"))),
        Err(e) => return refused(git_failed(e)),
    };
    let old = match ObjectMeta::from_turtle(&at.meta, Some(&id)) {
        Ok(meta) => meta,
        Err(e) => return refused(failed(e)),
    };
    if let Err(w) = revert_object(vault, &id, &old, &at.files) {
        return w;
    }
    let short = &at.commit[..at.commit.len().min(7)];
    let body = format!("Restored from {short}.");
    let fallback = git::cerbo_identity(&vault.vault_ctx.global.config_dir);
    let outcome = repo.commit_objects_with_body(
        std::slice::from_ref(&id),
        Trigger::User,
        &AgentJournal::new(),
        fallback.as_ref().map(|(n, e)| (n.as_str(), e.as_str())),
        Some(&body),
    );
    match outcome {
        Ok(CommitOutcome::NothingToCommit { .. }) => written(&id, json!({ "committed": false })),
        Ok(CommitOutcome::Committed(report)) => {
            // Agent edits noted for the object were replaced by the restore:
            // a later commit must not credit them.
            if let Err(e) = git::journal::clear_objects(&git_journal_path(vault), [id.as_str()]) {
                eprintln!("cerboid: cannot update the agent journal: {e}");
            }
            let mut value = serde_json::to_value(&report).unwrap_or_default();
            value["committed"] = Value::Bool(true);
            written(&id, value)
        }
        Err(e) => Written { page: Some(id), result: Err(git_failed(e)) },
    }
}

/// Bring the live object `id` to the state `old` (its metadata) and `files`
/// (every file of its folder) describe, as a commit left it: its title and
/// folder through a person's rename and move, its `page.md` through the page
/// write, every other file as stored ([`restore_files`]); then its index.
/// Whether anything changed; the refusal of the write that failed otherwise.
fn revert_object(
    vault: &VaultHandle,
    id: &str,
    old: &ObjectMeta,
    files: &std::collections::BTreeMap<String, Vec<u8>>,
) -> Result<bool, Written> {
    let now = meta_of(vault, id).map_err(refused)?;
    let mut changed = false;
    if now.title != old.title {
        let w = page_rename(vault, id, old.title.clone());
        if w.result.is_err() {
            return Err(w);
        }
        changed = true;
    }
    if now.virtual_path != old.virtual_path {
        let w = page_move(vault, id, old.virtual_path.clone());
        if w.result.is_err() {
            return Err(w);
        }
        changed = true;
    }
    let page = files.get(cerbo_core::layout::PAGE_FILE).map(|b| String::from_utf8_lossy(b).into_owned());
    if let Some(text) = page.as_ref() {
        if object::object_read(&vault.page_ctx, id).ok().as_deref() != Some(text.as_str()) {
            let w = page_edit_if(vault, id, text.clone(), None);
            if w.result.is_err() {
                return Err(w);
            }
            changed = true;
        }
    }
    let _gate = vault.index_guard();
    let has_page = page.is_some();
    let left = |path: &str| {
        path == "meta.ttl" || (has_page && (path == cerbo_core::layout::PAGE_FILE || path == "annotations.ttl"))
    };
    match restore_files(&object::object_path(&vault.page_ctx, id), files, &left) {
        Ok(true) => {
            semantic::sync_objects(&vault.vault_ctx, std::slice::from_ref(&id.to_string()));
            changed = true;
        }
        Ok(false) => {}
        Err(e) => return Err(refused(RpcError::failed(format!("cannot restore the files of {id}: {e}")))),
    }
    Ok(changed)
}

/// Put object `object` back as HEAD has it, committing nothing (the vault
/// history's Discard changes; spec `vault-git`, "Discarding an object's
/// uncommitted changes"). By where HEAD and the vault hold the object:
///
/// | HEAD | now | does | answer |
/// |---|---|---|---|
/// | live | live | [`revert_object`] | `reverted` / `unchanged` |
/// | live | trash | restore from the trash, then revert | `restored` |
/// | live | gone | recreate the folder from HEAD | `restored` |
/// | absent | live | move to the trash | `trashed` |
/// | absent | trash | nothing | `unchanged` |
/// | trash | live | move to the trash, as HEAD's entry | `trashed` |
/// | trash | trash | the entry's files from HEAD | `reverted` / `unchanged` |
/// | trash | gone | recreate HEAD's entry | `restored` |
///
/// Works on a detached HEAD (no commit is made); refused while a sync waits
/// on conflicts.
pub fn git_discard(vault: &VaultHandle, object: &str) -> Written {
    use cerbo_core::layout::TRASH_DIR;
    let id = match page_id(object) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    let repo = match git_repo(vault) {
        Ok(repo) => repo,
        Err(e) => return refused(e),
    };
    match repo.sync_state() {
        Ok(None) => {}
        Ok(Some(_)) => {
            return refused(RpcError::failed(
                "a sync is waiting on conflicts: resolve or abort it first; nothing was discarded",
            ))
        }
        Err(e) => return refused(git_failed(e)),
    }
    let head = match repo.head_object(&id) {
        Ok(head) => head,
        Err(e) => return refused(git_failed(e)),
    };
    let live = object::object_path(&vault.page_ctx, &id).is_dir();
    let trashed = match cerbo_core::trash::entry_of(&vault.page_ctx, &id) {
        Ok(entry) => entry,
        Err(e) => return refused(failed(e)),
    };
    let done = |result: &str| written(&id, json!({ "uuid": id, "result": result }));
    let io = |what: &str, e: std::io::Error| refused(RpcError::failed(format!("cannot {what} {id}: {e}")));
    let all = |_: &str| false;

    let result = match head {
        None if live => {
            let w = page_trash(vault, &id);
            if w.result.is_err() {
                return w;
            }
            "trashed"
        }
        None if trashed.is_some() => "unchanged",
        None => {
            return refused(RpcError::failed(format!(
                "neither the last commit nor the vault holds an object {id}; nothing was discarded"
            )))
        }
        Some(head) if head.trashed.is_none() => {
            let old = match head.files.get("meta.ttl").map(|b| String::from_utf8_lossy(b).into_owned()) {
                Some(text) => match ObjectMeta::from_turtle(&text, Some(&id)) {
                    Ok(meta) => meta,
                    Err(e) => return refused(failed(e)),
                },
                None => return refused(RpcError::failed(format!("the last commit holds no metadata of {id}"))),
            };
            let mut restored = false;
            if !live {
                if trashed.is_some() {
                    let w = page_restore(vault, &id);
                    if w.result.is_err() {
                        return w;
                    }
                } else {
                    // Gone for good (the trash was emptied): the folder as
                    // HEAD has it, then its index.
                    let _gate = vault.index_guard();
                    if let Err(e) = cerbo_core::trash::recreate(&vault.page_ctx, &id, &head.files) {
                        return refused(failed(e));
                    }
                    semantic::sync_objects(&vault.vault_ctx, std::slice::from_ref(&id));
                }
                restored = true;
            }
            let mut changed = match revert_object(vault, &id, &old, &head.files) {
                Ok(changed) => changed,
                Err(w) => return w,
            };
            // The writes above stamp `meta.ttl` (its modification time), and
            // a retype or an annotation lives there too: the file itself as
            // HEAD has it, so the object leaves the status.
            if let Some(meta) = head.files.get("meta.ttl") {
                let _gate = vault.index_guard();
                let path = object::object_path(&vault.page_ctx, &id).join("meta.ttl");
                if std::fs::read(&path).ok().as_deref() != Some(meta.as_slice()) {
                    if let Err(e) = cerbo_core::fsio::write_atomic(&path, meta) {
                        return io("restore the metadata of", e);
                    }
                    semantic::sync_objects(&vault.vault_ctx, std::slice::from_ref(&id));
                    changed = true;
                }
            }
            match (restored, changed) {
                (true, _) => "restored",
                (false, true) => "reverted",
                (false, false) => "unchanged",
            }
        }
        Some(head) => {
            // HEAD holds it in the trash: back there, under the entry's name.
            let name = head.trashed.clone().unwrap_or_default();
            let entry = vault.root.join(TRASH_DIR).join(&name);
            let _gate = vault.index_guard();
            let result = if live {
                if let Err(e) = cerbo_core::page::page_delete(&vault.page_ctx, id.clone()) {
                    return refused(failed(e));
                }
                if !entry.exists() {
                    let moved = match cerbo_core::trash::entry_of(&vault.page_ctx, &id) {
                        Ok(Some(new)) => std::fs::rename(vault.root.join(TRASH_DIR).join(new), &entry),
                        Ok(None) => Ok(()),
                        Err(e) => return refused(failed(e)),
                    };
                    if let Err(e) = moved {
                        return io("move to the trash", e);
                    }
                }
                "trashed"
            } else if entry.is_dir() {
                "reverted"
            } else {
                "restored"
            };
            match restore_files(&entry, &head.files, &all) {
                Ok(false) if result == "reverted" => "unchanged",
                Ok(_) => result,
                Err(e) => return io("bring back", e),
            }
        }
    };
    // Agent edits noted for the object were discarded with the rest: a later
    // commit must not credit them.
    if result != "unchanged" {
        if let Err(e) = cerbo_core::git::journal::clear_objects(&git_journal_path(vault), [id.as_str()]) {
            eprintln!("cerboid: cannot update the agent journal: {e}");
        }
    }
    done(result)
}

/// Remove every entry of the vault trash for good (spec `object-trash`,
/// "Emptying the trash"): `{"removed": n}`. Refused while a sync of a
/// git-backed vault waits on conflicts, whose files may lie in the trash.
pub fn trash_empty(vault: &VaultHandle) -> Written {
    let _gate = vault.index_guard();
    if cerbo_core::git::is_git_backed(&vault.root) {
        match cerbo_core::git::open(&vault.root).and_then(|repo| repo.sync_state()) {
            Ok(None) => {}
            Ok(Some(_)) => {
                return refused(RpcError::failed(
                    "a sync is waiting on conflicts: resolve or abort it first; the trash was not emptied",
                ))
            }
            Err(e) => return refused(git_failed(e)),
        }
    }
    match cerbo_core::trash::empty(&vault.page_ctx) {
        Ok(removed) => Written { page: None, result: Ok(json!({ "removed": removed })) },
        Err(e) => refused(failed(e)),
    }
}

/// Make object folder `dir` hold `files` (as a commit left them): write each
/// file whose bytes differ and remove the files it has that `files` has not.
/// The paths `left` names are not touched: for a live object `meta.ttl`,
/// left to rename and move, and `page.md` (with its `annotations.ttl`, which
/// the page write remakes), left to the page write when the commit has one.
/// A folder that is not there is made. Whether anything changed.
fn restore_files(
    dir: &std::path::Path,
    files: &std::collections::BTreeMap<String, Vec<u8>>,
    left: &dyn Fn(&str) -> bool,
) -> std::io::Result<bool> {
    let mut changed = false;
    if !dir.is_dir() {
        std::fs::create_dir_all(dir)?;
        changed = true;
    }
    for (path, bytes) in files {
        if left(path) {
            continue;
        }
        let target = dir.join(path);
        if std::fs::read(&target).ok().as_deref() == Some(bytes.as_slice()) {
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        cerbo_core::fsio::write_atomic(&target, bytes)?;
        changed = true;
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                stack.push(path);
                continue;
            }
            let Ok(rel) = path.strip_prefix(dir) else { continue };
            let rel = rel.to_string_lossy().replace('\\', "/");
            if left(&rel) || files.contains_key(&rel) || rel.contains(".cerbo-tmp-") {
                continue;
            }
            std::fs::remove_file(&path)?;
            changed = true;
        }
    }
    Ok(changed)
}

/// The request an agent gets to draft the body of the commit a person is
/// about to make: subject, trailers and page diffs up to 64 KiB, with the
/// pages left out named (spec `agent-vault-git` "Drafting a commit message").
/// `null` when there is nothing to commit. Commits nothing.
///
/// The answer carries the `fingerprint` of the changes it describes
/// ([`git_commit_draft_fingerprint`], as a version text): the Commit dialog
/// sends it back with its commit, so changes made while the dialog was open
/// are not committed under a message built for the earlier ones.
pub fn git_draft_request(vault: &VaultHandle) -> OpResult {
    git_repo(vault)?;
    let Some((message, diffs)) = git_commit_snapshot(vault, cerbo_core::git::Trigger::User).map_err(git_failed)? else {
        return Ok(Value::Null);
    };
    let print = snapshot_fingerprint(&message, &diffs);
    let request = cerbo_core::git::build_draft_request(
        message.subject.clone(),
        message.trailers(),
        diffs,
        cerbo_core::git::DRAFT_DIFF_LIMIT,
    );
    let mut value = serde_json::to_value(&request).map_err(failed)?;
    value["fingerprint"] = json!(version_text(print));
    Ok(value)
}

/// Cerbo's own identity for commits, when git config has none.
fn git_fallback_identity(vault: &VaultHandle) -> Option<(String, String)> {
    cerbo_core::git::cerbo_identity(&vault.vault_ctx.global.config_dir)
}

/// Sync the vault with `origin` (spec `vault-git` "Manual sync"), run from
/// the vault's write queue, so a page write requested meanwhile lands after
/// the merge and stays uncommitted (spec "Git operations do not race vault
/// writes"). The daemon cannot ask anyone itself: the stored credentials or
/// its environment's serve an https remote, else a person's client gets a
/// [`CODE_AUTH_REQUIRED`](cerbo_core::rpc::CODE_AUTH_REQUIRED) error, asks
/// the person, and calls again with `given` (spec `vault-git-credentials`,
/// "Asking for credentials"). With `merge_only`, only the local step (the
/// CLI fetches and pushes itself, with its own credentials).
///
/// For an agent (`agent`), a sync that stops on conflicts lists each open
/// conflict with the base, local and remote texts ([`agent_conflicts`]); an
/// agent is never given credentials and its sync fails without asking.
pub fn git_sync(
    vault: &VaultHandle,
    merge_only: bool,
    start: Option<&str>,
    agent: bool,
    given: Option<cerbo_core::git::BasicAuth>,
    ssh: Option<cerbo_core::rpc::SshAnswer>,
    events: &tokio::sync::broadcast::Sender<cerbo_core::rpc::Event>,
) -> Written {
    use cerbo_core::git::{self, sync};
    let _gate = vault.index_guard();
    let fallback = git_fallback_identity(vault);
    let fallback = fallback.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
    let result = (|| -> Result<Value, git::GitError> {
        if merge_only {
            let start = match start {
                Some(text) => Some(
                    git::git2::Oid::from_str(text)
                        .map_err(|_| git::GitError::Other(format!("not a commit id: {text}")))?,
                ),
                None => None,
            };
            let repo = git::open(&vault.root)?;
            let url = repo.remote_url()?;
            let auth = url.as_deref().and_then(|u| sync::unattended_credentials(Some(u)).lookup(u));
            let step = repo.merge_remote(start, fallback, auth.as_ref())?;
            announce_conflicts(vault, &step, events);
            return Ok(serde_json::to_value(&step).unwrap_or_default());
        }
        let url = git::open(&vault.root)?.remote_url()?;
        let (given, ssh) = if agent { (None, None) } else { (given, ssh) };
        let mut creds = person_credentials(url.as_deref(), given, ssh);
        // Typed credentials are stored only once the whole sync worked with
        // them: a token that may fetch but not push is not remembered.
        creds.hold();
        let report = match sync::sync(&vault.root, &mut creds, fallback, sync::SyncHooks::default()) {
            Ok(report) => {
                creds.store_held();
                report
            }
            Err(e) => {
                creds.drop_held();
                return Err(e);
            }
        };
        announce_conflicts(vault, &report.step, events);
        let mut value = serde_json::to_value(&report).unwrap_or_default();
        if !creds.notes().is_empty() {
            value["notes"] = json!(creds.notes());
        }
        if agent {
            for_agent(vault, &report.step, &mut value);
        }
        Ok(value)
    })();
    match result {
        Ok(value) => Written { page: None, result: Ok(value) },
        Err(e) => refused(git_error(e, !agent)),
    }
}

/// The error a failed git operation gives: for a person's client
/// (`person`), an authentication failure is
/// [`CODE_AUTH_REQUIRED`](cerbo_core::rpc::CODE_AUTH_REQUIRED), so it asks
/// for a user name and token; anything else, and every agent's error, is a
/// plain failure. The message never holds a credential.
pub(crate) fn git_error(e: cerbo_core::git::GitError, person: bool) -> RpcError {
    use cerbo_core::git::GitError;
    // SSH (change `add-ssh-remotes`): the person's client asks for the
    // key's passphrase, or whether to trust a new host, and calls again.
    if person {
        match &e {
            GitError::SshPassphrase { key, wrong } => {
                return RpcError::new(cerbo_core::rpc::CODE_SSH_PASSPHRASE_REQUIRED, e.to_string())
                    .with_data(json!({ "key": key.to_string_lossy(), "wrong": wrong }));
            }
            GitError::SshHostUnknown(key) => {
                return RpcError::new(cerbo_core::rpc::CODE_SSH_HOST_UNKNOWN, e.to_string())
                    .with_data(serde_json::to_value(key).unwrap_or_default());
            }
            _ => {}
        }
    }
    if person && e.is_auth() {
        return RpcError::new(
            cerbo_core::rpc::CODE_AUTH_REQUIRED,
            cerbo_core::git::redact_credentials(&e.to_string()),
        );
    }
    git_failed(e)
}

/// The credentials of a person's sync or fetch through the daemon: with no
/// `given` ones, the stored ones or the environment's, never asking; with
/// `given` (what the person typed after an auth-required answer), the stored
/// ones first and then those, which are stored once the operation worked.
/// The environment's are left out then: they were refused already.
pub(crate) fn person_credentials(
    remote_url: Option<&str>,
    given: Option<cerbo_core::git::BasicAuth>,
    ssh: Option<cerbo_core::rpc::SshAnswer>,
) -> cerbo_core::git::Credentials {
    use cerbo_core::git::{credentials, sync, Credentials};
    let ssh = ssh.unwrap_or_default();
    let answers = GivenOnce { auth: None, passphrase: ssh.passphrase, trust_host: ssh.trust_host };
    match given {
        None => sync::unattended_credentials(remote_url).with_prompt(Box::new(answers)),
        Some(auth) => {
            Credentials::new(credentials::os_store()).with_prompt(Box::new(GivenOnce { auth: Some(auth), ..answers }))
        }
    }
}

/// What a person answered, each handed to the first question and then no
/// more: refused credentials end the operation with an auth error, a wrong
/// passphrase with another passphrase error. A host is trusted only when
/// the server presents the key whose fingerprint the person confirmed.
struct GivenOnce {
    auth: Option<cerbo_core::git::BasicAuth>,
    passphrase: Option<String>,
    trust_host: Option<String>,
}

impl cerbo_core::git::credentials::Prompt for GivenOnce {
    fn ask(&mut self, _request: &cerbo_core::git::credentials::PromptRequest) -> Option<cerbo_core::git::BasicAuth> {
        self.auth.take()
    }

    fn passphrase(&mut self, _request: &cerbo_core::git::credentials::PassphraseRequest) -> Option<String> {
        self.passphrase.take()
    }

    fn trust_host(&mut self, key: &cerbo_core::git::ssh::HostKey) -> bool {
        self.trust_host.take().is_some_and(|fingerprint| fingerprint == key.fingerprint)
    }
}

/// Tell people's clients that a sync of `vault` stopped on conflicts
/// ([`cerbo_core::rpc::Event::SyncConflict`]), whoever ran it. Nobody
/// listening is fine: the conflicts stay in the sync state.
fn announce_conflicts(
    vault: &VaultHandle,
    step: &cerbo_core::git::MergeStep,
    events: &tokio::sync::broadcast::Sender<cerbo_core::rpc::Event>,
) {
    use cerbo_core::rpc::{Event, SyncConflictInfo};
    let cerbo_core::git::MergeStep::Conflicts { branch, remote_commits, conflicts } = step else { return };
    let conflicts: Vec<SyncConflictInfo> = conflicts
        .iter()
        .filter(|c| c.is_open())
        .map(|c| SyncConflictInfo { object: c.object.clone(), title: c.title.clone(), kind: c.kind })
        .collect();
    let _ = events.send(Event::SyncConflict {
        vault: vault.info.id.clone(),
        branch: branch.clone(),
        remote_commits: *remote_commits,
        conflicts,
    });
}

/// Resolve the open conflicts of `object` in a sync that stopped on them,
/// from the vault's write queue. `resolution` is `ours` or `theirs`, or
/// `content` is the page's new text.
///
/// `by` names the agent that resolves (recorded in `Cerbo-Resolved`); with
/// `expected`, the [`git_resolve_fingerprint`] of what a person approved, the
/// resolution is refused with a conflict when the conflict is not that any
/// more.
pub fn git_resolve(
    vault: &VaultHandle,
    object: &str,
    resolution: Option<&str>,
    content: Option<String>,
    kind: Option<cerbo_core::git::ConflictKind>,
    by: Option<&str>,
    expected: Option<u64>,
) -> Written {
    use cerbo_core::git;
    let _gate = vault.index_guard();
    if let Some(expected) = expected
        && git_resolve_fingerprint(vault, object, resolution, content.as_deref(), kind) != expected
    {
        return refused(RpcError::new(
            cerbo_core::rpc::CODE_CONFLICT,
            "the conflict changed after this resolution was approved, so nothing was resolved; read the conflicts \
             again with git_sync",
        ));
    }
    let choice = match resolve_choice(resolution, content) {
        Ok(choice) => choice,
        Err(e) => return refused(e),
    };
    match git::open(&vault.root).and_then(|repo| repo.resolve(object, kind, &choice, by)) {
        Ok(report) => Written { page: None, result: Ok(serde_json::to_value(&report).unwrap_or_default()) },
        Err(e) => refused(failed(e)),
    }
}

/// The resolution a client gave: `ours`, `theirs`, or new content.
fn resolve_choice(resolution: Option<&str>, content: Option<String>) -> Result<cerbo_core::git::Choice, RpcError> {
    use cerbo_core::git::Choice;
    match (resolution, content) {
        (None | Some("edited") | Some("content"), Some(text)) => Ok(Choice::Content(text)),
        (Some("ours"), None) => Ok(Choice::Ours),
        (Some("theirs"), None) => Ok(Choice::Theirs),
        _ => Err(RpcError::new(
            cerbo_core::rpc::CODE_BAD_REQUEST,
            "give a resolution, ours or theirs, or the new content (not both)",
        )),
    }
}

/// A fingerprint of what resolving `object` this way would write now and
/// over what: the conflicts it resolves, every file's result, and what each
/// of those files holds on disk now (a person may edit the page while the
/// approval waits, and the resolution must not write over that edit), or the
/// error it meets.
pub fn git_resolve_fingerprint(
    vault: &VaultHandle,
    object: &str,
    resolution: Option<&str>,
    content: Option<&str>,
    kind: Option<cerbo_core::git::ConflictKind>,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let state = resolve_choice(resolution, content.map(str::to_string)).and_then(|choice| {
        let repo = cerbo_core::git::open(&vault.root).map_err(git_failed)?;
        let previews = repo.resolution_preview(object, kind, &choice).map_err(git_failed)?;
        let mut on_disk = Vec::new();
        for file in previews.iter().flat_map(|p| &p.files) {
            on_disk.push(repo.worktree_bytes(&file.path).map_err(git_failed)?);
        }
        Ok((previews, on_disk))
    });
    match state {
        Ok((previews, on_disk)) => {
            let mut hasher = std::hash::DefaultHasher::new();
            format!("{previews:?}").hash(&mut hasher);
            on_disk.hash(&mut hasher);
            hasher.finish()
        }
        Err(e) => fingerprint(&format!("error\n{}", e.message)),
    }
}

/// The sync that stopped on conflicts, for a person's conflict list
/// ([`cerbo_core::rpc::Call::GitConflicts`]): `null` when none is stopped.
/// Each open conflict as [`agent_conflicts`] lists it; a text conflict also
/// carries `merged`, the page as it is now (with conflict markers until it is
/// resolved), which the Edit field starts from. Never an attachment's bytes.
pub fn git_conflicts(vault: &VaultHandle) -> OpResult {
    let repo = git_repo(vault)?;
    let Some(state) = repo.sync_state().map_err(git_failed)? else { return Ok(Value::Null) };
    let mut conflicts = agent_conflicts(vault, &state.conflicts);
    if let Value::Array(list) = &mut conflicts {
        for entry in list.iter_mut() {
            if entry["kind"] != json!("text") {
                continue;
            }
            let page = entry["files"].as_array().and_then(|files| {
                files.iter().find_map(|f| {
                    f["path"].as_str().filter(|p| p.ends_with(&format!("/{}", cerbo_core::layout::PAGE_FILE))).map(str::to_string)
                })
            });
            if let Some(path) = page {
                let merged = repo
                    .worktree_bytes(&path)
                    .ok()
                    .flatten()
                    .and_then(|bytes| String::from_utf8(bytes).ok());
                entry["merged"] = json!(merged);
            }
        }
    }
    Ok(json!({
        "branch": state.branch,
        "remote_commits": state.remote_commits,
        "interrupted": state.updating,
        "conflicts": conflicts,
    }))
}

/// What an agent is told about a sync step: the open conflicts with their
/// texts, and what to do next (spec `agent-vault-git` "Conflicts reported to
/// the agent"). A merged step is left as it is.
fn for_agent(vault: &VaultHandle, step: &cerbo_core::git::MergeStep, value: &mut Value) {
    let cerbo_core::git::MergeStep::Conflicts { conflicts, .. } = step else { return };
    value["conflicts"] = agent_conflicts(vault, conflicts);
    value["next"] = json!(
        "Nothing was committed or pushed. Resolve each conflict with git_resolve: `ours` keeps the local side, \
         `theirs` takes the remote side, and for a text conflict `content` gives the merged page text. Then call \
         git_sync again: it makes the merge commit and pushes."
    );
}

/// The open conflicts, each with its files' base, local and remote texts;
/// for a text conflict, the page's texts also as `base`, `local` and
/// `remote`. Never an attachment's bytes or pointer.
pub fn agent_conflicts(vault: &VaultHandle, conflicts: &[cerbo_core::git::Conflict]) -> Value {
    let repo = cerbo_core::git::open(&vault.root).ok();
    let mut out = Vec::new();
    for c in conflicts.iter().filter(|c| c.is_open()) {
        let files = repo.as_ref().and_then(|r| r.conflict_files(c).ok()).unwrap_or_default();
        let mut entry = json!({ "object": c.object, "title": c.title, "kind": c.kind });
        if let Some(side) = c.deleted_on {
            entry["deleted_on"] = json!(match side {
                cerbo_core::git::Side::Ours => "local",
                cerbo_core::git::Side::Theirs => "remote",
            });
        }
        if !c.properties.is_empty() {
            entry["properties"] = json!(c.properties);
        }
        if c.kind == cerbo_core::git::ConflictKind::Text
            && let Some(page) = files.iter().find(|f| f.path.ends_with(&format!("/{}", cerbo_core::layout::PAGE_FILE)))
        {
            entry["base"] = json!(page.base);
            entry["local"] = json!(page.local);
            entry["remote"] = json!(page.remote);
        }
        entry["files"] = serde_json::to_value(&files).unwrap_or_default();
        out.push(entry);
    }
    Value::Array(out)
}

/// What the local step of an agent's sync under `approve` left to do.
pub struct SyncPlan {
    /// The result so far (merged, or stopped on conflicts).
    pub report: Value,
    /// The push that waits for a person, when the branch has commits the
    /// remote lacks.
    pub push: Option<PushPlan>,
}

/// A push a person is asked about: exactly these commits, up to `head`.
pub struct PushPlan {
    pub branch: String,
    pub head: String,
    pub commits: Vec<cerbo_core::git::UnpushedCommit>,
    /// The remote, without user info.
    pub remote: Option<String>,
}

/// The local part of an agent's sync under `approve`, from the vault's write
/// queue: refuse uncommitted changes, fetch, merge (or resume a stopped
/// sync). Nothing is pushed: the caller asks a person first, showing the
/// commits that would be pushed.
pub fn git_sync_local(
    vault: &VaultHandle,
    events: &tokio::sync::broadcast::Sender<cerbo_core::rpc::Event>,
) -> Result<SyncPlan, RpcError> {
    use cerbo_core::git::{self, sync, MergeStep};
    let _gate = vault.index_guard();
    let fallback = git_fallback_identity(vault);
    let fallback = fallback.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
    let repo = git::open(&vault.root).map_err(git_failed)?;
    let start = repo.sync_precheck().map_err(git_failed)?;
    let url = repo.remote_url().map_err(git_failed)?;
    let mut creds = sync::unattended_credentials(url.as_deref());
    git::fetch::fetch_with(&vault.root, &mut creds).map_err(git_failed)?;
    let repo = git::open(&vault.root).map_err(git_failed)?;
    let auth = url.as_deref().and_then(|u| creds.lookup(u));
    let step = repo.merge_remote(start, fallback, auth.as_ref()).map_err(git_failed)?;
    announce_conflicts(vault, &step, events);
    let mut report = serde_json::to_value(&step).map_err(failed)?;
    report["retried"] = Value::Bool(false);
    for_agent(vault, &step, &mut report);
    let push = match &step {
        MergeStep::Merged { branch, head, needs_push: true, .. } => Some(PushPlan {
            branch: branch.clone(),
            head: head.clone(),
            commits: repo.unpushed_commits().map_err(git_failed)?,
            remote: repo.remote_url_shown().map_err(git_failed)?,
        }),
        _ => None,
    };
    Ok(SyncPlan { report, push })
}

/// Push the approved commits of an agent's sync, from the vault's write
/// queue: only while the branch still ends at `head`, the commit the person
/// approved. Never forced; a remote that moved on meanwhile is reported and
/// nothing is pushed.
pub fn git_push_approved(vault: &VaultHandle, head: &str) -> OpResult {
    use cerbo_core::git::{self, sync, GitError};
    let _gate = vault.index_guard();
    let repo = git::open(&vault.root).map_err(git_failed)?;
    let current = repo
        .repository()
        .head()
        .ok()
        .and_then(|h| h.peel_to_commit().ok())
        .map(|c| c.id().to_string());
    if current.as_deref() != Some(head) || repo.sync_state().map_err(git_failed)?.is_some() {
        return Err(RpcError::new(
            cerbo_core::rpc::CODE_CONFLICT,
            "the branch changed after the push was approved, so nothing was pushed; call git_sync again",
        ));
    }
    let url = repo.remote_url().map_err(git_failed)?;
    let mut creds = sync::unattended_credentials(url.as_deref());
    match repo.push_with(&mut creds) {
        Ok(report) => serde_json::to_value(&report).map_err(failed),
        Err(GitError::PushRejected(why)) => Err(git_failed(format!(
            "the push was rejected ({why}): the remote moved on while the push waited for approval. Nothing was \
             pushed or forced, and the local commits are kept; call git_sync again to merge and ask again"
        ))),
        Err(e) => Err(git_failed(e)),
    }
}

/// Abort a sync that stopped on conflicts, from the vault's write queue.
pub fn git_abort(vault: &VaultHandle) -> Written {
    let _gate = vault.index_guard();
    match cerbo_core::git::open(&vault.root).and_then(|repo| repo.abort_sync()) {
        Ok(report) => Written { page: None, result: Ok(serde_json::to_value(&report).unwrap_or_default()) },
        Err(e) => refused(failed(e)),
    }
}

/// Enable git on the vault, from the vault's write queue (spec `vault-git`,
/// "Enable git on an existing vault"; change `add-git-setup-in-vault-info`,
/// design D1): the author comes from git config, else Cerbo's settings, and
/// a missing identity, a refused URL or a vault that is already git-backed
/// change nothing. Answers the init report.
pub fn git_init(vault: &VaultHandle, remote: Option<&str>) -> Written {
    use cerbo_core::git;
    let _gate = vault.index_guard();
    let remote = remote.map(str::trim).filter(|r| !r.is_empty());
    let fallback = git_fallback_identity(vault);
    let result = git::default_identity(&vault.root, fallback.as_ref().map(|(n, e)| (n.as_str(), e.as_str())))
        .and_then(|author| git::init(&vault.root, remote, &author));
    match result {
        Ok(report) => Written { page: None, result: serde_json::to_value(&report).map_err(failed) },
        Err(e) => refused(git_failed(e)),
    }
}

/// Set `origin` of the git-backed vault, from the vault's write queue (spec
/// `vault-git`, "Set the remote"): nothing is fetched or pushed. A changed
/// URL forgets the remote head announced for the vault, so the new remote's
/// head is announced. Answers `{"remote", "changed"}`.
pub fn git_remote(vault: &VaultHandle, url: &str) -> Written {
    let _gate = vault.index_guard();
    match cerbo_core::git::set_remote(&vault.root, url) {
        Ok(change) => {
            if change.changed
                && let Err(e) = cerbo_core::git::fetch::forget_announced(&vault.vault_ctx.global, &vault.info.id)
            {
                eprintln!("cerboid: Warning: cannot reset the announced remote head: {e}");
            }
            Written { page: None, result: Ok(json!({ "remote": change.remote, "changed": change.changed })) }
        }
        Err(e) => refused(git_failed(e)),
    }
}

/// The message a commit of `vault` would carry now; `None` when there is
/// nothing to commit.
fn git_commit_draft(
    vault: &VaultHandle,
    body: Option<&str>,
    trigger: cerbo_core::git::Trigger,
) -> Result<Option<cerbo_core::git::Message>, cerbo_core::git::GitError> {
    let agents = cerbo_core::git::journal::read_journal(&git_journal_path(vault))?;
    cerbo_core::git::open(&vault.root)?.draft_message(trigger, body, &agents)
}

/// What a commit of `vault` would hold now: its message without a body
/// (which names every changed object, file and agent) and the text diff of
/// each changed page; `None` when there is nothing to commit.
fn git_commit_snapshot(
    vault: &VaultHandle,
    trigger: cerbo_core::git::Trigger,
) -> Result<Option<(cerbo_core::git::Message, Vec<cerbo_core::git::PageDiff>)>, cerbo_core::git::GitError> {
    let agents = cerbo_core::git::journal::read_journal(&git_journal_path(vault))?;
    let repo = cerbo_core::git::open(&vault.root)?;
    let Some(message) = repo.draft_message(trigger, None, &agents)? else { return Ok(None) };
    let diffs = repo.working_page_diffs(&message.objects)?;
    Ok(Some((message, diffs)))
}

fn snapshot_fingerprint(message: &cerbo_core::git::Message, diffs: &[cerbo_core::git::PageDiff]) -> u64 {
    let mut text = format!("draft\n{}", message.render());
    for diff in diffs {
        text.push_str(&format!("\0{}\0{}", diff.uuid, diff.diff));
    }
    fingerprint(&text)
}

/// A fingerprint of what a commit of `vault` would hold now (the body aside,
/// which the commit call itself carries): its drafted message and the text
/// of every changed page, or that there is nothing to commit, or the error a
/// draft meets.
pub fn git_commit_draft_fingerprint(vault: &VaultHandle, trigger: cerbo_core::git::Trigger) -> u64 {
    match git_commit_snapshot(vault, trigger) {
        Ok(Some((message, diffs))) => snapshot_fingerprint(&message, &diffs),
        Ok(None) => fingerprint("nothing"),
        Err(e) => fingerprint(&format!("error\n{e}")),
    }
}

// ── Previews for approval ────────────────────────────────────────────────────

/// What a write would do, in words and (for text) as a diff.
pub struct Preview {
    pub page: Option<String>,
    pub summary: String,
    pub diff: Option<String>,
}

fn title_of(vault: &VaultHandle, id: &str) -> String {
    page_id(id)
        .ok()
        .and_then(|id| meta_of(vault, &id).ok())
        .map(|m| m.title)
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| id.to_string())
}

pub fn unified_diff(old: &str, new: &str) -> String {
    similar::TextDiff::from_lines(old, new).unified_diff().context_radius(3).to_string()
}

fn view_title(vault: &VaultHandle, id: &str) -> String {
    cerbo_core::view::view_list(&vault.page_ctx)
        .ok()
        .and_then(|views| views.into_iter().find(|v| v.uuid.eq_ignore_ascii_case(id)))
        .map(|v| format!("\"{}\"", v.title))
        .unwrap_or_else(|| id.to_string())
}

/// Describe `call` for a person to approve. Never fails: what cannot be read
/// is described by its id.
pub fn preview(vault: &VaultHandle, call: &cerbo_core::rpc::Call) -> Preview {
    use cerbo_core::rpc::Call;
    match call {
        Call::PageCreate { title, content, path, .. } => {
            let text = content.clone().unwrap_or_else(|| format!("# {title}\n"));
            let place = path.as_deref().filter(|p| !p.is_empty()).map(|p| format!(" in {p}")).unwrap_or_default();
            Preview {
                page: None,
                summary: format!("Create the page \"{title}\"{place}"),
                diff: Some(unified_diff("", &text)),
            }
        }
        Call::PageEdit { page, content, .. } => {
            let id = page_id(page).unwrap_or_else(|_| page.clone());
            let old = object::object_read(&vault.page_ctx, &id).unwrap_or_default();
            Preview {
                summary: format!("Edit the page \"{}\"", title_of(vault, &id)),
                diff: Some(unified_diff(&old, content)),
                page: Some(id),
            }
        }
        Call::PageRename { page, title, .. } => Preview {
            page: Some(page.clone()),
            summary: format!("Rename the page \"{}\" to \"{title}\"", title_of(vault, page)),
            diff: None,
        },
        Call::PageMove { page, path, .. } => Preview {
            page: Some(page.clone()),
            summary: format!(
                "Move the page \"{}\" to {}",
                title_of(vault, page),
                path.as_deref().filter(|p| !p.is_empty()).unwrap_or("the root")
            ),
            diff: None,
        },
        Call::PageTrash { page, .. } => Preview {
            page: Some(page.clone()),
            summary: format!("Move the page \"{}\" to the trash", title_of(vault, page)),
            diff: None,
        },
        Call::AttachmentCreate { file, url, title, path, .. } => {
            let source = match (file, url) {
                (Some(file), _) => {
                    let size = std::fs::metadata(file).map(|m| format!(" ({} bytes)", m.len())).unwrap_or_default();
                    format!("the file {file}{size}")
                }
                (None, Some(url)) => format!("the address {url}"),
                (None, None) => "nothing".to_string(),
            };
            let name = title.as_deref().filter(|t| !t.trim().is_empty()).map(|t| format!(" as \"{t}\"")).unwrap_or_default();
            let place = path.as_deref().filter(|p| !p.is_empty()).map(|p| format!(" in {p}")).unwrap_or_default();
            Preview { page: None, summary: format!("Add {source} to the vault as an attachment{name}{place}"), diff: None }
        }
        Call::AttachmentRename { attachment, title, .. } => Preview {
            page: Some(attachment.clone()),
            summary: format!("Rename the attachment \"{}\" to \"{title}\"", title_of(vault, attachment)),
            diff: None,
        },
        Call::AttachmentMove { attachment, path, .. } => Preview {
            page: Some(attachment.clone()),
            summary: format!(
                "Move the attachment \"{}\" to {}",
                title_of(vault, attachment),
                path.as_deref().filter(|p| !p.is_empty()).unwrap_or("the root")
            ),
            diff: None,
        },
        Call::AttachmentTrash { attachment, .. } => Preview {
            page: Some(attachment.clone()),
            summary: format!("Move the attachment \"{}\" to the trash", title_of(vault, attachment)),
            diff: None,
        },
        Call::LinkAdd { from, to, .. } => Preview {
            page: Some(from.clone()),
            summary: format!("Add a link from \"{}\" to \"{}\"", title_of(vault, from), title_of(vault, to)),
            diff: None,
        },
        Call::OntologyCreate { prefix, title, .. } => Preview {
            page: None,
            summary: format!(
                "Create the vocabulary \"{}\" with the prefix {prefix}:",
                title.as_deref().filter(|t| !t.trim().is_empty()).unwrap_or(prefix)
            ),
            diff: None,
        },
        Call::OntologyAddType { prefix, name, label, comment, parent, .. } => {
            let mut text = format!("Add the type {prefix}:{name}");
            if let Some(label) = label.as_deref().filter(|l| !l.trim().is_empty()) {
                text.push_str(&format!(" (\"{label}\")"));
            }
            if let Some(parent) = parent.as_deref().filter(|p| !p.trim().is_empty()) {
                text.push_str(&format!(", a kind of {parent}"));
            }
            if let Some(comment) = comment.as_deref().filter(|c| !c.trim().is_empty()) {
                text.push_str(&format!(": {comment}"));
            }
            Preview { page: None, summary: text, diff: None }
        }
        Call::OntologyImport { url, prefix, namespace, .. } => Preview {
            page: None,
            summary: match (prefix, namespace) {
                (Some(p), Some(n)) => format!("Fetch the ontology at {url} and register the prefix {p}: for {n}"),
                _ => format!("Fetch the ontology at {url} and store it as an Ontology object"),
            },
            diff: None,
        },
        Call::ViewCreate { title, nodes, .. } => Preview {
            page: None,
            summary: format!("Create the view \"{title}\" with {} top-level nodes", nodes.len()),
            diff: None,
        },
        Call::ViewUpdate { view, title, nodes, .. } => Preview {
            page: None,
            summary: format!(
                "Replace the tree of the view {}{} with {} top-level nodes",
                view_title(vault, view),
                title.as_deref().map(|t| format!(" (rename it to \"{t}\")")).unwrap_or_default(),
                nodes.len()
            ),
            diff: None,
        },
        Call::ViewDelete { view, .. } => Preview {
            page: None,
            summary: format!("Move the view {} to the trash", view_title(vault, view)),
            diff: None,
        },
        Call::DatabaseCreate { title, path, .. } => Preview {
            page: None,
            summary: format!(
                "Create the database \"{title}\" in {}",
                path.as_deref().filter(|p| !p.is_empty()).unwrap_or("the root")
            ),
            diff: None,
        },
        Call::DatabaseEdit { database, edit, .. } => Preview {
            page: Some(database.clone()),
            summary: database_edit_summary(&title_of(vault, database), edit),
            diff: None,
        },
        Call::CanvasCreate { title, path, .. } => Preview {
            page: None,
            summary: format!(
                "Create the canvas \"{title}\" in {}",
                path.as_deref().filter(|p| !p.is_empty()).unwrap_or("the root")
            ),
            diff: None,
        },
        Call::CanvasEdit { canvas, operations, .. } => {
            let before = page_id(canvas).ok().and_then(|id| cerbo_core::canvas::canvas_read(&vault.page_ctx, &id).ok());
            Preview {
                page: Some(canvas.clone()),
                summary: canvas_edit_summary(&title_of(vault, canvas), before.as_ref().map(|c| &c.canvas), operations),
                diff: None,
            }
        }
        Call::IndexRebuild { .. } => Preview {
            page: None,
            summary: "Rebuild the semantic index of the vault".to_string(),
            diff: None,
        },
        Call::PageRestore { page, .. } => Preview {
            page: Some(page.clone()),
            summary: format!("Restore the page {page} from the trash"),
            diff: None,
        },
        Call::GitCommit { body, .. } => {
            match git_commit_draft(vault, body.as_deref(), cerbo_core::git::Trigger::Agent) {
                Ok(Some(message)) => Preview {
                    page: None,
                    summary: format!("Commit {} changed objects: {}", message.objects.len(), message.subject),
                    diff: Some(message.render()),
                },
                Ok(None) => Preview { page: None, summary: "Commit (nothing to commit)".to_string(), diff: None },
                Err(e) => Preview { page: None, summary: format!("Commit ({e})"), diff: None },
            }
        }
        Call::GitResolve { object, resolution, content, kind, .. } => {
            resolve_preview(vault, object, resolution.as_deref(), content.clone(), *kind)
        }
        other => Preview { page: None, summary: format!("{other:?}"), diff: None },
    }
}

/// A canvas edit in words, for the approval card: the nodes and edges it
/// adds, changes and removes (design D8). Counted on the board as it is now
/// when `before` is given and the operations apply to it (so the edges a
/// removed node takes with it count); otherwise counted by operation, with
/// the reason they do not apply.
fn canvas_edit_summary(
    canvas: &str,
    before: Option<&cerbo_core::canvas::Canvas>,
    operations: &[cerbo_core::canvas_edit::CanvasOp],
) -> String {
    use cerbo_core::canvas_edit::CanvasOp as Op;
    // [added, changed, removed] × [nodes, edges]
    let mut counts = [[0usize; 2]; 3];
    let mut refused = None;
    match before.map(|board| (board, cerbo_core::canvas_edit::apply_ops(board, operations.to_vec()))) {
        Some((board, Ok((after, _)))) => {
            fn tally<T: PartialEq>(old: &[T], new: &[T], id: impl Fn(&T) -> &str, out: &mut [[usize; 2]; 3], i: usize) {
                for item in new {
                    match old.iter().find(|o| id(o) == id(item)) {
                        None => out[0][i] += 1,
                        Some(o) if o != item => out[1][i] += 1,
                        Some(_) => {}
                    }
                }
                out[2][i] += old.iter().filter(|o| !new.iter().any(|n| id(n) == id(o))).count();
            }
            tally(&board.nodes, &after.nodes, |n| n.id.as_str(), &mut counts, 0);
            tally(&board.edges, &after.edges, |e| e.id.as_str(), &mut counts, 1);
        }
        other => {
            if let Some((_, Err(e))) = other {
                refused = Some(e);
            }
            for op in operations {
                let (row, col) = match op {
                    Op::AddNode { .. } => (0, 0),
                    Op::UpdateNode { .. } => (1, 0),
                    Op::RemoveNode { .. } => (2, 0),
                    Op::AddEdge { .. } => (0, 1),
                    Op::UpdateEdge { .. } => (1, 1),
                    Op::RemoveEdge { .. } => (2, 1),
                };
                counts[row][col] += 1;
            }
        }
    }
    let count = |n: usize, one: &str| match n {
        1 => format!("1 {one}"),
        n => format!("{n} {one}s"),
    };
    let parts: Vec<String> = ["add", "change", "remove"]
        .iter()
        .zip(counts)
        .filter(|(_, [nodes, edges])| nodes + edges > 0)
        .map(|(verb, [nodes, edges])| {
            let what = match (nodes, edges) {
                (0, e) => count(e, "edge"),
                (n, 0) => count(n, "node"),
                (n, e) => format!("{} and {}", count(n, "node"), count(e, "edge")),
            };
            format!("{verb} {what}")
        })
        .collect();
    let mut text = format!("Change the canvas \"{canvas}\": ");
    text.push_str(&if parts.is_empty() { "nothing".to_string() } else { parts.join("; ") });
    if let Some(e) = refused {
        text.push_str(&format!(" (as it is now it would be refused: {e})"));
    }
    text
}

/// A database edit in words, for the approval card.
fn database_edit_summary(database: &str, edit: &cerbo_core::database_edit::DatabaseEdit) -> String {
    use cerbo_core::database_edit::DatabaseEdit as E;
    let cells = |cells: &std::collections::BTreeMap<String, String>| {
        // A multiple cell holds one value per line; the card shows them on one line.
        cells.iter().map(|(k, v)| format!("{k} = {}", v.replace('\n', " | "))).collect::<Vec<_>>().join(", ")
    };
    let of = |what: String| format!("{what} in \"{database}\"");
    match edit {
        E::AddTable => of("Add a table".to_string()),
        E::RenameTable { table, name } => of(format!("Rename the table \"{table}\" to \"{name}\"")),
        E::DeleteTable { table } => of(format!("Delete the table \"{table}\" with all its rows")),
        E::AddColumn { table, name, column_type, .. } => {
            of(format!("Add the {column_type} column \"{name}\" to \"{table}\""))
        }
        E::RenameColumn { table, column, name } => {
            of(format!("Rename the column \"{column}\" of \"{table}\" to \"{name}\""))
        }
        E::SetColumnType { table, column, column_type, .. } => {
            of(format!("Make the column \"{column}\" of \"{table}\" a {column_type} column"))
        }
        E::UpdateColumn { table, column, column_type, references, multiple, unit, unit_iri, property, class, options } => {
            let shown = |v: &Option<String>| match v.as_deref() {
                Some("") => "none".to_string(),
                Some(v) => format!("\"{v}\""),
                None => String::new(),
            };
            let mut changes: Vec<String> = Vec::new();
            if let Some(t) = column_type {
                changes.push(format!("type {t}"));
            }
            if let Some(r) = references {
                changes.push(format!("ref {r}"));
            }
            if let Some(m) = multiple {
                changes.push(if *m { "several values".to_string() } else { "one value".to_string() });
            }
            for (name, value) in [("unit", unit), ("unit IRI", unit_iri), ("property", property), ("class", class)] {
                if value.is_some() {
                    changes.push(format!("{name} {}", shown(value)));
                }
            }
            if let Some(options) = options {
                let list = options.iter().map(|o| o.value.as_str()).collect::<Vec<_>>().join(", ");
                changes.push(format!("options [{list}]"));
            }
            let what = if changes.is_empty() { "nothing".to_string() } else { changes.join("; ") };
            of(format!("Change the column \"{column}\" of \"{table}\": {what}"))
        }
        E::RenameOption { table, column, option, name } => {
            of(format!("Rename the option \"{option}\" of the column \"{column}\" of \"{table}\" to \"{name}\""))
        }
        E::SetTableClass { table, class } => match class.as_deref().filter(|c| !c.is_empty()) {
            Some(class) => of(format!("Make the rows of \"{table}\" {class}")),
            None => of(format!("Clear what the rows of \"{table}\" are")),
        },
        E::DeleteColumn { table, column } => {
            of(format!("Delete the column \"{column}\" of \"{table}\" with its values"))
        }
        E::AddRow { table, cells: c } if c.is_empty() => of(format!("Add an empty row to \"{table}\"")),
        E::AddRow { table, cells: c } => format!("{}: {}", of(format!("Add a row to \"{table}\"")), cells(c)),
        E::UpdateRow { table, id, cells: c } => {
            format!("{}: {}", of(format!("Change the row {id} of \"{table}\"")), cells(c))
        }
        E::DeleteRow { table, id } => of(format!("Delete the row {id} of \"{table}\"")),
        E::AssignIds { table } => of(format!("Give the rows of \"{table}\" their ids")),
    }
}

/// A unified diff with a header naming both texts; empty when they are equal.
fn labelled_diff(old: &str, new: &str, from: &str, to: &str) -> String {
    if old == new {
        return String::new();
    }
    similar::TextDiff::from_lines(old, new).unified_diff().context_radius(3).header(from, to).to_string()
}

/// An agent's resolution of a sync conflict for a person to approve: what
/// each file of each conflict becomes, as a diff against the local side and
/// one against the remote side (spec `agent-vault-git` "Resolve conflict
/// tool").
fn resolve_preview(
    vault: &VaultHandle,
    object: &str,
    resolution: Option<&str>,
    content: Option<String>,
    kind: Option<cerbo_core::git::ConflictKind>,
) -> Preview {
    let how = match (resolution, content.is_some()) {
        (Some("ours"), false) => "by keeping the local side",
        (Some("theirs"), false) => "by taking the remote side",
        _ => "with new content",
    };
    let previews = resolve_choice(resolution, content).and_then(|choice| {
        cerbo_core::git::open(&vault.root)
            .and_then(|repo| repo.resolution_preview(object, kind, &choice))
            .map_err(git_failed)
    });
    let previews = match previews {
        Ok(previews) => previews,
        Err(e) => {
            return Preview { page: None, summary: format!("Resolve the conflict on {object} ({})", e.message), diff: None };
        }
    };
    let page = previews.first().map(|p| p.conflict.object.clone()).filter(|o| page_id(o).is_ok());
    let title = previews.first().map(|p| p.conflict.title.clone()).unwrap_or_else(|| object.to_string());
    let kinds: Vec<&str> = previews.iter().map(|p| p.conflict.kind.as_str()).collect();
    let mut diff = String::new();
    for preview in &previews {
        for file in &preview.files {
            if file.attachment {
                let side = if resolution == Some("theirs") { "the remote file" } else { "the local file" };
                diff.push_str(&format!("{}: an attachment; it takes {side}\n\n", file.path));
                continue;
            }
            let result = file.result.as_deref();
            let shown = |side: Option<&str>, name: &str| match (side, result) {
                (None, None) => format!("Against the {name} side: the file is absent on both\n"),
                (Some(_), None) => format!("Against the {name} side: the file is removed\n"),
                (side, Some(new)) => {
                    let d = labelled_diff(side.unwrap_or(""), new, &format!("{name}/{}", file.path), &format!("resolved/{}", file.path));
                    if d.is_empty() {
                        format!("Against the {name} side: the same as the {name} side\n")
                    } else {
                        format!("Against the {name} side:\n{d}")
                    }
                }
            };
            diff.push_str(&format!("{}\n", file.path));
            diff.push_str(&shown(file.local.as_deref(), "local"));
            diff.push_str(&shown(file.remote.as_deref(), "remote"));
            diff.push('\n');
        }
    }
    Preview {
        page,
        summary: format!("Resolve the {} conflict on \"{title}\" {how}", kinds.join(" and ")),
        diff: Some(diff.trim_end().to_string() + "\n"),
    }
}

// ── Memories (spec `agent-memory`) ───────────────────────────────────────────

pub fn memory_list(vault: &VaultHandle) -> OpResult {
    let entries = cerbo_core::memory::memory_list(&vault.page_ctx).map_err(failed)?;
    serde_json::to_value(entries).map_err(failed)
}

pub fn memory_read(vault: &VaultHandle, id: &str) -> OpResult {
    let id = page_id(id)?;
    let memory = cerbo_core::memory::memory_read(&vault.page_ctx, &id).map_err(failed)?;
    let version = version_text(memory_print(&memory));
    let mut value = serde_json::to_value(memory).map_err(failed)?;
    value["version"] = json!(version);
    Ok(value)
}

/// A fingerprint of everything `memory_update` replaces: title,
/// description, kind and body (spec `mcp-tool-naming`).
fn memory_print(memory: &cerbo_core::memory::Memory) -> u64 {
    let e = &memory.entry;
    fingerprint(&format!("{}\n{}\n{}\n{}", e.title, e.description, e.kind.as_str(), memory.body))
}

/// Whether `id` names a memory of the vault, for the guard that keeps agents'
/// page tools off memories.
pub fn is_memory(vault: &VaultHandle, id: &str) -> bool {
    page_id(id).is_ok_and(|id| cerbo_core::memory::is_memory(&vault.page_ctx, &id))
}

/// Write a memory and, in a git vault, commit it alone (spec `agent-memory`,
/// "Each memory change is its own commit"). A failed commit leaves the memory
/// written and says so in the answer.
///
/// With `base`, the version of the memory the new one was written against, a
/// memory that changed since is refused with a conflict and left as it is.
pub fn memory_write(
    vault: &VaultHandle,
    mut input: cerbo_core::memory::MemoryInput,
    base: Option<u64>,
    agent: Option<&str>,
) -> Written {
    let _gate = vault.index_guard();
    if let Some(id) = &input.uuid {
        match page_id(id) {
            Ok(id) => input.uuid = Some(id),
            Err(e) => return refused(e),
        }
    }
    if let (Some(base), Some(id)) = (base, &input.uuid) {
        let now = cerbo_core::memory::memory_read(&vault.page_ctx, id).ok().map(|m| memory_print(&m));
        if now.is_some() && now != Some(base) {
            return refused(RpcError::new(
                cerbo_core::rpc::CODE_CONFLICT,
                format!(
                    "the memory {id} changed after you read it, so it was not updated and is unchanged; read it \
                     again and make the update again"
                ),
            ));
        }
    }
    let creating = input.uuid.is_none();
    match cerbo_core::memory::memory_write(&vault.page_ctx, &input) {
        Ok(id) => {
            let mut answer = json!({ "uuid": id, "created": creating });
            commit_memory(vault, &id, agent, &mut answer);
            written(&id, answer)
        }
        Err(e) => refused(failed(e)),
    }
}

pub fn memory_delete(vault: &VaultHandle, id: &str, agent: Option<&str>) -> Written {
    let _gate = vault.index_guard();
    let id = match page_id(id) {
        Ok(id) => id,
        Err(e) => return refused(e),
    };
    match cerbo_core::memory::memory_delete(&vault.page_ctx, &id) {
        Ok(()) => {
            let mut answer = json!({ "uuid": id, "trashed": true });
            commit_memory(vault, &id, agent, &mut answer);
            written(&id, answer)
        }
        Err(e) => refused(failed(e)),
    }
}

/// Commit the memory `id` on its own when the vault has git, putting
/// `commit` (or `commit_error`) into `answer`.
fn commit_memory(vault: &VaultHandle, id: &str, agent: Option<&str>, answer: &mut Value) {
    use cerbo_core::git::{self, AgentJournal, CommitOutcome, Trigger};
    if !git::is_git_backed(&vault.root) {
        return;
    }
    let mut agents = AgentJournal::new();
    if let Some(agent) = agent {
        agents.entry(id.to_string()).or_default().insert(agent.to_string());
    }
    let fallback = git::cerbo_identity(&vault.vault_ctx.global.config_dir);
    let outcome = git::open(&vault.root).and_then(|repo| {
        repo.commit_objects(&[id.to_string()], Trigger::Memory, &agents, fallback.as_ref().map(|(n, e)| (n.as_str(), e.as_str())))
    });
    match outcome {
        Ok(CommitOutcome::Committed(report)) => {
            answer["commit"] = json!(report.commit);
            // The memory is committed: an agent write noted for it before
            // must not be credited by a later commit.
            if let Err(e) = git::journal::clear_objects(&git_journal_path(vault), [id]) {
                eprintln!("cerboid: cannot update the agent journal: {e}");
            }
        }
        Ok(CommitOutcome::NothingToCommit { .. }) => {}
        Err(e) => {
            answer["commit_error"] = json!(format!("the memory was written but not committed: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn an_attachment_source_is_one_file_or_one_address() {
        use super::{attachment_reference, check_attachment_create, file_uri_path};
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("shot 137.png");
        std::fs::write(&file, [137u8]).unwrap();
        let file = file.to_string_lossy().into_owned();
        assert!(check_attachment_create(Some(&file), None).is_ok());
        assert!(check_attachment_create(None, Some("https://example.org/a.png")).is_ok());
        for (f, u) in [(None, None), (Some(file.as_str()), Some("https://example.org/a.png")), (Some(" "), None)] {
            assert!(check_attachment_create(f, u).unwrap_err().message.contains("exactly one source"));
        }
        assert!(check_attachment_create(None, Some("ftp://example.org/a")).unwrap_err().message.contains("only http and https"));
        let dir_path = dir.path().to_string_lossy().into_owned();
        assert!(check_attachment_create(Some(&dir_path), None).unwrap_err().message.contains("is not a file"));

        assert_eq!(file_uri_path("file:///tmp/shot%20137.png").as_deref(), Some("/tmp/shot 137.png"));
        assert_eq!(file_uri_path("file://localhost/tmp/a.png").as_deref(), Some("/tmp/a.png"));
        assert_eq!(file_uri_path("/tmp/a.png"), None);
        assert_eq!(file_uri_path("file://host/tmp/a.png"), None);
        assert_eq!(attachment_reference("a.png", "u", Some("image/png")), "![a.png](cerbo:///u)");
        assert_eq!(attachment_reference("a.pdf", "u", Some("application/pdf")), "[a.pdf](cerbo:///u)");
    }

    // ── SSH answers (change `add-ssh-remotes`, task 5.1) ──────────────────

    fn host_key() -> cerbo_core::git::ssh::HostKey {
        cerbo_core::git::ssh::HostKey::from_blob("forge.example", 22, b"\0\0\0\x0bssh-ed25519\0\0\0\x03key")
    }

    #[test]
    fn ssh_errors_ask_a_person_and_fail_an_agent() {
        use super::git_error;
        use cerbo_core::git::GitError;
        use serde_json::json;
        let locked = GitError::SshPassphrase { key: "/home/ann/.ssh/id_ed25519".into(), wrong: true };
        let err = git_error(locked.clone(), true);
        assert_eq!(err.code, cerbo_core::rpc::CODE_SSH_PASSPHRASE_REQUIRED);
        assert_eq!(err.data, Some(json!({ "key": "/home/ann/.ssh/id_ed25519", "wrong": true })));
        assert_eq!(git_error(locked, false).code, cerbo_core::rpc::CODE_FAILED);

        let err = git_error(GitError::SshHostUnknown(host_key()), true);
        assert_eq!(err.code, cerbo_core::rpc::CODE_SSH_HOST_UNKNOWN);
        assert_eq!(err.data.as_ref().unwrap()["fingerprint"], json!(host_key().fingerprint));
        assert_eq!(err.data.as_ref().unwrap()["host"], json!("forge.example"));
        let err = git_error(GitError::SshHostUnknown(host_key()), false);
        assert_eq!(err.code, cerbo_core::rpc::CODE_FAILED);
        assert_eq!(err.data, None);
        // A changed key is never a question.
        assert_eq!(git_error(GitError::SshHostChanged(host_key()), true).code, cerbo_core::rpc::CODE_FAILED);
        // Nor is a refused key: no token would help.
        assert_eq!(git_error(GitError::SshAuth("no key".into()), true).code, cerbo_core::rpc::CODE_FAILED);
    }

    #[test]
    fn a_host_is_trusted_only_with_the_fingerprint_the_person_confirmed() {
        use super::GivenOnce;
        use cerbo_core::git::credentials::{PassphraseRequest, Prompt};
        let mut wrong = GivenOnce { auth: None, passphrase: None, trust_host: Some("SHA256:other".into()) };
        assert!(!wrong.trust_host(&host_key()));
        let mut right = GivenOnce { auth: None, passphrase: Some("pass-137".into()), trust_host: Some(host_key().fingerprint) };
        assert!(right.trust_host(&host_key()));
        assert!(!right.trust_host(&host_key()), "answered once");
        let request = PassphraseRequest { key: "/k".into(), wrong: false };
        assert_eq!(right.passphrase(&request).as_deref(), Some("pass-137"));
        assert_eq!(right.passphrase(&request), None);
    }

    use super::canvas_edit_summary;
    use cerbo_core::canvas::Canvas;
    use cerbo_core::canvas_edit::CanvasOp;

    fn ops(json: serde_json::Value) -> Vec<CanvasOp> {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn a_canvas_edit_is_described_by_canvas_and_counts() {
        // Spec `agent-canvas-tools`, "Approval summary": two cards and an edge.
        let map = Canvas::default();
        let add = ops(serde_json::json!([
            { "kind": "addNode", "node": { "id": "ann", "type": "text", "text": "Ann", "x": 0, "y": 0, "width": 137, "height": 60 } },
            { "kind": "addNode", "node": { "id": "book", "type": "text", "text": "Book", "x": 200, "y": 0, "width": 137, "height": 60 } },
            { "kind": "addEdge", "edge": { "id": "e", "fromNode": "book", "toNode": "ann", "label": "schema:author" } },
        ]));
        assert_eq!(canvas_edit_summary("Map", Some(&map), &add), "Change the canvas \"Map\": add 2 nodes and 1 edge");

        // On the board as it is: a moved card is a change, and a removed card
        // takes its edge with it.
        let (board, _) = cerbo_core::canvas_edit::apply_ops(&map, add).unwrap();
        let change = ops(serde_json::json!([
            { "kind": "updateNode", "id": "ann", "fields": { "x": 137 } },
            { "kind": "removeNode", "id": "book" },
            { "kind": "addNode", "node": { "type": "link", "url": "https://example.org", "x": 0, "y": 137, "width": 137, "height": 60 } },
        ]));
        assert_eq!(
            canvas_edit_summary("Map", Some(&board), &change),
            "Change the canvas \"Map\": add 1 node; change 1 node; remove 1 node and 1 edge"
        );
        assert_eq!(canvas_edit_summary("Map", Some(&board), &[]), "Change the canvas \"Map\": nothing");

        // Operations that do not apply are counted one by one, with the reason.
        let bad = ops(serde_json::json!([
            { "kind": "removeEdge", "id": "e" },
            { "kind": "updateNode", "id": "ghost", "fields": { "x": 1 } },
        ]));
        let text = canvas_edit_summary("Map", Some(&board), &bad);
        assert!(text.starts_with("Change the canvas \"Map\": change 1 node; remove 1 edge (as it is now it would be refused: operations[1] (updateNode)"), "{text}");
        assert_eq!(canvas_edit_summary("Map", None, &bad), "Change the canvas \"Map\": change 1 node; remove 1 edge");
    }

    use super::database_edit_summary;
    use cerbo_core::database_edit::DatabaseEdit;

    #[test]
    fn a_database_edit_is_described_by_database_table_and_change() {
        let add = DatabaseEdit::AddRow {
            table: "Books".into(),
            cells: [("Name".to_string(), "Dune".to_string()), ("Year".to_string(), "1965".to_string())]
                .into_iter()
                .collect(),
        };
        assert_eq!(
            database_edit_summary("Library", &add),
            "Add a row to \"Books\" in \"Library\": Name = Dune, Year = 1965"
        );
        let delete = DatabaseEdit::DeleteColumn { table: "Books".into(), column: "Year".into() };
        assert_eq!(
            database_edit_summary("Library", &delete),
            "Delete the column \"Year\" of \"Books\" with its values in \"Library\""
        );
    }
}
