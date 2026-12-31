//! Adding a class to an ontology of the vault.

use super::model::name_problem;
use adw::prelude::*;
use cerbo_core::ontology::OntologyData;
use cerbo_services::local::NewType;
use cerbo_ui::widgets::{Check, Choice, Form, Picker};
use cerbo_ui::{AreaCx, icons};
use std::cell::RefCell;
use std::pin::Pin;
use std::rc::Rc;

/// What the button does. An error keeps the dialog open.
pub type Saving = Pin<Box<dyn Future<Output = Result<(), String>>>>;

const NO_PARENT: &str = "None";

/// `parent` is the IRI of the class that is selected.
pub fn add_type(cx: &AreaCx, data: &OntologyData, parent: Option<&str>, save: impl Fn(NewType) -> Saving + 'static) {
    let form = Form::new("add-type", "Add Type", "_Add");
    let entry = |name: &str, title: &str| adw::EntryRow::builder().name(name).title(title).build();
    let name = entry("add-type-name", "Name");
    form.entry(&name, |text| match name_problem(text) {
        Some(problem) => Check::Wrong(problem.into()),
        None => Check::filled(text),
    });
    let label = entry("add-type-label", "Label");
    form.entry(&label, |_| Check::Fine);
    let comment = entry("add-type-comment", "Description");
    form.entry(&comment, |_| Check::Fine);

    let mut classes: Vec<(&str, &str)> =
        data.vocabulary.classes.iter().map(|c| (c.iri.as_str(), c.name.as_str())).collect();
    classes.sort_by_key(|(_, name)| name.to_lowercase());
    let chosen = parent.and_then(|iri| classes.iter().find(|(class, _)| *class == iri));
    let picker = Picker::new("add-type-parent", "Search Classes");
    let choices = classes.iter().map(|(iri, name)| Choice::new(*iri, *name).icon(icons::TAG));
    picker.set_choices(std::iter::once(Choice::new("", NO_PARENT)).chain(choices).collect());
    picker.set_current(Some(chosen.map_or("", |(iri, _)| *iri)));
    let button = picker.button("add-type-parent-choose", chosen.map_or(NO_PARENT, |(_, name)| *name));
    button.set_valign(gtk::Align::Center);
    let row = adw::ActionRow::builder().title("Parent").activatable_widget(&button).build();
    row.add_suffix(&button);
    form.row(&row);
    let parent = Rc::new(RefCell::new(chosen.map(|(iri, _)| (*iri).to_owned())));
    let (picked, shown) = (parent.clone(), button.downgrade());
    // Not the picker itself: it would keep its own handler alive.
    picker.on_pick(move |choice| {
        picked.replace(Some(choice.id.clone()).filter(|iri| !iri.is_empty()));
        if let Some(button) = shown.upgrade() {
            button.set_label(&choice.label);
        }
    });

    form.on_submit(move || {
        let filled = |row: &adw::EntryRow| Some(row.text().trim().to_owned()).filter(|t| !t.is_empty());
        save(NewType {
            name: name.text().trim().to_owned(),
            label: filled(&label),
            comment: filled(&comment),
            parent: parent.borrow().clone(),
        })
    });
    form.present(cx);
}
