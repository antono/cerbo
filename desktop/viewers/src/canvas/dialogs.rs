//! What the canvas asks: a text, a web address, a label, an object.

use super::text::web_address;
use adw::prelude::*;
use cerbo_core::object::ObjectType;
use cerbo_ui::widgets::{Check, Choice, ChoiceList, Form};
use cerbo_ui::{AreaCx, icons};
use gtk::{gdk, glib};
use std::cell::RefCell;

/// How many objects the list for a card shows at once.
const MOST_OBJECTS: usize = 50;

/// The second line of an object to choose, which the search reads too: what it
/// is and where.
fn object_detail(object_type: ObjectType, folder: Option<&str>) -> String {
    match folder.map(str::trim).filter(|folder| !folder.is_empty()) {
        Some(folder) => format!("{} · {folder}", object_type.label()),
        None => object_type.label().into(),
    }
}

/// The text of a card; `None` for a new one, which must not be empty.
pub fn ask_text(cx: &AreaCx, text: Option<&str>, done: impl Fn(String) + 'static) {
    let is_new = text.is_none();
    let (title, verb) = if is_new { ("Add Text", "_Add") } else { ("Edit Text", "_Save") };
    let form = Form::new("canvas-text", title, verb);
    form.describe("The text of the card, in Markdown.");
    let view = gtk::TextView::builder()
        .name("canvas-text-input")
        .monospace(true)
        .accepts_tab(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .top_margin(12)
        .bottom_margin(12)
        .left_margin(12)
        .right_margin(12)
        .build();
    view.update_property(&[gtk::accessible::Property::Label("Text of the card (Markdown)")]);
    view.buffer().set_text(text.unwrap_or(""));
    let scroll = gtk::ScrolledWindow::builder().child(&view).min_content_height(137).max_content_height(320).build();
    scroll.set_propagate_natural_height(true);
    scroll.set_overflow(gtk::Overflow::Hidden);
    scroll.add_css_class("card");
    scroll.add_css_class("canvas-writing");
    form.row(&scroll);
    let buffer = view.buffer();
    let written = move || buffer.text(&buffer.start_iter(), &buffer.end_iter(), true).to_string();
    let now = written.clone();
    form.check(move || if is_new { Check::filled(&now()) } else { Check::Fine });
    // The buffer keeps the form until the dialog is closed.
    let changing = form.clone();
    let id = view.buffer().connect_changed(move |_| changing.refresh());
    let (id, buffer) = (RefCell::new(Some(id)), view.buffer());
    form.dialog().connect_closed(move |_| id.take().into_iter().for_each(|id| buffer.disconnect(id)));

    let keys = gtk::EventControllerKey::new();
    let dialog = form.dialog().downgrade();
    keys.connect_key_pressed(move |_, key, _, state| {
        let enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter);
        if !enter || !state.contains(gdk::ModifierType::CONTROL_MASK) {
            return glib::Propagation::Proceed;
        }
        if let Some(submit) = dialog.upgrade().and_then(|d| d.default_widget()) {
            submit.activate();
        }
        glib::Propagation::Stop
    });
    view.add_controller(keys);
    form.on_submit(move || {
        done(written());
        std::future::ready(Ok(()))
    });
    form.dialog().set_focus(Some(&view));
    form.present(cx);
    let end = view.buffer().end_iter();
    view.buffer().place_cursor(&end);
}

pub fn ask_link(cx: &AreaCx, done: impl Fn(String) + 'static) {
    let form = Form::new("canvas-link", "Add Link", "_Add");
    let row = adw::EntryRow::builder().name("canvas-link-input").title("Web Address").build();
    row.set_input_purpose(gtk::InputPurpose::Url);
    form.entry(&row, |text| match web_address(text) {
        Some(_) => Check::Fine,
        None if text.trim().is_empty() => Check::Missing,
        None => Check::Wrong("Type a web address, such as example.org.".into()),
    });
    form.on_submit(move || {
        if let Some(url) = web_address(&row.text()) {
            done(url);
        }
        std::future::ready(Ok(()))
    });
    form.present(cx);
}

pub fn ask_label(cx: &AreaCx, label: &str, done: impl Fn(String) + 'static) {
    let form = Form::new("canvas-label", "Edge Label", "_Save");
    form.describe("A known prefixed name such as schema:author also links the two objects in the graph.");
    let row = adw::EntryRow::builder().name("canvas-label-input").title("Label").text(label).build();
    form.entry(&row, |_| Check::Fine);
    row.select_region(0, -1);
    form.on_submit(move || {
        done(row.text().trim().to_owned());
        std::future::ready(Ok(()))
    });
    form.present(cx);
}

/// An object of the vault for a card; `canvas` itself is not offered.
pub fn ask_object(cx: &AreaCx, canvas: &str, done: impl Fn(String) + 'static) {
    let list = ChoiceList::new("canvas-object");
    list.show_at_most(MOST_OBJECTS);
    let entry = gtk::SearchEntry::builder()
        .name("canvas-object-search")
        .placeholder_text("Search Objects")
        .search_delay(0)
        .hexpand(true)
        .build();
    list.set_field(&entry);
    let state = cx.state.read();
    let choices = state.objects.iter().filter(|o| o.uuid != canvas && o.object_type != ObjectType::View).map(|o| {
        let title = if o.title.trim().is_empty() { "Untitled" } else { &o.title };
        Choice::new(&o.uuid, title)
            .icon(icons::of_object(o.object_type, o.file.as_deref()))
            .detail(object_detail(o.object_type, o.virtual_path.as_deref()))
    });
    list.set_choices(choices.collect());
    drop(state);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.add_css_class("canvas-objects");
    content.append(&entry);
    list.widget().set_vexpand(true);
    content.append(list.widget());
    let header = adw::HeaderBar::new();
    let view = adw::ToolbarView::builder().content(&content).build();
    view.add_top_bar(&header);
    let dialog =
        adw::Dialog::builder().title("Add an Object").content_width(460).content_height(480).child(&view).build();
    dialog.set_focus(Some(&entry));

    let shown = list.clone();
    entry.connect_search_changed(move |e| shown.search(&e.text()));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (marks, weak) = (list.clone(), dialog.downgrade());
    keys.connect_key_pressed(move |_, key, _, state| {
        if key == gdk::Key::Escape {
            weak.upgrade().iter().for_each(|d| {
                d.close();
            });
            return glib::Propagation::Stop;
        }
        if marks.key(key, state) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
    });
    entry.add_controller(keys);
    let weak = dialog.downgrade();
    list.on_pick(move |choice| {
        if let Some(dialog) = weak.upgrade() {
            dialog.close();
            done(choice.id.clone());
        }
    });
    cx.dialogs.present("canvas-object-dialog", &dialog);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_says_its_type_and_folder() {
        assert_eq!(object_detail(ObjectType::Database, Some("Trips/2026")), "Database · Trips/2026");
        assert_eq!(object_detail(ObjectType::Canvas, None), "Canvas");
        assert_eq!(object_detail(ObjectType::Note, Some(" ")), "Note");
    }
}
