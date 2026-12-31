//! Ranking of a list by what the person types: a port of `filterOptions` in
//! `src/lib/agent/choices.ts`, with its tests. Every word of the query must
//! match some part of an entry, in any order, without case, accents or
//! punctuation.

use super::words::{is_accent, is_word};
use gtk::glib;

/// Entries prepared for searching. Make it once per list and rank on every key.
#[derive(Default)]
pub struct FuzzyIndex(Vec<Entry>);

struct Entry {
    /// Each field in lower case without accents.
    fields: Vec<String>,
    words: Vec<String>,
    /// All words without spaces, so `gpt5` finds `gpt-5`.
    joined: String,
}

fn plain(text: &str) -> String {
    let split = glib::normalize(text.replace('\0', " "), glib::NormalizeMode::All);
    split.chars().filter(|c| !is_accent(*c)).flat_map(char::to_lowercase).collect()
}

fn words(plain: &str) -> impl Iterator<Item = &str> {
    // An underscore is a letter of a word for the diff, a gap for a search.
    plain.split(|c| !is_word(c) || c == '_').filter(|w| !w.is_empty())
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut rest = haystack.chars();
    needle.chars().all(|c| rest.any(|h| h == c))
}

impl Entry {
    fn new<S: AsRef<str>>(fields: impl IntoIterator<Item = S>) -> Self {
        let fields: Vec<String> = fields.into_iter().map(|f| plain(f.as_ref())).collect();
        let words: Vec<String> = fields.iter().flat_map(|f| words(f)).map(str::to_owned).collect();
        Self { joined: words.concat(), fields, words }
    }

    /// 4 a whole word, 3 the start of one, 2 inside one or across several, 1
    /// its letters in this order (a typo like `deepsek`), 0 nothing.
    fn score(&self, word: &str) -> u32 {
        let best = self.words.iter().map(|w| match w.find(word) {
            Some(0) if w.len() == word.len() => 4,
            Some(0) => 3,
            Some(_) => 2,
            None => 0,
        });
        match best.max().unwrap_or(0) {
            0 if self.joined.contains(word) => 2,
            0 if word.chars().nth(1).is_some() && is_subsequence(word, &self.joined) => 1,
            score => score,
        }
    }
}

impl FuzzyIndex {
    /// Each entry is its fields: the label first, then an id, a hint.
    pub fn new<F, S>(entries: impl IntoIterator<Item = F>) -> Self
    where
        F: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Self(entries.into_iter().map(Entry::new).collect())
    }

    /// The places of the entries that match, best first and otherwise in their
    /// order; all of them for an empty query. For each word only the tightest
    /// kind of match in the list counts: a whole word `go` leaves out `google`.
    pub fn rank(&self, query: &str) -> Vec<usize> {
        let query = plain(query.trim());
        if query.is_empty() {
            return (0..self.0.len()).collect();
        }
        let wanted: Vec<&str> = words(&query).collect();
        if wanted.is_empty() {
            // Punctuation only: look for it as it is.
            let has = |e: &Entry| e.fields.iter().any(|f| f.contains(&query));
            return (0..self.0.len()).filter(|i| has(&self.0[*i])).collect();
        }
        let scores: Vec<Vec<u32>> = wanted.iter().map(|w| self.0.iter().map(|e| e.score(w)).collect()).collect();
        let best: Vec<u32> = scores.iter().map(|s| s.iter().copied().max().unwrap_or(0)).collect();
        if best.contains(&0) {
            return Vec::new();
        }
        let joined = wanted.concat();
        let mut found: Vec<(u32, usize)> = Vec::new();
        for (i, entry) in self.0.iter().enumerate() {
            if scores.iter().zip(&best).any(|(s, best)| s[i] < *best) {
                continue;
            }
            // The label and the id; a hint is prose.
            let names = || entry.fields.iter().take(2);
            let whole = if names().any(|f| *f == query) {
                10
            } else if names().any(|f| f.starts_with(&query)) {
                3
            } else {
                0
            };
            found.push((best.iter().sum::<u32>() + whole + u32::from(entry.joined.contains(&joined)), i));
        }
        found.sort_by_key(|(score, i)| (std::cmp::Reverse(*score), *i));
        found.into_iter().map(|(_, i)| i).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_model_by_service_and_name_in_any_order_with_typos() {
        let all = [
            ("deepseek/deepseek-v4.1-flash", "DeepSeek / DeepSeek V4.1 Flash"),
            ("google-vertex/deepseek-v4.1-flash", "Vertex / DeepSeek V4.1 Flash"),
            ("openrouter/deepseek/deepseek-v4.1-flash", "OpenRouter / DeepSeek V4.1 Flash"),
            ("opencode/deepseek-v4.1-flash", "OpenCode / DeepSeek V4.1 Flash"),
            ("opencode-go/deepseek-v4.1-flash", "OpenCode Go / DeepSeek V4.1 Flash"),
            ("opencode-go/claude-sonnet-5", "OpenCode Go / Claude Sonnet 5"),
            ("openai/gpt-5", "OpenAI / GPT-5"),
        ];
        let index = FuzzyIndex::new(all.iter().map(|(id, name)| [*name, *id]));
        for (query, wanted) in [
            ("go deepseek", &[4][..]),
            ("deeps go", &[4]),
            ("deepsek go", &[4]),
            ("go claude", &[5]),
            ("router deep", &[2]),
            ("gpt5", &[6]),
            ("open go", &[4, 5]),
            ("deepseek", &[0, 1, 2, 3, 4]),
            ("nothing-like-this", &[]),
            ("  ", &[0, 1, 2, 3, 4, 5, 6]),
        ] {
            assert_eq!(index.rank(query), wanted, "{query}");
        }
    }

    #[test]
    fn ignores_case_and_accents_in_every_script() {
        let index = FuzzyIndex::new([["Über München"], ["Мой йогурт"], ["हिन्दी नोट"], ["会议记录"], ["C++"]]);
        for (query, wanted) in
            [("uber", 0), ("MÜNCHEN", 0), ("йог", 1), ("иогурт", 1), ("हिन्दी", 2), ("记录", 3), ("++", 4)]
        {
            assert_eq!(index.rank(query), [wanted], "{query}");
        }
    }

    #[test]
    fn a_whole_name_comes_first() {
        let index = FuzzyIndex::new([["Notes 137"], ["Notes"], ["My Notes"]]);
        assert_eq!(index.rank("notes"), [1, 0, 2]);
    }
}
