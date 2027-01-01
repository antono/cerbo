//! The model and effort an agent offers, and the search in a long list of
//! models.

use cerbo_core::rpc::{AgentChoice, AgentChoiceKind, AgentDefaults, AgentOptionsInfo, ChoiceValue};
use uuid::Uuid;

/// The most rows of a list; the search finds the rest.
pub const ROWS: usize = 200;

/// About a stored default that is no longer in the agent's list.
pub const NOT_OFFERED: &str = "Not offered by the agent now";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    /// Empty for the agent's own default.
    pub value: String,
    pub label: String,
    pub hint: Option<String>,
}

impl Choice {
    fn of(value: &ChoiceValue) -> Choice {
        // The id helps to find a model whose name says something else.
        let id = (value.name != value.value).then(|| value.value.clone());
        Choice {
            value: value.value.clone(),
            label: value.name.clone(),
            hint: value.description.clone().or(id),
        }
    }

    fn unlisted(value: &str, hint: Option<&str>) -> Choice {
        Choice {
            value: value.to_owned(),
            label: value.to_owned(),
            hint: hint.map(str::to_owned),
        }
    }
}

pub fn of_kind(choices: &[AgentChoice], kind: AgentChoiceKind) -> Option<&AgentChoice> {
    choices.iter().find(|c| c.kind == kind)
}

/// What a session can be set to. The current value is there even if the agent
/// does not list it.
pub fn for_session(choice: &AgentChoice) -> Vec<Choice> {
    let mut list: Vec<_> = choice.values.iter().map(Choice::of).collect();
    if let Some(current) = &choice.current
        && !list.iter().any(|c| c.value == *current)
    {
        list.insert(0, Choice::unlisted(current, None));
    }
    list
}

/// What new sessions can start with: the agent's default first. A stored value
/// the agent no longer lists stays.
pub fn for_settings(info: &AgentOptionsInfo, kind: AgentChoiceKind) -> Vec<Choice> {
    let mut list = vec![Choice {
        label: "Agent's default".to_owned(),
        ..Choice::default()
    }];
    if let Some(choice) = of_kind(&info.choices, kind) {
        list.extend(choice.values.iter().map(Choice::of));
    }
    let stored = stored(&info.defaults, kind);
    if !stored.is_empty() && !list.iter().any(|c| c.value == stored) {
        list.push(Choice::unlisted(stored, Some(NOT_OFFERED)));
    }
    list
}

/// The stored default, or nothing for the agent's own.
pub fn stored(defaults: &AgentDefaults, kind: AgentChoiceKind) -> &str {
    let value = match kind {
        AgentChoiceKind::Model => &defaults.model,
        AgentChoiceKind::Effort => &defaults.effort,
    };
    value.as_deref().unwrap_or_default()
}

/// `defaults` with one of them changed; an empty value is the agent's own.
pub fn with(mut defaults: AgentDefaults, kind: AgentChoiceKind, value: &str) -> AgentDefaults {
    let value = (!value.is_empty()).then(|| value.to_owned());
    match kind {
        AgentChoiceKind::Model => defaults.model = value,
        AgentChoiceKind::Effort => defaults.effort = value,
    }
    defaults
}

// ── Search ───────────────────────────────────────────────────────────────────

/// Lower case, and Latin letters without their accents.
fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{300}'..='\u{36f}' => {}
            '\u{c0}'..='\u{24f}' if c.is_alphabetic() => {
                folded += &cerbo_core::slug::slugify(c.encode_utf8(&mut [0; 4]), Uuid::nil());
            }
            _ => folded.extend(c.to_lowercase()),
        }
    }
    folded
}

fn words(folded: &str) -> impl Iterator<Item = &str> {
    let words = folded.split(|c: char| !c.is_alphanumeric());
    words.filter(|w| !w.is_empty())
}

/// The folded texts of a choice.
struct Entry {
    /// Label, value and hint.
    fields: [String; 3],
    /// All words without anything between them.
    joined: String,
}

impl Entry {
    fn new(choice: &Choice) -> Entry {
        let hint = choice.hint.as_deref().unwrap_or_default();
        let fields = [&choice.label, &choice.value, hint].map(fold);
        let joined = fields.iter().flat_map(|f| words(f)).collect();
        Entry { fields, joined }
    }

    /// How well a word of the query matches: 4 is a whole word, 3 the start of
    /// one, 2 inside one or across several (`gpt5` finds `gpt-5`), 1 its letters
    /// in this order (`deepsek`), 0 not at all.
    fn score(&self, word: &str) -> u32 {
        let score = |w: &str| {
            if w == word {
                4
            } else if w.starts_with(word) {
                3
            } else if w.contains(word) {
                2
            } else {
                0
            }
        };
        let mine = self.fields.iter().flat_map(|f| words(f));
        match mine.map(score).max().unwrap_or(0) {
            0 if self.joined.contains(word) => 2,
            0 if word.chars().count() > 1 && in_order(word, &self.joined) => 1,
            best => best,
        }
    }

    /// More for a choice that is or begins with the whole query.
    fn bonus(&self, query: &str, joined_query: &str) -> u32 {
        let names = &self.fields[..2];
        let whole = if names.iter().any(|name| name == query) {
            10
        } else if names.iter().any(|name| name.starts_with(query)) {
            3
        } else {
            0
        };
        whole + u32::from(self.joined.contains(joined_query))
    }
}

fn in_order(letters: &str, text: &str) -> bool {
    let mut text = text.chars();
    letters.chars().all(|letter| text.any(|c| c == letter))
}

/// The positions of the choices every word of `query` matches, the best first.
/// Only the tightest matches of a word count, so `go` does not bring every
/// `google` when there is a word "Go".
pub fn search(choices: &[Choice], query: &str) -> Vec<usize> {
    let query = fold(query.trim());
    if query.is_empty() {
        return (0..choices.len()).collect();
    }
    let entries: Vec<_> = choices.iter().map(Entry::new).collect();
    let asked: Vec<_> = words(&query).collect();
    if asked.is_empty() {
        let has = |e: &Entry| e.fields.iter().any(|f| f.contains(&query));
        return (0..entries.len()).filter(|&i| has(&entries[i])).collect();
    }
    let mut kept: Vec<_> = (0..entries.len()).map(|i| (i, 0)).collect();
    for word in &asked {
        let scores: Vec<_> = entries.iter().map(|e| e.score(word)).collect();
        let best = scores.iter().copied().max().unwrap_or(0);
        if best == 0 {
            return Vec::new();
        }
        kept.retain(|&(i, _)| scores[i] == best);
        for (_, sum) in &mut kept {
            *sum += best;
        }
    }
    let joined = asked.concat();
    for (i, sum) in &mut kept {
        *sum += entries[*i].bonus(&query, &joined);
    }
    kept.sort_by_key(|&(_, sum)| std::cmp::Reverse(sum));
    kept.into_iter().map(|(i, _)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(value: &str, name: &str) -> ChoiceValue {
        ChoiceValue {
            value: value.into(),
            name: name.into(),
            description: None,
        }
    }

    fn model(current: Option<&str>, values: Vec<ChoiceValue>) -> AgentChoice {
        AgentChoice {
            id: "model".into(),
            kind: AgentChoiceKind::Model,
            current: current.map(str::to_owned),
            values,
        }
    }

    fn some_models(current: &str) -> AgentChoice {
        let mut best = value("default", "Default (recommended)");
        best.description = Some("Opus".into());
        let values = vec![
            best,
            value("sonnet", "Sonnet"),
            value("x/model-137", "Model 137"),
        ];
        model(Some(current), values)
    }

    fn values(choices: &[Choice]) -> Vec<&str> {
        choices.iter().map(|c| c.value.as_str()).collect()
    }

    #[test]
    fn a_session_offers_what_the_agent_lists_and_what_is_set() {
        let list = for_session(&some_models("sonnet"));
        assert_eq!(values(&list), ["default", "sonnet", "x/model-137"]);
        let hints: Vec<_> = list.iter().map(|c| c.hint.as_deref()).collect();
        assert_eq!(hints, [Some("Opus"), Some("sonnet"), Some("x/model-137")]);
        let odd = for_session(&some_models("gone"));
        assert_eq!(odd[0], Choice::unlisted("gone", None));
    }

    #[test]
    fn the_settings_begin_with_the_agents_default_and_keep_what_is_stored() {
        let kind = AgentChoiceKind::Model;
        let info = AgentOptionsInfo {
            choices: vec![some_models("sonnet")],
            defaults: with(AgentDefaults::default(), kind, "old-137"),
            known: true,
        };
        let list = for_settings(&info, kind);
        let expected = ["", "default", "sonnet", "x/model-137", "old-137"];
        assert_eq!(values(&list), expected);
        assert_eq!(list[0].label, "Agent's default");
        assert_eq!(list[4].hint.as_deref(), Some(NOT_OFFERED));
        assert_eq!(stored(&info.defaults, kind), "old-137");
        assert_eq!(for_settings(&info, AgentChoiceKind::Effort).len(), 1);
        let none = with(info.defaults, kind, "");
        assert_eq!(none, AgentDefaults::default());
    }

    #[test]
    fn a_search_looks_at_the_name_the_id_and_the_hint() {
        let list = for_session(&some_models("sonnet"));
        assert_eq!(search(&list, "137"), [2]);
        assert_eq!(search(&list, "opus"), [0]);
        assert_eq!(search(&list, "  "), [0, 1, 2]);
        assert_eq!(search(&list, "("), [0]);
        let accents = [Choice::unlisted("Étude Größe", None)];
        assert_eq!(search(&accents, "etude grosse"), [0]);
        assert_eq!(search(&accents, "E\u{301}TUDE"), [0]);
    }

    #[test]
    fn a_search_takes_words_in_any_order_and_forgives_typos() {
        let list = for_session(&model(
            None,
            vec![
                value(
                    "deepseek/deepseek-v4.1-flash",
                    "DeepSeek / DeepSeek V4.1 Flash",
                ),
                value(
                    "google-vertex/deepseek-v4.1-flash",
                    "Vertex / DeepSeek V4.1 Flash",
                ),
                value(
                    "openrouter/deepseek/deepseek-v4.1-flash",
                    "OpenRouter / DeepSeek V4.1 Flash",
                ),
                value(
                    "opencode/deepseek-v4.1-flash",
                    "OpenCode / DeepSeek V4.1 Flash",
                ),
                value(
                    "opencode-go/deepseek-v4.1-flash",
                    "OpenCode Go / DeepSeek V4.1 Flash",
                ),
                value(
                    "opencode-go/claude-sonnet-5",
                    "OpenCode Go / Claude Sonnet 5",
                ),
                value("openai/gpt-5", "OpenAI / GPT-5"),
            ],
        ));
        let found = |query: &str| search(&list, query);
        assert_eq!(found("go deepseek"), [4]);
        assert_eq!(found("deeps go"), [4]);
        assert_eq!(found("deepsek go"), [4]);
        assert_eq!(found("go claude"), [5]);
        assert_eq!(found("router deep"), [2]);
        assert_eq!(found("gpt5"), [6]);
        assert_eq!(found("open go"), [4, 5]);
        assert_eq!(found("deepseek"), [0, 1, 2, 3, 4]);
        assert!(found("nothing-like-this").is_empty());
    }
}
