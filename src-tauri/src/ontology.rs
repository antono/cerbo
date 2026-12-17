//! Commands for Ontology objects (spec `ontology-viewer`): what a vocabulary
//! declares, which pages use its classes, and adding a type to a vocabulary
//! the vault owns. The logic is `cerbo_core::ontology`.

use crate::semantic::IndexGate;
use crate::{get_context, get_vault_ctx};
use cerbo_core::ontology::{self, OntologyData};
use cerbo_core::prefix_map::PrefixMap;
use cerbo_core::semantic::IndexOptions;
use cerbo_core::VaultContext;
use std::collections::BTreeMap;
use tauri::{AppHandle, Manager};

/// Ontology `uuid` of the open vault for its viewer: title, prefix, source
/// and the classes and properties it declares. Reads only.
#[tauri::command]
pub async fn ontology_read(app: AppHandle, uuid: String) -> Result<OntologyData, String> {
    let ctx = get_vault_ctx(&app)?;
    tauri::async_runtime::spawn_blocking(move || ontology::read(&ctx, &uuid))
        .await
        .map_err(|e| e.to_string())?
}

/// The pages of the open vault annotated with each class of ontology `uuid`:
/// `{class IRI: [page UUID…]}`. Waits for its turn on the index.
#[tauri::command]
pub async fn ontology_usage(app: AppHandle, uuid: String) -> Result<BTreeMap<String, Vec<String>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let gate = app.state::<IndexGate>();
        let _turn = gate.hold();
        let vault_ctx = VaultContext { vault_path: get_vault_ctx(&app)?.config_dir, global: get_context(&app)? };
        ontology::usage(&vault_ctx, &uuid, IndexOptions::default())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Add class `name` to ontology `uuid`, which the vault must own, under the
/// prefix the vault's map registers it with. Returns the new class's IRI.
#[tauri::command]
pub async fn ontology_add_type(
    app: AppHandle,
    uuid: String,
    name: String,
    label: Option<String>,
    comment: Option<String>,
    parent: Option<String>,
) -> Result<String, String> {
    let ctx = get_vault_ctx(&app)?;
    crate::off_main_reporting(app, move || {
        let map = PrefixMap::load(&ctx.config_dir)?;
        let prefix = map
            .prefixes
            .iter()
            .find(|(_, e)| e.ontology.as_deref() == Some(uuid.as_str()))
            .map(|(p, _)| p.clone())
            .ok_or_else(|| "this ontology has no prefix in the vault's map, so types cannot be added to it".to_string())?;
        let added = ontology::add_type(&ctx, &prefix, &name, label.as_deref(), comment.as_deref(), parent.as_deref())?;
        if added["existing"] == true {
            return Err(format!("{name} is already a type of this vocabulary"));
        }
        Ok(added["iri"].as_str().unwrap_or_default().to_string())
    })
    .await
}
