//! Heading ids as GitHub makes them, for links such as `[x](#section-137)`.

use std::collections::HashMap;
use unicode_normalization::char::is_combining_mark;

/// The id of one heading, without the number that tells repeats apart.
pub fn slug(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c if c.is_alphanumeric() || is_combining_mark(c) => Some(c),
            _ => None,
        })
        .collect()
}

/// Gives the headings of one page their ids: repeats get `-1`, `-2`.
#[derive(Default)]
pub struct Slugger(HashMap<String, usize>);

impl Slugger {
    pub fn slug(&mut self, text: &str) -> String {
        let base = slug(text);
        let mut id = base.clone();
        while self.0.contains_key(&id) {
            let n = self.0.entry(base.clone()).or_default();
            *n += 1;
            id = format!("{base}-{n}");
        }
        self.0.insert(id.clone(), 0);
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn punctuation_goes_and_letters_of_every_script_stay() {
        assert_eq!(slug("Zürich: Nord & 137!"), "zürich-nord--137");
        assert_eq!(slug("Привет, мир"), "привет-мир");
        assert_eq!(slug("a_b-c"), "a_b-c");
    }

    #[test]
    fn repeats_are_numbered_and_never_collide() {
        let mut s = Slugger::default();
        assert_eq!(["Same", "Same", "Same 1", "Same"].map(|t| s.slug(t)), ["same", "same-1", "same-1-1", "same-2"]);
    }
}
