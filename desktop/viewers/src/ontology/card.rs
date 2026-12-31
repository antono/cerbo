//! What the vocabulary says about the selected class or property.

use super::model::{Card, Kind, Term, other_label};
use adw::prelude::*;
use cerbo_ui::icons;
use cerbo_ui::widgets::icon_button;
use gtk::{glib, pango};
use std::rc::Rc;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum CardEvent {
    /// Another term of the card was clicked.
    Term(String),
    /// A page that uses the class was clicked.
    Page(String),
    /// The card should make room for the tree or the graph.
    Closed,
}

type Heard = Rc<dyn Fn(CardEvent)>;

pub struct CardView {
    root: gtk::Box,
    kind: gtk::Label,
    back: gtk::Button,
    close: gtk::Button,
    scroll: gtk::ScrolledWindow,
    body: gtk::Box,
    heard: Heard,
}

fn text(name: &str, says: &str) -> gtk::Label {
    let label = gtk::Label::builder().name(name).label(says).xalign(0.0).wrap(true).build();
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label
}

impl CardView {
    pub fn new(heard: impl Fn(CardEvent) + 'static) -> Self {
        let heard: Heard = Rc::new(heard);
        let back = icon_button("ontology-card-back", icons::BACK, "Back to the Tree");
        let close = icon_button("ontology-card-close", icons::CLOSE, "Close");
        for button in [&back, &close] {
            let heard = heard.clone();
            button.connect_clicked(move |_| heard(CardEvent::Closed));
        }
        let kind = gtk::Label::builder().name("ontology-card-kind").xalign(0.0).hexpand(true).build();
        kind.add_css_class("dimmed");
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        bar.add_css_class("ontology-card-bar");
        bar.append(&back);
        bar.append(&kind);
        bar.append(&close);

        let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
        body.add_css_class("ontology-card-body");
        let scroll = gtk::ScrolledWindow::builder().child(&body).vexpand(true).build();
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_propagate_natural_height(true);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_widget_name("ontology-card");
        root.append(&bar);
        root.append(&scroll);
        Self { root, kind, back, close, scroll, body, heard }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Which button takes the card away; none where it has its own place.
    pub fn set_leaves(&self, back: bool, close: bool) {
        self.back.set_visible(back);
        self.close.set_visible(close);
    }

    /// `title` names a page of the vault.
    pub fn show(&self, card: Option<&Card>, title: impl Fn(&str) -> Option<String>) {
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        self.scroll.vadjustment().set_value(0.0);
        let Some(card) = card else {
            self.kind.set_label("");
            let nothing = adw::StatusPage::builder()
                .name("ontology-card-none")
                .icon_name(icons::ONTOLOGY)
                .title("Nothing Selected")
                .description("Select a class or property to see it here.")
                .vexpand(true)
                .build();
            nothing.add_css_class("compact");
            return self.body.append(&nothing);
        };
        self.kind.set_label(match card.kind {
            Kind::Class => "Class",
            Kind::Property => "Property",
            Kind::External => "Not in This Vocabulary",
        });

        let head = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let label = other_label(&card.name, card.label.as_deref());
        let name = text("ontology-card-title", label.unwrap_or(&card.name));
        name.add_css_class("title-2");
        name.set_accessible_role(gtk::AccessibleRole::Heading);
        head.append(&name);
        if label.is_some() {
            head.append(&text("ontology-card-name", &card.name));
        }
        let iri = text("ontology-card-iri", &card.iri);
        iri.add_css_class("dimmed");
        iri.add_css_class("caption");
        head.append(&iri);
        head.append(&copy_button(&card.iri));
        self.body.append(&head);

        if let Some(comment) = card.comment.as_deref().filter(|c| !c.trim().is_empty()) {
            let comment = text("ontology-card-comment", comment.trim());
            comment.set_selectable(true);
            self.body.append(&comment);
        }
        let is_property = card.kind == Kind::Property;
        self.terms("parents", if is_property { "Parent Properties" } else { "Parents" }, &card.parents);
        self.terms("children", if is_property { "Subproperties" } else { "Subclasses" }, &card.children);
        self.terms("domain", "Domain", &card.domain);
        self.terms("range", "Range", &card.range);
        self.properties(&card.properties);
        if card.kind == Kind::Class {
            self.pages(&card.pages, title);
        }
    }

    fn section(&self, name: &str, title: &str) -> adw::PreferencesGroup {
        let group = adw::PreferencesGroup::builder().name(format!("ontology-card-{name}")).title(title).build();
        self.body.append(&group);
        group
    }

    fn row(&self, name: &str, title: &str, does: CardEvent) -> adw::ActionRow {
        let row = adw::ActionRow::builder().name(name).use_markup(false).title(title).activatable(true).build();
        row.set_title_lines(0);
        let heard = self.heard.clone();
        // The click replaces the row it is in.
        row.connect_activated(move |_| {
            let (heard, does) = (heard.clone(), does.clone());
            glib::idle_add_local_once(move || heard(does));
        });
        row
    }

    fn terms(&self, name: &str, title: &str, terms: &[Term]) {
        if terms.is_empty() {
            return;
        }
        let group = self.section(name, title);
        for term in terms {
            group.add(&self.row(
                &format!("ontology-link-{}", term.name),
                &term.name,
                CardEvent::Term(term.iri.clone()),
            ));
        }
    }

    /// Each property with what it leads to; both can be opened.
    fn properties(&self, properties: &[(Term, Vec<Term>)]) {
        if properties.is_empty() {
            return;
        }
        let group = self.section("properties", "Properties");
        for (property, range) in properties {
            let line = adw::WrapBox::builder().child_spacing(6).line_spacing(6).build();
            line.add_css_class("ontology-property");
            line.append(&self.link(property));
            if !range.is_empty() {
                line.append(&gtk::Label::new(Some("→")));
            }
            range.iter().for_each(|term| line.append(&self.link(term)));
            let row =
                adw::PreferencesRow::builder().use_markup(false).title(property.name.as_str()).child(&line).build();
            row.set_activatable(false);
            row.set_focusable(false);
            group.add(&row);
        }
    }

    fn link(&self, term: &Term) -> gtk::Button {
        let label = gtk::Label::builder().label(term.name.as_str()).ellipsize(pango::EllipsizeMode::End).build();
        let button = gtk::Button::builder().name(format!("ontology-link-{}", term.name)).child(&label).build();
        button.add_css_class("flat");
        button.set_tooltip_text(Some(&term.iri));
        let (heard, iri) = (self.heard.clone(), term.iri.clone());
        button.connect_clicked(move |_| {
            let (heard, iri) = (heard.clone(), iri.clone());
            glib::idle_add_local_once(move || heard(CardEvent::Term(iri)));
        });
        button
    }

    fn pages(&self, pages: &[String], title: impl Fn(&str) -> Option<String>) {
        let group = self.section("pages", "Pages Using It");
        if pages.is_empty() {
            return group.set_description(Some("No page of this vault is annotated with it."));
        }
        let mut named: Vec<(String, &String)> = pages
            .iter()
            .map(|uuid| (title(uuid).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "Untitled".into()), uuid))
            .collect();
        named.sort_by_key(|(title, _)| title.to_lowercase());
        for (title, uuid) in named {
            let row = self.row(&format!("ontology-page-{uuid}"), &title, CardEvent::Page(uuid.clone()));
            row.add_prefix(&gtk::Image::from_icon_name(icons::NOTE));
            group.add(&row);
        }
    }
}

fn copy_button(iri: &str) -> gtk::Button {
    let button = gtk::Button::builder().name("ontology-copy-iri").label("Copy IRI").halign(gtk::Align::Start).build();
    let iri = iri.to_owned();
    button.connect_clicked(move |button| {
        button.clipboard().set_text(&iri);
        button.set_label("Copied");
        let button = button.downgrade();
        glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            if let Some(button) = button.upgrade() {
                button.set_label("Copy IRI");
            }
        });
    });
    button
}
