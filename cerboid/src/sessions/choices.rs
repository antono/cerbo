//! Model and effort choices of agents (change `add-agent-model-choice`):
//! the defaults a person chose per agent, and the choices each agent offered
//! last, both kept in Cerbo's config directory.
//!
//! ```toml
//! # agent-defaults.toml
//! [claude]
//! model = "sonnet"
//! effort = "high"
//! ```
//!
//! `agent-choices.toml` holds, per agent, the [`AgentChoice`] list its last
//! session reported, so the settings can offer it before a session runs.

use crate::agents::name_of;
use cerbo_core::fsio;
use cerbo_core::rpc::{AgentChoice, AgentChoiceKind, AgentDefaults, AgentKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const DEFAULTS_FILE: &str = "agent-defaults.toml";
pub const CHOICES_FILE: &str = "agent-choices.toml";

#[derive(Debug, Default, Serialize, Deserialize)]
struct Remembered {
    #[serde(default)]
    choices: Vec<AgentChoice>,
}

fn read<T: for<'de> Deserialize<'de> + Default>(file: &Path) -> T {
    // A missing or broken file is no choice: the agent's own defaults.
    std::fs::read_to_string(file).ok().and_then(|text| toml::from_str(&text).ok()).unwrap_or_default()
}

fn write<T: Serialize>(file: &Path, value: &T) -> Result<(), String> {
    let text = toml::to_string(value).map_err(|e| e.to_string())?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fsio::write_atomic_str(file, &text).map_err(|e| format!("{}: {e}", file.display()))
}

fn defaults_path(config_dir: &Path) -> PathBuf {
    config_dir.join(DEFAULTS_FILE)
}

fn choices_path(config_dir: &Path) -> PathBuf {
    config_dir.join(CHOICES_FILE)
}

/// The defaults of `agent`.
pub fn defaults(config_dir: &Path, agent: AgentKind) -> AgentDefaults {
    let all: BTreeMap<String, AgentDefaults> = read(&defaults_path(config_dir));
    all.get(name_of(agent)).cloned().unwrap_or_default()
}

/// Store the defaults of `agent`; empty values mean the agent's own.
pub fn set_defaults(config_dir: &Path, agent: AgentKind, defaults: AgentDefaults) -> Result<AgentDefaults, String> {
    let clean = |v: Option<String>| v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let defaults = AgentDefaults { model: clean(defaults.model), effort: clean(defaults.effort) };
    let file = defaults_path(config_dir);
    let mut all: BTreeMap<String, AgentDefaults> = read(&file);
    if defaults == AgentDefaults::default() {
        all.remove(name_of(agent));
    } else {
        all.insert(name_of(agent).to_string(), defaults.clone());
    }
    write(&file, &all)?;
    Ok(defaults)
}

/// The choices `agent` offered last; `None` before its first session.
pub fn remembered(config_dir: &Path, agent: AgentKind) -> Option<Vec<AgentChoice>> {
    let all: BTreeMap<String, Remembered> = read(&choices_path(config_dir));
    all.get(name_of(agent)).map(|r| r.choices.clone())
}

/// Remember the choices a session of `agent` reported (nothing is written
/// when they are the ones remembered already).
pub fn remember(config_dir: &Path, agent: AgentKind, choices: &[AgentChoice]) -> Result<(), String> {
    let file = choices_path(config_dir);
    let mut all: BTreeMap<String, Remembered> = read(&file);
    // The current value is the session's, not the agent's: keep only the list.
    let choices: Vec<AgentChoice> = choices.iter().map(|c| AgentChoice { current: None, ..c.clone() }).collect();
    if all.get(name_of(agent)).is_some_and(|r| r.choices == choices) {
        return Ok(());
    }
    all.insert(name_of(agent).to_string(), Remembered { choices });
    write(&file, &all)
}

/// The next default to apply: `(option id, value)` of the first kind (model,
/// then effort) whose default is offered and not current yet, after `done`.
pub fn next_default(choices: &[AgentChoice], defaults: &AgentDefaults, done: &[AgentChoiceKind]) -> Option<(String, String)> {
    [(AgentChoiceKind::Model, &defaults.model), (AgentChoiceKind::Effort, &defaults.effort)]
        .into_iter()
        .filter(|(kind, _)| !done.contains(kind))
        .find_map(|(kind, wanted)| {
            let wanted = wanted.as_deref()?;
            let choice = choices.iter().find(|c| c.kind == kind)?;
            let offered = choice.values.iter().any(|v| v.value == wanted);
            (offered && choice.current.as_deref() != Some(wanted)).then(|| (choice.id.clone(), wanted.to_string()))
        })
}

/// The kind of the choice with option id `id`.
pub fn kind_of(choices: &[AgentChoice], id: &str) -> Option<AgentChoiceKind> {
    choices.iter().find(|c| c.id == id).map(|c| c.kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::rpc::ChoiceValue;
    use serde_json::json;

    fn claude_options() -> serde_json::Value {
        json!([
            {"id": "model", "name": "Model", "category": "model", "type": "select", "currentValue": "default",
             "options": [{"value": "default", "name": "Default"}, {"value": "sonnet", "name": "Sonnet", "description": "Most efficient"}]},
            {"id": "effort", "name": "Effort", "category": "thought_level", "type": "select", "currentValue": "default",
             "options": [{"value": "default", "name": "Default"}, {"value": "high", "name": "High"}]},
            {"id": "mode", "name": "Mode", "category": "mode", "type": "select", "currentValue": "auto", "options": []},
            {"id": "fast", "name": "Fast", "category": "speed", "type": "select", "currentValue": "off", "options": []}
        ])
    }

    #[test]
    fn only_model_and_effort_are_choices() {
        let choices = AgentChoice::from_config_options(&claude_options());
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[0].kind, AgentChoiceKind::Model);
        assert_eq!(choices[0].current.as_deref(), Some("default"));
        assert_eq!(
            choices[0].values[1],
            ChoiceValue { value: "sonnet".into(), name: "Sonnet".into(), description: Some("Most efficient".into()) }
        );
        assert_eq!(choices[1].kind, AgentChoiceKind::Effort);
        assert_eq!(choices[1].id, "effort");
    }

    #[test]
    fn grouped_options_are_flattened() {
        let options = json!([{"id": "m", "category": "model", "type": "select", "currentValue": "a",
            "options": [{"group": "g", "name": "G", "options": [{"value": "a", "name": "A"}, {"value": "b", "name": "B"}]}]}]);
        let choices = AgentChoice::from_config_options(&options);
        assert_eq!(choices[0].values.iter().map(|v| v.value.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    }

    #[test]
    fn defaults_apply_model_first_and_only_when_offered() {
        let choices = AgentChoice::from_config_options(&claude_options());
        let defaults = AgentDefaults { model: Some("sonnet".into()), effort: Some("high".into()) };
        assert_eq!(next_default(&choices, &defaults, &[]), Some(("model".into(), "sonnet".into())));
        assert_eq!(next_default(&choices, &defaults, &[AgentChoiceKind::Model]), Some(("effort".into(), "high".into())));
        let gone = AgentDefaults { model: Some("opus-137".into()), effort: None };
        assert_eq!(next_default(&choices, &gone, &[]), None);
    }

    #[test]
    fn defaults_and_choices_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(defaults(dir.path(), AgentKind::Claude), AgentDefaults::default());
        let set = set_defaults(dir.path(), AgentKind::Claude, AgentDefaults { model: Some(" sonnet ".into()), effort: Some(String::new()) }).unwrap();
        assert_eq!(set, AgentDefaults { model: Some("sonnet".into()), effort: None });
        assert_eq!(defaults(dir.path(), AgentKind::Claude), set);
        assert_eq!(defaults(dir.path(), AgentKind::Opencode), AgentDefaults::default());
        let text = std::fs::read_to_string(dir.path().join(DEFAULTS_FILE)).unwrap();
        assert!(text.contains("[claude]") && text.contains("model = \"sonnet\""), "{text}");

        assert_eq!(remembered(dir.path(), AgentKind::Claude), None);
        let choices = AgentChoice::from_config_options(&claude_options());
        remember(dir.path(), AgentKind::Claude, &choices).unwrap();
        let back = remembered(dir.path(), AgentKind::Claude).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].current, None);
        assert_eq!(back[0].values, choices[0].values);
    }
}
