//! The models and effort levels an agent offers.

use cerbo_core::rpc::{AgentChoice, AgentChoiceKind, AgentOptionsInfo, ChoiceValue};
use cerbo_ui::widgets::Choice;

/// The id of the entry that leaves the choice to the agent.
pub const AGENT_DEFAULT: &str = ":agent-default";
const AGENT_DEFAULT_LABEL: &str = "Agent's default";

pub fn of_kind(choices: &[AgentChoice], kind: AgentChoiceKind) -> Option<&AgentChoice> {
    choices.iter().find(|c| c.kind == kind)
}

/// The id shows under a name that differs, so that both can be searched.
fn entry(v: &ChoiceValue) -> Choice {
    let detail = v.description.clone().or_else(|| (v.name != v.value).then(|| v.value.clone()));
    Choice { id: v.value.clone(), label: v.name.clone(), detail, icon: None }
}

/// The entries for a running session; the current value is there even when the
/// agent does not list it.
pub fn of_session(choice: &AgentChoice) -> Vec<Choice> {
    let mut all: Vec<Choice> = choice.values.iter().map(entry).collect();
    if let Some(current) = choice.current.as_ref().filter(|c| all.iter().all(|e| e.id != **c)) {
        all.insert(0, Choice::new(current, current));
    }
    all
}

pub fn stored(info: &AgentOptionsInfo, kind: AgentChoiceKind) -> Option<&String> {
    match kind {
        AgentChoiceKind::Model => info.defaults.model.as_ref(),
        AgentChoiceKind::Effort => info.defaults.effort.as_ref(),
    }
}

/// The entries for new sessions: the agent's own first; a stored value it no
/// longer offers stays.
pub fn of_settings(info: &AgentOptionsInfo, kind: AgentChoiceKind) -> Vec<Choice> {
    let offered = of_kind(&info.choices, kind);
    let mut all = vec![Choice::new(AGENT_DEFAULT, AGENT_DEFAULT_LABEL)];
    all.extend(offered.iter().flat_map(|c| &c.values).map(entry));
    if let Some(kept) = stored(info, kind).filter(|s| all.iter().all(|e| e.id != **s)) {
        all.push(Choice::new(kept, kept).detail("Not offered by the agent now"));
    }
    all
}

/// What is stored for an entry: nothing for the agent's own default.
pub fn to_store(id: &str) -> Option<String> {
    (id != AGENT_DEFAULT && !id.is_empty()).then(|| id.into())
}

/// The label of the entry with this id.
pub fn label<'a>(all: &'a [Choice], id: &str) -> Option<&'a str> {
    all.iter().find(|c| c.id == id).map(|c| c.label.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn model(current: &str) -> AgentChoice {
        serde_json::from_value(json!({"id": "model", "kind": "model", "current": current, "values": [
            {"value": "default", "name": "Default (recommended)", "description": "Opus"},
            {"value": "sonnet", "name": "Sonnet"},
            {"value": "x/model-137", "name": "Model 137"},
        ]}))
        .unwrap()
    }

    #[test]
    fn a_session_lists_its_current_value_always() {
        let all = of_session(&model("sonnet"));
        assert_eq!(all[2], Choice::new("x/model-137", "Model 137").detail("x/model-137"));
        assert_eq!(all[0].detail.as_deref(), Some("Opus"));
        assert_eq!(of_session(&model("gone"))[0], Choice::new("gone", "gone"));
        assert_eq!(label(&all, "sonnet"), Some("Sonnet"));
    }

    #[test]
    fn settings_start_with_the_agents_default() {
        let info: AgentOptionsInfo =
            serde_json::from_value(json!({"choices": [model("sonnet")], "defaults": {"model": "old-137"}, "known": true}))
                .unwrap();
        let ids: Vec<_> = of_settings(&info, AgentChoiceKind::Model).into_iter().map(|c| c.id).collect();
        assert_eq!(ids, [AGENT_DEFAULT, "default", "sonnet", "x/model-137", "old-137"]);
        assert_eq!(of_settings(&info, AgentChoiceKind::Effort).len(), 1);
        assert_eq!(stored(&info, AgentChoiceKind::Model).map(String::as_str), Some("old-137"));
        assert_eq!(to_store(AGENT_DEFAULT), None);
        assert_eq!(to_store("sonnet"), Some("sonnet".into()));
    }
}
