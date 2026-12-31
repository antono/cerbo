//! The places of a page that both sides of a sync changed. Git wrote them into
//! the page between `<<<<<<<`, `=======` and `>>>>>>>`; each is decided alone
//! and the page is put together again.

/// How many lines around a place are shown.
const CONTEXT: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Remote,
    Local,
    Both,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    /// Merged already.
    Same(String),
    Place {
        local: String,
        remote: String,
    },
}

/// Whether `line` starts a marker of seven `sign`s, with words after it or not.
fn is_marker(line: &str, sign: &str, words: bool) -> bool {
    let line = line.strip_suffix('\n').unwrap_or(line);
    match line.strip_prefix(sign) {
        Some(rest) => rest.is_empty() || rest == "\r" || (words && rest.starts_with(' ')),
        None => false,
    }
}

const START: &str = "<<<<<<<";
const BASE: &str = "|||||||";
const MIDDLE: &str = "=======";
const END: &str = ">>>>>>>";

/// The place that starts at the first of `lines`, and how many lines it has.
/// `None` unless all of it is there: a line of `=======` alone is a heading.
fn place(lines: &[&str]) -> Option<(Segment, usize)> {
    #[derive(PartialEq)]
    enum Part {
        Local,
        Base,
        Remote,
    }
    if !is_marker(lines[0], START, true) {
        return None;
    }
    let (mut local, mut remote) = (String::new(), String::new());
    let mut part = Part::Local;
    for (i, line) in lines.iter().enumerate().skip(1) {
        if is_marker(line, START, true) {
            return None;
        } else if part == Part::Local && is_marker(line, BASE, true) {
            part = Part::Base;
        } else if part != Part::Remote && is_marker(line, MIDDLE, false) {
            part = Part::Remote;
        } else if part == Part::Remote && is_marker(line, END, true) {
            return Some((Segment::Place { local, remote }, i + 1));
        } else {
            match part {
                Part::Local => local += line,
                Part::Remote => remote += line,
                Part::Base => {}
            }
        }
    }
    None
}

fn parse(merged: &str) -> Vec<Segment> {
    let lines: Vec<&str> = merged.split_inclusive('\n').collect();
    let mut segments = Vec::new();
    let mut same = String::new();
    let mut at = 0;
    while at < lines.len() {
        if let Some((place, length)) = place(&lines[at..]) {
            if !same.is_empty() {
                segments.push(Segment::Same(std::mem::take(&mut same)));
            }
            segments.push(place);
            at += length;
        } else {
            same += lines[at];
            at += 1;
        }
    }
    if !same.is_empty() {
        segments.push(Segment::Same(same));
    }
    segments
}

/// The page cut at its places. Without markers all of it is one place.
pub fn segments(merged: Option<&str>, local: &str, remote: &str) -> Vec<Segment> {
    let segments = parse(merged.unwrap_or_default());
    if places(&segments) > 0 {
        return segments;
    }
    vec![Segment::Place {
        local: local.to_owned(),
        remote: remote.to_owned(),
    }]
}

pub fn places(segments: &[Segment]) -> usize {
    let is_place = |s: &&Segment| matches!(s, Segment::Place { .. });
    segments.iter().filter(is_place).count()
}

/// What a choice makes of a place.
pub fn chosen(local: &str, remote: &str, choice: Choice) -> String {
    match choice {
        Choice::Remote => remote.to_owned(),
        Choice::Local => local.to_owned(),
        Choice::Both => {
            let open_line = !local.is_empty() && !local.ends_with('\n') && !remote.is_empty();
            let between = if open_line { "\n" } else { "" };
            format!("{local}{between}{remote}")
        }
    }
}

/// The page once every place is decided.
pub fn resolved(segments: &[Segment], choices: &[Option<Choice>]) -> Option<String> {
    let mut choices = choices.iter();
    let mut page = String::new();
    for segment in segments {
        match segment {
            Segment::Same(text) => page += text,
            Segment::Place { local, remote } => {
                let choice = (*choices.next()?)?;
                page += &chosen(local, remote, choice);
            }
        }
    }
    Some(page)
}

/// Merged text as it is shown: its ends, and how many lines between them are not.
#[derive(Debug, PartialEq, Eq)]
pub struct Cut {
    pub head: String,
    pub hidden: usize,
    pub tail: String,
}

/// Leave the lines next to a place before (`above`) and after (`below`) it.
pub fn cut(text: &str, above: bool, below: bool) -> Cut {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let head = if above { CONTEXT } else { 0 };
    let tail = if below { CONTEXT } else { 0 };
    // Hiding a single line would save nothing.
    if lines.len() <= head + tail + 1 {
        return Cut {
            head: text.to_owned(),
            hidden: 0,
            tail: String::new(),
        };
    }
    Cut {
        head: lines[..head].concat(),
        hidden: lines.len() - head - tail,
        tail: lines[lines.len() - tail..].concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MERGED: &str = "one\n<<<<<<< ours\nmine\n||||||| base\nold\n=======\ntheirs\n>>>>>>> \
                          theirs\ntwo\n";

    fn same(text: &str) -> Segment {
        Segment::Same(text.to_owned())
    }

    fn place(local: &str, remote: &str) -> Segment {
        Segment::Place {
            local: local.to_owned(),
            remote: remote.to_owned(),
        }
    }

    #[test]
    fn a_page_is_cut_at_its_markers() {
        let cut = parse(MERGED);
        assert_eq!(
            cut,
            [same("one\n"), place("mine\n", "theirs\n"), same("two\n")]
        );
    }

    #[test]
    fn half_a_block_stays_text() {
        for text in [
            "Title\n=======\ntext\n",
            "<<<<<<< ours\nmine\n=======\ntheirs\n",
            "<<<<<<<< eight\nmine\n=======\nx\n>>>>>>> end\n",
        ] {
            assert_eq!(parse(text), [same(text)], "{text}");
        }
        let nested = parse("<<<<<<< a\n<<<<<<< b\nmine\n=======\ntheirs\n>>>>>>> c\n");
        assert_eq!(nested, [same("<<<<<<< a\n"), place("mine\n", "theirs\n")]);
    }

    #[test]
    fn without_markers_the_page_is_one_place() {
        assert_eq!(segments(None, "a", "b"), [place("a", "b")]);
        assert_eq!(segments(Some("text"), "a", "b"), [place("a", "b")]);
        assert_eq!(places(&segments(Some(MERGED), "a", "b")), 1);
    }

    #[test]
    fn the_page_is_put_together() {
        let cut = parse(MERGED);
        let page = |choice| resolved(&cut, &[choice]);
        assert_eq!(page(None), None);
        assert_eq!(resolved(&cut, &[]), None);
        assert_eq!(page(Some(Choice::Remote)).unwrap(), "one\ntheirs\ntwo\n");
        assert_eq!(page(Some(Choice::Local)).unwrap(), "one\nmine\ntwo\n");
        assert_eq!(
            page(Some(Choice::Both)).unwrap(),
            "one\nmine\ntheirs\ntwo\n"
        );
        assert_eq!(chosen("a", "b", Choice::Both), "a\nb");
        assert_eq!(chosen("a", "", Choice::Both), "a");
    }

    #[test]
    fn only_lines_near_a_place_are_shown() {
        let text = |n: usize| (1..=n).map(|i| format!("{i}\n")).collect::<String>();
        let middle = cut(&text(137), true, true);
        assert_eq!(middle.head, "1\n2\n3\n");
        assert_eq!(middle.hidden, 131);
        assert_eq!(middle.tail, "135\n136\n137\n");
        assert_eq!(cut(&text(7), true, true).hidden, 0);
        let first = cut(&text(5), false, true);
        assert_eq!((first.head.as_str(), first.hidden), ("", 2));
    }
}
