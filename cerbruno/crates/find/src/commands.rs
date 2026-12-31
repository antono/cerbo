//! Finding commands by their names.

use std::cmp::Reverse;

use cerbruno_shell::{Action, Shell};

/// The commands that work now and fit `term`: by name before by another word
/// for it, then the ones run last, then as they are registered.
pub fn find(s: &Shell, term: &str, recent: &[&'static str]) -> Vec<&'static Action> {
    let term = term.trim().to_lowercase();
    let fits = |a: &Action| {
        if (a.label)(s).to_lowercase().contains(&term) {
            return Some(2);
        }
        let other = a.synonyms.iter().any(|w| w.to_lowercase().contains(&term));
        other.then_some(1)
    };
    let mut found: Vec<_> = s
        .actions()
        .filter(|a| !a.hidden && (a.when)(s))
        .filter_map(|a| Some((fits(a)?, a)))
        .collect();
    let age = |a: &Action| recent.iter().position(|id| *id == a.id);
    found.sort_by_key(|(fit, a)| (Reverse(*fit), age(a).unwrap_or(usize::MAX)));
    found.into_iter().map(|(_, a)| a).collect()
}
