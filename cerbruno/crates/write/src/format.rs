//! Changes of the Markdown that a button or a key makes for the person:
//! formatting, lists that go on, indentation.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

/// One undo step: what is replaced, by what, and the selection after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub range: Range<usize>,
    pub with: String,
    pub select: (usize, usize),
}

/// A button of the format toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Wrap(&'static str),
    Lines(&'static str),
    Link,
    Indent,
    Outdent,
}

impl Format {
    pub fn change(self, text: &str, selection: (usize, usize)) -> Change {
        match self {
            Format::Wrap(mark) => wrap(text, selection, mark),
            Format::Lines(prefix) => prefix_lines(text, selection, prefix),
            Format::Link => link(text, selection),
            Format::Indent => indent(text, selection),
            Format::Outdent => outdent(text, selection),
        }
    }
}

/// Put `mark` around the selection, or take it away when it is there.
fn wrap(text: &str, (from, to): (usize, usize), mark: &str) -> Change {
    let len = mark.len();
    if is_marked(&text[..from], &text[to..], mark) {
        return Change {
            range: from - len..to + len,
            with: text[from..to].to_owned(),
            select: (from - len, to - len),
        };
    }
    Change {
        range: from..to,
        with: format!("{mark}{}{mark}", &text[from..to]),
        select: (from + len, to + len),
    }
}

/// Whether what stands between `before` and `after` has the `mark`. Bold and
/// italic share a character: one star is italic, two are bold, three are both.
fn is_marked(before: &str, after: &str, mark: &str) -> bool {
    let is_star = |b: &u8| *b == b'*';
    let left = before.bytes().rev().take_while(is_star).count();
    let right = after.bytes().take_while(is_star).count();
    let stars = left.min(right);
    match mark {
        "*" => stars % 2 == 1,
        "**" => stars >= 2,
        _ => before.ends_with(mark) && after.starts_with(mark),
    }
}

/// `[selection]()` with the caret in the parentheses.
fn link(text: &str, (from, to): (usize, usize)) -> Change {
    let with = format!("[{}]()", &text[from..to]);
    let caret = from + with.len() - 1;
    Change {
        range: from..to,
        with,
        select: (caret, caret),
    }
}

/// The lines the selection touches, without the last break.
fn lines(text: &str, (from, to): (usize, usize)) -> Range<usize> {
    let start = text[..from].rfind('\n').map_or(0, |i| i + 1);
    let end = text[to..].find('\n').map_or(text.len(), |i| to + i);
    start..end
}

/// Change every line of the selection. `f` gives how many bytes to take from
/// the line's start and what to put there.
fn each_line(
    text: &str,
    selection: (usize, usize),
    f: impl Fn(&str) -> (usize, &'static str),
) -> Change {
    let range = lines(text, selection);
    let mut with = String::new();
    let mut select = selection;
    let mut at = range.start;
    for (i, line) in text[range.clone()].split('\n').enumerate() {
        if i > 0 {
            with.push('\n');
        }
        let (taken, put) = f(line);
        with.push_str(put);
        with.push_str(&line[taken..]);
        // An end of the selection stays at its character.
        let moved = |old: usize, new: usize| match old {
            _ if old >= at + taken => new + put.len() - taken,
            _ if old > at => new - (old - at),
            _ => new,
        };
        if selection.0 >= at {
            select.0 = moved(selection.0, select.0);
        }
        if selection.1 >= at {
            select.1 = moved(selection.1, select.1);
        }
        at += line.len() + 1;
    }
    Change {
        range,
        with,
        select,
    }
}

/// Put `prefix` before every line, or take it away when every line has it.
fn prefix_lines(text: &str, selection: (usize, usize), prefix: &'static str) -> Change {
    let all = text[lines(text, selection)]
        .split('\n')
        .all(|line| line.starts_with(prefix));
    each_line(text, selection, |_| match all {
        true => (prefix.len(), ""),
        false => (0, prefix),
    })
}

const INDENT: &str = "  ";

fn indent(text: &str, selection: (usize, usize)) -> Change {
    each_line(text, selection, |_| (0, INDENT))
}

fn outdent(text: &str, selection: (usize, usize)) -> Change {
    each_line(text, selection, |line| match line.as_bytes() {
        [b'\t', ..] => (1, ""),
        [b' ', b' ', ..] => (2, ""),
        [b' ', ..] => (1, ""),
        _ => (0, ""),
    })
}

/// Quote marks, the marker of an item and the box of a task.
static MARKUP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^((?:\s*>)*\s*)(?:([-*+]|(\d{1,9})([.)]))(\s+)(\[[ xX]\]\s+)?)?")
        .expect("a valid pattern")
});

/// What Enter does in a list or a quote: the next line goes on with it, and an
/// empty item ends it. `None` where Enter is only a line break.
pub fn enter(text: &str, caret: usize) -> Option<Change> {
    let line = lines(text, (caret, caret));
    let content = &text[line.clone()];
    let marks = MARKUP.captures(content)?;
    let part = |i: usize| marks.get(i).map_or("", |m| m.as_str());
    let (quote, marker) = (part(1), part(2));
    let whole = part(0).len();
    if (marker.is_empty() && !quote.contains('>')) || caret < line.start + whole {
        return None;
    }
    if content[whole..].trim().is_empty() {
        // Nothing was written here: leave the list, and then the quote.
        let kept = if marker.is_empty() { "" } else { quote };
        let kept = if kept.contains('>') { kept } else { "" };
        let caret = line.start + kept.len();
        return Some(Change {
            range: line,
            with: kept.to_owned(),
            select: (caret, caret),
        });
    }
    let number: Option<u64> = part(3).parse().ok();
    let next = match number {
        Some(n) => format!("{}{}", n + 1, part(4)),
        None => marker.to_owned(),
    };
    let task = if part(6).is_empty() { "" } else { "[ ] " };
    let mut with = format!("\n{quote}{next}{}{task}", part(5));
    let caret_after = caret + with.len();
    // The items after it count on.
    let mut end = caret;
    if let Some(n) = number {
        let rest = renumbered(&text[line.end..], quote, part(4), n + 1);
        if !rest.is_empty() {
            with.push_str(&text[caret..line.end]);
            with.push_str(&rest);
            end = line.end + rest_len(&text[line.end..], quote, part(4), n + 1);
        }
    }
    Some(Change {
        range: caret..end,
        with,
        select: (caret_after, caret_after),
    })
}

/// The items `first`, `first + 1`, … that follow directly, each one higher.
fn renumbered(rest: &str, quote: &str, end: &str, first: u64) -> String {
    let mut out = String::new();
    for (n, item) in items(rest, quote, end, first) {
        out.push_str(&format!("\n{quote}{}{end}{item}", n + 1));
    }
    out
}

fn rest_len(rest: &str, quote: &str, end: &str, first: u64) -> usize {
    items(rest, quote, end, first)
        .map(|(n, item)| 1 + quote.len() + n.to_string().len() + end.len() + item.len())
        .sum()
}

fn items<'a>(
    rest: &'a str,
    quote: &'a str,
    end: &'a str,
    first: u64,
) -> impl Iterator<Item = (u64, &'a str)> {
    let lines = rest.split('\n').skip(1).zip(first..);
    lines.map_while(move |(line, n)| {
        let item = line.strip_prefix(quote)?.strip_prefix(&n.to_string())?;
        Some((n, item.strip_prefix(end)?))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` has its selection marked with one or two `|`.
    fn after(text: &str, f: impl Fn(&str, (usize, usize)) -> Option<Change>) -> String {
        let from = text.find('|').expect("a mark");
        let mut plain = text.replacen('|', "", 1);
        let to = plain.find('|').unwrap_or(from);
        plain = plain.replacen('|', "", 1);
        let Some(change) = f(&plain, (from, to)) else {
            return "nothing".to_owned();
        };
        plain.replace_range(change.range, &change.with);
        let (from, to) = change.select;
        plain.insert(to, '|');
        if from < to {
            plain.insert(from, '|');
        }
        plain
    }

    fn pressed(text: &str, format: Format) -> String {
        after(text, |t, sel| Some(format.change(t, sel)))
    }

    #[test]
    fn marks_go_around_the_selection_and_away_again() {
        assert_eq!(pressed("a |b| c", Format::Wrap("**")), "a **|b|** c");
        assert_eq!(pressed("a **|b|** c", Format::Wrap("**")), "a |b| c");
        assert_eq!(pressed("a |", Format::Wrap("~~")), "a ~~|~~");
        assert_eq!(pressed("|é|", Format::Wrap("`")), "`|é|`");
        assert_eq!(pressed("see |Berlin|", Format::Link), "see [Berlin](|)");
    }

    #[test]
    fn bold_and_italic_do_not_take_each_other_away() {
        let (bold, italic) = (Format::Wrap("**"), Format::Wrap("*"));
        assert_eq!(pressed("a **|b|** c", italic), "a ***|b|*** c");
        assert_eq!(pressed("a *|b|* c", bold), "a ***|b|*** c");
        assert_eq!(pressed("a ***|b|*** c", italic), "a **|b|** c");
        assert_eq!(pressed("a ***|b|*** c", bold), "a *|b|* c");
        assert_eq!(pressed("a *|b|* c", italic), "a |b| c");
        assert_eq!(pressed("**|", italic), "***|*");
        assert_eq!(pressed("**|b|*", bold), "****|b|***");
    }

    #[test]
    fn a_prefix_goes_to_every_line_unless_all_have_it() {
        let list = Format::Lines("- ");
        assert_eq!(pressed("a\nb|c\nd|e\nf", list), "a\n- b|c\n- d|e\nf");
        assert_eq!(pressed("- b|c\n- d|e", list), "b|c\nd|e");
        assert_eq!(pressed("- b|c\nd|e", list), "- - b|c\n- d|e");
        assert_eq!(pressed("a\n|", Format::Lines("> ")), "a\n> |");
        assert_eq!(pressed("-| a", list), "|a");
    }

    #[test]
    fn enter_goes_on_with_the_list() {
        let enter = |text| after(text, |t, (at, _)| enter(t, at));
        assert_eq!(enter("- a|"), "- a\n- |");
        assert_eq!(enter("  * a|b"), "  * a\n  * |b");
        assert_eq!(enter("- [x] a|"), "- [x] a\n- [ ] |");
        assert_eq!(enter("> a|"), "> a\n> |");
        assert_eq!(enter("> - a|"), "> - a\n> - |");
        assert_eq!(enter("- a\n- |"), "- a\n|");
        assert_eq!(enter("> - |"), "> |");
        assert_eq!(enter("> |"), "|");
        assert_eq!(enter("a|"), "nothing");
        assert_eq!(enter("|- a"), "nothing");
        assert_eq!(enter("  a|"), "nothing");
        assert_eq!(enter("**a**|"), "nothing");
    }

    #[test]
    fn enter_counts_on() {
        let enter = |text| after(text, |t, (at, _)| enter(t, at));
        assert_eq!(enter("136. a|"), "136. a\n137. |");
        assert_eq!(
            enter("1) a|b\n2) c\n3) d\n5) e"),
            "1) a\n2) |b\n3) c\n4) d\n5) e"
        );
        assert_eq!(enter("1. a|\n\n2. b"), "1. a\n2. |\n\n2. b");
    }

    #[test]
    fn tab_moves_the_lines() {
        let tab = |text| after(text, |t, sel| Some(indent(t, sel)));
        let back = |text| after(text, |t, sel| Some(outdent(t, sel)));
        assert_eq!(tab("- a\n- b|"), "- a\n  - b|");
        assert_eq!(tab("a|b\nc|d"), "  a|b\n  c|d");
        assert_eq!(back("  a|b\n c|d\ne"), "a|b\nc|d\ne");
        assert_eq!(back("a|"), "a|");
        assert_eq!(back("\t|a"), "|a");
    }
}
