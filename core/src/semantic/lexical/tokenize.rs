//! Words of a text as the word index sees them (change `improve-search`,
//! design D3).
//!
//! Text is cut into words at Unicode word boundaries (UAX #29), each word is
//! NFKC-normalised and lowercased, and `ё` becomes `е`. Stop words are
//! dropped. The script decides the stemmer, so no language detection is
//! needed: a word in Cyrillic letters goes to the Snowball Russian stemmer, a
//! word in Latin letters to the Snowball English one. A word holding a digit
//! (`ESP32`, `2026`, `3.5`) is kept whole and unstemmed, and so is a word that
//! mixes scripts or uses another script.

use rust_stemmers::{Algorithm, Stemmer};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

static RUSSIAN: LazyLock<Stemmer> = LazyLock::new(|| Stemmer::create(Algorithm::Russian));
static ENGLISH: LazyLock<Stemmer> = LazyLock::new(|| Stemmer::create(Algorithm::English));

/// Short English stop words: articles, pronouns, auxiliaries, prepositions
/// and conjunctions. Sorted, for the binary search.
const ENGLISH_STOP: &[&str] = &[
    "a", "about", "an", "and", "are", "as", "at", "be", "been", "but", "by", "can", "did", "do", "does", "for",
    "from", "had", "has", "have", "he", "her", "his", "i", "if", "in", "into", "is", "it", "its", "me", "my", "no",
    "not", "of", "on", "or", "our", "she", "so", "than", "that", "the", "their", "them", "then", "there", "these",
    "they", "this", "those", "to", "was", "we", "were", "what", "when", "where", "which", "who", "will", "with",
    "you", "your",
];

/// Short Russian stop words, with `ё` already written as `е`. Sorted, for the
/// binary search.
const RUSSIAN_STOP: &[&str] = &[
    "а", "без", "бы", "был", "была", "были", "было", "быть", "в", "вам", "вас", "во", "вот", "все", "всех", "вы",
    "где", "да", "для", "до", "его", "ее", "если", "есть", "еще", "же", "за", "и", "из", "или", "им", "их", "к",
    "как", "ко", "когда", "кто", "ли", "мне", "мы", "на", "над", "не", "нет", "ни", "но", "о", "об", "он", "она",
    "они", "оно", "от", "по", "под", "при", "с", "со", "так", "также", "там", "то", "тоже", "у", "уже", "что",
    "чтобы", "эти", "это", "этот", "я",
];

/// One word of a text: its index term and where it stands in the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// The term the index stores and the query looks up.
    pub term: String,
    /// Byte offset of the word in the text.
    pub start: usize,
    /// Byte offset just past the word.
    pub end: usize,
}

/// The index terms of `text`, in order, stop words left out.
pub fn terms(text: &str) -> Vec<String> {
    tokens(text).into_iter().map(|t| t.term).collect()
}

/// The words of `text` with their index terms and positions, stop words left
/// out.
pub fn tokens(text: &str) -> Vec<Token> {
    text.unicode_word_indices()
        .filter_map(|(start, word)| {
            let term = term(word)?;
            Some(Token { term, start, end: start + word.len() })
        })
        .collect()
}

/// The index term of one word, or `None` for a stop word or a word without a
/// letter or digit.
pub fn term(word: &str) -> Option<String> {
    let normal: String = word
        .nfkc()
        .flat_map(char::to_lowercase)
        .map(|c| if c == 'ё' { 'е' } else { c })
        .collect();
    if !normal.chars().any(char::is_alphanumeric) {
        return None;
    }
    if normal.chars().any(|c| c.is_numeric()) {
        return Some(normal);
    }
    match script(&normal) {
        Script::Cyrillic if RUSSIAN_STOP.binary_search(&normal.as_str()).is_ok() => None,
        Script::Latin if ENGLISH_STOP.binary_search(&normal.as_str()).is_ok() => None,
        Script::Cyrillic => Some(RUSSIAN.stem(&normal).into_owned()),
        Script::Latin => Some(ENGLISH.stem(&normal).into_owned()),
        Script::Other => Some(normal),
    }
}

/// The script of a word's letters, which picks its stemmer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Cyrillic,
    Latin,
    /// Another script, or letters of more than one.
    Other,
}

fn script(word: &str) -> Script {
    let mut found = None;
    for c in word.chars().filter(|c| c.is_alphabetic()) {
        let this = if ('\u{0400}'..='\u{052F}').contains(&c) {
            Script::Cyrillic
        } else if c.is_ascii_alphabetic() || ('\u{00C0}'..='\u{024F}').contains(&c) {
            Script::Latin
        } else {
            return Script::Other;
        };
        match found {
            None => found = Some(this),
            Some(seen) if seen != this => return Script::Other,
            Some(_) => {}
        }
    }
    // An apostrophe-only word has no letters; `term` has dropped it already.
    found.unwrap_or(Script::Other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_word_lists_are_sorted_for_the_binary_search() {
        for list in [ENGLISH_STOP, RUSSIAN_STOP] {
            assert!(list.windows(2).all(|w| w[0] < w[1]), "{list:?}");
        }
    }

    #[test]
    fn russian_word_forms_share_a_term() {
        assert_eq!(term("анализатора"), term("анализатор"));
        assert_eq!(terms("логического анализатора"), terms("логический анализатор"));
        assert_eq!(term("Анализаторы"), term("анализатор"));
    }

    #[test]
    fn english_word_forms_share_a_term() {
        assert_eq!(term("analyzers"), term("analyzer"));
        assert_eq!(term("Soldering"), term("solder"));
        assert_eq!(terms("logic analyzers"), terms("Logic Analyzer"));
    }

    #[test]
    fn yo_matches_ye_and_case_does_not_matter() {
        assert_eq!(term("ёлка"), term("елка"));
        assert_eq!(term("ЁЛКА"), term("елка"));
        assert_eq!(term("Berlin"), term("BERLIN"));
    }

    #[test]
    fn words_with_digits_are_kept_whole() {
        assert_eq!(terms("ESP32 board"), vec!["esp32".to_string(), term("board").unwrap()]);
        assert_eq!(term("esp32"), Some("esp32".into()));
        assert_eq!(term("2026"), Some("2026".into()));
        assert_eq!(term("137"), Some("137".into()));
        // Full-width letters and digits are folded by NFKC.
        assert_eq!(term("ＥＳＰ３２"), Some("esp32".into()));
    }

    #[test]
    fn stop_words_are_left_out() {
        assert_eq!(terms("the analyzer of the year"), terms("analyzer year"));
        assert_eq!(terms("весы, чтобы взвесить муку"), terms("весы взвесить муку"));
        assert!(terms("и в на").is_empty());
    }

    #[test]
    fn mixed_and_other_scripts_are_not_stemmed() {
        // Latin "c" inside a Cyrillic word: kept as it is.
        assert_eq!(term("пcихология"), Some("пcихология".into()));
        assert_eq!(term("東京"), Some("東京".into()));
    }

    #[test]
    fn tokens_know_where_they_stand() {
        let text = "Мой логический анализатор";
        let tokens = tokens(text);
        assert_eq!(tokens.len(), 3, "{tokens:?}");
        assert_eq!(&text[tokens[2].start..tokens[2].end], "анализатор");
        // Punctuation and symbols are not words.
        assert!(terms("— , . ! ?").is_empty());
    }
}
