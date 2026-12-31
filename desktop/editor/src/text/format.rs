//! The formatting commands and the keys that know Markdown: Enter, Backspace
//! and Tab in lists. Each answers one [`Edit`].

use super::edit::Edit;
use regex::Regex;
use std::ops::Range;
use std::sync::LazyLock;

const INDENT: &str = "  ";

/// Put `mark` around the selection, or take it away when it stands there.
pub fn toggle_wrap(text: &str, sel: Range<usize>, mark: &str) -> Edit {
    let n = mark.len();
    if text[..sel.start].ends_with(mark) && text[sel.end..].starts_with(mark) {
        return Edit {
            changes: vec![(sel.start - n..sel.start, String::new()), (sel.end..sel.end + n, String::new())],
            select: sel.start - n..sel.end - n,
        };
    }
    Edit {
        changes: vec![(sel.start..sel.start, mark.into()), (sel.end..sel.end, mark.into())],
        select: sel.start + n..sel.end + n,
    }
}

/// `[selection]()` with the caret in the parentheses.
pub fn insert_link(text: &str, sel: Range<usize>) -> Edit {
    let link = format!("[{}]()", &text[sel.clone()]);
    let caret = sel.start + link.len() - 1;
    Edit::one(sel, link, caret)
}

/// Where the lines begin that the selection touches. One that ends at the
/// start of a line does not touch that line.
fn touched(text: &str, sel: &Range<usize>) -> Vec<usize> {
    let first = text[..sel.start].rfind('\n').map_or(0, |n| n + 1);
    let end = if sel.end > sel.start && text[..sel.end].ends_with('\n') { sel.end - 1 } else { sel.end };
    let inside = text[first..end.max(first)].match_indices('\n').map(|(n, _)| first + n + 1);
    std::iter::once(first).chain(inside).collect()
}

/// Moves with the text: `keep` stays before what is inserted at it.
fn moved(at: usize, changes: &[(Range<usize>, String)], keep: bool) -> usize {
    let mut by = 0isize;
    for (range, new) in changes {
        if range.start > at || (keep && range.start == at && range.is_empty()) {
            break;
        }
        by += new.len() as isize - (range.end.min(at) - range.start) as isize;
    }
    (at as isize + by) as usize
}

fn with_moved(changes: Vec<(Range<usize>, String)>, sel: Range<usize>) -> Edit {
    let keep = !sel.is_empty();
    let select = moved(sel.start, &changes, keep)..moved(sel.end, &changes, false);
    Edit { changes, select }
}

/// `prefix` at the start of every touched line, or none when all have it.
pub fn toggle_lines(text: &str, sel: Range<usize>, prefix: &str) -> Edit {
    let lines = touched(text, &sel);
    let all = lines.iter().all(|l| text[*l..].starts_with(prefix));
    let change = |l: usize| if all { (l..l + prefix.len(), String::new()) } else { (l..l, prefix.to_string()) };
    with_moved(lines.into_iter().map(change).collect(), sel)
}

/// Tab: two spaces before every touched line.
pub fn indent(text: &str, sel: Range<usize>) -> Edit {
    let lines = touched(text, &sel).into_iter().map(|l| (l..l, INDENT.to_string()));
    with_moved(lines.collect(), sel)
}

/// Shift+Tab: up to two spaces, or a tab, less.
pub fn outdent(text: &str, sel: Range<usize>) -> Option<Edit> {
    let less = |l: usize| {
        let line = &text[l..];
        let n =
            if line.starts_with('\t') { 1 } else { line.bytes().take(INDENT.len()).take_while(|b| *b == b' ').count() };
        (n > 0).then(|| (l..l + n, String::new()))
    };
    let changes: Vec<_> = touched(text, &sel).into_iter().filter_map(less).collect();
    (!changes.is_empty()).then(|| with_moved(changes, sel))
}

/// The quotes around an item, its indent, mark and space, and its task box.
static ITEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?<quotes>(?:[ \t]*>[ \t]?)*)(?<indent>[ \t]*)(?:(?<mark>[-*+]|(?<number>\d{1,9})(?<dot>[.)]))(?<space>[ \t]+)(?<task>\[[ xX]\][ \t]+)?)?")
        .expect("a constant pattern")
});

/// What a line begins with when it is an item or a quote.
struct Start {
    /// All of it.
    len: usize,
    /// Where the innermost mark begins: that of the item, or the last `>`.
    inner: usize,
    next: String,
}

fn start_of(line: &str) -> Option<Start> {
    let m = ITEM.captures(line)?;
    let (quotes, indent) = (&m["quotes"], &m["indent"]);
    let Some(mark) = m.name("mark") else {
        let inner = quotes.rfind('>')?;
        let len = quotes.len();
        let next = if quotes.ends_with('>') { format!("{quotes} ") } else { quotes.to_string() };
        return Some(Start { len, inner, next });
    };
    let mark = match m.name("number") {
        Some(n) => format!("{}{}", n.as_str().parse::<u32>().ok()? + 1, &m["dot"]),
        None => mark.as_str().to_string(),
    };
    let task = if m.name("task").is_some() { "[ ] " } else { "" };
    let next = format!("{quotes}{indent}{mark}{}{task}", &m["space"]);
    Some(Start { len: m[0].len(), inner: quotes.len(), next })
}

fn line_around(text: &str, at: usize) -> Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |n| n + 1);
    start..text[at..].find('\n').map_or(text.len(), |n| at + n)
}

/// Enter in a list or quote: the next item, or the end of the list on an empty
/// one. `None`: an ordinary new line. Not for a caret in code.
pub fn enter(text: &str, caret: usize) -> Option<Edit> {
    let line = line_around(text, caret);
    let start = start_of(text[line.clone()].trim_end_matches('\r'))?;
    if caret < line.start + start.len {
        return None;
    }
    if text[line.start + start.len..line.end].trim().is_empty() {
        let at = line.start + start.inner;
        return Some(Edit::one(at..line.end, "", at));
    }
    // White space before the caret would end the line.
    let kept = text[line.start + start.len..caret].trim_end_matches([' ', '\t']).len();
    let from = line.start + start.len + kept;
    let new = format!("\n{}", start.next);
    let to = from + new.len();
    Some(Edit::one(from..caret, new, to))
}

/// Backspace right behind the mark of an item or quote takes the mark away.
pub fn backspace(text: &str, caret: usize) -> Option<Edit> {
    let line = line_around(text, caret);
    let start = start_of(&text[line.clone()])?;
    let at = line.start + start.inner;
    (caret == line.start + start.len && caret > at).then(|| Edit::one(at..caret, "", at))
}

/// The text of a leading `# Title`, for typing over it in a new page.
pub fn title_range(text: &str) -> Option<Range<usize>> {
    let line = text.lines().next()?.strip_prefix("# ")?;
    Some(2..2 + line.trim_end().len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `|` is the caret, or one end of the selection.
    fn parse(marked: &str) -> (String, Range<usize>) {
        let first = marked.find('|').unwrap();
        let text = marked.replacen('|', "", 1);
        let second = text.find('|').unwrap_or(first);
        (text.replacen('|', "", 1), first..second)
    }

    fn show(edit: Edit, text: &str) -> String {
        let (mut out, sel) = edit.apply(text);
        out.insert(sel.end, '|');
        if !sel.is_empty() {
            out.insert(sel.start, '|');
        }
        out
    }

    fn run(marked: &str, f: impl Fn(&str, Range<usize>) -> Edit) -> String {
        let (text, sel) = parse(marked);
        show(f(&text, sel), &text)
    }

    #[test]
    fn marks_go_around_the_selection_and_away_again() {
        let bold = |t: &str, s| toggle_wrap(t, s, "**");
        assert_eq!(run("a |word| b", bold), "a **|word|** b");
        assert_eq!(run("a **|word|** b", bold), "a |word| b");
        assert_eq!(run("x|", |t, s| toggle_wrap(t, s, "*")), "x*|*");
        // As it always was: italic on bold takes one star of each side.
        assert_eq!(run("**|x|**", |t, s| toggle_wrap(t, s, "*")), "*|x|*");
        assert_eq!(run("|grün|", |t, s| toggle_wrap(t, s, "~~")), "~~|grün|~~");
    }

    #[test]
    fn prefixes_go_on_every_touched_line() {
        let bullet = |t: &str, s| toggle_lines(t, s, "- ");
        assert_eq!(run("|a\nb|", bullet), "|- a\n- b|");
        assert_eq!(run("|- a\n- b|", bullet), "|a\nb|");
        assert_eq!(run("- a|\n|b", bullet), "a|\n|b", "the next line is not touched");
        assert_eq!(run("- a\nb|c", bullet), "- a\n- b|c");
        assert_eq!(run("|", |t, s| toggle_lines(t, s, "> ")), "> |");
    }

    #[test]
    fn a_link_waits_for_its_address() {
        assert_eq!(run("|see|", insert_link), "[see](|)");
        assert_eq!(run("a |", insert_link), "a [](|)");
    }

    #[test]
    fn tab_moves_whole_lines() {
        assert_eq!(run("- |a", indent), "  - |a");
        assert_eq!(run("a|b\nc|", indent), "  a|b\n  c|");
        let out = |marked: &str| {
            let (text, sel) = parse(marked);
            outdent(&text, sel).map(|e| show(e, &text))
        };
        assert_eq!(out("   - |a").as_deref(), Some(" - |a"));
        assert_eq!(out("\t|a\n b|").as_deref(), Some("|a\nb|"));
        assert_eq!(out("| a").as_deref(), Some("|a"));
        assert_eq!(out("|a"), None);
    }

    fn key(marked: &str, f: impl Fn(&str, usize) -> Option<Edit>) -> Option<String> {
        let (text, sel) = parse(marked);
        f(&text, sel.start).map(|e| show(e, &text))
    }

    #[test]
    fn enter_goes_on_with_a_list_or_quote() {
        for (before, after) in [
            ("- a|", "- a\n- |"),
            ("- a |b", "- a\n- |b"),
            ("  * a|\nx", "  * a\n  * |\nx"),
            ("9. a|", "9. a\n10. |"),
            ("1) a|", "1) a\n2) |"),
            ("- [x] a|", "- [x] a\n- [ ] |"),
            ("> a|", "> a\n> |"),
            (">a|", ">a\n> |"),
            ("> - a|", "> - a\n> - |"),
        ] {
            assert_eq!(key(before, enter).as_deref(), Some(after));
        }
    }

    #[test]
    fn enter_on_an_empty_item_ends_the_list() {
        for (before, after) in
            [("- a\n- |", "- a\n|"), ("- [ ] |", "|"), ("> a\n> |", "> a\n|"), ("> - |", "> |"), ("2. |\nx", "|\nx")]
        {
            assert_eq!(key(before, enter).as_deref(), Some(after));
        }
    }

    #[test]
    fn enter_elsewhere_is_an_ordinary_one() {
        for text in ["plain|", "|- a", "-|", "# T|", "-a|", "**b** x|", "137 apples|"] {
            assert_eq!(key(text, enter), None, "{text}");
        }
    }

    #[test]
    fn backspace_takes_the_mark_away() {
        for (before, after) in
            [("- |a", "|a"), ("- [ ] |a", "|a"), ("> |a", "|a"), ("> - |a", "> |a"), ("  - |a", "|a"), ("12. |", "|")]
        {
            assert_eq!(key(before, backspace).as_deref(), Some(after));
        }
        for text in ["- a|", "a|", "|- a", "-|"] {
            assert_eq!(key(text, backspace), None, "{text}");
        }
    }

    #[test]
    fn the_title_of_a_new_page() {
        assert_eq!(title_range("# Hello  \nbody"), Some(2..7));
        assert_eq!(title_range("body\n# Later"), None);
    }
}
