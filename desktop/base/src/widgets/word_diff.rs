//! What changed between two texts, word by word. Plain data: compute it with
//! `cx.ask` for large texts and show it with [`super::DiffView`].

use super::words::{is_word, stands_alone};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffOp {
    Same,
    Removed,
    Added,
}

/// A piece of text with one fate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffRun {
    pub op: DiffOp,
    pub text: String,
}

/// Differences between places further apart than this are found roughly, so
/// that two unrelated texts of 256 KiB do not take seconds.
const EXACT: isize = 600;

/// The runs in reading order. Without the added ones they are `before`, without
/// the removed ones `after`, to the byte: spaces and line breaks are words too.
pub fn word_diff(before: &str, after: &str) -> Vec<DiffRun> {
    let (old, new) = (tokens(before), tokens(after));
    let mut ids = HashMap::new();
    let (a, b) = (numbered(&old, &mut ids), numbered(&new, &mut ids));
    let mut changed = Changed { removed: vec![false; a.len()], added: vec![false; b.len()] };
    changed.compare(&a, &b, 0, 0);

    let mut runs: Vec<DiffRun> = Vec::new();
    let mut put = |op, text: &str| match runs.last_mut() {
        Some(last) if last.op == op => last.text.push_str(text),
        _ => runs.push(DiffRun { op, text: text.to_owned() }),
    };
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        while i < old.len() && changed.removed[i] {
            put(DiffOp::Removed, old[i]);
            i += 1;
        }
        while j < new.len() && changed.added[j] {
            put(DiffOp::Added, new[j]);
            j += 1;
        }
        while i < old.len() && j < new.len() && !changed.removed[i] && !changed.added[j] {
            put(DiffOp::Same, old[i]);
            (i, j) = (i + 1, j + 1);
        }
    }
    runs
}

/// Equal words get equal numbers, which compare faster.
fn numbered<'a>(tokens: &[&'a str], ids: &mut HashMap<&'a str, u32>) -> Vec<u32> {
    tokens
        .iter()
        .map(|token| {
            let next = ids.len() as u32;
            *ids.entry(token).or_insert(next)
        })
        .collect()
}

/// Words, stretches of blanks, line breaks and single signs.
fn tokens(text: &str) -> Vec<&str> {
    #[derive(PartialEq, Clone, Copy)]
    enum Kind {
        Word,
        Blank,
        Alone,
    }
    let kind = |c: char| match c {
        '\n' => Kind::Alone,
        c if stands_alone(c) => Kind::Alone,
        c if is_word(c) => Kind::Word,
        c if c.is_whitespace() => Kind::Blank,
        _ => Kind::Alone,
    };
    let mut out = Vec::new();
    let mut start = 0;
    let mut last = Kind::Alone;
    for (at, c) in text.char_indices() {
        let now = kind(c);
        if at > start && (now == Kind::Alone || now != last) {
            out.push(&text[start..at]);
            start = at;
        }
        last = now;
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

struct Changed {
    removed: Vec<bool>,
    added: Vec<bool>,
}

impl Changed {
    /// Myers' algorithm in its form that needs little memory: find a point on
    /// the shortest way, then do the same before and after it. `at_a` and
    /// `at_b` are where the slices begin.
    fn compare(&mut self, mut a: &[u32], mut b: &[u32], mut at_a: usize, mut at_b: usize) {
        loop {
            let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
            (a, b, at_a, at_b) = (&a[start..], &b[start..], at_a + start, at_b + start);
            let end = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
            (a, b) = (&a[..a.len() - end], &b[..b.len() - end]);
            let point = if a.is_empty() || b.is_empty() { None } else { middle(a, b) };
            let Some((x, y)) = point else {
                self.removed[at_a..at_a + a.len()].fill(true);
                self.added[at_b..at_b + b.len()].fill(true);
                return;
            };
            self.compare(&a[..x], &b[..y], at_a, at_b);
            (a, b, at_a, at_b) = (&a[x..], &b[y..], at_a + x, at_b + y);
        }
    }
}

/// A point where the shortest way from both ends meets; the furthest one found
/// when that takes too long; none when it would not divide the texts.
fn middle(a: &[u32], b: &[u32]) -> Option<(usize, usize)> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let delta = n - m;
    let limit = ((n + m + 1) / 2).min(EXACT);
    let at = |k: isize| (k + limit + 1) as usize;
    let mut forward = vec![0isize; 2 * limit as usize + 3];
    let mut backward = forward.clone();
    let step = |v: &[isize], d: isize, k: isize| {
        if k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]) { v[at(k + 1)] } else { v[at(k - 1)] + 1 }
    };
    let inside = |x: isize, y: isize| (0..n).contains(&x) && (0..m).contains(&y);
    let divides = |x: isize, y: isize| {
        let useful = (0..=n).contains(&x) && (0..=m).contains(&y) && (1..n + m).contains(&(x + y));
        useful.then_some((x as usize, y as usize))
    };
    for d in 0..=limit {
        for k in (-d..=d).step_by(2) {
            let mut x = step(&forward, d, k);
            let from = x;
            while inside(x, x - k) && a[x as usize] == b[(x - k) as usize] {
                x += 1;
            }
            forward[at(k)] = x;
            let other = delta - k;
            if delta % 2 != 0 && other.abs() < d && x + backward[at(other)] >= n {
                return divides(from, from - k);
            }
        }
        for k in (-d..=d).step_by(2) {
            let mut x = step(&backward, d, k);
            while inside(x, x - k) && a[(n - 1 - x) as usize] == b[(m - 1 - x + k) as usize] {
                x += 1;
            }
            backward[at(k)] = x;
            let other = delta - k;
            if delta % 2 == 0 && other.abs() <= d && x + forward[at(other)] >= n {
                return divides(n - x, m - x + k);
            }
        }
    }
    let reached = (-limit..=limit).step_by(2).map(|k| (forward[at(k)], forward[at(k)] - k));
    reached.filter(|(x, y)| divides(*x, *y).is_some()).max_by_key(|(x, y)| x + y).and_then(|(x, y)| divides(x, y))
}

/// How many places were removed and added; both 0 when nothing changed.
pub fn diff_counts(runs: &[DiffRun]) -> (usize, usize) {
    let count = |op| runs.iter().filter(|r| r.op == op).count();
    (count(DiffOp::Removed), count(DiffOp::Added))
}

/// A part of a folded diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffPiece {
    Run(DiffRun),
    /// Unchanged text far from any change.
    Hidden {
        lines: usize,
        text: String,
    },
}

/// Keep `context` unchanged lines around each change and fold the rest. A single
/// line is never folded: the note about it would be as long.
pub fn fold(runs: Vec<DiffRun>, context: usize) -> Vec<DiffPiece> {
    let count = runs.len();
    let mut out = Vec::new();
    let mut at_line_start = true;
    for (i, run) in runs.into_iter().enumerate() {
        let starts_line = std::mem::replace(&mut at_line_start, run.text.ends_with('\n'));
        if run.op != DiffOp::Same {
            out.push(DiffPiece::Run(run));
            continue;
        }
        let lines: Vec<&str> = run.text.split_inclusive('\n').collect();
        // The rest of a changed line, and the start of one, are no context.
        let head = if i == 0 { 0 } else { context + usize::from(!starts_line) };
        let tail = if i + 1 == count { 0 } else { context + usize::from(!run.text.ends_with('\n')) };
        let hidden = lines.len().saturating_sub(head + tail);
        if hidden < 2 {
            out.push(DiffPiece::Run(run));
            continue;
        }
        let same = |lines: &[&str]| DiffPiece::Run(DiffRun { op: DiffOp::Same, text: lines.concat() });
        if head > 0 {
            out.push(same(&lines[..head]));
        }
        out.push(DiffPiece::Hidden { lines: hidden, text: lines[head..head + hidden].concat() });
        if tail > 0 {
            out.push(same(&lines[head + hidden..]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use DiffOp::*;

    fn runs(before: &str, after: &str) -> Vec<(DiffOp, String)> {
        word_diff(before, after).into_iter().map(|r| (r.op, r.text)).collect()
    }

    fn without(runs: &[DiffRun], op: DiffOp) -> String {
        runs.iter().filter(|r| r.op != op).map(|r| r.text.as_str()).collect()
    }

    fn own(wanted: &[(DiffOp, &str)]) -> Vec<(DiffOp, String)> {
        wanted.iter().map(|(op, t)| (*op, (*t).to_owned())).collect()
    }

    #[test]
    fn marks_only_the_changed_word() {
        assert_eq!(runs("a b c", "a x c"), own(&[(Same, "a "), (Removed, "b"), (Added, "x"), (Same, " c")]));
        assert_eq!(
            runs("The desktop, today.", "The laptop, today."),
            own(&[(Same, "The "), (Removed, "desktop"), (Added, "laptop"), (Same, ", today.")])
        );
        assert_eq!(
            runs("Мой старый дом", "Мой новый дом"),
            own(&[(Same, "Мой "), (Removed, "старый"), (Added, "новый"), (Same, " дом")])
        );
        assert_eq!(runs("会议记录", "会议笔录"), own(&[(Same, "会议"), (Removed, "记"), (Added, "笔"), (Same, "录")]));
    }

    #[test]
    fn a_new_text_is_added_and_equal_texts_have_no_change() {
        assert_eq!(runs("", "hello"), own(&[(Added, "hello")]));
        assert_eq!(runs("gone", ""), own(&[(Removed, "gone")]));
        assert_eq!(runs("", ""), []);
        assert_eq!(diff_counts(&word_diff("same", "same")), (0, 0));
    }

    /// Small numbers that look random and are the same on every run.
    fn numbers(seed: u64) -> impl FnMut(usize) -> usize {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        move |below| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % below as u64) as usize
        }
    }

    /// The length of the longest common subsequence, the slow and sure way.
    fn common(a: &[&str], b: &[&str]) -> usize {
        let mut row = vec![0; b.len() + 1];
        for x in a {
            let mut diagonal = 0;
            for (j, y) in b.iter().enumerate() {
                let above = row[j + 1];
                row[j + 1] = if x == y { diagonal + 1 } else { above.max(row[j]) };
                diagonal = above;
            }
        }
        row[b.len()]
    }

    #[test]
    fn gives_both_texts_back_and_keeps_as_much_as_possible() {
        const WORDS: [&str; 7] = ["one", "two", " ", "\n", ".", "é", "家"];
        for seed in 1..=1370 {
            let mut next = numbers(seed);
            let mut text = |longest| (0..next(longest)).map(|_| WORDS[next(WORDS.len())]).collect::<String>();
            let (before, after) = (text(24), text(24));
            let found = word_diff(&before, &after);
            assert_eq!(without(&found, Added), before, "{seed}");
            assert_eq!(without(&found, Removed), after, "{seed}");
            let same: usize = found.iter().filter(|r| r.op == Same).map(|r| tokens(&r.text).len()).sum();
            assert!(same <= common(&tokens(&before), &tokens(&after)), "{seed}");
            // Joined runs may read as fewer tokens ("one" + "two").
            let kept = tokens(&before).len()
                - found.iter().filter(|r| r.op == Removed).map(|r| tokens(&r.text).len()).sum::<usize>();
            assert!(kept >= common(&tokens(&before), &tokens(&after)), "{seed}: {before:?} {after:?}");
        }
    }

    #[test]
    fn large_unrelated_texts_do_not_take_long() {
        let text = |seed| {
            let mut next = numbers(seed);
            (0..40_000).map(|_| format!("w{} ", next(1370))).collect::<String>()
        };
        let (before, after) = (text(1), text(2));
        let start = std::time::Instant::now();
        let found = word_diff(&before, &after);
        assert_eq!((without(&found, Added), without(&found, Removed)), (before, after));
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
        eprintln!("two unrelated texts of 40 000 words: {:?}", start.elapsed());
    }

    #[test]
    fn folds_what_is_far_from_a_change() {
        let before: String = (1..=20).map(|n| format!("line {n}\n")).collect();
        let after = before.replace("line 10\n", "row 10\n");
        let folded = fold(word_diff(&before, &after), 3);
        let hidden: Vec<usize> = folded
            .iter()
            .filter_map(|p| if let DiffPiece::Hidden { lines, .. } = p { Some(*lines) } else { None })
            .collect();
        assert_eq!(hidden, [6, 7]);
        let DiffPiece::Run(first) = &folded[1] else { panic!("{folded:?}") };
        assert_eq!(first.text, "line 7\nline 8\nline 9\n");
        let DiffPiece::Run(last) = &folded[4] else { panic!("{folded:?}") };
        assert_eq!(last.text, " 10\nline 11\nline 12\nline 13\n");
    }

    #[test]
    fn a_single_line_is_not_folded() {
        let before = "a\nb\nc\nd\nold\n";
        let folded = fold(word_diff(before, "a\nb\nc\nd\nnew\n"), 3);
        assert!(folded.iter().all(|p| matches!(p, DiffPiece::Run(_))), "{folded:?}");
    }
}
