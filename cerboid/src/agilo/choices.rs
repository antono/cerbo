//! Agilo's model and effort, offered as ACP session config options like any
//! agent's (change `add-agent-model-choice`).

use super::openai::{Client, ModelInfo};
use cerbo_core::rpc::AgentChoice;
use serde_json::{json, Value};
use std::path::Path;

pub const MODEL_ID: &str = "model";
pub const EFFORT_ID: &str = "effort";
/// The effort value that sends no effort: the model's own default.
pub const DEFAULT_EFFORT: &str = "default";
/// The levels offered when the API does not tell a model's own.
const COMMON_EFFORTS: [&str; 3] = ["low", "medium", "high"];

/// The effort levels of `model`.
pub fn effort_levels(models: &[ModelInfo], model: &str) -> Vec<String> {
    models
        .iter()
        .find(|m| m.id == model)
        .and_then(|m| m.efforts.clone())
        .filter(|e| !e.is_empty())
        .unwrap_or_else(|| COMMON_EFFORTS.iter().map(|e| e.to_string()).collect())
}

/// Agilo's `configOptions`: the API's models (with `model` among them) and the
/// effort levels of `model`.
pub fn config_options(models: &[ModelInfo], model: &str, effort: Option<&str>) -> Value {
    let mut listed: Vec<Value> = Vec::with_capacity(models.len() + 1);
    if !models.iter().any(|m| m.id == model) {
        listed.push(json!({"value": model, "name": model}));
    }
    listed.extend(models.iter().map(|m| json!({"value": m.id, "name": m.name.as_deref().unwrap_or(&m.id)})));
    let mut efforts = vec![json!({"value": DEFAULT_EFFORT, "name": "Default"})];
    efforts.extend(effort_levels(models, model).iter().map(|e| json!({"value": e, "name": capitalized(e)})));
    json!([
        {"id": MODEL_ID, "name": "Model", "category": "model", "type": "select", "currentValue": model, "options": listed},
        {"id": EFFORT_ID, "name": "Effort", "category": "thought_level", "type": "select",
         "currentValue": effort.unwrap_or(DEFAULT_EFFORT), "options": efforts},
    ])
}

fn capitalized(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The models of Agilo's API, or none when it cannot list them.
pub fn fetch_models(base_url: &str, api_key: Option<&str>) -> Vec<ModelInfo> {
    match Client::new(base_url, "", api_key).models() {
        Ok(models) => models,
        Err(e) => {
            eprintln!("cerbo-agilo: no model list: {e}");
            Vec::new()
        }
    }
}

/// Agilo's choices for the settings, asked from its API now; `None` when Agilo
/// is not set up.
pub fn choices_for_settings(config_dir: &Path) -> Option<Vec<AgentChoice>> {
    let settings = cerbo_core::agilo::load(config_dir).ok().flatten()?;
    let models = fetch_models(&settings.base_url, settings.api_key.as_deref());
    Some(AgentChoice::from_config_options(&config_options(&models, &settings.model, None)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::rpc::AgentChoiceKind;

    fn models() -> Vec<ModelInfo> {
        vec![
            ModelInfo { id: "openrouter/auto".into(), name: Some("Auto Router".into()), efforts: None, context_length: None, images: None },
            ModelInfo { id: "x/think-137".into(), name: None, efforts: Some(vec!["minimal".into(), "max".into()]), context_length: None, images: None },
        ]
    }

    #[test]
    fn the_configured_model_is_current_and_listed() {
        let choices = AgentChoice::from_config_options(&config_options(&models(), "mine/137", None));
        let model = &choices[0];
        assert_eq!(model.kind, AgentChoiceKind::Model);
        assert_eq!(model.current.as_deref(), Some("mine/137"));
        assert_eq!(model.values.iter().map(|v| v.value.as_str()).collect::<Vec<_>>(), ["mine/137", "openrouter/auto", "x/think-137"]);
        assert_eq!(model.values[1].name, "Auto Router");
        let effort = &choices[1];
        assert_eq!(effort.current.as_deref(), Some("default"));
        assert_eq!(effort.values.iter().map(|v| v.value.as_str()).collect::<Vec<_>>(), ["default", "low", "medium", "high"]);
    }

    #[test]
    fn a_model_with_its_own_efforts() {
        let choices = AgentChoice::from_config_options(&config_options(&models(), "x/think-137", Some("max")));
        assert_eq!(choices[1].current.as_deref(), Some("max"));
        assert_eq!(choices[1].values.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["Default", "Minimal", "Max"]);
    }
}
