//! What changed between two texts, word by word: a commit, an agent's change,
//! a page another program wrote.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use cerbo_core::git::{FileVersions, ObjectVersions};
use cerbo_core::rpc::{Call, FileTexts};
use cerbruno_backend::Backend;
use cerbruno_shell::{
    Colors, DiffSource, DiffSpec, Event, How, Lane, Shell, Target, Viewer, icons, message,
    selectable, widgets,
};
use regex::Regex;
use rune::{Color, Cx, El, ScrollSpec, Span, TextStyle, Tx, col, row, text};
use rune_kit::{Kit, KitCx};
use serde_json::Value;
use similar::{Algorithm, ChangeTag, capture_diff_slices_deadline};

pub const VIEWER: Viewer = Viewer {
    id: "diff",
    fits: |_, target| matches!(target, Target::Diff(_)).then_some(10),
    view,
    header: None,
    tabs: &["agent", "history"],
};

/// Words, single marks, runs of spaces and line ends.
static WORDS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\w+|\r?\n|[^\S\r\n]+|[^\w\s]|\r").expect("a valid pattern"));
/// After this long the rest is shown as removed and added at once.
const LIMIT: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, PartialEq, Eq)]
struct Run {
    what: ChangeTag,
    text: String,
}

fn word_diff(before: &str, after: &str) -> Vec<Run> {
    let words = |text| WORDS.find_iter(text).map(|w| w.as_str()).collect();
    let (old, new): (Vec<&str>, Vec<&str>) = (words(before), words(after));
    let until = Instant::now() + LIMIT;
    let ops = capture_diff_slices_deadline(Algorithm::Myers, &old, &new, Some(until));
    let mut runs: Vec<Run> = Vec::new();
    for change in ops.iter().flat_map(|op| op.iter_changes(&old, &new)) {
        match runs.last_mut() {
            Some(last) if last.what == change.tag() => last.text.push_str(change.value()),
            _ => runs.push(Run {
                what: change.tag(),
                text: change.value().to_owned(),
            }),
        }
    }
    runs
}

/// The changes of one file. `None` when it is too large to show them.
struct FileDiff {
    path: String,
    runs: Option<Vec<Run>>,
}

impl FileDiff {
    fn new(path: &str, before: &str, after: &str) -> FileDiff {
        FileDiff {
            path: path.to_owned(),
            runs: Some(word_diff(before, after)),
        }
    }

    fn is_changed(&self) -> bool {
        let same = |runs: &Vec<Run>| runs.iter().all(|r| r.what == ChangeTag::Equal);
        !self.runs.as_ref().is_some_and(same)
    }

    /// `tables/Tasks.csv` is the table "Tasks"; other files keep their name.
    fn heading(&self) -> &str {
        let table = self.path.strip_prefix("tables/");
        let table = table.and_then(|t| t.strip_suffix(".csv"));
        table.unwrap_or(&self.path)
    }
}

/// The diff that was shown last under each key, so it is made once.
#[derive(Default)]
struct Made(HashMap<String, (Vec<FileTexts>, Rc<Vec<FileDiff>>)>);

/// Texts on screen at a time.
const MADE: usize = 100;

#[derive(Default)]
pub struct Diffs {
    made: RefCell<Made>,
    /// The object to go back to.
    behind: Option<String>,
    open: Open,
}

#[derive(Default)]
enum Open {
    #[default]
    Loading,
    Ready {
        title: String,
        files: Vec<FileDiff>,
    },
    Failed(String),
}

pub fn service(s: &Shell, spec: &DiffSpec, cx: &mut Cx<Shell>) -> El {
    let k = cx.kit();
    let mut made = s.get::<Diffs>().made.borrow_mut();
    let known = made
        .0
        .get(spec.key)
        .filter(|(files, _)| files == spec.files);
    let diffs = known.map(|(_, diffs)| diffs.clone());
    let diffs = diffs.unwrap_or_else(|| {
        let diffs = spec.files.iter();
        let diffs = diffs.map(|f| FileDiff::new(&f.path, &f.before, &f.after));
        let diffs = Rc::new(diffs.collect::<Vec<_>>());
        if made.0.len() >= MADE {
            made.0.clear();
        }
        let entry = (spec.files.to_vec(), diffs.clone());
        made.0.insert(spec.key.to_owned(), entry);
        diffs
    });
    files(&diffs, &k).key(spec.key.to_owned())
}

fn files(files: &[FileDiff], k: &Kit) -> El {
    let headed = files.len() > 1;
    let file = |file: &FileDiff| {
        let heading = headed.then(|| {
            text(file.heading().to_owned())
                .role("heading")
                .font(TextStyle::new(15.0, 600.0).lh(24.0))
                .color(k.c.text_base)
        });
        let body = match &file.runs {
            Some(runs) => changes(runs, k),
            None => text("This file is too large to show its changes.")
                .font(k.ty.body)
                .color(k.c.text_muted),
        };
        col().w_full().gap(8.0).children(heading).child(body)
    };
    col().w_full().gap(24.0).children(files.iter().map(file))
}

/// Lines in one element: the ones out of sight are not laid out.
const PART: usize = 50;

fn changes(runs: &[Run], k: &Kit) -> El {
    let pick = |light: u32, dark: u32| Color::srgb(if k.dark { dark } else { light });
    let removed = (pick(0xdc2626, 0xf87171), Color::srgb(0xdc2626).alpha(0.12));
    let added = (pick(0x16a34a, 0x4ade80), Color::srgb(0x16a34a).alpha(0.14));
    let font = TextStyle {
        size: 14.0,
        line_height: 22.4,
        ..k.ty.mono
    };
    let mut parts = Vec::new();
    let mut part = Part::default();
    for run in runs {
        for line in run.text.split_inclusive('\n') {
            part.add(run.what, line);
            if line.ends_with('\n') {
                part.lines += 1;
            }
            if part.lines == PART {
                part.text.pop();
                parts.push(std::mem::take(&mut part));
            }
        }
    }
    if part.text.ends_with('\n') {
        part.text.pop();
    }
    parts.push(part);
    col().w_full().children(parts.into_iter().map(|part| {
        let of = |what: ChangeTag| part.marks.iter().filter(move |(w, ..)| *w == what);
        let end = part.text.len();
        let span = |(what, from, to): &(ChangeTag, usize, usize)| {
            let (ink, fill) = match what {
                ChangeTag::Delete => removed,
                _ => added,
            };
            Span::new(*from, (*to).min(end)).color(ink).bg(fill, 0.0)
        };
        let strikes = of(ChangeTag::Delete).map(|(_, from, to)| (*from, (*to).min(end), None));
        let strikes: Vec<_> = strikes.collect();
        let spans: Vec<Span> = part.marks.iter().map(span).collect();
        let words = text(part.text.clone())
            .font(font)
            .color(k.c.text_base)
            .wrap()
            .w_full()
            .strikes(strikes)
            .spans(spans);
        selectable(words, k)
    }))
}

#[derive(Default)]
struct Part {
    text: String,
    lines: usize,
    marks: Vec<(ChangeTag, usize, usize)>,
}

impl Part {
    fn add(&mut self, what: ChangeTag, words: &str) {
        let from = self.text.len();
        self.text.push_str(words);
        if what != ChangeTag::Equal {
            self.marks.push((what, from, self.text.len()));
        }
    }
}

// A change in the main area.

pub fn on_event(s: &mut Shell, event: &Event) {
    let Event::Opened(target) = event else {
        return;
    };
    match target.clone() {
        Target::Object { uuid, .. } => s.get_mut::<Diffs>().behind = Some(uuid),
        Target::Diff(source) => {
            s.get_mut::<Diffs>().open = Open::Loading;
            load(s, source);
        }
        _ => {}
    }
}

fn load(s: &mut Shell, source: DiffSource) {
    let title = match &source {
        DiffSource::Uncommitted { uuid } => {
            format!("Uncommitted changes · {}", s.objects().label(uuid))
        }
        DiffSource::Given { title, .. } => title.clone(),
        DiffSource::Commit { .. } => String::new(),
    };
    let asked = Target::Diff(source.clone());
    s.spawn_vault(
        Lane::Daemon,
        move |backend, vault| read(backend, &vault.id, source, title),
        move |s, read, _| {
            if *s.target() == asked {
                s.get_mut::<Diffs>().open = match read {
                    Ok((title, files)) => Open::Ready { title, files },
                    Err(why) => Open::Failed(why),
                };
            }
        },
    );
}

fn read(
    backend: &Backend,
    vault: &str,
    source: DiffSource,
    title: String,
) -> Result<(String, Vec<FileDiff>), String> {
    let vault = vault.to_owned();
    let (object, commit) = match source {
        DiffSource::Given { files, .. } => {
            let files = files.iter();
            let files = files.map(|f| FileDiff::new(&f.path, &f.before, &f.after));
            return Ok((title, files.collect()));
        }
        DiffSource::Uncommitted { uuid } => (uuid, None),
        DiffSource::Commit { commit, uuid } => (uuid, Some(commit)),
    };
    let title = match &commit {
        Some(commit) => {
            let call = Call::GitShow {
                vault: vault.clone(),
                commit: Some(commit.clone()),
            };
            let shown = ask(backend, call)?;
            let subject = shown["subject"].as_str().unwrap_or_default();
            let short: String = commit.chars().take(7).collect();
            format!("Changes in {short} · {subject}")
        }
        None => title,
    };
    let call = Call::GitObjectVersions {
        vault,
        object,
        commit,
    };
    let versions: ObjectVersions = serde_json::from_value(ask(backend, call)?).map_err(words)?;
    let file = |f: FileVersions| match f.too_large {
        true => FileDiff {
            path: f.path,
            runs: None,
        },
        false => FileDiff::new(&f.path, &f.before, &f.after),
    };
    Ok((title, versions.files.into_iter().map(file).collect()))
}

fn ask(backend: &Backend, call: Call) -> Result<Value, String> {
    backend.daemon().call(call).map_err(|e| e.message)
}

fn words(e: serde_json::Error) -> String {
    e.to_string()
}

/// Back to what was open before.
fn close(s: &mut Shell, tx: &mut Tx) {
    let object = match s.target() {
        Target::Diff(DiffSource::Commit { uuid, .. } | DiffSource::Uncommitted { uuid }) => {
            Some(uuid.clone())
        }
        _ => s.get::<Diffs>().behind.clone(),
    };
    let object = object.filter(|uuid| s.objects().entry(uuid).is_some());
    let target = object.map_or(Target::Nothing, Target::object);
    s.open(target, How::Replace, tx);
}

fn view(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let (title, body) = match &s.get::<Diffs>().open {
        Open::Loading => (String::new(), col()),
        Open::Failed(why) => (
            String::new(),
            message(&k, "Could not read the changes", why),
        ),
        Open::Ready { title, files: all } => {
            let title = match all.iter().any(FileDiff::is_changed) {
                true => title.clone(),
                false => format!("{title} · no changes in the text"),
            };
            (title, files(all, &k))
        }
    };
    let bar = row()
        .key("read-diff-bar")
        .role("toolbar")
        .label("Changes")
        .w_full()
        .px(16.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
        .child(
            text(title)
                .key("read-diff-title")
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .truncate()
                .grow(1.0),
        )
        .child(
            widgets::secondary("Close diff")
                .icon(&icons::X)
                .on_press(close)
                .build(&k)
                .key("read-diff-close"),
        );
    col()
        .w_full()
        .h_full()
        .fill(k.ext::<Colors>().editor)
        .child(bar)
        .child(
            col()
                .key("read-diff")
                .role("document")
                .label("Changed text")
                .focusable(true)
                .no_focus_ring()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(col().w_full().px(24.0).pt(16.0).pb(48.0).child(body)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs(before: &str, after: &str) -> Vec<(ChangeTag, String)> {
        let runs = word_diff(before, after).into_iter();
        runs.map(|r| (r.what, r.text)).collect()
    }

    #[test]
    fn words_and_spaces_are_compared() {
        use ChangeTag::{Delete, Equal, Insert};
        assert_eq!(
            runs("one two\n", "one three\n"),
            [
                (Equal, "one ".into()),
                (Delete, "two".into()),
                (Insert, "three".into()),
                (Equal, "\n".into()),
            ]
        );
        assert_eq!(runs("a b", "a  b")[1], (Delete, " ".into()));
        assert_eq!(runs("same", "same"), [(Equal, "same".into())]);
    }

    #[test]
    fn the_new_text_is_whole() {
        let (before, after) = ("a (b), c\r\nd", "a [b], 137\n\nd é");
        let runs = word_diff(before, after);
        let without = |tag| {
            let kept = runs.iter().filter(move |r| r.what != tag);
            kept.map(|r| r.text.as_str()).collect::<String>()
        };
        assert_eq!(without(ChangeTag::Delete), after);
        assert_eq!(without(ChangeTag::Insert), before);
    }

    #[test]
    fn a_table_is_called_by_its_name() {
        let heading = |path| FileDiff::new(path, "", "").heading().to_owned();
        assert_eq!(heading("tables/Tasks.csv"), "Tasks");
        assert_eq!(heading("page.md"), "page.md");
    }
}
