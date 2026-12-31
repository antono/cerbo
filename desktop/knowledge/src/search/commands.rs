//! Which actions the palette lists, and in which order.

use cerbo_ui::actions::{Action, ActionEnv};

/// 2 when the label holds the term, 1 when only another word for it does.
fn rank(action: &Action, env: &ActionEnv, term: &str) -> u8 {
    if action.label(env).to_lowercase().contains(term) {
        2
    } else if action.synonyms.iter().any(|s| s.to_lowercase().contains(term)) {
        1
    } else {
        0
    }
}

/// The actions that apply now and match: by label first, then those run
/// lately (`recent`, the last one first), then in the order of the registry.
pub fn matching(term: &str, actions: &[Action], env: &ActionEnv, recent: &[&str]) -> Vec<Action> {
    let term = term.trim().to_lowercase();
    let mut found: Vec<(u8, &Action)> = actions
        .iter()
        .filter(|a| !a.hidden && a.available(env))
        .map(|a| (rank(a, env, &term), a))
        .filter(|(rank, _)| *rank > 0)
        .collect();
    let recency = |a: &Action| recent.iter().position(|id| *id == a.id).unwrap_or(usize::MAX);
    found.sort_by_key(|(rank, a)| (std::cmp::Reverse(*rank), recency(a)));
    found.into_iter().map(|(_, a)| a.clone()).collect()
}

/// Put an action in front of those run lately.
pub fn note_run(recent: &mut Vec<&'static str>, id: &'static str) {
    recent.retain(|r| *r != id);
    recent.insert(0, id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::vault::Vault;
    use cerbo_ui::actions::ActionRegistry;
    use cerbo_ui::{AppState, Shown};

    fn state() -> AppState {
        let vault = Vault { id: "vault-137".into(), name: "V".into(), path: "/v.cerbo".into(), is_auto: false };
        AppState {
            vault: Some(vault.id.clone()),
            vaults: vec![vault],
            shown: Some(Shown { uuid: "page-137".into(), viewer: None, temporary: false, edit_title: false }),
            ..Default::default()
        }
    }

    fn found(term: &str, state: &AppState, dark: bool, recent: &[&str]) -> Vec<(&'static str, String)> {
        let env = ActionEnv { state, zoom: 1.0, dark };
        let actions = ActionRegistry::standard().all();
        matching(term, &actions, &env, recent).iter().map(|a| (a.id, a.label(&env))).collect()
    }

    fn ids(term: &str, state: &AppState, recent: &[&str]) -> Vec<&'static str> {
        found(term, state, false, recent).into_iter().map(|(id, _)| id).collect()
    }

    #[test]
    fn nothing_typed_lists_all_that_apply_but_not_the_palette_itself() {
        let listed = ids("", &state(), &[]);
        assert!(!listed.contains(&"search.commands"));
        for id in ["search.pages", "search.clearHistory", "sparql.console", "panel.right.links", "page.rename"] {
            assert!(listed.contains(&id), "{id}");
        }
        assert!(!listed.contains(&"nav.back"), "there is nowhere to go back to");
        assert!(!listed.contains(&"git.commit"), "the vault has no git");
    }

    #[test]
    fn what_needs_a_page_or_a_vault_is_left_out_without_one() {
        let listed = ids("", &AppState::default(), &[]);
        for id in ["page.rename", "page.move", "page.delete", "folder.new", "page.new"] {
            assert!(!listed.contains(&id), "{id}");
        }
        assert!(listed.contains(&"vault.add"));
    }

    #[test]
    fn labels_match_before_other_words() {
        assert_eq!(ids("SPARQL", &state(), &[]), ["sparql.console"]);
        assert_eq!(ids("directory", &state(), &[]), ["folder.new"]);
        let folder = ids("folder", &state(), &[]);
        assert_eq!(folder[0], "folder.new");
        assert!(folder.contains(&"page.move"));
        assert!(ids("zzz137", &state(), &[]).is_empty());
    }

    #[test]
    fn a_label_follows_the_state() {
        assert_eq!(found("dark", &state(), false, &[])[0].1, "Dark Style");
        assert_eq!(found("light", &state(), true, &[])[0].1, "Light Style");
        for term in ["theme", "dark", "light"] {
            assert!(ids(term, &state(), &[]).contains(&"theme.toggle"), "{term}");
        }
    }

    #[test]
    fn what_ran_lately_comes_first() {
        let mut recent = Vec::new();
        for id in ["theme.toggle", "folder.new", "theme.toggle"] {
            note_run(&mut recent, id);
        }
        assert_eq!(recent, ["theme.toggle", "folder.new"]);
        assert_eq!(ids("", &state(), &recent)[..2], ["theme.toggle", "folder.new"]);
    }
}
