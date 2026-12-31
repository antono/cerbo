//! One page's text: a buffer that holds exactly the Markdown, with its undo
//! history, and what was read from it.

use super::looks::Tags;
use cerbo_ui_markdown::{Context, Live, OverlayKind, line_starts};
use sourceview5::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

/// A line whose tags are not known.
pub const UNKNOWN: u64 = u64::MAX;

/// Which picture or table: its content, and the how manieth with the same.
pub type BlockKey = (u64, usize);

pub struct Doc {
    pub buffer: sourceview5::Buffer,
    /// The hash of the tags that each line has now.
    pub applied: RefCell<Vec<u64>>,
    /// Whether the buffer took the text as it is. If not, never save it.
    pub exact: bool,
    /// The text changed since `live` was made.
    stale: Cell<bool>,
    text: RefCell<Rc<str>>,
    /// The text that the last [`super::Event::Text`] was about.
    told: RefCell<Rc<str>>,
    live: RefCell<Rc<Live>>,
    context: RefCell<Rc<Context>>,
    keys: RefCell<Rc<Vec<Option<BlockKey>>>>,
}

fn content(buffer: &sourceview5::Buffer) -> Rc<str> {
    buffer.text(&buffer.start_iter(), &buffer.end_iter(), true).as_str().into()
}

impl Doc {
    pub fn new(tags: &Tags, text: &str, context: &Rc<Context>) -> Rc<Self> {
        let buffer = sourceview5::Buffer::new(Some(&tags.table));
        // Its scheme is a light one with black text: the theme colours the text.
        buffer.set_style_scheme(None::<&sourceview5::StyleScheme>);
        buffer.set_highlight_syntax(false);
        buffer.set_highlight_matching_brackets(false);
        // Newlines at the end of the file are the person's.
        buffer.set_implicit_trailing_newline(false);
        buffer.begin_irreversible_action();
        buffer.set_text(text);
        buffer.end_irreversible_action();
        buffer.place_cursor(&buffer.start_iter());
        let held = content(&buffer);
        let doc = Rc::new(Self {
            applied: RefCell::new(vec![0; buffer.line_count() as usize]),
            exact: &*held == text,
            buffer,
            stale: Cell::new(true),
            told: RefCell::new(held.clone()),
            text: RefCell::new(held),
            live: RefCell::default(),
            context: RefCell::new(context.clone()),
            keys: RefCell::default(),
        });
        // Undo comes here too.
        let weak = Rc::downgrade(&doc);
        doc.buffer.connect_insert_text(move |_, at, text| {
            let Some(doc) = weak.upgrade() else { return };
            let mut applied = doc.applied.borrow_mut();
            let line = at.line() as usize;
            let before = applied.len();
            applied[line] = UNKNOWN;
            applied.splice(line + 1..line + 1, std::iter::repeat_n(UNKNOWN, line_starts(text).len() - 1));
            debug_assert!(applied.len() >= before);
        });
        let weak = Rc::downgrade(&doc);
        doc.buffer.connect_delete_range(move |_, start, end| {
            let Some(doc) = weak.upgrade() else { return };
            let (a, b) = (start.line().min(end.line()) as usize, start.line().max(end.line()) as usize);
            let mut applied = doc.applied.borrow_mut();
            applied.drain(a + 1..=b);
            applied[a] = UNKNOWN;
        });
        let weak = Rc::downgrade(&doc);
        doc.buffer.connect_changed(move |buffer| {
            let Some(doc) = weak.upgrade() else { return };
            doc.stale.set(true);
            // `\r` and `\n` that meet or part change the number of lines in
            // ways the two handlers above do not see.
            let lines = buffer.line_count() as usize;
            let mut applied = doc.applied.borrow_mut();
            if applied.len() != lines {
                *applied = vec![UNKNOWN; lines];
            }
        });
        doc
    }

    pub fn is_stale(&self) -> bool {
        self.stale.get()
    }

    /// What the vault knows changed: links and pictures are looked up again.
    pub fn set_context(&self, context: &Rc<Context>) {
        if !Rc::ptr_eq(&self.context.borrow(), context) {
            self.context.replace(context.clone());
            self.stale.set(true);
        }
    }

    pub fn text(&self) -> Rc<str> {
        self.live();
        self.text.borrow().clone()
    }

    /// Whether the text is another one than at the last call.
    pub fn is_news(&self) -> bool {
        let now = self.text();
        let before = self.told.replace(now.clone());
        !Rc::ptr_eq(&before, &now) && before != now
    }

    /// What the text says now.
    pub fn live(&self) -> Rc<Live> {
        if self.stale.replace(false) {
            let text = content(&self.buffer);
            let live = Live::new(&text, &self.context.borrow());
            self.keys.replace(Rc::new(keys(&live)));
            self.live.replace(Rc::new(live));
            self.text.replace(text);
        }
        self.live.borrow().clone()
    }

    /// The key of each of [`Live::overlays`]; only pictures and tables have one.
    pub fn keys(&self) -> Rc<Vec<Option<BlockKey>>> {
        self.live();
        self.keys.borrow().clone()
    }

    pub fn byte_of(&self, at: &gtk::TextIter) -> usize {
        let live = self.live();
        live.lines.get(at.line() as usize).map_or(0, |l| l + at.line_index() as usize)
    }

    pub fn iter_at(&self, byte: usize) -> gtk::TextIter {
        let live = self.live();
        let byte = byte.min(live.text().len());
        let line = live.line_of(byte);
        self.buffer
            .iter_at_line_index(line as i32, (byte - live.lines[line]) as i32)
            .unwrap_or_else(|| self.buffer.end_iter())
    }

    pub fn caret_iter(&self) -> gtk::TextIter {
        self.buffer.iter_at_mark(&self.buffer.get_insert())
    }

    pub fn caret(&self) -> usize {
        self.byte_of(&self.caret_iter())
    }

    pub fn selection(&self) -> Range<usize> {
        let (a, b) = (self.caret(), self.byte_of(&self.buffer.iter_at_mark(&self.buffer.selection_bound())));
        a.min(b)..a.max(b)
    }

    /// Select a range; the caret is at its end.
    pub fn select(&self, range: Range<usize>) {
        self.buffer.select_range(&self.iter_at(range.end), &self.iter_at(range.start));
    }

    /// Whether `byte` is in a block of code.
    pub fn in_code(&self, byte: usize) -> bool {
        self.live().codes.iter().any(|c| c.body.start <= byte && byte < c.body.end.max(c.body.start + 1))
    }
}

fn keys(live: &Live) -> Vec<Option<BlockKey>> {
    let mut seen: HashMap<u64, usize> = HashMap::new();
    let key = |what: &OverlayKind, range: &Range<usize>| {
        let mut hash = DefaultHasher::new();
        match what {
            OverlayKind::Image { source, alt, .. } => (source, alt).hash(&mut hash),
            OverlayKind::Table(_) => live.text()[range.clone()].hash(&mut hash),
            _ => return None,
        }
        let hash = hash.finish();
        let nth = seen.entry(hash).or_default();
        *nth += 1;
        Some((hash, *nth))
    };
    let mut key = key;
    live.overlays.iter().map(|o| key(&o.what, &o.range)).collect()
}
