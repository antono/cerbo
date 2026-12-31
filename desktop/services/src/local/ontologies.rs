//! Ontology objects.

use crate::{ServiceResult, Services};
use cerbo_core::ontology::{self, OntologyData};
use cerbo_core::prefix_map::PrefixMap;
use cerbo_core::semantic::IndexOptions;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NewType {
    pub name: String,
    pub label: Option<String>,
    pub comment: Option<String>,
    /// The parent class, as a prefixed name or an IRI.
    pub parent: Option<String>,
}

impl Services {
    /// The ontology with its classes and properties.
    pub fn ontology_read(&self, vault: &str, uuid: &str) -> ServiceResult<OntologyData> {
        Ok(ontology::read(&self.vault_ctx(vault)?, uuid)?)
    }

    /// The objects that use each term, by the term's IRI.
    pub fn ontology_usage(&self, vault: &str, uuid: &str) -> ServiceResult<BTreeMap<String, Vec<String>>> {
        let vault_ctx = self.index_ctx(vault)?;
        let _turn = self.local.gate.hold();
        Ok(ontology::usage(&vault_ctx, uuid, IndexOptions::default())?)
    }

    /// Add a class; answers its IRI.
    pub fn ontology_add_type(&self, vault: &str, uuid: &str, new: &NewType) -> ServiceResult<String> {
        let ctx = self.vault_ctx(vault)?;
        let NewType { name, label, comment, parent } = new;
        self.changing(|| {
            let map = PrefixMap::load(&ctx.config_dir)?;
            let (prefix, _) = map
                .prefixes
                .iter()
                .find(|(_, e)| e.ontology.as_deref() == Some(uuid))
                .ok_or("this ontology has no prefix in the vault's map, so types cannot be added to it")?;
            let added =
                ontology::add_type(&ctx, prefix, name, label.as_deref(), comment.as_deref(), parent.as_deref())?;
            if added["existing"] == true {
                return Err(format!("{name} is already a type of this vocabulary"));
            }
            Ok(added["iri"].as_str().unwrap_or_default().to_string())
        })
    }
}
