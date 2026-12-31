//! Where the person was in each page: the caret and the scroll, kept per vault
//! and page in the file the old app also uses.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use cerbo_core::cursor_positions::{CursorPosition, load_cursor_position, save_cursor_position};
use cerbo_core::layout;
use cerbruno_backend::{Lane, no_panic};
use cerbruno_shell::{Flush, Mode, Shell};
use rune::text::Affinity;
use rune::{ScrollPos, ScrollSource, Tx};

use crate::{FIELD, PADDING, Write, page_key};

/// How long after the last edit the position is stored, in seconds.
pub const STORE_AFTER: f64 = 1.0;

#[derive(Default)]
pub struct Places {
    /// Newer than the file: a page is often left and opened again at once.
    known: HashMap<(String, String), CursorPosition>,
    /// The page whose caret stands where the person left it. Until then it says
    /// nothing about the person.
    restored: Option<String>,
    /// The page that is laid out, and how it is scrolled.
    view: Option<(String, ScrollPos)>,
    /// Where the page is still to scroll; `Some(None)` is to its end. The page
    /// may get its full height only after it is first shown, so this stays until
    /// the page is there, or the person goes on.
    wanted: Option<Option<f32>>,
    /// The caret when that was asked. Somewhere else means that the person, or
    /// the outline, went on.
    caret: usize,
    storing: usize,
}

/// The line and the column of a place in the text, both from 1. The column
/// counts UTF-16 units, as the old app does.
fn line_and_column(text: &str, at: usize) -> (u32, u32) {
    let before = &text[..at];
    let line = before.bytes().filter(|b| *b == b'\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    let column = before[start..].encode_utf16().count() + 1;
    (line as u32, column as u32)
}

/// Where the caret goes, and how far the page scrolls; `None` is to its end.
fn resolve(text: &str, stored: Option<&CursorPosition>) -> (usize, Option<f32>) {
    let start_of = |line: u32| match line {
        0 => None,
        1 => Some(0),
        _ => {
            let mut breaks = text.match_indices('\n');
            breaks.nth(line as usize - 2).map(|(i, _)| i + 1)
        }
    };
    let stored = stored.filter(|p| p.line > 0);
    let Some(start) = start_of(stored.map_or(2, |p| p.line)) else {
        return (text.len(), None);
    };
    let Some(stored) = stored else {
        return (start, Some(0.0));
    };
    let line = text[start..].split('\n').next().unwrap_or_default();
    let mut left = (stored.column as usize).saturating_sub(1);
    let column = line.char_indices().find(|(_, c)| {
        let past = left == 0;
        left = left.saturating_sub(c.len_utf16());
        past
    });
    let at = start + column.map_or(line.len(), |(i, _)| i);
    let scroll = stored.scroll_top as f32;
    (
        at,
        Some(if scroll.is_finite() {
            scroll.max(0.0)
        } else {
            0.0
        }),
    )
}

/// The page is no longer written in, though it may still be open.
pub fn leave(s: &mut Shell) {
    keep(s);
    forget(s);
}

/// The page is not on the screen any more. When it comes back it is laid out
/// anew, and only then can it scroll.
pub fn forget(s: &mut Shell) {
    let places = &mut s.get_mut::<Write>().places;
    places.restored = None;
    places.view = None;
    places.wanted = None;
}

/// The vault closes. What still runs for it never answers.
pub fn closing(s: &mut Shell) {
    forget(s);
    s.get_mut::<Write>().places.storing = 0;
}

/// Remember the place in the page that is written in, and store it.
pub fn keep(s: &mut Shell) {
    let (Some(doc), Some(vault)) = (s.doc(), s.vault()) else {
        return;
    };
    let uuid = doc.uuid().to_owned();
    let places = &s.get::<Write>().places;
    if places.restored.as_ref() != Some(&uuid) {
        return;
    }
    let (line, column) = line_and_column(doc.text(), doc.edit().range().1);
    let view = places.view.as_ref().filter(|(page, _)| *page == uuid);
    let scroll = match places.wanted {
        // The page did not get there yet.
        Some(Some(wanted)) => wanted,
        _ => view.map_or(0.0, |(_, at)| at.offset[1]),
    };
    let position = CursorPosition {
        line,
        column,
        scroll_top: scroll.into(),
    };
    let key = (vault.id.clone(), uuid);
    if places.known.get(&key) == Some(&position) {
        return;
    }
    let places = &mut s.get_mut::<Write>().places;
    places.known.insert(key.clone(), position);
    places.storing += 1;
    s.spawn_vault(
        Lane::Files,
        move |backend, vault| {
            let (id, uuid) = key;
            let pages = layout::objects_dir(&vault.root);
            let exists = |page: &str| pages.join(page).exists();
            // In Cerbo's own folder: the place is no part of the vault.
            // Without an answer nobody could leave the page.
            no_panic(|| save_cursor_position(backend.dirs(), &id, &uuid, position, exists))
        },
        |s, stored, _| {
            s.get_mut::<Write>().places.storing -= 1;
            // Only the caret's place is lost, and the next one is stored again.
            if let Err(e) = stored {
                eprintln!("cerbruno: the place in the page was not stored: {e}");
            }
        },
    );
}

/// The vault, or the app, is about to close.
pub fn flush(s: &mut Shell) -> Flush {
    keep(s);
    match s.get::<Write>().places.storing {
        0 => Flush::Clean,
        _ => Flush::Saving,
    }
}

/// Another page is shown, or this one is written in again: put the caret where
/// the person left it.
pub fn restore(s: &mut Shell, tx: &mut Tx) {
    let (Some(doc), Some(vault)) = (s.doc(), s.vault()) else {
        return;
    };
    let uuid = doc.uuid().to_owned();
    let revision = doc.revision();
    let key = (vault.id.clone(), uuid.clone());
    let places = &mut s.get_mut::<Write>().places;
    if places.restored.as_ref() == Some(&uuid) {
        // Only another place in the page was asked for: the caret stays.
        return;
    }
    places.restored = None;
    if let Some(known) = places.known.get(&key).copied() {
        return go(s, Some(&known), tx);
    }
    tx.focus_when_shown(FIELD, false);
    s.spawn_vault(
        Lane::Files,
        move |backend, _| load_cursor_position(backend.dirs(), &key.0, &key.1),
        move |s, stored, tx| {
            let here = |s: &Shell| {
                s.mode() == Mode::Write
                    && s.doc()
                        .is_some_and(|d| d.uuid() == uuid && d.revision() == revision)
                    && s.get::<Write>().places.restored.is_none()
            };
            // The person may have gone on meanwhile.
            if here(s) {
                go(s, stored.ok().flatten().as_ref(), tx);
            }
        },
    );
}

fn go(s: &mut Shell, stored: Option<&CursorPosition>, tx: &mut Tx) {
    let Some(doc) = s.doc() else {
        return;
    };
    let (at, scroll) = resolve(doc.text(), stored);
    if let Some(edit) = s.doc_edit() {
        edit.set_caret(at);
    }
    here(s);
    let places = &mut s.get_mut::<Write>().places;
    (places.wanted, places.caret) = (Some(scroll), at);
    tx.focus_when_shown(FIELD, false);
    scroll_to_wanted(s, tx);
}

/// The caret of the open page stands where the person wants it: nothing moves
/// it, or the page, back to where they were.
pub fn here(s: &mut Shell) {
    let uuid = s.doc().map(|d| d.uuid().to_owned());
    let places = &mut s.get_mut::<Write>().places;
    places.restored = uuid;
    places.wanted = None;
}

/// The page `uuid` scrolled, or was laid out in another size.
pub fn scrolled(s: &mut Shell, uuid: &str, at: ScrollPos, tx: &mut Tx) {
    // Nothing that is drawn depends on it.
    tx.live_only();
    if s.doc().is_none_or(|d| d.uuid() != uuid) {
        return;
    }
    let places = &mut s.get_mut::<Write>().places;
    if matches!(at.source, ScrollSource::Direct | ScrollSource::Momentum) {
        places.wanted = None;
    }
    places.view = Some((uuid.to_owned(), at));
    scroll_to_wanted(s, tx);
}

/// Once the page is laid out: scroll it as it was, and further if that hides
/// the caret, because the window or the text above it changed.
fn scroll_to_wanted(s: &mut Shell, tx: &mut Tx) {
    let Some(doc) = s.doc() else {
        return;
    };
    let (uuid, caret) = (doc.uuid().to_owned(), doc.edit().range().1);
    let places = &s.get::<Write>().places;
    let Some((_, at)) = places.view.as_ref().filter(|(page, _)| *page == uuid) else {
        return;
    };
    let (at, Some(wanted)) = (*at, places.wanted) else {
        return;
    };
    if places.caret != caret {
        s.get_mut::<Write>().places.wanted = None;
        return;
    }
    // Both rows are read before anything scrolls.
    let first = Rc::new(Cell::new(None));
    let known = first.clone();
    row_of(tx, 0, move |_, row, _| known.set(row));
    row_of(tx, caret, move |s, row, tx| {
        let caret = first.get().zip(row).map(|(first, row)| {
            let top = PADDING + row[1] - first[1];
            (top, row[3])
        });
        let (aim, done) = aim(wanted, &at, caret);
        let places = &mut s.get_mut::<Write>().places;
        if places.wanted != Some(wanted) {
            return;
        }
        if done {
            places.wanted = None;
        } else if at.offset[1] != aim {
            tx.scroll_to_instant(page_key(&uuid), 0.0, aim);
        }
    });
}

/// How far to scroll a page that is laid out as `at` says, and whether it is
/// there for good. `caret` is the top and the height of the row of the caret.
fn aim(wanted: Option<f32>, at: &ScrollPos, caret: Option<(f32, f32)>) -> (f32, bool) {
    let (max, height) = (at.max[1], at.viewport[1]);
    let scroll = wanted.unwrap_or(max).min(max);
    let aim = caret.map_or(scroll, |(top, row)| showing(scroll, height, top, row));
    // A page that is too short may still grow.
    let long_enough = wanted.is_some_and(|wanted| wanted <= max);
    (aim, long_enough && (at.offset[1] - aim).abs() < 1.0)
}

/// Go on with the place of the caret at `at`.
fn row_of(
    tx: &mut Tx,
    at: usize,
    then: impl FnOnce(&mut Shell, Option<[f32; 4]>, &mut Tx) + 'static,
) {
    tx.text_caret_geometry(
        FIELD,
        at,
        Affinity::Downstream,
        move |s: &mut Shell, g, tx| then(s, g.map(|g| g.rect), tx),
    );
}

/// `scroll` moved as little as needed to show a row at `top`.
fn showing(scroll: f32, height: f32, top: f32, row: f32) -> f32 {
    if top < scroll {
        top.max(0.0)
    } else if top + row > scroll + height {
        (top + row - height).max(0.0)
    } else {
        scroll
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(line: u32, column: u32, scroll_top: f64) -> CursorPosition {
        CursorPosition {
            line,
            column,
            scroll_top,
        }
    }

    #[test]
    fn a_place_is_a_line_and_a_column() {
        let text = "# Title\nBé𝄞y\nMore";
        assert_eq!(line_and_column(text, 0), (1, 1));
        assert_eq!(line_and_column(text, 8), (2, 1));
        // The clef takes two UTF-16 units.
        let y = text.find('y').unwrap();
        assert_eq!(line_and_column(text, y), (2, 5));
        for at in text.char_indices().map(|(i, _)| i) {
            let (line, column) = line_and_column(text, at);
            let there = resolve(text, Some(&stored(line, column, 137.0)));
            assert_eq!(there, (at, Some(137.0)));
        }
    }

    #[test]
    fn the_caret_stays_in_view() {
        assert_eq!(showing(1370.0, 400.0, 1500.0, 24.0), 1370.0);
        assert_eq!(showing(1370.0, 400.0, 137.0, 24.0), 137.0);
        assert_eq!(showing(0.0, 400.0, 1370.0, 24.0), 994.0);
        assert_eq!(showing(1370.0, 400.0, 1760.0, 24.0), 1384.0);
    }

    #[test]
    fn a_page_that_grows_scrolls_on() {
        let laid = |offset: f32, max: f32| {
            let mut at = ScrollPos::default();
            (at.offset[1], at.max[1], at.viewport[1]) = (offset, max, 400.0);
            at
        };
        // The caret is in view at 1370.
        let caret = Some((1500.0, 24.0));
        assert_eq!(aim(Some(1370.0), &laid(0.0, 0.0), None), (0.0, false));
        assert_eq!(
            aim(Some(1370.0), &laid(0.0, 3000.0), caret),
            (1370.0, false)
        );
        assert_eq!(
            aim(Some(1370.0), &laid(1124.0, 3000.0), caret),
            (1370.0, false)
        );
        assert_eq!(
            aim(Some(1370.0), &laid(1370.0, 3000.0), caret),
            (1370.0, true)
        );
        // Its end is wherever it ends by then.
        assert_eq!(aim(None, &laid(137.0, 137.0), None), (137.0, false));
        assert_eq!(aim(None, &laid(137.0, 1370.0), None), (1370.0, false));
    }

    #[test]
    fn a_place_that_is_gone_moves() {
        let text = "# Title\nBody\nMore";
        assert_eq!(resolve(text, None), (8, Some(0.0)));
        assert_eq!(resolve(text, Some(&stored(0, 4, 5.0))), (8, Some(0.0)));
        assert_eq!(resolve(text, Some(&stored(2, 137, 5.0))), (12, Some(5.0)));
        assert_eq!(
            resolve(text, Some(&stored(137, 1, 5.0))),
            (text.len(), None)
        );
        assert_eq!(resolve("# Title", None), (7, None));
        assert_eq!(resolve(text, Some(&stored(2, 1, -5.0))), (8, Some(0.0)));
        assert_eq!(
            resolve(text, Some(&stored(2, 1, f64::INFINITY))),
            (8, Some(0.0))
        );
    }
}
