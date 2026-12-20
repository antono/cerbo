//! Backlinks as a query over the source-side links in the index (design D11).
//! No backlink is stored anywhere: each page's graph records its own outgoing
//! `schema:citation` links, and the pages citing an object are found by query.
//! A view lists its page nodes as `schema:hasPart` in its `meta.ttl`; those
//! views are backlinks too (change `views-in-backlinks`).

use super::query::QueryOutput;
use super::session::{IndexOptions, SemanticIndex};
use super::{GraphIndex, SemanticError};
use crate::object::ObjectType;
use crate::rdf::{self, NS_RDF, NS_SCHEMA};
use crate::VaultContext;
use oxigraph::model::Term;
use serde::Serialize;

/// An object that links to (or is linked from) another, with the title and
/// type from its `meta.ttl`: a page, or a view that lists the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BacklinkEntry {
    pub uuid: String,
    pub title: String,
    #[serde(rename = "objectType")]
    pub object_type: ObjectType,
}

/// The object type a row's `?class` names; a page with no object class (or
/// only a user's own, `schema:Recipe` say) is a note.
fn row_type(class: Option<&Term>) -> Option<ObjectType> {
    match class {
        Some(Term::NamedNode(c)) => ObjectType::from_class_iri(c.as_str()),
        _ => None,
    }
}

/// Fold query rows (`?obj ?title ?class`) into entries: each object once, the
/// first title by order, its object class wherever a row names it. `skip`
/// leaves an object out.
fn fold_rows(rows: Vec<Vec<Option<Term>>>, vault_id: &str, skip: Option<&str>) -> Vec<BacklinkEntry> {
    let mut entries: Vec<BacklinkEntry> = Vec::with_capacity(rows.len());
    let mut typed: Vec<bool> = Vec::with_capacity(rows.len());
    for row in rows {
        let (Some(Term::NamedNode(obj)), Some(Term::Literal(title))) = (&row[0], &row[1]) else {
            continue;
        };
        let Some(id) = rdf::uuid_in_vault(obj.as_str(), vault_id) else {
            continue;
        };
        if skip == Some(id.as_str()) {
            continue;
        }
        let class = row_type(row.get(2).and_then(Option::as_ref));
        // A page with two titles or two classes yields several rows.
        if let Some(at) = entries.iter().position(|e| e.uuid == id) {
            if let (Some(class), false) = (class, typed[at]) {
                entries[at].object_type = class;
                typed[at] = true;
            }
            continue;
        }
        typed.push(class.is_some());
        entries.push(BacklinkEntry { uuid: id.to_string(), title: title.value().to_string(), object_type: class.unwrap_or(ObjectType::Product) });
    }
    entries
}

impl SemanticIndex {
    /// The live pages whose `page.md` links to `uuid`, each once, ordered by
    /// title then UUID. A page without a title is left out. `uuid` must be in
    /// the normalised form of [`super::link_targets`].
    pub fn backlinks(&self, uuid: &str) -> Result<Vec<BacklinkEntry>, SemanticError> {
        // Full IRIs: a vault's prefix map may redefine `schema:`. The default
        // view lists no nodes, so it writes no `hasPart` and never shows.
        let sparql = format!(
            "SELECT DISTINCT ?src ?title ?class WHERE {{\n\
             \x20 {{ GRAPH ?g {{ ?src <{NS_SCHEMA}citation> <{target}> }} }}\n\
             \x20 UNION {{ ?src <{NS_SCHEMA}hasPart> <{target}> . ?src <{NS_RDF}type> <{NS_SCHEMA}ItemList> }}\n\
             \x20 ?src <{NS_SCHEMA}name> ?title\n\
             \x20 OPTIONAL {{ ?src <{NS_RDF}type> ?class }}\n\
             }} ORDER BY ?title ?src",
            target = rdf::object_iri_in(&self.location.vault_id, uuid).as_str(),
        );
        let QueryOutput::Solutions { rows, .. } = self.live_graph().query(&sparql, &[])? else {
            unreachable!("a SELECT always yields solutions");
        };
        Ok(fold_rows(rows, &self.location.vault_id, None))
    }

    /// The live pages that the `page.md` of `uuid` links to, each once,
    /// ordered by title then UUID. The mirror of [`Self::backlinks`]: a link to
    /// a page that does not exist (yet) or has no title is left out. `uuid`
    /// must be in the normalised form of [`super::link_targets`].
    pub fn outgoing_links(&self, uuid: &str) -> Result<Vec<BacklinkEntry>, SemanticError> {
        let sparql = format!(
            "SELECT DISTINCT ?dst ?title ?class WHERE {{\n\
             \x20 GRAPH ?g {{ <{source}> <{NS_SCHEMA}citation> ?dst }}\n\
             \x20 ?dst <{NS_SCHEMA}name> ?title\n\
             \x20 OPTIONAL {{ ?dst <{NS_RDF}type> ?class }}\n\
             }} ORDER BY ?title ?dst",
            source = rdf::object_iri_in(&self.location.vault_id, uuid).as_str(),
        );
        let QueryOutput::Solutions { rows, .. } = self.live_graph().query(&sparql, &[])? else {
            unreachable!("a SELECT always yields solutions");
        };
        Ok(fold_rows(rows, &self.location.vault_id, Some(uuid)))
    }
}

/// The backlinks of the object `uuid`, the way the CLI asks: open (building if
/// needed), catch up with the vault files, query, release. An id that is not a
/// live object is [`SemanticError::ObjectNotFound`].
pub fn backlinks(
    vault_ctx: &VaultContext,
    uuid: &str,
    options: IndexOptions<'_>,
) -> Result<Vec<BacklinkEntry>, SemanticError> {
    let not_found = || SemanticError::ObjectNotFound(uuid.to_string());
    let uuid = uuid::Uuid::parse_str(uuid).map_err(|_| not_found())?.hyphenated().to_string();
    if !vault_ctx.object_path(&uuid).is_dir() {
        return Err(not_found());
    }
    let mut index = SemanticIndex::open(vault_ctx, options)?;
    index.catch_up(options.progress)?;
    index.backlinks(&uuid)
}
