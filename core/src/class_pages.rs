//! Pages of a class (spec `database-editing`, "Page picker narrowed by class"):
//! the pages whose `meta.ttl` or `annotations.ttl` says `rdf:type` the class or
//! one of its subclasses, and a page created with such a type.
//!
//! The list comes from the semantic index. A picker must never wait for it, so
//! an index that is missing, busy or failing gives all pages with a note
//! instead of an error (design D2).

use std::time::Duration;

use oxrdf::{NamedNode, Term, Triple};
use serde::Serialize;

use crate::page::PageMeta;
use crate::prefix_map::PrefixMap;
use crate::semantic::{IndexOptions, SemanticIndex};
use crate::{rdf, CerboContext, VaultContext};

/// How long the picker waits for another process to release the index.
const PICKER_LOCK_TIMEOUT: Duration = Duration::from_millis(300);

/// The pages a picker offers for a class.
#[derive(Debug, Serialize)]
pub struct ClassPages {
    pub pages: Vec<PageMeta>,
    /// True when `pages` are only those of the class; false when it is every
    /// page because the class could not be looked up (see `note`).
    pub filtered: bool,
    /// Why the list is not narrowed: the index is busy or not built, or the
    /// class name does not resolve.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// The pages of `class` (a prefixed name or `<IRI>`) among the vault's pages,
/// by title. Falls back to all pages with a note when the index cannot answer.
pub fn pages_of_class(vault_ctx: &VaultContext, ctx: &CerboContext, class: &str) -> Result<ClassPages, String> {
    let all = crate::page::page_list(ctx)?;
    match uuids_of_class(vault_ctx, class) {
        Ok(uuids) => {
            let pages = all.into_iter().filter(|p| uuids.contains(&p.uuid)).collect();
            Ok(ClassPages { pages, filtered: true, note: None })
        }
        Err(note) => Ok(ClassPages { pages: all, filtered: false, note: Some(note) }),
    }
}

/// Every page, for a caller that knows the index cannot answer (for example
/// because this process is using it); `note` says why.
pub fn all_pages(ctx: &CerboContext, note: &str) -> Result<ClassPages, String> {
    Ok(ClassPages { pages: crate::page::page_list(ctx)?, filtered: false, note: Some(note.to_string()) })
}

/// The uuids of the objects typed `class` or a subclass of it, or why the
/// index cannot say.
fn uuids_of_class(vault_ctx: &VaultContext, class: &str) -> Result<Vec<String>, String> {
    let prefixes = PrefixMap::load_vault(vault_ctx)?;
    // The index holds every IRI absolute, so a vault-owned class (`cerbo:///…`)
    // is looked up in its absolute form.
    let vault_id = crate::vault_identity::read(&vault_ctx.vault_path)?.ok_or("not a vault (no cerbo.toml)")?;
    let iri = crate::uri::absolutize(&crate::database::resolve_semantic_name(&prefixes, class)?, &vault_id);
    let query = format!(
        "SELECT DISTINCT ?page WHERE {{ ?page <{}>/<http://www.w3.org/2000/01/rdf-schema#subClassOf>* <{iri}> }}",
        oxrdf::vocab::rdf::TYPE.as_str()
    );
    let options = IndexOptions { lock_timeout: PICKER_LOCK_TIMEOUT, ..IndexOptions::default() };
    let index = SemanticIndex::open_existing(vault_ctx, options).map_err(|e| e.to_string())?;
    let Some(mut index) = index else {
        return Err("the index is not built yet, so all pages are listed".into());
    };
    index.catch_up(None).map_err(|e| e.to_string())?;
    let output = index.query(&query).map_err(|e| e.to_string())?;
    let crate::semantic::QueryOutput::Solutions { rows, .. } = output else {
        return Err("the index did not answer with rows".into());
    };
    // The index holds absolute IRIs (`cerbo://<vault>/<uuid>`).
    Ok(rows
        .iter()
        .filter_map(|row| match row.first() {
            Some(Some(Term::NamedNode(iri))) => {
                crate::uri::parse_object(iri.as_str()).filter(|r| r.fragment.is_none()).map(|r| r.uuid)
            }
            _ => None,
        })
        .collect())
}

/// Create a page typed `class` (a prefixed name or `<IRI>`) besides its note
/// class: an `rdf:type` statement in its `meta.ttl`. Returns the uuid. The
/// class is checked before the page is made, so a bad name makes nothing.
pub fn page_create_of_class(
    ctx: &CerboContext,
    title: String,
    class: &str,
    virtual_path: Option<String>,
) -> Result<String, String> {
    let class = resolve_class(ctx, class)?;
    let uuid = crate::page::page_create_with_metadata(ctx, title, None, virtual_path)?;
    match add_class(ctx, &uuid, &class) {
        Ok(()) => Ok(uuid),
        Err(e) => Err(format!("page {uuid} was created, but its class was not set: {e}")),
    }
}

/// The class `name` as an IRI, refusing the classes Cerbo uses for object types.
fn resolve_class(ctx: &CerboContext, name: &str) -> Result<NamedNode, String> {
    let prefixes = PrefixMap::load(&ctx.config_dir)?;
    let iri = crate::database::resolve_semantic_name(&prefixes, name)?;
    if crate::object::ObjectType::from_class_iri(&iri).is_some() {
        return Err(format!("{name:?} is the class of a kind of object, not a class for a page"));
    }
    NamedNode::new(iri).map_err(|e| format!("{name:?} is not an IRI: {e}"))
}

/// Add `rdf:type class` to the object's `meta.ttl`, keeping everything else,
/// and reindex it.
fn add_class(ctx: &CerboContext, uuid: &str, class: &NamedNode) -> Result<(), String> {
    let path = crate::object::object_path(ctx, uuid).join("meta.ttl");
    let content = std::fs::read_to_string(&path).map_err(|e| format!("reading meta.ttl: {e}"))?;
    let triples = rdf::parse(&content)?;
    let meta = crate::object::ObjectMeta::from_triples(&triples, Some(uuid))?;
    let mut extra = crate::object::ObjectMeta::unmodelled_triples(&triples, Some(uuid));
    extra.push(Triple::new(rdf::object_iri(uuid), rdf::rdf_type(), Term::from(class.clone())));
    crate::fsio::write_atomic_str(&path, &meta.to_turtle_with(uuid, &extra)).map_err(|e| format!("writing meta.ttl: {e}"))?;
    crate::object::sync_index(ctx, uuid);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{ObjectMeta, ObjectType};

    fn vault() -> (tempfile::TempDir, VaultContext, CerboContext) {
        let tmp = tempfile::TempDir::new().unwrap();
        crate::layout::make_test_vault(tmp.path());
        let global = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
        let page_ctx = CerboContext { config_dir: tmp.path().to_path_buf(), cache_dir: global.cache_dir.clone() };
        let vault_ctx = VaultContext { vault_path: tmp.path().to_path_buf(), global };
        (tmp, vault_ctx, page_ctx)
    }

    #[test]
    fn a_page_of_a_class_keeps_its_note_class_and_gains_the_type() {
        let (_tmp, _vault, ctx) = vault();
        let uuid = page_create_of_class(&ctx, "Pizza".into(), "schema:Recipe", Some("food".into())).unwrap();
        let meta = ObjectMeta::read_from_file(&crate::object::object_path(&ctx, &uuid).join("meta.ttl")).unwrap();
        assert_eq!(meta.object_type, ObjectType::Product);
        assert_eq!(meta.title, "Pizza");
        assert_eq!(meta.virtual_path.as_deref(), Some("food"));
        let ttl = std::fs::read_to_string(crate::object::object_path(&ctx, &uuid).join("meta.ttl")).unwrap();
        assert!(ttl.contains("schema:Recipe"), "{ttl}");
        // Rewriting the metadata keeps the type.
        crate::page::page_update_title(&ctx, uuid.clone(), "Pizza 137".into()).unwrap();
        let ttl = std::fs::read_to_string(crate::object::object_path(&ctx, &uuid).join("meta.ttl")).unwrap();
        assert!(ttl.contains("schema:Recipe"), "{ttl}");
    }

    #[test]
    fn a_class_that_does_not_resolve_makes_no_page() {
        let (_tmp, _vault, ctx) = vault();
        let err = page_create_of_class(&ctx, "Pizza".into(), "nope:Recipe", None).unwrap_err();
        assert!(err.contains("nope"), "{err}");
        let err = page_create_of_class(&ctx, "Pizza".into(), "schema:WebPage", None).unwrap_err();
        assert!(err.contains("kind of object"), "{err}");
        assert!(crate::page::page_list(&ctx).unwrap().is_empty());
    }

    #[test]
    fn without_an_index_every_page_is_offered_with_a_note() {
        let (_tmp, vault, ctx) = vault();
        let mut ids = vec![
            page_create_of_class(&ctx, "A".into(), "schema:Recipe", None).unwrap(),
            crate::page::page_create(&ctx, "B".into()).unwrap(),
        ];
        let found = pages_of_class(&vault, &ctx, "schema:Recipe").unwrap();
        assert!(!found.filtered);
        assert!(found.note.is_some());
        let mut got: Vec<String> = found.pages.into_iter().map(|p| p.uuid).collect();
        got.sort();
        ids.sort();
        assert_eq!(got, ids);
    }

    #[test]
    fn with_an_index_only_pages_of_the_class_and_its_subclasses_are_offered() {
        let (_tmp, vault, ctx) = vault();
        let recipe = page_create_of_class(&ctx, "A".into(), "schema:Recipe", None).unwrap();
        let _plain = crate::page::page_create(&ctx, "B".into()).unwrap();
        // Builds the index; the pages above are in it.
        SemanticIndex::open(&vault, IndexOptions::default()).unwrap().catch_up(None).unwrap();
        let found = pages_of_class(&vault, &ctx, "schema:Recipe").unwrap();
        assert!(found.filtered, "{:?}", found.note);
        assert_eq!(found.pages.iter().map(|p| p.uuid.as_str()).collect::<Vec<_>>(), [recipe.as_str()]);
        // An unknown prefix falls back with the reason.
        let found = pages_of_class(&vault, &ctx, "nope:Recipe").unwrap();
        assert!(!found.filtered);
        assert!(found.note.unwrap().contains("nope"));
    }
}
