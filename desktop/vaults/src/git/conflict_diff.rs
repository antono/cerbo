//! A text conflict, place by place: what this machine has, what the remote
//! has, and what the person decides.

use super::places::{Choice, Place, Segment, resolved, segments, shown};
use cerbo_services::daemon::Conflict;
use cerbo_ui::widgets::{DiffView, word_diff};
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Every place with its bar, and the button that uses the result.
struct Review {
    segments: Vec<Segment>,
    choices: RefCell<Vec<Option<Choice>>>,
    progress: gtk::Label,
    hint: gtk::Label,
    accept: gtk::Button,
}

fn text(name: &str, text: &str) -> gtk::Label {
    // Without the last line break, which would show as an empty line.
    let text = text.strip_suffix('\n').unwrap_or(text);
    gtk::Label::builder()
        .name(name)
        .label(text)
        .css_classes(["monospace"])
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .selectable(true)
        .build()
}

fn button(name: &str, label: &str, tooltip: &str) -> gtk::Button {
    gtk::Button::builder().name(name).label(label).use_underline(true).tooltip_text(tooltip).build()
}

/// `None` when the conflict is not one of two texts. `take` gets the page.
pub(super) fn build(conflict: &Conflict, take: impl Fn(String) + 'static) -> Option<gtk::Widget> {
    let segments = segments(conflict)?;
    let total = segments.iter().filter(|s| matches!(s, Segment::Place(_))).count();
    let root = gtk::Box::builder().name("conflict-diff").orientation(gtk::Orientation::Vertical).spacing(12).build();
    let progress = gtk::Label::builder().name("conflict-diff-progress").css_classes(["dim-label", "numeric"]).build();
    let head = adw::WrapBox::builder().child_spacing(12).line_spacing(6).build();
    head.append(&side("This machine", "error", true));
    head.append(&side("The remote", "success", false));
    head.append(&progress);
    root.append(&head);

    let accept = button("conflict-diff-use", "_Use This Text", "Resolve the conflict with this text");
    let hint = gtk::Label::builder()
        .name("conflict-diff-undecided")
        .label("Decide every conflict to use the text.")
        .css_classes(["dim-label"])
        .xalign(0.0)
        .wrap(true)
        .build();
    let review = Rc::new(Review {
        choices: RefCell::new(vec![None; total]),
        segments,
        progress,
        hint: hint.clone(),
        accept: accept.clone(),
    });
    let last = review.segments.len().saturating_sub(1);
    let mut number = 0;
    for (i, segment) in review.segments.iter().enumerate() {
        match segment {
            Segment::Same(same) => {
                let cut = shown(same, i > 0, i < last);
                if !cut.head.is_empty() {
                    root.append(&text("conflict-diff-same", &cut.head));
                }
                if cut.hidden > 0 {
                    let lines = if cut.hidden == 1 { "line" } else { "lines" };
                    let note = format!("⋯ {} unchanged {lines}", cut.hidden);
                    root.append(
                        &gtk::Label::builder()
                            .name("conflict-diff-hidden")
                            .label(note)
                            .css_classes(["dim-label", "caption"])
                            .xalign(0.0)
                            .build(),
                    );
                }
                if !cut.tail.is_empty() {
                    root.append(&text("conflict-diff-same", &cut.tail));
                }
            }
            Segment::Place(place) => {
                root.append(&place_widget(&review, place, number, total));
                number += 1;
            }
        }
    }
    let foot = adw::WrapBox::builder().child_spacing(12).line_spacing(6).align(1.0).build();
    foot.append(&hint);
    foot.append(&accept);
    root.append(&foot);
    let result = review.clone();
    accept.connect_clicked(move |_| {
        if let Some(page) = resolved(&result.segments, &result.choices.borrow()) {
            take(page);
        }
    });
    review.count();
    Some(root.upcast())
}

/// One entry of the legend, marked like the text it explains.
fn side(name: &str, class: &str, removed: bool) -> gtk::Label {
    let label = gtk::Label::builder().label(name).css_classes([class]).build();
    let marks = gtk::pango::AttrList::new();
    if removed {
        marks.insert(gtk::pango::AttrInt::new_strikethrough(true));
    } else {
        marks.insert(gtk::pango::AttrInt::new_underline(gtk::pango::Underline::Single));
    }
    label.set_attributes(Some(&marks));
    label
}

impl Review {
    fn count(&self) {
        let choices = self.choices.borrow();
        let decided = choices.iter().flatten().count();
        self.progress.set_label(&format!("{decided} of {} decided", choices.len()));
        self.hint.set_visible(decided < choices.len());
        self.accept.set_sensitive(decided == choices.len());
    }
}

fn place_widget(review: &Rc<Review>, place: &Place, number: usize, total: usize) -> gtk::Widget {
    let root = gtk::Box::builder()
        .name("conflict-place")
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .accessible_role(gtk::AccessibleRole::Group)
        .build();
    let name = format!("Conflict {} of {total}", number + 1);
    root.update_property(&[gtk::accessible::Property::Label(&name)]);
    let state = gtk::Label::builder().name("conflict-place-state").css_classes(["heading"]).xalign(0.0).wrap(true);
    let state = state.build();
    let remote = button("conflict-place-accept", "_Accept", "Take the remote’s text here");
    let local = button("conflict-place-reject", "_Reject", "Keep this machine’s text here");
    let both = button("conflict-place-both", "_Keep Both", "Keep this machine’s text, then the remote’s");
    let undo = button("conflict-place-undo", "U_ndo", "Decide again");
    let bar = adw::WrapBox::builder().child_spacing(6).line_spacing(6).build();
    for b in [&remote, &local, &both, &undo] {
        bar.append(b);
    }
    let diff = DiffView::new("conflict-place-diff", "This machine", "The remote", None).without_legend();
    diff.show(word_diff(&place.local, &place.remote));
    let chosen = text("conflict-place-text", "");
    for part in [state.upcast_ref::<gtk::Widget>(), bar.upcast_ref(), diff.widget(), chosen.upcast_ref()] {
        root.append(part);
    }
    let choose = {
        let review = review.clone();
        let (place, diff) = (place.clone(), diff.widget().clone());
        let decide = [remote.clone(), local.clone(), both.clone()];
        let undo = undo.clone();
        Rc::new(move |choice: Option<Choice>| {
            review.choices.borrow_mut()[number] = choice;
            let said = match choice {
                None => String::new(),
                Some(Choice::Remote) => " · Accepted: the remote’s text".into(),
                Some(Choice::Local) => " · Rejected: this machine’s text kept".into(),
                Some(Choice::Both) => " · Both kept".into(),
            };
            state.set_label(&format!("{name}{said}"));
            // The focus must not fall off a button that goes.
            undo.set_visible(choice.is_some());
            let focus = decide.iter().chain([&undo]).any(|b| b.has_focus());
            if focus && choice.is_some() {
                undo.grab_focus();
            }
            decide.iter().for_each(|b| b.set_visible(choice.is_none()));
            if focus && choice.is_none() {
                decide[0].grab_focus();
            }
            diff.set_visible(choice.is_none());
            chosen.set_visible(choice.is_some());
            if let Some(choice) = choice {
                let page = place.chosen(choice);
                chosen.set_label(page.strip_suffix('\n').unwrap_or(&page));
            }
            review.count();
        })
    };
    choose(None);
    for (button, choice) in
        [(remote, Some(Choice::Remote)), (local, Some(Choice::Local)), (both, Some(Choice::Both)), (undo, None)]
    {
        let choose = choose.clone();
        button.connect_clicked(move |_| choose(choice));
    }
    root.upcast()
}
