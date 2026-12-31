//! A change of the text as a value, so that it can be tested without a buffer.

use std::ops::Range;

/// Replacements in the order of the text, none overlapping, in bytes of the
/// text before; and the selection after them, in bytes of the text after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub changes: Vec<(Range<usize>, String)>,
    pub select: Range<usize>,
}

impl Edit {
    pub fn one(at: Range<usize>, text: impl Into<String>, caret: usize) -> Self {
        Self { changes: vec![(at, text.into())], select: caret..caret }
    }

    #[cfg(test)]
    pub fn apply(&self, text: &str) -> (String, Range<usize>) {
        let mut out = text.to_string();
        for (range, new) in self.changes.iter().rev() {
            out.replace_range(range.clone(), new);
        }
        (out, self.select.clone())
    }
}

/// The smallest replacement that turns `old` into `new`; `None` for the same
/// text. The rest keeps its caret, marks and tags.
pub fn middle(old: &str, new: &str) -> Option<(Range<usize>, String)> {
    if old == new {
        return None;
    }
    let common = |a: &mut dyn Iterator<Item = (char, char)>| -> usize {
        a.take_while(|(x, y)| x == y).map(|(x, _)| x.len_utf8()).sum()
    };
    let mut start = common(&mut old.chars().zip(new.chars()));
    // Not between `\r` and `\n`: a text buffer takes them as one line end.
    if old[..start].ends_with('\r') {
        start -= 1;
    }
    let (a, b) = (&old[start..], &new[start..]);
    let mut end = common(&mut a.chars().rev().zip(b.chars().rev()));
    if a[a.len() - end..].starts_with('\n') {
        end -= 1;
    }
    Some((start..old.len() - end, b[..b.len() - end].to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_middle_is_replaced() {
        assert_eq!(middle("same", "same"), None);
        assert_eq!(middle("one two three", "one 2 three"), Some((4..7, "2".into())));
        assert_eq!(middle("aa", "aaa"), Some((2..2, "a".into())));
        assert_eq!(middle("aaa", "a"), Some((1..3, "".into())));
        assert_eq!(middle("", "137"), Some((0..0, "137".into())));
        assert_eq!(middle("grün", "grau"), Some((2..5, "au".into())));
    }

    #[test]
    fn a_line_end_is_not_torn() {
        for (old, new) in [("a\r\nb", "a\rb"), ("a\rb", "a\r\nb"), ("a\nb", "a\r\nb")] {
            let (range, text) = middle(old, new).unwrap();
            assert!(!(old[..range.start].ends_with('\r')), "{old:?}");
            assert_eq!(format!("{}{text}{}", &old[..range.start], &old[range.end..]), new);
        }
    }
}
