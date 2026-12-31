//! Reading mode and everything drawn from Markdown: links, mentions, pictures,
//! diagrams, the outline, what changed in a text.

mod address;
mod attachments;
mod changes;
mod diff;
mod emoji;
mod known;
mod links;
mod look;
mod markdown;
mod outline;
mod pictures;
mod preview;
mod sorting;
mod syntax;
mod zoom;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use cerbruno_shell::{Backend, Event, Lane, Plugin, Shell};
use rune::{Cx, El, Tx};
use rune_kit::{MarkdownRenderers, math};

pub static PLUGIN: Plugin = Plugin {
    name: "read",
    init,
    viewers: &[preview::VIEWER, pictures::VIEWER, diff::VIEWER],
    tabs: &[attachments::TAB, outline::TAB],
    overlay: Some(overlay),
    on_event: Some(on_event),
    on_key: Some(preview::on_key),
    tick: Some(tick),
    flush: Some(attachments::flush),
    ..Plugin::EMPTY
};

/// What is remembered of the texts on screen.
pub(crate) struct Read {
    /// Also filled while drawing, which only reads the state.
    texts: RefCell<syntax::Texts>,
    /// The order of tables, by the key of their text.
    orders: HashMap<String, markdown::Orders>,
    renderers: MarkdownRenderers,
    /// Tells when a formula is ready. The kit renders it in the background, and
    /// its source shows until then.
    formulas: math::Client,
    /// The first block of the page in reading mode that is in view.
    top: usize,
    /// How wide the page in reading mode was drawn last.
    width: Cell<f32>,
    outline: outline::Outline,
}

/// How often a text was parsed since the app started, for the tests of the
/// speed.
pub fn parses(s: &Shell) -> u64 {
    s.get::<Read>().texts.borrow().parses
}

impl Read {
    /// A text is drawn anew: its tables are as written again.
    fn forget_orders(&mut self, key: &str) {
        self.orders.remove(key);
    }
}

fn init(s: &mut Shell) {
    s.insert(Read {
        texts: RefCell::default(),
        orders: HashMap::new(),
        renderers: markdown::renderers(),
        formulas: math::Client::default(),
        top: 0,
        width: Cell::new(preview::WIDTH),
        outline: outline::Outline::default(),
    });
    s.insert(known::Library::default());
    s.insert(pictures::Pictures::default());
    s.insert(zoom::Zoom::default());
    s.insert(attachments::Attachments::default());
    s.insert(attachments::Deletes::default());
    s.insert(diff::Diffs::default());
    s.insert(changes::Changes::default());
    s.insert(changes::Draft::default());
    let services = s.services_mut();
    services.markdown = markdown::service;
    services.diff = diff::service;
    // Only work in the background gets hold of what wakes the window.
    s.spawn(Lane::Free, Backend::clone, |s, backend, _| {
        let waker = Arc::new(move || backend.wake());
        s.get::<Read>().formulas.set_waker(waker);
    });
}

fn on_event(s: &mut Shell, event: &Event, tx: &mut Tx) {
    known::on_event(s, event);
    preview::on_event(s, event, tx);
    outline::on_event(s, event, tx);
    preview::go_to_place(s, event, tx);
    links::on_event(s, event, tx);
    pictures::on_event(s, event);
    zoom::on_event(s, event, tx);
    attachments::on_event(s, event);
    diff::on_event(s, event);
    changes::on_event(s, event, tx);
}

fn tick(s: &mut Shell, _: f64, tx: &mut Tx) -> bool {
    attachments::delete_waiting(s);
    outline::tick(s, tx);
    let read = known::are_read(s);
    let drawn = s.get::<Read>().formulas.changed();
    changes::tick(s, tx) || read || drawn
}

fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    changes::overlay(s, cx, layer);
    zoom::overlay(s, cx, layer);
}
