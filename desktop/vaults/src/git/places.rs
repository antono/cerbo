//! The disputed places of a text conflict. Git writes a block of markers
//! wherever both sides changed the same lines; here the page is cut into merged
//! text and those places, and put together again from what was decided.

use cerbo_core::git::ConflictKind;
use cerbo_services::daemon::Conflict;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Remote,
    Local,
    /// This machine's lines, then the remote's.
    Both,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub local: String,
    pub remote: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    Same(String),
    Place(Place),
}

/// How many lines of merged text stay around a place.
const CONTEXT: usize = 3;

/// A marker of seven signs, alone or with a name after a space.
fn marker(line: &str, sign: char, named: bool) -> bool {
    let line = line.trim_end_matches('\n').trim_end_matches('\r');
    let rest = line.trim_start_matches(sign);
    line.len() - rest.len() == 7 && (rest.is_empty() || (named && rest.starts_with(' ')))
}

/// The place that begins at `lines[0]`, and how many lines it takes.
fn place(lines: &[&str]) -> Option<(Place, usize)> {
    #[derive(PartialEq)]
    enum Part {
        Local,
        Base,
        Remote,
    }
    if !marker(lines.first()?, '<', true) {
        return None;
    }
    let mut place = Place { local: String::new(), remote: String::new() };
    let mut part = Part::Local;
    for (i, line) in lines.iter().enumerate().skip(1) {
        if marker(line, '<', true) {
            return None;
        }
        match part {
            Part::Local if marker(line, '|', true) => part = Part::Base,
            Part::Local | Part::Base if marker(line, '=', false) => part = Part::Remote,
            Part::Remote if marker(line, '>', true) => return Some((place, i + 1)),
            Part::Local => place.local += line,
            Part::Base => {}
            Part::Remote => place.remote += line,
        }
    }
    None
}

/// Only a full block is a place: a lone line of `=` under a heading stays text.
fn parse(merged: &str) -> Vec<Segment> {
    let lines: Vec<&str> = merged.split_inclusive('\n').collect();
    let (mut out, mut same, mut at) = (Vec::new(), String::new(), 0);
    while at < lines.len() {
        if let Some((place, taken)) = place(&lines[at..]) {
            if !same.is_empty() {
                out.push(Segment::Same(std::mem::take(&mut same)));
            }
            out.push(Segment::Place(place));
            at += taken;
        } else {
            same += lines[at];
            at += 1;
        }
    }
    if !same.is_empty() {
        out.push(Segment::Same(same));
    }
    out
}

/// The parts of a text conflict; the whole page is one place when git left no
/// block. `None` when there are no two texts to compare.
pub fn segments(conflict: &Conflict) -> Option<Vec<Segment>> {
    if conflict.kind != ConflictKind::Text {
        return None;
    }
    let (local, remote) = (conflict.local.clone()?, conflict.remote.clone()?);
    let parsed = conflict.merged.as_deref().map(parse).unwrap_or_default();
    if parsed.iter().any(|s| matches!(s, Segment::Place(_))) {
        return Some(parsed);
    }
    Some(vec![Segment::Place(Place { local, remote })])
}

impl Place {
    pub fn chosen(&self, choice: Choice) -> String {
        match choice {
            Choice::Remote => self.remote.clone(),
            Choice::Local => self.local.clone(),
            Choice::Both => {
                let cut = !self.local.is_empty() && !self.local.ends_with('\n') && !self.remote.is_empty();
                format!("{}{}{}", self.local, if cut { "\n" } else { "" }, self.remote)
            }
        }
    }
}

/// The page as decided; `None` while a place is open.
pub fn resolved(segments: &[Segment], choices: &[Option<Choice>]) -> Option<String> {
    let mut choices = choices.iter();
    let mut text = String::new();
    for segment in segments {
        match segment {
            Segment::Same(same) => text += same,
            Segment::Place(place) => text += &place.chosen((*choices.next()?)?),
        }
    }
    Some(text)
}

/// Merged text as it is shown: the lines next to a place, and how many lines
/// between them are left out.
#[derive(Debug, PartialEq, Eq)]
pub struct Shown {
    pub head: String,
    pub hidden: usize,
    pub tail: String,
}

pub fn shown(text: &str, place_before: bool, place_after: bool) -> Shown {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let head = if place_before { CONTEXT } else { 0 };
    let tail = if place_after { CONTEXT } else { 0 };
    // A note about one hidden line takes as much room as the line.
    if lines.len() <= head + tail + 1 {
        return Shown { head: text.into(), hidden: 0, tail: String::new() };
    }
    Shown {
        head: lines[..head].concat(),
        hidden: lines.len() - head - tail,
        tail: lines[lines.len() - tail..].concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::words::a_conflict;
    use super::*;

    const MERGED: &str = "# Index\n\n<<<<<<< local\ndesktop ending\n=======\nlaptop ending\n>>>>>>> remote\nmiddle\n\
                          <<<<<<< local\nmine 137\n||||||| base\nold\n=======\ntheirs 137\n>>>>>>> remote\nend\n";

    fn same(text: &str) -> Segment {
        Segment::Same(text.into())
    }

    fn at(local: &str, remote: &str) -> Segment {
        Segment::Place(Place { local: local.into(), remote: remote.into() })
    }

    #[test]
    fn a_merged_page_is_cut_into_text_and_places_without_the_base() {
        let parts = [
            same("# Index\n\n"),
            at("desktop ending\n", "laptop ending\n"),
            same("middle\n"),
            at("mine 137\n", "theirs 137\n"),
            same("end\n"),
        ];
        assert_eq!(parse(MERGED), parts);
        assert_eq!(parse(&MERGED.replace('\n', "\r\n")).len(), 5);
    }

    #[test]
    fn lines_like_markers_outside_a_full_block_stay_text() {
        for text in [
            "Berlin trip\n=======\n\nday 1\n",
            "<<<<<<< local\nmine\n=======\n",
            "a <<<<<<< b\n",
            "<<<<<<<< eight\n=======\n>>>>>>> x\n",
        ] {
            assert_eq!(parse(text), [same(text)]);
        }
    }

    #[test]
    fn one_side_may_be_empty() {
        assert_eq!(parse("<<<<<<< local\n=======\nnew\n>>>>>>> remote\n"), [at("", "new\n")]);
    }

    #[test]
    fn a_page_without_blocks_is_one_place() {
        let text = |merged: Option<&str>| Conflict {
            merged: merged.map(Into::into),
            local: Some("mine\n".into()),
            remote: Some("theirs\n".into()),
            ..a_conflict("p", "P", ConflictKind::Text)
        };
        assert_eq!(segments(&text(None)).unwrap(), [at("mine\n", "theirs\n")]);
        assert_eq!(segments(&text(Some("no markers\n"))).unwrap(), [at("mine\n", "theirs\n")]);
        assert_eq!(segments(&text(Some(MERGED))).unwrap().len(), 5);
        assert_eq!(segments(&Conflict { remote: None, ..text(None) }), None);
        assert_eq!(segments(&Conflict { kind: ConflictKind::Title, ..text(None) }), None);
    }

    #[test]
    fn the_page_is_built_once_every_place_is_decided() {
        use Choice::*;
        let parts = parse(MERGED);
        let page = |choices: &[Option<Choice>]| resolved(&parts, choices);
        assert_eq!(
            page(&[Some(Remote), Some(Local)]).unwrap(),
            "# Index\n\nlaptop ending\nmiddle\nmine 137\nend\n"
        );
        assert_eq!(
            page(&[Some(Both), Some(Remote)]).unwrap(),
            "# Index\n\ndesktop ending\nlaptop ending\nmiddle\ntheirs 137\nend\n"
        );
        assert_eq!(page(&[Some(Remote)]), None);
        assert_eq!(page(&[Some(Remote), None]), None);
    }

    #[test]
    fn both_texts_stay_on_lines_of_their_own() {
        let both = |local: &str, remote: &str| Place { local: local.into(), remote: remote.into() }.chosen(Choice::Both);
        assert_eq!(both("mine", "theirs"), "mine\ntheirs");
        assert_eq!(both("", "theirs"), "theirs");
        assert_eq!(both("mine", ""), "mine");
    }

    #[test]
    fn merged_text_is_cut_to_the_lines_next_to_a_place() {
        let text: String = (0..10).map(|i| format!("l{i}\n")).collect();
        let cut = |head: &str, hidden, tail: &str| Shown { head: head.into(), hidden, tail: tail.into() };
        assert_eq!(shown(&text, true, true), cut("l0\nl1\nl2\n", 4, "l7\nl8\nl9\n"));
        assert_eq!(shown(&text, false, true), cut("", 7, "l7\nl8\nl9\n"));
        assert_eq!(shown(&text, true, false), cut("l0\nl1\nl2\n", 7, ""));
        assert_eq!(shown("a\nb\n", true, true), cut("a\nb\n", 0, ""));
    }
}
