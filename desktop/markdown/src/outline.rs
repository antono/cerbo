//! The headings of a page and which one the reader is at.

use crate::doc;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    /// As it reads, without marks.
    pub text: String,
    /// The id that `[x](#id)` links to.
    pub slug: String,
    pub range: Range<usize>,
    /// Zero-based.
    pub line: usize,
    /// In a list or a quote: a link can reach it, the outline leaves it out.
    pub nested: bool,
}

/// What the outline lists: headings of the page itself that have a text.
pub fn listed(headings: &[Heading]) -> impl Iterator<Item = &Heading> {
    headings.iter().filter(|h| !h.nested && !h.text.is_empty())
}

/// The outline of a text that is not rendered, such as the one being written.
pub fn outline(text: &str) -> Vec<Heading> {
    listed(&doc::parse(text, true).headings).cloned().collect()
}

/// How many earlier headings each one is nested under: a page that starts at
/// `##` starts at 0, and a skipped level counts as one step.
pub fn depths<'a>(headings: impl IntoIterator<Item = &'a Heading>) -> Vec<usize> {
    let mut open: Vec<u8> = Vec::new();
    let depth = |h: &Heading| {
        while open.last().is_some_and(|l| *l >= h.level) {
            open.pop();
        }
        open.push(h.level);
        open.len() - 1
    };
    headings.into_iter().map(depth).collect()
}

/// The last of `count` headings whose top is at or above `edge`. `top` must
/// not decrease; it is asked only a few times.
pub fn current(count: usize, top: impl Fn(usize) -> f64, edge: f64) -> Option<usize> {
    let (mut lo, mut hi) = (0, count);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if top(mid) <= edge { lo = mid + 1 } else { hi = mid }
    }
    lo.checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(text: &str) -> Vec<String> {
        outline(text).into_iter().map(|h| h.text).collect()
    }

    fn levels(text: &str) -> Vec<(u8, String)> {
        outline(text).into_iter().map(|h| (h.level, h.text)).collect()
    }

    fn at(text: &str) -> Vec<(u8, usize, usize)> {
        outline(text).into_iter().map(|h| (h.level, h.range.start, h.line)).collect()
    }

    const NONE: [&str; 0] = [];

    #[test]
    fn headings_with_level_place_and_line() {
        let text = "# Plan\n\ntext\n\n## Budget\n## Risks\n";
        assert_eq!(titles(text), ["Plan", "Budget", "Risks"]);
        assert_eq!(at(text), [(1, 0, 0), (2, 14, 4), (2, 24, 5)]);
        let text = "Title\n=====\n\ntext\n\nSection\n-------\nmore\n";
        assert_eq!(at(text), [(1, 0, 0), (2, 19, 5)]);
    }

    #[test]
    fn underlined_headings() {
        let of = |l, t: &str| (l, t.to_string());
        assert_eq!(
            levels("# One\nTwo\n---\n### Three\nFour\n=\n"),
            [of(1, "One"), of(2, "Two"), of(3, "Three"), of(1, "Four")]
        );
        assert_eq!(levels("First line\nsecond line\n===\n"), [of(1, "First line second line")]);
    }

    #[test]
    fn what_only_looks_like_an_underlined_heading() {
        for text in [
            "text\n\n---\n\n===\n",
            "- item\n---\n> quote\n---\n",
            "- item\n  continued\n---\n",
            "- item\ncontinued lazily\n---\n",
            "1. item\n   more\n===\n",
            "- item\n\n  second paragraph\n---\n",
            "> quote\nlazy line\n---\n",
            "<div>\ntext\n---\n",
            "<details>\nsummary\n===\n",
            "<br>\n---\n",
            "```\nNot a title\n=====\n```\n",
        ] {
            assert_eq!(titles(text), NONE, "{text}");
        }
        assert_eq!(titles("<!-- note\nmore\n-->\ntext after\n---\n"), ["text after"]);
    }

    #[test]
    fn a_heading_after_a_list_a_quote_or_html() {
        assert_eq!(titles("<b>Bold</b> title\n---\n"), ["Bold title"]);
        for before in ["- item\n\n", "> quote\n\n", "<div>x</div>\n\n", "- item\n---\n"] {
            assert_eq!(titles(&format!("{before}Title\n---\n")), ["Title"], "{before}");
        }
    }

    #[test]
    fn front_matter_is_no_heading() {
        let text = "---\ntitle: Plan\n# a yaml comment\n---\n# Real\nBody\n---\n";
        assert_eq!(titles(text), ["Real", "Body"]);
        assert_eq!(at(text), [(1, 37, 4), (2, 44, 5)]);
        assert_eq!(at("---\n# Real\n"), [(1, 4, 1)]);
    }

    #[test]
    fn code_empty_headings_and_look_alikes_are_left_out() {
        assert_eq!(titles(""), NONE);
        assert_eq!(titles("just text\n#not-a-heading\n"), NONE);
        assert_eq!(titles("# Real\n```sh\n# comment\n```\n~~~\n## also code\n~~~\n## After"), ["Real", "After"]);
        assert_eq!(titles("````\n```\n# inside\n````\n# out"), ["out"]);
        assert_eq!(titles("## Title ##  \n#\n### \n"), ["Title"]);
        assert_eq!(titles("# C#\n"), ["C#"]);
        assert_eq!(titles("- # in a list\n\n> # in a quote\n"), NONE);
        assert_eq!(at("# One\r\n####### seven\r\n## Two\r\n"), [(1, 0, 0), (2, 22, 2)]);
    }

    #[test]
    fn the_text_is_what_a_reader_sees() {
        assert_eq!(
            titles("## **Notes** on [Berlin](https://x.test) and [[Paris]] :tada:"),
            ["Notes on Berlin and [[Paris]] 🎉"]
        );
    }

    #[test]
    fn nesting() {
        assert_eq!(depths(&outline("## A\n### B\n### C\n## D\n# E\n")), [0, 1, 1, 0, 0]);
        assert_eq!(depths(&outline("# A\n#### B\n## C\n")), [0, 1, 1]);
    }

    #[test]
    fn the_heading_the_reader_is_at() {
        let tops = [0.0, 100.0, 250.0, 900.0];
        let at = |edge| current(tops.len(), |i| tops[i], edge);
        assert_eq!([0.0, 99.0, 100.0, 600.0, 5000.0].map(at), [Some(0), Some(0), Some(1), Some(2), Some(3)]);
        assert_eq!(at(-1.0), None);
        assert_eq!(current(0, |_| 0.0, 137.0), None);
    }
}
