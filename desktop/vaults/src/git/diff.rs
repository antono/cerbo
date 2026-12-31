//! What changed in an object, in the main area.

use super::Git;
use super::history::file_heading;
use adw::prelude::*;
use cerbo_ui::widgets::{DiffView, diff_counts, icon_button, keep_with, word_diff};
use cerbo_ui::{AppMsg, Change, News, icons};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The unchanged lines around a change; the rest is folded.
const CONTEXT: usize = 3;

pub(super) fn build(git: &Git) -> (gtk::Widget, gtk::Button) {
    let cx = git.cx();
    let label = |name: &str, class: &str| {
        gtk::Label::builder()
            .name(name)
            .css_classes([class])
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .build()
    };
    let title = label("object-diff-title", "title-2");
    let about = label("object-diff-about", "dimmed");
    let files =
        gtk::Box::builder().name("object-diff-text").orientation(gtk::Orientation::Vertical).spacing(24).build();
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
    content.append(&title);
    content.append(&about);
    files.set_margin_top(12);
    content.append(&files);
    let clamp = adw::Clamp::builder().maximum_size(860).child(&content).build();
    for set in [
        adw::Clamp::set_margin_top,
        adw::Clamp::set_margin_bottom,
        adw::Clamp::set_margin_start,
        adw::Clamp::set_margin_end,
    ] {
        set(&clamp, 18);
    }
    let root = gtk::ScrolledWindow::builder()
        .name("object-diff")
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&clamp)
        .css_classes(["view"])
        .build();
    let close = icon_button("object-diff-close", icons::CLOSE, "Close Changes");
    let sender = cx.clone();
    close.connect_clicked(move |_| sender.send(AppMsg::CloseDiff));

    let shown = RefCell::new(None);
    // The answer for an earlier diff is not wanted any more.
    let turn = Rc::new(Cell::new(0_u64));
    let (app, scroll) = (cx.clone(), root.vadjustment());
    let show = move || {
        let diff = app.state.read().diff.clone();
        if *shown.borrow() == diff {
            return;
        }
        shown.replace(diff.clone());
        turn.set(turn.get() + 1);
        while let Some(child) = files.first_child() {
            files.remove(&child);
        }
        let Some(diff) = diff else { return };
        scroll.set_value(0.0);
        title.set_label(&diff.title);
        about.set_label(&diff.label);
        let headed = diff.files.len() > 1;
        let (now, turn) = (turn.get(), turn.clone());
        let (files, about) = (files.clone(), about.clone());
        app.ask_always(
            move |_| {
                let runs = |f: &cerbo_core::git::FileVersions| (!f.too_large).then(|| word_diff(&f.before, &f.after));
                diff.files.iter().map(|f| (f.path.clone(), runs(f))).collect::<Vec<_>>()
            },
            move |parts| {
                if turn.get() != now {
                    return;
                }
                let same = |p: &(String, Option<Vec<_>>)| p.1.as_ref().is_some_and(|r| diff_counts(r) == (0, 0));
                if parts.iter().all(same) {
                    about.set_label(&format!("{} · no changes in the text", about.label()));
                }
                for (path, runs) in parts {
                    let part = gtk::Box::builder().name("object-diff-file").spacing(6).build();
                    part.set_orientation(gtk::Orientation::Vertical);
                    if headed {
                        let heading = label("object-diff-file-heading", "heading");
                        heading.set_label(file_heading(&path));
                        part.append(&heading);
                    }
                    match runs {
                        Some(runs) => {
                            let view = DiffView::new("object-diff-runs", "Removed", "Added", Some(CONTEXT));
                            view.show(runs);
                            part.append(view.widget());
                        }
                        None => {
                            let note = label("object-diff-too-large", "dimmed");
                            note.set_label("This file is too large to show its changes.");
                            part.append(&note);
                        }
                    }
                    files.append(&part);
                }
            },
        );
    };
    keep_with(
        &root,
        cx.events.subscribe(move |news| {
            if matches!(news, News::State(Change::Main | Change::Vault)) {
                show();
            }
        }),
    );
    (root.upcast(), close)
}
