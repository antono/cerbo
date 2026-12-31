//! A heading with a list under it, or a line that says why there is none.

use super::similar::{OFF, Similar, Status, step_fraction, step_label};
use adw::prelude::*;
use gtk::{glib, pango};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub uuid: String,
    pub icon: &'static str,
    pub title: String,
    pub tooltip: String,
    /// The name for assistive technology.
    pub spoken: String,
    /// `14%`, at the end of the row.
    pub score: Option<String>,
}

#[derive(Clone)]
pub struct Section {
    /// The start of its widget names: `backlink-<uuid>`.
    entry_name: String,
    root: gtk::Box,
    message: gtk::Label,
    rows: gtk::ListBox,
    shown: Rc<RefCell<Vec<Entry>>>,
}

impl Section {
    pub fn new(name: &str, title: &str, open: impl Fn(String) + 'static) -> Self {
        let root = gtk::Box::builder()
            .name(format!("{name}-section"))
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .accessible_role(gtk::AccessibleRole::Region)
            .build();
        root.update_property(&[gtk::accessible::Property::Label(title)]);
        let heading = gtk::Label::builder()
            .label(title)
            .xalign(0.0)
            .margin_start(12)
            .margin_end(12)
            .css_classes(["heading"])
            .accessible_role(gtk::AccessibleRole::Heading)
            .build();
        let message = gtk::Label::builder()
            .name(format!("{name}-message"))
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(pango::WrapMode::WordChar)
            .margin_start(12)
            .margin_end(12)
            .css_classes(["dimmed"])
            .build();
        let rows = gtk::ListBox::builder()
            .name(format!("{name}-list"))
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["navigation-sidebar", "links-list"])
            .visible(false)
            .build();
        rows.update_property(&[gtk::accessible::Property::Label(title)]);
        let shown: Rc<RefCell<Vec<Entry>>> = Rc::default();
        let entries = Rc::clone(&shown);
        rows.connect_row_activated(move |_, row| {
            let uuid = entries.borrow().get(row.index() as usize).map(|e| e.uuid.clone());
            if let Some(uuid) = uuid {
                open(uuid);
            }
        });
        root.append(&heading);
        root.append(&message);
        root.append(&rows);
        Self { entry_name: name.trim_end_matches('s').into(), root, message, rows, shown }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// A line in the place of the list.
    pub fn say(&self, text: &str) {
        self.message.set_label(text);
        self.message.set_visible(!text.is_empty());
        self.rows.set_visible(false);
        self.rows.remove_all();
        self.shown.borrow_mut().clear();
    }

    pub fn list(&self, entries: Vec<Entry>) {
        self.message.set_visible(false);
        self.rows.set_visible(true);
        // The same list again keeps the focus and the scroll position.
        if *self.shown.borrow() == entries {
            return;
        }
        self.rows.remove_all();
        for entry in &entries {
            self.rows.append(&self.row(entry));
        }
        self.shown.replace(entries);
    }

    fn row(&self, entry: &Entry) -> gtk::ListBoxRow {
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        content.append(&gtk::Image::from_icon_name(entry.icon));
        let title = gtk::Label::builder()
            .label(&entry.title)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(pango::EllipsizeMode::End)
            .build();
        content.append(&title);
        if let Some(score) = &entry.score {
            content.append(&gtk::Label::builder().label(score).css_classes(["caption", "dimmed", "numeric"]).build());
        }
        let row = gtk::ListBoxRow::builder()
            .name(format!("{}-{}", self.entry_name, entry.uuid))
            .child(&content)
            .tooltip_text(&entry.tooltip)
            .build();
        row.update_property(&[gtk::accessible::Property::Label(&entry.spoken)]);
        row
    }
}

/// "Similar Notes", with its steps and buttons.
pub struct SimilarSection {
    section: Section,
    steps: gtk::Box,
    step: gtk::Label,
    bar: gtk::ProgressBar,
    button: gtk::Button,
    pulse: RefCell<Option<glib::SourceId>>,
    /// Whether the button asks again instead of making embeddings.
    again: Rc<std::cell::Cell<bool>>,
}

impl SimilarSection {
    /// `press(true)` asks for the list again, `press(false)` makes embeddings.
    pub fn new(open: impl Fn(String) + 'static, press: impl Fn(bool) + 'static) -> Self {
        let section = Section::new("similar", "Similar Notes", open);
        let step = gtk::Label::builder()
            .name("similar-step")
            .xalign(0.0)
            .wrap(true)
            .css_classes(["caption", "dimmed"])
            .build();
        let bar = gtk::ProgressBar::builder().name("similar-progress").pulse_step(0.1).build();
        bar.update_property(&[gtk::accessible::Property::Label("Semantic search progress")]);
        let steps = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_start(12)
            .margin_end(12)
            .visible(false)
            .build();
        steps.append(&step);
        steps.append(&bar);
        let button = gtk::Button::builder().halign(gtk::Align::Start).margin_start(12).visible(false).build();
        let again = Rc::new(std::cell::Cell::new(false));
        let asks_again = Rc::clone(&again);
        button.connect_clicked(move |_| press(asks_again.get()));
        section.root.append(&steps);
        section.root.append(&button);
        Self { section, steps, step, bar, button, pulse: RefCell::default(), again }
    }

    pub fn widget(&self) -> &gtk::Box {
        self.section.widget()
    }

    pub fn show(&self, similar: &Similar) {
        let runs = match &similar.status {
            Status::Enabling => true,
            Status::Loading => similar.progress.is_some(),
            _ => false,
        };
        self.show_steps(similar, runs);
        let section = &self.section;
        match &similar.status {
            Status::Idle => section.say(""),
            Status::Loading | Status::Enabling if runs => section.say(""),
            Status::Loading | Status::Enabling => section.say("Loading similar notes…"),
            Status::Ready(hits) if hits.is_empty() => section.say("No similar notes yet."),
            Status::Ready(hits) => section.list(hits.iter().map(Entry::close).collect()),
            Status::Off => section.say(OFF),
            Status::ModelUnavailable(why) => section.say(&format!("The embedding model is unavailable. {why}")),
            Status::Busy(text) => section.say(text),
            Status::Failed(why) => section.say(why),
        }
        let (name, label, again) = match similar.status {
            Status::Off => ("similar-enable", "Enable", false),
            Status::ModelUnavailable(_) => ("similar-retry", "Retry", false),
            Status::Busy(_) => ("similar-retry", "Retry", true),
            _ => return self.button.set_visible(false),
        };
        self.again.set(again);
        self.button.set_widget_name(name);
        self.button.set_label(label);
        self.button.set_visible(true);
    }

    fn show_steps(&self, similar: &Similar, runs: bool) {
        self.steps.set_visible(runs);
        self.step.set_label(&step_label(similar.progress));
        let fraction = step_fraction(similar.progress);
        if let Some(fraction) = fraction {
            self.bar.set_fraction(fraction);
        }
        let pulses = runs && fraction.is_none();
        let mut pulse = self.pulse.borrow_mut();
        if pulses && pulse.is_none() {
            let bar = self.bar.downgrade();
            *pulse = Some(glib::timeout_add_local(Duration::from_millis(150), move || {
                let Some(bar) = bar.upgrade() else { return glib::ControlFlow::Break };
                bar.pulse();
                glib::ControlFlow::Continue
            }));
        } else if !pulses && let Some(timer) = pulse.take() {
            timer.remove();
        }
    }
}
