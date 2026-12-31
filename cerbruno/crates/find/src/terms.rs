//! The words of a text search in the text it found.

use std::ops::Range;

use crate::titles::{breaks, fold};

/// Where the words of `query` stand in `text`, letters of one alone left out.
pub fn marks(text: &str, query: &str) -> Vec<Range<usize>> {
    let query = fold(query);
    let words = query.split(breaks).filter(|w| w.chars().nth(1).is_some());
    let words: Vec<Vec<char>> = words.map(|w| w.chars().collect()).collect();
    // Folding can change how long a letter is, so compare letter by letter.
    let letters: Vec<(usize, char)> = text
        .char_indices()
        .flat_map(|(at, c)| fold_letter(c).map(move |c| (at, c)))
        .collect();
    let end_of = |i: usize| {
        let (at, _) = letters[i];
        at + text[at..].chars().next().map_or(0, char::len_utf8)
    };
    let mut found: Vec<Range<usize>> = Vec::new();
    for from in 0..letters.len() {
        let here = letters[from..].iter().map(|(_, c)| c);
        let longest = words
            .iter()
            .filter(|w| {
                w.len() <= letters.len() - from && here.clone().zip(*w).all(|(a, b)| a == b)
            })
            .map(Vec::len)
            .max();
        let Some(longest) = longest else { continue };
        let range = letters[from].0..end_of(from + longest - 1);
        match found.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => found.push(range),
        }
    }
    found
}

fn fold_letter(c: char) -> impl Iterator<Item = char> {
    c.to_lowercase().map(|c| if c == 'ё' { 'е' } else { c })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(text: &str, query: &str) -> Vec<String> {
        let found = marks(text, query).into_iter();
        found.map(|r| text[r].to_owned()).collect()
    }

    #[test]
    fn every_word_is_marked_wherever_it_stands() {
        let text = "The boiler was serviced; boilers are old.";
        assert_eq!(
            marked(text, "BOILER serviced a"),
            ["boiler", "serviced", "boiler"]
        );
        assert_eq!(marked("Ёлка и ёлки", "елк"), ["Ёлк", "ёлк"]);
        assert_eq!(marked("banana", "ana"), ["anana"], "what overlaps is one");
        assert!(marked(text, "?").is_empty());
        assert!(marked("", "boiler").is_empty());
        // The lower case of this letter is two characters.
        assert_eq!(marked("İzmir is far", "is"), ["is"]);
    }
}
