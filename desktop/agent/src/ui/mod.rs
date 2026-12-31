//! The widgets of the panel. Each keeps what it drew last and changes only what
//! differs, so that selections, open rows and the reading place stay.

pub mod agilo_form;
pub mod approval;
pub mod comment;
pub mod composer;
pub mod empty;
pub mod feed;
pub mod field;
pub mod message;
pub mod options;
pub mod sessions;
pub mod settings;
pub mod text_menu;
pub mod tools;

use gtk::prelude::*;

pub fn column(name: &str, spacing: i32) -> gtk::Box {
    gtk::Box::builder().name(name).orientation(gtk::Orientation::Vertical).spacing(spacing).build()
}

pub fn row(name: &str, spacing: i32) -> gtk::Box {
    gtk::Box::builder().name(name).spacing(spacing).build()
}

/// A label that wraps, at the start of its line.
pub fn text(name: &str, text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .name(name)
        .label(text)
        .css_classes(classes.to_vec())
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .build()
}

/// [`text`] that can be selected and copied.
pub fn selectable(name: &str, content: &str, classes: &[&str]) -> gtk::Label {
    let label = text(name, content, classes);
    label.set_selectable(true);
    // Otherwise the focus selects all of it.
    label.set_focus_on_click(true);
    label
}

/// One line that is cut when the room ends.
pub fn line(name: &str, text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .name(name)
        .label(text)
        .css_classes(classes.to_vec())
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build()
}

/// One line that is never cut, for a few characters that must be read whole.
pub fn whole(name: &str, text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder().name(name).label(text).css_classes(classes.to_vec()).xalign(0.0).build()
}

pub fn clear(list: &impl IsA<gtk::Widget>) {
    while let Some(child) = list.as_ref().first_child() {
        child.unparent();
    }
}

/// Take the rows out. `GtkListBox::remove_all` takes the placeholder too, and
/// the list would never again say that it is empty.
pub fn clear_rows(list: &gtk::ListBox) {
    while let Some(row) = list.row_at_index(0) {
        list.remove(&row);
    }
}

/// Set a text and show the label only while there is one.
pub fn say(label: &gtk::Label, text: Option<&str>) {
    label.set_visible(text.is_some());
    label.set_label(text.unwrap_or(""));
}

/// Of these classes the widget has only `one`.
pub fn only_class(widget: &impl IsA<gtk::Widget>, all: &[&str], one: &str) {
    for class in all {
        if *class == one {
            widget.as_ref().add_css_class(class);
        } else {
            widget.as_ref().remove_css_class(class);
        }
    }
}
