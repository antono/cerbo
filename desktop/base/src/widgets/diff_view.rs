//! A read-only view of a word diff.

use super::word_diff::{DiffOp, DiffPiece, DiffRun, diff_counts, fold};
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Shows the runs of [`super::word_diff`] in one text that can be selected:
/// removed text struck through, added text underlined, each in libadwaita's
/// colour for it. Long unchanged text is folded to a button that shows it.
/// Named `name`; its text is `<name>-text`, a fold `<name>-hidden`.
#[derive(Clone)]
pub struct DiffView {
    root: gtk::Box,
    view: gtk::TextView,
    name: String,
    context: Option<usize>,
    folds: Folds,
}

/// The buttons in the text. Each is taken off before its text is deleted: GTK
/// 4.24 crashes when the pointer is over a child that goes with it.
type Folds = Rc<RefCell<Vec<glib::WeakRef<gtk::Button>>>>;

impl DiffView {
    /// `removed` and `added` name the two sides in the legend: "Removed" and
    /// "Added", or "This machine" and "The remote". `context` is the number of
    /// unchanged lines around a change; `None` shows everything.
    pub fn new(name: &str, removed: &str, added: &str, context: Option<usize>) -> Self {
        let view = gtk::TextView::builder()
            .name(format!("{name}-text"))
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk::WrapMode::WordChar)
            .build();
        view.add_css_class("inline");
        // GTK measures the text at the width it had before. A dialog lays out
        // once, so without this the first height would stay: that of a very
        // narrow text.
        if let Some(across) = view.hadjustment() {
            let (weak, last) = (view.downgrade(), Cell::new(0.0));
            across.connect_page_size_notify(move |across| {
                if last.replace(across.page_size()) != across.page_size() {
                    let weak = weak.clone();
                    glib::idle_add_local_once(move || {
                        if let Some(view) = weak.upgrade() {
                            view.queue_resize();
                        }
                    });
                }
            });
        }
        let legend = |text: &str, class: &str, underline, strike| {
            let label = gtk::Label::new(Some(text));
            label.add_css_class(class);
            let attributes = gtk::pango::AttrList::new();
            if underline {
                attributes.insert(gtk::pango::AttrInt::new_underline(gtk::pango::Underline::Single));
            }
            attributes.insert(gtk::pango::AttrInt::new_strikethrough(strike));
            label.set_attributes(Some(&attributes));
            label
        };
        let removed = legend(removed, "error", false, true);
        let added = legend(added, "success", true, false);
        let head = gtk::Box::builder().spacing(12).build();
        head.append(&removed);
        head.append(&added);
        let root = gtk::Box::builder().name(name).orientation(gtk::Orientation::Vertical).spacing(6).build();
        root.append(&head);
        root.append(&view);

        let buffer = view.buffer();
        for tag in [
            gtk::TextTag::builder().name("removed").strikethrough(true).build(),
            gtk::TextTag::builder().name("added").underline(gtk::pango::Underline::Single).build(),
            gtk::TextTag::builder().name("same").build(),
        ] {
            buffer.tag_table().add(&tag);
        }
        let style = adw::StyleManager::default();
        let recolour = glib::clone!(
            #[weak]
            view,
            #[weak]
            removed,
            #[weak]
            added,
            move || colour(&view, &removed, &added)
        );
        root.connect_map({
            let recolour = recolour.clone();
            move |_| recolour()
        });
        // The style sheet changes after the notification.
        let idle = move || {
            glib::idle_add_local_once(recolour.clone());
        };
        let again = idle.clone();
        let watched =
            [style.connect_dark_notify(move |_| idle()), style.connect_high_contrast_notify(move |_| again())];
        let watched = RefCell::new(Vec::from(watched));
        root.connect_destroy(move |_| watched.take().into_iter().for_each(|id| style.disconnect(id)));
        Self { root, view, name: name.into(), context, folds: Folds::default() }
    }

    /// Leave the legend out, where one explains several diffs.
    pub fn without_legend(self) -> Self {
        if let Some(legend) = self.root.first_child() {
            legend.set_visible(false);
        }
        self
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.root.upcast_ref()
    }

    /// Show these runs. Whoever shows the title says when there are none:
    /// `diff_counts` is then `(0, 0)`.
    pub fn show(&self, runs: Vec<DiffRun>) {
        let (removed, added) = diff_counts(&runs);
        let summary = format!("Changed text: {removed} removed, {added} added");
        self.view.update_property(&[gtk::accessible::Property::Label(&summary)]);
        let buffer = self.view.buffer();
        self.folds.take().iter().filter_map(|b| b.upgrade()).for_each(|button| self.view.remove(&button));
        buffer.set_text("");
        let pieces = match self.context {
            Some(context) => fold(runs, context),
            None => runs.into_iter().map(DiffPiece::Run).collect(),
        };
        for piece in pieces {
            let mut end = buffer.end_iter();
            match piece {
                DiffPiece::Run(run) => {
                    let tag = match run.op {
                        DiffOp::Same => "same",
                        DiffOp::Removed => "removed",
                        DiffOp::Added => "added",
                    };
                    buffer.insert_with_tags_by_name(&mut end, &run.text, &[tag]);
                }
                DiffPiece::Hidden { lines, text } => self.fold(&buffer, &mut end, lines, text),
            }
        }
    }

    fn fold(&self, buffer: &gtk::TextBuffer, end: &mut gtk::TextIter, lines: usize, text: String) {
        let start = buffer.create_mark(None, end, true);
        let anchor = buffer.create_child_anchor(end);
        buffer.insert(end, "\n");
        let stop = buffer.create_mark(None, end, true);
        let button = gtk::Button::builder()
            .name(format!("{}-hidden", self.name))
            .label(format!("⋯ {lines} unchanged lines"))
            .tooltip_text("Show Unchanged Lines")
            .build();
        button.add_css_class("flat");
        button.add_css_class("caption");
        self.view.add_child_at_anchor(&button, &anchor);
        self.folds.borrow_mut().push(button.downgrade());
        let (view, folds) = (self.view.downgrade(), self.folds.clone());
        button.connect_clicked(move |button| {
            let (button, text, start, stop) = (button.clone(), text.clone(), start.clone(), stop.clone());
            let (view, folds) = (view.clone(), folds.clone());
            // Not inside the button's own signal.
            glib::idle_add_local_once(move || {
                let Some(view) = view.upgrade() else { return };
                let mut known = folds.borrow_mut();
                let Some(at) = known.iter().position(|b| b.upgrade().as_ref() == Some(&button)) else { return };
                known.remove(at);
                drop(known);
                view.grab_focus();
                view.remove(&button);
                let buffer = view.buffer();
                let (mut from, mut to) = (buffer.iter_at_mark(&start), buffer.iter_at_mark(&stop));
                buffer.delete(&mut from, &mut to);
                buffer.insert_with_tags_by_name(&mut from, &text, &["same"]);
                buffer.delete_mark(&start);
                buffer.delete_mark(&stop);
            });
        });
    }
}

/// The tags take their colours from the legend: a tag cannot get them from the
/// style sheet itself.
fn colour(view: &gtk::TextView, removed: &gtk::Label, added: &gtk::Label) {
    let table = view.buffer().tag_table();
    for (name, legend) in [("removed", removed), ("added", added)] {
        let Some(tag) = table.lookup(name) else { continue };
        let colour = legend.color();
        tag.set_foreground_rgba(Some(&colour));
        tag.set_background_rgba(Some(&colour.with_alpha(0.12)));
    }
}
