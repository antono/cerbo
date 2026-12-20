//! What an agent remembers about a vault, kept in the vault as Memory objects
//! (spec `agent-memory`, change `add-agent-memory-object`).
//!
//! A memory is an object like any other: `vault/<uuid>/meta.ttl` names it
//! `cerbo:AgentMemory` and holds its title (`schema:name`), its one-line
//! description (`schema:description`) and its kind (`cerbo:memoryKind`); its
//! body is `page.md`, so links in it are extracted into `annotations.ttl` and
//! reach backlinks and the graph as a page's do, and the desktop opens it in
//! the page editor. Page tools leave memories out; these functions are the
//! way to read and change them.

use crate::object::{self, ObjectMeta, ObjectType};
use crate::CerboContext;
use serde::{Deserialize, Serialize};
use std::fs;

/// The tree folder new memories are put in.
pub const MEMORY_FOLDER: &str = "Agent memory";

/// At most this many lines of memory index go into an agent's instructions.
pub const INDEX_LIMIT: usize = 200;

/// What a memory is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoryKind {
    /// About the person: role, preferences, what they know.
    User,
    /// Guidance the person gave on how to work, corrections and confirmed ways.
    Feedback,
    /// The vault's ongoing work, goals and decisions.
    Project,
    /// Pointers to places outside the vault.
    Reference,
}

impl MemoryKind {
    pub const ALL: [MemoryKind; 4] = [MemoryKind::User, MemoryKind::Feedback, MemoryKind::Project, MemoryKind::Reference];

    pub fn as_str(self) -> &'static str {
        match self {
            MemoryKind::User => "user",
            MemoryKind::Feedback => "feedback",
            MemoryKind::Project => "project",
            MemoryKind::Reference => "reference",
        }
    }

    /// The kind named `name`, or an error that names the four kinds.
    pub fn parse(name: &str) -> Result<Self, String> {
        Self::ALL.into_iter().find(|k| k.as_str() == name.trim()).ok_or_else(|| {
            format!("unknown memory kind {name:?}: the kind is one of user, feedback, project, reference")
        })
    }
}

/// One memory without its body, as the index and `memory_list` show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub uuid: String,
    pub title: String,
    pub description: String,
    pub kind: MemoryKind,
}

/// One memory with its body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Memory {
    #[serde(flatten)]
    pub entry: MemoryEntry,
    pub body: String,
}

/// What `memory_write` is given.
#[derive(Debug, Clone, Default)]
pub struct MemoryInput {
    /// An existing memory to replace; `None` creates one.
    pub uuid: Option<String>,
    pub title: String,
    pub description: String,
    pub kind: String,
    pub body: String,
}

fn meta_path(ctx: &CerboContext, uuid: &str) -> std::path::PathBuf {
    object::object_path(ctx, uuid).join("meta.ttl")
}

/// Description and kind of a memory, from its `meta.ttl`.
fn details(ctx: &CerboContext, uuid: &str) -> Result<(String, MemoryKind), String> {
    let text = fs::read_to_string(meta_path(ctx, uuid)).map_err(|e| format!("memory {uuid}: cannot read meta.ttl: {e}"))?;
    let triples = crate::rdf::parse(&text).map_err(|e| format!("memory {uuid}: meta.ttl is not valid Turtle: {e}"))?;
    let own = object::own_subject(&triples, Some(uuid));
    let (description_p, kind_p) = (crate::rdf::schema("description"), crate::rdf::cerbo("memoryKind"));
    let mut description = String::new();
    // A kind Cerbo does not know (a hand edit) reads as `project`, so the
    // memory still shows; the next write states it again.
    let mut kind = MemoryKind::Project;
    for t in triples.iter().filter(|t| own.as_ref() == Some(&t.subject)) {
        let oxrdf::Term::Literal(value) = &t.object else { continue };
        if t.predicate == description_p {
            description = value.value().to_string();
        } else if t.predicate == kind_p
            && let Ok(k) = MemoryKind::parse(value.value())
        {
            kind = k;
        }
    }
    Ok((description, kind))
}

/// Whether `uuid` is a memory of the vault (in `vault/`, not in the trash).
pub fn is_memory(ctx: &CerboContext, uuid: &str) -> bool {
    uuid::Uuid::parse_str(uuid).is_ok()
        && ObjectMeta::read_from_file(&meta_path(ctx, uuid)).is_ok_and(|m| m.object_type == ObjectType::Memory)
}

/// Every memory of the vault, ordered by title.
pub fn memory_list(ctx: &CerboContext) -> Result<Vec<MemoryEntry>, String> {
    let mut entries = Vec::new();
    for o in object::object_list(ctx)?.into_iter().filter(|o| o.object_type == ObjectType::Memory) {
        match details(ctx, &o.uuid) {
            Ok((description, kind)) => entries.push(MemoryEntry { uuid: o.uuid, title: o.title, description, kind }),
            Err(e) => eprintln!("Warning: skipping {e}"),
        }
    }
    entries.sort_by_cached_key(|e| (e.title.to_lowercase(), e.uuid.clone()));
    Ok(entries)
}

/// One memory with its body.
pub fn memory_read(ctx: &CerboContext, uuid: &str) -> Result<Memory, String> {
    if !is_memory(ctx, uuid) {
        return Err(format!("{uuid} is not a memory of this vault"));
    }
    let meta = ObjectMeta::read_from_file(&meta_path(ctx, uuid)).map_err(|e| format!("memory {uuid}: {e}"))?;
    let (description, kind) = details(ctx, uuid)?;
    let body = object::object_read(ctx, uuid).unwrap_or_default();
    Ok(Memory { entry: MemoryEntry { uuid: uuid.to_string(), title: meta.title, description, kind }, body })
}

/// The checked title, description and kind of `input`.
fn validate(input: &MemoryInput) -> Result<(String, String, MemoryKind), String> {
    let kind = MemoryKind::parse(&input.kind)?;
    let title = input.title.trim();
    if title.is_empty() {
        return Err("the memory's title must not be empty".to_string());
    }
    if title.contains('\n') {
        return Err("the memory's title must be one line".to_string());
    }
    let description = input.description.trim();
    if description.is_empty() {
        return Err("the memory's description must not be empty: one line that says what it is about".to_string());
    }
    if description.contains('\n') {
        return Err("the memory's description must be one line".to_string());
    }
    Ok((title.to_string(), description.to_string(), kind))
}

/// Create a memory, or replace the title, description, kind and body of the
/// existing memory `input.uuid`. Returns the memory's uuid. Nothing is
/// written when the input is refused.
pub fn memory_write(ctx: &CerboContext, input: &MemoryInput) -> Result<String, String> {
    let (title, description, kind) = validate(input)?;
    let uuid = match &input.uuid {
        Some(uuid) => {
            if !is_memory(ctx, uuid) {
                return Err(format!("{uuid} is not a memory of this vault: memory_update changes only memories"));
            }
            uuid.clone()
        }
        None => object::object_create_with_metadata(
            ctx,
            None,
            ObjectType::Memory,
            title.clone(),
            None,
            Some(MEMORY_FOLDER.to_string()),
        )?,
    };
    write_details(ctx, &uuid, &title, &description, kind)?;
    crate::annotations::page_write_with_annotations(ctx, &uuid, &input.body)?;
    Ok(uuid)
}

/// Write title, description and kind into `meta.ttl`, keeping every other
/// triple of the file.
fn write_details(ctx: &CerboContext, uuid: &str, title: &str, description: &str, kind: MemoryKind) -> Result<(), String> {
    use oxrdf::{Literal, Term, Triple};
    let path = meta_path(ctx, uuid);
    let text = fs::read_to_string(&path).map_err(|e| format!("memory {uuid}: cannot read meta.ttl: {e}"))?;
    let triples = crate::rdf::parse(&text).map_err(|e| format!("memory {uuid}: meta.ttl is not valid Turtle: {e}"))?;
    let mut meta = ObjectMeta::from_triples(&triples, Some(uuid))?;
    let subject = crate::rdf::object_iri(uuid);
    let (description_p, kind_p) = (crate::rdf::schema("description"), crate::rdf::cerbo("memoryKind"));
    let own = object::own_subject(&triples, Some(uuid));
    let mut extra: Vec<Triple> = ObjectMeta::unmodelled_triples(&triples, Some(uuid))
        .into_iter()
        .filter(|t| !(own.as_ref() == Some(&t.subject) && (t.predicate == description_p || t.predicate == kind_p)))
        .collect();
    extra.push(Triple::new(subject.clone(), description_p, Term::from(Literal::new_simple_literal(description))));
    extra.push(Triple::new(subject, kind_p, Term::from(Literal::new_simple_literal(kind.as_str()))));
    let changed_title = meta.title != title;
    meta.title = title.to_string();
    let new_text = meta.to_turtle_with(uuid, &extra);
    if new_text != text {
        crate::fsio::write_atomic_str(&path, &new_text).map_err(|e| format!("memory {uuid}: cannot write meta.ttl: {e}"))?;
    }
    if changed_title {
        crate::guide::after_structure_change(ctx);
    }
    Ok(())
}

/// Move the memory `uuid` to the vault trash.
pub fn memory_delete(ctx: &CerboContext, uuid: &str) -> Result<(), String> {
    if !is_memory(ctx, uuid) {
        return Err(format!("{uuid} is not a memory of this vault: memory_delete deletes only memories"));
    }
    object::object_delete(ctx, uuid)
}

/// The memories whose body links to `page` with `cerbo:///<page>`, ordered by
/// title (spec `agent-memory-recall`). Read from the files, so a memory
/// written a moment ago is found whether or not the index has caught up.
pub fn memories_linking_to(ctx: &CerboContext, page: &str) -> Result<Vec<MemoryEntry>, String> {
    Ok(memory_list(ctx)?
        .into_iter()
        .filter(|m| {
            object::object_read(ctx, &m.uuid)
                .is_ok_and(|body| crate::links::extract_cerbo_links(&body).iter().any(|target| target == page))
        })
        .collect())
}

/// The memory index for an agent's instructions: one line per memory,
/// grouped by kind, at most [`INDEX_LIMIT`] lines of memories. `None` when the
/// vault has no memory.
pub fn memory_index(entries: &[MemoryEntry], limit: usize) -> Option<String> {
    if entries.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    let mut shown = 0usize;
    for kind in MemoryKind::ALL {
        let of_kind: Vec<&MemoryEntry> = entries.iter().filter(|e| e.kind == kind).collect();
        if of_kind.is_empty() || shown >= limit {
            continue;
        }
        lines.push(format!("{}:", kind.as_str()));
        for e in of_kind {
            if shown >= limit {
                break;
            }
            lines.push(format!("- {} — {} ({})", e.title, e.description, e.uuid));
            shown += 1;
        }
    }
    if shown < entries.len() {
        lines.push(format!(
            "… and {} more memories not listed here: memory_list lists all of them.",
            entries.len() - shown
        ));
    }
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault() -> (tempfile::TempDir, CerboContext) {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(crate::layout::objects_dir(&dir)).unwrap();
        (tmp, CerboContext { config_dir: dir.clone(), cache_dir: dir.join("cache") })
    }

    fn input(title: &str, kind: &str, body: &str) -> MemoryInput {
        MemoryInput { uuid: None, title: title.into(), description: format!("about {title}"), kind: kind.into(), body: body.into() }
    }

    #[test]
    fn write_creates_a_memory_object() {
        let (_tmp, ctx) = vault();
        let id = memory_write(&ctx, &input("Hardware tree", "feedback", "Put tech pages in Hardware.")).unwrap();
        let meta = std::fs::read_to_string(meta_path(&ctx, &id)).unwrap();
        assert!(meta.contains("AgentMemory"), "{meta}");
        assert!(meta.contains("memoryKind"), "{meta}");
        let m = memory_read(&ctx, &id).unwrap();
        assert_eq!(m.entry.title, "Hardware tree");
        assert_eq!(m.entry.description, "about Hardware tree");
        assert_eq!(m.entry.kind, MemoryKind::Feedback);
        assert_eq!(m.body, "Put tech pages in Hardware.");
        let entry = object::object_list(&ctx).unwrap().into_iter().find(|o| o.uuid == id).unwrap();
        assert_eq!(entry.virtual_path.as_deref(), Some(MEMORY_FOLDER));
        assert_eq!(entry.object_type, ObjectType::Memory);
    }

    #[test]
    fn update_keeps_uuid_and_created() {
        let (_tmp, ctx) = vault();
        let id = memory_write(&ctx, &input("A", "project", "one")).unwrap();
        let created = ObjectMeta::read_from_file(&meta_path(&ctx, &id)).unwrap().created;
        let again = MemoryInput { uuid: Some(id.clone()), ..input("B", "user", "two") };
        assert_eq!(memory_write(&ctx, &again).unwrap(), id);
        let m = memory_read(&ctx, &id).unwrap();
        assert_eq!((m.entry.title.as_str(), m.entry.kind, m.body.as_str()), ("B", MemoryKind::User, "two"));
        assert_eq!(ObjectMeta::read_from_file(&meta_path(&ctx, &id)).unwrap().created, created);
        assert_eq!(memory_list(&ctx).unwrap().len(), 1);
    }

    #[test]
    fn refusals_write_nothing() {
        let (_tmp, ctx) = vault();
        let err = memory_write(&ctx, &input("A", "note", "x")).unwrap_err();
        assert!(err.contains("user, feedback, project, reference"), "{err}");
        assert!(memory_write(&ctx, &input("  ", "user", "x")).unwrap_err().contains("title"));
        let two_lines = MemoryInput { description: "one\ntwo".into(), ..input("A", "user", "x") };
        assert!(memory_write(&ctx, &two_lines).unwrap_err().contains("one line"));
        assert!(object::object_list(&ctx).unwrap().is_empty());
    }

    #[test]
    fn page_is_not_a_memory() {
        let (_tmp, ctx) = vault();
        let page = object::object_create(&ctx, None, ObjectType::Product, "Page".into()).unwrap();
        let replace = MemoryInput { uuid: Some(page.clone()), ..input("A", "user", "x") };
        assert!(memory_write(&ctx, &replace).unwrap_err().contains("not a memory"));
        assert!(memory_delete(&ctx, &page).unwrap_err().contains("not a memory"));
        assert!(memory_read(&ctx, &page).is_err());
        assert!(object::object_path(&ctx, &page).is_dir());
    }

    #[test]
    fn pages_and_memories_are_apart() {
        let (_tmp, ctx) = vault();
        object::object_create(&ctx, None, ObjectType::Product, "Page".into()).unwrap();
        memory_write(&ctx, &input("Memo", "user", "x")).unwrap();
        let pages = crate::page::page_list(&ctx).unwrap();
        assert_eq!(pages.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["Page"]);
    }

    #[test]
    fn linking_memories_are_found_and_trashed_ones_are_not() {
        let (_tmp, ctx) = vault();
        let page = object::object_create(&ctx, None, ObjectType::Product, "Hardware".into()).unwrap();
        let other = object::object_create(&ctx, None, ObjectType::Product, "Other".into()).unwrap();
        let linked = memory_write(&ctx, &input("Rule", "feedback", &format!("See [Hardware](cerbo:///{page})."))).unwrap();
        memory_write(&ctx, &input("Unrelated", "user", "nothing")).unwrap();
        let found: Vec<String> = memories_linking_to(&ctx, &page).unwrap().into_iter().map(|m| m.uuid).collect();
        assert_eq!(found, std::slice::from_ref(&linked));
        assert!(memories_linking_to(&ctx, &other).unwrap().is_empty());
        memory_delete(&ctx, &linked).unwrap();
        assert!(memories_linking_to(&ctx, &page).unwrap().is_empty());
    }

    #[test]
    fn index_groups_by_kind_and_cuts_off() {
        let e = |t: &str, k| MemoryEntry { uuid: format!("u-{t}"), title: t.into(), description: format!("d {t}"), kind: k };
        assert_eq!(memory_index(&[], INDEX_LIMIT), None);
        let three = [e("A", MemoryKind::Project), e("B", MemoryKind::User), e("C", MemoryKind::Project)];
        let text = memory_index(&three, INDEX_LIMIT).unwrap();
        assert_eq!(text, "user:\n- B — d B (u-B)\nproject:\n- A — d A (u-A)\n- C — d C (u-C)");
        let many: Vec<MemoryEntry> = (0..137).map(|i| e(&format!("M{i}"), MemoryKind::Reference)).collect();
        let cut = memory_index(&many, 100).unwrap();
        assert_eq!(cut.lines().filter(|l| l.starts_with("- ")).count(), 100);
        assert!(cut.ends_with("… and 37 more memories not listed here: memory_list lists all of them."), "{cut}");
    }
}
