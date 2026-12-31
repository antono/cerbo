//! The open page as it is drawn: its preview, the colours of its code and what
//! was painted of it so far.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use cerbruno_backend::Lane;
use cerbruno_shell::Shell;
use rune_kit::Kit;
use rune_kit::syntax::{self, Highlighter};

use crate::Write;
use crate::links::State;
use crate::paint::{self, Page, Painted, Tint};
use crate::preview::{self, Aim, Preview};

#[derive(Default)]
pub struct Sheet {
    text: String,
    preview: Preview,
    tints: HashMap<u64, Tints>,
    painted: HashMap<u64, Rc<Painted>>,
    /// The theme of `painted`.
    dark: bool,
    /// Another one whenever everything is painted again.
    pub generation: u64,
    /// How often a text was parsed, for the tests of the budget.
    pub parses: u64,
}

/// The colours of the code in one block.
#[derive(Default)]
struct Tints {
    list: Vec<Tint>,
    /// They were moved along with an edit and are to be made again.
    old: bool,
}

/// Code whose colours are not known: its block, its place there, its language.
type Plain = (u64, usize, String, String);

impl Sheet {
    pub fn preview(&self) -> &Preview {
        &self.preview
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Make the preview of `text`, if it is not the one shown.
    pub fn show(&mut self, text: &str) {
        if self.text == text {
            return;
        }
        self.parses += 1;
        let same = preview::unchanged(&self.text, text);
        let pieces = self.preview.pieces.iter();
        let before: Vec<(usize, u64)> = pieces
            .filter(|p| !p.shown.code.is_empty())
            .map(|p| (p.at, p.shown.id))
            .collect();
        self.preview.update(&self.text, text, same);
        self.keep_tints(&before, text.len(), same);
        text.clone_into(&mut self.text);
        // Not with every key: on a long page this takes longer than the edit.
        if self.painted.len().max(self.tints.len()) > 2 * self.preview.pieces.len() + 137 {
            self.forget_old();
        }
    }

    /// Let go of what was made of blocks that are gone.
    fn forget_old(&mut self) {
        let ids: HashSet<u64> = self.preview.pieces.iter().map(|p| p.shown.id).collect();
        self.painted.retain(|id, _| ids.contains(id));
        self.tints.retain(|id, _| ids.contains(id));
    }

    /// The code of an edited block keeps its colours until the new ones are
    /// known: they move with their text.
    fn keep_tints(&mut self, before: &[(usize, u64)], len: usize, (head, tail): (usize, usize)) {
        let edited = head..self.text.len() - tail;
        let moved = |at: usize| match at {
            _ if at <= edited.start => Some(at),
            _ if at >= edited.end => Some(at + len - self.text.len()),
            _ => None,
        };
        for piece in &self.preview.pieces {
            let id = piece.shown.id;
            if piece.shown.code.is_empty() || self.tints.contains_key(&id) {
                continue;
            }
            let old = before.iter().find(|(at, _)| moved(*at) == Some(piece.at));
            let Some((at, tints)) = old.and_then(|(at, id)| Some((at, self.tints.get(id)?))) else {
                continue;
            };
            let kept = tints.list.iter().filter_map(|(range, tint)| {
                let start = moved(range.start + at)?.checked_sub(piece.at)?;
                let end = moved(range.end + at)?.checked_sub(piece.at)?;
                (start < end).then_some((start..end, *tint))
            });
            let list = kept.collect();
            self.tints.insert(id, Tints { list, old: true });
        }
    }

    /// Paint everything again: the objects or the prefixes changed.
    pub fn repaint(&mut self) {
        self.generation += 1;
        self.painted.clear();
    }

    /// The decorations of the page.
    pub fn paint(&mut self, k: &Kit, state: impl Fn(&Aim) -> State) -> Page {
        if self.dark != k.dark {
            self.dark = k.dark;
            self.repaint();
        }
        let mut page = Page::default();
        for piece in &self.preview.pieces {
            let shown = &piece.shown;
            let painted = self.painted.entry(shown.id).or_insert_with(|| {
                let tints = self.tints.get(&shown.id);
                let tints = tints.map_or(&[][..], |t| t.list.as_slice());
                Rc::new(paint::paint(shown, tints, k, &state))
            });
            page.add(painted, piece.at);
        }
        page
    }

    fn plain(&self) -> Vec<Plain> {
        let mut plain = Vec::new();
        for piece in &self.preview.pieces {
            let id = piece.shown.id;
            if self.tints.get(&id).is_some_and(|t| !t.old) {
                continue;
            }
            for code in &piece.shown.code {
                let text = &self.text[preview::shift(&code.range, piece.at)];
                plain.push((id, code.range.start, code.language.clone(), text.to_owned()));
            }
        }
        plain
    }

    fn tinted(&mut self, tints: HashMap<u64, Vec<Tint>>) {
        for (id, list) in tints {
            // The others belong to a block that was edited meanwhile.
            if self.preview.pieces.iter().any(|p| p.shown.id == id) {
                self.painted.remove(&id);
                self.tints.insert(id, Tints { list, old: false });
            }
        }
    }
}

/// Look up the colours of new code beside the window, so no key waits for them.
pub fn tint(s: &mut Shell) {
    let plain = s.get::<Write>().sheet.borrow().plain();
    if plain.is_empty() {
        return;
    }
    s.spawn(
        Lane::Free,
        move |_| {
            let highlighter = Highlighter::builtin();
            let mut tints: HashMap<u64, Vec<Tint>> = HashMap::new();
            for (id, at, language, code) in plain {
                let list = tints.entry(id).or_default();
                // Guessing the language would colour plain text at random.
                if !syntax::known(&language) {
                    continue;
                }
                let found = highlighter.highlight(Some(&language), &code);
                list.extend(found.iter().filter_map(|(range, paint)| match paint {
                    syntax::Paint::Kind(kind) => Some((preview::shift(range, at), *kind)),
                    _ => None,
                }));
            }
            tints
        },
        |s, tints, _| s.get_mut::<Write>().sheet.get_mut().tinted(tints),
    );
}
