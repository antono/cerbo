//! Vocabulary an agent (or a person) can extend: the vault's ontologies, their
//! types, and vault-owned ontologies that accept new types.
//!
//! An Ontology object is its `meta.ttl` (class, title, dates, source address,
//! `cerbo:vaultOwned`) and its vocabulary in `ontology.ttl` (spec
//! `ontology-management`, "Ontology Object Storage"; [`crate::vocabulary`]).
//! It has no `page.md`.
//!
//! A vault-owned ontology lives in the vault's own namespace
//! `cerbo:///<uuid>#`, is marked `cerbo:vaultOwned` and has its prefix in
//! `cerbo.toml`. Its types are `rdfs:Class` declarations in `ontology.ttl`.
//! Bundled (Schema.org, FOAF) and imported ontologies never accept added
//! types: a vendor vocabulary is not altered quietly.
//!
//! All functions take the vault's page context, whose `config_dir` is the
//! vault root.

use crate::object::{object_path, ObjectMeta, ObjectType};
use crate::prefix_map::{self, PrefixMap};
use crate::vocabulary::{self, Vocabulary, NS_RDFS};
use crate::{rdf, CerboContext};
use oxrdf::{Literal, NamedNode, NamedOrBlankNode, Term, Triple};
use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

fn rdfs(local: &str) -> NamedNode {
    NamedNode::new_unchecked(format!("{NS_RDFS}{local}"))
}

fn owned_marker() -> NamedNode {
    rdf::cerbo("vaultOwned")
}

fn meta_path(ctx: &CerboContext, uuid: &str) -> std::path::PathBuf {
    object_path(ctx, uuid).join("meta.ttl")
}

fn read_triples(ctx: &CerboContext, uuid: &str) -> Result<Vec<Triple>, String> {
    let path = meta_path(ctx, uuid);
    let raw = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    rdf::parse(&raw)
}

fn about_object(triples: &[Triple], uuid: &str, predicate: &NamedNode) -> bool {
    let subject = rdf::object_iri(uuid);
    triples.iter().any(|t| matches!(&t.subject, NamedOrBlankNode::NamedNode(n) if *n == subject) && t.predicate == *predicate)
}

fn is_vault_owned(triples: &[Triple], uuid: &str) -> bool {
    about_object(triples, uuid, &owned_marker())
}

/// Every prefix the map and the built-in table know, as `(prefix, namespace)`,
/// for compacting IRIs.
fn known_prefixes(map: &PrefixMap) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> =
        prefix_map::BUILTIN_PREFIXES.iter().map(|(p, n)| (p.to_string(), n.to_string())).collect();
    for prefix in map.prefixes.keys() {
        if let Some(ns) = map.namespace(prefix) {
            out.retain(|(p, _)| p != prefix);
            out.push((prefix.clone(), ns.to_string()));
        }
    }
    out
}

/// The prefix and namespace the map registers object `uuid` under.
fn registration_of(map: &PrefixMap, uuid: &str) -> Option<(String, String)> {
    map.prefixes
        .iter()
        .find(|(_, e)| e.ontology.as_deref() == Some(uuid))
        .and_then(|(p, _)| map.namespace(p).map(|ns| (p.clone(), ns.to_string())))
}

/// Every prefix the vault can annotate with: the vault's own map and the
/// built-in table, as `{prefix, namespace, ontology, builtin, vaultOwned}`.
pub fn list(ctx: &CerboContext) -> Result<Value, String> {
    let map = PrefixMap::load(&ctx.config_dir)?;
    let mut rows: Vec<Value> = Vec::new();
    for (prefix, entry) in &map.prefixes {
        let owned = entry
            .ontology
            .as_deref()
            .and_then(|uuid| read_triples(ctx, uuid).ok().map(|t| is_vault_owned(&t, uuid)))
            .unwrap_or(false);
        rows.push(json!({
            "prefix": prefix,
            "namespace": map.namespace(prefix),
            "ontology": entry.ontology,
            "builtin": prefix_map::builtin_namespace(prefix).is_some(),
            "vaultOwned": owned,
        }));
    }
    for (prefix, namespace) in prefix_map::BUILTIN_PREFIXES {
        if !map.prefixes.contains_key(*prefix) {
            rows.push(json!({
                "prefix": prefix, "namespace": namespace, "ontology": null, "builtin": true, "vaultOwned": false,
            }));
        }
    }
    rows.sort_by(|a, b| a["prefix"].as_str().cmp(&b["prefix"].as_str()));
    Ok(Value::Array(rows))
}

/// An Ontology object as its viewer shows it (design D6).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OntologyData {
    pub uuid: String,
    pub title: String,
    /// The prefix the vault's map registers it under.
    pub prefix: Option<String>,
    pub namespace: Option<String>,
    /// Where an imported ontology came from.
    pub source: Option<String>,
    /// Whether the vault owns it, so types can be added.
    pub vault_owned: bool,
    /// Why the vocabulary cannot be shown, when it cannot.
    pub warning: Option<String>,
    #[serde(flatten)]
    pub vocabulary: Vocabulary,
}

/// Read Ontology object `uuid`: its metadata and what its vocabulary declares.
pub fn read(ctx: &CerboContext, uuid: &str) -> Result<OntologyData, String> {
    let meta = ObjectMeta::read_from_file(&meta_path(ctx, uuid)).map_err(|e| format!("{uuid}/meta.ttl: {e}"))?;
    if meta.object_type != ObjectType::Ontology {
        return Err(format!("{uuid} is not an ontology"));
    }
    let meta_triples = read_triples(ctx, uuid)?;
    let map = PrefixMap::load(&ctx.config_dir)?;
    let registration = registration_of(&map, uuid);
    let (vocabulary, warning) = match vocabulary::read_file(ctx, uuid)? {
        Some(triples) => (vocabulary::describe(&triples, &known_prefixes(&map)), None),
        None => (
            Vocabulary::default(),
            Some(if object_path(ctx, uuid).join("page.md").exists() {
                "Its page.md could not be read as RDF, so it has no vocabulary file. Import the ontology again or remove the object.".to_string()
            } else {
                "It has no vocabulary file (ontology.ttl).".to_string()
            }),
        ),
    };
    Ok(OntologyData {
        uuid: uuid.to_string(),
        title: meta.title,
        prefix: registration.as_ref().map(|r| r.0.clone()),
        namespace: registration.map(|r| r.1),
        source: meta.original_url,
        vault_owned: is_vault_owned(&meta_triples, uuid),
        warning,
        vocabulary,
    })
}

/// The declared types and properties of the ontology behind `prefix`. A
/// prefix with no ontology object returns an empty list: any name in its
/// namespace can still be used in an annotation.
pub fn types(ctx: &CerboContext, prefix: &str) -> Result<Value, String> {
    let map = PrefixMap::load(&ctx.config_dir)?;
    let namespace = map.namespace(prefix).ok_or_else(|| format!("unknown prefix: {prefix}"))?.to_string();
    let ontology = map.prefixes.get(prefix).and_then(|e| e.ontology.clone());
    let (list, owned) = match &ontology {
        Some(uuid) => {
            let data = read(ctx, uuid)?;
            let local = |t: &vocabulary::VocabTerm| t.iri.strip_prefix(namespace.as_str()).map_or_else(|| t.name.clone(), str::to_string);
            let classes = data.vocabulary.classes.iter().map(|t| {
                json!({
                    "name": local(t), "kind": "class", "iri": t.iri, "label": t.label, "comment": t.comment,
                    "parent": t.parents.first(), "parents": t.parents,
                })
            });
            let properties = data.vocabulary.properties.iter().map(|t| {
                json!({
                    "name": local(t), "kind": "property", "propertyKind": t.kind, "iri": t.iri, "label": t.label,
                    "comment": t.comment, "parent": t.parents.first(), "parents": t.parents,
                    "domain": t.domain, "range": t.range,
                })
            });
            (classes.chain(properties).collect::<Vec<_>>(), data.vault_owned)
        }
        None => (Vec::new(), false),
    };
    Ok(json!({
        "prefix": prefix,
        "namespace": namespace,
        "ontology": ontology,
        "vaultOwned": owned,
        "types": list,
    }))
}

/// Create a vault-owned ontology with `prefix`. The prefix must be free, in
/// the vault's map and in the built-in table.
pub fn create(ctx: &CerboContext, prefix: &str, title: Option<&str>) -> Result<Value, String> {
    let uuid = Uuid::new_v4().to_string();
    let namespace = format!("{}#", crate::uri::local(&uuid));
    prefix_map::validate_registration(prefix, &namespace)?;
    let map = PrefixMap::load(&ctx.config_dir)?;
    if map.prefixes.contains_key(prefix) || prefix_map::builtin_namespace(prefix).is_some() {
        return Err(format!("the prefix {prefix:?} is already in use"));
    }
    let title = title.map(str::trim).filter(|t| !t.is_empty()).map_or_else(|| format!("Vocabulary: {prefix}"), str::to_string);

    let dir = object_path(ctx, &uuid);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let now = chrono::Utc::now().to_rfc3339();
    let meta = ObjectMeta {
        object_type: ObjectType::Ontology,
        title: title.clone(),
        created: now.clone(),
        modified: now,
        original_url: None,
        mime_type: None,
        slug: None,
        virtual_path: None,
    };
    let marker = Triple::new(
        rdf::object_iri(&uuid),
        owned_marker(),
        Term::from(Literal::new_simple_literal("true")),
    );
    crate::fsio::write_atomic_str(&dir.join("meta.ttl"), &meta.to_turtle_with(&uuid, &[marker]))
        .map_err(|e| format!("meta.ttl: {e}"))?;
    vocabulary::write_file(ctx, &uuid, &[], Some((prefix, &namespace)))?;
    prefix_map::register_prefix(&ctx.config_dir, prefix, &namespace, Some(&uuid))?;
    crate::object::sync_index(ctx, &uuid);
    crate::guide::after_structure_change(ctx);
    Ok(json!({"uuid": uuid, "prefix": prefix, "namespace": namespace, "title": title}))
}

/// Add a class to the vault-owned ontology behind `prefix`. `parent` is a name
/// in the same ontology or `prefix:Name`. A class that is already declared is
/// returned unchanged (`"existing": true`).
pub fn add_type(
    ctx: &CerboContext,
    prefix: &str,
    name: &str,
    label: Option<&str>,
    comment: Option<&str>,
    parent: Option<&str>,
) -> Result<Value, String> {
    let map = PrefixMap::load(&ctx.config_dir)?;
    let refuse = |why: &str| {
        format!(
            "{why}: types can only be added to an ontology owned by this vault; create one first (ontology_create) \
             and use its prefix"
        )
    };
    let namespace = map.namespace(prefix).ok_or_else(|| format!("unknown prefix: {prefix}"))?.to_string();
    let uuid = map
        .prefixes
        .get(prefix)
        .and_then(|e| e.ontology.clone())
        .ok_or_else(|| refuse(&format!("{prefix} is a bundled or external vocabulary")))?;
    if !is_vault_owned(&read_triples(ctx, &uuid)?, &uuid) {
        return Err(refuse(&format!("{prefix} is bundled or was imported, so it cannot be changed")));
    }
    let valid = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !valid {
        return Err(format!("invalid type name {name:?}: use letters, digits, `_` and `-`, starting with a letter"));
    }
    let mut triples = vocabulary::read_file(ctx, &uuid)?.unwrap_or_default();
    let iri = NamedNode::new_unchecked(format!("{namespace}{name}"));
    if triples.iter().any(|t| matches!(&t.subject, NamedOrBlankNode::NamedNode(s) if *s == iri) && t.predicate == rdf::rdf_type()) {
        let existing = vocabulary::describe(&triples, &known_prefixes(&map)).classes.into_iter().find(|c| c.iri == iri.as_str());
        let existing = existing.map(|c| json!({"name": name, "kind": "class", "iri": c.iri, "label": c.label, "comment": c.comment, "parent": c.parents.first()}));
        return Ok(json!({"iri": iri.as_str(), "existing": true, "type": existing}));
    }
    let parent_iri = match parent.map(str::trim).filter(|p| !p.is_empty()) {
        None => None,
        Some(p) => {
            let resolved = match p.split_once(':') {
                Some((pp, local)) if !p.contains("://") => {
                    map.resolve(pp, local).ok_or_else(|| format!("unknown prefix in parent {p:?}"))?
                }
                Some(_) => p.to_string(),
                None => format!("{namespace}{p}"),
            };
            Some(NamedNode::new(resolved).map_err(|e| format!("invalid parent {p:?}: {e}"))?)
        }
    };
    let label = label.map(str::trim).filter(|l| !l.is_empty()).unwrap_or(name);
    triples.push(Triple::new(iri.clone(), rdf::rdf_type(), Term::from(rdfs("Class"))));
    triples.push(Triple::new(iri.clone(), rdfs("label"), Term::from(Literal::new_simple_literal(label))));
    if let Some(comment) = comment.map(str::trim).filter(|c| !c.is_empty()) {
        triples.push(Triple::new(iri.clone(), rdfs("comment"), Term::from(Literal::new_simple_literal(comment))));
    }
    if let Some(parent) = parent_iri {
        triples.push(Triple::new(iri.clone(), rdfs("subClassOf"), Term::from(parent)));
    }
    vocabulary::write_file(ctx, &uuid, &triples, Some((prefix, &namespace)))?;
    crate::object::sync_index(ctx, &uuid);
    Ok(json!({"iri": iri.as_str(), "existing": false, "prefix": prefix, "name": name, "ontology": uuid}))
}

/// Largest ontology file an import takes, in bytes.
const IMPORT_MAX_BYTES: u64 = 5 * 1024 * 1024;

/// Fetch `url`: http and https only (also after a redirect), a size limit and
/// a time limit, so a bad address cannot read a local file or hold the
/// vault's write queue.
fn fetch_url(url: &str) -> Result<String, String> {
    crate::http::fetch_text(url, IMPORT_MAX_BYTES, std::time::Duration::from_secs(30))
}

/// Import an ontology file from `url` as an Ontology object. With
/// `registration` (`prefix`, `namespace`) the prefix is added to the vault's
/// map; both or neither. The object is an imported one: it never accepts
/// types added by [`add_type`].
pub fn import(ctx: &CerboContext, url: &str, registration: Option<(&str, &str)>) -> Result<Value, String> {
    import_with(ctx, url, registration, None, fetch_url)
}

/// What an import needs to be true before anything is fetched or anyone is
/// asked: an http or https address, a valid prefix and namespace that are not
/// in use. A built-in prefix may be registered for its own namespace only
/// (the bundled Schema.org and FOAF objects). The daemon calls it before it
/// shows an approval.
pub fn check_import(ctx: &CerboContext, url: &str, registration: Option<(&str, &str)>) -> Result<(), String> {
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(format!("only http and https addresses can be imported, not {url:?}"));
    }
    if let Some((prefix, namespace)) = registration {
        prefix_map::validate_registration(prefix, namespace)?;
        let map = PrefixMap::load(&ctx.config_dir)?;
        let builtin_elsewhere = prefix_map::builtin_namespace(prefix).is_some_and(|ns| ns != namespace);
        if map.prefixes.contains_key(prefix) || builtin_elsewhere {
            return Err(format!("the prefix {prefix:?} is already in use"));
        }
    }
    Ok(())
}

/// [`import`] with the fetch given and an optional title; without a title the
/// vocabulary's own title is used, or `Ontology: <url>`. The file is parsed
/// before anything is written: a file that is not RDF creates nothing.
pub fn import_with(
    ctx: &CerboContext,
    url: &str,
    registration: Option<(&str, &str)>,
    title: Option<&str>,
    fetch: impl FnOnce(&str) -> Result<String, String>,
) -> Result<Value, String> {
    check_import(ctx, url, registration)?;
    let url = url.trim();
    let body = fetch(url)?;
    let triples = vocabulary::parse_any(&body, url).map_err(|e| format!("{url}: {e}; nothing was imported"))?;
    let map = PrefixMap::load(&ctx.config_dir)?;
    let mut prefixes = known_prefixes(&map);
    if let Some((p, ns)) = registration {
        prefixes.push((p.to_string(), ns.to_string()));
    }
    let described = vocabulary::describe(&triples, &prefixes);
    let title = title
        .map(str::to_string)
        .or(described.label.clone())
        .unwrap_or_else(|| format!("Ontology: {url}"));

    let uuid = Uuid::new_v4().to_string();
    let dir = object_path(ctx, &uuid);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let now = chrono::Utc::now().to_rfc3339();
    let meta = ObjectMeta {
        object_type: ObjectType::Ontology,
        title: title.clone(),
        created: now.clone(),
        modified: now,
        original_url: Some(url.to_string()),
        mime_type: None,
        slug: None,
        virtual_path: None,
    };
    vocabulary::write_file(ctx, &uuid, &triples, registration)?;
    crate::fsio::write_atomic_str(&dir.join("meta.ttl"), &meta.to_turtle(&uuid)).map_err(|e| format!("meta.ttl: {e}"))?;
    if let Some((prefix, namespace)) = registration {
        prefix_map::register_prefix(&ctx.config_dir, prefix, namespace, Some(&uuid))?;
    }
    crate::object::sync_index(ctx, &uuid);
    crate::guide::after_structure_change(ctx);
    Ok(json!({
        "uuid": uuid, "url": url, "title": title, "prefix": registration.map(|r| r.0), "namespace": registration.map(|r| r.1),
        "classes": described.classes.len(), "properties": described.properties.len(),
    }))
}

/// The vault's pages annotated with each class of Ontology object `uuid`, as
/// `{class IRI as the vocabulary writes it: [page UUID…]}` (design D7). Only
/// classes some page uses appear; pages are sorted and listed once.
pub fn usage(
    vault_ctx: &crate::VaultContext,
    uuid: &str,
    options: crate::semantic::IndexOptions<'_>,
) -> Result<std::collections::BTreeMap<String, Vec<String>>, String> {
    use std::collections::{BTreeMap, BTreeSet};
    let ctx = vault_ctx.page_ctx();
    let Some(triples) = vocabulary::read_file(&ctx, uuid)? else { return Ok(BTreeMap::new()) };
    let vault = crate::semantic::IndexLocation::for_vault(&vault_ctx.global.cache_dir, &vault_ctx.vault_path)?.vault_id;
    let classes: BTreeMap<String, String> = vocabulary::describe(&triples, &[])
        .classes
        .into_iter()
        .map(|c| (crate::uri::absolutize(&c.iri, &vault), c.iri))
        .collect();
    if classes.is_empty() {
        return Ok(BTreeMap::new());
    }
    let sparql = "SELECT DISTINCT ?t ?p WHERE { GRAPH ?g { ?p schema:mentions ?m . ?m a ?t } }";
    let output = crate::semantic::query(vault_ctx, sparql, options)?;
    let crate::semantic::QueryOutput::Solutions { rows, .. } = output else { return Ok(BTreeMap::new()) };
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for row in rows {
        let (Some(Some(Term::NamedNode(t))), Some(Some(Term::NamedNode(p)))) = (row.first(), row.get(1)) else { continue };
        let (Some(class), Some(page)) = (classes.get(t.as_str()), rdf::uuid_in_vault(p.as_str(), &vault)) else { continue };
        out.entry(class.clone()).or_default().insert(page);
    }
    Ok(out.into_iter().map(|(k, v)| (k, v.into_iter().collect())).collect())
}

// ── Ontologies of the old shape ───────────────────────────────────────────────

/// Move every Ontology object of the vault without `ontology.ttl` to the
/// current shape (spec "Ontologies of the old shape are moved on open",
/// design D4). Returns a warning per object that could not be moved.
///
/// - Vocabulary triples in `meta.ttl` (subjects other than the object) move
///   to `ontology.ttl`; a generated `page.md` is removed.
/// - Otherwise a vault-owned or vault-import ontology gets an empty
///   `ontology.ttl` (its `page.md` was generated) and loses its `page.md`.
/// - Otherwise a `page.md` that parses as RDF becomes `ontology.ttl` and is
///   removed; one that does not is left, with a warning.
///
/// `ontology.ttl` is written before anything is removed or rewritten.
pub fn migrate_storage(ctx: &CerboContext) -> Vec<String> {
    let objects = crate::layout::objects_dir(&ctx.config_dir);
    let Ok(entries) = std::fs::read_dir(&objects) else { return Vec::new() };
    let mut warnings = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if crate::fsio::is_temp_name(&name) || !entry.path().is_dir() || Uuid::parse_str(&name).is_err() {
            continue;
        }
        if vocabulary::path(ctx, &name).exists() {
            continue;
        }
        match ObjectMeta::read_from_file(&meta_path(ctx, &name)) {
            Ok(meta) if meta.object_type == ObjectType::Ontology => {}
            _ => continue,
        }
        match migrate_one(ctx, &name) {
            Ok(true) => crate::object::sync_index(ctx, &name),
            Ok(false) => {}
            Err(e) => warnings.push(format!("ontology {name} was not moved to ontology.ttl: {e}")),
        }
    }
    warnings
}

/// Move one ontology; `Ok(false)` when there was nothing to move.
fn migrate_one(ctx: &CerboContext, uuid: &str) -> Result<bool, String> {
    let meta_triples = read_triples(ctx, uuid)?;
    let subject = rdf::object_iri(uuid);
    let (own, declared): (Vec<Triple>, Vec<Triple>) = meta_triples
        .into_iter()
        .partition(|t| matches!(&t.subject, NamedOrBlankNode::NamedNode(n) if *n == subject));
    let page = object_path(ctx, uuid).join("page.md");
    let map = PrefixMap::load(&ctx.config_dir)?;
    let registration = registration_of(&map, uuid);
    let own_prefix = registration.as_ref().map(|(p, ns)| (p.as_str(), ns.as_str()));
    let generated = is_vault_owned(&own, uuid) || about_object(&own, uuid, &rdf::cerbo("importFormat"));

    if !declared.is_empty() || generated {
        vocabulary::write_file(ctx, uuid, &declared, own_prefix)?;
        if !declared.is_empty() {
            crate::fsio::write_atomic_str(&meta_path(ctx, uuid), &rdf::serialize(&own))
                .map_err(|e| format!("meta.ttl: {e}"))?;
        }
    } else {
        let content = match std::fs::read_to_string(&page) {
            Ok(content) => content,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err("it has neither declarations in meta.ttl nor a page.md".into());
            }
            Err(e) => return Err(format!("{}: {e}", page.display())),
        };
        let source = ObjectMeta::read_from_file(&meta_path(ctx, uuid)).ok().and_then(|m| m.original_url).unwrap_or_default();
        let triples = vocabulary::parse_any(&content, &source).map_err(|e| format!("its page.md: {e}"))?;
        vocabulary::write_file(ctx, uuid, &triples, own_prefix)?;
    }
    match std::fs::remove_file(&page) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", page.display())),
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> (tempfile::TempDir, CerboContext) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("v");
        crate::layout::make_test_vault(&root);
        let ctx = CerboContext { config_dir: root, cache_dir: tmp.path().join("cache") };
        (tmp, ctx)
    }

    #[test]
    fn create_extend_and_resolve_an_annotation() {
        let (_tmp, ctx) = ctx();
        let made = create(&ctx, "ex", Some("Kitchen")).unwrap();
        let namespace = made["namespace"].as_str().unwrap().to_string();
        let added = add_type(&ctx, "ex", "Recipe", Some("Recipe"), Some("A way to cook something"), None).unwrap();
        assert_eq!(added["existing"], false);
        let map = PrefixMap::load(&ctx.config_dir).unwrap();
        assert_eq!(map.resolve("ex", "Recipe").unwrap(), format!("{namespace}Recipe"));

        let listed = types(&ctx, "ex").unwrap();
        assert_eq!(listed["vaultOwned"], true);
        assert_eq!(listed["types"][0]["name"], "Recipe");
        assert_eq!(listed["types"][0]["comment"], "A way to cook something");
        let dir = object_path(&ctx, made["uuid"].as_str().unwrap());
        let vocab = std::fs::read_to_string(dir.join(vocabulary::VOCAB_FILE)).unwrap();
        assert!(vocab.contains("ex:Recipe"), "{vocab}");
        assert!(!dir.join("page.md").exists(), "an ontology has no page.md");
        assert!(!std::fs::read_to_string(dir.join("meta.ttl")).unwrap().contains("Recipe"), "meta.ttl keeps only the object");
    }

    #[test]
    fn a_duplicate_changes_nothing_and_names_the_existing_type() {
        let (_tmp, ctx) = ctx();
        let made = create(&ctx, "ex", None).unwrap();
        add_type(&ctx, "ex", "Recipe", None, None, None).unwrap();
        let path = vocabulary::path(&ctx, made["uuid"].as_str().unwrap());
        let before = std::fs::read_to_string(&path).unwrap();
        let again = add_type(&ctx, "ex", "Recipe", Some("Other label"), None, None).unwrap();
        assert_eq!(again["existing"], true);
        assert_eq!(again["type"]["name"], "Recipe");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    }

    #[test]
    fn a_parent_is_recorded() {
        let (_tmp, ctx) = ctx();
        create(&ctx, "ex", None).unwrap();
        add_type(&ctx, "ex", "Dish", None, None, None).unwrap();
        add_type(&ctx, "ex", "Soup", None, None, Some("Dish")).unwrap();
        add_type(&ctx, "ex", "Idea", None, None, Some("schema:CreativeWork")).unwrap();
        let listed = types(&ctx, "ex").unwrap();
        let by_name = |n: &str| listed["types"].as_array().unwrap().iter().find(|t| t["name"] == n).cloned().unwrap();
        assert!(by_name("Soup")["parent"].as_str().unwrap().ends_with("#Dish"), "{listed}");
        assert_eq!(by_name("Idea")["parent"], "https://schema.org/CreativeWork");
        assert!(add_type(&ctx, "ex", "Bad", None, None, Some("nope:X")).is_err());
    }

    #[test]
    fn bundled_prefixes_refuse_new_types_and_say_where_to_add_them() {
        let (_tmp, ctx) = ctx();
        let err = add_type(&ctx, "schema", "Recipe2", None, None, None).unwrap_err();
        assert!(err.contains("ontology_create"), "{err}");
        assert!(add_type(&ctx, "nope", "X", None, None, None).unwrap_err().contains("unknown prefix"));
    }

    #[test]
    fn an_imported_ontology_refuses_new_types() {
        let (_tmp, ctx) = ctx();
        // An ontology object that is registered but not marked as vault-owned.
        let uuid = Uuid::new_v4().to_string();
        let dir = object_path(&ctx, &uuid);
        std::fs::create_dir_all(&dir).unwrap();
        let meta = ObjectMeta {
            object_type: ObjectType::Ontology,
            title: "Imported".into(),
            created: "2026-01-01T00:00:00Z".into(),
            modified: "2026-01-01T00:00:00Z".into(),
            original_url: Some("https://example.org/vocab".into()),
            mime_type: None,
            slug: None,
            virtual_path: None,
        };
        std::fs::write(dir.join("meta.ttl"), meta.to_turtle(&uuid)).unwrap();
        prefix_map::register_prefix(&ctx.config_dir, "imp", "https://example.org/vocab#", Some(&uuid)).unwrap();
        let err = add_type(&ctx, "imp", "Thing", None, None, None).unwrap_err();
        assert!(err.contains("imported"), "{err}");
    }

    #[test]
    fn a_taken_prefix_fails_and_changes_nothing() {
        let (_tmp, ctx) = ctx();
        create(&ctx, "ex", None).unwrap();
        let before = std::fs::read_to_string(ctx.config_dir.join(prefix_map::MAP_FILE)).unwrap();
        assert!(create(&ctx, "ex", None).is_err());
        assert!(create(&ctx, "schema", None).is_err());
        assert!(create(&ctx, "1bad", None).is_err());
        assert_eq!(std::fs::read_to_string(ctx.config_dir.join(prefix_map::MAP_FILE)).unwrap(), before);
    }

    #[test]
    fn names_are_checked() {
        let (_tmp, ctx) = ctx();
        create(&ctx, "ex", None).unwrap();
        for bad in ["", "1x", "a b", "a/b", "é"] {
            assert!(add_type(&ctx, "ex", bad, None, None, None).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn an_import_registers_the_prefix_and_never_accepts_types() {
        let (_tmp, ctx) = ctx();
        let done = import_with(&ctx, "https://example.org/vocab.ttl", Some(("ex", "https://example.org/vocab#")), None, |url| {
            assert_eq!(url, "https://example.org/vocab.ttl");
            Ok(VOCAB.to_string())
        })
        .unwrap();
        let map = PrefixMap::load(&ctx.config_dir).unwrap();
        assert_eq!(map.resolve("ex", "Thing").unwrap(), "https://example.org/vocab#Thing");
        assert_eq!(map.prefixes["ex"].ontology.as_deref(), done["uuid"].as_str());
        assert_eq!(types(&ctx, "ex").unwrap()["vaultOwned"], false);
        let err = add_type(&ctx, "ex", "Mine", None, None, None).unwrap_err();
        assert!(err.contains("imported"), "{err}");
    }

    #[test]
    fn an_import_checks_the_address_and_the_prefix_before_it_fetches() {
        let (_tmp, ctx) = ctx();
        let never = |_: &str| -> Result<String, String> { panic!("fetched") };
        for bad in ["file:///etc/passwd", "ftp://example.org/x", "example.org/x", "/etc/passwd", ""] {
            assert!(import_with(&ctx, bad, None, None, never).is_err(), "{bad:?}");
        }
        create(&ctx, "ex", None).unwrap();
        let taken = import_with(&ctx, "https://example.org/v", Some(("ex", "https://example.org/v#")), None, never);
        assert!(taken.unwrap_err().contains("in use"));
        let builtin = import_with(&ctx, "https://example.org/v", Some(("schema", "https://example.org/v#")), None, never);
        assert!(builtin.is_err());
        let bad_ns = import_with(&ctx, "https://example.org/v", Some(("ok", "not an iri")), None, never);
        assert!(bad_ns.is_err());
    }

    #[test]
    fn a_failed_fetch_leaves_nothing_behind() {
        let (_tmp, ctx) = ctx();
        let err = import_with(&ctx, "https://example.org/v", Some(("ex", "https://example.org/v#")), None, |_| Err("cannot fetch: 404".into()));
        assert!(err.is_err());
        assert!(std::fs::read_dir(crate::layout::objects_dir(&ctx.config_dir)).unwrap().next().is_none());
        assert!(PrefixMap::load(&ctx.config_dir).unwrap().prefixes.is_empty());
    }

    #[test]
    fn list_shows_builtin_and_vault_prefixes() {
        let (_tmp, ctx) = ctx();
        create(&ctx, "ex", None).unwrap();
        let rows = list(&ctx).unwrap();
        let find = |p: &str| rows.as_array().unwrap().iter().find(|r| r["prefix"] == p).cloned().unwrap();
        assert_eq!(find("ex")["vaultOwned"], true);
        assert_eq!(find("schema")["builtin"], true);
        assert_eq!(find("schema")["vaultOwned"], false);
    }

    const VOCAB: &str = r#"@prefix ex: <https://example.org/vocab#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<https://example.org/vocab> a owl:Ontology ; rdfs:label "Example vocabulary" .
ex:Thing a owl:Class ; rdfs:label "Thing" .
ex:Part a owl:Class ; rdfs:subClassOf ex:Thing .
"#;

    #[test]
    fn an_import_stores_the_parsed_vocabulary_and_no_page() {
        let (_tmp, ctx) = ctx();
        let xml = r#"<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#">
  <rdfs:Class rdf:about="http://xmlns.com/foaf/0.1/Person"><rdfs:label>Person</rdfs:label></rdfs:Class>
</rdf:RDF>"#;
        let done = import_with(&ctx, "http://xmlns.com/foaf/spec/index.rdf", Some(("foaf", "http://xmlns.com/foaf/0.1/")), Some("FOAF"), |_| Ok(xml.to_string())).unwrap();
        let uuid = done["uuid"].as_str().unwrap();
        let dir = object_path(&ctx, uuid);
        assert!(!dir.join("page.md").exists());
        let vocab = std::fs::read_to_string(dir.join(vocabulary::VOCAB_FILE)).unwrap();
        assert!(vocab.contains("foaf:Person"), "{vocab}");
        let listed = types(&ctx, "foaf").unwrap();
        assert_eq!(listed["types"][0]["name"], "Person", "an imported ontology lists its classes");
        let data = read(&ctx, uuid).unwrap();
        assert_eq!(data.title, "FOAF");
        assert_eq!(data.prefix.as_deref(), Some("foaf"));
        assert_eq!(data.source.as_deref(), Some("http://xmlns.com/foaf/spec/index.rdf"));
        assert!(!data.vault_owned);
        assert_eq!(data.vocabulary.classes[0].name, "foaf:Person");
    }

    #[test]
    fn an_import_takes_the_vocabularys_own_title() {
        let (_tmp, ctx) = ctx();
        let done = import_with(&ctx, "https://example.org/vocab.ttl", None, None, |_| Ok(VOCAB.to_string())).unwrap();
        assert_eq!(done["title"], "Example vocabulary");
        assert_eq!(done["classes"], 2);
    }

    #[test]
    fn a_file_that_is_not_rdf_imports_nothing() {
        let (_tmp, ctx) = ctx();
        let html = "<!DOCTYPE html><html><body>Not found</body></html>";
        let err = import_with(&ctx, "https://example.org/v.ttl", Some(("ex", "https://example.org/v#")), None, |_| Ok(html.into())).unwrap_err();
        assert!(err.contains("could not be read as RDF"), "{err}");
        assert!(std::fs::read_dir(crate::layout::objects_dir(&ctx.config_dir)).unwrap().next().is_none());
        assert!(PrefixMap::load(&ctx.config_dir).unwrap().prefixes.is_empty());
    }

    /// An Ontology object as builds before `ontology.ttl` wrote it.
    fn old_object(ctx: &CerboContext, owned: bool, extra: &[Triple], url: Option<&str>, page: Option<&str>) -> String {
        let uuid = Uuid::new_v4().to_string();
        let mut extra = extra.to_vec();
        if owned {
            extra.push(Triple::new(rdf::object_iri(&uuid), owned_marker(), Term::from(Literal::new_simple_literal("true"))));
        }
        let dir = object_path(ctx, &uuid);
        std::fs::create_dir_all(&dir).unwrap();
        let meta = ObjectMeta {
            object_type: ObjectType::Ontology,
            title: "Old".into(),
            created: "2026-01-01T00:00:00Z".into(),
            modified: "2026-01-01T00:00:00Z".into(),
            original_url: url.map(str::to_string),
            mime_type: None,
            slug: None,
            virtual_path: None,
        };
        std::fs::write(dir.join("meta.ttl"), meta.to_turtle_with(&uuid, &extra)).unwrap();
        if let Some(page) = page {
            std::fs::write(dir.join("page.md"), page).unwrap();
        }
        uuid
    }

    #[test]
    fn an_old_imported_ontology_moves_its_page_to_the_vocabulary() {
        let (_tmp, ctx) = ctx();
        let uuid = old_object(&ctx, false, &[], Some("https://example.org/vocab.ttl"), Some(VOCAB));
        assert!(migrate_storage(&ctx).is_empty());
        let dir = object_path(&ctx, &uuid);
        assert!(!dir.join("page.md").exists());
        assert_eq!(read(&ctx, &uuid).unwrap().vocabulary.classes.len(), 2);
        let before = std::fs::read_to_string(dir.join(vocabulary::VOCAB_FILE)).unwrap();
        assert!(migrate_storage(&ctx).is_empty(), "a second run does nothing");
        assert_eq!(std::fs::read_to_string(dir.join(vocabulary::VOCAB_FILE)).unwrap(), before);
    }

    #[test]
    fn an_old_vault_vocabulary_moves_its_declarations_out_of_meta() {
        let (_tmp, ctx) = ctx();
        let recipe = NamedNode::new_unchecked("cerbo:///00000000-0000-4000-8000-000000000137#Recipe");
        let uuid = old_object(
            &ctx,
            true,
            &[
                Triple::new(recipe.clone(), rdf::rdf_type(), Term::from(rdfs("Class"))),
                Triple::new(recipe, rdfs("label"), Term::from(Literal::new_simple_literal("Recipe"))),
            ],
            None,
            Some("# Vocabulary\n\n- `Recipe`\n"),
        );
        assert!(migrate_storage(&ctx).is_empty());
        let dir = object_path(&ctx, &uuid);
        assert!(!dir.join("page.md").exists());
        let meta = std::fs::read_to_string(dir.join("meta.ttl")).unwrap();
        assert!(!meta.contains("Recipe"), "{meta}");
        assert_eq!(ObjectMeta::read_from_file(&dir.join("meta.ttl")).unwrap().title, "Old");
        let data = read(&ctx, &uuid).unwrap();
        assert_eq!(data.vocabulary.classes[0].label.as_deref(), Some("Recipe"));
    }

    #[test]
    fn an_old_empty_vault_vocabulary_gets_an_empty_file() {
        let (_tmp, ctx) = ctx();
        let made = create(&ctx, "ex", None).unwrap();
        let uuid = made["uuid"].as_str().unwrap();
        let dir = object_path(&ctx, uuid);
        std::fs::remove_file(dir.join(vocabulary::VOCAB_FILE)).unwrap();
        std::fs::write(dir.join("page.md"), "# Vocabulary: ex\n\nNone yet.\n").unwrap();
        assert!(migrate_storage(&ctx).is_empty());
        assert!(dir.join(vocabulary::VOCAB_FILE).exists());
        assert!(!dir.join("page.md").exists());
        assert!(read(&ctx, uuid).unwrap().vault_owned);
    }

    #[test]
    fn an_old_ontology_that_is_not_rdf_is_left_with_a_warning() {
        let (_tmp, ctx) = ctx();
        let uuid = old_object(&ctx, false, &[], Some("https://example.org/v"), Some("# Notes\n\nNot RDF at all.\n"));
        let warnings = migrate_storage(&ctx);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains(&uuid), "{warnings:?}");
        let dir = object_path(&ctx, &uuid);
        assert!(dir.join("page.md").exists());
        assert!(!dir.join(vocabulary::VOCAB_FILE).exists());
        assert!(read(&ctx, &uuid).unwrap().warning.unwrap().contains("page.md"));
    }

    #[test]
    fn usage_lists_the_pages_annotated_with_each_class() {
        let (_tmp, ctx) = ctx();
        let made = create(&ctx, "my", None).unwrap();
        let uuid = made["uuid"].as_str().unwrap();
        let namespace = made["namespace"].as_str().unwrap();
        add_type(&ctx, "my", "Recipe", None, None, None).unwrap();
        add_type(&ctx, "my", "Dish", None, None, None).unwrap();
        let pie = crate::page::page_create(&ctx, "Pie".into()).unwrap();
        crate::page::page_write(&ctx, pie.clone(), "# Pie\n\n[Pie]{my:Recipe} and [Berlin]{schema:Place}\n".into()).unwrap();
        let vault = crate::object::vault_of(&ctx).unwrap();
        let used = usage(&vault, uuid, crate::semantic::IndexOptions::default()).unwrap();
        assert_eq!(used.len(), 1, "{used:?}");
        assert_eq!(used[&format!("{namespace}Recipe")], vec![pie]);
    }
}
